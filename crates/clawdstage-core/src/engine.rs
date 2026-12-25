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
    settings::Settings,
    state::{Scene, Stage},
};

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
/// `look` asks the agents' own files what the events leave out, first at the start: a session may be open
/// already. Without a session there is nothing to ask and no clock to watch: the task sleeps until the next
/// event.
pub async fn run(
    mut settings: watch::Receiver<Settings>,
    mut show: Show,
    mut look: impl FnMut() -> Vec<StageEvent>,
    mut events: mpsc::Receiver<StageEvent>,
    mut paused: watch::Receiver<bool>,
    cards: watch::Sender<Option<Card>>,
    projects: watch::Sender<Vec<String>>,
) -> AppResult<()> {
    let mut stage = Stage::new(0);
    let mut choices = settings.borrow_and_update().clone();
    let mut taken_back = 0_u32;
    let profile = std::env::var("USERPROFILE").ok();
    let mut next_look = Some(Instant::now());
    loop {
        let is_time = tokio::select! {
            event = events.recv() => match event {
                // A new session is looked up at once: it may be a script that must not be shown.
                Some(event) => stage.apply(event, now()),
                None => return Ok(()),
            },
            () = async { sleep_until(next_look.unwrap_or_else(Instant::now)).await }, if next_look.is_some() => true,
            changed = settings.changed() => match changed {
                // It may bring back a session that nobody has looked at for hours.
                Ok(()) => next_look.is_none(),
                Err(_) => return Ok(()),
            },
            changed = paused.changed() => match changed {
                Ok(()) => false,
                Err(_) => return Ok(()),
            },
            () = cards.closed() => return Ok(()),
        };
        if is_time {
            for said in look() {
                stage.apply(said, now());
            }
        }
        let now = now();
        let latest = settings.borrow_and_update().clone();
        if latest.takes_back_from(&choices) {
            taken_back = taken_back.wrapping_add(1);
        }
        choices = latest;
        let visible = |scene: &Scene| filter(scene, &choices, profile.as_deref());
        stage.set_report_for(Millis::from(choices.report_seconds) * 1_000);
        let idle = Millis::from(choices.hide_idle_minutes) * 60_000;
        stage.set_hide_idle_after((idle > 0).then_some(idle));
        let hidden = *paused.borrow_and_update();
        let card = stage
            .scene(now, |scene| visible(scene).is_some())
            .filter(|_| !hidden)
            .and_then(|scene| visible(&scene))
            .map(|view| compose(view, &choices, &mut show, now))
            .transpose()?
            .map(|card| Card { taken_back, ..card });
        cards.send_if_modified(|current| {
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
        projects.send_if_modified(|known| {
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
            ..Settings::default()
        };
        let (send, events) = mpsc::channel(8);
        let (cards, mut card) = watch::channel(None);
        let (pause, paused) = watch::channel(false);
        let (choose, settings) = watch::channel(settings);
        let (projects, known) = watch::channel(Vec::new());
        let mut files = SessionFiles::new(folder.path(), |_, _| Some(true));
        let running = tokio::spawn(async move {
            run(
                settings,
                Show::new(CustomVerbs::None, 1),
                || files.poll(),
                events,
                paused,
                cards,
                projects,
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
        let (_choose, settings) = watch::channel(Settings::default());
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
            look,
            events,
            paused,
            cards,
            watch::Sender::new(Vec::new()),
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
}
