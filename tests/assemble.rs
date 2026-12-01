use std::collections::{HashMap, HashSet};

use trail_calc::assemble::assemble_around;
use trail_calc::cellfile::{partition, write_cell};
use trail_calc::cells::{cell_of, cut_at_cells};
use trail_calc::cost::Profile;
use trail_calc::generate::{generate, GenerateRequest};
use trail_calc::geodesy::haversine_m;
use trail_calc::graph::{EdgeAttrs, GraphWriter, LatLon, Surface};
use trail_calc::route::route_geometry;

#[test]
fn loop_across_cell_seams() {
    // Pick a hex vertex where 3 H3 res-5 cells meet so our grid straddles 3 cells.
    let base = LatLon {
        lat: 47.3,
        lon: 9.09,
    };
    let boundary = cell_of(base).boundary();
    let v0 = boundary[0];
    let v1 = boundary[1];
    let center = LatLon {
        lat: v0.lat(),
        lon: v0.lng(),
    };

    let n = 21usize;
    let step = 200.0;
    let m_lat = 111_195.0;
    let m_lon = m_lat * center.lat.to_radians().cos();
    let half = ((n - 1) as f64) * 0.5 * step;
    let at = |i: usize, j: usize| LatLon {
        lat: center.lat + (j as f64 * step - half) / m_lat,
        lon: center.lon + (i as f64 * step - half) / m_lon,
    };

    let mut w = GraphWriter::new(1_700_000_000);
    let ids: Vec<Vec<u32>> = (0..n)
        .map(|i| (0..n).map(|j| w.add_node(at(i, j), 500.0)).collect())
        .collect();
    let attrs = EdgeAttrs {
        length_m: step as f32,
        surface: Surface::Gravel,
        sac: 1,
        ..Default::default()
    };
    let mut link = |a: (usize, usize), b: (usize, usize)| {
        let pa = at(a.0, a.1);
        let pb = at(b.0, b.1);
        w.add_edge(
            ids[a.0][a.1],
            ids[b.0][b.1],
            attrs,
            &[(pa.lat, pa.lon, 500.0), (pb.lat, pb.lon, 500.0)],
        );
    };
    for i in 0..n {
        for j in 0..n {
            if i + 1 < n {
                link((i, j), (i + 1, j));
            }
            if j + 1 < n {
                link((i, j), (i, j + 1));
            }
        }
    }

    let orig_nodes = w.node_count();
    cut_at_cells(&mut w);
    assert!(w.node_count() > orig_nodes, "grid should cross cell seams");

    let parts = partition(&w, |_| true);
    assert!(
        parts.len() >= 3,
        "expected grid around hex vertex to span >= 3 cells, got {}",
        parts.len()
    );

    let tmp = tempfile::tempdir().unwrap();
    for (&id, (cw, boundary_nodes)) in &parts {
        write_cell(tmp.path(), id, cw, boundary_nodes).unwrap();
    }

    // Place start right on a cell edge near the center of the grid.
    let edge_dir_lat = v1.lat() - v0.lat();
    let edge_dir_lon = v1.lng() - v0.lng();
    let edge_len = haversine_m(
        center,
        LatLon {
            lat: v1.lat(),
            lon: v1.lng(),
        },
    );
    let frac = (300.0 / edge_len).min(0.25);
    let start = LatLon {
        lat: center.lat + frac * edge_dir_lat,
        lon: center.lon + frac * edge_dir_lon,
    };

    let g = assemble_around(tmp.path(), start, 2500.0)
        .unwrap()
        .expect("assembled graph");

    let req = GenerateRequest {
        start,
        stops: vec![],
        distance_m: 3000.0,
        climb: None,
        profile: Profile::default(),
        count: 4,
    };
    let routes = generate(&g, &req).expect("loop generation across cell seams");
    assert!(!routes.is_empty());

    let r = &routes[0];
    assert!(
        (r.route.distance_m - 3000.0).abs() / 3000.0 <= 0.10,
        "distance_m={} outside tolerance",
        r.route.distance_m
    );

    let mut cells_used = HashSet::new();
    let mut frac_per_edge: HashMap<u32, f64> = HashMap::new();
    for s in &r.route.steps {
        *frac_per_edge.entry(s.edge).or_insert(0.0) += s.fraction();
        let geom: Vec<_> = g.edge_geometry(s.edge).collect();
        let mid = geom[geom.len() / 2];
        cells_used.insert(cell_of(LatLon {
            lat: mid.0,
            lon: mid.1,
        }));
    }
    assert!(
        cells_used.len() >= 2,
        "expected loop edges to span >= 2 cells, got {}",
        cells_used.len()
    );
    for (e, total_frac) in frac_per_edge {
        assert!(
            total_frac <= 1.01,
            "edge {e} duplicated stretch with total fraction {total_frac}"
        );
    }

    let geom = route_geometry(&g, &r.route);
    assert!(geom.len() >= 2);
    for seg in geom.windows(2) {
        let p0 = LatLon {
            lat: seg[0].0,
            lon: seg[0].1,
        };
        let p1 = LatLon {
            lat: seg[1].0,
            lon: seg[1].1,
        };
        let d = haversine_m(p0, p1);
        assert!(d <= step + 5.0, "seam jump of {d} m in route geometry");
    }
}
