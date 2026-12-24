//! Our hooks in the user's `~/.claude/settings.json`. That file is theirs: everything else in it keeps
//! its value, its order and its layout, and a file we cannot read is left alone.

use std::{fs, path::Path};

use serde::Serialize;
use serde_json::{Map, Value, json, ser::PrettyFormatter};

use super::hook::EVENTS;
use crate::{AppError, AppResult, settings::write_atomic};

/// Marks a hook as ours, whatever its port or token. Never change it: older entries must stay removable.
pub const HOOK_PATH: &str = "/clawdstage/hook";
/// Seconds. Claude Code waits this long for us before every tool, at worst.
const TIMEOUT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hooks {
    Absent,
    /// Some are missing, or they point to another port or carry another token.
    Outdated,
    Present,
}

pub fn status(file: &Path, port: u16, token: &str) -> AppResult<Hooks> {
    let Some(text) = read(file)? else {
        return Ok(Hooks::Absent);
    };
    let before = parse(file, &text)?;
    let mut without = before.clone();
    if !remove_from(&mut without) {
        return Ok(Hooks::Absent);
    }
    add_to(&mut without, port, token)?;
    Ok(if without == before {
        Hooks::Present
    } else {
        Hooks::Outdated
    })
}

/// Settings of the user's own, or of their organisation, that keep our hooks from running.
pub fn obstacles(file: &Path, port: u16) -> AppResult<Vec<&'static str>> {
    let Some(text) = read(file)? else {
        return Ok(Vec::new());
    };
    let settings = parse(file, &text)?;
    let mut found = Vec::new();
    if settings["disableAllHooks"] == json!(true) {
        found.push("disableAllHooks is on");
    }
    if let Some(allowed) = settings["allowedHttpHookUrls"].as_array()
        && !allowed
            .iter()
            .filter_map(Value::as_str)
            .any(|pattern| allows(pattern, &url(port)))
    {
        found.push("allowedHttpHookUrls does not list our address");
    }
    Ok(found)
}

/// Adds our hooks, or brings them up to date. The untouched original is kept as `backup`.
pub fn add(file: &Path, backup: &Path, port: u16, token: &str) -> AppResult<()> {
    change(file, Some(backup), |settings| {
        remove_from(settings);
        add_to(settings, port, token)
    })
}

/// Takes out our hooks and nothing else.
pub fn remove(file: &Path) -> AppResult<()> {
    change(file, None, |settings| {
        remove_from(settings);
        Ok(())
    })
}

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}{HOOK_PATH}")
}

/// `*` stands for anything, as in Claude Code's own setting.
fn allows(pattern: &str, url: &str) -> bool {
    let Some((head, tail)) = pattern.split_once('*') else {
        return pattern == url;
    };
    let Some(rest) = url.strip_prefix(head) else {
        return false;
    };
    tail.is_empty()
        || (0..=rest.len())
            .filter_map(|at| rest.get(at..))
            .any(|rest| allows(tail, rest))
}

fn is_ours(hook: &Value) -> bool {
    hook["type"] == "http"
        && hook["url"]
            .as_str()
            .is_some_and(|url| url.ends_with(HOOK_PATH))
}

fn add_to(settings: &mut Value, port: u16, token: &str) -> AppResult<()> {
    let odd = || {
        AppError::InvalidInput(
            "the hooks in Claude Code's settings have an unexpected shape".to_owned(),
        )
    };
    let root = settings.as_object_mut().ok_or_else(odd)?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(odd)?;
    for event in EVENTS {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(odd)?;
        groups.push(json!({ "hooks": [{
            "type": "http",
            "url": url(port),
            "headers": { "Authorization": format!("Bearer {token}") },
            "timeout": TIMEOUT,
        }] }));
    }
    Ok(())
}

/// Returns whether there was anything. What only we had filled goes with it; what was empty before stays.
fn remove_from(settings: &mut Value) -> bool {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut any = false;
    hooks.retain(|_, groups| {
        let Some(groups) = groups.as_array_mut() else {
            return true;
        };
        let mut touched = false;
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = handlers.len();
            handlers.retain(|hook| !is_ours(hook));
            let ours = handlers.len() < before;
            touched |= ours;
            !(ours && handlers.is_empty())
        });
        any |= touched;
        !(touched && groups.is_empty())
    });
    if any && hooks.is_empty() {
        settings
            .as_object_mut()
            .and_then(|root| root.shift_remove("hooks"));
    }
    any
}

fn read(file: &Path) -> AppResult<Option<String>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn parse(file: &Path, text: &str) -> AppResult<Value> {
    let settings: Value = serde_json::from_str(text).map_err(|error| {
        AppError::InvalidInput(format!(
            "{} is not valid JSON and was left alone: {error}",
            file.display()
        ))
    })?;
    if settings.is_object() {
        Ok(settings)
    } else {
        Err(AppError::InvalidInput(format!(
            "{} is not a JSON object",
            file.display()
        )))
    }
}

fn change(
    file: &Path,
    backup: Option<&Path>,
    edit: impl Fn(&mut Value) -> AppResult<()>,
) -> AppResult<()> {
    // Dotfile managers link this file: write to where it really is, not over the link.
    let file = &fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    // Claude Code writes this file too. If it changed under our hands, start over.
    for _ in 0..5 {
        let before = read(file)?;
        let mut settings = match &before {
            Some(text) => parse(file, text)?,
            None => Value::Object(Map::new()),
        };
        let original = settings.clone();
        edit(&mut settings)?;
        if settings == original {
            return Ok(());
        }
        if let (Some(backup), Some(text)) = (backup, &before)
            && !remove_from(&mut original.clone())
        {
            write_atomic(backup, text.as_bytes())?;
        }
        let after = render(&settings, before.as_deref().unwrap_or("{\n  \n}\n"))?;
        if read(file)? == before {
            return write_atomic(file, after.as_bytes());
        }
    }
    Err(AppError::InvalidInput(format!(
        "{} keeps changing; try again",
        file.display()
    )))
}

/// Writes JSON in the layout of `like`: its indentation, line ends and last line break.
fn render(settings: &Value, like: &str) -> AppResult<String> {
    let indent: String = like
        .lines()
        .skip(1)
        .map(|line| {
            line.chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect::<String>()
        })
        .find(|indent| !indent.is_empty())
        .unwrap_or_else(|| "  ".to_owned());
    let mut bytes = Vec::new();
    let formatter = PrettyFormatter::with_indent(indent.as_bytes());
    settings.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, formatter,
    ))?;
    let mut text = String::from_utf8(bytes).map_err(std::io::Error::other)?;
    if like.ends_with('\n') {
        text.push('\n');
    }
    Ok(if like.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const USERS: &str = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "rtk hook claude"
          }
        ]
      }
    ],
    "Stop": []
  },
  "zebra": 1.0,
  "apple": "ü"
}
"#;

    struct Files {
        folder: tempfile::TempDir,
    }
    impl Files {
        fn with(text: &str) -> AppResult<Self> {
            let files = Self {
                folder: tempfile::tempdir()?,
            };
            fs::write(files.settings(), text)?;
            Ok(files)
        }
        fn settings(&self) -> std::path::PathBuf {
            self.folder.path().join("settings.json")
        }
        fn backup(&self) -> std::path::PathBuf {
            self.folder.path().join("backup.json")
        }
        fn add(&self, port: u16) -> AppResult<()> {
            add(&self.settings(), &self.backup(), port, "token")
        }
    }

    #[test]
    fn adding_and_removing_leaves_the_file_as_it_was() -> AppResult<()> {
        let layouts = [
            USERS.to_owned(),
            USERS.replace("  ", "\t"),
            USERS.replace('\n', "\r\n"),
            USERS.trim_end().to_owned(),
        ];
        for text in layouts {
            let files = Files::with(&text)?;
            files.add(1)?;
            files.add(1)?;
            files.add(2)?;
            let added: Value = serde_json::from_str(&fs::read_to_string(files.settings())?)?;
            assert_eq!(
                added["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
                "rtk hook claude"
            );
            assert_eq!(
                added["hooks"]["PreToolUse"].as_array().map(Vec::len),
                Some(2)
            );
            assert_eq!(
                added["hooks"]["Interrupt"][0]["hooks"][0]["url"],
                "http://127.0.0.1:2/clawdstage/hook"
            );
            assert_eq!(added["hooks"]["Interrupt"][0]["hooks"][0]["timeout"], 1);
            assert_eq!(fs::read_to_string(files.backup())?, text);
            remove(&files.settings())?;
            // `Stop` was empty before us; an empty list does nothing, so it may go with our entry.
            let left: Value = serde_json::from_str(&fs::read_to_string(files.settings())?)?;
            let mut expected: Value = serde_json::from_str(&text)?;
            if let Some(hooks) = expected["hooks"].as_object_mut() {
                hooks.shift_remove("Stop");
            }
            assert_eq!(left, expected);
        }
        Ok(())
    }

    #[test]
    fn a_file_without_empty_lists_comes_back_byte_for_byte() -> AppResult<()> {
        let text = USERS.replace(",\n    \"Stop\": []", "");
        let files = Files::with(&text)?;
        files.add(1)?;
        remove(&files.settings())?;
        assert_eq!(fs::read_to_string(files.settings())?, text);
        Ok(())
    }

    #[test]
    fn status_sees_what_is_there() -> AppResult<()> {
        let files = Files::with(USERS)?;
        let status = |port, token| status(&files.settings(), port, token);
        assert_eq!(status(1, "token")?, Hooks::Absent);
        files.add(1)?;
        assert_eq!(status(1, "token")?, Hooks::Present);
        assert_eq!(status(2, "token")?, Hooks::Outdated);
        assert_eq!(status(1, "other")?, Hooks::Outdated);
        Ok(())
    }

    #[test]
    fn a_missing_file_is_made_and_a_broken_one_is_left_alone() -> AppResult<()> {
        let files = Files {
            folder: tempfile::tempdir()?,
        };
        remove(&files.settings())?;
        assert!(!files.settings().exists());
        files.add(1)?;
        assert_eq!(status(&files.settings(), 1, "token")?, Hooks::Present);
        for broken in [
            "",
            "{ // comment\n}",
            "[]",
            r#"{"hooks":[]}"#,
            r#"{"hooks":{"Stop":{}}}"#,
        ] {
            fs::write(files.settings(), broken)?;
            assert!(files.add(1).is_err(), "{broken}");
            assert_eq!(fs::read_to_string(files.settings())?, broken);
        }
        Ok(())
    }

    #[test]
    fn obstacles_are_named() -> AppResult<()> {
        let found = |text: &str| -> AppResult<usize> {
            let files = Files::with(text)?;
            Ok(obstacles(&files.settings(), 47650)?.len())
        };
        assert_eq!(found(USERS)?, 0);
        assert_eq!(
            found(r#"{"disableAllHooks":true,"allowedHttpHookUrls":[]}"#)?,
            2
        );
        assert_eq!(found(r#"{"allowedHttpHookUrls":["https://x/*"]}"#)?, 1);
        assert_eq!(
            found(r#"{"allowedHttpHookUrls":["http://127.0.0.1:*"]}"#)?,
            0
        );
        assert_eq!(found(r#"{"allowedHttpHookUrls":["http://*/hook"]}"#)?, 0);
        Ok(())
    }
}
