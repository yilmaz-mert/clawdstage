//! Turns events into the one scene worth showing. Pure: time comes in with every call.

use std::{cmp::Reverse, collections::BTreeMap};

use crate::event::{EventKind, Millis, StageEvent, Status, ToolKind};
use crate::paths;

const SECOND: Millis = 1_000;
const MINUTE: Millis = 60 * SECOND;

/// A silent session leaves the card. Its own word that it is busy keeps it there, up to `HIDE_AFTER`.
const QUIET_AFTER: Millis = 5 * MINUTE;
const HIDE_AFTER: Millis = 30 * MINUTE;
/// Long after it is hidden: a session that comes back must still know its project and its start.
const FORGET_AFTER: Millis = 7 * 24 * 60 * MINUTE;
/// How long the session file may trail behind the events.
const FILE_LAG: Millis = 2 * SECOND;
/// The end of an agent is not always reported.
const AGENT_FORGET_AFTER: Millis = 10 * MINUTE;
/// Between two tools the last one stays in the picture, or the card would flicker back to thinking.
const TOOL_LINGERS: Millis = 8 * SECOND;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skin {
    Thinking,
    Coding,
    Exploring,
    Terminal,
    Swarm,
    Waiting,
    Reporting,
    Idle,
}

impl Skin {
    pub const ALL: [Self; 8] = [
        Self::Thinking,
        Self::Coding,
        Self::Exploring,
        Self::Terminal,
        Self::Swarm,
        Self::Waiting,
        Self::Reporting,
        Self::Idle,
    ];

    /// How the names of its pictures begin.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Thinking => "thinking",
            Self::Coding => "coding",
            Self::Exploring => "exploring",
            Self::Terminal => "terminal",
            Self::Swarm => "swarm",
            Self::Waiting => "waiting",
            Self::Reporting => "reporting",
            Self::Idle => "idle",
        }
    }

    /// Whether the agent is at work.
    pub const fn is_busy(self) -> bool {
        !matches!(self, Self::Waiting | Self::Reporting | Self::Idle)
    }
}

/// The shown session, before any privacy rule: never publish this directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub skin: Skin,
    /// Where the session started: the project.
    pub home: Option<String>,
    pub cwd: Option<String>,
    pub file: Option<String>,
    /// The main conversation counts as one.
    pub agents: usize,
    pub started_at: Millis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Working,
    Reporting { since: Millis },
    Idle,
}

#[derive(Debug)]
struct Tool {
    kind: ToolKind,
    started: Millis,
}

#[derive(Debug, Default)]
struct Agent {
    last_seen: Millis,
    waiting_since: Option<Millis>,
    open: BTreeMap<String, Tool>,
    last_tool: Option<(ToolKind, Millis)>,
    file: Option<String>,
}

impl Agent {
    fn at_work(&self, now: Millis) -> Option<ToolKind> {
        let open = self
            .open
            .values()
            .max_by_key(|tool| tool.started)
            .map(|tool| tool.kind);
        open.or_else(|| {
            self.last_tool
                .filter(|(_, ended)| now.saturating_sub(*ended) < TOOL_LINGERS)
                .map(|(kind, _)| kind)
        })
    }
}

#[derive(Debug)]
struct Session {
    started_at: Millis,
    last_event: Millis,
    said_busy: Millis,
    home: Option<String>,
    cwd: Option<String>,
    phase: Phase,
    eligible: bool,
    main: Agent,
    agents: BTreeMap<String, Agent>,
}

impl Session {
    fn new(now: Millis) -> Self {
        Self {
            started_at: now,
            last_event: now,
            said_busy: 0,
            home: None,
            cwd: None,
            phase: Phase::Working,
            eligible: true,
            main: Agent::default(),
            agents: BTreeMap::new(),
        }
    }

    fn everyone(&self) -> impl Iterator<Item = &Agent> {
        std::iter::once(&self.main).chain(self.agents.values())
    }

    fn end_turn(&mut self, phase: Phase) {
        self.phase = phase;
        self.agents.clear();
        self.rest();
    }

    /// The main conversation has nothing open any more.
    fn rest(&mut self) {
        self.main.open.clear();
        self.main.waiting_since = None;
    }

    fn skin(&self, now: Millis) -> Skin {
        match self.phase {
            Phase::Idle => Skin::Idle,
            Phase::Reporting { .. } => Skin::Reporting,
            Phase::Working if self.everyone().any(|agent| agent.waiting_since.is_some()) => {
                Skin::Waiting
            }
            Phase::Working if !self.agents.is_empty() => Skin::Swarm,
            Phase::Working => match self.main.at_work(now) {
                Some(ToolKind::Edit) => Skin::Coding,
                Some(ToolKind::Explore) => Skin::Exploring,
                Some(ToolKind::Terminal) => Skin::Terminal,
                Some(ToolKind::Other) | None => Skin::Thinking,
            },
        }
    }

    fn scene(&self, now: Millis) -> Scene {
        let latest = self
            .everyone()
            .filter(|agent| agent.file.is_some())
            .max_by_key(|agent| agent.last_seen);
        Scene {
            skin: self.skin(now),
            home: self.home.clone(),
            cwd: self.cwd.clone(),
            file: latest.and_then(|agent| agent.file.clone()),
            agents: 1 + self.agents.len(),
            started_at: self.started_at,
        }
    }

    fn quiet(&self, now: Millis) -> bool {
        now.saturating_sub(self.last_event.max(self.said_busy)) >= QUIET_AFTER
            || now.saturating_sub(self.last_event) >= HIDE_AFTER
    }
}

#[derive(Debug)]
pub struct Stage {
    sessions: BTreeMap<String, Session>,
    shown: Option<String>,
    report_for: Millis,
    homes: Vec<String>,
}

impl Stage {
    /// `report_for`: how long a finished turn stays on the card as a report.
    pub fn new(report_for: Millis) -> Self {
        Self {
            sessions: BTreeMap::new(),
            shown: None,
            report_for,
            homes: Vec::new(),
        }
    }

    /// Returns whether this session was seen for the first time.
    pub fn apply(&mut self, event: StageEvent, now: Millis) -> bool {
        use EventKind::{
            AgentStarted, AgentStopped, Described, Ended, Failed, Finished, Interrupted, Observed,
            PermissionAsked, Prompt, ToolEnded, ToolStarted, ToolsSettled,
        };

        let StageEvent {
            session: id,
            agent: agent_id,
            cwd,
            kind,
        } = event;
        if kind == Ended {
            self.sessions.remove(&id);
            return false;
        }
        // Only signs of work open a session: a straggler after the end must not bring it back.
        let opens = matches!(
            kind,
            Prompt | ToolStarted { .. } | PermissionAsked | AgentStarted
        );
        let is_new = !self.sessions.contains_key(&id);
        if is_new && !opens {
            return false;
        }
        let session = self.sessions.entry(id).or_insert_with(|| Session::new(now));

        match kind {
            Observed { status, since } => {
                observe(session, status, since, now);
                return is_new;
            }
            Described { eligible } => {
                session.eligible = eligible;
                if cwd.is_some() {
                    session.home = cwd;
                }
                return is_new;
            }
            _ => {}
        }

        // An agent nobody started: only its work introduces it. The rest are internal helpers.
        if let Some(agent) = &agent_id
            && !opens
            && !session.agents.contains_key(agent)
        {
            return is_new;
        }

        session.last_event = now;
        // An agent may work elsewhere. Until the main conversation has spoken, the project is unknown.
        if agent_id.is_none() && cwd.is_some() {
            if session.home.is_none() {
                session.home = cwd.clone();
            }
            session.cwd = cwd;
        }
        let agent = match agent_id.clone() {
            Some(agent) => session.agents.entry(agent).or_default(),
            None => &mut session.main,
        };
        agent.last_seen = now;
        agent.waiting_since = None;

        match kind {
            Prompt => {
                // A new thought: the last turn's tool has nothing to do with it.
                agent.last_tool = None;
                session.phase = Phase::Working;
            }
            ToolStarted { id, tool, file } => {
                if file.is_some() {
                    agent.file = file;
                }
                agent.open.insert(
                    id,
                    Tool {
                        kind: tool,
                        started: now,
                    },
                );
                session.phase = Phase::Working;
            }
            ToolEnded { id } => {
                if let Some(tool) = agent.open.remove(&id) {
                    agent.last_tool = Some((tool.kind, now));
                }
            }
            ToolsSettled => agent.open.clear(),
            PermissionAsked => {
                agent.waiting_since = Some(now);
                session.phase = Phase::Working;
            }
            AgentStarted => session.phase = Phase::Working,
            AgentStopped => {
                if let Some(agent) = agent_id {
                    session.agents.remove(&agent);
                }
            }
            Finished {
                still_running: true,
            } => session.rest(),
            Finished {
                still_running: false,
            } => session.end_turn(Phase::Reporting { since: now }),
            Failed | Interrupted => session.end_turn(Phase::Idle),
            Ended | Observed { .. } | Described { .. } => {}
        }
        is_new
    }

    /// The scene to show now. A session stays on the card until it has nothing to show; only then does
    /// the most pressing other one take over. `allowed` is asked about every candidate.
    pub fn scene(&mut self, now: Millis, allowed: impl Fn(&Scene) -> bool) -> Option<Scene> {
        self.expire(now);
        let candidates: BTreeMap<&String, (Scene, Millis)> = self
            .sessions
            .iter()
            .filter(|(_, session)| session.eligible && !session.quiet(now))
            .map(|(id, session)| (id, (session.scene(now), session.last_event)))
            .filter(|(_, (scene, _))| allowed(scene))
            .collect();
        let current = self
            .shown
            .as_ref()
            .and_then(|id| candidates.get_key_value(id));
        let chosen = current
            .filter(|(_, (scene, _))| scene.skin != Skin::Idle)
            .or_else(|| {
                candidates
                    .iter()
                    .min_by_key(|(_, (scene, seen))| (rank(scene.skin), Reverse(*seen)))
            })
            .map(|(id, (scene, _))| ((*id).clone(), scene.clone()));
        let (id, scene) = chosen.unzip();
        self.shown = id;
        scene
    }

    /// Whether nothing can come of another look at the clock or the session files: whoever is left has
    /// gone from the card, and will be heard when he goes on.
    pub fn is_empty(&self, now: Millis) -> bool {
        self.sessions.values().all(|session| {
            session.quiet(now)
                && (session.phase != Phase::Working
                    || now.saturating_sub(session.last_event) >= HIDE_AFTER)
        })
    }

    pub const fn set_report_for(&mut self, report_for: Millis) {
        self.report_for = report_for;
    }

    /// Where the sessions since the start were at home, in the order they came. For the user's own eyes
    /// only, and never written down.
    pub fn homes(&mut self) -> &[String] {
        for session in self.sessions.values().filter(|session| session.eligible) {
            if let Some(home) = &session.home
                && !self
                    .homes
                    .iter()
                    .any(|known| paths::same_folder(known, home))
            {
                self.homes.push(home.clone());
            }
        }
        &self.homes
    }

    fn expire(&mut self, now: Millis) {
        self.sessions
            .retain(|_, session| now.saturating_sub(session.last_event) < FORGET_AFTER);
        for session in self.sessions.values_mut() {
            session.agents.retain(|_, agent| {
                !agent.open.is_empty()
                    || agent.waiting_since.is_some()
                    || now.saturating_sub(agent.last_seen) < AGENT_FORGET_AFTER
            });
            if let Phase::Reporting { since } = session.phase
                && now.saturating_sub(since) >= self.report_for
            {
                session.phase = Phase::Idle;
            }
        }
    }
}

/// Lower is more pressing.
const fn rank(skin: Skin) -> u8 {
    match skin {
        Skin::Waiting => 0,
        Skin::Thinking | Skin::Coding | Skin::Exploring | Skin::Terminal | Skin::Swarm => 1,
        Skin::Reporting => 2,
        Skin::Idle => 3,
    }
}

/// Events say more than the session's own status and come sooner, so the status only fills gaps: it
/// counts when it is newer than the last event, or when the file has had time to catch up and still
/// says the same.
fn observe(session: &mut Session, status: Status, since: Millis, now: Millis) {
    let caught_up = |since: Millis| now >= since + FILE_LAG;
    match status {
        Status::Busy => {
            session.said_busy = now;
            // The one sign that a permission was given: no event tells.
            for agent in std::iter::once(&mut session.main).chain(session.agents.values_mut()) {
                if agent
                    .waiting_since
                    .is_some_and(|asked| since > asked || caught_up(asked))
                {
                    agent.waiting_since = None;
                }
            }
        }
        Status::Waiting
            if session.phase == Phase::Working
                && (since > session.last_event || caught_up(session.last_event)) =>
        {
            session.main.waiting_since.get_or_insert(since);
        }
        Status::Idle if session.phase == Phase::Working && caught_up(session.last_event) => {
            session.end_turn(Phase::Idle);
        }
        Status::Waiting | Status::Idle => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EventKind::*;

    const T: Millis = 1_700_000_000_000;

    struct Play(Stage);

    impl Play {
        fn new() -> Self {
            Self(Stage::new(20 * SECOND))
        }
        fn at(
            &mut self,
            after: Millis,
            session: &str,
            agent: Option<&str>,
            kind: EventKind,
        ) -> &mut Self {
            let event = StageEvent {
                session: session.to_owned(),
                agent: agent.map(str::to_owned),
                cwd: Some(format!(r"E:\{session}")),
                kind,
            };
            self.0.apply(event, T + after);
            self
        }
        fn skin(&mut self, after: Millis) -> Option<Skin> {
            self.0.scene(T + after, |_| true).map(|scene| scene.skin)
        }
        fn home(&mut self, after: Millis) -> Option<String> {
            self.0
                .scene(T + after, |_| true)
                .and_then(|scene| scene.home)
        }
    }

    fn tool(id: &str, tool: ToolKind) -> EventKind {
        ToolStarted {
            id: id.to_owned(),
            tool,
            file: None,
        }
    }
    fn end(id: &str) -> EventKind {
        ToolEnded { id: id.to_owned() }
    }

    #[test]
    fn a_plain_turn() {
        let mut play = Play::new();
        assert_eq!(play.at(0, "a", None, Prompt).skin(0), Some(Skin::Thinking));
        assert_eq!(
            play.at(10, "a", None, tool("1", ToolKind::Edit)).skin(10),
            Some(Skin::Coding)
        );
        assert_eq!(
            play.at(20, "a", None, end("1")).skin(20),
            Some(Skin::Coding)
        );
        assert_eq!(play.skin(20 + TOOL_LINGERS), Some(Skin::Thinking));
        assert_eq!(
            play.at(
                9_000,
                "a",
                None,
                Finished {
                    still_running: false
                }
            )
            .skin(9_000),
            Some(Skin::Reporting)
        );
        assert_eq!(play.skin(29_000), Some(Skin::Idle));
        assert_eq!(play.skin(9_000 + QUIET_AFTER), None);
        play.at(400_000, "a", None, tool("2", ToolKind::Terminal))
            .at(400_001, "a", None, end("2"));
        assert_eq!(
            play.at(400_002, "a", None, Prompt).skin(400_002),
            Some(Skin::Thinking)
        );
    }

    #[test]
    fn parallel_tools_end_in_any_order() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal)).at(
            1,
            "a",
            None,
            tool("2", ToolKind::Explore),
        );
        assert_eq!(play.skin(2), Some(Skin::Exploring));
        assert_eq!(
            play.at(3, "a", None, end("2")).skin(3),
            Some(Skin::Terminal)
        );
        assert_eq!(
            play.at(4, "a", None, end("never started")).skin(60_000),
            Some(Skin::Terminal)
        );
    }

    /// The order recorded in docs/milestone-0.md.
    #[test]
    fn a_background_agent() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt)
            .at(1, "a", None, tool("1", ToolKind::Other))
            .at(2, "a", Some("x"), AgentStarted)
            .at(3, "a", None, end("1"))
            .at(
                4,
                "a",
                None,
                Finished {
                    still_running: true,
                },
            );
        assert_eq!(play.skin(5), Some(Skin::Swarm));
        play.at(6, "a", Some("x"), tool("2", ToolKind::Explore))
            .at(7, "a", Some("x"), end("2"));
        play.at(8, "a", Some("helper"), AgentStopped);
        assert_eq!(play.skin(8), Some(Skin::Swarm));
        assert_eq!(
            play.at(9, "a", Some("x"), AgentStopped).skin(9),
            Some(Skin::Thinking)
        );
        assert_eq!(
            play.at(
                10,
                "a",
                None,
                Finished {
                    still_running: false
                }
            )
            .skin(10),
            Some(Skin::Reporting)
        );
        assert_eq!(
            play.at(11, "a", Some("helper"), AgentStopped).skin(11),
            Some(Skin::Reporting)
        );
    }

    #[test]
    fn an_agent_whose_end_was_lost_does_not_stay() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt)
            .at(1, "a", Some("x"), AgentStarted);
        play.at(AGENT_FORGET_AFTER, "a", None, Prompt);
        assert_eq!(play.skin(AGENT_FORGET_AFTER + 1), Some(Skin::Thinking));
        play.at(AGENT_FORGET_AFTER + 2, "a", Some("y"), AgentStarted);
        play.at(
            AGENT_FORGET_AFTER + 3,
            "a",
            None,
            Finished {
                still_running: false,
            },
        );
        assert_eq!(play.skin(AGENT_FORGET_AFTER + 4), Some(Skin::Reporting));
    }

    #[test]
    fn a_permission_is_given() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal))
            .at(100, "a", None, PermissionAsked);
        assert_eq!(play.skin(150), Some(Skin::Waiting));
        // Still the status from before the question.
        play.at(
            200,
            "a",
            None,
            Observed {
                status: Status::Busy,
                since: T + 50,
            },
        );
        assert_eq!(play.skin(200), Some(Skin::Waiting));
        play.at(
            5_000,
            "a",
            None,
            Observed {
                status: Status::Busy,
                since: T + 4_900,
            },
        );
        assert_eq!(play.skin(5_000), Some(Skin::Terminal));
    }

    #[test]
    fn without_the_session_file_the_next_event_ends_the_wait() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal))
            .at(1, "a", None, PermissionAsked);
        play.at(2, "a", Some("x"), tool("2", ToolKind::Explore));
        assert_eq!(
            play.skin(3),
            Some(Skin::Waiting),
            "another agent's work says nothing about this question"
        );
        assert_eq!(
            play.at(4, "a", Some("x"), AgentStopped)
                .at(5, "a", None, end("1"))
                .skin(5),
            Some(Skin::Terminal)
        );
    }

    #[test]
    fn a_denial_and_an_escape_are_idle() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal))
            .at(1, "a", None, PermissionAsked);
        assert_eq!(play.at(2, "a", None, Interrupted).skin(2), Some(Skin::Idle));
        play.at(
            3,
            "a",
            None,
            Observed {
                status: Status::Waiting,
                since: T + 1,
            },
        );
        assert_eq!(play.skin(3), Some(Skin::Idle));
        assert_eq!(
            play.at(4, "a", None, Prompt).skin(20_000),
            Some(Skin::Thinking)
        );
    }

    #[test]
    fn the_session_file_fills_gaps() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt).at(
            1_000,
            "a",
            None,
            Observed {
                status: Status::Waiting,
                since: T + 900,
            },
        );
        assert_eq!(
            play.skin(1_000),
            Some(Skin::Waiting),
            "a question that is not a permission"
        );
        play.at(
            9_000,
            "a",
            None,
            Observed {
                status: Status::Idle,
                since: T + 8_000,
            },
        );
        assert_eq!(
            play.skin(9_000),
            Some(Skin::Idle),
            "an interrupt nobody reported"
        );
    }

    #[test]
    fn a_long_silent_turn_stays_while_the_session_says_it_is_busy() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt);
        play.at(
            QUIET_AFTER - 1,
            "a",
            None,
            Observed {
                status: Status::Busy,
                since: T,
            },
        );
        assert_eq!(play.skin(QUIET_AFTER + 1), Some(Skin::Thinking));
        play.at(
            HIDE_AFTER - 1,
            "a",
            None,
            Observed {
                status: Status::Busy,
                since: T,
            },
        );
        assert_eq!(play.skin(HIDE_AFTER), None);
    }

    #[test]
    fn the_stage_is_empty_when_no_session_can_come_back_unheard() {
        let mut play = Play::new();
        assert!(play.0.is_empty(T));
        // At rest, but on the card until it has been quiet for long enough.
        play.at(0, "a", None, Prompt).at(1, "a", None, Interrupted);
        assert!(!play.0.is_empty(T + QUIET_AFTER));
        assert_eq!(play.skin(QUIET_AFTER + 1), None);
        assert!(play.0.is_empty(T + QUIET_AFTER + 1));
        // In the middle of a turn only the session file tells that a question was answered.
        play.at(QUIET_AFTER + 2, "a", None, PermissionAsked);
        let silent = 2 * QUIET_AFTER + 2;
        assert_eq!(play.skin(silent), None);
        assert!(!play.0.is_empty(T + silent));
        assert!(play.0.is_empty(T + QUIET_AFTER + 2 + HIDE_AFTER));
        play.at(silent, "a", None, Prompt);
        assert!(!play.0.is_empty(T + silent));
        play.at(silent + 1, "a", None, Ended);
        assert!(play.0.is_empty(T + silent + 1));
    }

    #[test]
    fn the_card_stays_with_one_session() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt);
        assert_eq!(play.home(0).as_deref(), Some(r"E:\a"));
        play.at(1, "b", None, PermissionAsked);
        assert_eq!(play.home(2).as_deref(), Some(r"E:\a"));
        play.at(3, "a", None, Interrupted);
        assert_eq!(play.home(4).as_deref(), Some(r"E:\b"));
        play.at(5, "a", None, Prompt).at(6, "b", None, Ended);
        assert_eq!(play.home(7).as_deref(), Some(r"E:\a"));
    }

    #[test]
    fn hidden_sessions_are_passed_over() {
        let mut play = Play::new();
        play.at(0, "secret", None, Prompt)
            .at(1, "a", None, Prompt)
            .at(2, "script", None, Prompt);
        play.at(3, "script", None, Described { eligible: false });
        let scene = play
            .0
            .scene(T + 4, |scene| scene.home.as_deref() != Some(r"E:\secret"));
        assert_eq!(scene.and_then(|scene| scene.home).as_deref(), Some(r"E:\a"));
        assert_eq!(play.0.scene(T + 5, |_| false), None);
    }

    #[test]
    fn the_start_and_the_project_never_move() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt).at(
            1,
            "a",
            None,
            Finished {
                still_running: false,
            },
        );
        let mut moved = StageEvent {
            session: "a".to_owned(),
            agent: None,
            cwd: Some(r"E:\a\sub".to_owned()),
            kind: ToolStarted {
                id: "1".to_owned(),
                tool: ToolKind::Edit,
                file: Some(r"E:\a\sub\x.rs".to_owned()),
            },
        };
        play.0.apply(moved.clone(), T + 60_000);
        let expected = Scene {
            skin: Skin::Coding,
            home: Some(r"E:\a".to_owned()),
            cwd: Some(r"E:\a\sub".to_owned()),
            file: Some(r"E:\a\sub\x.rs".to_owned()),
            agents: 1,
            started_at: T,
        };
        assert_eq!(play.0.scene(T + 60_000, |_| true), Some(expected));
        // Stragglers do not bring an ended session back.
        moved.kind = end("1");
        play.at(60_001, "a", None, Ended).0.apply(moved, T + 60_002);
        assert_eq!(play.skin(60_002), None);
    }

    /// A Stealth project must not come back under another name.
    #[test]
    fn a_long_break_does_not_change_the_project() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt);
        assert_eq!(play.skin(HIDE_AFTER + MINUTE), None);
        let back = StageEvent {
            session: "a".to_owned(),
            agent: None,
            cwd: Some(r"E:\a\sub".to_owned()),
            kind: Prompt,
        };
        play.0.apply(back, T + HIDE_AFTER + MINUTE);
        let scene = play.0.scene(T + HIDE_AFTER + MINUTE, |_| true);
        assert_eq!(
            scene.map(|scene| (scene.home, scene.started_at)),
            Some((Some(r"E:\a".to_owned()), T))
        );
    }

    #[test]
    fn the_session_file_knows_the_project_better() {
        let mut play = Play::new();
        let event = |agent: Option<&str>, cwd: &str, kind| StageEvent {
            session: "a".to_owned(),
            agent: agent.map(str::to_owned),
            cwd: Some(cwd.to_owned()),
            kind,
        };
        play.0
            .apply(event(Some("x"), r"E:\worktree", AgentStarted), T);
        assert_eq!(play.home(1), None, "an agent's folder is not the project");
        play.0.apply(event(None, r"E:\app\sub", Prompt), T + 2);
        play.0
            .apply(event(None, r"E:\app", Described { eligible: true }), T + 3);
        assert_eq!(play.home(4).as_deref(), Some(r"E:\app"));
    }

    #[test]
    fn a_refused_tool_does_not_stay_open() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal));
        assert_eq!(
            play.at(1, "a", None, ToolsSettled).skin(2),
            Some(Skin::Thinking)
        );
    }

    #[test]
    fn another_tool_ending_does_not_answer_the_question() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Explore))
            .at(1, "a", None, tool("2", ToolKind::Terminal))
            .at(2, "a", None, PermissionAsked)
            .at(1_500, "a", None, end("1"));
        let waiting = Observed {
            status: Status::Waiting,
            since: T + 200,
        };
        assert_eq!(
            play.at(3_600, "a", None, waiting).skin(3_600),
            Some(Skin::Waiting)
        );
        let busy = Observed {
            status: Status::Busy,
            since: T + 9_000,
        };
        assert_eq!(
            play.at(9_100, "a", None, busy).skin(9_100),
            Some(Skin::Terminal)
        );
    }

    #[test]
    fn an_old_status_counts_once_the_file_had_time() {
        let mut play = Play::new();
        // Another hook allowed it at once: the file never said "waiting".
        play.at(0, "a", None, tool("1", ToolKind::Terminal))
            .at(1, "a", None, PermissionAsked);
        let busy = || Observed {
            status: Status::Busy,
            since: T - 5_000,
        };
        assert_eq!(
            play.at(1_000, "a", None, busy()).skin(1_000),
            Some(Skin::Waiting)
        );
        assert_eq!(
            play.at(2_100, "a", None, busy()).skin(2_100),
            Some(Skin::Terminal)
        );
        // The end of the turn was lost.
        let idle = || Observed {
            status: Status::Idle,
            since: T + 3_000,
        };
        play.at(3_000, "a", None, end("1"));
        assert_eq!(
            play.at(3_100, "a", None, idle()).skin(3_100),
            Some(Skin::Terminal)
        );
        assert_eq!(
            play.at(5_100, "a", None, idle()).skin(5_100),
            Some(Skin::Idle)
        );
    }

    #[test]
    fn an_agent_with_a_long_command_stays() {
        let mut play = Play::new();
        play.at(0, "a", Some("x"), tool("1", ToolKind::Terminal));
        play.at(AGENT_FORGET_AFTER + 1, "a", None, Prompt);
        assert_eq!(play.skin(AGENT_FORGET_AFTER + 2), Some(Skin::Swarm));
    }
}
