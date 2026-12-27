//! The whole thing, whatever its outside looks like.

use std::{io::Write, pin::pin, sync::Arc, time::Duration};

use clawdstage_core::{
    AppError, AppResult,
    discord::DiscordClient,
    engine::{self, Out},
    page::{Autostart, Hooks, Page, Wires},
    presence::{Card, Delivery, Show, publish},
    repository, server,
    settings::{Settings, Store},
    sources::claude::{custom_verbs, sessions::SessionFiles},
};
use tokio::{
    signal::windows,
    sync::{mpsc, oneshot, watch},
    time::sleep,
};

use crate::{
    autostart, github,
    hooks::{self, Keeper, Places, obstacles},
    process,
};

/// What differs between the icon by the clock, the terminal and another program in charge.
pub struct Outside {
    /// The cards are logged instead of published.
    pub dry_run: bool,
    pub paused: watch::Sender<bool>,
    /// The settings page and the control API.
    pub page: Option<Page>,
    /// `None` leaves "start with Windows" alone.
    pub autostart: Option<Autostart>,
}

/// Runs until `stop`, or until the control API is asked to end it. `announce` is told the hooks' port once
/// both servers have their address and the hooks, if the user has agreed to them, are in place.
pub async fn run(
    outside: Outside,
    announce: impl FnOnce(&Page, u16) -> AppResult<()>,
    stop: impl Future<Output = ()>,
) -> AppResult<()> {
    let places = Places::find()?;
    let settings = Settings::load(&places.settings)?;
    let token = places.token()?;
    // Before the hooks: they must never point to an address nobody listens on.
    let listener = server::bind(settings.port)
        .await
        .map_err(|error| match error {
            AppError::Io(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                AppError::InvalidInput(format!(
                    "ClawdStage seems to be running already: port {} is taken",
                    settings.port
                ))
            }
            error => error,
        })?;
    let port = listener.local_addr()?.port();
    if settings.manage_hooks {
        obstacles(&places, port)?;
    } else {
        hooks::clear(&places);
    }

    let claude_dir = places.claude_dir.clone();
    let new_show = || Show::new(custom_verbs(&claude_dir), engine::now());
    let agreed = settings.manage_hooks;
    let store = Arc::new(Store::new(places.settings.clone(), settings));
    let keeper = Arc::new(Keeper::new(places, port, token.clone(), Arc::clone(&store)));
    let (stop_asked, mut stop_heard) = watch::channel(false);
    let (seen, projects) = watch::channel(Vec::new());
    let (report_delivery, delivery) = watch::channel(Delivery::Offline);
    let (report, events) = mpsc::channel(256);
    let (cards, desired) = watch::channel(None);
    let (wanted, asked) = watch::channel(None);
    let (find, found) = watch::channel(None);
    let out = Out {
        cards,
        projects: seen,
        wanted,
    };
    let is_paused = outside.paused.subscribe();
    let has_autostart = outside.autostart.is_some();
    let wires = Wires {
        store: Arc::clone(&store),
        paused: outside.paused,
        autostart: outside.autostart,
        hooks: Hooks {
            in_place: Box::new({
                let keeper = Arc::clone(&keeper);
                move || keeper.in_place()
            }),
            set: Box::new({
                let keeper = Arc::clone(&keeper);
                move |on| {
                    let done = keeper.set(on);
                    if !on && has_autostart {
                        // It could only ask for the consent that was just taken back.
                        autostart::set(false)?;
                    }
                    done
                }
            }),
        },
        stop: stop_asked,
        live: desired.clone(),
        delivery,
        projects,
        wanted: asked.clone(),
        found: found.clone(),
        // Looked up each time, so that the page notices when the user has mended it.
        problems: Box::new({
            let keeper = Arc::clone(&keeper);
            move || keeper.obstacles()
        }),
    };

    if agreed {
        keeper.put_in()?;
    } else {
        tracing::warn!(
            "nothing is shown yet: run `clawdstage-cli hooks install` once to let ClawdStage add its hooks"
        );
    }
    // From here on every way out goes through `take_out`.
    let new_look = || {
        let mut files = SessionFiles::new(&claude_dir, process::runs);
        move || files.poll()
    };
    let mut serving = pin!(server::serve(listener, token, report));
    let result = match outside.page.as_ref().map(|page| announce(page, port)) {
        Some(Err(error)) => Err(error),
        _ => tokio::select! {
            result = &mut serving => {
                // A server that has ended cannot answer while the hooks are taken out.
                return keeper.take_out().await.and(result);
            }
            result = engine::run(store.subscribe(), new_show(), new_look, events, is_paused, found.clone(), out) => result,
            () = repository::follow(asked.clone(), find, github::ask) => Ok(()),
            () = show(desired, store.subscribe(), report_delivery, outside.dry_run) => Ok(()),
            () = serve_page(outside.page, wires, new_show()) => Ok(()),
            _ = stop_heard.wait_for(|asked| *asked) => Ok(()),
            () = stop => Ok(()),
        },
    };

    // The card goes by itself: Discord drops it with the connection. The hooks are answered until
    // running sessions have noticed that they are gone.
    let mut leaving = pin!(async {
        let had_hooks = keeper.take_out().await?;
        // Whoever asked us to end still gets the answer.
        sleep(Duration::from_millis(if had_hooks { 1_000 } else { 100 })).await;
        Ok(())
    });
    let left = tokio::select! {
        left = &mut leaving => left,
        served = &mut serving => leaving.await.and(served),
    };
    result.and(left)
}

/// Never ends: without its page the program still does its work.
async fn serve_page(page: Option<Page>, wires: Wires, example: Show) {
    if let Some(page) = page
        && let Err(error) = page.serve(wires, example).await
    {
        tracing::error!("the settings page: {error}");
    }
    std::future::pending().await
}

async fn show(
    mut desired: watch::Receiver<Option<Card>>,
    settings: watch::Receiver<Settings>,
    delivery: watch::Sender<Delivery>,
    dry_run: bool,
) {
    if !dry_run {
        return publish(
            async |app: String| DiscordClient::connect(&app).await,
            desired,
            settings,
            delivery,
        )
        .await;
    }
    while desired.changed().await.is_ok() {
        match &*desired.borrow_and_update() {
            Some(card) => {
                tracing::info!(skin = ?card.skin, "{} | {}", card.activity.details, card.activity.state)
            }
            None => tracing::info!("no card"),
        }
    }
}

/// [`run`] in a terminal, until Windows asks it to end.
pub async fn run_in_terminal(dry_run: bool) -> AppResult<()> {
    let mut stop = Stop::listen()?;
    let outside = Outside {
        dry_run,
        paused: watch::Sender::new(false),
        page: None,
        autostart: None,
    };
    run(outside, |_, _| Ok(()), stop.wait()).await
}

/// [`run`] for another program, which talks to it through the control API: see docs/managed-api.md. That
/// program holds our stdin; Windows closes it when it ends, however it ends, and so do we.
pub async fn run_managed(install_hooks: bool) -> AppResult<()> {
    let mut asked = Stop::listen()?;
    let parent_gone = end_of_stdin()?;
    let mut stop = pin!(async {
        tokio::select! {
            () = asked.wait() => {}
            _ = parent_gone => tracing::info!("the program that started us has gone"),
        }
    });
    if install_hooks {
        let checked = tokio::task::spawn_blocking(hooks::check_version);
        tokio::select! {
            biased;
            () = &mut stop => return Ok(()),
            checked = checked => checked.map_err(std::io::Error::other)??,
        }
        hooks::agree(&Places::find()?)?;
    }
    let outside = Outside {
        dry_run: false,
        paused: watch::Sender::new(false),
        page: Some(Page::open()?),
        autostart: None,
    };
    let announce = |page: &Page, hook_port| {
        let mut stdout = std::io::stdout().lock();
        writeln!(stdout, "{}", page.greeting(hook_port))?;
        Ok(stdout.flush()?)
    };
    run(outside, announce, stop).await
}

/// A thread of its own: a read from stdin cannot be called off, and tokio would wait for it at the end.
fn end_of_stdin() -> AppResult<oneshot::Receiver<()>> {
    let (tell, gone) = oneshot::channel();
    std::thread::Builder::new()
        .name("stdin".to_owned())
        .spawn(move || {
            // An error is an end as well.
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            let _ = tell.send(());
        })?;
    Ok(gone)
}

/// Every way Windows asks a console program to end.
struct Stop {
    ctrl_c: windows::CtrlC,
    ctrl_break: windows::CtrlBreak,
    close: windows::CtrlClose,
    logoff: windows::CtrlLogoff,
    shutdown: windows::CtrlShutdown,
}

impl Stop {
    fn listen() -> AppResult<Self> {
        Ok(Self {
            ctrl_c: windows::ctrl_c()?,
            ctrl_break: windows::ctrl_break()?,
            close: windows::ctrl_close()?,
            logoff: windows::ctrl_logoff()?,
            shutdown: windows::ctrl_shutdown()?,
        })
    }

    async fn wait(&mut self) {
        tokio::select! {
            _ = self.ctrl_c.recv() => {}
            _ = self.ctrl_break.recv() => {}
            _ = self.close.recv() => {}
            _ = self.logoff.recv() => {}
            _ = self.shutdown.recv() => {}
        }
    }
}
