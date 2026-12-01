//! CLI entry: OFS → safety_score.zarr watch worker (v2).

use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;

use vessel_safety_worker::cli::Cli;
use vessel_safety_worker::{load_app_config, log, run_once};

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = load_app_config(&cli.config_dir)
        .with_context(|| format!("load config from {}", cli.config_dir.display()))?;

    if cli.dry_run {
        vessel_safety_worker::baserun::assert_output_not_ancestor_of_input(
            &cli.output_root,
            &cli.input_root,
        )?;
        let pending = vessel_safety_worker::baserun::baseruns_to_process(
            &cli.input_root,
            &cli.output_root,
            cli.baserun.clone(),
            cli.retention,
        )?;
        for b in &pending {
            println!("{b}");
        }
        return Ok(());
    }

    let once = cli.once || cli.interval_secs == 0;
    if once {
        run_once(&cli, &cfg)?;
        return Ok(());
    }

    log!(
        "[vessel_safety] WATCH mode: interval={}s retention={}",
        cli.interval_secs,
        cli.retention
    );
    loop {
        if let Err(e) = run_once(&cli, &cfg) {
            log!("[vessel_safety] cycle error: {e:#}");
        }
        thread::sleep(Duration::from_secs(cli.interval_secs));
    }
}
