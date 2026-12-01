//! `trail-calc-view`: swissALTI3D (CH) or GLO-30 (DE) → 100 m view scores → `view.bin` (D100).

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use tracing::info;
use tracing_subscriber::EnvFilter;
use trail_calc::import::alti3d::Alti3dTiles;
use trail_calc::import::glo30::Glo30Tiles;
use trail_calc::import::region;
use trail_calc::view::{sample_dem, view_scores, GridBytes, ViewGrid, CELL_M};

/// Paths default to `$DATA_DIR` (default `./data`).
#[derive(Parser)]
struct Args {
    #[arg(long, env = "REGION", default_value = "demo", value_parser = ["demo", "ch", "de", "hu"])]
    region: String,
    /// Default `$DATA_DIR/raw/alti3d`, or `raw/glo30` outside Switzerland.
    #[arg(long)]
    dem: Option<PathBuf>,
    /// Default `$DATA_DIR/<region>/view.bin`.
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
            eprintln!("trail-calc-view: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let data = std::env::var_os("DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from);
    let region = region(&args.region).ok_or("unknown region")?;
    let out = args
        .out
        .unwrap_or_else(|| data.join(region.name).join("view.bin"));
    if out.exists() && !args.force {
        println!(
            "{} exists, skipping (use --force to rebuild)",
            out.display()
        );
        return Ok(());
    }
    let dem = args.dem.unwrap_or_else(|| {
        data.join(if region.swiss {
            "raw/alti3d"
        } else {
            "raw/glo30"
        })
    });
    let (b, crs) = (region.bbox, region.crs);
    // All four corners: the WGS84 bbox is not axis-aligned in the grid. Snapped out to whole km.
    let c = [
        (b.min_lat, b.min_lon),
        (b.min_lat, b.max_lon),
        (b.max_lat, b.min_lon),
        (b.max_lat, b.max_lon),
    ]
    .map(|(lat, lon)| crs.fwd(lat, lon));
    let km = |v: f64, up: bool| {
        if up {
            (v / 1000.0).ceil() * 1000.0
        } else {
            (v / 1000.0).floor() * 1000.0
        }
    };
    let e0 = km(c.iter().map(|p| p.0).fold(f64::MAX, f64::min), false);
    let e1 = km(c.iter().map(|p| p.0).fold(f64::MIN, f64::max), true);
    let n0 = km(c.iter().map(|p| p.1).fold(f64::MIN, f64::max), true);
    let n1 = km(c.iter().map(|p| p.1).fold(f64::MAX, f64::min), false);
    let (w, h) = (((e1 - e0) / CELL_M) as usize, ((n0 - n1) / CELL_M) as usize);

    let t = Instant::now();
    let (z, tiles, decodes) = if region.swiss {
        let t = Alti3dTiles::open(&dem)?;
        (
            sample_dem(&t, crs, e0, n0, w, h),
            t.tile_count(),
            t.decode_count(),
        )
    } else {
        let t = Glo30Tiles::open(&dem)?;
        (
            sample_dem(&t, crs, e0, n0, w, h),
            t.tile_count(),
            t.decode_count(),
        )
    };
    info!(w, h, tiles, decodes, elapsed = ?t.elapsed(), "dem sampled");

    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let t = Instant::now();
    let v = view_scores(&z, w, h, CELL_M);
    info!(cells = v.iter().filter(|&&x| x > 0).count(), elapsed = ?t.elapsed(), "view scores");

    ViewGrid {
        crs,
        e0,
        n0,
        cell: CELL_M,
        w,
        h,
        v: GridBytes::Owned(v),
    }
    .write(&out)?;
    println!("wrote {}", out.display());
    Ok(())
}
