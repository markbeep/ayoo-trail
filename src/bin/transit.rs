//! `trail-calc-transit`: unzipped GTFS → Saturday-morning connections → `transit.bin` (ADR 0002).

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use trail_calc::import::region;
use trail_calc::transit::Transit;

/// Paths default to `$DATA_DIR` (default `./data`).
#[derive(Parser)]
struct Args {
    /// Shard the output belongs to; only picks the defaults below.
    #[arg(long, env = "REGION", default_value = "ch", value_parser = ["demo", "ch", "de", "hu"])]
    region: String,
    /// Unzipped GTFS feed. Default `$DATA_DIR/raw/gtfs` for Swiss regions, `raw/gtfs-<region>` otherwise.
    #[arg(long)]
    gtfs: Option<PathBuf>,
    /// Default `$DATA_DIR/<region>/transit.bin`.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Service date YYYYMMDD; default the feed's busiest Saturday.
    #[arg(long)]
    date: Option<u32>,
    /// Rebuild even if `--out` exists.
    #[arg(long)]
    force: bool,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trail-calc-transit: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let data = std::env::var_os("DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from);
    let out = args
        .out
        .unwrap_or_else(|| data.join(&args.region).join("transit.bin"));
    if out.exists() && !args.force {
        println!(
            "{} exists, skipping (use --force to rebuild)",
            out.display()
        );
        return Ok(());
    }
    let gtfs = args.gtfs.unwrap_or_else(|| {
        if region(&args.region).is_some_and(|r| r.swiss) {
            data.join("raw/gtfs")
        } else {
            data.join(format!("raw/gtfs-{}", args.region))
        }
    });
    let t = Instant::now();
    let tr = Transit::build(&gtfs, args.date)?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    tr.write(&out)?;
    println!(
        "wrote {}: {} stations, {} trips, {} connections, {} footpaths, service date {}, {:.1?}",
        out.display(),
        tr.stations.len(),
        tr.trips,
        tr.conns.len(),
        tr.foot.len(),
        tr.date,
        t.elapsed()
    );
    Ok(())
}
