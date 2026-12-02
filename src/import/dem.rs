//! Elevation sources in the native Swiss grid, and applying one to the graph:
//! node and geometry Z, gain/loss and the per-edge grade histogram (ADR 0066).

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use rayon::prelude::*;

use super::ch1903::wgs84_to_lv95;
use super::ImportError;
use crate::crs::Crs;
use crate::geodesy::gain_loss;
use crate::graph::{flags, GraphWriter, FLAT_GRADE, GRADE_BANDS};

pub const DEM_NONE: u8 = 0;
pub const DEM_ALTI3D: u8 = 1;
pub const DEM_ASC: u8 = 2;
pub const DEM_GLO30: u8 = 3;

pub trait ElevationSource: Sync {
    /// Elevation at a WGS84 point, None outside coverage.
    fn sample(&self, lat: f64, lon: f64) -> Option<f32>;
    fn source_id(&self) -> u8;
    /// Elevation at a `crs` grid point. Sources native to that grid override this to
    /// skip the WGS84 round trip (which would change bits).
    fn sample_native(&self, crs: Crs, e: f64, n: f64) -> Option<f32> {
        let (lat, lon) = crs.inv(e, n);
        self.sample(lat, lon)
    }
}

/// Samples `A` first, falling back to `B` outside `A`'s coverage.
pub struct Fallback<A, B>(pub A, pub B);

impl<A: ElevationSource, B: ElevationSource> ElevationSource for Fallback<A, B> {
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        self.0.sample(lat, lon).or_else(|| self.1.sample(lat, lon))
    }

    fn sample_native(&self, crs: Crs, e: f64, n: f64) -> Option<f32> {
        self.0
            .sample_native(crs, e, n)
            .or_else(|| self.1.sample_native(crs, e, n))
    }

    fn source_id(&self) -> u8 {
        self.0.source_id()
    }
}

/// `sample_native` for a source whose own grid is LV95.
pub(crate) fn sample_native_lv95(
    crs: Crs,
    e: f64,
    n: f64,
    lv95: impl Fn(f64, f64) -> Option<f32>,
) -> Option<f32> {
    let (e, n) = match crs {
        Crs::Lv95 => (e, n),
        _ => {
            let (lat, lon) = crs.inv(e, n);
            wgs84_to_lv95(lat, lon)
        }
    };
    lv95(e, n)
}

/// Bilinear blend of corners `[sw, se, nw, ne]` at fractions (fx, fy) in 0..=1.
/// A missing corner takes the value of the nearest valid corner (the one with
/// the largest weight); None only when all four are missing.
pub(crate) fn bilinear(c: [Option<f32>; 4], fx: f64, fy: f64) -> Option<f32> {
    let w = [
        (1.0 - fx) * (1.0 - fy),
        fx * (1.0 - fy),
        (1.0 - fx) * fy,
        fx * fy,
    ];
    let nearest = c
        .into_iter()
        .zip(w)
        .filter_map(|(v, w)| v.map(|v| (v, w)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let z: f64 = c
        .into_iter()
        .zip(w)
        .map(|(v, w)| v.unwrap_or(nearest) as f64 * w)
        .sum();
    Some(z as f32)
}

/// ESRI ASCII grid (DHM200 / a 25 m DHM25 matrix / any Swiss-grid .asc).
/// Values are cell centers (`xllcorner` is the outer corner, `xllcenter` the
/// first center). LV03 is detected from xllcorner < 1_000_000.
pub struct AscGrid {
    ncols: usize,
    nrows: usize,
    /// South-west outer corner, LV95.
    west: f64,
    south: f64,
    cell: f64,
    nodata: f32,
    /// Row-major, north row first.
    z: Vec<f32>,
}

impl AscGrid {
    pub fn from_asc(path: &Path) -> Result<AscGrid, ImportError> {
        let bad = |m: &str| ImportError::Format(format!("{}: {m}", path.display()));
        let (mut ncols, mut nrows, mut cell) = (None, None, None);
        let (mut x, mut y, mut nodata) = (None, None, -9999.0f32);
        let mut x_center = false;
        let mut y_center = false;
        let mut z = Vec::new();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let mut it = line.split_ascii_whitespace();
            let Some(first) = it.next() else { continue };
            if z.is_empty() && first.starts_with(|c: char| c.is_ascii_alphabetic()) {
                let v: f64 = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| bad(&format!("bad header line {line:?}")))?;
                match first.to_ascii_lowercase().as_str() {
                    "ncols" => ncols = Some(v),
                    "nrows" => nrows = Some(v),
                    "cellsize" => cell = Some(v),
                    "xllcorner" => x = Some(v),
                    "yllcorner" => y = Some(v),
                    "xllcenter" => (x, x_center) = (Some(v), true),
                    "yllcenter" => (y, y_center) = (Some(v), true),
                    "nodata_value" => nodata = v as f32,
                    k => return Err(bad(&format!("unknown header key {k:?}"))),
                }
                continue;
            }
            for t in std::iter::once(first).chain(it) {
                z.push(
                    t.parse::<f32>()
                        .map_err(|_| bad(&format!("bad value {t:?}")))?,
                );
            }
        }
        let dim = |v: Option<f64>, k: &str| match v {
            Some(v) if v >= 1.0 && v.fract() == 0.0 && v < 1e7 => Ok(v as usize),
            _ => Err(bad(&format!("missing or bad {k}"))),
        };
        let (ncols, nrows) = (dim(ncols, "ncols")?, dim(nrows, "nrows")?);
        let cell = cell
            .filter(|c| c.is_finite() && *c > 0.0)
            .ok_or_else(|| bad("missing or bad cellsize"))?;
        let (Some(mut x), Some(mut y)) = (x, y) else {
            return Err(bad("missing xll/yll"));
        };
        if !(x.is_finite() && y.is_finite()) {
            return Err(bad("bad xll/yll"));
        }
        if z.len() != ncols * nrows {
            return Err(bad(&format!(
                "{} values for a {ncols}×{nrows} grid",
                z.len()
            )));
        }
        if x_center {
            x -= cell / 2.0;
        }
        if y_center {
            y -= cell / 2.0;
        }
        if x < 1_000_000.0 {
            x += 2_000_000.0;
            y += 1_000_000.0;
        }
        Ok(AscGrid {
            ncols,
            nrows,
            west: x,
            south: y,
            cell,
            nodata,
            z,
        })
    }

    /// Bilinear between cell centers at an LV95 coordinate; clamped to the
    /// outermost centers at the grid edge; None outside the grid.
    pub fn sample_grid(&self, e: f64, n: f64) -> Option<f32> {
        let fx = (e - self.west) / self.cell;
        let fy = (n - self.south) / self.cell;
        if !(0.0..=self.ncols as f64).contains(&fx) || !(0.0..=self.nrows as f64).contains(&fy) {
            return None;
        }
        let gx = (fx - 0.5).clamp(0.0, (self.ncols - 1) as f64);
        let gy = (fy - 0.5).clamp(0.0, (self.nrows - 1) as f64);
        let (c0, r0) = (gx.floor() as usize, gy.floor() as usize);
        let (c1, r1) = ((c0 + 1).min(self.ncols - 1), (r0 + 1).min(self.nrows - 1));
        // `r` counts rows from the south.
        let get = |c: usize, r: usize| {
            let v = self.z[(self.nrows - 1 - r) * self.ncols + c];
            (v != self.nodata && v.is_finite()).then_some(v)
        };
        bilinear(
            [get(c0, r0), get(c1, r0), get(c0, r1), get(c1, r1)],
            gx - c0 as f64,
            gy - r0 as f64,
        )
    }
}

impl ElevationSource for AscGrid {
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        let (e, n) = wgs84_to_lv95(lat, lon);
        self.sample_grid(e, n)
    }
    fn sample_native(&self, crs: Crs, e: f64, n: f64) -> Option<f32> {
        sample_native_lv95(crs, e, n, |e, n| self.sample_grid(e, n))
    }
    fn source_id(&self) -> u8 {
        DEM_ASC
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct DemStats {
    pub edges: u64,
    pub samples: u64,
    pub missing_samples: u64,
    pub vertices_added: u64,
}

pub const SAMPLE_SPACING_M: f64 = 10.0;
pub const GRADE_WINDOW_M: f64 = 25.0;
pub const DENSIFY_TOLERANCE_M: f64 = 3.0;
/// Percent.
pub const GRADE_BAND_EDGES: [f64; 8] = [-25.0, -20.0, -15.0, -8.0, 8.0, 15.0, 20.0, 25.0];

/// Band index 0..=8 for a grade in percent; a value equal to an edge goes to
/// the band nearer to flat (so -25 → 1, 25 → 7).
pub fn grade_band(grade_pct: f64) -> usize {
    let up = GRADE_BAND_EDGES
        .iter()
        .filter(|&&e| e > 0.0 && e < grade_pct)
        .count();
    let down = GRADE_BAND_EDGES
        .iter()
        .filter(|&&e| e < 0.0 && e > grade_pct)
        .count();
    crate::graph::FLAT_BAND + up - down
}

struct EdgeOut {
    geometry: Vec<(f64, f64, f32)>,
    gain: i16,
    loss: i16,
    grade: [u8; GRADE_BANDS],
    samples: u64,
    missing: u64,
    added: u64,
}

/// Samples z along the edge, elevations of the bridge/tunnel deck interpolated.
/// `crs` is the region's grid; LV95 for CH keeps it bit-identical.
pub fn apply_dem(w: &mut GraphWriter, dem: &dyn ElevationSource, crs: Crs) -> DemStats {
    let stats = apply_dem_where(w, dem, crs, |_| true);
    w.set_dem_source(dem.source_id());
    stats
}

/// Like [`apply_dem`], restricted to edges where `mask(e)` is true.
pub fn apply_dem_where(
    w: &mut GraphWriter,
    dem: &dyn ElevationSource,
    crs: Crs,
    mask: impl Fn(u32) -> bool,
) -> DemStats {
    let writer = &*w;
    // Spatial order (1 km `crs` tile of the first vertex, row by row), in
    // contiguous chunks per thread, so the tile cache sees few distinct tiles.
    let mut order: Vec<u32> = (0..writer.edge_count() as u32)
        .filter(|&e| mask(e))
        .collect();
    order.sort_by_cached_key(|&e| {
        writer.edge_geometry(e).first().map(|&(la, lo, _)| {
            let (east, north) = crs.fwd(la, lo);
            ((north / 1000.0) as i64, (east / 1000.0) as i64)
        })
    });
    let outs: Vec<(u32, Option<EdgeOut>)> = order
        .par_chunks(1024)
        .flat_map_iter(|chunk| {
            chunk.iter().map(|&e| {
                let deck = writer.edge_attrs(e).flags & (flags::BRIDGE | flags::TUNNEL) != 0;
                (e, process_edge(writer.edge_geometry(e), deck, dem, crs))
            })
        })
        .collect();
    let mut stats = DemStats::default();
    for (e, out) in outs {
        let Some(o) = out else { continue };
        let (from, to) = w.edge_endpoints(e);
        w.set_node_elev(from, o.geometry[0].2);
        w.set_node_elev(to, o.geometry[o.geometry.len() - 1].2);
        let a = w.edge_attrs_mut(e);
        a.gain = o.gain;
        a.loss = o.loss;
        a.grade = o.grade;
        w.set_edge_geometry(e, o.geometry);
        stats.edges += 1;
        stats.samples += o.samples;
        stats.missing_samples += o.missing;
        stats.vertices_added += o.added;
    }
    if stats.edges > 0 {
        w.set_dem_source(dem.source_id());
    }
    stats
}

fn process_edge(
    geom: &[(f64, f64, f32)],
    deck: bool,
    dem: &dyn ElevationSource,
    crs: Crs,
) -> Option<EdgeOut> {
    let first = geom.first()?;
    // Resample every SAMPLE_SPACING_M in `crs` meters, keeping the original vertices.
    let lv: Vec<(f64, f64)> = geom.iter().map(|&(la, lo, _)| crs.fwd(la, lo)).collect();
    let mut d = vec![0.0];
    let mut pos = vec![(first.0, first.1, lv[0].0, lv[0].1)];
    let mut orig = vec![true];
    for i in 1..geom.len() {
        let (a, b) = (lv[i - 1], lv[i]);
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        let k = (len / SAMPLE_SPACING_M).ceil().max(1.0) as usize;
        let d0 = d[d.len() - 1];
        for j in 1..=k {
            let t = j as f64 / k as f64;
            let lerp = |p: f64, q: f64| p + t * (q - p);
            d.push(d0 + t * len);
            pos.push((
                lerp(geom[i - 1].0, geom[i].0),
                lerp(geom[i - 1].1, geom[i].1),
                lerp(a.0, b.0),
                lerp(a.1, b.1),
            ));
            orig.push(j == k);
        }
    }
    let last = d.len() - 1;
    let raw: Vec<Option<f32>> = (0..d.len())
        .map(|i| {
            (!deck || i == 0 || i == last)
                .then(|| dem.sample_native(crs, pos[i].2, pos[i].3))
                .flatten()
        })
        .collect();
    let samples = if deck { 2.min(d.len()) } else { d.len() } as u64;
    let valid = raw.iter().filter(|v| v.is_some()).count() as u64;
    let z = fill(&raw, &d);

    let (gain, loss) = gain_loss(&z);
    let grade = grade_histogram(&d, &z);

    let keep = densify(&d, &z, &orig);
    let geometry: Vec<(f64, f64, f32)> = (0..d.len())
        .filter(|&i| keep[i])
        .map(|i| (pos[i].0, pos[i].1, z[i]))
        .collect();
    let added = (keep.iter().filter(|&&k| k).count() - orig.iter().filter(|&&o| o).count()) as u64;
    Some(EdgeOut {
        geometry,
        gain: round_i16(gain),
        loss: round_i16(loss),
        grade,
        samples,
        missing: samples - valid,
        added,
    })
}

fn round_i16(v: f64) -> i16 {
    v.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16
}

/// Missing samples linearly interpolated (by distance) from valid neighbors;
/// constant beyond the first/last valid one; all zero if none is valid.
fn fill(raw: &[Option<f32>], d: &[f64]) -> Vec<f32> {
    let valid: Vec<usize> = (0..raw.len()).filter(|&i| raw[i].is_some()).collect();
    if valid.is_empty() {
        return vec![0.0; raw.len()];
    }
    let at = |i: usize| raw[i].unwrap_or(0.0);
    let mut k = 0; // valid[k] is the first valid index >= i, or the last one
    (0..raw.len())
        .map(|i| {
            while k + 1 < valid.len() && valid[k] < i {
                k += 1;
            }
            let next = valid[k];
            if let Some(z) = raw[i] {
                z
            } else if next < i || k == 0 {
                at(next)
            } else {
                let prev = valid[k - 1];
                let span = d[next] - d[prev];
                let t = if span > 0.0 {
                    (d[i] - d[prev]) / span
                } else {
                    0.0
                };
                at(prev) + (t * (at(next) - at(prev)) as f64) as f32
            }
        })
        .collect()
}

/// Length shares (sum 255) per grade band, grade measured over consecutive
/// windows of at least GRADE_WINDOW_M; the last window absorbs a short remainder.
fn grade_histogram(d: &[f64], z: &[f32]) -> [u8; GRADE_BANDS] {
    let last = d.len() - 1;
    let mut cuts = vec![0];
    for i in 1..d.len() {
        if d[i] - d[cuts[cuts.len() - 1]] >= GRADE_WINDOW_M {
            cuts.push(i);
        }
    }
    if cuts[cuts.len() - 1] != last {
        let n = cuts.len();
        if n > 1 {
            cuts[n - 1] = last;
        } else {
            cuts.push(last);
        }
    }
    let mut lens = [0.0f64; GRADE_BANDS];
    for c in cuts.windows(2) {
        let len = d[c[1]] - d[c[0]];
        if len > 0.0 {
            let grade = (z[c[1]] - z[c[0]]) as f64 / len * 100.0;
            lens[grade_band(grade)] += len;
        }
    }
    let total: f64 = lens.iter().sum();
    if total <= 0.0 {
        return FLAT_GRADE;
    }
    // Largest-remainder rounding so the shares sum to exactly 255.
    let raw = lens.map(|l| l / total * 255.0);
    let mut out = raw.map(|r| r.floor() as u8);
    let short = 255 - out.iter().map(|&v| v as u32).sum::<u32>();
    let mut order: Vec<usize> = (0..GRADE_BANDS).collect();
    order.sort_by(|&a, &b| (raw[b] - raw[b].floor()).total_cmp(&(raw[a] - raw[a].floor())));
    for &i in order.iter().take(short as usize) {
        out[i] += 1;
    }
    out
}

/// Which samples to keep as geometry: every original vertex, plus samples where
/// the (distance, z) profile deviates more than DENSIFY_TOLERANCE_M from the
/// line between kept points (Douglas–Peucker per original span).
fn densify(d: &[f64], z: &[f32], orig: &[bool]) -> Vec<bool> {
    let mut keep = orig.to_vec();
    let originals: Vec<usize> = (0..orig.len()).filter(|&i| orig[i]).collect();
    let mut stack: Vec<(usize, usize)> = originals.windows(2).map(|w| (w[0], w[1])).collect();
    while let Some((a, b)) = stack.pop() {
        let span = d[b] - d[a];
        let mut worst = None;
        let mut dev = DENSIFY_TOLERANCE_M;
        for i in a + 1..b {
            let t = if span > 0.0 {
                (d[i] - d[a]) / span
            } else {
                0.0
            };
            let line = z[a] as f64 + t * (z[b] - z[a]) as f64;
            let off = (z[i] as f64 - line).abs();
            if off > dev {
                (worst, dev) = (Some(i), off);
            }
        }
        if let Some(i) = worst {
            keep[i] = true;
            stack.push((a, i));
            stack.push((i, b));
        }
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeAttrs, LatLon};

    #[derive(Clone, Copy)]
    struct StubDem {
        id: u8,
        z: Option<f32>,
        native_z: Option<f32>,
    }

    impl ElevationSource for StubDem {
        fn sample(&self, _lat: f64, _lon: f64) -> Option<f32> {
            self.z
        }
        fn sample_native(&self, _crs: Crs, _e: f64, _n: f64) -> Option<f32> {
            self.native_z
        }
        fn source_id(&self) -> u8 {
            self.id
        }
    }

    #[test]
    fn fallback_uses_primary_then_secondary_including_native() {
        let a = StubDem {
            id: 1,
            z: None,
            native_z: Some(111.0),
        };
        let b = StubDem {
            id: 3,
            z: Some(222.0),
            native_z: Some(333.0),
        };
        let fb = Fallback(a, b);
        assert_eq!(fb.source_id(), 1);
        assert_eq!(fb.sample(47.0, 8.0), Some(222.0));
        assert_eq!(
            fb.sample_native(Crs::Lv95, 2_600_000.0, 1_200_000.0),
            Some(111.0)
        );

        let a_empty = StubDem {
            id: 1,
            z: None,
            native_z: None,
        };
        let fb2 = Fallback(a_empty, b);
        assert_eq!(
            fb2.sample_native(Crs::Lv95, 2_600_000.0, 1_200_000.0),
            Some(333.0)
        );
    }

    #[test]
    fn apply_dem_where_touches_only_masked_edges() {
        let mut w = GraphWriter::new(0);
        let n0 = w.add_node(
            LatLon {
                lat: 47.0,
                lon: 8.0,
            },
            0.0,
        );
        let n1 = w.add_node(
            LatLon {
                lat: 47.0,
                lon: 8.001,
            },
            0.0,
        );
        let n2 = w.add_node(
            LatLon {
                lat: 47.01,
                lon: 8.0,
            },
            0.0,
        );
        let n3 = w.add_node(
            LatLon {
                lat: 47.01,
                lon: 8.001,
            },
            0.0,
        );
        w.add_edge(
            n0,
            n1,
            EdgeAttrs::default(),
            &[(47.0, 8.0, 0.0), (47.0, 8.001, 0.0)],
        );
        w.add_edge(
            n2,
            n3,
            EdgeAttrs::default(),
            &[(47.01, 8.0, 0.0), (47.01, 8.001, 0.0)],
        );

        let dem = StubDem {
            id: DEM_ASC,
            z: Some(500.0),
            native_z: Some(500.0),
        };
        let stats = apply_dem_where(&mut w, &dem, Crs::Lv95, |e| e == 1);
        assert_eq!(stats.edges, 1);
        assert_eq!(w.edge_geometry(0)[0].2, 0.0);
        assert_eq!(w.edge_geometry(1)[0].2, 500.0);
        assert_eq!(w.node_elev(n0), 0.0);
        assert_eq!(w.node_elev(n2), 500.0);
    }
}
