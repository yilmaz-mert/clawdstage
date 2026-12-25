//! What a coding agent did, in words that fit any agent. A source (`sources/`) translates into this;
//! nothing behind it knows Claude Code.

/// Milliseconds since the Unix epoch. The wall clock on purpose: after the PC slept, everything is stale.
pub type Millis = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageEvent {
    pub session: String,
    /// `None` for the main conversation.
    pub agent: Option<String>,
    pub cwd: Option<String>,
    pub kind: EventKind,
}

impl StageEvent {
    /// For the log: which event, never what it was about.
    pub const fn kind_name(&self) -> &'static str {
        match self.kind {
            EventKind::Prompt => "prompt",
            EventKind::ToolStarted { .. } => "tool started",
            EventKind::ToolEnded { .. } => "tool ended",
            EventKind::ToolsSettled => "tools settled",
            EventKind::PermissionAsked => "permission asked",
            EventKind::AgentStarted => "agent started",
            EventKind::AgentStopped => "agent stopped",
            EventKind::Finished { .. } => "finished",
            EventKind::Failed => "failed",
            EventKind::Interrupted => "interrupted",
            EventKind::Ended => "ended",
            EventKind::Observed { .. } => "observed",
            EventKind::Described { .. } => "described",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// A turn began.
    Prompt,
    ToolStarted {
        id: String,
        tool: ToolKind,
        /// The one path the tool works on, as the agent wrote it.
        file: Option<String>,
    },
    ToolEnded {
        id: String,
    },
    /// Every tool call of one round is settled, also those that were refused and never ended.
    ToolsSettled,
    PermissionAsked,
    AgentStarted,
    AgentStopped,
    /// The turn ended by itself. With `still_running`, background agents carry on.
    Finished {
        still_running: bool,
    },
    /// The turn ended because of an error.
    Failed,
    /// The user stopped the turn or denied a permission.
    Interrupted,
    /// The session is gone.
    Ended,
    /// Seen from outside: what the session said about itself, and when it said so.
    Observed {
        status: Status,
        since: Millis,
    },
    /// Seen from outside: the event's `cwd` is where the session started. Sessions that are not
    /// `eligible` never belong on the card. `running`: its process was found, so the session is open,
    /// however long it has been silent.
    Described {
        eligible: bool,
        running: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Busy,
    Waiting,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Edit,
    Explore,
    Terminal,
    Other,
}
