//! The user's choices. A file that cannot be read in full is an error, never a default: a lost
//! Stealth entry would publish what it was there to hide.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{AppError, AppResult, discord::ActivityType, identity, paths};

/// Below Windows' range for outgoing connections (49152 and up), which could occupy it by chance.
pub const DEFAULT_PORT: u16 = 47_650;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub show_project: bool,
    pub show_folder: bool,
    pub show_file: bool,
    pub show_agents: bool,
    pub show_verb: bool,
    pub show_timer: bool,
    pub activity_type: ActivityType,
    /// How long a finished turn stays on the card as a report.
    pub report_seconds: u32,
    /// Projects that never appear: a full path covers everything below it, a bare name any folder called so.
    pub stealth: Vec<String>,
    pub port: u16,
    /// The user has agreed to hooks in their Claude Code settings while ClawdStage runs.
    pub manage_hooks: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_project: true,
            show_folder: false,
            show_file: false,
            show_agents: true,
            show_verb: true,
            show_timer: true,
            activity_type: ActivityType::Playing,
            report_seconds: 20,
            stealth: Vec::new(),
            port: DEFAULT_PORT,
            manage_hooks: false,
        }
    }
}

/// Our own folder. Not made here.
pub fn config_dir() -> AppResult<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|folder| !folder.is_empty())
        .map(|folder| PathBuf::from(folder).join(identity::APP_NAME))
        .ok_or_else(|| AppError::InvalidInput("%APPDATA% is not set".to_owned()))
}

impl Settings {
    /// A missing file means the defaults.
    pub fn load(file: &Path) -> AppResult<Self> {
        match fs::read(file) {
            Ok(bytes) => {
                let invalid = |why: String| {
                    AppError::InvalidInput(format!("{} is not valid: {why}", file.display()))
                };
                let settings: Self = serde_json::from_slice(without_bom(&bytes))
                    .map_err(|error| invalid(error.to_string()))?;
                settings
                    .check()
                    .map_err(|error| invalid(error.to_string()))?;
                Ok(settings)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn check(&self) -> AppResult<()> {
        match self.stealth.iter().find(|entry| !can_match(entry)) {
            Some(entry) => Err(AppError::InvalidInput(format!(
                "\"{entry}\" would hide nothing; give a full path or a folder name"
            ))),
            None => Ok(()),
        }
    }

    /// Only the given values change. The ones that take effect at the next start are not for the page, and
    /// the Stealth list changes entry by entry: a whole one could drop what was added elsewhere.
    pub fn with(&self, changes: Map<String, Value>) -> AppResult<Self> {
        let mut all = serde_json::to_value(self)?;
        for (name, value) in changes {
            match all.get_mut(&name) {
                Some(old) if !["port", "manageHooks", "stealth"].contains(&name.as_str()) => {
                    *old = value
                }
                _ => {
                    return Err(AppError::InvalidInput(format!(
                        "there is no setting \"{name}\""
                    )));
                }
            }
        }
        let settings: Self = serde_json::from_value(all)?;
        settings.check()?;
        Ok(settings)
    }

    /// Whether a card made under `old` could say more than one may say now.
    pub fn takes_back_from(&self, old: &Self) -> bool {
        let shown = |settings: &Self| {
            [
                settings.show_project,
                settings.show_folder,
                settings.show_file,
                settings.show_agents,
                settings.show_verb,
                settings.show_timer,
            ]
        };
        let less = shown(old)
            .into_iter()
            .zip(shown(self))
            .any(|(old, new)| old && !new);
        less || self
            .stealth
            .iter()
            .any(|entry| !old.stealth.contains(entry))
    }

    pub fn hide(&mut self, entry: &str) -> AppResult<()> {
        let entry = entry.trim();
        if !self.stealth.iter().any(|known| known == entry) {
            self.stealth.push(entry.to_owned());
        }
        self.check()
    }

    pub fn unhide(&mut self, entry: &str) {
        self.stealth.retain(|known| known != entry);
    }

    pub fn save(&self, file: &Path) -> AppResult<()> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        write_atomic(file, &bytes)
    }

    pub fn is_stealth(&self, path: &str) -> bool {
        self.stealth.iter().map(|entry| entry.trim()).any(|entry| {
            match paths::parts(entry).as_slice() {
                [] => false,
                [name] if !entry.contains(':') => paths::parts(path)
                    .iter()
                    .any(|part| paths::same(part, name)),
                _ => paths::below(entry, path).is_some(),
            }
        })
    }
}

/// `%USERPROFILE%` is not looked up; a single percent sign is part of a name.
fn is_variable(part: &str) -> bool {
    part.len() > 2 && part.starts_with('%') && part.ends_with('%')
}

/// Whether a Stealth entry has one of the two forms [`Settings::is_stealth`] understands.
fn can_match(entry: &str) -> bool {
    let entry = entry.trim();
    let parts = paths::parts(entry);
    let plain = parts.iter().all(|part| {
        !matches!(*part, "." | ".." | "~") && !part.contains(['*', '?']) && !is_variable(part)
    });
    let drive = parts.first().is_some_and(|first| {
        let mut chars = first.chars();
        matches!(
            (chars.next(), chars.next(), chars.next()),
            (Some('a'..='z' | 'A'..='Z'), Some(':'), None)
        )
    });
    let network = entry.starts_with(r"\\") || entry.starts_with("//");
    let name = parts.len() == 1 && !entry.contains(':');
    plain && !parts.is_empty() && (drive || network || name)
}

/// Windows PowerShell and old editors put one at the start; JSON does not know it.
pub fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// The file is either the old one or the new one, never half of it.
pub fn write_atomic(file: &Path, bytes: &[u8]) -> AppResult<()> {
    Staged::new(file, bytes)?.commit()
}

/// New contents, safely on disk beside the file they are for. Dropped without [`Staged::commit`],
/// they are cleaned up and the file stays as it is.
pub struct Staged<'a> {
    file: &'a Path,
    temp: PathBuf,
}

impl<'a> Staged<'a> {
    pub fn new(file: &'a Path, bytes: &[u8]) -> AppResult<Self> {
        let folder = file
            .parent()
            .ok_or_else(|| AppError::InvalidInput(format!("no folder in {}", file.display())))?;
        fs::create_dir_all(folder)?;
        let mut name = file.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{}.tmp", std::process::id()));
        let staged = Self {
            file,
            temp: folder.join(name),
        };
        let mut out = fs::File::create(&staged.temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        Ok(staged)
    }

    pub fn commit(self) -> AppResult<()> {
        Ok(fs::rename(&self.temp, self.file)?)
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        // Gone already after a commit.
        let _ = fs::remove_file(&self.temp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_and_file_names_are_private_by_default() -> AppResult<()> {
        let settings: Settings = serde_json::from_str("{}")?;
        assert_eq!(settings, Settings::default());
        assert!(!settings.show_folder && !settings.show_file && !settings.manage_hooks);
        Ok(())
    }

    #[test]
    fn a_broken_file_is_an_error() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("deep/settings.json");
        assert_eq!(Settings::load(&file)?, Settings::default());
        let settings = Settings {
            stealth: vec!["x".to_owned()],
            ..Settings::default()
        };
        settings.save(&file)?;
        assert_eq!(Settings::load(&file)?, settings);
        for broken in [
            "",
            "{",
            r#"{"stealht":["x"]}"#,
            r#"{"stealth":"x"}"#,
            r#"{"stealth":["~/x"]}"#,
        ] {
            fs::write(&file, broken)?;
            assert!(Settings::load(&file).is_err(), "{broken}");
        }
        Ok(())
    }

    #[test]
    fn changes_touch_nothing_else() -> AppResult<()> {
        let settings = Settings {
            stealth: vec!["x".to_owned()],
            manage_hooks: true,
            ..Settings::default()
        };
        let with = |json: &str| settings.with(serde_json::from_str(json)?);
        let expected = Settings {
            show_file: true,
            ..settings.clone()
        };
        assert_eq!(with(r#"{"showFile":true}"#)?, expected);
        assert!(settings.takes_back_from(&expected) && !expected.takes_back_from(&settings));
        let mut hidden = settings.clone();
        hidden.hide(r"E:\Work\100% Client")?;
        assert!(hidden.is_stealth(r"E:\Work\100% Client\src"));
        assert!(hidden.takes_back_from(&settings) && !settings.takes_back_from(&hidden));
        for bad in [
            r#"{"showFile":"yes"}"#,
            r#"{"port":1}"#,
            r#"{"manageHooks":false}"#,
            r#"{"new":1}"#,
            r#"{"stealth":["~/x"]}"#,
        ] {
            assert!(with(bad).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn stealth_takes_paths_and_names() {
        let stealth = |entry: &str, path: &str| {
            Settings {
                stealth: vec![entry.to_owned()],
                ..Settings::default()
            }
            .is_stealth(path)
        };
        assert!(stealth(r"E:\Work\Client", "e:/work/client/src"));
        assert!(!stealth(r"E:\Work\Client", r"E:\Work\Client2"));
        assert!(stealth("client", r"E:\Work\Client\src"));
        assert!(stealth(r"client\", r"E:\Work\Client\src"));
        assert!(!stealth("client", r"E:\Work\Clients"));
        assert!(stealth(r"E:\", r"E:\Work"));
        assert!(!stealth("  ", r"E:\Work"));
    }

    #[test]
    fn entries_that_could_never_match_are_told_apart() {
        for good in [
            "app",
            r"app\",
            r"E:\Work\App",
            "e:/work",
            r"E:\",
            r"\\server\share\x",
            "Çok Gizli",
        ] {
            assert!(can_match(good), "{good}");
        }
        for bad in [
            "",
            " ",
            "clients/acme",
            "~/x",
            "~",
            r"%USERPROFILE%\x",
            "acme*",
            r"E:\a\..\b",
            r".\x",
            "E:x",
        ] {
            assert!(!can_match(bad), "{bad}");
        }
    }
}
