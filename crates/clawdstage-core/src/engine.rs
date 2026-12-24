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
    presence::{Card, compose, filter},
    settings::Settings,
    sources::claude::sessions::SessionFiles,
    state::{Scene, Stage},
    verbs::Verbs,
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

/// Runs until the events or the cards have no other end any more.
pub async fn run(
    settings: Settings,
    mut verbs: Verbs,
    claude_dir: &Path,
    mut events: mpsc::Receiver<StageEvent>,
    cards: watch::Sender<Option<Card>>,
) -> AppResult<()> {
    let mut stage = Stage::new(Millis::from(settings.report_seconds) * 1_000);
    let mut files = SessionFiles::new(claude_dir);
    let profile = std::env::var("USERPROFILE").ok();
    let show = |scene: &Scene| filter(scene, &settings, profile.as_deref());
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
            () = cards.closed() => return Ok(()),
        };
        if look {
            for said in files.poll() {
                stage.apply(said, now());
            }
        }
        let now = now();
        let card = stage
            .scene(now, |scene| show(scene).is_some())
            .and_then(|scene| show(&scene))
            .map(|view| compose(view, &settings, &mut verbs, now))
            .transpose()?;
        cards.send_if_modified(|current| {
            let changed = *current != card;
            if changed {
                *current = card;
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
        let claude_dir = folder.path().to_owned();
        let running = tokio::spawn(async move {
            run(
                settings,
                Verbs::new(CustomVerbs::None, 1),
                &claude_dir,
                events,
                cards,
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
        drop(send);
        running.await.map_err(std::io::Error::other)?
    }
}
