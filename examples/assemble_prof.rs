//! Cell assembly timing (ADR 0023): `cargo run --release --example assemble_prof`.
//! Defaults to the 80 km Tübingen loop; override with LAT, LON, KM.

use std::path::Path;
use std::time::Instant;

use trail_calc::assemble::assemble_around;
use trail_calc::graph::LatLon;
use trail_calc::world::MARGIN;

fn env(k: &str, d: f64) -> f64 {
    std::env::var(k)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(d)
}

fn main() {
    let start = LatLon {
        lat: env("LAT", 48.5216),
        lon: env("LON", 9.0576),
    };
    let radius = MARGIN * 0.5 * env("KM", 80.0) * 1000.0;
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        let g = assemble_around(Path::new("data/cells"), start, radius)
            .unwrap()
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        best = best.min(ms);
        let s = g.snap(start).unwrap();
        println!(
            "{ms:7.1} ms  {} nodes {} edges  snap edge {} at {:.1} m",
            g.node_count(),
            g.edge_count(),
            s.edge,
            s.dist_m
        );
    }
    println!("best {best:.1} ms");
}
