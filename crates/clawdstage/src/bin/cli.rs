//! ClawdStage for a terminal: the same work without an icon, and the tools around it.

use std::process::ExitCode;

use clawdstage_app::{hooks, probe, run};
use clawdstage_core::{AppError, AppResult, identity};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage:
  clawdstage-cli run                              show Claude Code's activity on Discord until Ctrl+C
  clawdstage-cli run --dry-run                    only log what the card would say
  clawdstage-cli hooks install|uninstall|status   let ClawdStage add its hooks to Claude Code's settings
  clawdstage-cli probe [options]                  show a test card (see: clawdstage-cli probe --help)";

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> AppResult<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next();
    let rest: Vec<String> = args.collect();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    match command.as_deref() {
        Some("run") => match rest
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            [] => runtime.block_on(run::run_in_terminal(false)),
            ["--dry-run"] => runtime.block_on(run::run_in_terminal(true)),
            _ => Err(AppError::InvalidInput(USAGE.to_owned())),
        },
        Some("hooks") => hooks::run(&rest),
        Some("probe") => runtime.block_on(probe::run(&rest)),
        Some("--version") => {
            tracing::info!("{} {}", identity::APP_NAME, env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(AppError::InvalidInput(USAGE.to_owned())),
    }
}
