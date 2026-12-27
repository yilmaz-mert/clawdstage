//! The control API, and on top of it the settings page: a small web page for the user's own browser.
//!
//! It has an address of its own, apart from the one agents report to, on a port that changes every time.
//! The key to it stands behind the `#` of the address, which browsers keep to themselves; without it
//! nothing can be read or changed. Vanta Deck uses the same API; docs/managed-api.md is the contract.

use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Response, StatusCode, header},
    middleware::{self, Next},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::watch;

use crate::{
    AppError, AppResult, engine,
    event::Millis,
    paths,
    presence::{Card, Delivery, Show, compose, filter},
    repository::{Found, Lookup, Wanted},
    server::{new_token, same_secret},
    settings::{Settings, Store},
    sources::claude::install::Obstacle,
    state::{Scene, Skin},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const MAX_BODY: usize = 64 * 1024;

/// Only our own files, and the pictures from where Discord gets them too.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
    img-src https://cdn.jsdelivr.net; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Everything the page says, in every language it speaks.
const TEXTS: &str = include_str!("page/texts.json");

/// A made-up project for the example.
const EXAMPLE: &str = r"C:\Projects\my-project";
const EXAMPLE_PAGE: &str = "https://github.com/example/my-project";
const EXAMPLE_AGE: Millis = 754_000;

/// The place on this PC, before anybody serves it.
pub struct Page {
    listener: TcpListener,
    port: u16,
    key: String,
}

/// "Start with Windows" is not the core's business.
pub struct Autostart {
    pub is_on: fn() -> bool,
    pub set: fn(bool) -> AppResult<()>,
}

/// Our hooks in Claude Code's settings.
pub struct Hooks {
    pub in_place: Box<dyn Fn() -> bool + Send + Sync>,
    /// Puts them in and notes the user's consent, or takes both back. May take a while.
    pub set: Box<dyn Fn(bool) -> AppResult<()> + Send + Sync>,
}

/// What the page shows and changes.
pub struct Wires {
    pub store: Arc<Store>,
    pub paused: watch::Sender<bool>,
    /// `None` if another program decides when this one starts.
    pub autostart: Option<Autostart>,
    pub hooks: Hooks,
    /// Set to end the program.
    pub stop: watch::Sender<bool>,
    pub live: watch::Receiver<Option<Card>>,
    pub delivery: watch::Receiver<Delivery>,
    pub projects: watch::Receiver<Vec<String>>,
    /// The project whose public page is wanted for the card, and what was found out last.
    pub wanted: watch::Receiver<Option<Wanted>>,
    pub found: watch::Receiver<Option<Found>>,
    /// Why Claude Code will not call us.
    pub problems: Box<dyn Fn() -> Vec<Obstacle> + Send + Sync>,
}

struct Desk {
    host: String,
    key: String,
    opened: Millis,
    /// With the last turn it was asked for.
    example: Mutex<(Show, u32)>,
    wires: Wires,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Change {
    #[serde(default)]
    settings: Map<String, Value>,
    /// A Stealth entry to add, and one to take away.
    hide: Option<String>,
    unhide: Option<String>,
    paused: Option<bool>,
    autostart: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HookChange {
    installed: bool,
}

impl Page {
    pub fn open() -> AppResult<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            port: listener.local_addr()?.port(),
            listener,
            key: new_token()?,
        })
    }

    /// For the user's browser only: it contains the key.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/#{}", self.port, self.key)
    }

    /// The line a program that started us reads to find its way here.
    pub fn greeting(&self, hook_port: u16) -> String {
        json!({
            "apiPort": self.port,
            "apiToken": self.key,
            "hookPort": hook_port,
            "version": VERSION,
        })
        .to_string()
    }

    /// Runs until the task is dropped.
    pub async fn serve(self, wires: Wires, example: Show) -> AppResult<()> {
        let desk: &'static Desk = Box::leak(Box::new(Desk {
            host: format!("127.0.0.1:{}", self.port),
            key: self.key,
            opened: engine::now(),
            example: Mutex::new((example, 0)),
            wires,
        }));
        let router = Router::new()
            .route("/api/state", get(state))
            .route("/api/state/{skin}/{turn}", get(state_with_example))
            .route("/api/change", post(change))
            .route("/api/hooks", post(hooks))
            .route("/api/shutdown", post(shutdown))
            // Inside the guard, which also seals this answer.
            .route_layer(middleware::from_fn_with_state(desk, lock))
            .route(
                "/",
                get(|| file("text/html; charset=utf-8", include_str!("page/index.html"))),
            )
            .route(
                "/style.css",
                get(|| file("text/css; charset=utf-8", include_str!("page/style.css"))),
            )
            .route("/texts.json", get(|| file("application/json", TEXTS)))
            .route(
                "/app.js",
                get(|| {
                    file(
                        "text/javascript; charset=utf-8",
                        include_str!("page/app.js"),
                    )
                }),
            )
            .layer(DefaultBodyLimit::max(MAX_BODY))
            .layer(middleware::from_fn_with_state(desk, guard))
            .with_state(desk);
        let listener = tokio::net::TcpListener::from_std(self.listener)?;
        Ok(axum::serve(listener, router).await?)
    }
}

/// Another page in the same browser can send requests here: a foreign `Host` is DNS rebinding, a foreign
/// `Origin` is that page.
async fn guard(State(desk): State<&'static Desk>, request: Request, next: Next) -> Response<Body> {
    let mut response = if is_ours(desk, request.headers()) {
        next.run(request).await
    } else {
        answer(StatusCode::FORBIDDEN, &Value::Null)
    };
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

fn is_ours(desk: &Desk, headers: &HeaderMap) -> bool {
    let origin = format!("http://{}", desk.host);
    headers
        .get(header::HOST)
        .is_some_and(|host| host.as_bytes() == desk.host.as_bytes())
        && headers
            .get(header::ORIGIN)
            .is_none_or(|given| given.as_bytes() == origin.as_bytes())
}

async fn file(
    kind: &'static str,
    text: &'static str,
) -> ([(HeaderName, &'static str); 1], &'static str) {
    ([(header::CONTENT_TYPE, kind)], text)
}

fn answer(status: StatusCode, body: &Value) -> Response<Body> {
    let mut response = Response::new(Body::from(body.to_string()));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

/// Everything but the page's own files needs the key.
async fn lock(State(desk): State<&'static Desk>, request: Request, next: Next) -> Response<Body> {
    let has_key = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.as_bytes().strip_prefix(b"Bearer "))
        .is_some_and(|key| same_secret(key, desk.key.as_bytes()));
    if has_key {
        next.run(request).await
    } else {
        answer(StatusCode::UNAUTHORIZED, &Value::Null)
    }
}

async fn state(State(desk): State<&'static Desk>) -> Response<Body> {
    answer(StatusCode::OK, &Value::Object(describe(desk)))
}

/// `skin` and `turn` choose the example: a new turn is a new picture.
async fn state_with_example(
    State(desk): State<&'static Desk>,
    Path((skin, turn)): Path<(String, u32)>,
) -> Response<Body> {
    let Some(skin) = Skin::ALL.into_iter().find(|known| known.key() == skin) else {
        return answer(StatusCode::NOT_FOUND, &Value::Null);
    };
    let settings = desk.wires.store.now();
    match example(desk, &settings, skin, turn) {
        Ok(card) => {
            let mut state = describe(desk);
            state.insert("example".to_owned(), json!(card.map(|card| card.activity)));
            answer(StatusCode::OK, &Value::Object(state))
        }
        Err(error) => answer(StatusCode::INTERNAL_SERVER_ERROR, &complaint(&error)),
    }
}

fn describe(desk: &Desk) -> Map<String, Value> {
    let wires = &desk.wires;
    let settings = wires.store.now();
    let live = wires
        .live
        .borrow()
        .as_ref()
        .map(|card| card.activity.clone());
    let lookup = Lookup::of(
        wires.wanted.borrow().as_ref(),
        wires.found.borrow().as_ref(),
    );
    let projects: Vec<Value> = wires
        .projects
        .borrow()
        .iter()
        .map(|path| {
            let name = paths::parts(path)
                .last()
                .copied()
                .unwrap_or_default()
                .to_owned();
            json!({ "path": path, "name": name, "hidden": settings.is_stealth(path) })
        })
        .collect();
    [
        ("version", json!(VERSION)),
        ("settings", json!(settings)),
        ("paused", json!(*wires.paused.borrow())),
        (
            "autostart",
            json!(wires.autostart.as_ref().map(|start| (start.is_on)())),
        ),
        ("hooksInstalled", json!((wires.hooks.in_place)())),
        ("delivery", json!(*wires.delivery.borrow())),
        ("live", json!(live)),
        ("projects", json!(projects)),
        ("projectPage", json!(lookup)),
        ("problems", json!((wires.problems)())),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

/// Goes the same way as a real card, so it shows what Discord would get. The Stealth list is left out:
/// hiding a project called like ours is no reason to show nothing here.
fn example(desk: &Desk, settings: &Settings, skin: Skin, turn: u32) -> AppResult<Option<Card>> {
    let settings = Settings {
        stealth: Vec::new(),
        ..settings.clone()
    };
    let scene = Scene {
        skin,
        home: Some(EXAMPLE.to_owned()),
        cwd: Some(EXAMPLE.to_owned()),
        file: Some(format!(r"{EXAMPLE}\src\cards\deck.rs")),
        agents: if skin == Skin::Swarm { 3 } else { 1 },
        started_at: desk.opened.saturating_sub(EXAMPLE_AGE),
        repository: Some(EXAMPLE_PAGE.to_owned()),
    };
    let Some(view) = filter(&scene, &settings, None) else {
        return Ok(None);
    };
    let mut example = desk
        .example
        .lock()
        .map_err(|_| std::io::Error::other("the example is broken"))?;
    let (show, last) = &mut *example;
    if turn > *last {
        *last = turn;
        show.renew();
    }
    compose(view, &settings, show, engine::now()).map(Some)
}

async fn change(State(desk): State<&'static Desk>, body: Bytes) -> Response<Body> {
    done(apply(&desk.wires, &body), "a change of the settings")
}

/// Asks Claude Code for its version first, which can take seconds: not on the thread that answers hooks.
async fn hooks(State(desk): State<&'static Desk>, body: Bytes) -> Response<Body> {
    let result = tokio::task::spawn_blocking(move || {
        let change: HookChange = serde_json::from_slice(&body)?;
        (desk.wires.hooks.set)(change.installed)
    })
    .await
    .unwrap_or_else(|error| Err(std::io::Error::other(error).into()));
    done(result, "a change of the hooks")
}

async fn shutdown(State(desk): State<&'static Desk>) -> Response<Body> {
    tracing::info!("asked to end");
    desk.wires.stop.send_replace(true);
    answer(StatusCode::OK, &json!({}))
}

fn done(result: AppResult<()>, what: &str) -> Response<Body> {
    match result {
        Ok(()) => answer(StatusCode::OK, &json!({})),
        Err(error) => {
            // Not why: the reason can quote the project the user wants to hide.
            tracing::warn!("{what} was not made");
            answer(StatusCode::BAD_REQUEST, &complaint(&error))
        }
    }
}

/// The code is for whoever speaks another language.
fn complaint(error: &AppError) -> Value {
    let code = match error {
        AppError::NothingToHide(_) => Some("nothingToHide"),
        AppError::BadApplicationId(_) => Some("badApplicationId"),
        AppError::BadButton => Some("badButton"),
        _ => None,
    };
    json!({ "error": error.to_string(), "code": code })
}

fn apply(wires: &Wires, body: &[u8]) -> AppResult<()> {
    let change: Change = serde_json::from_slice(body)?;
    let autostart = match (change.autostart, &wires.autostart) {
        (Some(_), None) => {
            return Err(AppError::InvalidInput(
                "another program decides when this one starts".to_owned(),
            ));
        }
        (Some(on), Some(autostart)) => Some((autostart, on)),
        (None, _) => None,
    };
    if !change.settings.is_empty() || change.hide.is_some() || change.unhide.is_some() {
        wires.store.change(|settings| {
            *settings = settings.with(change.settings)?;
            if let Some(entry) = change.unhide {
                settings.unhide(&entry);
            }
            if let Some(entry) = change.hide {
                settings.hide(&entry)?;
            }
            Ok(())
        })?;
    }
    if let Some(paused) = change.paused {
        wires.paused.send_replace(paused);
    }
    if let Some((autostart, on)) = autostart {
        (autostart.set)(on)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };

    use super::*;
    use crate::repository::Answer;
    use crate::verbs::CustomVerbs;

    struct Visitor {
        host: String,
        key: String,
        settings: watch::Receiver<Settings>,
        paused: watch::Receiver<bool>,
        hooks: watch::Receiver<bool>,
        stopped: watch::Receiver<bool>,
        wanted: watch::Sender<Option<Wanted>>,
        found: watch::Sender<Option<Found>>,
        folder: tempfile::TempDir,
    }

    impl Visitor {
        fn start() -> AppResult<Self> {
            Self::start_with(Some(Autostart {
                is_on: || true,
                set: |_| Err(AppError::DiscordTimeout),
            }))
        }

        fn start_with(autostart: Option<Autostart>) -> AppResult<Self> {
            let folder = tempfile::tempdir()?;
            let page = Page::open()?;
            let store = Store::new(
                folder.path().join("settings.json"),
                Settings {
                    manage_hooks: true,
                    ..Settings::default()
                },
            );
            let hooks = watch::Sender::new(false);
            let stop = watch::Sender::new(false);
            let paused = watch::Sender::new(false);
            let visitor = Self {
                host: format!("127.0.0.1:{}", page.port),
                key: page.key.clone(),
                settings: store.subscribe(),
                hooks: hooks.subscribe(),
                stopped: stop.subscribe(),
                paused: paused.subscribe(),
                wanted: watch::Sender::new(None),
                found: watch::Sender::new(None),
                folder,
            };
            let wires = Wires {
                store: Arc::new(store),
                paused,
                autostart,
                hooks: Hooks {
                    in_place: Box::new({
                        let hooks = hooks.subscribe();
                        move || *hooks.borrow()
                    }),
                    set: Box::new(move |on| {
                        hooks.send_replace(on);
                        Ok(())
                    }),
                },
                stop,
                live: watch::channel(None).1,
                delivery: watch::channel(Delivery::Offline).1,
                projects: watch::channel(vec![r"E:\Work\App".to_owned()]).1,
                wanted: visitor.wanted.subscribe(),
                found: visitor.found.subscribe(),
                problems: Box::new(|| vec![Obstacle::AllHooksOff]),
            };
            tokio::spawn(page.serve(wires, Show::new(CustomVerbs::None, 1)));
            Ok(visitor)
        }

        async fn send(&self, line: &str, headers: &str, body: &str) -> AppResult<(String, String)> {
            let mut stream = TcpStream::connect(&self.host).await?;
            let length = body.len();
            let request = format!(
                "{line} HTTP/1.1\r\nConnection: close\r\n{headers}\r\nContent-Length: {length}\r\n\r\n{body}"
            );
            stream.write_all(request.as_bytes()).await?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await?;
            let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
            Ok((head.to_owned(), body.to_owned()))
        }

        async fn good(&self, line: &str, body: &str) -> AppResult<(String, Value)> {
            let headers = format!(
                "Host: {0}\r\nOrigin: http://{0}\r\nAuthorization: Bearer {1}",
                self.host, self.key
            );
            let (head, body) = self.send(line, &headers, body).await?;
            let status = head.split(' ').nth(1).unwrap_or_default().to_owned();
            Ok((status, serde_json::from_str(&body)?))
        }
    }

    #[tokio::test]
    async fn strangers_see_and_change_nothing() -> AppResult<()> {
        let visitor = Visitor::start()?;
        let (host, key) = (&visitor.host, &visitor.key);
        let change = r#"{"paused":true}"#;
        for (headers, status) in [
            (format!("Host: {host}"), "401"),
            (
                format!("Host: {host}\r\nAuthorization: Bearer {key}x"),
                "401",
            ),
            (
                format!("Host: evil.example\r\nAuthorization: Bearer {key}"),
                "403",
            ),
            (
                format!(
                    "Host: {host}\r\nOrigin: http://evil.example\r\nAuthorization: Bearer {key}"
                ),
                "403",
            ),
            (
                format!("Host: {host}\r\nOrigin: null\r\nAuthorization: Bearer {key}"),
                "403",
            ),
        ] {
            for line in [
                "GET /api/state",
                "GET /api/state/coding/0",
                "POST /api/change",
                "POST /api/hooks",
                "POST /api/shutdown",
            ] {
                let (head, _) = visitor.send(line, &headers, change).await?;
                assert!(
                    head.starts_with(&format!("HTTP/1.1 {status} ")),
                    "{line} {headers}: {head}"
                );
            }
        }
        assert!(!*visitor.paused.borrow());
        assert!(!*visitor.hooks.borrow());
        assert!(!*visitor.stopped.borrow());
        // The page itself holds no secret, and says so little about itself that it needs none.
        let (head, body) = visitor.send("GET /", &format!("Host: {host}"), "").await?;
        assert!(
            head.starts_with("HTTP/1.1 200 ")
                && head.contains("content-security-policy: default-src 'none'")
        );
        assert!(!body.contains(key.as_str()));
        Ok(())
    }

    #[tokio::test]
    async fn a_change_is_kept_and_takes_effect() -> AppResult<()> {
        let visitor = Visitor::start()?;
        let example = async |turn: u32| -> AppResult<Value> {
            let (_, state) = visitor
                .good(&format!("GET /api/state/swarm/{turn}"), "")
                .await?;
            Ok(state["example"].clone())
        };
        let first = example(0).await?;
        assert_eq!(first["state"], json!("my-project · 3 agents"));
        assert_eq!(example(0).await?, first);
        assert_ne!(example(1).await?["assets"], first["assets"]);

        let change = r#"{"settings":{"showFile":true},"hide":" app ","paused":true}"#;
        assert_eq!(visitor.good("POST /api/change", change).await?.0, "200");
        assert_eq!(
            example(1).await?["state"],
            json!("my-project · deck.rs · 3 agents")
        );
        let saved = Settings::load(&visitor.folder.path().join("settings.json"))?;
        assert!(saved.show_file && saved.manage_hooks);
        assert_eq!(*visitor.settings.borrow(), saved);
        assert!(*visitor.paused.borrow());
        let (_, state) = visitor.good("GET /api/state/coding/0", "").await?;
        assert_eq!(
            state["projects"],
            json!([{ "path": r"E:\Work\App", "name": "App", "hidden": true }])
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_bad_change_is_explained_and_changes_nothing() -> AppResult<()> {
        let visitor = Visitor::start()?;
        for bad in [
            "",
            "{",
            r#"{"hide":"*"}"#,
            r#"{"settings":{"stealth":[]}}"#,
            r#"{"settings":{"port":1}}"#,
            r#"{"other":1}"#,
            r#"{"autostart":true}"#,
        ] {
            let (status, answer) = visitor.good("POST /api/change", bad).await?;
            assert_eq!(status, "400", "{bad}");
            assert!(
                answer["error"]
                    .as_str()
                    .is_some_and(|error| !error.is_empty()),
                "{bad}"
            );
        }
        // A file broken by hand is left for the user to mend.
        let file = visitor.folder.path().join("settings.json");
        std::fs::write(&file, "{ broken")?;
        assert_eq!(
            visitor
                .good("POST /api/change", r#"{"settings":{"showFile":true}}"#)
                .await?
                .0,
            "400"
        );
        assert_eq!(std::fs::read_to_string(&file)?, "{ broken");
        assert!(!visitor.settings.borrow().show_file);
        Ok(())
    }

    #[tokio::test]
    async fn a_setting_from_a_later_version_is_kept_but_not_shown_or_changed() -> AppResult<()> {
        let visitor = Visitor::start()?;
        let file = visitor.folder.path().join("settings.json");
        let text = r#"{"fromTheFuture":{"deep":["kept"]},"showFile":false}"#;
        std::fs::write(&file, text)?;
        for bad in [
            r#"{"settings":{"fromTheFuture":2}}"#,
            r#"{"settings":{"showFile":true,"fromTheFuture":null}}"#,
            r#"{"settings":{"unheardOf":1}}"#,
        ] {
            assert_eq!(visitor.good("POST /api/change", bad).await?.0, "400");
            assert_eq!(std::fs::read_to_string(&file)?, text, "{bad}");
        }

        let change = r#"{"settings":{"showFile":true},"hide":"app"}"#;
        assert_eq!(visitor.good("POST /api/change", change).await?.0, "200");
        let saved: Value = serde_json::from_slice(&std::fs::read(&file)?)?;
        assert_eq!(saved["fromTheFuture"], json!({ "deep": ["kept"] }));
        assert_eq!(saved["showFile"], json!(true));
        // The running program knows it now, and it stays closed to the API all the same.
        let bad = r#"{"settings":{"fromTheFuture":2}}"#;
        assert_eq!(visitor.good("POST /api/change", bad).await?.0, "400");
        for line in ["GET /api/state", "GET /api/state/coding/0"] {
            let (status, state) = visitor.good(line, "").await?;
            assert_eq!(status, "200");
            assert_eq!(state["settings"]["showFile"], json!(true));
            let state = state.to_string();
            assert!(
                !state.contains("fromTheFuture") && !state.contains("kept"),
                "{state}"
            );
        }
        Ok(())
    }

    /// So that the page can say why there is no button.
    #[tokio::test]
    async fn what_became_of_the_question_for_the_project_is_told() -> AppResult<()> {
        let visitor = Visitor::start()?;
        let told = async || {
            let (_, state) = visitor.good("GET /api/state", "").await?;
            AppResult::Ok(state["projectPage"].clone())
        };
        let wanted = |home: &str| Wanted {
            home: home.to_owned(),
            stealth: Vec::new(),
        };
        assert_eq!(told().await?, json!(null));
        visitor.wanted.send_replace(Some(wanted(r"E:\a")));
        assert_eq!(told().await?, json!("asking"));
        let url = "https://github.com/me/a".to_owned();
        for (answer, expected) in [
            (Answer::Public(url), "public"),
            (Answer::None, "none"),
            (Answer::Unknown, "unknown"),
        ] {
            let wanted = wanted(r"E:\a");
            visitor.found.send_replace(Some(Found { wanted, answer }));
            assert_eq!(told().await?, json!(expected));
        }
        // The answer for another project says nothing about this one.
        visitor.wanted.send_replace(Some(wanted(r"E:\b")));
        assert_eq!(told().await?, json!("asking"));
        visitor.wanted.send_replace(None);
        assert_eq!(told().await?, json!(null));
        Ok(())
    }

    #[tokio::test]
    async fn another_program_gets_the_state_without_the_example() -> AppResult<()> {
        let visitor = Visitor::start_with(None)?;
        let (status, state) = visitor.good("GET /api/state", "").await?;
        assert_eq!(status, "200");
        let expected = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "settings": {
                "showProject": true, "showFolder": false, "showFile": false, "showAgents": true,
                "showVerb": true, "showTimer": true, "activityType": "playing", "reportSeconds": 20,
                "stealth": [], "port": 47650, "manageHooks": true
            },
            "paused": false,
            "autostart": null,
            "hooksInstalled": false,
            "delivery": "offline",
            "live": null,
            "projects": [{ "path": r"E:\Work\App", "name": "App", "hidden": false }],
            "projectPage": null,
            "problems": ["allHooksOff"],
        });
        assert_eq!(state, expected);
        // What this one has no say in is refused before anything else in the same request is done.
        let (status, _) = visitor
            .good("POST /api/change", r#"{"autostart":false,"paused":true}"#)
            .await?;
        assert_eq!(status, "400");
        assert!(!*visitor.paused.borrow());
        Ok(())
    }

    #[tokio::test]
    async fn hooks_come_and_go_and_the_program_ends_on_request() -> AppResult<()> {
        let mut visitor = Visitor::start()?;
        for on in [true, false] {
            let body = json!({ "installed": on }).to_string();
            assert_eq!(visitor.good("POST /api/hooks", &body).await?.0, "200");
            let (_, state) = visitor.good("GET /api/state", "").await?;
            assert_eq!(state["hooksInstalled"], json!(on));
        }
        assert_eq!(visitor.good("POST /api/hooks", "{}").await?.0, "400");
        assert_eq!(visitor.good("GET /api/state", "").await?.0, "200");
        assert!(!*visitor.stopped.borrow());
        assert_eq!(visitor.good("POST /api/shutdown", "").await?.0, "200");
        assert!(*visitor.stopped.borrow_and_update());
        Ok(())
    }

    #[tokio::test]
    async fn an_error_carries_a_code_to_translate() -> AppResult<()> {
        let visitor = Visitor::start()?;
        for (bad, code) in [
            (r#"{"hide":"*"}"#, json!("nothingToHide")),
            (
                r#"{"settings":{"discordClientId":"12"}}"#,
                json!("badApplicationId"),
            ),
            (r#"{"settings":{"language":"de"}}"#, Value::Null),
        ] {
            let (status, answer) = visitor.good("POST /api/change", bad).await?;
            assert_eq!((status.as_str(), &answer["code"]), ("400", &code), "{bad}");
        }
        let change = r#"{"settings":{"language":"tr","discordClientId":"1585705796497440781"}}"#;
        assert_eq!(visitor.good("POST /api/change", change).await?.0, "200");
        let (_, state) = visitor.good("GET /api/state", "").await?;
        assert_eq!(state["settings"]["language"], "tr");
        assert_eq!(
            visitor.settings.borrow().discord_app(),
            "1585705796497440781"
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_button_is_seen_in_the_example_and_a_bad_one_is_refused() -> AppResult<()> {
        let visitor = Visitor::start()?;
        let file = visitor.folder.path().join("settings.json");
        let good = r#"{"settings":{"customButton":true,"customButtonLabel":"GitHub","customButtonUrl":"https://github.com/me"}}"#;
        assert_eq!(visitor.good("POST /api/change", good).await?.0, "200");
        let (_, state) = visitor.good("GET /api/state/coding/0", "").await?;
        assert_eq!(
            state["example"]["buttons"],
            json!([{ "label": "GitHub", "url": "https://github.com/me" }])
        );
        assert_eq!(state["settings"]["customButtonLabel"], "GitHub");
        assert_eq!(state["settings"].get("clawdstageButton"), None);

        let project = r#"{"settings":{"projectButton":true}}"#;
        assert_eq!(visitor.good("POST /api/change", project).await?.0, "200");
        let (_, state) = visitor.good("GET /api/state/coding/0", "").await?;
        assert_eq!(state["settings"]["projectButton"], true);
        assert_eq!(
            state["example"]["buttons"],
            json!([
                { "label": "my-project", "url": "https://github.com/example/my-project" },
                { "label": "GitHub", "url": "https://github.com/me" }
            ])
        );

        let before = std::fs::read_to_string(&file)?;
        for bad in [
            r#"{"settings":{"customButtonUrl":"http://private.example"}}"#,
            r#"{"settings":{"customButtonLabel":"private words that are much too long"},"paused":true}"#,
            r#"{"settings":{"customButtonLabel":null}}"#,
        ] {
            let (status, answer) = visitor.good("POST /api/change", bad).await?;
            assert_eq!(
                (status.as_str(), &answer["code"]),
                ("400", &json!("badButton")),
                "{bad}"
            );
            assert!(!answer.to_string().contains("private"), "{answer}");
            assert_eq!(std::fs::read_to_string(&file)?, before, "{bad}");
        }
        assert!(!*visitor.paused.borrow());
        Ok(())
    }

    #[test]
    fn the_greeting_is_one_line_of_json() -> AppResult<()> {
        let page = Page::open()?;
        let greeting = page.greeting(47650);
        assert!(!greeting.contains('\n'));
        let greeting: Value = serde_json::from_str(&greeting)?;
        let expected = json!({
            "apiPort": page.port, "apiToken": page.key, "hookPort": 47650, "version": env!("CARGO_PKG_VERSION")
        });
        assert_eq!(greeting, expected);
        Ok(())
    }

    /// Every text the page asks for exists in both languages, with the same gaps to fill.
    #[test]
    fn the_page_speaks_both_languages() -> AppResult<()> {
        let texts: Value = serde_json::from_str(TEXTS)?;
        let keys = |language: &str| -> Vec<String> {
            texts[language]
                .as_object()
                .into_iter()
                .flat_map(|texts| texts.keys().cloned())
                .collect()
        };
        assert_eq!(keys("en"), keys("tr"));
        let gaps = |text: &str| {
            let mut gaps: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| Some(rest.split_once('}')?.0.to_owned()))
                .collect();
            gaps.sort();
            gaps
        };
        let text = |language: &str, key: &str| {
            texts[language][key].as_str().unwrap_or_default().to_owned()
        };
        for key in keys("en") {
            let (en, tr) = (text("en", &key), text("tr", &key));
            assert!(!en.is_empty() && !tr.is_empty(), "{key}");
            assert_eq!(gaps(&en), gaps(&tr), "{key}");
        }

        let after = |source: &str, mark: &str| -> Vec<String> {
            source
                .split(mark)
                .skip(1)
                .filter_map(|rest| Some(rest.split_once('"')?.0.to_owned()))
                .collect()
        };
        let (html, js) = (include_str!("page/index.html"), include_str!("page/app.js"));
        let mut asked = after(html, "data-text=\"");
        asked.extend(after(html, "data-label=\""));
        asked.extend(
            js.match_indices("t(\"")
                // Not the end of another name, as in `list("`.
                .filter(|(at, _)| !js[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '.'))
                .filter_map(|(at, mark)| js[at + mark.len()..].split_once('"'))
                .map(|(key, _)| key.to_owned()),
        );
        assert!(asked.len() > 40);
        // The ones put together from a value the program sends.
        asked.extend(Skin::ALL.map(|skin| format!("scene.{}", skin.key())));
        for (group, values) in [
            (
                "status",
                json!([
                    Delivery::Offline,
                    Delivery::UnknownApplication,
                    Delivery::OnItsWay,
                    Delivery::Done,
                    Delivery::Refused
                ]),
            ),
            (
                "problem",
                json!([
                    Obstacle::AllHooksOff,
                    Obstacle::AddressNotAllowed,
                    Obstacle::Unreadable
                ]),
            ),
            (
                "projectPage",
                json!([
                    Lookup::Asking,
                    Lookup::Public,
                    Lookup::None,
                    Lookup::Unknown
                ]),
            ),
            (
                "error",
                json!([
                    complaint(&AppError::NothingToHide(String::new()))["code"],
                    complaint(&AppError::BadApplicationId(String::new()))["code"],
                    complaint(&AppError::BadButton)["code"]
                ]),
            ),
        ] {
            for value in values.as_array().into_iter().flatten() {
                asked.push(format!("{group}.{}", value.as_str().unwrap_or_default()));
            }
        }
        for key in asked {
            assert_ne!(text("en", &key), "", "{key}");
        }
        Ok(())
    }
}
