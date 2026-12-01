use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "vessel_safety_worker")]
pub struct Cli {
    /// Root containing one directory per OFS baserun (e.g. `202611181200`)
    #[arg(long, default_value = "/input")]
    pub input_root: PathBuf,

    /// Output root (`inawisshipscore`)
    #[arg(long, default_value = "/output")]
    pub output_root: PathBuf,

    /// Directory with `coefs.json`
    #[arg(long, default_value = "config")]
    pub config_dir: PathBuf,

    /// Force an OFS baserun (YYYYMMDDHHMM)
    #[arg(long)]
    pub baserun: Option<String>,

    /// Run one baserun cycle and exit
    #[arg(long)]
    pub once: bool,

    /// Dry run: print pending baserun id(s) and exit
    #[arg(long)]
    pub dry_run: bool,

    /// Keep this many newest baserun outputs
    #[arg(long, default_value_t = 3)]
    pub retention: usize,

    /// Skip garbage collection of old output baserun folders
    #[arg(long)]
    pub no_gc: bool,

    /// Poll interval in seconds. `0` = run once (same as `--once`). Compose uses 300.
    #[arg(long, default_value_t = 0)]
    pub interval_secs: u64,

    /// Exclusive lock file held while a baserun is processed and while output GC runs.
    /// Omit it for local runs with a single worker.
    #[arg(long)]
    pub io_lock: Option<PathBuf>,
}
