//! The user's own Claude Code folder and what we read from its settings.

use std::{fs, path::PathBuf};

use serde_json::Value;

use crate::{AppError, AppResult, settings::without_bom, verbs::CustomVerbs};

pub fn config_dir() -> AppResult<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(folder) if !folder.is_empty() => Ok(folder.into()),
        _ => std::env::home_dir()
            .map(|home| home.join(".claude"))
            .ok_or_else(|| AppError::InvalidInput("the home folder is unknown".to_owned())),
    }
}

/// `spinnerVerbs` from the user's settings. Project settings are left out on purpose: they would put a
/// repository author's words on the user's profile.
pub fn custom_verbs(claude_dir: &std::path::Path) -> CustomVerbs {
    fs::read(claude_dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(without_bom(&bytes)).ok())
        .map(|settings| parse(&settings["spinnerVerbs"]))
        .unwrap_or_default()
}

fn parse(setting: &Value) -> CustomVerbs {
    let Some(verbs) = setting["verbs"].as_array() else {
        return CustomVerbs::None;
    };
    let verbs: Vec<String> = verbs
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|verb| !verb.is_empty())
        .map(str::to_owned)
        .collect();
    match setting["mode"].as_str() {
        Some("replace") => CustomVerbs::Replace(verbs),
        Some("append") => CustomVerbs::Append(verbs),
        _ => CustomVerbs::None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn both_modes_are_read_and_nonsense_is_not() {
        let moon = || vec!["Moonwalking".to_owned()];
        assert_eq!(
            parse(&json!({ "mode": "append", "verbs": ["Moonwalking", 3, " "] })),
            CustomVerbs::Append(moon())
        );
        assert_eq!(
            parse(&json!({ "mode": "replace", "verbs": ["Moonwalking"] })),
            CustomVerbs::Replace(moon())
        );
        for nonsense in [
            json!(null),
            json!("x"),
            json!({ "verbs": ["x"] }),
            json!({ "mode": "append" }),
        ] {
            assert_eq!(parse(&nonsense), CustomVerbs::None);
        }
    }
}
