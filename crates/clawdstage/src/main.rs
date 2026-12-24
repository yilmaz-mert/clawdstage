mod probe;

use std::process::ExitCode;

use clawdstage_core::{AppError, AppResult, identity};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage: clawdstage probe [options]   (see: clawdstage probe --help)";

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> AppResult<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next();
    let rest: Vec<String> = args.collect();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    match command.as_deref() {
        Some("probe") => runtime.block_on(probe::run(&rest)),
        Some("--version") => {
            tracing::info!("{} {}", identity::APP_NAME, env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(AppError::InvalidInput(USAGE.to_owned())),
    }
}
