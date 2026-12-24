//! "Start with Windows": a value in the user's own Run key.

use clawdstage_core::{AppResult, identity::APP_NAME};
use winsafe::{HKEY, RegistryValue, SysResult, co};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and the Settings app note what the user has switched off there.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Whether Windows will start this very program.
pub fn is_on() -> bool {
    let Ok(command) = command() else {
        return false;
    };
    let ours = HKEY::CURRENT_USER
        .RegGetValue(Some(RUN), Some(APP_NAME), co::RRF::RT_REG_SZ)
        .is_ok_and(
            |value| matches!(value, RegistryValue::Sz(text) if text.eq_ignore_ascii_case(&command)),
        );
    ours && !HKEY::CURRENT_USER
        .RegGetValue(Some(APPROVED), Some(APP_NAME), co::RRF::RT_REG_BINARY)
        .is_ok_and(|value| matches!(value, RegistryValue::Binary(state) if switched_off(&state)))
}

pub fn set(on: bool) -> AppResult<()> {
    if on {
        HKEY::CURRENT_USER
            .RegSetKeyValue(Some(RUN), Some(APP_NAME), RegistryValue::Sz(command()?))
            .map_err(std::io::Error::other)?;
    } else {
        delete(RUN)?;
    }
    // Without a note of its own the entry counts as switched on.
    delete(APPROVED)
}

fn command() -> AppResult<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

fn delete(key: &str) -> AppResult<()> {
    let deleted: SysResult<()> = HKEY::CURRENT_USER
        .RegOpenKeyEx(Some(key), co::REG_OPTION::default(), co::KEY::SET_VALUE)
        .and_then(|key| key.RegDeleteValue(Some(APP_NAME)));
    match deleted {
        Ok(()) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(()),
        Err(error) => Err(std::io::Error::other(error).into()),
    }
}

/// The first byte is even while the entry is on.
fn switched_off(state: &[u8]) -> bool {
    state.first().is_some_and(|flag| flag % 2 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_managers_note_is_understood() {
        assert!(!switched_off(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!switched_off(&[6, 0, 0, 0]));
        assert!(switched_off(&[3, 0, 0, 0, 0x12, 0x34]));
        assert!(!switched_off(&[]));
    }
}
