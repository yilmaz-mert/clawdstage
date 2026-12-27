//! Connects the parts: events in, cards out.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};

use crate::{
    AppResult,
    event::{Millis, StageEvent},
    presence::{Card, Show, compose, filter},
    repository::{Answer, Found, Wanted},
    settings::Settings,
    state::{Scene, Stage},
};

/// What the engine says to the others.
pub struct Out {
    pub cards: watch::Sender<Option<Card>>,
    /// The ones seen since the consent, for the user's own eyes.
    pub projects: watch::Sender<Vec<String>>,
    /// The project whose public page would be on the card. Never one that is not to be shown.
    pub wanted: watch::Sender<Option<Wanted>>,
}

pub fn now() -> Millis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| Millis::try_from(since.as_millis()).ok())
        .unwrap_or_default()
}

/// Runs until one of the channels has no other end any more. While paused there is no card, but what
/// happens is still followed.
///
/// Without the user's consent (`manage_hooks`) nothing is: there is no card, nobody looks at the agents'
/// files, and reports that come all the same are dropped. Taken back while this runs, it also takes along
/// everything that was known.
///
/// `new_look` makes the one who asks the agents' own files what the events leave out, first at the start: a
/// session may be open already. Without a session there is nothing to ask and no clock to watch: the task
/// sleeps until the next event.
///
/// `found` answers what `out.wanted` asks. No card waits for that.
pub async fn run<L: FnMut() -> Vec<StageEvent>>(
    mut settings: watch::Receiver<Settings>,
    mut show: Show,
    new_look: impl Fn() -> L,
    mut events: mpsc::Receiver<StageEvent>,
    mut paused: watch::Receiver<bool>,
    mut found: watch::Receiver<Option<Found>>,
    out: Out,
) -> AppResult<()> {
    loop {
        while !settings.borrow_and_update().manage_hooks {
            tokio::select! {
                // Whoever has not noticed yet that the hooks are gone still reports.
                event = events.recv() => if event.is_none() { return Ok(()) },
                changed = settings.changed() => if changed.is_err() { return Ok(()) },
                () = out.cards.closed() => return Ok(()),
            }
        }
        let goes_on = follow(
            &mut settings,
            &mut show,
            new_look(),
            &mut events,
            &mut paused,
            &mut found,
            &out,
        )
        .await?;
        if !goes_on {
            return Ok(());
        }
        out.wanted.send_if_modified(|asked| asked.take().is_some());
        out.cards.send_if_modified(|card| card.take().is_some());
        out.projects
            .send_if_modified(|known| !std::mem::take(known).is_empty());
    }
}

/// Runs while there is consent. Returns whether it was taken back; if not, a channel has no other end.
async fn follow(
    settings: &mut watch::Receiver<Settings>,
    show: &mut Show,
    mut look: impl FnMut() -> Vec<StageEvent>,
    events: &mut mpsc::Receiver<StageEvent>,
    paused: &mut watch::Receiver<bool>,
    found: &mut watch::Receiver<Option<Found>>,
    out: &Out,
) -> AppResult<bool> {
    let mut stage = Stage::new(0);
    let mut choices = settings.borrow_and_update().clone();
    let mut taken_back = 0_u32;
    let profile = std::env::var("USERPROFILE").ok();
    let mut next_look = None;
    // Waits for nothing: whatever has come in the meantime must not take its place.
    let mut is_first = true;
    loop {
        let is_time = std::mem::take(&mut is_first)
            || tokio::select! {
                event = events.recv() => match event {
                    // A new session is looked up at once: it may be a script that must not be shown.
                    Some(event) => stage.apply(event, now()),
                    None => return Ok(false),
                },
                () = async { sleep_until(next_look.unwrap_or_else(Instant::now)).await }, if next_look.is_some() => true,
                changed = settings.changed() => match changed {
                    // It may bring back a session that nobody has looked at for hours.
                    Ok(()) => next_look.is_none(),
                    Err(_) => return Ok(false),
                },
                changed = paused.changed() => match changed {
                    Ok(()) => false,
                    Err(_) => return Ok(false),
                },
                () = async {
                    while found.changed().await.is_ok() {
                        // One that nobody asks for any more is no reason to do anything.
                        if out.wanted.borrow().is_some() {
                            return;
                        }
                    }
                    // Nobody looks pages up. The rest goes on.
                    std::future::pending().await
                } => false,
                () = out.cards.closed() => return Ok(false),
            };
        if !settings.borrow().manage_hooks {
            return Ok(true);
        }
        if is_time {
            for said in look() {
                stage.apply(said, now());
            }
        }
        let now = now();
        let latest = settings.borrow_and_update().clone();
        if !latest.manage_hooks {
            return Ok(true);
        }
        if latest.takes_back_from(&choices) {
            taken_back = taken_back.wrapping_add(1);
        }
        choices = latest;
        let visible = |scene: &Scene| filter(scene, &choices, profile.as_deref());
        stage.set_report_for(Millis::from(choices.report_seconds) * 1_000);
        let idle = Millis::from(choices.hide_idle_minutes) * 60_000;
        stage.set_hide_idle_after((idle > 0).then_some(idle));
        let hidden = *paused.borrow_and_update();
        let mut scene = stage
            .scene(now, |scene| visible(scene).is_some())
            .filter(|_| !hidden);
        let wanted = scene
            .as_ref()
            .filter(|scene| {
                choices.project_button && visible(scene).is_some_and(|view| view.project.is_some())
            })
            .and_then(|scene| scene.home.clone())
            .map(|home| Wanted {
                home,
                stealth: choices.stealth.clone(),
            });
        if let Some(scene) = &mut scene {
            scene.repository = found
                .borrow_and_update()
                .as_ref()
                .filter(|found| Some(&found.wanted) == wanted.as_ref())
                .and_then(|found| match &found.answer {
                    Answer::Public(url) => Some(url.clone()),
                    Answer::None | Answer::Unknown => None,
                });
        }
        out.wanted.send_if_modified(|asked| {
            let changed = *asked != wanted;
            if changed {
                *asked = wanted;
            }
            changed
        });
        let card = scene
            .and_then(|scene| visible(&scene))
            .map(|view| compose(view, &choices, show, now))
            .transpose()?
            .map(|card| Card { taken_back, ..card });
        out.cards.send_if_modified(|current| {
            let changed = *current != card;
            if changed {
                *current = card;
            }
            changed
        });
        // By the same clock as the card: one that was still shown gets another look.
        next_look = stage.next_look(now).map(|wait| {
            let next = Instant::now() + Duration::from_millis(wait);
            // Events do not put it off, however many there are.
            next_look
                .filter(|planned| !is_time && *planned < next)
                .unwrap_or(next)
        });
        let homes = stage.homes();
        out.projects.send_if_modified(|known| {
            let changed = known.as_slice() != homes;
            if changed {
                *known = homes.to_vec();
            }
            changed
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    };

    use tokio::time::timeout;

    use super::*;
    use crate::{
        AppError,
        event::{EventKind, ToolKind},
        sources::claude::sessions::SessionFiles,
        state::Skin,
        verbs::CustomVerbs,
    };

    fn event(session: &str, kind: EventKind) -> StageEvent {
        StageEvent {
            session: session.to_owned(),
            agent: None,
            cwd: Some(format!(r"E:\{session}")),
            kind,
        }
    }

    fn link(home: &str, stealth: &[&str]) -> Found {
        Found {
            wanted: Wanted {
                home: home.to_owned(),
                stealth: stealth.iter().map(|&entry| entry.to_owned()).collect(),
            },
            answer: Answer::Public("https://github.com/me/x".to_owned()),
        }
    }

    fn agreed() -> Settings {
        Settings {
            manage_hooks: true,
            ..Settings::default()
        }
    }

    #[tokio::test]
    async fn events_become_cards_and_hidden_sessions_do_not() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        std::fs::create_dir(folder.path().join("sessions"))?;
        std::fs::write(
            folder.path().join("sessions/1.json"),
            r#"{"sessionId":"script","entrypoint":"sdk-cli"}"#,
        )?;
        let settings = Settings {
            stealth: vec!["secret".to_owned()],
            ..agreed()
        };
        let (send, events) = mpsc::channel(8);
        let (cards, mut card) = watch::channel(None);
        let (pause, paused) = watch::channel(false);
        let (choose, settings) = watch::channel(settings);
        let (projects, known) = watch::channel(Vec::new());
        let claude_dir = folder.path().to_owned();
        let running = tokio::spawn(async move {
            run(
                settings,
                Show::new(CustomVerbs::None, 1),
                || {
                    let mut files = SessionFiles::new(&claude_dir, |_, _| Some(true));
                    move || files.poll()
                },
                events,
                paused,
                watch::channel(None).1,
                Out {
                    cards,
                    projects,
                    wanted: watch::Sender::new(None),
                },
            )
            .await
        });
        let tool = EventKind::ToolStarted {
            id: "1".to_owned(),
            tool: ToolKind::Edit,
            file: None,
        };
        for hidden in ["script", "secret"] {
            send.send(event(hidden, tool.clone()))
                .await
                .map_err(|_| AppError::DiscordTimeout)?;
        }
        assert!(
            timeout(Duration::from_millis(200), card.changed())
                .await
                .is_err()
        );
        send.send(event("app", tool))
            .await
            .map_err(|_| AppError::DiscordTimeout)?;
        timeout(Duration::from_secs(5), card.changed())
            .await
            .map_err(|_| AppError::DiscordTimeout)?
            .map_err(|_| AppError::DiscordTimeout)?;
        let shown = card.borrow_and_update().clone();
        assert_eq!(shown.as_ref().map(|card| card.skin), Some(Skin::Coding));
        assert_eq!(
            shown.map(|card| card.activity.state).as_deref(),
            Some("app")
        );
        for (hide, visible) in [(true, false), (false, true)] {
            pause.send_replace(hide);
            timeout(Duration::from_secs(5), card.changed())
                .await
                .map_err(|_| AppError::DiscordTimeout)?
                .map_err(|_| AppError::DiscordTimeout)?;
            assert_eq!(card.borrow_and_update().is_some(), visible);
        }
        choose.send_modify(|settings| settings.show_project = false);
        timeout(Duration::from_secs(5), card.changed())
            .await
            .map_err(|_| AppError::DiscordTimeout)?
            .map_err(|_| AppError::DiscordTimeout)?;
        assert_eq!(
            card.borrow_and_update()
                .as_ref()
                .map(|card| card.taken_back),
            Some(1)
        );
        choose.send_modify(|settings| settings.stealth.push("app".to_owned()));
        timeout(Duration::from_secs(5), card.changed())
            .await
            .map_err(|_| AppError::DiscordTimeout)?
            .map_err(|_| AppError::DiscordTimeout)?;
        assert_eq!(*card.borrow_and_update(), None);
        assert_eq!(*known.borrow(), [r"E:\secret", r"E:\app"]);
        drop(send);
        running.await.map_err(std::io::Error::other)?
    }

    /// The files are only of use while there is a session to say something about.
    #[tokio::test(start_paused = true)]
    async fn nobody_looks_at_the_session_files_without_a_session() -> AppResult<()> {
        let looks = Arc::new(AtomicU32::new(0));
        let over = Arc::new(AtomicBool::new(false));
        let (send, events) = mpsc::channel(8);
        let (cards, mut card) = watch::channel(None);
        let (_pause, paused) = watch::channel(false);
        let (_choose, settings) = watch::channel(agreed());
        let look = {
            let (looks, over) = (Arc::clone(&looks), Arc::clone(&over));
            move || {
                looks.fetch_add(1, Relaxed);
                if over.load(Relaxed) {
                    vec![event("app", EventKind::Ended)]
                } else {
                    Vec::new()
                }
            }
        };
        tokio::spawn(run(
            settings,
            Show::new(CustomVerbs::None, 1),
            move || look.clone(),
            events,
            paused,
            watch::channel(None).1,
            Out {
                cards,
                projects: watch::Sender::new(Vec::new()),
                wanted: watch::Sender::new(None),
            },
        ));
        let after = async |seconds| {
            tokio::time::sleep(Duration::from_secs(seconds)).await;
            looks.swap(0, Relaxed)
        };
        assert_eq!(after(60).await, 1, "a session may be open already");
        assert_eq!(after(60).await, 0, "nothing has happened yet");

        let tell = async |kind| {
            send.send(event("app", kind))
                .await
                .map_err(|_| AppError::DiscordTimeout)
        };
        // The end of a session nobody knew does not start anything.
        tell(EventKind::Ended).await?;
        assert_eq!(after(60).await, 0);

        tell(EventKind::Prompt).await?;
        assert!(
            (59..=62).contains(&after(60).await),
            "once a second while there is one"
        );
        assert!(card.borrow_and_update().is_some());

        over.store(true, Relaxed);
        after(2).await;
        assert!(card.borrow_and_update().is_none());
        assert!(after(60).await <= 5, "another may take its place");
        assert_eq!(after(60).await, 0, "the last one has gone");

        over.store(false, Relaxed);
        tell(EventKind::Prompt).await?;
        assert!(after(10).await >= 9, "and it starts again");
        tell(EventKind::Interrupted).await?;
        assert!(after(60).await <= 8, "less often while it does nothing");
        Ok(())
    }

    /// The engine with real session files, counting how often it looks at them.
    struct Watched {
        folder: tempfile::TempDir,
        looks: Arc<AtomicU32>,
        events: mpsc::Sender<StageEvent>,
        choose: watch::Sender<Settings>,
        card: watch::Receiver<Option<Card>>,
        projects: watch::Receiver<Vec<String>>,
        paused: watch::Sender<bool>,
        asked: watch::Receiver<Option<Wanted>>,
        found: watch::Sender<Option<Found>>,
    }

    impl Watched {
        fn start(settings: Settings, open: &[&str]) -> AppResult<Self> {
            let folder = tempfile::tempdir()?;
            std::fs::create_dir(folder.path().join("sessions"))?;
            let looks = Arc::new(AtomicU32::new(0));
            let (events, heard) = mpsc::channel(8);
            let (choose, settings) = watch::channel(settings);
            let (cards, card) = watch::channel(None);
            let (seen, projects) = watch::channel(Vec::new());
            let (pause, paused) = watch::channel(false);
            let (ask, asked) = watch::channel(None);
            let (found, linked) = watch::channel(None);
            let watched = Self {
                looks: Arc::clone(&looks),
                folder,
                events,
                choose,
                card,
                projects,
                paused: pause,
                asked,
                found,
            };
            for name in open {
                watched.open(name)?;
            }
            let claude_dir = watched.folder.path().to_owned();
            tokio::spawn(run(
                settings,
                Show::new(CustomVerbs::None, 1),
                move || {
                    let mut files = SessionFiles::new(&claude_dir, |_, _| Some(true));
                    let looks = Arc::clone(&looks);
                    move || {
                        looks.fetch_add(1, Relaxed);
                        files.poll()
                    }
                },
                heard,
                paused,
                linked,
                Out {
                    cards,
                    projects: seen,
                    wanted: ask,
                },
            ));
            Ok(watched)
        }

        /// Named after a process, as Claude Code does it.
        fn file(&self, name: &str) -> std::path::PathBuf {
            let pid = name.len();
            self.folder.path().join(format!("sessions/{pid}.json"))
        }

        fn open(&self, name: &str) -> AppResult<()> {
            let said = serde_json::json!({
                "sessionId": name, "cwd": format!(r"E:\{name}"), "status": "idle", "entrypoint": "cli",
            });
            Ok(std::fs::write(self.file(name), said.to_string())?)
        }

        fn agree(&self, on: bool) {
            self.choose
                .send_modify(|settings| settings.manage_hooks = on);
        }

        async fn hears(&self, session: &str) -> AppResult<()> {
            self.events
                .send(event(session, EventKind::Prompt))
                .await
                .map_err(|_| AppError::DiscordTimeout)
        }

        /// What is on the card and in the list of projects, and how often somebody looked meanwhile.
        async fn after(&self, time: Duration) -> (Option<String>, Vec<String>, u32) {
            tokio::time::sleep(time).await;
            let shown = self.card.borrow().clone();
            (
                shown.map(|card| card.activity.state),
                self.projects.borrow().clone(),
                self.looks.swap(0, Relaxed),
            )
        }
    }

    const MOMENT: Duration = Duration::from_millis(1);
    const MINUTE: Duration = Duration::from_secs(60);

    #[tokio::test(start_paused = true)]
    async fn without_consent_nobody_looks_and_nothing_is_shown() -> AppResult<()> {
        let watched = Watched::start(Settings::default(), &["open"])?;
        assert_eq!(watched.after(MINUTE).await, (None, Vec::new(), 0));
        // Hooks of a ClawdStage that was killed may still report.
        watched.hears("heard").await?;
        assert_eq!(watched.after(MINUTE).await, (None, Vec::new(), 0));
        // Any other setting is no consent.
        watched
            .choose
            .send_modify(|settings| settings.show_file = true);
        assert_eq!(watched.after(MINUTE).await, (None, Vec::new(), 0));
        Ok(())
    }

    /// What came while there was no consent must not take the place of the first look.
    #[tokio::test(start_paused = true)]
    async fn whoever_is_open_is_found_whatever_came_before_the_consent() -> AppResult<()> {
        // Which of several things the engine takes first is left to chance.
        for _ in 0..20 {
            let watched = Watched::start(Settings::default(), &["open"])?;
            watched.after(MOMENT).await;
            watched.paused.send_replace(true);
            watched.agree(true);
            let (card, projects, looks) = watched.after(MOMENT).await;
            assert_eq!((card, looks), (None, 1), "paused");
            assert_eq!(projects, [r"E:\open"]);
            watched.paused.send_replace(false);
            assert_eq!(watched.after(MOMENT).await.0.as_deref(), Some("open"));
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn consent_taken_back_clears_the_card_at_once_and_given_again_finds_who_is_open()
    -> AppResult<()> {
        let watched = Watched::start(agreed(), &["first"])?;
        let (card, projects, looks) = watched.after(MINUTE).await;
        assert_eq!(card.as_deref(), Some("first"));
        assert_eq!(projects, [r"E:\first"]);
        assert!(looks > 0);

        watched.agree(false);
        assert_eq!(watched.after(MOMENT).await, (None, Vec::new(), 0));
        // Sessions that have not noticed yet still report, and others are opened.
        watched.hears("first").await?;
        watched.hears("heard").await?;
        watched.open("second")?;
        std::fs::remove_file(watched.file("first"))?;
        assert_eq!(watched.after(MINUTE).await, (None, Vec::new(), 0));

        watched.agree(true);
        let (card, projects, looks) = watched.after(MOMENT).await;
        assert_eq!(card.as_deref(), Some("second"));
        assert_eq!(
            projects,
            [r"E:\second"],
            "what was known before is forgotten"
        );
        assert_eq!(looks, 1);
        Ok(())
    }

    /// The report is already waiting when the consent goes.
    #[tokio::test(start_paused = true)]
    async fn a_report_that_comes_with_the_withdrawal_is_not_shown() -> AppResult<()> {
        // Which of the two the engine takes first is left to chance.
        for _ in 0..20 {
            let watched = Watched::start(agreed(), &[])?;
            watched.after(MOMENT).await;
            let mut card = watched.card.clone();
            card.mark_unchanged();
            watched.hears("late").await?;
            watched.agree(false);
            assert_eq!(watched.after(MINUTE).await, (None, Vec::new(), 0));
            assert!(!card.has_changed().unwrap_or(true), "not even for a moment");
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn the_page_of_the_shown_project_and_of_no_other_is_on_the_card() -> AppResult<()> {
        let settings = Settings {
            project_button: true,
            ..agreed()
        };
        let watched = Watched::start(settings, &["open"])?;
        let buttons = async || {
            watched.after(MOMENT).await;
            let card = watched.card.borrow().clone();
            card.map(|card| card.activity.buttons.len())
        };
        let link = |home: &str| watched.found.send_replace(Some(link(home, &[])));
        // The card does not wait for the answer.
        assert_eq!(buttons().await, Some(0));
        let asked = || watched.asked.borrow().clone();
        assert_eq!(
            asked().map(|wanted| wanted.home).as_deref(),
            Some(r"E:\open")
        );
        link(r"E:\other");
        assert_eq!(buttons().await, Some(0));
        link(r"E:\open");
        assert_eq!(buttons().await, Some(1));
        watched.found.send_replace(Some(Found {
            answer: Answer::None,
            ..self::link(r"E:\open", &[])
        }));
        assert_eq!(buttons().await, Some(0), "it has become private");
        link(r"E:\open");
        assert_eq!(buttons().await, Some(1));
        // The hidden one may have the same repository.
        watched
            .choose
            .send_modify(|settings| settings.stealth = vec!["client".to_owned()]);
        assert_eq!(buttons().await, Some(0));
        assert_eq!(
            asked().map(|wanted| wanted.stealth),
            Some(vec!["client".to_owned()])
        );
        watched.agree(false);
        assert_eq!(buttons().await, None);
        assert_eq!(*watched.asked.borrow(), None);
        Ok(())
    }

    /// Its page is taken back when a session ends. That must not take the place of a look for the next one.
    #[tokio::test(start_paused = true)]
    async fn the_looks_after_an_end_are_as_many_with_the_button() -> AppResult<()> {
        let mut looks = Vec::new();
        for project_button in [false, true] {
            let settings = Settings {
                project_button,
                ..agreed()
            };
            let watched = Watched::start(settings, &[])?;
            watched.hears("open").await?;
            watched.after(MOMENT).await;
            let link = link(r"E:\open", &[]);
            watched.found.send_replace(project_button.then_some(link));
            watched.after(MOMENT).await;
            watched
                .events
                .send(event("open", EventKind::Ended))
                .await
                .map_err(|_| AppError::DiscordTimeout)?;
            watched.after(MOMENT).await;
            assert_eq!(*watched.asked.borrow(), None);
            if project_button {
                watched.found.send_replace(None);
            }
            looks.push(watched.after(MINUTE).await.2);
        }
        assert_eq!(looks[0], looks[1]);
        assert!(looks[0] > 0);
        Ok(())
    }

    /// Not even GitHub hears of a project that is not to be shown.
    #[tokio::test(start_paused = true)]
    async fn nobody_is_asked_about_what_is_not_shown() -> AppResult<()> {
        let wanted = || Settings {
            project_button: true,
            ..agreed()
        };
        for settings in [
            agreed(),
            Settings {
                show_project: false,
                ..wanted()
            },
            Settings {
                stealth: vec!["open".to_owned()],
                ..wanted()
            },
            Settings {
                manage_hooks: false,
                ..wanted()
            },
        ] {
            let watched = Watched::start(settings.clone(), &["open"])?;
            watched.after(MINUTE).await;
            assert!(!watched.asked.has_changed().unwrap_or(true), "{settings:?}");
        }
        let watched = Watched::start(wanted(), &[])?;
        watched.paused.send_replace(true);
        watched.after(MOMENT).await;
        watched.hears("open").await?;
        watched.after(MINUTE).await;
        assert!(!watched.asked.has_changed().unwrap_or(true), "paused");
        Ok(())
    }
}
