//! Keeps Discord showing the latest card, whatever happens to the connection.

use std::time::Duration;

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, sleep, sleep_until},
};

use super::{card::Card, limiter::Limiter};
use crate::{
    AppError, AppResult,
    discord::{Activity, DiscordClient},
};

/// Discord itself delays an app that connects more than twice a minute.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(60);

/// Runs until the sender is dropped. Only the newest card counts: ones it had no time for are skipped.
pub async fn publish<S, F>(connect: impl Fn() -> F, mut desired: watch::Receiver<Option<Card>>)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    F: Future<Output = AppResult<DiscordClient<S>>>,
{
    let mut limiter = Limiter::default();
    let mut retry = RETRY_FIRST;
    while desired.wait_for(Option::is_some).await.is_ok() {
        let error = match connect().await {
            Ok(mut discord) => {
                tracing::info!("connected to Discord");
                match keep_up(&mut discord, &mut desired, &mut limiter, &mut retry).await {
                    Some(error) => error,
                    None => return,
                }
            }
            Err(error) => error,
        };
        tracing::warn!("{error}; trying again in {} s", retry.as_secs());
        sleep(retry).await;
        retry = (retry * 2).min(RETRY_MAX);
    }
}

/// Returns why the connection ended, or `None` when there is nothing more to publish.
async fn keep_up<S>(
    discord: &mut DiscordClient<S>,
    desired: &mut watch::Receiver<Option<Card>>,
    limiter: &mut Limiter,
    retry: &mut Duration,
) -> Option<AppError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // A new connection shows nothing yet.
    let mut shown: Option<Card> = None;
    loop {
        let wanted = desired.borrow_and_update().clone();
        let now = Instant::now();
        let ready = if wanted == shown {
            None
        } else {
            let urgent =
                wanted.as_ref().map(|card| card.skin) != shown.as_ref().map(|card| card.skin);
            Some(limiter.ready_at(now, urgent))
        };
        if ready.is_some_and(|ready| ready <= now) {
            limiter.record(now);
            if let Err(error) =
                send(discord, wanted.as_ref().map(|card| &card.activity), limiter).await
            {
                return Some(error);
            }
            *retry = RETRY_FIRST;
            shown = wanted;
            continue;
        }
        tokio::select! {
            changed = desired.changed() => if changed.is_err() { return None },
            error = discord.closed() => return Some(error),
            () = async { match ready { Some(at) => sleep_until(at).await, None => std::future::pending().await } } => {}
        }
    }
}

/// A refused card is tried once without pictures, then given up: sending it again would not help.
async fn send<S>(
    discord: &mut DiscordClient<S>,
    activity: Option<&Activity>,
    limiter: &mut Limiter,
) -> AppResult<()>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let refused = match (discord.set_activity(activity).await, activity) {
        (Err(AppError::DiscordRefused { code, message }), Some(activity)) => {
            tracing::warn!(
                code,
                "Discord refused the card ({message}); trying it without pictures"
            );
            limiter.record(Instant::now());
            discord
                .set_activity(Some(&Activity {
                    large: None,
                    small: None,
                    ..activity.clone()
                }))
                .await
        }
        (result, _) => result,
    };
    match refused {
        Err(error @ AppError::DiscordRefused { .. }) => {
            tracing::warn!("{error}");
            Ok(())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tokio::{io::DuplexStream, sync::mpsc, time::timeout};

    use super::*;
    use crate::{discord::testing, state::Skin};

    fn card(skin: Skin, details: &str) -> Card {
        Card {
            skin,
            activity: Activity {
                details: details.to_owned(),
                ..Activity::default()
            },
        }
    }

    /// Accepts connections and passes on the other ends.
    struct Fake {
        desired: watch::Sender<Option<Card>>,
        connections: mpsc::Receiver<DuplexStream>,
    }

    fn start() -> Fake {
        let (desired, receiver) = watch::channel(None);
        let (sender, connections) = mpsc::channel(4);
        let connect = move || {
            let sender = sender.clone();
            async move {
                let (ours, mut theirs) = tokio::io::duplex(65_536);
                let (client, greeted) = tokio::join!(
                    DiscordClient::handshake(ours, "1"),
                    testing::greet(&mut theirs)
                );
                greeted?;
                sender.send(theirs).await.map_err(|_| gone())?;
                client
            }
        };
        tokio::spawn(publish(connect, receiver));
        Fake {
            desired,
            connections,
        }
    }

    /// The next update's details line, `None` for a cleared card.
    async fn next(discord: &mut DuplexStream, refuse: bool) -> AppResult<Option<Value>> {
        let command = testing::receive(discord).await?;
        let reply = if refuse {
            json!({ "evt": "ERROR", "nonce": command["nonce"], "data": { "code": 4000, "message": "no" } })
        } else {
            json!({ "evt": null, "nonce": command["nonce"] })
        };
        testing::send(discord, reply).await?;
        let activity = command["args"]["activity"].clone();
        Ok((!activity.is_null()).then_some(activity))
    }

    fn gone() -> AppError {
        AppError::DiscordProtocol("the fake was dropped")
    }

    #[tokio::test(start_paused = true)]
    async fn only_the_latest_card_is_sent_and_skins_go_first() -> AppResult<()> {
        let mut fake = start();
        let begin = Instant::now();
        fake.desired.send_replace(Some(card(Skin::Thinking, "one")));
        let mut discord = fake.connections.recv().await.ok_or_else(gone)?;
        assert_eq!(
            next(&mut discord, false)
                .await?
                .map(|a| a["details"].clone()),
            Some(json!("one"))
        );
        for word in ["two", "three", "four"] {
            fake.desired.send_replace(Some(card(Skin::Thinking, word)));
            tokio::task::yield_now().await;
        }
        assert_eq!(
            next(&mut discord, false)
                .await?
                .map(|a| a["details"].clone()),
            Some(json!("four"))
        );
        assert_eq!(begin.elapsed().as_secs(), 4);
        fake.desired.send_replace(None);
        assert_eq!(next(&mut discord, false).await?, None);
        assert_eq!(begin.elapsed().as_secs(), 5);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_restarted_discord_gets_the_card_again() -> AppResult<()> {
        let mut fake = start();
        fake.desired
            .send_replace(Some(card(Skin::Coding, "still here")));
        for _ in 0..3 {
            let mut discord = fake.connections.recv().await.ok_or_else(gone)?;
            assert_eq!(
                next(&mut discord, false)
                    .await?
                    .map(|a| a["details"].clone()),
                Some(json!("still here"))
            );
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_card_is_not_repeated() -> AppResult<()> {
        let mut fake = start();
        fake.desired.send_replace(Some(card(Skin::Coding, "bad")));
        let mut discord = fake.connections.recv().await.ok_or_else(gone)?;
        next(&mut discord, true).await?;
        next(&mut discord, true).await?;
        assert!(
            timeout(Duration::from_secs(600), next(&mut discord, false))
                .await
                .is_err()
        );
        fake.desired.send_replace(Some(card(Skin::Waiting, "good")));
        assert_eq!(
            next(&mut discord, false)
                .await?
                .map(|a| a["details"].clone()),
            Some(json!("good"))
        );
        Ok(())
    }
}
