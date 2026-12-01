//! Request-scoped graph assembly from H3 cell files (ADR 0023).

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use h3o::CellIndex;

use crate::cellfile::{open_cell, Cell};
use crate::cells::{cells_covering, cells_within};
use crate::graph::{Graph, GraphWriter, LatLon};

#[derive(Debug, thiserror::Error)]
pub enum AssembleError {
    #[error("assemble I/O: {0}")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
}

pub fn assemble(cells: &[Cell]) -> Option<Graph> {
    assemble_cancellable(cells, &AtomicBool::new(false))
        .ok()
        .flatten()
}

pub fn assemble_cancellable(
    cells: &[Cell],
    cancel: &AtomicBool,
) -> Result<Option<Graph>, AssembleError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    let total_edges: usize = cells.iter().map(|c| c.graph.edge_count()).sum();
    if total_edges == 0 {
        return Ok(None);
    }

    let max_osm_date = cells.iter().map(|c| c.graph.osm_date()).max().unwrap_or(0);
    let mut w = GraphWriter::new(max_osm_date);
    if let Some(dem) = cells.iter().map(|c| c.graph.dem_source()).find(|&d| d != 0) {
        w.set_dem_source(dem);
    }

    let mut stitch_nodes: HashMap<u64, u32> = HashMap::new();
    let mut geom_buf: Vec<(f64, f64, f32)> = Vec::new();

    for cell in cells {
        if cancel.load(Ordering::Relaxed) {
            return Err(AssembleError::Cancelled);
        }
        let g = &cell.graph;
        let mut node_map = vec![u32::MAX; g.node_count()];

        for &(local, key) in &cell.boundary {
            let global = *stitch_nodes
                .entry(key)
                .or_insert_with(|| w.add_node(g.node(local), g.node_elev(local)));
            node_map[local as usize] = global;
        }
        for n in 0..g.node_count() as u32 {
            if node_map[n as usize] == u32::MAX {
                node_map[n as usize] = w.add_node(g.node(n), g.node_elev(n));
            }
        }

        for e in 0..g.edge_count() as u32 {
            if (e & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                return Err(AssembleError::Cancelled);
            }
            let from = node_map[g.edge_from(e) as usize];
            let to = node_map[g.edge_to(e) as usize];
            geom_buf.clear();
            geom_buf.extend(g.edge_geometry(e));
            w.add_edge(from, to, g.edge_attrs(e), &geom_buf);
        }

        for &anchor in g.anchors() {
            w.add_anchor(anchor.pos, anchor.kind, anchor.weight);
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    let bytes = w.finish();
    // Free the writer before allocating the packed graph so both do not coexist on the heap.
    drop(w);
    if cancel.load(Ordering::Relaxed) {
        return Err(AssembleError::Cancelled);
    }
    Ok(Some(
        Graph::from_bytes(bytes).expect("assembled graph is valid"),
    ))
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
    assemble_cancellable(&cells, cancel)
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
    use crate::graph::{EdgeAttrs, GraphWriter, Surface};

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
        let g = assemble(&[c0, c1]).expect("non-empty graph");
        assert_eq!(g.node_count(), expected_nodes);
        assert_eq!(g.edge_count(), expected_edges);
        assert_eq!(g.osm_date(), 150);
        assert_eq!(g.node_elev(0), first_boundary_elev);
        assert!(assemble(&[]).is_none());

        let cancel = std::sync::atomic::AtomicBool::new(true);
        assert!(matches!(
            assemble_cells_cancellable(tmp.path(), &ids, &cancel),
            Err(AssembleError::Cancelled)
        ));
    }
}
