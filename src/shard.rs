//! Country shards (ADR 0021): one graph and its optional grids per `$DATA_DIR/<name>/`.
//! A request runs on the shard that snaps its start closest; routes never cross shards.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use crate::cost::Profile;
use crate::graph::{Graph, LatLon};
use crate::transit::Transit;
use crate::view::ViewGrid;

pub struct Shard {
    pub name: String,
    pub graph: Arc<Graph>,
    pub view: Option<Arc<ViewGrid>>,
    pub town: Option<Arc<ViewGrid>>,
    pub roads: Option<Arc<ViewGrid>>,
    pub transit: Option<Arc<Transit>>,
}

/// One shard per subdirectory of `data` holding `graph.bin`, sorted by name. A `graph.bin`
/// directly in `data` is ignored; a missing `data` gives no shards.
pub fn load_shards(data: &Path) -> io::Result<Vec<Shard>> {
    let mut dirs = match std::fs::read_dir(data) {
        Ok(rd) => rd
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<Vec<_>>>()?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e),
    };
    dirs.retain(|d| d.join("graph.bin").is_file());
    dirs.sort();
    dirs.iter().map(|d| load(d)).collect()
}

fn load(dir: &Path) -> io::Result<Shard> {
    let name = dir
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    // Optional grids: view (D100), town and roads (ADR 0019); each missing one only warns.
    let grid = |file: &str| match ViewGrid::open(&dir.join(file)) {
        Ok(v) => Some(Arc::new(v)),
        Err(e) => {
            tracing::warn!(shard = %name, error = %e, "no {file}, running without it");
            None
        }
    };
    let (view, town, roads) = (grid("view.bin"), grid("town.bin"), grid("roads.bin"));
    // Optional (ADR 0002): without it the shard's travel origins get no stations.
    let transit = match Transit::open(&dir.join("transit.bin")) {
        Ok(t) => {
            tracing::info!(shard = %name, stations = t.stations.len(), connections = t.conns.len(), date = t.date, "transit loaded");
            Some(Arc::new(t))
        }
        Err(e) => {
            tracing::warn!(shard = %name, error = %e, "no transit.bin, running without travel times");
            None
        }
    };
    let path = dir.join("graph.bin");
    let t = Instant::now();
    let g = Graph::open(&path)
        .map_err(|e| io::Error::other(format!("cannot open {}: {e}", path.display())))?;
    // Label now, not on the first request: the client's default has the swisstopo filter on.
    g.main_component(
        Profile {
            tlm_only: true,
            ..Profile::default()
        }
        .access(),
    );
    if let Some(v) = &view {
        g.set_view(&[v.as_ref()]); // before the routing records are packed
    }
    if g.edge_count() > 0 {
        g.hot_edge(0); // pack the routing records now too
    }
    tracing::info!(shard = %name, nodes = g.node_count(), edges = g.edge_count(), elapsed = ?t.elapsed(), "graph loaded");
    Ok(Shard {
        name,
        graph: Arc::new(g),
        view,
        town,
        roads,
        transit,
    })
}

/// Overlapping extracts snap the same edge with float noise, so such near-ties go by name order.
const TIE_M: f32 = 1.0;

/// The shard whose graph snaps `p` closest; snaps within `TIE_M` of the best tie and go to the
/// first shard. None if no shard snaps it.
// shortcut: uses the unfiltered `Graph::snap`, not `snap_start` with the profile's access
// filters, so a way the profile cannot use can win the pick; matters only at borders, where
// two extracts overlap. Snap with the request's access filters if border picks go wrong.
pub fn pick(shards: &[Shard], p: LatLon) -> Option<&Shard> {
    let d: Vec<_> = shards
        .iter()
        .map(|s| s.graph.snap(p).map(|x| x.dist_m))
        .collect();
    let best = d.iter().flatten().copied().reduce(f32::min)?;
    shards
        .iter()
        .zip(&d)
        .find(|(_, x)| x.is_some_and(|x| x <= best + TIE_M))
        .map(|(s, _)| s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeAttrs, GraphWriter};

    /// One ~76 m edge along latitude `lat` from lon 7.4 to 7.401.
    fn shard(name: &str, lat: f64) -> Shard {
        let mut w = GraphWriter::new(0);
        let a = w.add_node(LatLon { lat, lon: 7.4 }, 500.0);
        let b = w.add_node(LatLon { lat, lon: 7.401 }, 500.0);
        let attrs = EdgeAttrs {
            length_m: 76.0,
            ..Default::default()
        };
        w.add_edge(a, b, attrs, &[(lat, 7.4, 500.0), (lat, 7.401, 500.0)]);
        Shard {
            name: name.into(),
            graph: Arc::new(Graph::from_bytes(w.finish()).unwrap()),
            view: None,
            town: None,
            roads: None,
            transit: None,
        }
    }

    #[test]
    fn pick_prefers_nearest_snap() {
        // The point is ~56 m from the first edge and ~22 m from the second.
        let shards = [shard("a", 46.9), shard("b", 46.9007)];
        let p = LatLon {
            lat: 46.9005,
            lon: 7.4005,
        };
        assert_eq!(pick(&shards, p).map(|s| s.name.as_str()), Some("b"));
        let far = LatLon {
            lat: 47.5,
            lon: 8.0,
        };
        assert!(pick(&shards, far).is_none());
    }

    /// One ~111 m north-south edge at `lon` (f32 keeps lon to ~4 cm here, lat only to ~40 cm).
    fn ns_shard(name: &str, lon: f64) -> Shard {
        let mut w = GraphWriter::new(0);
        let a = w.add_node(LatLon { lat: 46.9, lon }, 500.0);
        let b = w.add_node(LatLon { lat: 46.901, lon }, 500.0);
        let attrs = EdgeAttrs {
            length_m: 111.0,
            ..Default::default()
        };
        w.add_edge(a, b, attrs, &[(46.9, lon, 500.0), (46.901, lon, 500.0)]);
        Shard {
            graph: Arc::new(Graph::from_bytes(w.finish()).unwrap()),
            ..shard(name, 46.9)
        }
    }

    #[test]
    fn pick_ties_within_a_meter_go_to_the_first_shard() {
        // 1e-5° of longitude is ~0.76 m here; the point is ~7.6 m west of shard a.
        let p = LatLon {
            lat: 46.9005,
            lon: 7.4,
        };
        let name = |shards: &[Shard]| pick(shards, p).map(|s| s.name.clone());
        let half_m = [ns_shard("a", 7.4001), ns_shard("b", 7.400093)];
        assert_eq!(name(&half_m).as_deref(), Some("a"), "0.5 m nearer is a tie");
        let five_m = [ns_shard("a", 7.4001), ns_shard("b", 7.400034)];
        assert_eq!(name(&five_m).as_deref(), Some("b"), "5 m nearer wins");
    }

    #[test]
    fn load_shards_ignores_a_top_level_graph_and_sorts_by_name() {
        let d = tempfile::tempdir().unwrap();
        let mut w = GraphWriter::new(0);
        w.add_node(
            LatLon {
                lat: 46.9,
                lon: 7.4,
            },
            0.0,
        );
        let bytes = w.finish();
        for sub in ["", "b", "a", "empty"] {
            std::fs::create_dir_all(d.path().join(sub)).unwrap();
            if sub != "empty" {
                std::fs::write(d.path().join(sub).join("graph.bin"), &bytes).unwrap();
            }
        }
        let names: Vec<_> = load_shards(d.path())
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["a", "b"]);
        assert!(load_shards(&d.path().join("missing")).unwrap().is_empty());
    }
}
