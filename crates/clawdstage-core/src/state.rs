//! Turns events into the one scene worth showing. Pure: time comes in with every call.

use std::{cmp::Reverse, collections::BTreeMap};

use crate::event::{EventKind, Millis, StageEvent, Status, ToolKind};
use crate::paths;

const SECOND: Millis = 1_000;
const MINUTE: Millis = 60 * SECOND;

/// A session stays until it ends, but only where its process was found. Any other leaves the card when it
/// is silent. Its own word that it is busy keeps it there, up to `HIDE_AFTER`.
const QUIET_AFTER: Millis = 5 * MINUTE;
const HIDE_AFTER: Millis = 30 * MINUTE;
/// Long after it is hidden: a session that comes back must still know its project and its start.
const FORGET_AFTER: Millis = 7 * 24 * 60 * MINUTE;
/// How often to look at a session that does nothing. Its next turn is heard at once.
const REST_LOOK: Millis = 10 * SECOND;
/// Another session may take the place of one that has ended, without an event: `/clear` does that.
const LOOKS_AFTER_END: u8 = 5;
/// The file and the process of a session that has ended can outlive it for so long. Shorter than the looks
/// after an end.
const LINGERS: Millis = 3 * SECOND;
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
    /// The public page of the project, once somebody has looked it up.
    pub repository: Option<String>,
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
    /// When it last said that its turn goes on, or for one that was found, when it came to rest.
    said_working: Millis,
    /// Its process was found.
    running: bool,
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
            said_working: 0,
            running: false,
            home: None,
            cwd: None,
            phase: Phase::Working,
            eligible: true,
            main: Agent::default(),
            agents: BTreeMap::new(),
        }
    }

    /// One that was not heard, but seen. Nobody knows since when.
    fn found(now: Millis) -> Self {
        Self {
            last_event: 0,
            phase: Phase::Idle,
            ..Self::new(now)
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
            Phase::Working if self.running && self.silent_for(now) >= QUIET_AFTER => Skin::Idle,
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
            repository: None,
        }
    }

    fn silent_for(&self, now: Millis) -> Millis {
        now.saturating_sub(self.last_event.max(self.said_working))
    }

    fn quiet(&self, now: Millis, hide_idle_after: Option<Millis>) -> bool {
        // A script may run for days, and never comes on the card.
        let surely_open = self.running && self.eligible;
        let gone = !surely_open
            && (self.silent_for(now) >= QUIET_AFTER
                || now.saturating_sub(self.last_event) >= HIDE_AFTER);
        gone || (hide_idle_after.is_some_and(|after| self.silent_for(now) >= after)
            && self.skin(now) == Skin::Idle)
    }
}

#[derive(Debug)]
pub struct Stage {
    sessions: BTreeMap<String, Session>,
    shown: Option<String>,
    report_for: Millis,
    hide_idle_after: Option<Millis>,
    homes: Vec<String>,
    /// When, for those that may linger.
    ended: BTreeMap<String, Millis>,
    looks_left: u8,
}

impl Stage {
    /// `report_for`: how long a finished turn stays on the card as a report.
    pub fn new(report_for: Millis) -> Self {
        Self {
            sessions: BTreeMap::new(),
            shown: None,
            report_for,
            hide_idle_after: None,
            homes: Vec::new(),
            ended: BTreeMap::new(),
            looks_left: 0,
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
            if self.sessions.remove(&id).is_some() {
                self.looks_left = LOOKS_AFTER_END;
            }
            self.ended.insert(id, now);
            return false;
        }
        // Only signs of work open a session, or the sight of one: a straggler after the end must not bring
        // it back.
        let opens = matches!(
            kind,
            Prompt | ToolStarted { .. } | PermissionAsked | AgentStarted
        );
        let is_new = !self.sessions.contains_key(&id);
        if is_new && !opens {
            let open = kind
                == Described {
                    eligible: true,
                    running: true,
                };
            let lingers = |ended: &Millis| now.saturating_sub(*ended) < LINGERS;
            if !open || self.ended.get(&id).is_some_and(lingers) {
                return false;
            }
            self.sessions.insert(id.clone(), Session::found(now));
        }
        if opens {
            self.ended.remove(&id);
        }
        let session = self.sessions.entry(id).or_insert_with(|| Session::new(now));

        match kind {
            Observed { status, since } => {
                observe(session, status, since, now);
                return is_new;
            }
            Described { eligible, running } => {
                session.eligible = eligible;
                session.running = running;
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

    /// The scene to show now. A session stays on the card until it has nothing to show, or its question has
    /// been left alone for a while; only then does the most pressing other one take over. `allowed` is asked about every candidate.
    pub fn scene(&mut self, now: Millis, allowed: impl Fn(&Scene) -> bool) -> Option<Scene> {
        self.expire(now);
        let candidates: BTreeMap<&String, (Scene, u8, Millis)> = self
            .sessions
            .iter()
            .filter(|(_, session)| session.eligible && !session.quiet(now, self.hide_idle_after))
            .map(|(id, session)| {
                let scene = session.scene(now);
                let left_alone = scene.skin == Skin::Waiting
                    && now.saturating_sub(session.last_event) >= QUIET_AFTER;
                let rank = if left_alone {
                    LEFT_ALONE
                } else {
                    rank(scene.skin)
                };
                (id, (scene, rank, session.last_event))
            })
            .filter(|(_, (scene, ..))| allowed(scene))
            .collect();
        let current = self
            .shown
            .as_ref()
            .and_then(|id| candidates.get_key_value(id));
        let chosen = current
            .filter(|(_, (_, pressing, _))| *pressing < LEFT_ALONE)
            .or_else(|| {
                candidates
                    .iter()
                    .min_by_key(|(_, (_, pressing, seen))| (*pressing, Reverse(*seen)))
            })
            .map(|(id, (scene, ..))| ((*id).clone(), scene.clone()));
        let (id, scene) = chosen.unzip();
        self.shown = id;
        scene
    }

    /// How long a session may do nothing before it leaves the card. `None`: until it ends.
    pub const fn set_hide_idle_after(&mut self, after: Option<Millis>) {
        self.hide_idle_after = after;
    }

    /// How long until another look at the clock and the session files is worth it. `None`: nothing can come
    /// of one. Whoever is left has gone from the card, and will be heard when he goes on. To be asked after
    /// every look.
    pub fn next_look(&mut self, now: Millis) -> Option<Millis> {
        let ending = (self.looks_left > 0).then_some(SECOND);
        self.looks_left = self.looks_left.saturating_sub(1);
        self.sessions
            .values()
            .filter_map(|session| {
                let working = session.phase == Phase::Working;
                if session.quiet(now, self.hide_idle_after) {
                    (working && now.saturating_sub(session.last_event) < HIDE_AFTER)
                        .then_some(SECOND)
                } else if session.phase == Phase::Idle {
                    Some(REST_LOOK)
                } else {
                    Some(SECOND)
                }
            })
            .chain(ending)
            .min()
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
        self.ended
            .retain(|_, ended| now.saturating_sub(*ended) < LINGERS);
        self.sessions.retain(|_, session| {
            (session.running && session.eligible)
                || now.saturating_sub(session.last_event) < FORGET_AFTER
        });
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

/// Of a question nobody has answered for a while: work elsewhere says more, a break does not.
const LEFT_ALONE: u8 = 3;

/// Lower is more pressing.
const fn rank(skin: Skin) -> u8 {
    match skin {
        Skin::Waiting => 0,
        Skin::Thinking | Skin::Coding | Skin::Exploring | Skin::Terminal | Skin::Swarm => 1,
        Skin::Reporting => 2,
        Skin::Idle => 4,
    }
}

/// Events say more than the session's own status and come sooner, so the status only fills gaps: it
/// counts when it is newer than the last event, or when the file has had time to catch up and still
/// says the same.
fn observe(session: &mut Session, status: Status, since: Millis, now: Millis) {
    let caught_up = |since: Millis| now >= since + FILE_LAG;
    if session.last_event == 0 && status != Status::Idle {
        // Found in the middle of a turn.
        session.phase = Phase::Working;
    }
    if session.last_event == 0 && status == Status::Idle {
        // Found at rest, since then.
        session.said_working = session.said_working.max(since);
    }
    if status == Status::Busy || (status == Status::Waiting && session.phase == Phase::Working) {
        session.said_working = now;
    }
    match status {
        Status::Busy => {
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
    fn nobody_looks_when_no_session_can_come_back_unheard() {
        let mut play = Play::new();
        assert_eq!(play.0.next_look(T), None);
        // At rest, but on the card until it has been quiet for long enough.
        play.at(0, "a", None, Prompt).at(1, "a", None, Interrupted);
        assert_eq!(play.0.next_look(T + QUIET_AFTER), Some(REST_LOOK));
        assert_eq!(play.skin(QUIET_AFTER + 1), None);
        assert_eq!(play.0.next_look(T + QUIET_AFTER + 1), None);
        // In the middle of a turn only the session file tells that a question was answered.
        play.at(QUIET_AFTER + 2, "a", None, PermissionAsked);
        let silent = 2 * QUIET_AFTER + 2;
        assert_eq!(play.skin(silent), None);
        assert_eq!(play.0.next_look(T + silent), Some(SECOND));
        assert_eq!(play.0.next_look(T + QUIET_AFTER + 2 + HIDE_AFTER), None);
        play.at(silent, "a", None, Prompt);
        assert_eq!(play.0.next_look(T + silent), Some(SECOND));
        // Another session may take its place.
        play.at(silent + 1, "a", None, Ended);
        for _ in 0..LOOKS_AFTER_END {
            assert_eq!(play.0.next_look(T + silent + 1), Some(SECOND));
        }
        assert_eq!(play.0.next_look(T + silent + 1), None);
    }

    #[test]
    fn an_open_session_at_rest_is_looked_at_now_and_then() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt).at(1, "a", None, found(true));
        assert_eq!(play.0.next_look(T + 1), Some(SECOND));
        play.at(2, "a", None, Interrupted);
        assert_eq!(play.0.next_look(T + 9 * HOURS), Some(REST_LOOK));
        // Hidden, it is heard when it goes on.
        play.0.set_hide_idle_after(Some(5 * MINUTE));
        assert_eq!(play.0.next_look(T + 9 * HOURS), None);
        play.0.set_hide_idle_after(None);
        play.at(3, "a", None, Ended);
        play.at(4, "script", None, Prompt).at(
            5,
            "script",
            None,
            Described {
                eligible: false,
                running: true,
            },
        );
        play.at(6, "script", None, Interrupted);
        for _ in 0..LOOKS_AFTER_END {
            play.0.next_look(T);
        }
        assert_eq!(play.0.next_look(T + HOURS), None, "it is never shown");
    }

    fn found(running: bool) -> EventKind {
        Described {
            eligible: true,
            running,
        }
    }
    fn says(status: Status, since: Millis) -> EventKind {
        Observed {
            status,
            since: T + since,
        }
    }
    const HOURS: Millis = 60 * MINUTE;

    #[test]
    fn an_open_session_stays_on_the_card_until_it_ends() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt)
            .at(1, "a", None, found(true))
            .at(
                2,
                "a",
                None,
                Finished {
                    still_running: false,
                },
            );
        assert_eq!(play.skin(9 * HOURS), Some(Skin::Idle));
        assert_eq!(play.skin(200 * HOURS), Some(Skin::Idle), "a week and more");
        play.at(200 * HOURS, "a", None, Ended);
        assert_eq!(play.skin(200 * HOURS), None);
    }

    #[test]
    fn a_question_waits_as_long_as_the_user_does() {
        let mut play = Play::new();
        play.at(0, "a", None, tool("1", ToolKind::Terminal))
            .at(1, "a", None, PermissionAsked)
            .at(2, "a", None, found(true))
            .at(HOURS, "a", None, says(Status::Waiting, 1));
        assert_eq!(play.skin(HOURS + 1), Some(Skin::Waiting));
        play.at(2 * HOURS, "a", None, says(Status::Busy, 2 * HOURS));
        assert_eq!(play.skin(2 * HOURS), Some(Skin::Terminal), "a long build");
        play.at(4 * HOURS, "a", None, says(Status::Busy, 2 * HOURS));
        assert_eq!(play.skin(4 * HOURS), Some(Skin::Terminal));
    }

    /// The layout of the file is not documented: its status may be missing one day.
    #[test]
    fn an_open_session_that_says_nothing_is_not_taken_to_be_at_work() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt).at(1, "a", None, found(true));
        assert_eq!(play.skin(QUIET_AFTER - 1), Some(Skin::Thinking));
        assert_eq!(play.skin(QUIET_AFTER), Some(Skin::Idle));
        play.at(HOURS, "a", None, end("1"));
        assert_eq!(play.skin(HOURS), Some(Skin::Thinking));
    }

    #[test]
    fn an_idle_card_can_be_hidden_after_a_while() {
        let mut play = Play::new();
        play.0.set_hide_idle_after(Some(30 * MINUTE));
        play.at(0, "a", None, Prompt).at(0, "a", None, found(true));
        play.at(2 * HOURS, "a", None, says(Status::Busy, 0));
        assert_eq!(play.skin(2 * HOURS), Some(Skin::Thinking), "not idle");
        play.at(
            2 * HOURS,
            "a",
            None,
            Finished {
                still_running: false,
            },
        );
        let rest = 2 * HOURS + 30 * MINUTE;
        assert_eq!(play.skin(rest - 1), Some(Skin::Idle));
        assert_eq!(play.skin(rest), None);
        play.0.set_hide_idle_after(None);
        assert_eq!(
            play.skin(rest),
            Some(Skin::Idle),
            "the choice counts at once"
        );
        play.0.set_hide_idle_after(Some(5 * MINUTE));
        play.at(rest + 1, "a", None, Prompt);
        assert_eq!(play.skin(rest + 1), Some(Skin::Thinking));
    }

    /// After `/clear`, or when ClawdStage starts later than Claude Code: no event tells of it.
    #[test]
    fn a_session_found_open_is_shown_as_what_it_says() {
        let mut play = Play::new();
        play.at(
            0,
            "script",
            None,
            Described {
                eligible: false,
                running: true,
            },
        );
        play.at(0, "unsure", None, found(false));
        assert_eq!(play.skin(1), None);
        play.at(5, "a", None, found(true))
            .at(5, "a", None, says(Status::Idle, 0));
        assert_eq!(play.skin(5), Some(Skin::Idle));
        assert_eq!(play.home(5).as_deref(), Some(r"E:\a"));
        // One that has been at work since is more interesting.
        play.at(6, "b", None, Prompt).at(7, "b", None, Interrupted);
        play.at(8, "c", None, found(true));
        assert_eq!(play.home(9).as_deref(), Some(r"E:\b"));
        play.at(10, "d", None, found(true))
            .at(10, "d", None, says(Status::Busy, 9));
        assert_eq!(play.skin(10), Some(Skin::Thinking));
        assert_eq!(play.home(10).as_deref(), Some(r"E:\d"));
        // Its file tells for how long it has been idle.
        play.0.set_hide_idle_after(Some(5 * MINUTE));
        play.at(11, "b", None, Ended).at(11, "d", None, Ended);
        play.at(11, "c", None, Ended);
        assert_eq!(play.skin(5 * MINUTE - 1), Some(Skin::Idle));
        assert_eq!(play.skin(5 * MINUTE), None);
    }

    #[test]
    fn an_old_question_makes_room_for_work_elsewhere() {
        let mut play = Play::new();
        play.at(0, "a", None, PermissionAsked)
            .at(0, "a", None, found(true))
            .at(1, "b", None, Prompt)
            .at(1, "b", None, found(true));
        assert_eq!(play.home(2).as_deref(), Some(r"E:\a"));
        play.at(QUIET_AFTER, "a", None, says(Status::Waiting, 0))
            .at(QUIET_AFTER, "b", None, says(Status::Busy, 0));
        assert_eq!(play.home(QUIET_AFTER).as_deref(), Some(r"E:\b"));
        play.at(QUIET_AFTER + 1, "b", None, Interrupted);
        assert_eq!(play.skin(QUIET_AFTER + 1), Some(Skin::Waiting));
    }

    /// Its file and its process are still there for a moment.
    #[test]
    fn a_session_that_has_ended_is_not_found_again() {
        let mut play = Play::new();
        play.at(0, "a", None, Prompt).at(1, "a", None, Ended);
        play.at(2, "a", None, found(true));
        assert_eq!(play.skin(2), None);
        // But it can be open in a second window, or be gone back to.
        play.at(LINGERS, "a", None, found(true));
        assert_eq!(play.skin(LINGERS), None);
        play.at(LINGERS + 1, "a", None, found(true));
        assert_eq!(play.skin(LINGERS + 1), Some(Skin::Idle));
        play.at(LINGERS + 2, "a", None, Ended);
        // One nobody knew lingers as well.
        play.at(LINGERS + 2, "b", None, Ended)
            .at(LINGERS + 3, "b", None, found(true));
        assert_eq!(play.skin(LINGERS + 3), None);
        play.at(LINGERS + 4, "a", None, Prompt)
            .at(LINGERS + 5, "a", None, found(true));
        assert_eq!(play.skin(HOURS), Some(Skin::Idle));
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
        play.at(
            3,
            "script",
            None,
            Described {
                eligible: false,
                running: true,
            },
        );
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
            repository: None,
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
        play.0.apply(
            event(
                None,
                r"E:\app",
                Described {
                    eligible: true,
                    running: false,
                },
            ),
            T + 3,
        );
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
