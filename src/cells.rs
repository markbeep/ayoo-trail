//! H3 resolution-5 cell math and cutting ways at cell edges (ADR 0023).

use geo::{LineString, MultiPolygon, Polygon};
use h3o::geom::{ContainmentMode, TilerBuilder};
use h3o::{CellIndex, LatLng, Resolution};

use crate::geodesy::{haversine_m, polyline_length_m, EARTH_RADIUS_M};
use crate::graph::{GraphWriter, LatLon, StagedEdge};

pub const RES: Resolution = Resolution::Five;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

pub fn cell_of(p: LatLon) -> CellIndex {
    LatLng::new(p.lat, p.lon)
        .expect("valid lat/lon")
        .to_cell(RES)
}

pub fn cells_within(center: LatLon, radius_m: f64) -> Vec<CellIndex> {
    if radius_m <= 0.0 {
        return vec![cell_of(center)];
    }
    const N: usize = 64;
    // Circumscribe the circle so every point inside or on the circle lies inside the polygon.
    let r = radius_m / (std::f64::consts::PI / N as f64).cos();
    let d = r / EARTH_RADIUS_M;
    let lat1 = center.lat.to_radians();
    let lon1 = center.lon.to_radians();
    let (sin_lat1, cos_lat1) = lat1.sin_cos();
    let (sin_d, cos_d) = d.sin_cos();

    let mut ring = Vec::with_capacity(N);
    for i in 0..N {
        let th = 2.0 * std::f64::consts::PI * (i as f64) / (N as f64);
        let sin_lat2 = (sin_lat1 * cos_d + cos_lat1 * sin_d * th.cos()).clamp(-1.0, 1.0);
        let lat2 = sin_lat2.asin();
        let lon2 = lon1 + (th.sin() * sin_d * cos_lat1).atan2(cos_d - sin_lat1 * sin_lat2);
        ring.push(LatLon {
            lat: lat2.to_degrees(),
            lon: lon2.to_degrees(),
        });
    }
    let mut cells = cells_covering(&ring);
    let c = cell_of(center);
    if let Err(pos) = cells.binary_search(&c) {
        cells.insert(pos, c);
    }
    cells
}

pub fn cells_covering(ring: &[LatLon]) -> Vec<CellIndex> {
    if ring.len() < 3 {
        return Vec::new();
    }
    let coords: Vec<(f64, f64)> = ring.iter().map(|p| (p.lon, p.lat)).collect();
    let poly = Polygon::new(LineString::from(coords), Vec::new());
    let mut tiler = TilerBuilder::new(RES)
        .containment_mode(ContainmentMode::IntersectsBoundary)
        .build();
    tiler.add(poly).expect("valid polygon");
    let mut cells: Vec<CellIndex> = tiler.into_coverage().collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

pub fn cells_covering_multipolygon(mp: &MultiPolygon<f64>) -> Vec<CellIndex> {
    if mp.0.is_empty() {
        return Vec::new();
    }
    let mut tiler = TilerBuilder::new(RES)
        .containment_mode(ContainmentMode::IntersectsBoundary)
        .build();
    tiler
        .add_batch(mp.0.iter().cloned())
        .expect("valid multipolygon");
    let mut cells: Vec<CellIndex> = tiler.into_coverage().collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// Deterministic 64-bit FNV-1a hash of the exact coordinate bit representation.
pub fn stitch_key(p: LatLon) -> u64 {
    let mut h = FNV_OFFSET;
    for b in p
        .lat
        .to_bits()
        .to_le_bytes()
        .into_iter()
        .chain(p.lon.to_bits().to_le_bytes())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Cell of the edge's polyline arc-length midpoint (falls back to first vertex if length is 0).
pub fn edge_cell(w: &GraphWriter, e: u32) -> CellIndex {
    let geom = w.edge_geometry(e);
    if geom.is_empty() {
        return cell_of(w.node_pos(w.edge_endpoints(e).0));
    }
    if geom.len() == 1 {
        return cell_of(LatLon {
            lat: geom[0].0,
            lon: geom[0].1,
        });
    }
    let total = polyline_length_m(geom.iter().copied());
    if total <= 0.0 {
        return cell_of(LatLon {
            lat: geom[0].0,
            lon: geom[0].1,
        });
    }
    let half = 0.5 * total;
    let mut acc = 0.0;
    for seg in geom.windows(2) {
        let p0 = LatLon {
            lat: seg[0].0,
            lon: seg[0].1,
        };
        let p1 = LatLon {
            lat: seg[1].0,
            lon: seg[1].1,
        };
        let seg_len = haversine_m(p0, p1);
        if acc + seg_len >= half {
            let t = ((half - acc) / seg_len).clamp(0.0, 1.0);
            return cell_of(LatLon {
                lat: p0.lat + t * (p1.lat - p0.lat),
                lon: p0.lon + t * (p1.lon - p0.lon),
            });
        }
        acc += seg_len;
    }
    let last = geom[geom.len() - 1];
    cell_of(LatLon {
        lat: last.0,
        lon: last.1,
    })
}

fn same_pt(a: (f64, f64, f32), b: (f64, f64, f32)) -> bool {
    a.0.to_bits() == b.0.to_bits() && a.1.to_bits() == b.1.to_bits()
}

/// Compute cell boundary crossing points along segment `(a, b)` in order from `a` to `b`.
/// Orients `(lo, hi)` lexicographically on `(lat.to_bits(), lon.to_bits())` before finding
/// all crossings so multi-cell cuts are identical regardless of segment direction.
fn segment_crossings(a: (f64, f64, f32), b: (f64, f64, f32)) -> Vec<(f64, f64, f32)> {
    if cell_of(LatLon { lat: a.0, lon: a.1 }) == cell_of(LatLon { lat: b.0, lon: b.1 }) {
        return Vec::new();
    }
    let key_a = (a.0.to_bits(), a.1.to_bits());
    let key_b = (b.0.to_bits(), b.1.to_bits());
    let swapped = key_b < key_a;
    let (p0, p1) = if swapped { (b, a) } else { (a, b) };

    let interp = |t: f64| -> (f64, f64, f32) {
        if t == 1.0 {
            p1
        } else {
            (
                p0.0 + t * (p1.0 - p0.0),
                p0.1 + t * (p1.1 - p0.1),
                p0.2 + (t as f32) * (p1.2 - p0.2),
            )
        }
    };

    let end_cell = cell_of(LatLon {
        lat: p1.0,
        lon: p1.1,
    });
    let mut crossings = Vec::new();
    let mut t_start = 0.0_f64;
    let mut c_lo = cell_of(LatLon {
        lat: p0.0,
        lon: p0.1,
    });

    while c_lo != end_cell {
        let mut t_lo = t_start;
        let mut t_hi = 1.0_f64;
        for _ in 0..52 {
            let t_mid = 0.5 * (t_lo + t_hi);
            let mid = interp(t_mid);
            if cell_of(LatLon {
                lat: mid.0,
                lon: mid.1,
            }) == c_lo
            {
                t_lo = t_mid;
            } else {
                t_hi = t_mid;
            }
        }
        let cut = interp(t_hi);
        crossings.push(cut);
        t_start = t_hi;
        c_lo = cell_of(LatLon {
            lat: cut.0,
            lon: cut.1,
        });
    }

    if swapped {
        crossings.reverse();
    }
    crossings
}

/// Splits every edge whose geometry crosses one or more cell boundaries.
/// Returns a `Vec<u32>` of length `w.edge_count()` mapping each resulting edge id
/// to its original edge id before cutting.
pub fn cut_at_cells(w: &mut GraphWriter) -> Vec<u32> {
    let orig_count = w.edge_count();
    let mut new_edges = Vec::with_capacity(orig_count);
    let mut origin = Vec::with_capacity(orig_count);

    for orig_id in 0..orig_count as u32 {
        let (from, to) = w.edge_endpoints(orig_id);
        let attrs = *w.edge_attrs(orig_id);
        let geom = w.edge_geometry(orig_id).to_vec();

        if geom.len() < 2 {
            new_edges.push(StagedEdge {
                from,
                to,
                attrs,
                geometry: geom,
            });
            origin.push(orig_id);
            continue;
        }

        let last_idx = geom.len() - 1;
        let mut pts: Vec<((f64, f64, f32), bool)> = Vec::with_capacity(geom.len());
        pts.push((geom[0], false));

        for (i, seg) in geom.windows(2).enumerate() {
            let is_last_seg = i + 1 == last_idx;
            for c in segment_crossings(seg[0], seg[1]) {
                // Skip cuts that land right on the edge's existing endpoints.
                if (pts.len() == 1 && same_pt(c, pts[0].0))
                    || (is_last_seg && same_pt(c, geom[last_idx]))
                {
                    continue;
                }
                if let Some(last) = pts.last_mut() {
                    if same_pt(c, last.0) {
                        last.1 = true;
                        continue;
                    }
                }
                pts.push((c, true));
            }
            if !same_pt(seg[1], pts.last().expect("non-empty").0) {
                pts.push((seg[1], false));
            }
        }

        let has_cuts = pts.len() >= 3 && pts[1..pts.len() - 1].iter().any(|&(_, is_cut)| is_cut);
        if !has_cuts {
            new_edges.push(StagedEdge {
                from,
                to,
                attrs,
                geometry: geom,
            });
            origin.push(orig_id);
            continue;
        }

        let total_geom_len = polyline_length_m(geom.iter().copied());
        let mut sub_start = 0usize;
        let mut cur_from = from;
        let mut pieces: Vec<StagedEdge> = Vec::new();

        for i in 1..pts.len() {
            let is_end = i == pts.len() - 1;
            if !pts[i].1 && !is_end {
                continue;
            }
            let sub_to = if is_end {
                to
            } else {
                let p = pts[i].0;
                w.add_node(LatLon { lat: p.0, lon: p.1 }, p.2)
            };
            let sub_geom: Vec<(f64, f64, f32)> =
                pts[sub_start..=i].iter().map(|&(p, _)| p).collect();
            pieces.push(StagedEdge {
                from: cur_from,
                to: sub_to,
                attrs,
                geometry: sub_geom,
            });
            cur_from = sub_to;
            sub_start = i;
        }

        let n_pieces = pieces.len() as f32;
        for mut piece in pieces {
            piece.attrs.length_m = if total_geom_len > 0.0 {
                let sub_len = polyline_length_m(piece.geometry.iter().copied());
                attrs.length_m * (sub_len / total_geom_len) as f32
            } else {
                attrs.length_m / n_pieces
            };
            new_edges.push(piece);
            origin.push(orig_id);
        }
    }

    w.replace_edges(new_edges);
    origin
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geodesy::haversine_m;
    use crate::graph::{EdgeAttrs, Surface};

    #[test]
    fn cells_within_covers_circle() {
        let center = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        let radius_m = 10_000.0;
        let cells = cells_within(center, radius_m);
        assert!(!cells.is_empty());
        assert!(cells.windows(2).all(|w| w[0] < w[1]));

        // Sample points across the disk (varying radius and bearing) and verify each maps to a returned cell.
        let m_lat = 111_195.0;
        let m_lon = m_lat * center.lat.to_radians().cos();
        for r_frac in [0.0, 0.25, 0.5, 0.75, 0.999] {
            let r = radius_m * r_frac;
            for deg in (0..360).step_by(10) {
                let th = (deg as f64).to_radians();
                let p = LatLon {
                    lat: center.lat + (r * th.cos()) / m_lat,
                    lon: center.lon + (r * th.sin()) / m_lon,
                };
                if haversine_m(center, p) <= radius_m {
                    let c = cell_of(p);
                    assert!(
                        cells.binary_search(&c).is_ok(),
                        "point {p:?} at r={r} deg={deg} in cell {c} missing from cells_within"
                    );
                }
            }
        }
    }

    /// Find two endpoints in distinct adjacent cells, and a third point in a 3rd cell along the same line.
    fn two_and_three_cell_points() -> (LatLon, LatLon, LatLon) {
        let a = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        let c_a = cell_of(a);
        // Step ~15 km north-east until we hit a second cell and then a third cell.
        let mut b = None;
        let mut c = None;
        for step in 1..200 {
            let p = LatLon {
                lat: a.lat + step as f64 * 0.002,
                lon: a.lon + step as f64 * 0.003,
            };
            let cell = cell_of(p);
            if b.is_none() && cell != c_a {
                b = Some(p);
            } else if let Some(pb) = b {
                if cell != c_a && cell != cell_of(pb) {
                    c = Some(p);
                    break;
                }
            }
        }
        (a, b.expect("2nd cell"), c.expect("3rd cell"))
    }

    #[test]
    fn cut_splits_crossing_edge() {
        let (a, b, _) = two_and_three_cell_points();
        let orig_len = haversine_m(a, b) as f32;
        let mut w = GraphWriter::new(0);
        let na = w.add_node(a, 500.0);
        let nb = w.add_node(b, 700.0);
        let attrs = EdgeAttrs {
            length_m: orig_len,
            surface: Surface::Gravel,
            sac: 2,
            ..Default::default()
        };
        w.add_edge(
            na,
            nb,
            attrs,
            &[(a.lat, a.lon, 500.0), (b.lat, b.lon, 700.0)],
        );

        let origin = cut_at_cells(&mut w);
        assert_eq!(w.edge_count(), 2);
        assert_eq!(w.node_count(), 3);
        assert_eq!(origin, vec![0, 0]);

        let sum_len: f32 = (0..2).map(|e| w.edge_attrs(e).length_m).sum();
        assert!(
            (sum_len - orig_len).abs() < 0.01,
            "sum_len={sum_len} orig={orig_len}"
        );

        let c0 = edge_cell(&w, 0);
        let c1 = edge_cell(&w, 1);
        assert_ne!(c0, c1);

        for e in 0..2 {
            let ec = edge_cell(&w, e);
            for seg in w.edge_geometry(e).windows(2) {
                let mid = LatLon {
                    lat: 0.5 * (seg[0].0 + seg[1].0),
                    lon: 0.5 * (seg[0].1 + seg[1].1),
                };
                assert_eq!(
                    cell_of(mid),
                    ec,
                    "segment midpoint on edge {e} not in edge_cell"
                );
            }
        }
    }

    #[test]
    fn cut_point_is_direction_independent() {
        let (a, b, c) = two_and_three_cell_points();
        for (p, q, expected_edges) in [(a, b, 2usize), (a, c, 3usize)] {
            let mut w_ab = GraphWriter::new(0);
            let n0 = w_ab.add_node(p, 500.0);
            let n1 = w_ab.add_node(q, 800.0);
            let attrs = EdgeAttrs {
                length_m: haversine_m(p, q) as f32,
                ..Default::default()
            };
            w_ab.add_edge(
                n0,
                n1,
                attrs,
                &[(p.lat, p.lon, 500.0), (q.lat, q.lon, 800.0)],
            );
            cut_at_cells(&mut w_ab);

            let mut w_ba = GraphWriter::new(0);
            let m0 = w_ba.add_node(q, 800.0);
            let m1 = w_ba.add_node(p, 500.0);
            w_ba.add_edge(
                m0,
                m1,
                attrs,
                &[(q.lat, q.lon, 800.0), (p.lat, p.lon, 500.0)],
            );
            cut_at_cells(&mut w_ba);

            assert_eq!(w_ab.edge_count(), expected_edges);
            assert_eq!(w_ba.edge_count(), expected_edges);

            // Cut nodes are nodes 2..node_count(), in traversal order for w_ab and reverse for w_ba.
            let cuts_ab: Vec<(u64, u64)> = (2..w_ab.node_count() as u32)
                .map(|n| {
                    let pos = w_ab.node_pos(n);
                    (pos.lat.to_bits(), pos.lon.to_bits())
                })
                .collect();
            let mut cuts_ba: Vec<(u64, u64)> = (2..w_ba.node_count() as u32)
                .map(|n| {
                    let pos = w_ba.node_pos(n);
                    (pos.lat.to_bits(), pos.lon.to_bits())
                })
                .collect();
            cuts_ba.reverse();
            assert_eq!(cuts_ab, cuts_ba);
        }
    }

    #[test]
    fn stitch_key_is_deterministic() {
        let p = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        assert_eq!(stitch_key(p), stitch_key(p));
        assert_eq!(stitch_key(p), 0xdadd_5680_0deb_8542);
    }

    #[test]
    fn cut_handles_degenerate_zero_length_edge() {
        let a = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        let mut w = GraphWriter::new(0);
        let na = w.add_node(a, 500.0);
        let nb = w.add_node(a, 500.0);
        w.add_edge(
            na,
            nb,
            EdgeAttrs::default(),
            &[(a.lat, a.lon, 500.0), (a.lat, a.lon, 500.0)],
        );
        let origin = cut_at_cells(&mut w);
        assert_eq!(w.edge_count(), 1);
        assert_eq!(origin, vec![0]);
    }

    #[test]
    fn cells_covering_and_multipolygon_cover_expected_cells() {
        let p = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        let ring = [
            LatLon {
                lat: p.lat - 0.1,
                lon: p.lon - 0.1,
            },
            LatLon {
                lat: p.lat - 0.1,
                lon: p.lon + 0.1,
            },
            LatLon {
                lat: p.lat + 0.1,
                lon: p.lon + 0.1,
            },
            LatLon {
                lat: p.lat + 0.1,
                lon: p.lon - 0.1,
            },
        ];
        let cells = cells_covering(&ring);
        assert!(cells.binary_search(&cell_of(p)).is_ok());

        let mp = MultiPolygon::new(vec![Polygon::new(
            LineString::from(ring.iter().map(|q| (q.lon, q.lat)).collect::<Vec<_>>()),
            Vec::new(),
        )]);
        assert_eq!(cells_covering_multipolygon(&mp), cells);
    }
}
