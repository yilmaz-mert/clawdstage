//! The user's choices. A file that cannot be read in full is an error, never a default: a lost
//! Stealth entry would publish what it was there to hide.
//!
//! Versions of different age share the file. A name that this one does not know is kept with its value and
//! logged once, unless it looks like a misspelt privacy setting. An unknown value of a known setting is an
//! error, so a later version has to bring a new name rather than a new value for an old one.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use tokio::sync::watch;

use crate::{
    AppError, AppResult,
    discord::{ActivityType, Button, MAX_BUTTONS},
    identity, paths,
};

/// Below Windows' range for outgoing connections (49152 and up), which could occupy it by chance.
pub const DEFAULT_PORT: u16 = 47_650;

/// Of the settings page. The card's own words are English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Tr,
}

/// Every name in the file that means something to this version.
const KNOWN: [&str; 19] = [
    "showProject",
    "showFolder",
    "showFile",
    "showAgents",
    "showVerb",
    "showTimer",
    "activityType",
    "reportSeconds",
    "stealth",
    "port",
    "manageHooks",
    "language",
    "discordClientId",
    "hideIdleMinutes",
    "clawdstageButton",
    "projectButton",
    "customButton",
    "customButtonLabel",
    "customButtonUrl",
];

/// Those that publish more about the work when they are missing.
const PRIVACY: [&str; 5] = [
    "stealth",
    "showProject",
    "showAgents",
    "showVerb",
    "showTimer",
];

/// Names that are not in [`KNOWN`] end up in `unknown`, see [`Settings::load`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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
    /// `None` is the browser's. Left out of the file like the next one, which older versions can then read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// The user's own Discord application, whose name then stands on the card. `None` is ours.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "text_or_none"
    )]
    pub discord_client_id: Option<String>,
    /// How long a session that does nothing stays on the card; 0 is until it ends. Left out of the file
    /// then: versions up to 0.0.3 do not start with a name they do not know.
    #[serde(skip_serializing_if = "is_zero")]
    pub hide_idle_minutes: u32,
    /// A link to ClawdStage under the card. Left out of the file while it is off, like the next four.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub clawdstage_button: bool,
    /// A link to the project on GitHub, if everybody can see it there. GitHub is asked for that.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub project_button: bool,
    /// A link of the user's own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom_button: bool,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "text_or_none"
    )]
    pub custom_button_label: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "text_or_none"
    )]
    pub custom_button_url: Option<String>,
    /// What a later version has written, for [`Settings::save`] to put back. Skipped here, so that it does
    /// not get into the answers of the API. The values are never logged.
    #[serde(skip)]
    pub(crate) unknown: Map<String, Value>,
}

/// The settings as they are in the file.
#[derive(Serialize)]
struct Everything<'a> {
    #[serde(flatten)]
    known: &'a Settings,
    #[serde(flatten)]
    unknown: &'a Map<String, Value>,
}

/// The privacy setting that `name` was probably meant to be.
fn misspelt(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    PRIVACY
        .into_iter()
        .find(|known| distance(&name, &known.to_ascii_lowercase()) <= 2)
}

/// How many letters have to be added, left out or replaced to get from one word to the other.
fn distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut row: Vec<usize> = (0..=to.len()).collect();
    for (done, letter) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = done + 1;
        for (at, other) in to.iter().enumerate() {
            let replaced = diagonal + usize::from(letter != *other);
            diagonal = row[at + 1];
            row[at + 1] = replaced.min(diagonal + 1).min(row[at] + 1);
        }
    }
    row[to.len()]
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
const fn is_zero(number: &u32) -> bool {
    *number == 0
}

fn text_or_none<'de, D: Deserializer<'de>>(value: D) -> Result<Option<String>, D::Error> {
    let text = Option::<String>::deserialize(value)?.unwrap_or_default();
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// Discord's IDs are 64 bits, written in decimal.
fn is_snowflake(id: &str) -> bool {
    (17..=20).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && id.parse::<u64>().is_ok()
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
            language: None,
            discord_client_id: None,
            hide_idle_minutes: 0,
            clawdstage_button: false,
            project_button: false,
            custom_button: false,
            custom_button_label: None,
            custom_button_url: None,
            unknown: Map::new(),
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
    /// A missing file means the defaults. Unknown names are for [`Store`] to log: this is called often.
    pub fn load(file: &Path) -> AppResult<Self> {
        match fs::read(file) {
            Ok(bytes) => {
                let invalid = |why: String| {
                    AppError::InvalidInput(format!("{} is not valid: {why}", file.display()))
                };
                let bytes = without_bom(&bytes);
                // Straight from the text, which tells the line of a mistake and refuses a setting that is
                // there twice.
                let mut settings: Self =
                    serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
                let all: Map<String, Value> =
                    serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
                settings.unknown = all
                    .into_iter()
                    .filter(|(name, _)| !KNOWN.contains(&name.as_str()))
                    .collect();
                for name in settings.unknown.keys() {
                    if let Some(right) = misspelt(name) {
                        return Err(invalid(format!(
                            "there is no setting {name:?}, did you mean {right:?}?"
                        )));
                    }
                }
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
        if let Some(entry) = self.stealth.iter().find(|entry| !can_match(entry)) {
            return Err(AppError::NothingToHide(entry.clone()));
        }
        if let Some(id) = &self.discord_client_id
            && !is_snowflake(id)
        {
            return Err(AppError::BadApplicationId(id.clone()));
        }
        let (label, url) = (&self.custom_button_label, &self.custom_button_url);
        let is_complete = label.is_some() && url.is_some();
        if (self.custom_button && !is_complete)
            || label.as_deref().is_some_and(|text| !Button::is_label(text))
            || url.as_deref().is_some_and(|url| !Button::is_link(url))
        {
            return Err(AppError::BadButton);
        }
        Ok(())
    }

    /// The links under the card, the most important first. `project` is the one to the shown project.
    pub fn buttons(&self, project: Option<Button>) -> Vec<Button> {
        let ours = self
            .clawdstage_button
            .then_some((identity::APP_NAME, identity::PROJECT_URL));
        let own = self
            .custom_button_label
            .as_deref()
            .zip(self.custom_button_url.as_deref())
            .filter(|_| self.custom_button);
        // One that is not good has been refused by `check`.
        let button = |given: Option<(&str, &str)>| {
            given.and_then(|(label, url)| Button::new(label, url).ok())
        };
        let mut buttons: Vec<Button> = Vec::new();
        for next in [
            button(ours),
            project.filter(|_| self.project_button),
            button(own),
        ]
        .into_iter()
        .flatten()
        {
            if buttons.len() < MAX_BUTTONS && !buttons.iter().any(|known| known.leads_where(&next))
            {
                buttons.push(next);
            }
        }
        buttons
    }

    /// The application whose card is shown.
    pub fn discord_app(&self) -> &str {
        self.discord_client_id
            .as_deref()
            .unwrap_or(identity::DISCORD_CLIENT_ID)
    }

    /// Only the given values change. The ones that take effect at the next start are not for the page, and
    /// the Stealth list changes entry by entry: a whole one could drop what was added elsewhere.
    pub fn with(&self, changes: Map<String, Value>) -> AppResult<Self> {
        let mut all = serde_json::to_value(self)?;
        for (name, value) in changes {
            if ["port", "manageHooks", "stealth"].contains(&name.as_str()) {
                return Err(AppError::InvalidInput(format!(
                    "\"{name}\" is not changed this way"
                )));
            }
            // Also one that the file holds: what it means is not known here.
            if !KNOWN.contains(&name.as_str()) {
                return Err(AppError::InvalidInput(format!(
                    "there is no setting {name:?}"
                )));
            }
            all[name] = value;
        }
        let mut settings: Self = serde_json::from_value(all)?;
        settings.unknown = self.unknown.clone();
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
                settings.project_button,
            ]
        };
        let less = shown(old)
            .into_iter()
            .zip(shown(self))
            .any(|(old, new)| old && !new);
        let buttons = self.buttons(None);
        less || old.buttons(None).iter().any(|old| !buttons.contains(old))
            || self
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

    /// With what was unknown in the file it came from.
    pub fn save(&self, file: &Path) -> AppResult<()> {
        let mut bytes = serde_json::to_vec_pretty(&Everything {
            known: self,
            unknown: &self.unknown,
        })?;
        bytes.push(b'\n');
        write_atomic(file, &bytes)
    }

    pub fn is_stealth(&self, path: &str) -> bool {
        is_hidden(&self.stealth, path)
    }
}

/// Whether an entry of the Stealth list covers `path`.
pub fn is_hidden(stealth: &[String], path: &str) -> bool {
    stealth
        .iter()
        .map(|entry| entry.trim())
        .any(|entry| match paths::parts(entry).as_slice() {
            [] => false,
            [name] if !entry.contains(':') => paths::parts(path)
                .iter()
                .any(|part| paths::same(part, name)),
            _ => paths::below(entry, path).is_some(),
        })
}

/// The settings of a running program, in memory and in their file. Changes go one after the other.
pub struct Store {
    file: PathBuf,
    now: watch::Sender<Settings>,
    /// Whoever holds it has the turn. Set while the consent is taken back, but the file does not say so yet.
    withdrawn: Mutex<bool>,
}

impl Store {
    pub fn new(file: PathBuf, settings: Settings) -> Self {
        log_unknown(&settings, &Map::new());
        Self {
            file,
            now: watch::Sender::new(settings),
            withdrawn: Mutex::new(false),
        }
    }

    pub fn now(&self) -> Settings {
        self.now.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Settings> {
        self.now.subscribe()
    }

    /// Saves what `edit` makes of the settings, and makes it known. An error changes nothing.
    pub fn change(&self, edit: impl FnOnce(&mut Settings) -> AppResult<()>) -> AppResult<()> {
        self.change_in_turn(&mut self.turn(), edit)
    }

    /// Takes the user's consent back. That counts for the running program even if it cannot be saved now,
    /// which is an error; the next change that can be saved brings it into the file.
    pub fn withdraw_consent(&self) -> AppResult<()> {
        let mut withdrawn = self.turn();
        *withdrawn = true;
        let saved = self.change_in_turn(&mut withdrawn, |_| Ok(()));
        self.now
            .send_if_modified(|settings| std::mem::take(&mut settings.manage_hooks));
        saved
    }

    fn turn(&self) -> MutexGuard<'_, bool> {
        // A panic cannot have left it half done.
        self.withdrawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn change_in_turn(
        &self,
        withdrawn: &mut bool,
        edit: impl FnOnce(&mut Settings) -> AppResult<()>,
    ) -> AppResult<()> {
        // The file may have been edited by hand since the start. One that cannot be read is not replaced.
        let mut settings = if self.file.exists() {
            Settings::load(&self.file)?
        } else {
            self.now.borrow().clone()
        };
        if *withdrawn {
            settings.manage_hooks = false;
        }
        edit(&mut settings)?;
        settings.save(&self.file)?;
        *withdrawn = false;
        log_unknown(&settings, &self.now.borrow().unknown);
        self.now.send_replace(settings);
        Ok(())
    }
}

/// Says which names are not known, except for those `told` before. Never their values.
fn log_unknown(settings: &Settings, told: &Map<String, Value>) {
    for name in settings.unknown.keys() {
        if !told.contains_key(name) {
            tracing::warn!(
                "the setting {name:?} is not known to this version, and is kept as it is"
            );
        }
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
    use serde_json::json;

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
            // The second one would take the place of the first.
            r#"{"stealth":["x"],"stealth":[]}"#,
            r#"{"discordClientId":"12"}"#,
            // Values are not kept like names: what they mean for the card is not known.
            r#"{"language":"de"}"#,
            r#"{"activityType":"juggling"}"#,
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

    /// Without `..`, so that a new setting has to be added here, and then to `KNOWN`.
    #[test]
    fn every_setting_is_known_and_none_looks_like_a_mistake() -> AppResult<()> {
        let all = serde_json::to_value(Settings {
            show_project: true,
            show_folder: true,
            show_file: true,
            show_agents: true,
            show_verb: true,
            show_timer: true,
            activity_type: ActivityType::Playing,
            report_seconds: 1,
            stealth: Vec::new(),
            port: 1,
            manage_hooks: true,
            language: Some(Language::En),
            discord_client_id: Some(String::new()),
            hide_idle_minutes: 1,
            clawdstage_button: true,
            project_button: true,
            custom_button: true,
            custom_button_label: Some(String::new()),
            custom_button_url: Some(String::new()),
            unknown: Map::new(),
        })?;
        let names: Vec<&String> = all.as_object().into_iter().flat_map(Map::keys).collect();
        assert_eq!(names, KNOWN);
        // A new setting that is too much like one of `PRIVACY` would keep older versions from starting.
        for name in KNOWN {
            let expected = PRIVACY.into_iter().find(|known| *known == name);
            assert_eq!(misspelt(name), expected, "{name}");
        }
        Ok(())
    }

    #[test]
    fn letters_apart() {
        for (from, to, expected) in [
            ("", "", 0),
            ("", "abc", 3),
            ("stealth", "stealth", 0),
            ("stelth", "stealth", 1),
            ("stealht", "stealth", 2),
            ("kitten", "sitting", 3),
            ("çok", "cok", 1),
        ] {
            assert_eq!(distance(from, to), expected, "{from} {to}");
            assert_eq!(distance(to, from), expected, "{to} {from}");
        }
    }

    /// What a later version could have written.
    const FUTURE: &str = r#"{
  "fromTheFuture": 1,
  "showFile": true,
  "theme": { "dark": [1, 2.5, null, { "deep": "yes" }], "name": "Çok \"gizli\"" },
  "stealth": ["secret"],
  "host": null,
  "windows": [true, -7, "x"]
}"#;

    /// The names no version knows yet, with their values and in their order.
    fn foreign(file: &Path) -> AppResult<Vec<(String, Value)>> {
        let all: Map<String, Value> = serde_json::from_slice(&fs::read(file)?)?;
        Ok(all
            .into_iter()
            .filter(|(name, _)| {
                ["fromTheFuture", "theme", "host", "windows"].contains(&name.as_str())
            })
            .collect())
    }

    #[test]
    fn a_setting_from_a_later_version_is_no_reason_to_fail() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        fs::write(&file, FUTURE)?;
        let settings = Settings::load(&file)?;
        assert!(settings.show_file && settings.is_stealth(r"E:\secret"));
        assert_eq!(settings.port, DEFAULT_PORT);
        Ok(())
    }

    #[test]
    fn settings_from_a_later_version_survive_every_change() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        fs::write(&file, FUTURE)?;
        let before = foreign(&file)?;
        assert_eq!(before.len(), 4);

        // As the hook commands do it.
        let mut settings = Settings::load(&file)?;
        settings.manage_hooks = true;
        settings.save(&file)?;
        assert_eq!(foreign(&file)?, before);

        let store = Store::new(file.clone(), Settings::load(&file)?);
        store.change(|settings| {
            *settings = settings.with(serde_json::from_str(r#"{"showFile":false}"#)?)?;
            Ok(())
        })?;
        assert_eq!(foreign(&file)?, before);
        store.change(|settings| settings.hide("app"))?;
        assert_eq!(foreign(&file)?, before);
        store.change(|settings| {
            settings.unhide("secret");
            Ok(())
        })?;
        assert_eq!(foreign(&file)?, before);

        let saved = Settings::load(&file)?;
        assert!(saved.manage_hooks && !saved.show_file);
        assert_eq!(saved.stealth, ["app"]);
        assert_eq!(store.now(), saved);

        // Also when somebody deletes the file under a running program.
        fs::remove_file(&file)?;
        store.change(|settings| settings.hide("other"))?;
        assert_eq!(foreign(&file)?, before);
        Ok(())
    }

    /// Otherwise the project would be published that the entry was there to hide.
    #[test]
    fn a_misspelt_privacy_setting_is_an_error() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        for (wrong, right) in [
            ("stelth", "stealth"),
            ("stealht", "stealth"),
            ("Stealth", "stealth"),
            ("showprojct", "showProject"),
            ("show_project", "showProject"),
            ("showAgent", "showAgents"),
            ("showVerbs", "showVerb"),
            ("SHOWTIMER", "showTimer"),
        ] {
            let text = json!({ "showFile": true, wrong: ["private words"] }).to_string();
            fs::write(&file, &text)?;
            let Err(error) = Settings::load(&file) else {
                return Err(AppError::InvalidInput(format!("{wrong} was accepted")));
            };
            let error = error.to_string();
            assert!(
                error.contains(&format!("\"{wrong}\"")) && error.contains(&format!("\"{right}\"")),
                "{error}"
            );
            assert!(!error.contains("private words"), "{error}");
            let store = Store::new(file.clone(), Settings::default());
            assert!(store.change(|settings| settings.hide("app")).is_err());
            assert_eq!(fs::read_to_string(&file)?, text);
        }
        // A slip in one of the others publishes nothing more.
        fs::write(&file, r#"{"showFoldr":true,"prot":1,"langauge":"de"}"#)?;
        assert_eq!(Settings::load(&file)?.port, DEFAULT_PORT);
        Ok(())
    }

    /// Written by the version before `language` and `discordClientId`.
    #[test]
    fn a_file_from_an_older_version_still_loads_and_an_older_version_can_read_ours() -> AppResult<()>
    {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        let old = r#"{
  "showProject": true,
  "showFolder": false,
  "showFile": true,
  "showAgents": true,
  "showVerb": true,
  "showTimer": true,
  "activityType": "watching",
  "reportSeconds": 60,
  "stealth": [
    "secret"
  ],
  "port": 47650,
  "manageHooks": true
}
"#;
        fs::write(&file, old)?;
        let settings = Settings::load(&file)?;
        assert!(settings.show_file && settings.manage_hooks && settings.is_stealth(r"E:\secret"));
        assert_eq!(settings.discord_app(), "1585705796497440780");
        // Up to 0.0.3 it knows no other names, and refuses them.
        settings.save(&file)?;
        assert_eq!(fs::read_to_string(&file)?, old);
        Ok(())
    }

    #[test]
    fn a_discord_app_of_ones_own() -> AppResult<()> {
        let with = |json: &str| Settings::default().with(serde_json::from_str(json)?);
        for good in [
            "12345678901234567",
            "1585705796497440781",
            "10000000000000000000",
        ] {
            let settings = with(&format!(r#"{{"discordClientId":" {good} "}}"#))?;
            assert_eq!(settings.discord_app(), good);
        }
        for bad in [
            "1234567890123456",
            "123456789012345678901",
            // As long as it may be, but more than Discord's 64 bits hold.
            "99999999999999999999",
            "15857057964974407x1",
            "-1585705796497440781",
            "１５８５７０５７９６４９７４４０７８",
        ] {
            let result = with(&format!(r#"{{"discordClientId":"{bad}"}}"#));
            assert!(
                matches!(result, Err(AppError::BadApplicationId(_))),
                "{bad}"
            );
        }
        assert!(with(r#"{"discordClientId":1585705796497440781}"#).is_err());
        let own = with(r#"{"discordClientId":"1585705796497440781"}"#)?;
        for none in ["null", r#""""#, r#""  ""#] {
            let settings = own.with(serde_json::from_str(&format!(
                r#"{{"discordClientId":{none}}}"#
            ))?)?;
            assert_eq!(settings, Settings::default());
        }
        Ok(())
    }

    #[test]
    fn an_idle_card_stays_unless_the_user_says_how_long() -> AppResult<()> {
        let with = |json: &str| Settings::default().with(serde_json::from_str(json)?);
        assert_eq!(Settings::default().hide_idle_minutes, 0);
        let chosen = with(r#"{"hideIdleMinutes":30}"#)?;
        assert_eq!(serde_json::to_value(&chosen)?["hideIdleMinutes"], 30);
        let back = chosen.with(serde_json::from_str(r#"{"hideIdleMinutes":0}"#)?)?;
        assert_eq!(back, Settings::default());
        // An older version could not start with it.
        assert_eq!(serde_json::to_value(&back)?.get("hideIdleMinutes"), None);
        for bad in ["-1", "null", "\"5\"", "1.5"] {
            assert!(
                with(&format!(r#"{{"hideIdleMinutes":{bad}}}"#)).is_err(),
                "{bad}"
            );
        }
        Ok(())
    }

    #[test]
    fn there_is_no_button_until_the_user_wants_one() -> AppResult<()> {
        let with = |json: &str| Settings::default().with(serde_json::from_str(json)?);
        let project = Button::new("ClawdStage", "https://github.com/yilmaz-mert/clawdstage")?;
        let own = Button::new("GitHub", "https://github.com/me")?;
        assert_eq!(Settings::default().buttons(None), []);
        // Older versions could not read a file that names them.
        let plain = serde_json::to_string(&Settings::default())?;
        assert!(!plain.contains("utton"), "{plain}");

        assert_eq!(
            with(r#"{"clawdstageButton":true}"#)?.buttons(None),
            std::slice::from_ref(&project)
        );
        let both = with(
            r#"{"clawdstageButton":true,"customButton":true,"customButtonLabel":" GitHub ","customButtonUrl":" https://github.com/me "}"#,
        )?;
        assert_eq!(both.buttons(None), [project, own.clone()]);
        let one = both.with(serde_json::from_str(r#"{"clawdstageButton":false}"#)?)?;
        assert_eq!(one.buttons(None), [own]);
        // Switched off, the text and the address stay for the next time.
        let off = one.with(serde_json::from_str(r#"{"customButton":false}"#)?)?;
        assert_eq!(off.buttons(None), []);
        assert_eq!(off.custom_button_label.as_deref(), Some("GitHub"));
        let none = off.with(serde_json::from_str(
            r#"{"customButtonLabel":"","customButtonUrl":null}"#,
        )?)?;
        assert_eq!(none, Settings::default());

        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        both.save(&file)?;
        assert_eq!(Settings::load(&file)?, both);
        Ok(())
    }

    #[test]
    fn a_button_that_could_not_be_shown_is_an_error() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        for bad in [
            r#"{"customButton":true}"#,
            r#"{"customButton":true,"customButtonLabel":"GitHub"}"#,
            r#"{"customButton":true,"customButtonLabel":"  ","customButtonUrl":"https://github.com"}"#,
            r#"{"customButton":true,"customButtonUrl":"https://github.com"}"#,
            r#"{"customButton":true,"customButtonLabel":"GitHub","customButtonUrl":"http://github.com"}"#,
            // Also while it is off: switching it on has to work.
            r#"{"customButtonLabel":"x"}"#,
            r#"{"customButtonLabel":"123456789012345678901234567890123"}"#,
            r#"{"customButtonUrl":"javascript:alert(1)"}"#,
        ] {
            let result = Settings::default().with(serde_json::from_str(bad)?);
            assert!(matches!(result, Err(AppError::BadButton)), "{bad}");
            fs::write(&file, bad)?;
            assert!(Settings::load(&file).is_err(), "{bad}");
        }
        for bad in [r#"{"customButton":"yes"}"#, r#"{"customButtonUrl":1}"#] {
            assert!(
                Settings::default()
                    .with(serde_json::from_str(bad)?)
                    .is_err(),
                "{bad}"
            );
        }
        Ok(())
    }

    #[test]
    fn two_buttons_at_most_and_never_two_to_one_place() -> AppResult<()> {
        let labels = |json: &str, project: Option<(&str, &str)>| -> AppResult<Vec<String>> {
            let all = r#"{"clawdstageButton":true,"projectButton":true,"customButton":true,"customButtonLabel":"My GitHub","customButtonUrl":"https://github.com/me"}"#;
            let settings = Settings::default()
                .with(serde_json::from_str(all)?)?
                .with(serde_json::from_str(json)?)?;
            let project = project.and_then(|(name, url)| Button::to_project(name, url));
            let buttons = serde_json::to_value(settings.buttons(project))?;
            Ok(buttons
                .as_array()
                .into_iter()
                .flatten()
                .map(|button| button["label"].as_str().unwrap_or_default().to_owned())
                .collect())
        };
        let app = Some(("app", "https://github.com/me/app"));
        assert_eq!(labels("{}", app)?, ["ClawdStage", "app"]);
        // The user's own takes the place of a project without a page.
        assert_eq!(labels("{}", None)?, ["ClawdStage", "My GitHub"]);
        assert_eq!(
            labels(r#"{"clawdstageButton":false}"#, app)?,
            ["app", "My GitHub"]
        );
        assert_eq!(
            labels(r#"{"projectButton":false}"#, app)?,
            ["ClawdStage", "My GitHub"]
        );
        // Somebody at work on ClawdStage itself.
        let ours = Some(("clawdstage", "https://github.com/Yilmaz-Mert/ClawdStage"));
        assert_eq!(labels("{}", ours)?, ["ClawdStage", "My GitHub"]);
        assert_eq!(
            labels(r#"{"clawdstageButton":false}"#, ours)?,
            ["clawdstage", "My GitHub"]
        );
        Ok(())
    }

    /// The card with the old link does not wait for its turn to go.
    #[test]
    fn a_button_that_goes_or_changes_is_taken_back() -> AppResult<()> {
        let none = Settings::default();
        let one = none.with(serde_json::from_str(
            r#"{"customButton":true,"customButtonLabel":"GitHub","customButtonUrl":"https://github.com/me"}"#,
        )?)?;
        let other = one.with(serde_json::from_str(
            r#"{"customButtonUrl":"https://github.com/other"}"#,
        )?)?;
        let more = one.with(serde_json::from_str(r#"{"clawdstageButton":true}"#)?)?;
        assert!(none.takes_back_from(&one) && other.takes_back_from(&one));
        assert!(one.takes_back_from(&more));
        assert!(!one.takes_back_from(&none) && !more.takes_back_from(&one));
        let project = one.with(serde_json::from_str(r#"{"projectButton":true}"#)?)?;
        assert!(one.takes_back_from(&project) && !project.takes_back_from(&one));
        Ok(())
    }

    #[test]
    fn the_language_is_open_until_it_is_chosen() -> AppResult<()> {
        let with = |json: &str| Settings::default().with(serde_json::from_str(json)?);
        assert_eq!(Settings::default().language, None);
        assert_eq!(with(r#"{"language":"tr"}"#)?.language, Some(Language::Tr));
        assert_eq!(with(r#"{"language":"en"}"#)?.language, Some(Language::En));
        assert_eq!(with(r#"{"language":null}"#)?.language, None);
        assert!(with(r#"{"language":"de"}"#).is_err());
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

    /// The page and the hooks save from different threads, and people edit the file by hand.
    #[test]
    fn nothing_is_lost_between_two_who_save() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("settings.json");
        let store = Store::new(file.clone(), Settings::default());
        let hide = |name: String| store.change(|settings| settings.hide(&name));
        std::thread::scope(|scope| {
            for thread in 0..4 {
                scope.spawn(move || (0..10).try_for_each(|n| hide(format!("{thread}-{n}"))));
            }
        });
        assert_eq!(Settings::load(&file)?.stealth.len(), 40);
        assert_eq!(*store.subscribe().borrow(), Settings::load(&file)?);

        fs::write(&file, r#"{"stealth":["by hand"]}"#)?;
        store.change(|settings| settings.hide("app"))?;
        assert_eq!(Settings::load(&file)?.stealth, ["by hand", "app"]);

        assert!(store.change(|settings| settings.hide("*")).is_err());
        fs::write(&file, "{ broken")?;
        assert!(store.change(|settings| settings.hide("other")).is_err());
        assert_eq!(fs::read_to_string(&file)?, "{ broken");
        assert_eq!(store.subscribe().borrow().stealth, ["by hand", "app"]);
        Ok(())
    }
}
