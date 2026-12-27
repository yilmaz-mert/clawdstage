//! The page a project has on GitHub, for a button on the card. Shown only if everybody can see it anyway.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

use crate::{paths, settings::is_hidden};

/// What stands before the owner and the name of a repository.
pub const GITHUB: &str = "https://github.com/";

/// How long an answer counts. A repository can be made private at any time.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// How long until somebody who did not answer is asked again.
const RETRY: Duration = Duration::from_secs(5 * 60);

/// The project whose page is wanted. With another Stealth list it is another question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub home: String,
    pub stealth: Vec<String>,
}

/// What is known about the page of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Its address, which everybody can open.
    Public(String),
    /// There is none, or not for everybody.
    None,
    /// Nobody could tell.
    Unknown,
}

/// What was found out, and about what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub wanted: Wanted,
    pub answer: Answer,
}

/// What the user is told about the page of the shown project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lookup {
    Asking,
    Public,
    None,
    Unknown,
}

impl Lookup {
    /// `None` while nobody wants to know.
    pub fn of(wanted: Option<&Wanted>, found: Option<&Found>) -> Option<Self> {
        let wanted = wanted?;
        let found = found.filter(|found| found.wanted == *wanted);
        Some(match found.map(|found| &found.answer) {
            None => Self::Asking,
            Some(Answer::Public(_)) => Self::Public,
            Some(Answer::None) => Self::None,
            Some(Answer::Unknown) => Self::Unknown,
        })
    }
}

/// Looks up the page of whichever project is asked for. `ask` may take its time: nobody waits for it but
/// this, and it is dropped once something else is asked for: the project may have been hidden meanwhile.
/// Runs until nobody asks any more.
pub async fn follow<F: Future<Output = Answer>>(
    mut asked: watch::Receiver<Option<Wanted>>,
    found: watch::Sender<Option<Found>>,
    ask: impl Fn(Wanted) -> F,
) {
    let mut known: Vec<(Wanted, Answer, Instant)> = Vec::new();
    loop {
        let wanted = asked.borrow_and_update().clone();
        let mut end = None;
        let mut latest = None;
        if let Some(wanted) = wanted {
            let now = Instant::now();
            known.retain(|(_, _, end)| *end > now);
            // To the letter: `paths` takes some folders for the same that are not.
            let Some((_, answer, until)) = known.iter().find(|(other, ..)| *other == wanted) else {
                let answer = tokio::select! {
                    answer = ask(wanted.clone()) => answer,
                    changed = asked.changed() => if changed.is_ok() { continue } else { return },
                };
                let counts = match answer {
                    Answer::Unknown => RETRY,
                    Answer::Public(_) | Answer::None => FRESH,
                };
                known.push((wanted, answer, Instant::now() + counts));
                continue;
            };
            end = Some(*until);
            let answer = answer.clone();
            latest = Some(Found { wanted, answer });
        }
        found.send_if_modified(|current| {
            let changed = *current != latest;
            if changed {
                *current = latest;
            }
            changed
        });
        tokio::select! {
            changed = asked.changed() => if changed.is_err() { return },
            () = async { match end { Some(end) => sleep_until(end).await, None => std::future::pending().await } } => {}
        }
    }
}

/// The address on GitHub of the repository that the project is in, from its own Git settings, unless it
/// belongs to a hidden one. `profile` is the user's home folder: a repository of all that is in there is
/// not the project's.
pub fn address(wanted: &Wanted, profile: Option<&str>) -> Option<String> {
    let git = Path::new(&wanted.home)
        .ancestors()
        .take_while(|folder| {
            !profile.is_some_and(|profile| paths::same_folder(profile, &folder.to_string_lossy()))
        })
        .find_map(git_folder)?;
    let page = page_from(&git)?;
    // Git writes it with `..`, which no hidden folder matches.
    let git = std::path::absolute(git).ok()?;
    let is_hidden = is_hidden(&wanted.stealth, &git.to_string_lossy())
        || is_hidden(&wanted.stealth, &page)
        || wanted.stealth.iter().any(|entry| is_copy(entry, &page));
    (!is_hidden).then_some(page)
}

/// Whether the hidden `entry` is a folder with the same repository: a clone or a second working copy can
/// lie anywhere, under any name.
fn is_copy(entry: &str, page: &str) -> bool {
    let folder = Path::new(entry.trim());
    folder.is_absolute()
        && git_folder(folder)
            .and_then(|git| page_from(&git))
            .is_some_and(|hidden| hidden.eq_ignore_ascii_case(page))
}

fn page_from(git: &Path) -> Option<String> {
    page(&origin(&fs::read_to_string(git.join("config")).ok()?)?)
}

/// Where Git keeps the settings of the repository that has its top in `folder`.
fn git_folder(folder: &Path) -> Option<PathBuf> {
    let git = folder.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    // In submodules and additional working copies it is a file that names the place.
    let place = fs::read_to_string(git).ok()?;
    let place = folder.join(place.strip_prefix("gitdir:")?.trim());
    Some(match fs::read_to_string(place.join("commondir")) {
        Ok(common) => place.join(common.trim()),
        Err(_) => place,
    })
}

/// The `url` of the remote `origin`. It can hold a password.
fn origin(config: &str) -> Option<String> {
    let mut is_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            is_origin = line == "[remote \"origin\"]";
        } else if is_origin
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case("url")
        {
            return Some(value.trim().trim_matches('"').to_owned());
        }
    }
    None
}

/// The page of a repository on GitHub, with nothing of `remote` but the owner and the name.
fn page(remote: &str) -> Option<String> {
    let (server, path) = match remote.split_once("://") {
        Some(("https" | "http" | "ssh" | "git", rest)) => rest.split_once('/')?,
        Some(_) => return None,
        // git@github.com:owner/name.git
        None => remote.split_once(':')?,
    };
    let host = server.rsplit('@').next()?.split(':').next()?;
    let is_github = ["github.com", "www.github.com", "ssh.github.com"]
        .into_iter()
        .any(|known| known.eq_ignore_ascii_case(host));
    let path = path.trim_matches('/');
    let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    let consists_of = |text: &str, others: &[u8]| {
        !text.is_empty()
            && text.len() <= 100
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || others.contains(&byte))
    };
    let is_repository = consists_of(owner, b"-")
        && !owner.starts_with('-')
        && consists_of(name, b"-_.")
        && ![".", ".."].contains(&name);
    (is_github && is_repository).then(|| format!("{GITHUB}{owner}/{name}"))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{
            Arc,
            atomic::{AtomicU32, Ordering::Relaxed},
        },
    };

    use tokio::time::sleep;

    use super::*;
    use crate::AppResult;

    const PAGE: &str = "https://github.com/me/app";

    fn config(url: &str) -> String {
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n\tfetch = +refs\n")
    }

    fn wanted(home: &str) -> Wanted {
        Wanted {
            home: home.to_owned(),
            stealth: Vec::new(),
        }
    }

    /// The address found from `home` when `config` is the project's.
    fn found(config: &str) -> AppResult<Option<String>> {
        let folder = tempfile::tempdir()?;
        fs::create_dir(folder.path().join(".git"))?;
        fs::write(folder.path().join(".git/config"), config)?;
        Ok(address(&wanted(&folder.path().to_string_lossy()), None))
    }

    #[test]
    fn every_way_to_write_a_github_address_is_understood() -> AppResult<()> {
        for url in [
            "https://github.com/me/app.git",
            "https://github.com/me/app",
            "https://github.com/me/app/",
            "https://www.github.com/me/app.git",
            "https://GitHub.com/me/app.git",
            "http://github.com/me/app.git",
            "git://github.com/me/app.git",
            "git@github.com:me/app.git",
            "ssh://git@github.com/me/app.git",
            "ssh://git@github.com:22/me/app.git",
            "ssh://git@ssh.github.com:443/me/app.git",
            // The password stays where it is.
            "https://me:secret@github.com/me/app.git",
            "https://secret@github.com/me/app.git",
            "\"https://github.com/me/app.git\"",
        ] {
            assert_eq!(found(&config(url))?.as_deref(), Some(PAGE), "{url}");
        }
        assert_eq!(
            found(&config("git@github.com:my-org/My.App_2.git"))?.as_deref(),
            Some("https://github.com/my-org/My.App_2")
        );
        Ok(())
    }

    #[test]
    fn nothing_else_is_taken_for_one() -> AppResult<()> {
        for url in [
            "",
            "https://gitlab.com/me/app.git",
            "https://github.com.evil.example/me/app.git",
            "https://evil.example/github.com/me/app.git",
            "https://github.com@evil.example/me/app",
            "git@github-work:me/app.git",
            "https://github.com/me",
            "https://github.com/me/app/more",
            "https://github.com/me/..",
            "https://github.com/me/a b",
            "https://github.com/me/app?x=1",
            "https://github.com/-x/$(calc)",
            r"C:\Repos\app.git",
            "../app.git",
        ] {
            assert_eq!(found(&config(url))?, None, "{url}");
        }
        for text in [
            "",
            "[remote \"upstream\"]\n\turl = https://github.com/me/app.git\n",
            "[remote \"origin\"]\n\tpushurl = https://github.com/me/app.git\n",
            "[remote \"origin\"]\n[other]\n\turl = https://github.com/me/app.git\n",
        ] {
            assert_eq!(found(text)?, None, "{text}");
        }
        Ok(())
    }

    #[test]
    fn the_repository_is_found_from_inside_but_not_from_beside() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let path = |name: &str| folder.path().join(name);
        let from = |name: &str, profile: Option<&str>| {
            let profile = profile.map(|name| path(name).to_string_lossy().into_owned());
            address(&wanted(&path(name).to_string_lossy()), profile.as_deref())
        };
        fs::create_dir_all(path("me/app/.git/worktrees/side"))?;
        fs::create_dir_all(path("me/app/src/deep"))?;
        fs::create_dir_all(path("me/other"))?;
        fs::write(
            path("me/app/.git/config"),
            config("git@github.com:me/app.git"),
        )?;
        assert_eq!(from("me/app/src/deep", None).as_deref(), Some(PAGE));
        assert_eq!(from("me/other", None), None);
        assert_eq!(from("me/gone", None), None);

        // A second working copy, as `git worktree add` makes it.
        fs::create_dir(path("me/side"))?;
        let inside = path("me/app/.git/worktrees/side");
        fs::write(
            path("me/side/.git"),
            format!("gitdir: {}\n", inside.display()),
        )?;
        fs::write(inside.join("commondir"), "../..\n")?;
        assert_eq!(from("me/side", None).as_deref(), Some(PAGE));

        // A submodule has settings of its own.
        fs::create_dir_all(path("me/app/.git/modules/part"))?;
        fs::create_dir(path("me/app/part"))?;
        fs::write(path("me/app/part/.git"), "gitdir: ../.git/modules/part\n")?;
        fs::write(
            path("me/app/.git/modules/part/config"),
            config("https://github.com/me/part"),
        )?;
        assert_eq!(
            from("me/app/part", None).as_deref(),
            Some("https://github.com/me/part")
        );

        // Somebody keeps their whole profile in Git.
        fs::create_dir(path("me/.git"))?;
        fs::write(
            path("me/.git/config"),
            config("https://github.com/me/dotfiles"),
        )?;
        assert_eq!(from("me/other", Some("me")), None);
        assert_eq!(from("me/app", Some("me")).as_deref(), Some(PAGE));
        Ok(())
    }

    /// A second working copy or a clone can be anywhere, under any name.
    #[test]
    fn another_copy_of_a_hidden_project_is_as_hidden() -> AppResult<()> {
        let folder = tempfile::tempdir()?;
        let path = |name: &str| {
            let path = folder.path().join(name);
            path.to_string_lossy().replace('/', "\\")
        };
        let settings = config("git@github.com:me/shop.git");
        let copy = |name: &str, git: &str, common: &str| -> AppResult<()> {
            fs::create_dir_all(path(name))?;
            fs::create_dir_all(path(git))?;
            fs::write(
                path(&format!("{name}/.git")),
                format!("gitdir: {}\n", path(git)),
            )?;
            fs::write(path(&format!("{git}/commondir")), common)?;
            Ok(())
        };
        // One with its settings inside, one that is a submodule, and one without a main folder.
        for (hidden, git, fix) in [
            ("client", "client/.git", "fix-1"),
            ("super/part", "super/.git/modules/part", "fix-2"),
            ("bare/main", "bare/.bare", "bare/fix"),
        ] {
            fs::create_dir_all(path(git))?;
            fs::write(path(&format!("{git}/config")), &settings)?;
            if hidden != "client" {
                copy(hidden, &format!("{git}/worktrees/main"), "../..\n")?;
            }
            copy(fix, &format!("{git}/worktrees/fix"), "../..\n")?;
        }
        fs::create_dir_all(path("clone/.git"))?;
        fs::write(
            path("clone/.git/config"),
            config("https://github.com/Me/Shop"),
        )?;

        let from = |home: &str, entry: &str| {
            let stealth = vec![entry.to_owned()];
            assert!(!is_hidden(&stealth, &path(home)), "not by its own name");
            let home = path(home);
            address(&Wanted { home, stealth }, None)
        };
        for home in ["fix-1", "fix-2", "bare/fix", "clone"] {
            for hidden in ["client", "super/part", "bare/main"] {
                assert_eq!(from(home, &path(hidden)), None, "{home} of {hidden}");
            }
            assert_eq!(from(home, "Shop"), None, "called like it");
            assert!(from(home, &path("other")).is_some(), "{home}");
            assert!(from(home, "other").is_some(), "{home}");
        }
        assert_eq!(from("fix-1", "client"), None);
        assert_eq!(from("fix-2", &path("super")), None);
        // The rest of a project with a hidden folder in it is not hidden.
        assert!(from("clone", &path("clone/secret")).is_some());
        Ok(())
    }

    struct Fake {
        asked: watch::Sender<Option<Wanted>>,
        found: watch::Receiver<Option<Found>>,
        answers: watch::Sender<Answer>,
        times: Arc<AtomicU32>,
    }

    impl Fake {
        /// Each answer takes three seconds.
        fn start() -> Self {
            let (asked, homes) = watch::channel(None);
            let (tell, found) = watch::channel(None);
            let answers = watch::Sender::new(Answer::Public(PAGE.to_owned()));
            let times = Arc::new(AtomicU32::new(0));
            let (count, answer) = (Arc::clone(&times), answers.subscribe());
            tokio::spawn(follow(homes, tell, move |_| {
                count.fetch_add(1, Relaxed);
                let answer = answer.borrow().clone();
                async move {
                    sleep(Duration::from_secs(3)).await;
                    answer
                }
            }));
            Self {
                asked,
                found,
                answers,
                times,
            }
        }

        fn ask(&self, home: Option<&str>) {
            self.asked.send_replace(home.map(wanted));
        }

        /// The known page, and how often somebody was asked meanwhile.
        async fn after(&self, seconds: u64) -> (Option<String>, u32) {
            sleep(Duration::from_millis(seconds * 1_000 + 1)).await;
            let link = self.found.borrow().clone();
            let link = link.filter(|found| matches!(found.answer, Answer::Public(_)));
            (
                link.map(|link| link.wanted.home),
                self.times.swap(0, Relaxed),
            )
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_is_asked_for_once_and_then_again_from_time_to_time() {
        let fake = Fake::start();
        assert_eq!(fake.after(3_600).await, (None, 0), "nobody wants to know");
        fake.ask(Some(r"E:\app"));
        assert_eq!(fake.after(1).await, (None, 1));
        assert_eq!(fake.after(3).await, (Some(r"E:\app".to_owned()), 0));
        // Two projects by turns.
        for (home, times) in [(r"E:\b", 1), (r"E:\app", 0), (r"E:\b", 0)] {
            fake.ask(Some(home));
            assert_eq!(fake.after(4).await, (Some(home.to_owned()), times));
        }
        fake.answers.send_replace(Answer::None);
        assert_eq!(fake.after(30 * 60).await, (None, 1), "it is private now");
        assert_eq!(fake.after(20 * 60).await, (None, 0));
        fake.ask(None);
        assert_eq!(fake.after(3_600).await, (None, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn no_answer_is_no_page_but_is_asked_for_again_soon() {
        let fake = Fake::start();
        fake.answers.send_replace(Answer::Unknown);
        fake.ask(Some(r"E:\app"));
        assert_eq!(fake.after(60).await, (None, 1));
        fake.answers.send_replace(Answer::Public(PAGE.to_owned()));
        assert_eq!(fake.after(5 * 60).await, (Some(r"E:\app".to_owned()), 1));
    }

    /// Hiding takes them for the same on purpose. Here one would get the page of the other.
    #[tokio::test(start_paused = true)]
    async fn folders_that_differ_in_a_turkish_letter_are_two_projects() {
        let fake = Fake::start();
        for home in [r"E:\sinir", r"E:\sınır"] {
            fake.ask(Some(home));
            assert_eq!(fake.after(4).await, (Some(home.to_owned()), 1));
        }
    }

    /// Never the page of one project on the card of another, and no question that nobody wants answered.
    #[tokio::test(start_paused = true)]
    async fn a_question_is_dropped_once_something_else_is_asked() {
        let fake = Fake::start();
        fake.ask(Some(r"E:\a"));
        assert_eq!(fake.after(1).await, (None, 1));
        fake.ask(Some(r"E:\b"));
        assert_eq!(fake.after(4).await, (Some(r"E:\b".to_owned()), 1));
        fake.ask(Some(r"E:\a"));
        assert_eq!(fake.after(4).await, (Some(r"E:\a".to_owned()), 1));
        fake.ask(None);
        assert_eq!(fake.after(1).await, (None, 0));
    }

    /// What is hidden decides about the page, so an answer from before counts no more.
    #[tokio::test(start_paused = true)]
    async fn another_stealth_list_is_another_question() {
        let fake = Fake::start();
        fake.ask(Some(r"E:\a"));
        assert_eq!(fake.after(4).await, (Some(r"E:\a".to_owned()), 1));
        fake.answers.send_replace(Answer::None);
        fake.asked.send_replace(Some(Wanted {
            home: r"E:\a".to_owned(),
            stealth: vec!["client".to_owned()],
        }));
        assert_eq!(fake.after(4).await, (None, 1));
    }
}
