//! ClawdStage as people use it: no window, only an icon by the clock.

#![windows_subsystem = "windows"]

mod log;
mod tray;

use std::process::ExitCode;

use clawdstage_app::{
    autostart,
    hooks::{self, Places},
};
use clawdstage_core::{AppResult, identity::APP_NAME, settings::Settings};
use winsafe::{HWND, co, prelude::*};

const CONSENT: &str = "ClawdStage shows on your Discord profile what Claude Code is doing.

To see that, it adds its hooks to Claude Code's settings while it runs, and takes them out when it ends. A backup is kept.

People who can see your profile will see the project's folder name, but never your prompts, commands or files.

Allow this?";

fn main() -> ExitCode {
    log::start();
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            say(
                &format!("ClawdStage has to stop: {error}"),
                co::MB::ICONERROR,
            );
            ExitCode::FAILURE
        }
    }
}

fn start() -> AppResult<()> {
    let places = Places::find()?;
    if !Settings::load(&places.settings)?.manage_hooks {
        if say(CONSENT, co::MB::YESNO | co::MB::ICONQUESTION) != Some(co::DLGID::YES) {
            hooks::clear(&places);
            // Or the question would come back every time Windows starts.
            return autostart::set(false);
        }
        hooks::install(&places)?;
        let port = Settings::load(&places.settings)?.port;
        let found = hooks::obstacles(&places, port)?;
        if !found.is_empty() {
            say(
                &format!(
                    "Claude Code will not talk to ClawdStage yet. In its settings, {}.",
                    found
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                co::MB::ICONWARNING,
            );
        }
    }
    tray::run()
}

fn say(text: &str, kind: co::MB) -> Option<co::DLGID> {
    HWND::NULL
        .MessageBox(text, APP_NAME, kind | co::MB::SETFOREGROUND)
        .inspect_err(|error| tracing::error!("no message box: {error}"))
        .ok()
}
