//! Request-scoped graph assembly from H3 cell files (ADR 0023).

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use h3o::CellIndex;

use crate::cellfile::{open_cell, Cell};
use crate::cells::{cells_covering, cells_within};
use crate::graph::{Graph, LatLon};

#[derive(Debug, thiserror::Error)]
pub enum AssembleError {
    #[error("assemble I/O: {0}")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
}

pub fn assemble(cells: Vec<Cell>) -> Option<Graph> {
    assemble_cancellable(cells, &AtomicBool::new(false))
        .ok()
        .flatten()
}

pub fn assemble_cancellable(
    cells: Vec<Cell>,
    cancel: &AtomicBool,
) -> Result<Option<Graph>, AssembleError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    let total_edges: usize = cells.iter().map(|c| c.graph.edge_count()).sum();
    if total_edges == 0 {
        return Ok(None);
    }

    let mut stitch_nodes: HashMap<u64, u32> = HashMap::new();
    let mut nodes = 0u32;
    let mut maps = Vec::with_capacity(cells.len());
    for cell in &cells {
        if cancel.load(Ordering::Relaxed) {
            return Err(AssembleError::Cancelled);
        }
        let mut node_map = vec![u32::MAX; cell.graph.node_count()];
        // Boundary nodes first, then the rest in order: the ids the staged writer gave.
        for &(local, key) in &cell.boundary {
            node_map[local as usize] = *stitch_nodes.entry(key).or_insert_with(|| {
                nodes += 1;
                nodes - 1
            });
        }
        for slot in &mut node_map {
            if *slot == u32::MAX {
                *slot = nodes;
                nodes += 1;
            }
        }
        maps.push(node_map);
    }
    let graphs = cells.into_iter().map(|c| c.graph).collect();
    Graph::concat(graphs, &maps, nodes as usize, cancel)
        .map(Some)
        .ok_or(AssembleError::Cancelled)
}

pub fn assemble_cells(dir: &Path, ids: &[CellIndex]) -> io::Result<Option<Graph>> {
    match assemble_cells_cancellable(dir, ids, &AtomicBool::new(false)) {
        Ok(g) => Ok(g),
        Err(AssembleError::Io(e)) => Err(e),
        Err(AssembleError::Cancelled) => unreachable!("cancellation flag is false"),
    }
}

pub fn assemble_cells_cancellable(
    dir: &Path,
    ids: &[CellIndex],
    cancel: &AtomicBool,
) -> Result<Option<Graph>, AssembleError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    let mut seen = HashSet::with_capacity(ids.len());
    let mut cells = Vec::new();
    for &id in ids {
        if cancel.load(Ordering::Relaxed) {
            return Err(AssembleError::Cancelled);
        }
        if !seen.insert(id) {
            continue;
        }
        if let Some(cell) = open_cell(dir, id)? {
            cells.push(cell);
        }
    }
    assemble_cancellable(cells, cancel)
}

pub fn assemble_around(dir: &Path, center: LatLon, radius_m: f64) -> io::Result<Option<Graph>> {
    match assemble_around_cancellable(dir, center, radius_m, &AtomicBool::new(false)) {
        Ok(g) => Ok(g),
        Err(AssembleError::Io(e)) => Err(e),
        Err(AssembleError::Cancelled) => unreachable!("cancellation flag is false"),
    }
}

pub fn assemble_around_cancellable(
    dir: &Path,
    center: LatLon,
    radius_m: f64,
    cancel: &AtomicBool,
) -> Result<Option<Graph>, AssembleError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    let ids = cells_within(center, radius_m);
    assemble_cells_cancellable(dir, &ids, cancel)
}

pub fn assemble_covering(dir: &Path, ring: &[LatLon]) -> io::Result<Option<Graph>> {
    let ids = cells_covering(ring);
    assemble_cells(dir, &ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cellfile::{open_cell, partition, write_cell};
    use crate::cells::{cell_of, cut_at_cells};
    use crate::geodesy::haversine_m;
    use crate::graph::{AnchorKind, EdgeAttrs, GraphWriter, Surface};

    fn two_cell_endpoints() -> (LatLon, LatLon) {
        let a = LatLon {
            lat: 47.3,
            lon: 9.09,
        };
        let ca = cell_of(a);
        for step in 1..200 {
            let b = LatLon {
                lat: a.lat + step as f64 * 0.002,
                lon: a.lon + step as f64 * 0.003,
            };
            if cell_of(b) != ca {
                return (a, b);
            }
        }
        panic!("could not find adjacent cell");
    }

    #[test]
    fn assemble_merges_boundary_nodes() {
        let (a, b) = two_cell_endpoints();
        let mut w = GraphWriter::new(100);
        let na = w.add_node(a, 500.0);
        let nb = w.add_node(b, 700.0);
        w.add_edge(
            na,
            nb,
            EdgeAttrs {
                length_m: haversine_m(a, b) as f32,
                surface: Surface::Gravel,
                ..Default::default()
            },
            &[(a.lat, a.lon, 500.0), (b.lat, b.lon, 700.0)],
        );
        cut_at_cells(&mut w);
        let parts = partition(&w, |_| true);
        assert_eq!(parts.len(), 2);

        let tmp = tempfile::tempdir().unwrap();
        let mut ids = Vec::new();
        for (idx, (&id, (cw, boundary))) in parts.iter().enumerate() {
            let mut cw2 = GraphWriter::new(100 + (idx as i64) * 50);
            for n in 0..cw.node_count() as u32 {
                cw2.add_node(cw.node_pos(n), cw.node_elev(n) + (idx as f32) * 10.0);
            }
            for e in 0..cw.edge_count() as u32 {
                let (from, to) = cw.edge_endpoints(e);
                cw2.add_edge(from, to, *cw.edge_attrs(e), cw.edge_geometry(e));
            }
            write_cell(tmp.path(), id, &cw2, boundary).unwrap();
            ids.push(id);
        }

        let c0 = open_cell(tmp.path(), ids[0]).unwrap().unwrap();
        let c1 = open_cell(tmp.path(), ids[1]).unwrap().unwrap();
        let expected_nodes = c0.graph.node_count() + c1.graph.node_count() - 1;
        let expected_edges = c0.graph.edge_count() + c1.graph.edge_count();
        let first_boundary_elev = c0.graph.node_elev(c0.boundary[0].0);
        let g = assemble(vec![c0, c1]).expect("non-empty graph");
        assert_eq!(g.node_count(), expected_nodes);
        assert_eq!(g.edge_count(), expected_edges);
        assert_eq!(g.osm_date(), 150);
        assert_eq!(g.node_elev(0), first_boundary_elev);
        assert!(assemble(vec![]).is_none());

        let cancel = std::sync::atomic::AtomicBool::new(true);
        assert!(matches!(
            assemble_cells_cancellable(tmp.path(), &ids, &cancel),
            Err(AssembleError::Cancelled)
        ));
    }

    /// The old staged path, kept as the reference for `assemble`.
    fn assemble_staged(cells: &[Cell]) -> Graph {
        let mut w = GraphWriter::new(cells.iter().map(|c| c.graph.osm_date()).max().unwrap());
        if let Some(dem) = cells.iter().map(|c| c.graph.dem_source()).find(|&d| d != 0) {
            w.set_dem_source(dem);
        }
        let mut stitch: HashMap<u64, u32> = HashMap::new();
        for cell in cells {
            let g = &cell.graph;
            let mut map = vec![u32::MAX; g.node_count()];
            for &(local, key) in &cell.boundary {
                map[local as usize] = *stitch.entry(key).or_insert_with(|| {
                    let n = w.add_node(g.node(local), g.node_elev(local));
                    w.set_node_view(n, g.node_view(local));
                    n
                });
            }
            for (n, slot) in map.iter_mut().enumerate() {
                if *slot == u32::MAX {
                    *slot = w.add_node(g.node(n as u32), g.node_elev(n as u32));
                    w.set_node_view(*slot, g.node_view(n as u32));
                }
            }
            for e in 0..g.edge_count() as u32 {
                let geom: Vec<_> = g.edge_geometry(e).collect();
                w.add_edge(
                    map[g.edge_from(e) as usize],
                    map[g.edge_to(e) as usize],
                    g.edge_attrs(e),
                    &geom,
                );
            }
            for a in g.anchors() {
                w.add_anchor(a.pos, a.kind, a.weight);
            }
        }
        Graph::from_bytes(w.finish()).unwrap()
    }

    /// A 14 x 14 lattice (~3 km spacing) spanning several res-5 cells, written as cell files.
    fn lattice_cells(dir: &Path) -> Vec<CellIndex> {
        let mut w = GraphWriter::new(100);
        w.set_dem_source(3);
        let (lat0, lon0, d) = (47.2, 8.9, 0.027);
        let k = 14;
        let id = |i: usize, j: usize| (i * k + j) as u32;
        for i in 0..k {
            for j in 0..k {
                let p = LatLon {
                    lat: lat0 + i as f64 * d,
                    lon: lon0 + j as f64 * d * 1.4,
                };
                let n = w.add_node(p, 400.0 + (i * 7 + j * 3) as f32);
                w.set_node_view(n, (1 + i * 3 + j) as u8);
            }
        }
        for i in 0..k {
            for j in 0..k {
                for (di, dj) in [(0, 1), (1, 0)] {
                    let (i2, j2) = (i + di, j + dj);
                    if i2 >= k || j2 >= k {
                        continue;
                    }
                    let (a, b) = (w.node_pos(id(i, j)), w.node_pos(id(i2, j2)));
                    // A kinked middle vertex so edges have more than one segment.
                    let mid = (
                        0.5 * (a.lat + b.lat) + 0.002,
                        0.5 * (a.lon + b.lon) - 0.001,
                        500.0,
                    );
                    let attrs = EdgeAttrs {
                        length_m: haversine_m(a, b) as f32,
                        surface: if (i + j) % 2 == 0 {
                            Surface::Gravel
                        } else {
                            Surface::Paved
                        },
                        sac: ((i + j) % 4) as u8,
                        gain: (i * 3) as i16,
                        view: (10 + i + 2 * j) as u8,
                        ..Default::default()
                    };
                    w.add_edge(
                        id(i, j),
                        id(i2, j2),
                        attrs,
                        &[(a.lat, a.lon, 410.0), mid, (b.lat, b.lon, 420.0)],
                    );
                }
            }
        }
        w.add_anchor(
            LatLon {
                lat: 47.3,
                lon: 9.0,
            },
            AnchorKind::Peak,
            2.0,
        );
        w.add_anchor(
            LatLon {
                lat: 47.45,
                lon: 9.2,
            },
            AnchorKind::Viewpoint,
            1.0,
        );
        cut_at_cells(&mut w);
        let parts = partition(&w, |_| true);
        assert!(parts.len() >= 4, "lattice spans {} cells", parts.len());
        for (&id, (cw, boundary)) in &parts {
            write_cell(dir, id, cw, boundary).unwrap();
        }
        parts.keys().copied().collect()
    }

    #[test]
    fn assemble_matches_staged_reference() {
        let tmp = tempfile::tempdir().unwrap();
        let ids = lattice_cells(tmp.path());
        let open = || -> Vec<Cell> {
            ids.iter()
                .map(|&id| open_cell(tmp.path(), id).unwrap().unwrap())
                .collect()
        };
        let want = assemble_staged(&open());
        let got = assemble(open()).unwrap();

        assert_eq!(
            (got.node_count(), got.edge_count()),
            (want.node_count(), want.edge_count())
        );
        assert_eq!(
            (got.osm_date(), got.dem_source(), got.bbox()),
            (want.osm_date(), want.dem_source(), want.bbox())
        );
        for n in 0..want.node_count() as u32 {
            assert_eq!(
                (got.node(n), got.node_elev(n), got.node_view(n)),
                (want.node(n), want.node_elev(n), want.node_view(n)),
                "node {n}"
            );
            assert_eq!(
                got.neighbors(n).collect::<Vec<_>>(),
                want.neighbors(n).collect::<Vec<_>>(),
                "adj {n}"
            );
        }
        for e in 0..want.edge_count() as u32 {
            assert_eq!(
                (got.edge_from(e), got.edge_to(e)),
                (want.edge_from(e), want.edge_to(e)),
                "edge {e}"
            );
            assert_eq!(got.edge_attrs(e), want.edge_attrs(e), "attrs {e}");
            assert_eq!(
                got.edge_geometry(e).collect::<Vec<_>>(),
                want.edge_geometry(e).collect::<Vec<_>>(),
                "geom {e}"
            );
        }
        assert_eq!(got.anchors(), want.anchors());
        assert!(got.has_view());
        assert!((0..got.node_count() as u32).any(|n| got.node_view(n) > 0));

        let bb = want.bbox();
        let mut hits = 0;
        for i in 0..60 {
            for j in 0..60 {
                let p = LatLon {
                    lat: bb.min_lat + (bb.max_lat - bb.min_lat) * i as f64 / 59.0,
                    lon: bb.min_lon + (bb.max_lon - bb.min_lon) * j as f64 / 59.0,
                };
                let (g, w) = (got.snap(p), want.snap(p));
                assert_eq!(g.map(|s| s.edge), w.map(|s| s.edge), "snap at {p:?}");
                if let (Some(g), Some(w)) = (g, w) {
                    assert!(
                        (g.dist_m - w.dist_m).abs() < 1e-3 && (g.t - w.t).abs() < 1e-5,
                        "snap at {p:?}"
                    );
                    hits += 1;
                }
            }
        }
        assert!(hits > 100, "only {hits} snaps landed");
    }
}
