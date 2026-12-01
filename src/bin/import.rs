//! `trail-calc-import`: OSM → H3 cells, heat grids, and `meta.json` (ADR 0023).

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use tracing_subscriber::EnvFilter;
use trail_calc::import::{import_region, region, ImportConfig, ImportSummary, Region, RegionSpec};

#[derive(Clone, Copy, ValueEnum)]
enum DemSource {
    Alti3d,
    Glo30,
    Asc,
}

/// Paths default to `$DATA_DIR` (default `./data`).
#[derive(Parser)]
struct Args {
    #[arg(long, env = "REGION", default_value = "demo", value_parser = ["demo", "ch", "de", "hu"])]
    region: String,
    /// Default `$DATA_DIR/raw/<region.osm>`.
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
    /// Natural Earth admin-0 GeoJSON. Default `$DATA_DIR/raw/ne_10m_admin_0_countries.geojson`.
    #[arg(long)]
    countries: Option<PathBuf>,
    /// Rebuild even if `$DATA_DIR/<region>/meta.json` exists.
    #[arg(long)]
    force: bool,
    /// Recompute `$DATA_DIR/<region>/view.bin` (360° view scores) even if it exists.
    #[arg(long)]
    rebuild_view: bool,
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

fn spec_for(r: Region, data: &Path, osm: Option<PathBuf>) -> RegionSpec {
    RegionSpec {
        code: r.name.to_string(),
        labels: r
            .labels
            .iter()
            .map(|s| {
                let b = s.as_bytes();
                [b[0], b[1]]
            })
            .collect(),
        osm: osm.unwrap_or_else(|| data.join("raw").join(r.osm)),
        clip_bbox: (r.name == "demo").then_some(r.bbox),
        crs: r.crs,
    }
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let data = std::env::var_os("DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from);
    let r = region(&args.region).ok_or("unknown region")?;
    let meta_path = data.join(r.name).join("meta.json");
    if meta_path.is_file() && !args.force {
        println!(
            "{} exists, skipping import (use --force to rebuild)",
            meta_path.display()
        );
        return Ok(());
    }

    let dem_source = args.dem_source.unwrap_or(if r.swiss {
        DemSource::Alti3d
    } else {
        DemSource::Glo30
    });
    let dem = match (&args.dem, dem_source) {
        (Some(p), _) => p.clone(),
        (None, DemSource::Alti3d) => data.join("raw/alti3d"),
        (None, DemSource::Glo30) => data.join("raw/glo30"),
        (None, DemSource::Asc) => return Err("--dem is required with --dem-source asc".into()),
    };

    let (alti3d, glo30, asc) = match dem_source {
        DemSource::Alti3d => {
            let g = data.join("raw/glo30");
            (Some(dem), g.is_dir().then_some(g), None)
        }
        DemSource::Glo30 => {
            let a = data.join("raw/alti3d");
            (a.is_dir().then_some(a), Some(dem), None)
        }
        DemSource::Asc => (None, None, Some(dem)),
    };

    let official = args.official.or_else(|| {
        let p = data.join("raw/wanderwege/SWISSTLM3D_WANDERWEGE.gpkg");
        (r.swiss || p.exists()).then_some(p)
    });
    let tlm = args.tlm.or_else(|| {
        let p = data.join("raw/tlm/TLM_STRASSE.shp");
        (r.swiss || p.exists()).then_some(p)
    });
    let countries_geojson = args
        .countries
        .unwrap_or_else(|| data.join("raw/ne_10m_admin_0_countries.geojson"));

    let spec = spec_for(r, &data, args.osm);
    let regions = ["ch", "de", "hu"]
        .into_iter()
        .filter_map(region)
        .map(|reg| spec_for(reg, &data, None))
        .collect();

    let cfg = ImportConfig {
        data_dir: data,
        region: spec,
        regions,
        countries_geojson,
        alti3d,
        glo30,
        asc,
        official,
        tlm,
        force: args.force,
        rebuild_view: args.rebuild_view,
    };

    let summary = import_region(&cfg)?;
    if summary.skipped {
        println!(
            "{} exists, skipping import (use --force to rebuild)",
            meta_path.display()
        );
    } else {
        print_summary(&summary);
    }
    Ok(())
}

fn print_summary(s: &ImportSummary) {
    let dem_missing = if s.dem.samples > 0 {
        s.dem.missing_samples as f64 / s.dem.samples as f64 * 100.0
    } else {
        0.0
    };
    println!("import summary");
    println!(
        "  cells: {} written, {} removed",
        s.cells_written, s.cells_removed
    );
    println!(
        "  nodes {}, edges {}, {:.1} km",
        s.nodes,
        s.edges,
        s.length_m / 1000.0
    );
    println!(
        "  DEM missing samples: {:.2} % of {}",
        dem_missing, s.dem.samples
    );
    println!(
        "  anchors: {} ({} peaks, {} viewpoints)",
        s.anchors, s.peaks, s.viewpoints
    );
}
