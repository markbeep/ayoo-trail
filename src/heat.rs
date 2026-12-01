//! Town and loud-road heat grids (ADR 0019): 100 m `u8` grids in the region's `Crs` in the `view.bin`
//! format, built at import, served as overlay tiles.

use geo::Polygon;

use crate::crs::Crs;
use crate::graph::LatLon;
use crate::import::landcover::PolyIndex;
use crate::view::{GridBytes, ViewGrid};

pub const CELL_M: f64 = 100.0;
/// Box-blur radius in cells, three passes (~Gaussian): reach ±3 cells (~300 m) for roads,
/// ±6 (~600 m) for towns. Starting points to tune (ADR 0019).
const ROAD_BLUR: usize = 1;
const TOWN_BLUR: usize = 2;

/// An empty f32 grid over a `[e_min, n_min, e_max, n_max]` box, north row first.
fn frame(bbox: [f64; 4]) -> (usize, usize) {
    let w = ((bbox[2] - bbox[0]) / CELL_M).ceil().max(1.0) as usize;
    let h = ((bbox[3] - bbox[1]) / CELL_M).ceil().max(1.0) as usize;
    (w, h)
}

/// One box-blur pass of radius `r` along rows then columns; outside the grid counts as 0.
fn box_pass(v: &mut [f32], w: usize, h: usize, r: usize) {
    let k = (2 * r + 1) as f32;
    let line = |get: &dyn Fn(usize) -> f32, n: usize| -> Vec<f32> {
        let mut out = vec![0.0; n];
        let mut sum: f32 = (0..=r.min(n - 1)).map(get).sum();
        for (i, o) in out.iter_mut().enumerate() {
            *o = sum / k;
            if i + r + 1 < n {
                sum += get(i + r + 1);
            }
            if i >= r {
                sum -= get(i - r);
            }
        }
        out
    };
    for y in 0..h {
        let row = line(&|x| v[y * w + x], w);
        v[y * w..(y + 1) * w].copy_from_slice(&row);
    }
    for x in 0..w {
        let col = line(&|y| v[y * w + x], h);
        for (y, c) in col.into_iter().enumerate() {
            v[y * w + x] = c;
        }
    }
}

/// Blur three times, scale so `peak` (the value a saturated source reaches) maps to 255.
fn finish(
    mut v: Vec<f32>,
    w: usize,
    h: usize,
    r: usize,
    peak: f32,
    bbox: [f64; 4],
    crs: Crs,
) -> ViewGrid {
    for _ in 0..3 {
        box_pass(&mut v, w, h, r);
    }
    ViewGrid {
        crs,
        e0: bbox[0],
        n0: bbox[1] + h as f64 * CELL_M,
        cell: CELL_M,
        w,
        h,
        v: GridBytes::Owned(
            v.iter()
                .map(|x| (x / peak * 255.0).round().clamp(0.0, 255.0) as u8)
                .collect(),
        ),
    }
}

/// Peak of a unit line after three box passes of radius r (1D: the centre of the cubed box kernel).
fn line_peak(r: usize) -> f32 {
    let n = 2 * r + 1;
    let mut k = vec![1.0f32];
    for _ in 0..3 {
        let mut next = vec![0.0f32; k.len() + n - 1];
        for (i, a) in k.iter().enumerate() {
            for j in 0..n {
                next[i + j] += a / n as f32;
            }
        }
        k = next;
    }
    k[k.len() / 2]
}

/// Settlement heat: 1 inside a town polygon, blurred; deep inside a town reads 255.
pub fn town_grid(towns: &[Polygon<f64>], bbox: [f64; 4], crs: Crs) -> ViewGrid {
    use rayon::prelude::*;
    let (w, h) = frame(bbox);
    let idx = PolyIndex::new(towns, crs);
    let n0 = bbox[1] + h as f64 * CELL_M;
    let v: Vec<f32> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let p = [
                bbox[0] + ((i % w) as f64 + 0.5) * CELL_M,
                n0 - ((i / w) as f64 + 0.5) * CELL_M,
            ];
            if idx.contains(&p) {
                1.0
            } else {
                0.0
            }
        })
        .collect();
    finish(v, w, h, TOWN_BLUR, 1.0, bbox, crs)
}

/// Road noise heat: each line stamped with its weight (max per cell), blurred; a lone
/// weight-1 line reads 255 on its centreline.
pub fn road_grid(roads: &[(Vec<LatLon>, f32)], bbox: [f64; 4], crs: Crs) -> ViewGrid {
    let (w, h) = frame(bbox);
    let n0 = bbox[1] + h as f64 * CELL_M;
    let mut v = vec![0.0f32; w * h];
    for (line, wt) in roads {
        let lv: Vec<(f64, f64)> = line.iter().map(|p| crs.fwd(p.lat, p.lon)).collect();
        for s in lv.windows(2) {
            let ((ea, na), (eb, nb)) = (s[0], s[1]);
            let steps = ((eb - ea).hypot(nb - na) / (CELL_M / 2.0)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let t = k as f64 / steps as f64;
                let (e, n) = (ea + (eb - ea) * t, na + (nb - na) * t);
                let (x, y) = (
                    ((e - bbox[0]) / CELL_M).floor(),
                    ((n0 - n) / CELL_M).floor(),
                );
                if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
                    let c = &mut v[y as usize * w + x as usize];
                    *c = c.max(*wt);
                }
            }
        }
    }
    finish(v, w, h, ROAD_BLUR, line_peak(ROAD_BLUR), bbox, crs)
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32, alpha: f32) -> [u8; 4] {
    let c = |i: usize| (a[i] + (b[i] - a[i]) * t).round() as u8;
    [c(0), c(1), c(2), (alpha * t).round() as u8]
}

/// Town overlay: smog brown-grey to dark red, alpha up to 170. Starting point to tune.
pub fn town_ramp(v: u8) -> [u8; 4] {
    lerp(
        [110.0, 90.0, 80.0],
        [150.0, 40.0, 40.0],
        v as f32 / 255.0,
        170.0,
    )
}

/// Road overlay: orange to red, alpha up to 180. Starting point to tune.
pub fn road_ramp(v: u8) -> [u8; 4] {
    lerp(
        [240.0, 140.0, 40.0],
        [200.0, 30.0, 30.0],
        v as f32 / 255.0,
        180.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::ch1903::lv95_to_wgs84;
    use geo::LineString;

    const E0: f64 = 2_600_000.0;
    const N0: f64 = 1_200_000.0;
    const BBOX: [f64; 4] = [E0, N0, E0 + 5000.0, N0 + 5000.0];

    fn ll(e: f64, n: f64) -> LatLon {
        let (lat, lon) = lv95_to_wgs84(e, n);
        LatLon { lat, lon }
    }

    fn at(g: &ViewGrid, e: f64, n: f64) -> u8 {
        g.at(e, n).unwrap_or(0)
    }

    #[test]
    fn town_is_hot_inside_and_fades_outside() {
        let sq = [
            (1500.0, 1500.0),
            (3500.0, 1500.0),
            (3500.0, 3500.0),
            (1500.0, 3500.0),
            (1500.0, 1500.0),
        ];
        let ring: Vec<(f64, f64)> = sq
            .iter()
            .map(|&(e, n)| {
                let p = ll(E0 + e, N0 + n);
                (p.lon, p.lat)
            })
            .collect();
        let g = town_grid(
            &[Polygon::new(LineString::from(ring), vec![])],
            BBOX,
            Crs::Lv95,
        );
        assert_eq!(at(&g, E0 + 2500.0, N0 + 2500.0), 255);
        assert_eq!(at(&g, E0 + 4800.0, N0 + 4800.0), 0);
        let edge = at(&g, E0 + 3750.0, N0 + 2500.0);
        assert!((1..=254).contains(&edge), "{edge}");
    }

    #[test]
    fn road_glow_peaks_on_the_line_by_weight() {
        let line = vec![ll(E0 + 500.0, N0 + 2550.0), ll(E0 + 4500.0, N0 + 2550.0)];
        let g = road_grid(&[(line.clone(), 1.0)], BBOX, Crs::Lv95);
        assert_eq!(at(&g, E0 + 2500.0, N0 + 2550.0), 255);
        assert_eq!(at(&g, E0 + 2500.0, N0 + 3350.0), 0);
        let (far, near) = (
            at(&g, E0 + 2500.0, N0 + 2950.0),
            at(&g, E0 + 2500.0, N0 + 2750.0),
        );
        assert!(far < near && near < 255, "{far} {near}");
        let t = road_grid(&[(line, 0.3)], BBOX, Crs::Lv95);
        let peak = at(&t, E0 + 2500.0, N0 + 2550.0) as f32;
        assert!((peak - 0.3 * 255.0).abs() < 3.0, "{peak}");
    }

    #[test]
    fn town_grid_in_utm32() {
        let (e, n) = (500_000.0, 5_316_300.0);
        let ring: Vec<(f64, f64)> = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.), (-1., -1.)]
            .iter()
            .map(|&(de, dn)| {
                let (lat, lon) = Crs::Utm32.inv(e + de * 1000.0, n + dn * 1000.0);
                (lon, lat)
            })
            .collect();
        let bbox = [e - 3000.0, n - 3000.0, e + 3000.0, n + 3000.0];
        let g = town_grid(
            &[Polygon::new(LineString::from(ring), vec![])],
            bbox,
            Crs::Utm32,
        );
        assert_eq!(g.crs, Crs::Utm32);
        assert!(at(&g, e, n) > 0);
    }

    #[test]
    fn ramps_are_clear_at_zero() {
        assert_eq!(town_ramp(0)[3], 0);
        assert_eq!(road_ramp(0)[3], 0);
        assert!(road_ramp(255)[3] > 0 && town_ramp(255)[3] > 0);
    }
}
