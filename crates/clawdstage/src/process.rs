//! Other programs: whether one still runs, and how to start one.

use clawdstage_core::event::Millis;
use winsafe::{HPROCESS, co};

/// Or a console would flash up under the program that has none.
pub const NO_WINDOW: u32 = 0x0800_0000;

/// The exit code of a process that has not ended.
const STILL_ACTIVE: u32 = 259;

/// Windows counts in 100 nanoseconds since 1601.
const UNIX_EPOCH: u64 = 116_444_736_000_000_000;

/// Whether the process with this number runs, and did so already at `then`: Windows gives the numbers out
/// again. `None` if Windows does not tell, as with its own services.
pub fn runs(pid: u32, then: Millis) -> Option<bool> {
    let process = match HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, pid) {
        Ok(process) => process,
        Err(error) => return (error == co::ERROR::INVALID_PARAMETER).then_some(false),
    };
    if process
        .GetExitCodeProcess()
        .is_ok_and(|code| code != STILL_ACTIVE)
    {
        return Some(false);
    }
    let (created, ..) = process.GetProcessTimes().ok()?;
    let created = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
    Some(created.saturating_sub(UNIX_EPOCH) / 10_000 <= then)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clawdstage_core::engine::now;

    #[test]
    fn a_process_runs_from_its_start_to_its_end() -> std::io::Result<()> {
        let before = now().saturating_sub(60_000);
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()?;
        let pid = child.id();
        assert_eq!(runs(pid, now()), Some(true));
        assert_eq!(
            runs(pid, before),
            Some(false),
            "its number belonged to another one"
        );
        child.kill()?;
        child.wait()?;
        // Its handle is still open here, and Windows keeps the number that long.
        assert_eq!(runs(pid, now()), Some(false));
        drop(child);
        assert_eq!(runs(pid, now()), Some(false));
        // "System", which is there and tells nothing.
        assert_ne!(runs(4, now()), Some(false));
        Ok(())
    }
}
