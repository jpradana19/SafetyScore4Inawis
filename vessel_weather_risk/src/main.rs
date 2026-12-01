use std::thread;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use vessel_weather_risk_worker::cli::Cli;
use vessel_weather_risk_worker::pipeline;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.dry_run || cli.once || cli.interval_secs == 0 {
        return pipeline::run(&cli);
    }

    eprintln!(
        "[vessel_weather_risk] WATCH mode: interval={}s retention={}",
        cli.interval_secs, cli.retention
    );
    loop {
        if let Err(e) = pipeline::run(&cli) {
            eprintln!("[vessel_weather_risk] cycle error: {e:#}");
        }
        thread::sleep(Duration::from_secs(cli.interval_secs));
    }
}
