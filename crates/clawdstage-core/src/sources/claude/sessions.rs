//! `~/.claude/sessions/<pid>.json`: what each running session says about itself.
//!
//! The layout is not documented, so this only fills gaps the hooks leave (see docs/milestone-0.md) and
//! anything unexpected is skipped. The `.key` files beside them are none of our business.

use std::{
    collections::BTreeMap,
    ffi::OsString,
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
}

#[derive(Debug)]
struct Known {
    modified: Millis,
    content: Option<Content>,
    missed: bool,
}

#[derive(Debug)]
pub struct SessionFiles {
    folder: PathBuf,
    known: BTreeMap<OsString, Known>,
}

impl SessionFiles {
    pub fn new(claude_dir: &Path) -> Self {
        Self {
            folder: claude_dir.join("sessions"),
            known: BTreeMap::new(),
        }
    }

    /// What every session says now. Repeats itself: the events are statements, not changes.
    pub fn poll(&mut self) -> Vec<StageEvent> {
        let mut seen = Vec::new();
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
                            self.known.insert(
                                name,
                                Known {
                                    modified,
                                    content,
                                    missed: false,
                                },
                            );
                        }
                    }
                }
            }
        }

        // A file being replaced may be missing for a moment: only twice in a row is gone.
        let mut gone = Vec::new();
        self.known.retain(|name, known| {
            let present = seen.contains(name);
            let keep = present || !known.missed;
            known.missed = !present;
            if !keep && let Some(content) = known.content.take() {
                gone.push(content.session_id);
            }
            keep
        });

        // One session can be open twice, or have left a file behind: the latest word counts.
        let mut speakers: BTreeMap<&str, (&Known, &Content)> = BTreeMap::new();
        for known in self.known.values() {
            if let Some(content) = &known.content {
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
                EventKind::Described { eligible },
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
        let mut files = SessionFiles::new(folder.path());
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
            [EventKind::Described { eligible: true }, EventKind::Observed { status: Status::Waiting, since }] if *since > 0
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
            kinds(&mut SessionFiles::new(folder.path())),
            [EventKind::Described { eligible: false }]
        );
        Ok(())
    }

    #[test]
    fn a_session_open_twice_ends_with_its_last_file() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let sessions = folder.path().join("sessions");
        fs::create_dir(&sessions)?;
        let mut files = SessionFiles::new(folder.path());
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
