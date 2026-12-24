//! `clawdstage-cli hooks`: the user's consent to hooks in Claude Code's settings, and a look at them.
//!
//! The hooks themselves come and go with ClawdStage: left behind, every event would show an
//! error in Claude Code.

use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};

use clawdstage_core::{
    AppError, AppResult, server,
    settings::{Settings, config_dir, write_atomic},
    sources::claude::{self, MIN_VERSION, install},
};

use crate::autostart;

/// Or a console would flash up under the program that has none.
const NO_WINDOW: u32 = 0x0800_0000;

/// The files behind the hooks.
pub struct Places {
    pub settings: PathBuf,
    pub claude_dir: PathBuf,
    pub claude_settings: PathBuf,
    pub backup: PathBuf,
    token: PathBuf,
}

impl Places {
    pub fn find() -> AppResult<Self> {
        let ours = config_dir()?;
        let claude_dir = claude::config_dir()?;
        Ok(Self {
            settings: ours.join("settings.json"),
            claude_settings: claude_dir.join("settings.json"),
            claude_dir,
            backup: ours.join("claude-settings.backup.json"),
            token: ours.join("hook-token"),
        })
    }

    /// The token of this installation. It only lets its holder report events.
    pub fn token(&self) -> AppResult<String> {
        match fs::read_to_string(&self.token) {
            Ok(token)
                if token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
            {
                Ok(token)
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => {
                let token = server::new_token()?;
                write_atomic(&self.token, token.as_bytes())?;
                Ok(token)
            }
        }
    }
}

pub fn run(args: &[String]) -> AppResult<()> {
    let places = Places::find()?;
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["install"] => {
            install(&places)?;
            obstacles(&places, Settings::load(&places.settings)?.port)?;
        }
        ["uninstall"] => {
            // First the hooks: they must go even if our own settings cannot be read.
            install::remove(&places.claude_settings, &places.backup)?;
            let mut settings = Settings::load(&places.settings)?;
            settings.manage_hooks = false;
            settings.save(&places.settings)?;
            // It could only ask for the consent that was just taken back.
            autostart::set(false)?;
            tracing::info!(
                "no ClawdStage hooks are left in {}",
                places.claude_settings.display()
            );
        }
        ["status"] => {
            let settings = Settings::load(&places.settings)?;
            let hooks = install::status(&places.claude_settings, settings.port, &places.token()?)?;
            tracing::info!(
                ?hooks,
                allowed = settings.manage_hooks,
                "{}",
                places.claude_settings.display()
            );
            obstacles(&places, settings.port)?;
        }
        _ => {
            return Err(AppError::InvalidInput(
                "usage: clawdstage-cli hooks install|uninstall|status".to_owned(),
            ));
        }
    }
    Ok(())
}

/// Notes the user's consent.
pub fn install(places: &Places) -> AppResult<()> {
    // First, for it takes a while: the page may save something in the meantime.
    check_version()?;
    let mut settings = Settings::load(&places.settings)?;
    settings.manage_hooks = true;
    settings.save(&places.settings)?;
    tracing::info!(
        "from now on ClawdStage adds its hooks to {} while it runs",
        places.claude_settings.display()
    );
    Ok(())
}

/// What in Claude Code's own settings keeps it from calling us.
pub fn obstacles(places: &Places, port: u16) -> AppResult<Vec<&'static str>> {
    let found = install::obstacles(&places.claude_settings, port)?;
    for obstacle in &found {
        tracing::warn!("Claude Code will not call us: {obstacle}");
    }
    Ok(found)
}

/// Only the terminal's Claude Code can be asked; VS Code brings its own, which updates itself.
fn check_version() -> AppResult<()> {
    let answer = Command::new("cmd")
        .args(["/d", "/c", "claude --version"])
        .creation_flags(NO_WINDOW)
        .output()?;
    let text = String::from_utf8_lossy(&answer.stdout);
    match parse_version(&text) {
        Some(version) if version < MIN_VERSION => {
            let (major, minor, patch) = MIN_VERSION;
            Err(AppError::InvalidInput(format!(
                "Claude Code {} is too old: update it to {major}.{minor}.{patch} or later",
                text.trim()
            )))
        }
        Some(_) => Ok(()),
        None => {
            tracing::info!(
                "no Claude Code found for the terminal; the one in VS Code works on its own"
            );
            Ok(())
        }
    }
}

fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut numbers = text
        .split_whitespace()
        .next()?
        .split('.')
        .map(|part| part.parse().ok());
    Some((numbers.next()??, numbers.next()??, numbers.next()??))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(
            parse_version("2.1.358 (Claude Code)\r\n"),
            Some((2, 1, 358))
        );
        assert!(parse_version("2.1.99").is_some_and(|version| version < MIN_VERSION));
        assert!(parse_version("2.10.0").is_some_and(|version| version > MIN_VERSION));
        assert_eq!(parse_version("'claude' is not recognized"), None);
        assert_eq!(parse_version(""), None);
    }
}
