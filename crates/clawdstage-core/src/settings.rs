//! The user's choices. A file that cannot be read in full is an error, never a default: a lost
//! Stealth entry would publish what it was there to hide.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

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
                match settings.stealth.iter().find(|entry| !can_match(entry)) {
                    Some(entry) => Err(invalid(format!(
                        "the Stealth entry \"{entry}\" would hide nothing; give a full path or a folder name"
                    ))),
                    None => Ok(settings),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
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

/// Whether a Stealth entry has one of the two forms [`Settings::is_stealth`] understands.
fn can_match(entry: &str) -> bool {
    let entry = entry.trim();
    let parts = paths::parts(entry);
    let plain = parts
        .iter()
        .all(|part| !matches!(*part, "." | ".." | "~") && !part.contains(['*', '?', '%']));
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
