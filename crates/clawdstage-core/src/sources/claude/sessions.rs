//! `~/.claude/sessions/<pid>.json`: what each running session says about itself.
//!
//! The layout is not documented, so this only fills gaps the hooks leave (see docs/milestone-0.md) and
//! anything unexpected is skipped. The `.key` files beside them are none of our business.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::Deserialize;

use crate::event::{EventKind, Millis, StageEvent, Status};

/// Other kinds (`sdk-cli`, `claude-desktop`…) are scripts or out of scope.
const SHOWN_ENTRYPOINTS: [&str; 2] = ["cli", "claude-vscode"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Content {
    session_id: String,
    /// Where it started; a later `cd` does not change it.
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    entrypoint: Option<String>,
    /// Which computer the number of the process belongs to: `win32:<name>`.
    #[serde(default)]
    pid_domain: Option<String>,
}

#[derive(Debug)]
struct Known {
    modified: Millis,
    content: Option<Content>,
    missed: bool,
    /// Whether its process is there; `None` if that cannot be found out.
    running: Option<bool>,
}

#[derive(Debug)]
pub struct SessionFiles {
    folder: PathBuf,
    known: BTreeMap<OsString, Known>,
    runs: fn(u32, Millis) -> Option<bool>,
}

/// The process that wrote the file, if it is one of Windows'.
fn pid(name: &OsStr, content: &Content) -> Option<u32> {
    let domain = content.pid_domain.as_deref();
    domain
        .is_none_or(|domain| domain.starts_with("win32"))
        .then(|| name.to_str()?.strip_suffix(".json")?.parse().ok())
        .flatten()
}

impl SessionFiles {
    /// `runs`: whether the process with this number runs, and did so already at that time; `None` if that
    /// cannot be found out.
    pub fn new(claude_dir: &Path, runs: fn(u32, Millis) -> Option<bool>) -> Self {
        Self {
            folder: claude_dir.join("sessions"),
            known: BTreeMap::new(),
            runs,
        }
    }

    /// What every session says now. Repeats itself: the events are statements, not changes.
    pub fn poll(&mut self) -> Vec<StageEvent> {
        let mut seen = Vec::new();
        let mut gone = Vec::new();
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let name = entry.file_name();
            let modified = fs::metadata(&path)
                .and_then(|data| data.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .and_then(|since| Millis::try_from(since.as_millis()).ok());
            let Some(modified) = modified else { continue };
            seen.push(name.clone());
            match self.known.get_mut(&name) {
                Some(known) if known.modified == modified && known.content.is_some() => {
                    known.missed = false
                }
                known => {
                    // Half-written files read as nothing and are tried again next time.
                    let content = fs::read(&path)
                        .ok()
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
                    match (known, content) {
                        (Some(known), None) => known.missed = false,
                        (_, content) => {
                            let new = Known {
                                modified,
                                content,
                                missed: false,
                                running: None,
                            };
                            // The same process can go on with another session.
                            let old = self.known.insert(name.clone(), new);
                            gone.extend(old.and_then(|old| old.content).map(|old| old.session_id));
                        }
                    }
                }
            }
            if let Some(known) = self.known.get_mut(&name)
                && let Some(content) = &known.content
            {
                let running = pid(&name, content).and_then(|pid| (self.runs)(pid, known.modified));
                // A crash leaves the file behind.
                if running == Some(false) && known.running != running {
                    gone.push(content.session_id.clone());
                }
                known.running = running;
            }
        }

        // A file being replaced may be missing for a moment: only twice in a row is gone.
        self.known.retain(|name, known| {
            let present = seen.contains(name);
            let keep = present || !known.missed;
            known.missed = !present;
            if !keep && let Some(content) = known.content.take() {
                gone.push(content.session_id);
            }
            keep
        });
        gone.sort_unstable();
        gone.dedup();

        // One session can be open twice, or have left a file behind: the latest word counts.
        let mut speakers: BTreeMap<&str, (&Known, &Content)> = BTreeMap::new();
        for known in self.known.values() {
            if let Some(content) = &known.content
                && known.running != Some(false)
            {
                let speaker = speakers
                    .entry(&content.session_id)
                    .or_insert((known, content));
                if known.modified > speaker.0.modified {
                    *speaker = (known, content);
                }
            }
        }
        let event = |session: &str, cwd: Option<&String>, kind| StageEvent {
            session: session.to_owned(),
            agent: None,
            cwd: cwd.cloned(),
            kind,
        };
        let mut events: Vec<StageEvent> = gone
            .iter()
            .filter(|session| !speakers.contains_key(session.as_str()))
            .map(|session| event(session, None, EventKind::Ended))
            .collect();
        for (session, (known, content)) in speakers {
            if known.missed {
                continue;
            }
            let entrypoint = content.entrypoint.as_deref();
            let eligible = entrypoint.is_none_or(|name| SHOWN_ENTRYPOINTS.contains(&name));
            events.push(event(
                session,
                content.cwd.as_ref(),
                EventKind::Described {
                    eligible,
                    running: known.running == Some(true),
                },
            ));
            let status = match content.status.as_deref() {
                Some("busy") => Status::Busy,
                Some("waiting") => Status::Waiting,
                Some("idle") => Status::Idle,
                _ => continue,
            };
            events.push(event(
                session,
                None,
                EventKind::Observed {
                    status,
                    since: known.modified,
                },
            ));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppResult;

    fn kinds(files: &mut SessionFiles) -> Vec<EventKind> {
        files.poll().into_iter().map(|event| event.kind).collect()
    }

    #[test]
    fn a_session_from_start_to_end() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let mut files = SessionFiles::new(folder.path(), |_, _| Some(true));
        assert!(files.poll().is_empty(), "no folder yet");
        let file = folder.path().join("sessions/1.json");
        fs::create_dir(folder.path().join("sessions"))?;
        fs::write(folder.path().join("sessions/1.key"), "secret")?;
        fs::write(
            &file,
            r#"{"sessionId":"s","status":"waiting","entrypoint":"cli","new":[1]}"#,
        )?;
        let said = kinds(&mut files);
        assert!(matches!(
            said.as_slice(),
            [EventKind::Described { eligible: true, running: true }, EventKind::Observed { status: Status::Waiting, since }] if *since > 0
        ));
        assert_eq!(
            kinds(&mut files),
            said,
            "an unchanged file says the same again"
        );
        fs::remove_file(&file)?;
        assert!(files.poll().is_empty());
        assert_eq!(kinds(&mut files), [EventKind::Ended]);
        assert!(files.poll().is_empty());
        Ok(())
    }

    #[test]
    fn scripts_are_not_shown_and_nonsense_is_skipped() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        fs::write(
            sessions.join("1.json"),
            r#"{"sessionId":"s","entrypoint":"sdk-cli","status":"dreaming"}"#,
        )?;
        fs::write(sessions.join("2.json"), r#"{"sessionId":"#)?;
        fs::write(sessions.join("3.json"), r#"{"pid":3}"#)?;
        assert_eq!(
            kinds(&mut SessionFiles::new(folder.path(), |_, _| Some(true))),
            [EventKind::Described {
                eligible: false,
                running: true
            }]
        );
        Ok(())
    }

    /// A crash leaves the file behind, and its number may already belong to another program.
    #[test]
    fn a_session_whose_process_is_gone_has_ended() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        fs::write(
            sessions.join("1.json"),
            r#"{"sessionId":"s","status":"busy"}"#,
        )?;
        fs::write(
            sessions.join("7.json"),
            r#"{"sessionId":"dead","status":"busy"}"#,
        )?;
        let mut files =
            SessionFiles::new(folder.path(), |pid, written| Some(pid == 1 && written > 0));
        let said = files.poll();
        let about = |said: &[StageEvent], session: &str| -> Vec<EventKind> {
            said.iter()
                .filter(|event| event.session == session)
                .map(|event| event.kind.clone())
                .collect()
        };
        assert_eq!(about(&said, "dead"), [EventKind::Ended]);
        assert_eq!(about(&said, "s").len(), 2);
        assert!(about(&files.poll(), "dead").is_empty(), "said once");
        Ok(())
    }

    #[test]
    fn a_process_that_starts_afresh_leaves_its_old_session() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        let file = sessions.join("1.json");
        let mut files = SessionFiles::new(folder.path(), |_, _| Some(true));
        fs::write(&file, r#"{"sessionId":"old"}"#)?;
        files.poll();
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&file, r#"{"sessionId":"new"}"#)?;
        let said: Vec<_> = files
            .poll()
            .into_iter()
            .map(|event| (event.session, event.kind))
            .collect();
        let found = EventKind::Described {
            eligible: true,
            running: true,
        };
        assert_eq!(
            said,
            [
                ("old".to_owned(), EventKind::Ended),
                ("new".to_owned(), found)
            ]
        );
        Ok(())
    }

    /// Linux beside Windows counts its processes by itself, and the layout may change.
    #[test]
    fn a_process_that_cannot_be_looked_up_is_not_called_dead() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        for (name, domain) in [("1", "linux:x"), ("s", "win32:x")] {
            let mut files = SessionFiles::new(folder.path(), |_, _| Some(false));
            let file = sessions.join(format!("{name}.json"));
            fs::write(
                &file,
                format!(r#"{{"sessionId":"s","pidDomain":"{domain}"}}"#),
            )?;
            assert_eq!(
                kinds(&mut files),
                [EventKind::Described {
                    eligible: true,
                    running: false
                }]
            );
            fs::remove_file(file)?;
        }
        // Its number may belong to a service of Windows by now, which does not say when it started.
        fs::write(sessions.join("2.json"), r#"{"sessionId":"s"}"#)?;
        assert_eq!(
            kinds(&mut SessionFiles::new(folder.path(), |_, _| None)),
            [EventKind::Described {
                eligible: true,
                running: false
            }]
        );
        Ok(())
    }

    #[test]
    fn a_session_open_twice_ends_with_its_last_file() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        let mut files = SessionFiles::new(folder.path(), |_, _| Some(true));
        fs::write(
            sessions.join("1.json"),
            r#"{"sessionId":"s","status":"busy"}"#,
        )?;
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(
            sessions.join("2.json"),
            r#"{"sessionId":"s","status":"idle","cwd":"E:\\app"}"#,
        )?;
        let events = files.poll();
        assert_eq!(events.len(), 2, "one voice only");
        assert_eq!(
            events.first().and_then(|event| event.cwd.as_deref()),
            Some(r"E:\app")
        );
        assert!(matches!(
            events.get(1).map(|event| &event.kind),
            Some(EventKind::Observed {
                status: Status::Idle,
                ..
            })
        ));
        fs::remove_file(sessions.join("1.json"))?;
        assert!(!kinds(&mut files).contains(&EventKind::Ended));
        assert!(!kinds(&mut files).contains(&EventKind::Ended));
        fs::remove_file(sessions.join("2.json"))?;
        files.poll();
        assert_eq!(kinds(&mut files), [EventKind::Ended]);
        Ok(())
    }
}
