//! One connection to a running Discord client.
//!
//! A task of its own reads the pipe for as long as the connection lives: it answers pings, notices
//! when Discord goes away, and keeps partial reads from ever being cancelled.

use std::{sync::Arc, time::Duration};

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncWrite, WriteHalf},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    sync::{Mutex, mpsc},
    task::JoinHandle,
    time::timeout,
};

use super::{
    activity::Activity,
    frame::{Opcode, read_frame, write_frame},
};
use crate::{AppError, AppResult};

/// Discord holds back READY when an app has connected more than twice in a minute.
const READY_TIMEOUT: Duration = Duration::from_secs(75);
/// The first use of an image makes Discord fetch it before it answers.
const REPLY_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Deserialize)]
struct Message {
    evt: Option<String>,
    nonce: Option<String>,
    #[serde(default)]
    data: Value,
}

pub struct DiscordClient<S> {
    writer: Arc<Mutex<WriteHalf<S>>>,
    incoming: mpsc::Receiver<AppResult<Message>>,
    reader: JoinHandle<()>,
    last_nonce: u64,
}

impl DiscordClient<NamedPipeClient> {
    /// Connects to the first Discord client that answers (stable, PTB and Canary share the names).
    pub async fn connect(client_id: &str) -> AppResult<Self> {
        for n in 0..10 {
            match ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{n}")) {
                Ok(pipe) => return Self::handshake(pipe, client_id).await,
                Err(error) => tracing::trace!(n, %error, "no Discord on this pipe"),
            }
        }
        Err(AppError::DiscordNotFound)
    }
}

impl<S: AsyncRead + AsyncWrite + Send + 'static> DiscordClient<S> {
    pub async fn handshake(stream: S, client_id: &str) -> AppResult<Self> {
        let (mut read, write) = tokio::io::split(stream);
        let writer = Arc::new(Mutex::new(write));
        let (sender, incoming) = mpsc::channel(8);
        let pong = Arc::clone(&writer);
        let reader = tokio::spawn(async move {
            loop {
                let message = match read_frame(&mut read).await {
                    Ok(frame) => match frame.opcode {
                        Opcode::Ping => {
                            if write_frame(&mut *pong.lock().await, Opcode::Pong, &frame.payload)
                                .await
                                .is_err()
                            {
                                return;
                            }
                            continue;
                        }
                        Opcode::Frame => {
                            serde_json::from_slice(&frame.payload).map_err(AppError::from)
                        }
                        Opcode::Close => Err(AppError::DiscordClosed(close_reason(&frame.payload))),
                        Opcode::Handshake | Opcode::Pong => continue,
                    },
                    Err(error) => Err(error),
                };
                let last = message.is_err();
                if sender.send(message).await.is_err() || last {
                    return;
                }
            }
        });
        let mut client = Self {
            writer,
            incoming,
            reader,
            last_nonce: 0,
        };
        let hello = serde_json::to_vec(&json!({ "v": 1, "client_id": client_id }))?;
        write_frame(&mut *client.writer.lock().await, Opcode::Handshake, &hello).await?;
        timeout(READY_TIMEOUT, async {
            while client.next().await?.evt.as_deref() != Some("READY") {}
            Ok::<(), AppError>(())
        })
        .await
        .map_err(|_| AppError::DiscordTimeout)??;
        Ok(client)
    }

    /// Shows the card, or takes it down with `None`, and waits until Discord has accepted it.
    ///
    /// After any error but [`AppError::DiscordRefused`] the connection is finished: open a new one.
    pub async fn set_activity(&mut self, activity: Option<&Activity>) -> AppResult<()> {
        self.last_nonce += 1;
        let nonce = self.last_nonce.to_string();
        let command = serde_json::to_vec(&json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": nonce,
        }))?;
        timeout(REPLY_TIMEOUT, async {
            write_frame(&mut *self.writer.lock().await, Opcode::Frame, &command).await?;
            loop {
                let message = self.next().await?;
                if message.nonce.as_deref() != Some(nonce.as_str()) {
                    continue;
                }
                if message.evt.as_deref() == Some("ERROR") {
                    return Err(refusal(&message.data));
                }
                return Ok(());
            }
        })
        .await
        .map_err(|_| AppError::DiscordTimeout)?
    }

    /// Returns when the connection is gone. Safe to drop half-way, so it fits in a `select!`.
    pub async fn closed(&mut self) -> AppError {
        loop {
            if let Err(error) = self.next().await {
                return error;
            }
        }
    }

    async fn next(&mut self) -> AppResult<Message> {
        self.incoming
            .recv()
            .await
            .unwrap_or_else(|| Err(AppError::DiscordClosed("connection lost".to_owned())))
    }
}

impl<S> Drop for DiscordClient<S> {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

fn refusal(data: &Value) -> AppError {
    AppError::DiscordRefused {
        code: data["code"].as_i64().unwrap_or_default(),
        message: data["message"]
            .as_str()
            .unwrap_or("no reason given")
            .to_owned(),
    }
}

fn close_reason(payload: &[u8]) -> String {
    serde_json::from_slice::<Value>(payload)
        .ok()
        .and_then(|data| data["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "no reason given".to_owned())
}

#[cfg(test)]
mod tests {
    use tokio::io::DuplexStream;

    use super::*;

    async fn send(discord: &mut DuplexStream, message: Value) -> AppResult<()> {
        write_frame(discord, Opcode::Frame, &serde_json::to_vec(&message)?).await
    }

    async fn receive(discord: &mut DuplexStream) -> AppResult<Value> {
        Ok(serde_json::from_slice(&read_frame(discord).await?.payload)?)
    }

    async fn connected() -> AppResult<(DiscordClient<DuplexStream>, DuplexStream)> {
        let (ours, mut discord) = tokio::io::duplex(4096);
        let (client, served) = tokio::join!(DiscordClient::handshake(ours, "42"), async {
            assert_eq!(
                receive(&mut discord).await?,
                json!({ "v": 1, "client_id": "42" })
            );
            send(
                &mut discord,
                json!({ "cmd": "DISPATCH", "evt": "READY", "nonce": null, "data": {} }),
            )
            .await
        });
        served?;
        Ok((client?, discord))
    }

    #[tokio::test]
    async fn an_update_waits_for_its_own_reply() -> AppResult<()> {
        let (mut client, mut discord) = connected().await?;
        let (sent, served) = tokio::join!(client.set_activity(None), async {
            let command = receive(&mut discord).await?;
            assert_eq!(command["cmd"], "SET_ACTIVITY");
            assert_eq!(command["args"]["activity"], Value::Null);
            send(
                &mut discord,
                json!({ "evt": "ERROR", "nonce": "someone else", "data": {} }),
            )
            .await?;
            send(
                &mut discord,
                json!({ "evt": null, "nonce": command["nonce"], "data": {} }),
            )
            .await
        });
        served?;
        sent
    }

    #[tokio::test]
    async fn a_refusal_leaves_the_connection_usable() -> AppResult<()> {
        let (mut client, mut discord) = connected().await?;
        let activity = Activity::default();
        for refuse in [true, false] {
            let (sent, served) = tokio::join!(client.set_activity(Some(&activity)), async {
                let nonce = receive(&mut discord).await?["nonce"].clone();
                let evt = if refuse { json!("ERROR") } else { Value::Null };
                send(&mut discord, json!({ "evt": evt, "nonce": nonce, "data": { "code": 4000, "message": "bad" } })).await
            });
            served?;
            assert_eq!(
                matches!(sent, Err(AppError::DiscordRefused { code: 4000, .. })),
                refuse
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_ping_is_answered_while_nothing_else_happens() -> AppResult<()> {
        let (_client, mut discord) = connected().await?;
        write_frame(&mut discord, Opcode::Ping, b"{\"n\":1}").await?;
        let pong = read_frame(&mut discord).await?;
        assert_eq!(
            (pong.opcode, pong.payload),
            (Opcode::Pong, b"{\"n\":1}".to_vec())
        );
        Ok(())
    }

    #[tokio::test]
    async fn losing_discord_is_noticed() -> AppResult<()> {
        let (mut client, discord) = connected().await?;
        drop(discord);
        assert!(matches!(client.closed().await, AppError::Io(_)));
        assert!(matches!(
            client.set_activity(None).await,
            Err(AppError::DiscordClosed(_) | AppError::Io(_))
        ));
        Ok(())
    }

    #[tokio::test]
    async fn a_close_frame_carries_its_reason() -> AppResult<()> {
        let (mut client, mut discord) = connected().await?;
        write_frame(
            &mut discord,
            Opcode::Close,
            br#"{"code":4000,"message":"Invalid Client ID"}"#,
        )
        .await?;
        assert!(
            matches!(client.closed().await, AppError::DiscordClosed(reason) if reason == "Invalid Client ID")
        );
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn silence_is_a_timeout() -> AppResult<()> {
        let (mut client, _discord) = connected().await?;
        assert!(matches!(
            client.set_activity(None).await,
            Err(AppError::DiscordTimeout)
        ));
        Ok(())
    }
}
