//! Discord Rich Presence over the local IPC pipe.

mod activity;
mod client;
mod frame;

pub use activity::{Activity, ActivityType, Button, Image, ImageUrl, MAX_BUTTONS, StatusDisplay};
pub use client::DiscordClient;

/// Discord's side of the conversation, for tests.
#[cfg(test)]
pub(crate) mod testing {
    use serde_json::{Value, json};
    use tokio::io::DuplexStream;

    use super::frame::{Opcode, read_frame, write_frame};
    use crate::AppResult;

    pub async fn send(discord: &mut DuplexStream, message: Value) -> AppResult<()> {
        write_frame(discord, Opcode::Frame, &serde_json::to_vec(&message)?).await
    }

    pub async fn receive(discord: &mut DuplexStream) -> AppResult<Value> {
        Ok(serde_json::from_slice(&read_frame(discord).await?.payload)?)
    }

    /// Answers the handshake and returns it.
    pub async fn greet(discord: &mut DuplexStream) -> AppResult<Value> {
        let hello = receive(discord).await?;
        send(
            discord,
            json!({ "cmd": "DISPATCH", "evt": "READY", "nonce": null, "data": {} }),
        )
        .await?;
        Ok(hello)
    }
}
