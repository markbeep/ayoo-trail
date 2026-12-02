//! 360° view score (ADR 0136): per 100 m LV95 cell, "how far you see", the mean
//! log-scaled distance to the skyline over 32 azimuths. Built offline into
//! `view.bin` by the import, which also bakes the scores into the cells (ADR 0026, 0027);
//! the server renders the overlay from it.

use std::f64::consts::TAU;
use std::io::{self, Write};
use std::ops::Deref;
use std::path::Path;
use std::sync::Arc;

use rayon::prelude::*;

use crate::crs::Crs;
use crate::import::dem::ElevationSource;

pub const CELL_M: f64 = 100.0;
const AZIMUTHS: usize = 32;
const MAX_M: f64 = 60_000.0;
/// Eye height above the ground: on flat land it puts the skyline at the ~5 km horizon.
const EYE_M: f64 = 2.0;
/// Rays start this far out: a 100 m DEM can't resolve the ground around you, and a
/// neighbouring cell at your own height would hide every view across a valley.
const NEAR_M: f64 = 300.0;
/// Curvature drop with refraction, d²(1 − k) / 2R.
const R_EARTH_M: f64 = 6_371_000.0;
const K_REFRACT: f64 = 0.13;
/// v2 adds a `crs` byte (padded to 8) after the magic; v1 files read as LV95.
const MAGIC: &[u8; 8] = b"AYVIEW02";
const MAGIC_V1: &[u8; 8] = b"AYVIEW01";

/// Backing storage for [`ViewGrid`]: either an owned buffer (at import/tests) or a
/// read-only slice inside a memory-mapped file (at serving time).
#[derive(Clone)]
pub enum GridBytes {
    Owned(Vec<u8>),
    Mapped(Arc<memmap2::Mmap>, usize),
}

impl Deref for GridBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            GridBytes::Owned(v) => v,
            GridBytes::Mapped(m, off) => &m[*off..],
        }
    }
}

impl PartialEq for GridBytes {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl std::fmt::Debug for GridBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GridBytes::Owned(v) => f.debug_tuple("Owned").field(&v.len()).finish(),
            GridBytes::Mapped(_, off) => f
                .debug_tuple("Mapped")
                .field(&self.len())
                .field(off)
                .finish(),
        }
    }
}

/// View scores on a metric grid in `crs`, north row first. 0 = no data, 1..=255 low to high view.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewGrid {
    pub crs: Crs,
    /// West and north edges of the grid.
    pub e0: f64,
    pub n0: f64,
    pub cell: f64,
    pub w: usize,
    pub h: usize,
    pub v: GridBytes,
}

impl ViewGrid {
    /// Score of the cell holding a grid point, None outside the grid or without data.
    pub fn at(&self, e: f64, n: f64) -> Option<u8> {
        let x = ((e - self.e0) / self.cell).floor();
        let y = ((self.n0 - n) / self.cell).floor();
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return None;
        }
        let v = self.v[y as usize * self.w + x as usize];
        (v > 0).then_some(v)
    }

    pub fn at_wgs84(&self, lat: f64, lon: f64) -> Option<u8> {
        let (e, n) = self.crs.fwd(lat, lon);
        self.at(e, n)
    }

    /// A 256 px web-mercator tile of the grid through `ramp` as RGBA, or None when no pixel has data.
    pub fn tile_rgba(&self, z: u8, x: u32, y: u32, ramp: fn(u8) -> [u8; 4]) -> Option<Vec<u8>> {
        let n = (1u64 << z) as f64;
        let mut out = vec![0u8; 256 * 256 * 4];
        let mut any = false;
        for py in 0..256 {
            let t = (y as f64 + (py as f64 + 0.5) / 256.0) / n;
            let lat = (std::f64::consts::PI * (1.0 - 2.0 * t))
                .sinh()
                .atan()
                .to_degrees();
            for px in 0..256 {
                let lon = (x as f64 + (px as f64 + 0.5) / 256.0) / n * 360.0 - 180.0;
                if let Some(v) = self.at_wgs84(lat, lon) {
                    let i = (py * 256 + px) * 4;
                    out[i..i + 4].copy_from_slice(&ramp(v));
                    any = true;
                }
            }
        }
        any.then_some(out)
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let mut f = io::BufWriter::new(std::fs::File::create(path)?);
        f.write_all(MAGIC)?;
        f.write_all(&[self.crs as u8, 0, 0, 0, 0, 0, 0, 0])?;
        for x in [self.e0, self.n0, self.cell] {
            f.write_all(&x.to_le_bytes())?;
        }
        f.write_all(&(self.w as u32).to_le_bytes())?;
        f.write_all(&(self.h as u32).to_le_bytes())?;
        f.write_all(&self.v)?;
        f.flush()
    }

    pub fn open(path: &Path) -> io::Result<ViewGrid> {
        let file = std::fs::File::open(path)?;
        // SAFETY: read-only mmap; writers replace grid files atomically via rename.
        let mmap = unsafe { memmap2::Mmap::map(&file)? };
        let b: &[u8] = &mmap;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a view.bin");
        let (crs, o) = match b.get(..8) {
            Some(m) if m == MAGIC_V1 => (Crs::Lv95, 8),
            Some(m) if m == MAGIC && b.len() >= 16 => (Crs::from_u8(b[8]).ok_or_else(bad)?, 16),
            _ => return Err(bad()),
        };
        if b.len() < o + 32 {
            return Err(bad());
        }
        let f = |i: usize| f64::from_le_bytes(b[o + i..o + i + 8].try_into().unwrap());
        let u = |i: usize| u32::from_le_bytes(b[o + i..o + i + 4].try_into().unwrap()) as usize;
        let (w, h) = (u(24), u(28));
        if w.checked_mul(h).and_then(|n| (o + 32).checked_add(n)) != Some(b.len()) {
            return Err(bad());
        }
        Ok(ViewGrid {
            crs,
            e0: f(0),
            n0: f(8),
            cell: f(16),
            w,
            h,
            v: GridBytes::Mapped(Arc::new(mmap), o + 32),
        })
    }
}

/// A 256 px RGBA tile (`ViewGrid::tile_rgba`) as a PNG.
pub fn tile_png(rgba: &[u8]) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, 256, 256);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(buf)
}

/// Overlay colour of a view score: dark in valleys, faint around the CH median (~93),
/// yellow to red toward the best views (owner's step 1: red = excellent in every direction).
/// Stops are a starting point to tune.
pub fn ramp(v: u8) -> [u8; 4] {
    const STOPS: [(f32, [f32; 4]); 5] = [
        (0.0, [40.0, 40.0, 90.0, 150.0]),
        (0.35, [70.0, 110.0, 170.0, 60.0]),
        (0.55, [250.0, 220.0, 80.0, 120.0]),
        (0.75, [245.0, 130.0, 40.0, 160.0]),
        (0.9, [215.0, 40.0, 40.0, 190.0]),
    ];
    let s = (v.max(1) - 1) as f32 / 254.0;
    let i = STOPS.iter().rposition(|st| st.0 <= s).unwrap_or(0);
    let (a, b) = (STOPS[i], STOPS[(i + 1).min(STOPS.len() - 1)]);
    let t = if b.0 > a.0 {
        ((s - a.0) / (b.0 - a.0)).min(1.0)
    } else {
        0.0
    };
    std::array::from_fn(|k| (a.1[k] + (b.1[k] - a.1[k]) * t).round() as u8)
}

/// Elevation at each cell centre of a `crs` grid (NaN without data), sampled in 1 km blocks
/// so each swissALTI3D tile is decoded once when `e0`/`n0` lie on the kilometre grid.
pub fn sample_dem(
    src: &dyn ElevationSource,
    crs: Crs,
    e0: f64,
    n0: f64,
    w: usize,
    h: usize,
) -> Vec<f32> {
    const B: usize = (1000.0 / CELL_M) as usize;
    let (bw, bh) = (w.div_ceil(B), h.div_ceil(B));
    let blocks: Vec<Vec<(usize, f32)>> = (0..bw * bh)
        .into_par_iter()
        .map(|b| {
            let (bx, by) = (b % bw, b / bw);
            let mut out = Vec::with_capacity(B * B);
            for y in by * B..((by + 1) * B).min(h) {
                for x in bx * B..((bx + 1) * B).min(w) {
                    let (e, n) = (
                        e0 + (x as f64 + 0.5) * CELL_M,
                        n0 - (y as f64 + 0.5) * CELL_M,
                    );
                    out.push((y * w + x, src.sample_native(crs, e, n).unwrap_or(f32::NAN)));
                }
            }
            out
        })
        .collect();
    let mut z = vec![f32::NAN; w * h];
    for (i, v) in blocks.into_iter().flatten() {
        z[i] = v;
    }
    z
}

/// The view score of every cell of a `w × h` elevation grid (north row first, NaN = no data).
/// shortcut: a ray stops where the DEM ends, so cells near the border see less than they do; feed a wider DEM when regions grow.
pub fn view_scores(z: &[f32], w: usize, h: usize, cell: f64) -> Vec<u8> {
    let dirs: [(f64, f64); AZIMUTHS] = std::array::from_fn(|i| {
        let a = i as f64 * TAU / AZIMUTHS as f64;
        (a.sin(), a.cos()) // (east, north)
    });
    let norm = (MAX_M / NEAR_M).ln();
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let z0 = z[i];
            if !z0.is_finite() {
                return 0;
            }
            let (x0, y0) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            let eye = z0 as f64 + EYE_M;
            let mut sum = 0.0;
            for &(de, dn) in &dirs {
                let (mut d, mut best, mut best_d) = (NEAR_M, f64::NEG_INFINITY, NEAR_M);
                while d <= MAX_M {
                    let (x, y) = (x0 + de * d / cell, y0 - dn * d / cell);
                    if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 {
                        break;
                    }
                    let zz = z[y as usize * w + x as usize];
                    if !zz.is_finite() {
                        break;
                    }
                    // tangent of the elevation angle; the skyline is where it peaks
                    let t = (zz as f64 - eye - d * d * (1.0 - K_REFRACT) / (2.0 * R_EARTH_M)) / d;
                    if t > best {
                        (best, best_d) = (t, d);
                    }
                    d += cell.max(d * 0.02);
                }
                sum += (best_d / NEAR_M).ln() / norm;
            }
            1 + (254.0 * sum / AZIMUTHS as f64).round().clamp(0.0, 254.0) as u8
        })
        .collect()
}

/// View scores over `bbox` (WGS84) on a `crs` grid snapped out to whole kilometres, so 1 km
/// DEM blocks line up with swissALTI3D tiles. All four corners count: the bbox is not
/// axis-aligned in the grid.
pub fn build_view(src: &dyn ElevationSource, crs: Crs, bbox: crate::graph::Bbox) -> ViewGrid {
    let b = bbox;
    let c = [
        (b.min_lat, b.min_lon),
        (b.min_lat, b.max_lon),
        (b.max_lat, b.min_lon),
        (b.max_lat, b.max_lon),
    ]
    .map(|(lat, lon)| crs.fwd(lat, lon));
    let fold = |f: fn(&(f64, f64)) -> f64, min: bool| {
        let v = c.iter().map(f);
        let v = if min {
            v.fold(f64::MAX, f64::min)
        } else {
            v.fold(f64::MIN, f64::max)
        } / 1000.0;
        1000.0 * if min { v.floor() } else { v.ceil() }
    };
    let (e0, e1) = (fold(|p| p.0, true), fold(|p| p.0, false));
    let (n1, n0) = (fold(|p| p.1, true), fold(|p| p.1, false));
    let (w, h) = (((e1 - e0) / CELL_M) as usize, ((n0 - n1) / CELL_M) as usize);
    let t = std::time::Instant::now();
    let z = sample_dem(src, crs, e0, n0, w, h);
    tracing::info!(w, h, elapsed = ?t.elapsed(), "view: dem sampled");
    let t = std::time::Instant::now();
    let v = view_scores(&z, w, h, CELL_M);
    tracing::info!(elapsed = ?t.elapsed(), "view: scores");
    ViewGrid {
        crs,
        e0,
        n0,
        cell: CELL_M,
        w,
        h,
        v: GridBytes::Owned(v),
    }
}

/// Bakes view scores into an import (ADR 0136, 0026): each edge gets the mean score over its
/// vertices, each node its cell's score. A sample tries grid `own(edge)` first (the edge's
/// country), then every grid in order until one has data; a node follows its first edge.
pub fn apply_view(
    w: &mut crate::graph::GraphWriter,
    grids: &[&ViewGrid],
    own: impl Fn(u32) -> Option<usize> + Sync,
) {
    if grids.is_empty() {
        return;
    }
    let at = |first: Option<usize>, lat: f64, lon: f64| {
        first
            .and_then(|i| grids[i].at_wgs84(lat, lon))
            .or_else(|| grids.iter().find_map(|g| g.at_wgs84(lat, lon)))
    };
    let edges: Vec<u8> = (0..w.edge_count() as u32)
        .into_par_iter()
        .map(|e| {
            let first = own(e);
            let (mut sum, mut n) = (0u32, 0u32);
            for &(lat, lon, _) in w.edge_geometry(e) {
                if let Some(v) = at(first, lat, lon) {
                    (sum, n) = (sum + v as u32, n + 1);
                }
            }
            if n == 0 {
                0
            } else {
                (sum as f32 / n as f32).round() as u8
            }
        })
        .collect();
    let mut node_own: Vec<Option<Option<usize>>> = vec![None; w.node_count()];
    for e in 0..w.edge_count() as u32 {
        let (a, b) = w.edge_endpoints(e);
        for u in [a, b] {
            node_own[u as usize].get_or_insert_with(|| own(e));
        }
    }
    let nodes: Vec<u8> = (0..w.node_count() as u32)
        .into_par_iter()
        .map(|v| {
            let p = w.node_pos(v);
            at(node_own[v as usize].flatten(), p.lat, p.lon).unwrap_or(0)
        })
        .collect();
    for (e, v) in edges.into_iter().enumerate() {
        w.edge_attrs_mut(e as u32).view = v;
    }
    for (n, v) in nodes.into_iter().enumerate() {
        w.set_node_view(n as u32, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cone 2 km high in the middle of a 30 km × 30 km plain.
    fn cone() -> (Vec<f32>, usize) {
        let n = 300;
        let c = n as f64 / 2.0;
        let z = (0..n * n)
            .map(|i| {
                let r = (((i % n) as f64 + 0.5 - c).hypot((i / n) as f64 + 0.5 - c)) * CELL_M;
                (2000.0 - r * 0.4).max(0.0) as f32
            })
            .collect();
        (z, n)
    }

    #[test]
    fn peak_sees_further_than_its_foot_and_the_plain() {
        let (z, n) = cone();
        let v = view_scores(&z, n, n, CELL_M);
        let at = |x: usize, y: usize| v[y * n + x];
        let (peak, foot, plain) = (at(150, 150), at(150, 150 + 52), at(150, 290));
        assert!(peak > foot && foot > 0, "peak {peak}, foot {foot}");
        assert!(peak > plain, "peak {peak}, plain {plain}");
    }

    #[test]
    fn a_narrow_valley_sees_less_than_the_ridge_above_it() {
        // A V valley running north–south, walls 600 m high 1.5 km out.
        let (n, mid) = (200usize, 100.0);
        let z: Vec<f32> = (0..n * n)
            .map(|i| (((i % n) as f64 + 0.5 - mid).abs() * CELL_M * 0.4).min(600.0) as f32)
            .collect();
        let v = view_scores(&z, n, n, CELL_M);
        let (floor, ridge) = (v[100 * n + 100], v[100 * n + 100 + 20]);
        assert!(ridge > floor, "ridge {ridge}, floor {floor}");
    }

    #[test]
    fn no_data_scores_zero() {
        let mut z = vec![500.0f32; 100];
        z[55] = f32::NAN;
        let v = view_scores(&z, 10, 10, CELL_M);
        assert_eq!(v[55], 0);
        assert!(v[0] > 0);
    }

    #[test]
    fn tile_pixels_follow_the_grid_and_ramp() {
        use crate::import::ch1903::wgs84_to_lv95;
        // A 20 km grid around Wattwil, best view everywhere.
        let (e, n) = wgs84_to_lv95(47.3, 9.09);
        let g = ViewGrid {
            crs: Crs::Lv95,
            e0: e - 10_000.0,
            n0: n + 10_000.0,
            cell: CELL_M,
            w: 200,
            h: 200,
            v: GridBytes::Owned(vec![255; 40_000]),
        };
        // z12 tile holding Wattwil: x = 2151, y = 1435.
        let rgba = g
            .tile_rgba(12, 2151, 1435, ramp)
            .expect("data in this tile");
        assert!(rgba.chunks(4).any(|p| p == ramp(255)));
        assert_eq!(ramp(255), [215, 40, 40, 190], "best views are red");
        assert!(
            g.tile_rgba(12, 0, 0, ramp).is_none(),
            "nothing outside the grid"
        );
        assert_eq!(
            &tile_png(&g.tile_rgba(12, 2151, 1435, ramp).unwrap()).unwrap()[1..4],
            b"PNG"
        );
    }

    #[test]
    fn reads_v1_grid_as_lv95() {
        let mut b = b"AYVIEW01".to_vec();
        for x in [2_700_000.0f64, 1_250_000.0, CELL_M] {
            b.extend(x.to_le_bytes());
        }
        b.extend(2u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend([7, 9]);
        let p = std::env::temp_dir().join(format!("view-v1-{}.bin", std::process::id()));
        std::fs::write(&p, &b).unwrap();
        let r = ViewGrid::open(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(r.crs, Crs::Lv95);
        assert_eq!(r.at(2_700_150.0, 1_249_950.0), Some(9));
    }

    #[test]
    fn utm_grid_round_trips() {
        // Cell (1, 1) holds both e=500000, n=5316300 and 48N 9E (n=5316300.224).
        let g = ViewGrid {
            crs: Crs::Utm32,
            e0: 499_850.0,
            n0: 5_316_450.0,
            cell: CELL_M,
            w: 3,
            h: 3,
            v: GridBytes::Owned((1..=9).collect()),
        };
        let p = std::env::temp_dir().join(format!("view-utm-{}.bin", std::process::id()));
        g.write(&p).unwrap();
        let r = ViewGrid::open(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(r, g);
        assert_eq!(r.at(500_000.0, 5_316_300.0), Some(5));
        assert_eq!(r.at_wgs84(48.0, 9.0), Some(5));
    }

    #[test]
    fn file_round_trip_and_lookup() {
        let g = ViewGrid {
            crs: Crs::Lv95,
            e0: 2_700_000.0,
            n0: 1_250_000.0,
            cell: CELL_M,
            w: 3,
            h: 2,
            v: GridBytes::Owned(vec![1, 2, 3, 4, 0, 6]),
        };
        let p = std::env::temp_dir().join(format!("view-{}.bin", std::process::id()));
        g.write(&p).unwrap();
        let r = ViewGrid::open(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(r, g);
        assert_eq!(r.at(2_700_250.0, 1_249_950.0), Some(3));
        assert_eq!(r.at(2_700_150.0, 1_249_850.0), None); // 0 = no data
        assert_eq!(r.at(2_699_999.0, 1_249_950.0), None);
    }

    #[test]
    fn mapped_grid_reads_like_owned() {
        use crate::import::ch1903::wgs84_to_lv95;
        let (e, n) = wgs84_to_lv95(47.3, 9.09);
        let g = ViewGrid {
            crs: Crs::Lv95,
            e0: e - 500.0,
            n0: n + 500.0,
            cell: CELL_M,
            w: 10,
            h: 10,
            v: GridBytes::Owned((0..100).map(|i| (i % 255) as u8).collect()),
        };
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("view.bin");
        g.write(&p).unwrap();
        let mapped = ViewGrid::open(&p).unwrap();
        assert!(matches!(mapped.v, GridBytes::Mapped(_, _)));
        assert_eq!(mapped, g);
        assert_eq!(mapped.at(e, n), g.at(e, n));
        assert_eq!(
            mapped.tile_rgba(12, 2151, 1435, ramp),
            g.tile_rgba(12, 2151, 1435, ramp)
        );
    }
}
