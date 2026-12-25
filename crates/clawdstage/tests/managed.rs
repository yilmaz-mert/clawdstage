//! `clawdstage-cli managed` as another program sees it: a real process, with folders of its own instead
//! of the user's. No event is ever reported to it, and whoever opens a session with the consent given pauses
//! it first, or uses `--dry-run`: its card would go to the Discord of whoever runs the test.

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, ChildStdout, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// With a hook of the user's own, and a layout nobody would write twice the same way.
const CLAUDE: &str = "{\n   \"model\": \"opus\",\n   \"hooks\": {\"PreToolUse\": [{\"matcher\": \"Bash\",\n      \"hooks\": [{\"type\": \"command\", \"command\": \"rtk hook claude\"}]}]}\n}\n";

struct Home(tempfile::TempDir);

impl Home {
    fn new(ours: &Value) -> std::io::Result<Self> {
        let home = Self(tempfile::tempdir()?);
        fs::create_dir_all(home.path("roaming/ClawdStage"))?;
        fs::create_dir_all(home.path("claude"))?;
        fs::write(
            home.path("roaming/ClawdStage/settings.json"),
            ours.to_string(),
        )?;
        fs::write(home.path("claude/settings.json"), CLAUDE)?;
        Ok(home)
    }

    fn path(&self, below: &str) -> PathBuf {
        self.0.path().join(below)
    }

    fn claude(&self) -> std::io::Result<String> {
        fs::read_to_string(self.path("claude/settings.json"))
    }

    fn ours(&self) -> Result<Value, Box<dyn std::error::Error>> {
        Ok(serde_json::from_slice(&fs::read(
            self.path("roaming/ClawdStage/settings.json"),
        )?)?)
    }

    fn command(&self, args: &[&str]) -> Command {
        // Without the user's PATH there is no Claude Code to ask for its version.
        let system = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let mut command = Command::new(env!("CARGO_BIN_EXE_clawdstage-cli"));
        command
            .arg("managed")
            .args(args)
            .env("APPDATA", self.path("roaming"))
            .env("LOCALAPPDATA", self.path("local"))
            .env("USERPROFILE", self.path("user"))
            .env("CLAUDE_CONFIG_DIR", self.path("claude"))
            .env("PATH", system.join("System32"))
            .env_remove("RUST_LOG")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        command
    }
}

/// A started ClawdStage that has said hello.
struct Sidecar {
    child: Child,
    stdout: BufReader<ChildStdout>,
    greeting: Value,
}

impl Sidecar {
    fn start(home: &Home, args: &[&str]) -> Result<Self, Box<dyn std::error::Error>> {
        Self::spawn(&mut home.command(args))
    }

    fn spawn(command: &mut Command) -> Result<Self, Box<dyn std::error::Error>> {
        let mut child = command.spawn()?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut line = String::new();
        stdout.read_line(&mut line)?;
        let greeting = serde_json::from_str(&line)?;
        Ok(Self {
            child,
            stdout,
            greeting,
        })
    }

    fn ask(&self, line: &str, body: &str) -> Result<(String, Value), Box<dyn std::error::Error>> {
        let host = format!("127.0.0.1:{}", self.greeting["apiPort"]);
        let token = self.greeting["apiToken"].as_str().ok_or("no token")?;
        let mut stream = TcpStream::connect(&host)?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        write!(
            stream,
            "{line} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        let (head, body) = answer.split_once("\r\n\r\n").ok_or("no answer")?;
        let status = head.split(' ').nth(1).unwrap_or_default().to_owned();
        Ok((status, serde_json::from_str(body)?))
    }

    /// Waits for the end, and makes sure that the greeting was all there was on stdout.
    fn ended(mut self) -> Result<ExitStatus, Box<dyn std::error::Error>> {
        let status = wait(&mut self.child)?;
        let mut rest = String::new();
        self.stdout.read_to_string(&mut rest)?;
        assert_eq!(rest, "", "one line only");
        Ok(status)
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn wait(child: &mut Child) -> Result<ExitStatus, Box<dyn std::error::Error>> {
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(20) {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.kill()?;
    Err("it did not end".into())
}

#[test]
fn it_says_hello_adds_its_hooks_and_ends_cleanly_on_request() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    let sidecar = Sidecar::start(&home, &["--install-hooks"])?;
    let names: Vec<&String> = sidecar
        .greeting
        .as_object()
        .ok_or("no object")?
        .keys()
        .collect();
    assert_eq!(names.len(), 4);
    assert_eq!(sidecar.greeting["version"], env!("CARGO_PKG_VERSION"));

    let claude: Value = serde_json::from_str(&home.claude()?)?;
    let url = format!(
        "http://127.0.0.1:{}/clawdstage/hook",
        sidecar.greeting["hookPort"]
    );
    assert_eq!(claude["hooks"]["Stop"][0]["hooks"][0]["url"], json!(url));
    assert_eq!(
        claude["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "rtk hook claude"
    );
    assert_eq!(home.ours()?["manageHooks"], json!(true));

    let (status, state) = sidecar.ask("GET /api/state", "")?;
    assert_eq!(status, "200");
    assert_eq!(
        (&state["hooksInstalled"], &state["autostart"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(
        sidecar.ask("POST /api/change", r#"{"paused":true}"#)?.0,
        "200"
    );
    assert_eq!(sidecar.ask("GET /api/state", "")?.1["paused"], json!(true));

    assert_eq!(sidecar.ask("POST /api/shutdown", "")?.0, "200");
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

#[test]
fn it_ends_cleanly_when_its_parent_is_gone() -> Outcome {
    // The consent of an earlier run counts without the flag.
    let home = Home::new(&json!({ "port": 0, "manageHooks": true }))?;
    let mut sidecar = Sidecar::start(&home, &[])?;
    assert_ne!(home.claude()?, CLAUDE);
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

/// Vanta Deck may bring an older ClawdStage than the one that wrote the file.
#[test]
fn a_setting_from_a_later_version_stays_in_the_file_and_out_of_the_log() -> Outcome {
    let future = json!({ "deep": ["private words", 1, null, { "x": 2.5 }] });
    let home = Home::new(&json!({ "fromTheFuture": future, "port": 0, "other": [true] }))?;
    let mut sidecar = Sidecar::spawn(home.command(&["--install-hooks"]).stderr(Stdio::piped()))?;
    let mut stderr = sidecar.child.stderr.take().ok_or("no stderr")?;
    let log = std::thread::spawn(move || {
        let mut log = String::new();
        stderr.read_to_string(&mut log).map(|_| log)
    });
    for (line, body) in [
        ("POST /api/hooks", r#"{"installed":false}"#),
        ("POST /api/hooks", r#"{"installed":true}"#),
        (
            "POST /api/change",
            r#"{"settings":{"showFile":true},"hide":"app"}"#,
        ),
        ("POST /api/change", r#"{"unhide":"app"}"#),
        ("POST /api/shutdown", ""),
    ] {
        assert_eq!(sidecar.ask(line, body)?.0, "200", "{line} {body}");
        let ours = home.ours()?;
        assert_eq!(
            (&ours["fromTheFuture"], &ours["other"]),
            (&future, &json!([true])),
            "{line} {body}"
        );
    }
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    assert_eq!(home.ours()?["showFile"], json!(true));

    let log = log.join().map_err(|_| "the log was not read")??;
    for name in ["fromTheFuture", "other"] {
        let warnings: Vec<&str> = log
            .lines()
            .filter(|line| line.contains(&format!("\"{name}\"")))
            .collect();
        assert!(
            warnings.len() == 1 && warnings[0].contains("WARN"),
            "{name}: {log}"
        );
    }
    assert!(
        !log.contains("private words") && !log.contains("deep"),
        "{log}"
    );
    Ok(())
}

/// A misspelt privacy setting would publish what the user wants to hide.
#[test]
fn a_misspelt_privacy_setting_stops_the_start_and_is_named() -> Outcome {
    let ours = json!({ "port": 0, "stelth": ["private words"] });
    let home = Home::new(&ours)?;
    // Its stdin stays open: a parent that has gone is a reason to end without a complaint.
    let mut child = home
        .command(&["--install-hooks"])
        .stderr(Stdio::piped())
        .spawn()?;
    assert_eq!(wait(&mut child)?.code(), Some(1));
    let (mut said, mut log) = (String::new(), String::new());
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    stdout.ok_or("no stdout")?.read_to_string(&mut said)?;
    stderr.ok_or("no stderr")?.read_to_string(&mut log)?;
    assert_eq!(said, "");
    assert!(
        log.contains("\"stelth\"") && log.contains("\"stealth\"") && !log.contains("private words"),
        "{log}"
    );
    assert_eq!((home.claude()?.as_str(), home.ours()?), (CLAUDE, ours));
    Ok(())
}

/// A parent that crashes takes the reader of the log with it.
#[test]
fn a_log_nobody_reads_is_no_reason_to_leave_the_hooks() -> Outcome {
    for asked in [true, false] {
        let home = Home::new(&json!({ "port": 0, "manageHooks": true }))?;
        let mut sidecar = Sidecar::spawn(home.command(&[]).stderr(Stdio::piped()))?;
        assert_ne!(home.claude()?, CLAUDE);
        drop(sidecar.child.stderr.take());
        if asked {
            assert_eq!(sidecar.ask("POST /api/shutdown", "")?.0, "200");
        } else {
            drop(sidecar.child.stdin.take());
        }
        assert!(sidecar.ended()?.success(), "asked: {asked}");
        assert_eq!(home.claude()?, CLAUDE, "asked: {asked}");
    }
    Ok(())
}

#[test]
fn it_does_not_wait_for_claude_code_when_its_parent_is_gone() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    // Answers once there is a file called `go`, or after half a minute.
    fs::write(
        home.path("claude.cmd"),
        "@echo off\r\necho asked> \"%~dp0asked\"\r\nfor /l %%i in (1,1,30) do if not exist \"%~dp0go\" ping -n 2 127.0.0.1 >nul\r\n",
    )?;
    let mut command = home.command(&["--install-hooks"]);
    let path = command
        .get_envs()
        .find(|(name, _)| *name == "PATH")
        .and_then(|(_, value)| value)
        .ok_or("no PATH")?
        .to_owned();
    let path = std::env::join_paths([home.0.path(), path.as_ref()])?;
    let mut child = command.env("PATH", path).spawn()?;
    let begin = Instant::now();
    while !home.path("asked").exists() && begin.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(home.path("asked").exists());
    drop(child.stdin.take());
    let ended = wait(&mut child);
    fs::write(home.path("go"), "")?;
    assert!(ended?.success());
    assert_eq!(home.claude()?, CLAUDE);
    assert_eq!(home.ours()?, json!({ "port": 0 }), "nothing was agreed to");
    Ok(())
}

/// The variable is meant for the program that started us.
#[test]
fn a_failed_start_says_why_whatever_rust_log_says() -> Outcome {
    let home = Home::new(&json!({ "port": 0, "manageHooks": true }))?;
    fs::write(home.path("claude/settings.json"), "{ // mine\n}")?;
    let done = home
        .command(&[])
        .env("RUST_LOG", "somebody_else=debug")
        .stderr(Stdio::piped())
        .output()?;
    assert_eq!(done.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&done.stderr).contains("ERROR"));
    Ok(())
}

#[test]
fn without_consent_the_hooks_wait_for_the_word() -> Outcome {
    let home = Home::new(&json!({ "port": 0, "stealth": ["secret"] }))?;
    let mut sidecar = Sidecar::start(&home, &[])?;
    assert_eq!(home.claude()?, CLAUDE);
    assert_eq!(
        sidecar.ask("GET /api/state", "")?.1["hooksInstalled"],
        json!(false)
    );

    assert_eq!(
        sidecar.ask("POST /api/hooks", r#"{"installed":true}"#)?.0,
        "200"
    );
    assert!(home.claude()?.contains("/clawdstage/hook"));
    assert_eq!(
        sidecar.ask("GET /api/state", "")?.1["hooksInstalled"],
        json!(true)
    );
    // Uninstalling takes the consent back too, and nothing else.
    assert_eq!(
        sidecar.ask("POST /api/hooks", r#"{"installed":false}"#)?.0,
        "200"
    );
    assert_eq!(home.claude()?, CLAUDE);
    assert_eq!(
        (&home.ours()?["manageHooks"], &home.ours()?["stealth"]),
        (&json!(false), &json!(["secret"]))
    );

    // Added while it runs, they leave with it as well.
    assert_eq!(
        sidecar.ask("POST /api/hooks", r#"{"installed":true}"#)?.0,
        "200"
    );
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

#[test]
fn a_start_that_fails_says_nothing_and_touches_nothing() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    fs::write(home.path("claude/settings.json"), "{ // mine\n}")?;
    for args in [&["--install-hooks"][..], &["--what"]] {
        let mut child = home.command(args).spawn()?;
        let status = wait(&mut child)?;
        assert_eq!(status.code(), Some(1), "{args:?}");
        let mut said = String::new();
        child
            .stdout
            .take()
            .ok_or("no stdout")?
            .read_to_string(&mut said)?;
        assert_eq!(said, "", "{args:?}");
        assert_eq!(home.claude()?, "{ // mine\n}");
    }
    Ok(())
}

impl Home {
    /// An open Claude Code, as far as ClawdStage can tell: its process is this test.
    fn open(&self, project: &str) -> Outcome {
        let said = json!({
            "sessionId": project, "cwd": format!(r"C:\made-up\{project}"), "status": "idle", "entrypoint": "cli",
        });
        fs::create_dir_all(self.path("claude/sessions"))?;
        let file = format!("claude/sessions/{}.json", std::process::id());
        Ok(fs::write(self.path(&file), said.to_string())?)
    }
}

impl Sidecar {
    /// The names of the projects it knows, once they are the expected ones or `patience` has run out.
    fn projects(
        &self,
        expected: &[&str],
        patience: Duration,
    ) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let begin = Instant::now();
        loop {
            let state = self.ask("GET /api/state", "")?.1;
            let projects: Vec<String> = state["projects"]
                .as_array()
                .ok_or("no projects")?
                .iter()
                .filter_map(|project| project["name"].as_str().map(str::to_owned))
                .collect();
            if projects == expected || begin.elapsed() > patience {
                return Ok(projects);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn set_hooks(&self, on: bool) -> Result<String, Box<dyn std::error::Error>> {
        let body = json!({ "installed": on }).to_string();
        Ok(self.ask("POST /api/hooks", &body)?.0)
    }

    /// Any change of the settings makes it look around, if it looks at all.
    fn nudge(&self, seconds: u32) -> Outcome {
        let body = json!({ "settings": { "reportSeconds": seconds } }).to_string();
        assert_eq!(self.ask("POST /api/change", &body)?.0, "200");
        Ok(())
    }
}

const SOON: Duration = Duration::from_secs(20);
const A_WHILE: Duration = Duration::from_millis(1_500);

/// Paused before there is a session: a card would go to the Discord of whoever runs this test. The list of
/// projects shows whether anybody looks.
#[test]
fn without_consent_open_sessions_stay_unknown() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    let mut sidecar = Sidecar::start(&home, &[])?;
    assert_eq!(
        sidecar.ask("POST /api/change", r#"{"paused":true}"#)?.0,
        "200"
    );
    let nobody = |seconds| -> Outcome {
        sidecar.nudge(seconds)?;
        std::thread::sleep(A_WHILE);
        assert_eq!(sidecar.projects(&[], Duration::ZERO)?, [""; 0]);
        Ok(())
    };
    home.open("first")?;
    nobody(30)?;

    assert_eq!(sidecar.set_hooks(true)?, "200");
    assert_eq!(sidecar.projects(&["first"], SOON)?, ["first"]);

    assert_eq!(sidecar.set_hooks(false)?, "200");
    assert_eq!(sidecar.projects(&[], A_WHILE)?, [""; 0]);
    home.open("second")?;
    nobody(40)?;

    assert_eq!(sidecar.set_hooks(true)?, "200");
    assert_eq!(sidecar.projects(&["second"], SOON)?, ["second"]);
    assert_eq!(sidecar.ask("GET /api/state", "")?.1["live"], Value::Null);
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

/// The user's word counts, even while Claude Code's settings cannot be changed.
#[test]
fn consent_is_taken_back_even_if_the_hooks_cannot_be_removed() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    let mut sidecar = Sidecar::start(&home, &["--install-hooks"])?;
    assert_eq!(
        sidecar.ask("POST /api/change", r#"{"paused":true}"#)?.0,
        "200"
    );
    home.open("app")?;
    sidecar.nudge(30)?;
    assert_eq!(sidecar.projects(&["app"], SOON)?, ["app"]);

    let with_hooks = home.claude()?;
    fs::write(home.path("claude/settings.json"), "{ // mine\n}")?;
    assert_eq!(sidecar.set_hooks(false)?, "400");
    assert_eq!(home.ours()?["manageHooks"], json!(false));
    assert_eq!(sidecar.projects(&[], A_WHILE)?, [""; 0]);
    assert_eq!(
        sidecar.ask("GET /api/state", "")?.1["hooksInstalled"],
        json!(true),
        "they are still there"
    );

    // The end tries again.
    fs::write(home.path("claude/settings.json"), with_hooks)?;
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

/// The same rule in a terminal. `--dry-run` only logs its cards.
#[test]
fn in_a_terminal_a_card_needs_the_consent_too() -> Outcome {
    for agreed in [true, false] {
        let home = Home::new(&json!({ "port": 0, "manageHooks": agreed }))?;
        home.open("app")?;
        let log = home.path("log");
        let mut command = home.command(&[]);
        let environment: Vec<_> = command
            .get_envs()
            .map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned)))
            .collect();
        command = Command::new(env!("CARGO_BIN_EXE_clawdstage-cli"));
        for (name, value) in environment {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        let mut child = command
            .args(["run", "--dry-run"])
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log)?)
            .spawn()?;
        // Said before it looks for sessions.
        let spawned = Instant::now();
        while !fs::read_to_string(&log)?.contains("hooks") && spawned.elapsed() < SOON {
            std::thread::sleep(Duration::from_millis(50));
        }
        let begin = Instant::now();
        let patience = if agreed { SOON } else { A_WHILE };
        let mut shown = false;
        while !shown && begin.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(50));
            shown = fs::read_to_string(&log)?.contains("| app");
        }
        child.kill()?;
        child.wait()?;
        let said = fs::read_to_string(&log)?;
        assert!(said.contains("hooks"), "it has started: {said}");
        assert_eq!(shown, agreed, "{said}");
    }
    Ok(())
}

/// Nor does it matter that the word cannot be written down.
#[test]
fn consent_is_taken_back_even_if_that_cannot_be_saved() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    let mut sidecar = Sidecar::start(&home, &["--install-hooks"])?;
    assert_eq!(
        sidecar.ask("POST /api/change", r#"{"paused":true}"#)?.0,
        "200"
    );
    home.open("app")?;
    sidecar.nudge(30)?;
    assert_eq!(sidecar.projects(&["app"], SOON)?, ["app"]);

    let settings = home.path("roaming/ClawdStage/settings.json");
    let agreed = fs::read(&settings)?;
    fs::write(&settings, "{ // mine\n}")?;
    assert_eq!(sidecar.set_hooks(false)?, "400");
    assert_eq!(home.claude()?, CLAUDE, "the hooks are gone");
    assert_eq!(sidecar.projects(&[], A_WHILE)?, [""; 0]);

    // The file can be read again and still knows nothing of it. The next change tells it.
    fs::write(&settings, agreed)?;
    sidecar.nudge(40)?;
    std::thread::sleep(A_WHILE);
    assert_eq!(sidecar.projects(&[], Duration::ZERO)?, [""; 0]);
    assert_eq!(home.ours()?["manageHooks"], json!(false));

    assert_eq!(sidecar.set_hooks(true)?, "200");
    assert_eq!(sidecar.projects(&["app"], SOON)?, ["app"]);
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, CLAUDE);
    Ok(())
}

/// Left by one that was killed after the consent was taken back.
#[test]
fn hooks_that_were_left_behind_go_without_consent_too() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    let mut killed = Sidecar::start(&home, &["--install-hooks"])?;
    killed.child.kill()?;
    killed.child.wait()?;
    assert!(home.claude()?.contains("/clawdstage/hook"));
    fs::write(
        home.path("roaming/ClawdStage/settings.json"),
        json!({ "port": 0, "manageHooks": false }).to_string(),
    )?;
    let mut sidecar = Sidecar::start(&home, &[])?;
    assert_eq!(home.claude()?, CLAUDE);
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());

    // It is a favour, and no reason not to start.
    fs::write(home.path("claude/settings.json"), "{ // mine\n}")?;
    let mut sidecar = Sidecar::start(&home, &[])?;
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    assert_eq!(home.claude()?, "{ // mine\n}");
    Ok(())
}

/// Claude Code takes its time to tell its version, and the user has changed their mind.
#[test]
fn the_last_word_about_the_consent_counts() -> Outcome {
    let home = Home::new(&json!({ "port": 0 }))?;
    fs::write(
        home.path("claude.cmd"),
        "@echo off\r\necho asked> \"%~dp0asked\"\r\nfor /l %%i in (1,1,30) do if not exist \"%~dp0go\" ping -n 2 127.0.0.1 >nul\r\n",
    )?;
    let mut command = home.command(&[]);
    let path = command
        .get_envs()
        .find(|(name, _)| *name == "PATH")
        .and_then(|(_, value)| value)
        .ok_or("no PATH")?
        .to_owned();
    let path = std::env::join_paths([home.0.path(), path.as_ref()])?;
    let mut sidecar = Sidecar::spawn(command.env("PATH", path))?;
    let first = std::thread::scope(|scope| -> Result<String, Box<dyn std::error::Error>> {
        let first = scope.spawn(|| sidecar.set_hooks(true).map_err(|error| error.to_string()));
        let begin = Instant::now();
        while !home.path("asked").exists() && begin.elapsed() < SOON {
            std::thread::sleep(Duration::from_millis(20));
        }
        let second = sidecar.set_hooks(false);
        fs::write(home.path("go"), "")?;
        assert_eq!(second?, "200");
        Ok(first.join().map_err(|_| "the first request")??)
    })?;
    assert_eq!(first, "400");
    assert_eq!(home.claude()?, CLAUDE);
    assert_eq!(home.ours()?["manageHooks"], json!(false));
    drop(sidecar.child.stdin.take());
    assert!(sidecar.ended()?.success());
    Ok(())
}
