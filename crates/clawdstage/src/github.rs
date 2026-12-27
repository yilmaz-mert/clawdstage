//! Asks GitHub whether everybody can see a project. Without the user's account, so that a private one is
//! not there. The only thing ClawdStage itself asks the internet, and only for the project button.

use std::{path::PathBuf, process::Stdio};

use clawdstage_core::repository::{Answer, GITHUB, Wanted, address};
use tokio::{process::Command, sync::oneshot};

use crate::process::NO_WINDOW;

/// What is known about the page of a project. GitHub does not hear of a hidden one.
pub async fn ask(wanted: Wanted) -> Answer {
    let (tell, told) = oneshot::channel();
    // A thread of its own: a disk can take long to answer, and tokio would wait for it at the end.
    let looking = std::thread::Builder::new()
        .name("repository".to_owned())
        .spawn(move || {
            let profile = std::env::var("USERPROFILE").ok();
            let _ = tell.send(address(&wanted, profile.as_deref()));
        });
    let Some(page) = (match looking {
        Ok(_) => told.await.ok().flatten(),
        Err(_) => return Answer::Unknown,
    }) else {
        return Answer::None;
    };
    let status = match page.strip_prefix(GITHUB) {
        Some(name) => status(&format!("https://api.github.com/repos/{name}")).await,
        None => None,
    };
    answer(page, status.as_deref())
}

/// The status of the answer from `url`, asked with the curl that Windows brings, which knows the
/// certificates and the proxy of this computer. It ends with whoever waits for it: it holds our stdout
/// open for the program that reads it.
async fn status(url: &str) -> Option<String> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\curl.exe");
    let output = Command::new(curl)
        // First, or it reads the user's own settings for curl.
        .arg("-q")
        .args(["--silent", "--head", "--location", "--max-redirs", "3"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-time", "5", "--user-agent", "ClawdStage"])
        .args(["--output", "NUL", "--write-out", "%{http_code}"])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

fn answer(page: String, status: Option<&str>) -> Answer {
    match status {
        Some("200") => Answer::Public(page),
        // Not there, private, or taken down.
        Some("404" | "451") => Answer::None,
        // No connection, or too many questions.
        _ => Answer::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::{
        io::AsyncReadExt,
        net::TcpListener,
        time::{Instant, timeout},
    };

    use super::*;

    /// A server that takes the call and says nothing.
    #[tokio::test]
    async fn the_question_ends_with_whoever_asked() -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("https://{}/", listener.local_addr()?);
        let mut stream = tokio::select! {
            called = listener.accept() => called?.0,
            answer = status(&url) => return Err(std::io::Error::other(format!("{answer:?}"))),
        };
        let left = Instant::now();
        let mut rest = Vec::new();
        // Cut off or closed, either is an end. By itself curl would stay for five seconds.
        let _ = timeout(Duration::from_secs(4), stream.read_to_end(&mut rest)).await;
        assert!(
            left.elapsed() < Duration::from_secs(3),
            "{:?}",
            left.elapsed()
        );
        Ok(())
    }

    #[test]
    fn only_a_page_that_everybody_can_open_counts() {
        let page = "https://github.com/example/project";
        let given = |status| answer(page.to_owned(), status);
        assert_eq!(given(Some("200")), Answer::Public(page.to_owned()));
        for not_there in ["404", "451"] {
            assert_eq!(given(Some(not_there)), Answer::None);
        }
        for unclear in ["000", "301", "403", "429", "500", ""] {
            assert_eq!(given(Some(unclear)), Answer::Unknown, "{unclear}");
        }
        assert_eq!(given(None), Answer::Unknown);
    }

    #[tokio::test]
    async fn nobody_is_asked_about_a_folder_without_a_repository() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let home = folder.path().to_string_lossy().into_owned();
        // The profile ends the search above it; the temporary folder is below it.
        let stealth = Vec::new();
        assert_eq!(ask(Wanted { home, stealth }).await, Answer::None);
        Ok(())
    }
}
