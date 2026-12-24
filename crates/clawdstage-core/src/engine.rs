//! Connects the parts: events in, cards out.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::{
    sync::{mpsc, watch},
    time::{MissedTickBehavior, interval},
};

use crate::{
    AppResult,
    event::{Millis, StageEvent},
    presence::{Card, Show, compose, filter},
    settings::Settings,
    sources::claude::sessions::SessionFiles,
    state::{Scene, Stage},
};

/// How soon an approved permission shows, and how fine every timeout is.
const TICK: Duration = Duration::from_secs(1);

pub fn now() -> Millis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| Millis::try_from(since.as_millis()).ok())
        .unwrap_or_default()
}

/// Runs until one of the channels has no other end any more. While paused there is no card, but what
/// happens is still followed.
pub async fn run(
    mut settings: watch::Receiver<Settings>,
    mut show: Show,
    claude_dir: &Path,
    mut events: mpsc::Receiver<StageEvent>,
    mut paused: watch::Receiver<bool>,
    cards: watch::Sender<Option<Card>>,
    projects: watch::Sender<Vec<String>>,
) -> AppResult<()> {
    let mut stage = Stage::new(0);
    let mut choices = settings.borrow_and_update().clone();
    let mut taken_back = 0_u32;
    let mut files = SessionFiles::new(claude_dir);
    let profile = std::env::var("USERPROFILE").ok();
    let mut tick = interval(TICK);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let look = tokio::select! {
            event = events.recv() => match event {
                // A new session is looked up at once: it may be a script that must not be shown.
                Some(event) => stage.apply(event, now()),
                None => return Ok(()),
            },
            _ = tick.tick() => true,
            changed = settings.changed() => match changed {
                Ok(()) => false,
                Err(_) => return Ok(()),
            },
            changed = paused.changed() => match changed {
                Ok(()) => false,
                Err(_) => return Ok(()),
            },
            () = cards.closed() => return Ok(()),
        };
        if look {
            for said in files.poll() {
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
    use tokio::time::timeout;

    use super::*;
    use crate::{
        AppError,
        event::{EventKind, ToolKind},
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
        let claude_dir = folder.path().to_owned();
        let running = tokio::spawn(async move {
            run(
                settings,
                Show::new(CustomVerbs::None, 1),
                &claude_dir,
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
}
