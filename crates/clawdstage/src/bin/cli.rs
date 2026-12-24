//! ClawdStage for a terminal: the same work without an icon, and the tools around it.

use std::process::ExitCode;

use clawdstage_app::{hooks, probe, run};
use clawdstage_core::{AppError, AppResult, identity};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage:
  clawdstage-cli run                              show Claude Code's activity on Discord until Ctrl+C
  clawdstage-cli run --dry-run                    only log what the card would say
  clawdstage-cli managed [--install-hooks]        for another program (see docs/managed-api.md)
  clawdstage-cli hooks install|uninstall|status   let ClawdStage add its hooks to Claude Code's settings
  clawdstage-cli probe [options]                  show a test card (see: clawdstage-cli probe --help)";

fn main() -> ExitCode {
    // The variable of a program that started us is about its own log, and could silence why we failed.
    let is_managed = std::env::args().nth(1).as_deref() == Some("managed");
    let filter = EnvFilter::try_from_default_env()
        .ok()
        .filter(|_| !is_managed)
        .unwrap_or_else(|| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        // It would report a closed stderr to stderr and panic, with the hooks still in place.
        .log_internal_errors(false)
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
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    let result = match (command.as_deref(), rest.as_slice()) {
        (Some("run"), []) => runtime.block_on(run::run_in_terminal(false)),
        (Some("run"), ["--dry-run"]) => runtime.block_on(run::run_in_terminal(true)),
        (Some("managed"), []) => runtime.block_on(run::run_managed(false)),
        (Some("managed"), ["--install-hooks"]) => runtime.block_on(run::run_managed(true)),
        (Some("hooks"), rest) => hooks::run(rest),
        (Some("probe"), rest) => runtime.block_on(probe::run(rest)),
        (Some("--version"), _) => {
            tracing::info!("{} {}", identity::APP_NAME, env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(AppError::InvalidInput(USAGE.to_owned())),
    };
    // A question to Claude Code that is still open is not waited for.
    runtime.shutdown_background();
    result
}
