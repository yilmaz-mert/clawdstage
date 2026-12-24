//! The body of a hook request. Only the fields named here are ever kept: prompts, commands, file
//! contents and answers are skipped while reading.

use std::{fmt, io::Read};

use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
};

use crate::{
    AppResult,
    event::{EventKind, StageEvent, ToolKind},
};

/// The hooks we ask for.
pub const EVENTS: [&str; 12] = [
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "PermissionRequest",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];

/// A string if it is one; anything else is skipped, so one odd field does not cost the event.
#[derive(Debug, Default)]
struct Text(Option<String>);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl<'de> Visitor<'de> for TextVisitor {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("anything")
            }
            fn visit_str<E>(self, text: &str) -> Result<Text, E> {
                Ok(Text(Some(text.to_owned())))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_unit<E>(self) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Text, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Text(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Text, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Text(None))
            }
        }
        deserializer.deserialize_any(TextVisitor)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ToolInput {
    file_path: Text,
    notebook_path: Text,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Task {
    r#type: Text,
    status: Text,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Payload {
    hook_event_name: Text,
    session_id: Text,
    agent_id: Text,
    cwd: Text,
    tool_name: Text,
    tool_use_id: Text,
    tool_input: Option<ToolInput>,
    background_tasks: Option<Vec<Task>>,
}

/// `None` for an event we have no use for.
pub fn parse(body: impl Read) -> AppResult<Option<StageEvent>> {
    let payload: Payload = serde_json::from_reader(body)?;
    let (Some(event), Some(session)) = (payload.hook_event_name.0, payload.session_id.0) else {
        return Ok(None);
    };
    let tool_id = payload.tool_use_id.0.unwrap_or_default();
    let kind = match event.as_str() {
        "UserPromptSubmit" => EventKind::Prompt,
        "PreToolUse" => EventKind::ToolStarted {
            id: tool_id,
            tool: tool_kind(payload.tool_name.0.as_deref().unwrap_or_default()),
            file: payload
                .tool_input
                .and_then(|input| input.file_path.0.or(input.notebook_path.0)),
        },
        "PostToolUse" | "PostToolUseFailure" => EventKind::ToolEnded { id: tool_id },
        "PostToolBatch" => EventKind::ToolsSettled,
        "PermissionRequest" => EventKind::PermissionAsked,
        "SubagentStart" => EventKind::AgentStarted,
        "SubagentStop" => EventKind::AgentStopped,
        "Stop" => EventKind::Finished {
            still_running: payload
                .background_tasks
                .unwrap_or_default()
                .iter()
                .any(|task| {
                    matches!(task.r#type.0.as_deref(), Some("subagent" | "workflow"))
                        && task.status.0.as_deref() == Some("running")
                }),
        },
        "StopFailure" => EventKind::Failed,
        "Interrupt" => EventKind::Interrupted,
        "SessionEnd" => EventKind::Ended,
        _ => return Ok(None),
    };
    Ok(Some(StageEvent {
        session,
        agent: payload.agent_id.0,
        cwd: payload.cwd.0,
        kind,
    }))
}

fn tool_kind(name: &str) -> ToolKind {
    match name {
        "Edit" | "MultiEdit" | "NotebookEdit" | "Write" => ToolKind::Edit,
        "Glob" | "Grep" | "LS" | "Read" | "ToolSearch" | "WebFetch" | "WebSearch" => {
            ToolKind::Explore
        }
        "Bash" | "PowerShell" => ToolKind::Terminal,
        _ => ToolKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn kind(body: Value) -> AppResult<Option<EventKind>> {
        Ok(parse(body.to_string().as_bytes())?.map(|event| event.kind))
    }

    #[test]
    fn a_tool_call_keeps_only_its_name_and_file() -> AppResult<()> {
        let body = json!({
            "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "a", "cwd": r"E:\x",
            "tool_name": "Write", "tool_use_id": "t", "prompt": "secret",
            "tool_input": { "file_path": r"E:\x\y.rs", "content": "secret" },
        });
        let event = parse(body.to_string().as_bytes())?;
        assert!(!format!("{event:?}").contains("secret"));
        let expected = StageEvent {
            session: "s".to_owned(),
            agent: Some("a".to_owned()),
            cwd: Some(r"E:\x".to_owned()),
            kind: EventKind::ToolStarted {
                id: "t".to_owned(),
                tool: ToolKind::Edit,
                file: Some(r"E:\x\y.rs".to_owned()),
            },
        };
        assert_eq!(event, Some(expected));
        Ok(())
    }

    #[test]
    fn stop_knows_what_still_runs() -> AppResult<()> {
        let stop = |tasks: Value| {
            kind(json!({ "hook_event_name": "Stop", "session_id": "s", "background_tasks": tasks }))
        };
        let running = Some(EventKind::Finished {
            still_running: true,
        });
        let finished = Some(EventKind::Finished {
            still_running: false,
        });
        assert_eq!(
            stop(json!([{ "type": "subagent", "status": "running" }]))?,
            running
        );
        assert_eq!(
            stop(json!([{ "type": "subagent", "status": "completed" }]))?,
            finished
        );
        // A dev server left running is not work.
        assert_eq!(
            stop(json!([{ "type": "shell", "status": "running" }]))?,
            finished
        );
        assert_eq!(stop(json!([]))?, finished);
        assert_eq!(stop(Value::Null)?, finished);
        Ok(())
    }

    #[test]
    fn odd_fields_do_not_cost_the_event() -> AppResult<()> {
        for odd in [
            json!(1),
            json!(1.5),
            json!(-1),
            json!(true),
            json!(null),
            json!([1, { "a": 2 }]),
            json!({ "a": [] }),
        ] {
            let body = json!({
                "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": odd, "tool_name": "mcp__x",
                "tool_input": { "file_path": odd },
            });
            let expected = EventKind::ToolStarted {
                id: String::new(),
                tool: ToolKind::Other,
                file: None,
            };
            assert_eq!(kind(body)?, Some(expected), "{odd}");
        }
        Ok(())
    }

    #[test]
    fn unknown_events_and_bad_json() -> AppResult<()> {
        assert_eq!(
            kind(json!({ "hook_event_name": "FromTheFuture", "session_id": "s" }))?,
            None
        );
        assert_eq!(kind(json!({ "hook_event_name": "Stop" }))?, None);
        assert!(parse(&b"{"[..]).is_err());
        Ok(())
    }

    #[test]
    fn every_requested_hook_is_understood() -> AppResult<()> {
        for event in EVENTS {
            assert!(
                kind(json!({ "hook_event_name": event, "session_id": "s" }))?.is_some(),
                "{event}"
            );
        }
        Ok(())
    }
}
