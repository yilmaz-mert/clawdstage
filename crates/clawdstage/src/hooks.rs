//! `clawdstage-cli hooks`: the user's consent to hooks in Claude Code's settings, and a look at them.
//!
//! The hooks themselves come and go with ClawdStage: left behind, every event would show an
//! error in Claude Code.

use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use clawdstage_core::{
    AppError, AppResult, server,
    settings::{Settings, Store, config_dir, write_atomic},
    sources::claude::{
        self, MIN_VERSION,
        install::{self, Obstacle},
    },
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

/// The hooks of a running ClawdStage. Whatever happens, they do not outlast it.
pub struct Keeper {
    places: Places,
    port: u16,
    token: String,
    store: Arc<Store>,
    inside: Mutex<Inside>,
}

#[derive(Default)]
struct Inside {
    in_place: bool,
    /// How often the consent was taken back: asking Claude Code for its version takes a while.
    withdrawals: u32,
    /// ClawdStage is on its way out: who comes with hooks now is too late.
    closed: bool,
}

impl Keeper {
    pub fn new(places: Places, port: u16, token: String, store: Arc<Store>) -> Self {
        Self {
            places,
            port,
            token,
            store,
            inside: Mutex::default(),
        }
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn in_place(&self) -> bool {
        self.inside().in_place
    }

    /// The user has agreed before.
    pub fn put_in(&self) -> AppResult<()> {
        self.add(&mut self.inside())
    }

    /// The user agrees, or takes it back. The latter counts at once, even if it cannot be saved or the hooks
    /// cannot be removed now. Then it is an error, and [`Self::take_out`] tries the hooks again.
    pub fn set(&self, on: bool) -> AppResult<()> {
        if !on {
            let mut inside = self.inside();
            inside.withdrawals = inside.withdrawals.wrapping_add(1);
            let noted = self.store.withdraw_consent();
            return noted.and(self.remove(&mut inside));
        }
        let withdrawals = self.inside().withdrawals;
        check_version()?;
        let mut inside = self.inside();
        if inside.withdrawals != withdrawals {
            return Err(AppError::InvalidInput(
                "the consent was taken back in the meantime".to_owned(),
            ));
        }
        let before = inside.in_place;
        self.add(&mut inside)?;
        let noted = self.store.change(|settings| {
            settings.manage_hooks = true;
            Ok(())
        });
        if noted.is_err() && !before {
            // Without a note of the consent there is none.
            self.remove(&mut inside)?;
        }
        noted
    }

    fn add(&self, inside: &mut Inside) -> AppResult<()> {
        if inside.closed {
            return Err(AppError::InvalidInput("ClawdStage is ending".to_owned()));
        }
        let Places {
            claude_settings,
            backup,
            ..
        } = &self.places;
        install::add(claude_settings, backup, self.port, &self.token)?;
        inside.in_place = true;
        tracing::info!("hooks are in place");
        Ok(())
    }

    fn remove(&self, inside: &mut Inside) -> AppResult<()> {
        install::remove(&self.places.claude_settings, &self.places.backup)?;
        inside.in_place = false;
        tracing::info!("hooks are taken out");
        Ok(())
    }

    /// For good. Windows leaves a closed console about five seconds, and the file may be busy for a
    /// moment. Returns whether there were any.
    pub async fn take_out(&self) -> AppResult<bool> {
        const TRIES: u32 = 10;
        for n in 1..=TRIES {
            let removed = {
                let mut inside = self.inside();
                inside.closed = true;
                if !inside.in_place {
                    return Ok(false);
                }
                self.remove(&mut inside)
            };
            match removed {
                Ok(()) => break,
                Err(error) if n == TRIES => {
                    return Err(AppError::InvalidInput(format!(
                        "ClawdStage's hooks are still in {}: {error}. Start ClawdStage and quit it again, or run `clawdstage-cli hooks uninstall`",
                        self.places.claude_settings.display()
                    )));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
        Ok(true)
    }

    /// What in Claude Code's own settings keeps it from calling us now.
    pub fn obstacles(&self) -> Vec<Obstacle> {
        if self.in_place() {
            install::obstacles(&self.places.claude_settings, self.port)
                .unwrap_or_else(|_| vec![Obstacle::Unreadable])
        } else {
            Vec::new()
        }
    }
}

pub fn run(args: &[&str]) -> AppResult<()> {
    let places = Places::find()?;
    match args {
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

/// Without consent there must be no hooks, but an earlier run may have left some. No reason not to go on.
pub fn clear(places: &Places) {
    if let Err(error) = install::remove(&places.claude_settings, &places.backup) {
        tracing::warn!("hooks of an earlier run may be left: {error}");
    }
}

/// Notes the user's consent, if Claude Code is new enough.
pub fn install(places: &Places) -> AppResult<()> {
    // First, for it takes a while: the page may save something in the meantime.
    check_version()?;
    agree(places)
}

/// Notes the user's consent.
pub fn agree(places: &Places) -> AppResult<()> {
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
pub fn obstacles(places: &Places, port: u16) -> AppResult<Vec<Obstacle>> {
    let found = install::obstacles(&places.claude_settings, port)?;
    for obstacle in &found {
        tracing::warn!("Claude Code will not call us: {obstacle}");
    }
    Ok(found)
}

/// Only the terminal's Claude Code can be asked; VS Code brings its own, which updates itself. Takes as
/// long as Claude Code takes to answer.
pub fn check_version() -> AppResult<()> {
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
