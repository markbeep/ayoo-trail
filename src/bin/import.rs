//! `trail-calc-import`: OSM → DEM → official trails → TLM ways → land cover → anchors → `graph.bin`.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, UNIX_EPOCH};

use clap::{Parser, ValueEnum};
use tracing::info;
use tracing_subscriber::EnvFilter;
use trail_calc::graph::{flags, AnchorKind, Graph, Surface, GRADE_BANDS};
use trail_calc::heat;
use trail_calc::import::alti3d::Alti3dTiles;
use trail_calc::import::dem::{apply_dem, AscGrid, DemStats};
use trail_calc::import::glo30::Glo30Tiles;
use trail_calc::import::landcover::{apply_landcover, collect_anchors, settlements};
use trail_calc::import::official::{
    apply_official, apply_tlm, read_official_gpkg, read_tlm_shp, OFFICIAL_TOLERANCE_M,
};
use trail_calc::import::osm::import_osm;
use trail_calc::import::region;

#[derive(Clone, Copy, ValueEnum)]
enum DemSource {
    Alti3d,
    Glo30,
    Asc,
}

/// Paths default to `$DATA_DIR` (default `./data`).
#[derive(Parser)]
struct Args {
    #[arg(long, env = "REGION", default_value = "demo", value_parser = ["demo", "ch", "de"])]
    region: String,
    /// Default `$DATA_DIR/raw/switzerland-latest.osm.pbf` (`germany-latest` for de).
    #[arg(long)]
    osm: Option<PathBuf>,
    /// Default alti3d for Swiss regions, glo30 otherwise.
    #[arg(long, value_enum)]
    dem_source: Option<DemSource>,
    /// Default `$DATA_DIR/raw/alti3d` or `raw/glo30`; required for asc.
    #[arg(long)]
    dem: Option<PathBuf>,
    /// Swiss regions only. Default `$DATA_DIR/raw/wanderwege/SWISSTLM3D_WANDERWEGE.gpkg`.
    #[arg(long)]
    official: Option<PathBuf>,
    /// swissTLM3D roads and paths (ADR 0007), Swiss regions only. Default `$DATA_DIR/raw/tlm/TLM_STRASSE.shp`.
    #[arg(long)]
    tlm: Option<PathBuf>,
    /// Default `$DATA_DIR/<region>/graph.bin`; heat grids go next to it.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Rebuild even if `--out` exists.
    #[arg(long)]
    force: bool,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trail-calc-import: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let data = std::env::var_os("DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from);
    let region = region(&args.region).ok_or("unknown region")?;
    let out = args
        .out
        .unwrap_or_else(|| data.join(region.name).join("graph.bin"));
    if out.exists() && !args.force {
        println!(
            "{} exists, skipping import (use --force to rebuild)",
            out.display()
        );
        return Ok(());
    }
    let osm = args.osm.unwrap_or_else(|| {
        data.join(if region.swiss {
            "raw/switzerland-latest.osm.pbf"
        } else {
            "raw/germany-latest.osm.pbf"
        })
    });
    let dem_source = args.dem_source.unwrap_or(if region.swiss {
        DemSource::Alti3d
    } else {
        DemSource::Glo30
    });
    let dem = match (args.dem, dem_source) {
        (Some(p), _) => p,
        (None, DemSource::Alti3d) => data.join("raw/alti3d"),
        (None, DemSource::Glo30) => data.join("raw/glo30"),
        (None, DemSource::Asc) => return Err("--dem is required with --dem-source asc".into()),
    };
    let official = args
        .official
        .unwrap_or_else(|| data.join("raw/wanderwege/SWISSTLM3D_WANDERWEGE.gpkg"));
    let tlm = args
        .tlm
        .unwrap_or_else(|| data.join("raw/tlm/TLM_STRASSE.shp"));
    let mut inputs = vec![&osm, &dem];
    if region.swiss {
        inputs.extend([&official, &tlm]);
    }
    for p in inputs {
        if !p.exists() {
            return Err(format!("input not found: {}", p.display()).into());
        }
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let crs = region.crs;
    let start = Instant::now();

    // shortcut: the PBF's mtime stands in for the OSM extract date; read the PBF header timestamp if it matters.
    let osm_date = std::fs::metadata(&osm)?
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let t = Instant::now();
    let (mut w, osm_stats, extras) = import_osm(&osm, Some(region.bbox), osm_date, !region.swiss)?;
    info!(?osm_stats, elapsed = ?t.elapsed(), "osm");

    let t = Instant::now();
    let dem_stats = match dem_source {
        DemSource::Alti3d => {
            let tiles = Alti3dTiles::open(&dem)?;
            let s = apply_dem(&mut w, &tiles, crs);
            info!(
                tiles = tiles.tile_count(),
                decodes = tiles.decode_count(),
                "alti3d"
            );
            s
        }
        DemSource::Glo30 => apply_dem(&mut w, &Glo30Tiles::open(&dem)?, crs),
        DemSource::Asc => apply_dem(&mut w, &AscGrid::from_asc(&dem)?, crs),
    };
    info!(?dem_stats, elapsed = ?t.elapsed(), "dem");

    if region.swiss {
        let t = Instant::now();
        let b = region.bbox;
        // All four corners: the WGS84 bbox is not axis-aligned in the grid. Padded 1 km.
        let corners = [
            (b.min_lat, b.min_lon),
            (b.min_lat, b.max_lon),
            (b.max_lat, b.min_lon),
            (b.max_lat, b.max_lon),
        ]
        .map(|(lat, lon)| crs.fwd(lat, lon));
        let mut clip = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (e, n) in corners {
            clip = [
                clip[0].min(e - 1000.0),
                clip[1].min(n - 1000.0),
                clip[2].max(e + 1000.0),
                clip[3].max(n + 1000.0),
            ];
        }
        let lines = read_official_gpkg(&official, Some(clip))?;
        let marked = apply_official(&mut w, &lines, OFFICIAL_TOLERANCE_M);
        info!(lines = lines.len(), marked, elapsed = ?t.elapsed(), "official");
        let t = Instant::now();
        let lines = read_tlm_shp(&tlm, Some(clip))?;
        let marked = apply_tlm(&mut w, &lines, OFFICIAL_TOLERANCE_M);
        info!(lines = lines.len(), marked, elapsed = ?t.elapsed(), "tlm");
    }

    let t = Instant::now();
    apply_landcover(&mut w, &extras, crs);
    info!(forest = extras.forest.len(), residential = extras.residential.len(), elapsed = ?t.elapsed(), "landcover");
    collect_anchors(&mut w, &extras);

    // Town and loud-road heat grids next to the graph (ADR 0019).
    let t = Instant::now();
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for n in 0..w.node_count() as u32 {
        let p = w.node_pos(n);
        let (e, nn) = crs.fwd(p.lat, p.lon);
        bb = [bb[0].min(e), bb[1].min(nn), bb[2].max(e), bb[3].max(nn)];
    }
    if bb[0] <= bb[2] {
        let bb = [
            bb[0] - 1000.0,
            bb[1] - 1000.0,
            bb[2] + 1000.0,
            bb[3] + 1000.0,
        ];
        for (name, grid) in [
            ("town.bin", heat::town_grid(&settlements(&extras), bb, crs)),
            ("roads.bin", heat::road_grid(&extras.loud_roads, bb, crs)),
        ] {
            let path = out.with_file_name(name);
            let tmp = out.with_file_name(format!("{name}.tmp"));
            grid.write(&tmp)?;
            std::fs::rename(&tmp, &path)?;
            info!(out = %path.display(), cells = grid.v.len(), "heat grid");
        }
    }
    info!(loud_roads = extras.loud_roads.len(), elapsed = ?t.elapsed(), "heat");

    let t = Instant::now();
    let mut tmp = out.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    w.write_to(&tmp)?;
    std::fs::rename(&tmp, &out)?;
    info!(out = %out.display(), elapsed = ?t.elapsed(), total = ?start.elapsed(), "written");

    print_summary(&out, &dem_stats)?;
    Ok(())
}

/// Read back from the written file, so the summary also proves it loads.
fn print_summary(out: &Path, dem: &DemStats) -> Result<(), Box<dyn Error>> {
    let g = Graph::open(out)?;
    let km = |m: f64| m / 1000.0;
    let (mut total, mut missing, mut forest_m, mut in_tlm) = (0.0, 0.0, 0.0, 0.0);
    let mut surface = [(0.0, 0.0); 8];
    let (mut sac, mut official, mut urban) = ([0.0; 7], [0.0; 4], [0.0; 3]);
    let mut grade = [0.0; GRADE_BANDS];
    for e in 0..g.edge_count() as u32 {
        let a = g.edge_attrs(e);
        let len = a.length_m as f64;
        total += len;
        let s = &mut surface[a.surface as usize];
        s.0 += len;
        if a.flags & flags::SURFACE_INFERRED != 0 {
            s.1 += len;
        }
        sac[(a.sac as usize).min(6)] += len;
        if a.flags & flags::MISSING_TAGS != 0 {
            missing += len;
        }
        if a.flags & flags::IN_TLM != 0 {
            in_tlm += len;
        }
        official[(a.official_category as usize).min(3)] += len;
        forest_m += len * a.forest_pct as f64;
        urban[(a.urban as usize).min(2)] += len;
        for (b, &share) in a.grade.iter().enumerate() {
            grade[b] += len * share as f64 / 255.0;
        }
    }
    let share = |m: f64| if total > 0.0 { m / total * 100.0 } else { 0.0 };
    println!("import summary");
    println!(
        "  nodes {}, edges {}, {:.1} km",
        g.node_count(),
        g.edge_count(),
        km(total)
    );
    for (i, (m, inferred)) in surface.iter().enumerate() {
        println!(
            "  surface {:?}: {:.1} km ({:.1} km inferred)",
            Surface::from_u8(i as u8),
            km(*m),
            km(*inferred)
        );
    }
    for (i, m) in sac.iter().enumerate() {
        let name = if i == 0 {
            "missing".to_string()
        } else {
            format!("T{i}")
        };
        println!("  sac {name}: {:.1} km", km(*m));
    }
    println!(
        "  missing tags: {:.1} km ({:.1} %)",
        km(missing),
        share(missing)
    );
    println!(
        "  mapped ways: {:.1} km ({:.1} %)",
        km(in_tlm),
        share(in_tlm)
    );
    let off: f64 = official[1..].iter().sum();
    println!("  official: {:.1} km ({:.1} %)", km(off), share(off));
    for (c, m) in official.iter().enumerate().skip(1) {
        println!("    category {c}: {:.1} km ({:.1} %)", km(*m), share(*m));
    }
    println!(
        "  forest: {:.1} % (length-weighted mean)",
        if total > 0.0 { forest_m / total } else { 0.0 }
    );
    for (c, m) in urban.iter().enumerate() {
        println!("  urban {c}: {:.1} km", km(*m));
    }
    let bands = [
        "<-25", "-25..-20", "-20..-15", "-15..-8", "-8..8", "8..15", "15..20", "20..25", ">25",
    ];
    for (b, m) in bands.iter().zip(grade) {
        println!("  grade {b} %: {:.1} km", km(m));
    }
    let dem_missing = if dem.samples > 0 {
        dem.missing_samples as f64 / dem.samples as f64 * 100.0
    } else {
        0.0
    };
    println!(
        "  DEM missing samples: {:.2} % of {}",
        dem_missing, dem.samples
    );
    let peaks = g
        .anchors()
        .iter()
        .filter(|a| a.kind == AnchorKind::Peak)
        .count();
    println!(
        "  anchors: {} ({} peaks, {} viewpoints)",
        g.anchors().len(),
        peaks,
        g.anchors().len() - peaks
    );
    Ok(())
}
