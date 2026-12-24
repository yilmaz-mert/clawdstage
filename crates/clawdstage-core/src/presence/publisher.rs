//! Keeps Discord showing the latest card, whatever happens to the connection.

use std::time::Duration;

use serde::Serialize;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, sleep, sleep_until},
};

use super::{
    card::Card,
    limiter::{Limiter, Update},
};
use crate::{
    AppError, AppResult,
    discord::{Activity, DiscordClient},
};

/// Discord itself delays an app that connects more than twice a minute.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(60);

/// What became of the newest card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    /// Discord does not answer, and shows nothing of ours.
    Offline,
    /// Discord still shows an older one, or none.
    OnItsWay,
    Done,
    /// Discord did not take it and shows nothing.
    Refused,
}

/// Runs until the sender is dropped. Only the newest card counts: ones it had no time for are skipped.
pub async fn publish<S, F>(
    connect: impl Fn() -> F,
    mut desired: watch::Receiver<Option<Card>>,
    delivery: watch::Sender<Delivery>,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
    F: Future<Output = AppResult<DiscordClient<S>>>,
{
    let mut limiter = Limiter::default();
    let mut retry = RETRY_FIRST;
    let mut said = None;
    while desired.wait_for(Option::is_some).await.is_ok() {
        let error = match connect().await {
            Ok(mut discord) => {
                tracing::info!("connected to Discord");
                said = None;
                let ended = keep_up(
                    &mut discord,
                    &mut desired,
                    &mut limiter,
                    &mut retry,
                    &delivery,
                )
                .await;
                delivery.send_replace(Delivery::Offline);
                match ended {
                    Some(error) => error,
                    None => return,
                }
            }
            Err(error) => error,
        };
        // Discord may stay closed for hours: the same reason is given once, not every minute.
        let reason = error.to_string();
        if said.as_ref() != Some(&reason) {
            tracing::warn!("{reason}; trying again until it works");
            said = Some(reason);
        }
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
    delivery: &watch::Sender<Delivery>,
) -> Option<AppError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // A new connection shows nothing yet.
    let mut shown: Option<Card> = None;
    let mut refused = Vec::new();
    loop {
        let newest = desired.borrow_and_update().clone();
        let is_card = newest.is_some();
        let wanted = newest.and_then(|card| acceptable(card, &refused));
        let activity = |card: &Option<Card>| card.as_ref().map(|card| card.activity.clone());
        let settled = activity(&wanted) == activity(&shown);
        if settled {
            shown.clone_from(&wanted);
        }
        delivery.send_replace(match settled {
            false => Delivery::OnItsWay,
            true if is_card && wanted.is_none() => Delivery::Refused,
            true => Delivery::Done,
        });
        let now = Instant::now();
        let ready = (!settled).then(|| {
            let update = match (&wanted, &shown) {
                (None, _) => Update::Withdraw,
                (Some(new), Some(old)) if new.taken_back != old.taken_back => Update::Withdraw,
                (Some(new), Some(old)) if new.skin == old.skin => Update::Words,
                _ => Update::Skin,
            };
            limiter.ready_at(now, update)
        });
        if ready.is_some_and(|ready| ready <= now) {
            limiter.record(now);
            let sent = discord
                .set_activity(wanted.as_ref().map(|card| &card.activity))
                .await;
            match (sent, wanted) {
                (Ok(()), wanted) => shown = wanted,
                // Discord goes on showing the old one. What is next is decided anew: by now the user may
                // have hidden this very card.
                (Err(AppError::DiscordRefused { code, message }), Some(card)) => {
                    tracing::warn!(code, "Discord refused a card: {message}");
                    refused.truncate(1);
                    refused.insert(0, card.activity);
                }
                (Err(error), _) => return Some(error),
            }
            *retry = RETRY_FIRST;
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
fn acceptable(mut card: Card, refused: &[Activity]) -> Option<Card> {
    if refused.contains(&card.activity) {
        card.activity.large = None;
    }
    (!refused.contains(&card.activity)).then_some(card)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tokio::{io::DuplexStream, sync::mpsc, time::timeout};

    use super::*;
    use crate::{
        discord::{Image, ImageUrl, testing},
        state::Skin,
    };

    fn card(skin: Skin, details: &str) -> Card {
        Card {
            skin,
            activity: Activity {
                details: details.to_owned(),
                large: ImageUrl::new("https://example.com/a.gif")
                    .ok()
                    .map(|url| Image {
                        url,
                        text: String::new(),
                    }),
                ..Activity::default()
            },
            taken_back: 0,
        }
    }

    /// Accepts connections and passes on the other ends.
    struct Fake {
        desired: watch::Sender<Option<Card>>,
        connections: mpsc::Receiver<DuplexStream>,
        delivery: watch::Receiver<Delivery>,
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
        let (report, delivery) = watch::channel(Delivery::Offline);
        tokio::spawn(publish(connect, receiver, report));
        Fake {
            desired,
            connections,
            delivery,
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
        assert_eq!(begin.elapsed().as_secs(), 4);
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

    #[tokio::test(start_paused = true)]
    async fn what_is_taken_back_does_not_wait() -> AppResult<()> {
        let mut fake = start();
        let begin = Instant::now();
        fake.desired.send_replace(Some(card(Skin::Coding, "a")));
        let mut discord = fake.connections.recv().await.ok_or_else(gone)?;
        next(&mut discord, false).await?;
        for word in ["b", "secret"] {
            fake.desired.send_replace(Some(card(Skin::Coding, word)));
            next(&mut discord, false).await?;
        }
        assert_eq!(begin.elapsed().as_secs(), 8);
        // Another project's card, which would have to wait as mere new words.
        fake.desired.send_replace(Some(Card {
            taken_back: 1,
            ..card(Skin::Coding, "other")
        }));
        let sent = next(&mut discord, false).await?;
        assert_eq!(sent.map(|a| a["details"].clone()), Some(json!("other")));
        assert_eq!(begin.elapsed().as_secs(), 8);
        fake.delivery
            .wait_for(|now| *now == Delivery::Done)
            .await
            .map_err(|_| gone())?;
        // The same card with a new number is no news.
        fake.desired.send_replace(Some(Card {
            taken_back: 2,
            ..card(Skin::Coding, "other")
        }));
        assert!(
            timeout(Duration::from_secs(60), next(&mut discord, false))
                .await
                .is_err()
        );
        fake.desired.send_replace(Some(Card {
            taken_back: 2,
            ..card(Skin::Coding, "more")
        }));
        tokio::task::yield_now().await;
        assert_eq!(*fake.delivery.borrow(), Delivery::OnItsWay);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_refusal_leaves_no_old_card_and_revives_no_hidden_one() -> AppResult<()> {
        let mut fake = start();
        fake.desired.send_replace(Some(card(Skin::Coding, "old")));
        let mut discord = fake.connections.recv().await.ok_or_else(gone)?;
        next(&mut discord, false).await?;
        fake.desired.send_replace(Some(card(Skin::Coding, "new")));
        assert!(
            next(&mut discord, true)
                .await?
                .is_some_and(|a| !a["assets"].is_null())
        );
        assert!(
            next(&mut discord, true)
                .await?
                .is_some_and(|a| a["assets"].is_null())
        );
        assert_eq!(next(&mut discord, false).await?, None);
        fake.delivery
            .wait_for(|now| *now == Delivery::Refused)
            .await
            .map_err(|_| gone())?;

        fake.desired
            .send_replace(Some(card(Skin::Coding, "hidden soon")));
        let command = testing::receive(&mut discord).await?;
        fake.desired.send_replace(None);
        let refusal = json!({ "evt": "ERROR", "nonce": command["nonce"], "data": { "code": 4000, "message": "no" } });
        testing::send(&mut discord, refusal).await?;
        assert!(
            timeout(Duration::from_secs(60), next(&mut discord, false))
                .await
                .is_err()
        );
        Ok(())
    }
}
