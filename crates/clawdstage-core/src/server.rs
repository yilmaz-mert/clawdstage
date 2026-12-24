//! The local address the agents report to.
//!
//! Every report that carries the token is answered with an empty 204, understood or not. A body could
//! be read as a decision and approve or deny something in the user's name; any other status would put
//! an error into their session.

use std::{
    io::{BufReader, Read},
    sync::Arc,
};

use axum::{
    Router,
    body::Body,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode, header},
    routing::post,
};
use futures_util::TryStreamExt;
use tokio::{
    net::TcpListener,
    sync::mpsc::{self, error::TrySendError},
};
use tokio_util::io::{StreamReader, SyncIoBridge};

use crate::{
    AppResult,
    event::StageEvent,
    sources::claude::{hook, install::HOOK_PATH},
};

/// Bodies carry whole files. They are read as a stream, so this bounds time, not memory.
const MAX_BODY: u64 = 64 * 1024 * 1024;

struct Desk {
    port: u16,
    token: String,
    events: mpsc::Sender<StageEvent>,
}

/// Takes only 127.0.0.1. A taken port usually means a second ClawdStage.
pub async fn bind(port: u16) -> AppResult<TcpListener> {
    Ok(TcpListener::bind(("127.0.0.1", port)).await?)
}

/// Runs until the task is dropped.
pub async fn serve(
    listener: TcpListener,
    token: String,
    events: mpsc::Sender<StageEvent>,
) -> AppResult<()> {
    let desk = Desk {
        port: listener.local_addr()?.port(),
        token,
        events,
    };
    let router = Router::new()
        .route(HOOK_PATH, post(report))
        .layer(DefaultBodyLimit::disable())
        .with_state(Arc::new(desk));
    Ok(axum::serve(listener, router).await?)
}

async fn report(State(desk): State<Arc<Desk>>, request: Request) -> StatusCode {
    let (head, body) = request.into_parts();
    if let Err(status) = admit(&desk, &head.headers) {
        return status;
    }
    match read(body).await {
        Ok(Some(event)) => {
            tracing::debug!(
                kind = event.kind_name(),
                agent = event.agent.is_some(),
                "event"
            );
            // Closed only while shutting down.
            if let Err(TrySendError::Full(_)) = desk.events.try_send(event) {
                tracing::warn!("an event was dropped: too many at once");
            }
        }
        Ok(None) => {}
        // Not why: the message of a JSON error can quote the body.
        Err(_) => tracing::warn!("a report could not be read"),
    }
    StatusCode::NO_CONTENT
}

/// Web pages can reach 127.0.0.1 too: a foreign `Host` is DNS rebinding, any `Origin` is a browser.
fn admit(desk: &Desk, headers: &HeaderMap) -> Result<(), StatusCode> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    if text(header::HOST) != Some(format!("127.0.0.1:{}", desk.port).as_str())
        || headers.contains_key(header::ORIGIN)
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let token = text(header::AUTHORIZATION)
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if same_secret(token.as_bytes(), desk.token.as_bytes()) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

/// Takes the same time wherever the first difference is.
pub fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

async fn read(body: Body) -> AppResult<Option<StageEvent>> {
    let stream = StreamReader::new(body.into_data_stream().map_err(std::io::Error::other));
    let bridge = SyncIoBridge::new(stream);
    tokio::task::spawn_blocking(move || {
        let mut reader = BufReader::with_capacity(16 * 1024, bridge.take(MAX_BODY));
        let event = hook::parse(&mut reader);
        // Read to the end even after an error, or the connection could not be used again.
        std::io::copy(&mut reader, &mut std::io::sink())?;
        event
    })
    .await
    .map_err(std::io::Error::other)?
}

/// A fresh random token, as text for a header.
pub fn new_token() -> AppResult<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };

    use super::*;
    use crate::event::EventKind;

    async fn start() -> AppResult<(u16, mpsc::Receiver<StageEvent>)> {
        let listener = bind(0).await?;
        let port = listener.local_addr()?.port();
        let (sender, events) = mpsc::channel(4);
        tokio::spawn(serve(listener, "secret".to_owned(), sender));
        Ok((port, events))
    }

    async fn ask(stream: &mut TcpStream, head: &str, body: &str) -> AppResult<String> {
        let request = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        stream.write_all(request.as_bytes()).await?;
        let mut answer = vec![0; 4096];
        let length = stream.read(&mut answer).await?;
        Ok(String::from_utf8_lossy(answer.get(..length).unwrap_or_default()).into_owned())
    }

    fn good(port: u16) -> String {
        format!(
            "POST {HOOK_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer secret"
        )
    }

    const STOP: &str = r#"{"hook_event_name":"Stop","session_id":"s"}"#;

    #[tokio::test]
    async fn the_answer_is_always_an_empty_204() -> AppResult<()> {
        let (port, mut events) = start().await?;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        let long = format!(
            r#"{{"tool_input":{{"content":"{}"}},"hook_event_name":"Stop","session_id":"s"}}"#,
            "x".repeat(3_000_000)
        );
        // One connection for all: Claude Code keeps it open. The channel overflows on the way.
        for body in [
            STOP,
            "",
            "{",
            "[]",
            "null",
            r#"{"hook_event_name":"New","session_id":"s"}"#,
            &long,
            STOP,
            STOP,
            STOP,
            STOP,
        ] {
            let answer = ask(&mut stream, &good(port), body).await?;
            assert!(answer.starts_with("HTTP/1.1 204 "), "{answer}");
            assert!(answer.ends_with("\r\n\r\n"), "{answer}");
        }
        for _ in 0..2 {
            let kind = events.recv().await.map(|event| event.kind);
            assert_eq!(
                kind,
                Some(EventKind::Finished {
                    still_running: false
                })
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn strangers_are_turned_away() -> AppResult<()> {
        let (port, mut events) = start().await?;
        let good = good(port);
        let cases = [
            (good.replace("Bearer secret", "Bearer secreT"), "401"),
            (good.replace("Bearer secret", "Bearer "), "401"),
            (good.replace("\r\nAuthorization: Bearer secret", ""), "401"),
            (good.replace("Host: 127.0.0.1", "Host: evil.example"), "403"),
            (format!("{good}\r\nOrigin: https://evil.example"), "403"),
            (format!("{good}\r\nOrigin: null"), "403"),
            (good.replace("POST", "GET"), "405"),
            (good.replace(HOOK_PATH, "/"), "404"),
        ];
        for (head, status) in cases {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
            let answer = ask(&mut stream, &head, STOP).await?;
            assert!(
                answer.starts_with(&format!("HTTP/1.1 {status} ")),
                "{head}\n{answer}"
            );
        }
        assert!(events.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn tokens_are_long_and_different() -> AppResult<()> {
        let (a, b) = (new_token()?, new_token()?);
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        Ok(())
    }
}
