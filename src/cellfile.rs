//! Cell files: partitioning a graph into H3 cells and reading/writing `<cell>.bin` (ADR 0023).
//!
//! Stored as `$DATA_DIR/cells/<res2 parent hex>/<cell hex>.bin`: 8-byte magic
//! `AYCELL01`, `u64` graph byte length, the packed `Graph` (format in `graph`),
//! padded to 8 bytes, then a `u32` boundary-node count and `(u32 local_node,
//! u64 stitch_key)` pairs sorted by local node id. Requests assemble the cells
//! they need by concatenating their columns (`Graph::concat`), renumbering the
//! stitched nodes.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use h3o::{CellIndex, Resolution};

use crate::cells::{cell_of, edge_cell, stitch_key};
use crate::graph::{Graph, GraphWriter};

const MAGIC: &[u8; 8] = b"AYCELL01";

pub struct Cell {
    pub graph: Graph,
    /// `(local_node, stitch_key)`, sorted by `local_node`.
    pub boundary: Vec<(u32, u64)>,
}

pub fn cell_path(dir: &Path, id: CellIndex) -> PathBuf {
    let parent = id.parent(Resolution::Two).expect("res5 has res2 parent");
    dir.join(format!("{parent:x}")).join(format!("{id:x}.bin"))
}

struct CellPart {
    writer: GraphWriter,
    node_map: HashMap<u32, u32>,
    boundary: Vec<(u32, u64)>,
}

impl CellPart {
    fn new(osm_date: i64, dem_source: u8) -> Self {
        let mut writer = GraphWriter::new(osm_date);
        writer.set_dem_source(dem_source);
        CellPart {
            writer,
            node_map: HashMap::new(),
            boundary: Vec::new(),
        }
    }

    fn local_node(&mut self, w: &GraphWriter, global: u32, is_boundary: bool) -> u32 {
        if let Some(&local) = self.node_map.get(&global) {
            return local;
        }
        let pos = w.node_pos(global);
        let elev = w.node_elev(global);
        let local = self.writer.add_node(pos, elev);
        self.writer.set_node_view(local, w.node_view(global));
        self.node_map.insert(global, local);
        if is_boundary {
            self.boundary.push((local, stitch_key(pos)));
        }
        local
    }
}

pub fn partition(
    w: &GraphWriter,
    keep: impl Fn(CellIndex) -> bool,
) -> BTreeMap<CellIndex, (GraphWriter, Vec<(u32, u64)>)> {
    let edge_count = w.edge_count();
    let mut edge_cells = Vec::with_capacity(edge_count);
    let mut node_first_cell: Vec<Option<CellIndex>> = vec![None; w.node_count()];
    let mut is_boundary = vec![false; w.node_count()];

    for e in 0..edge_count as u32 {
        let c = edge_cell(w, e);
        edge_cells.push(c);
        let (from, to) = w.edge_endpoints(e);
        for u in [from, to] {
            let slot = &mut node_first_cell[u as usize];
            match *slot {
                None => *slot = Some(c),
                Some(prev) if prev != c => is_boundary[u as usize] = true,
                Some(_) => {}
            }
        }
    }

    let mut parts: BTreeMap<CellIndex, CellPart> = BTreeMap::new();
    for (e_idx, &c) in edge_cells.iter().enumerate() {
        if !keep(c) {
            continue;
        }
        let e = e_idx as u32;
        let part = parts
            .entry(c)
            .or_insert_with(|| CellPart::new(w.osm_date(), w.dem_source()));
        let (from, to) = w.edge_endpoints(e);
        let local_from = part.local_node(w, from, is_boundary[from as usize]);
        let local_to = part.local_node(w, to, is_boundary[to as usize]);
        part.writer
            .add_edge(local_from, local_to, *w.edge_attrs(e), w.edge_geometry(e));
    }

    for &anchor in w.anchors() {
        let c = cell_of(anchor.pos);
        if let Some(part) = parts.get_mut(&c) {
            part.writer
                .add_anchor(anchor.pos, anchor.kind, anchor.weight);
        }
    }

    parts
        .into_iter()
        .map(|(id, mut part)| {
            part.boundary.sort_unstable_by_key(|&(n, _)| n);
            (id, (part.writer, part.boundary))
        })
        .collect()
}

pub fn write_cell(
    dir: &Path,
    id: CellIndex,
    w: &GraphWriter,
    boundary: &[(u32, u64)],
) -> io::Result<()> {
    let path = cell_path(dir, id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("bin.tmp");
    let graph_bytes = w.finish();
    let pad = (8 - (graph_bytes.len() % 8)) % 8;

    {
        let mut out = BufWriter::new(File::create(&tmp)?);
        out.write_all(MAGIC)?;
        out.write_all(&(graph_bytes.len() as u64).to_le_bytes())?;
        out.write_all(&graph_bytes)?;
        if pad > 0 {
            out.write_all(&[0u8; 8][..pad])?;
        }
        let count = u32::try_from(boundary.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many boundary nodes"))?;
        out.write_all(&count.to_le_bytes())?;
        for &(node, key) in boundary {
            out.write_all(&node.to_le_bytes())?;
            out.write_all(&key.to_le_bytes())?;
        }
        out.flush()?;
    }

    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn remove_cell(dir: &Path, id: CellIndex) -> io::Result<()> {
    match fs::remove_file(cell_path(dir, id)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn open_cell(dir: &Path, id: CellIndex) -> io::Result<Option<Cell>> {
    let file = match File::open(cell_path(dir, id)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    // SAFETY: read-only mmap; we rely on writers replacing files atomically via rename.
    let mmap = unsafe { memmap2::Mmap::map(&file)? };
    if mmap.len() < 16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "cell file truncated",
        ));
    }
    if &mmap[0..8] != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a trail-calc cell file (bad magic)",
        ));
    }
    let graph_len_u64 = u64::from_le_bytes(mmap[8..16].try_into().expect("8 bytes"));
    let graph_len = usize::try_from(graph_len_u64)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "cell graph length overflow"))?;
    let padded_len = graph_len
        .checked_next_multiple_of(8)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "cell graph length overflow"))?;
    let count_off = 16usize
        .checked_add(padded_len)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "cell file offset overflow"))?;
    let pairs_off = count_off
        .checked_add(4)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "cell file offset overflow"))?;
    if pairs_off > mmap.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "cell file truncated before boundary table",
        ));
    }
    let count =
        u32::from_le_bytes(mmap[count_off..pairs_off].try_into().expect("4 bytes")) as usize;
    let pairs_bytes = count
        .checked_mul(12)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "boundary count overflow"))?;
    let end = pairs_off
        .checked_add(pairs_bytes)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "boundary table overflow"))?;
    if end > mmap.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "cell file truncated in boundary table",
        ));
    }

    let mut boundary = Vec::with_capacity(count);
    for chunk in mmap[pairs_off..end].as_chunks::<12>().0 {
        let node = u32::from_le_bytes(chunk[0..4].try_into().expect("4 bytes"));
        let key = u64::from_le_bytes(chunk[4..12].try_into().expect("8 bytes"));
        boundary.push((node, key));
    }

    let graph = Graph::from_mmap_slice(mmap, 16, graph_len)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(Cell { graph, boundary }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::{cell_of, cut_at_cells, stitch_key};
    use crate::geodesy::haversine_m;
    use crate::graph::{AnchorKind, EdgeAttrs, LatLon, Surface};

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
    fn partition_round_trip() {
        let (a, b) = two_cell_endpoints();
        let mut w = GraphWriter::new(1_700_000_000);
        w.set_dem_source(1);
        let na = w.add_node(a, 500.0);
        let nb = w.add_node(b, 700.0);
        w.add_edge(
            na,
            nb,
            EdgeAttrs {
                length_m: haversine_m(a, b) as f32,
                surface: Surface::Gravel,
                sac: 1,
                ..Default::default()
            },
            &[(a.lat, a.lon, 500.0), (b.lat, b.lon, 700.0)],
        );
        w.add_anchor(a, AnchorKind::Peak, 1.0);
        cut_at_cells(&mut w);
        assert_eq!(w.edge_count(), 2);
        assert_eq!(w.node_count(), 3);
        let shared_pos = w.node_pos(2);
        let expected_key = stitch_key(shared_pos);

        let parts = partition(&w, |_| true);
        assert_eq!(parts.len(), 2);

        let tmp = tempfile::tempdir().unwrap();
        for (&id, (cw, boundary)) in &parts {
            assert_eq!(cw.edge_count(), 1);
            assert_eq!(cw.osm_date(), 1_700_000_000);
            assert_eq!(cw.dem_source(), 1);
            assert_eq!(boundary.len(), 1);
            assert_eq!(boundary[0].1, expected_key);
            write_cell(tmp.path(), id, cw, boundary).unwrap();
        }

        for (&id, (cw, boundary)) in &parts {
            let opened = open_cell(tmp.path(), id).unwrap().expect("cell exists");
            assert_eq!(opened.graph.edge_count(), cw.edge_count());
            assert_eq!(opened.graph.osm_date(), 1_700_000_000);
            assert_eq!(opened.graph.dem_source(), 1);
            assert_eq!(opened.boundary, *boundary);
            assert_eq!(opened.graph.anchors().len(), cw.anchors().len());
        }
    }

    #[test]
    fn missing_cell_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let id = cell_of(LatLon {
            lat: 47.3,
            lon: 9.09,
        });
        assert!(open_cell(tmp.path(), id).unwrap().is_none());
    }

    #[test]
    fn remove_missing_cell_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        let id = cell_of(LatLon {
            lat: 47.3,
            lon: 9.09,
        });
        remove_cell(tmp.path(), id).unwrap();
    }

    #[test]
    fn bad_magic_is_error() {
        let tmp = tempfile::tempdir().unwrap();
        let id = cell_of(LatLon {
            lat: 47.3,
            lon: 9.09,
        });
        let p = cell_path(tmp.path(), id);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"BADMAGIC0000000000000000").unwrap();
        let err = open_cell(tmp.path(), id)
            .err()
            .expect("bad magic must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn truncated_cell_is_error() {
        let tmp = tempfile::tempdir().unwrap();
        let id = cell_of(LatLon {
            lat: 47.3,
            lon: 9.09,
        });
        let p = cell_path(tmp.path(), id);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"AYCELL01\x40\x00\x00\x00\x00\x00\x00\x00").unwrap();
        let err = open_cell(tmp.path(), id)
            .err()
            .expect("truncated file must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
