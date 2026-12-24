//! The whole thing, whatever its outside looks like.

use std::{pin::pin, time::Duration};

use clawdstage_core::{
    AppError, AppResult,
    discord::DiscordClient,
    engine, identity,
    page::{Autostart, Page, Wires},
    presence::{Card, Delivery, Show, publish},
    server,
    settings::Settings,
    sources::claude::{custom_verbs, install},
};
use tokio::{
    signal::windows,
    sync::{mpsc, watch},
    time::sleep,
};

use crate::{
    autostart,
    hooks::{Places, obstacles},
};

/// Runs until `stop`. With `dry_run` the cards are logged instead of published.
pub async fn run(
    dry_run: bool,
    paused: watch::Sender<bool>,
    page: Option<Page>,
    stop: impl Future<Output = ()>,
) -> AppResult<()> {
    let places = Places::find()?;
    let settings = Settings::load(&places.settings)?;
    let token = places.token()?;
    let port = settings.port;
    // Before the hooks: they must never point to an address nobody listens on.
    let listener = server::bind(port).await.map_err(|error| match error {
        AppError::Io(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            AppError::InvalidInput(format!(
                "ClawdStage seems to be running already: port {port} is taken"
            ))
        }
        error => error,
    })?;

    let manage_hooks = settings.manage_hooks;
    if manage_hooks {
        obstacles(&places, port)?;
        // From here on every way out goes through `take_out`.
        install::add(&places.claude_settings, &places.backup, port, &token)?;
        tracing::info!("hooks are in place");
    } else {
        tracing::warn!(
            "no hooks: run `clawdstage-cli hooks install` once to let ClawdStage add them"
        );
    }

    let new_show = || Show::new(custom_verbs(&places.claude_dir), engine::now());
    let (choices, chosen) = watch::channel(settings);
    let (found, projects) = watch::channel(Vec::new());
    let (report_delivery, delivery) = watch::channel(Delivery::Offline);
    let claude_settings = places.claude_settings.clone();
    let (report, events) = mpsc::channel(256);
    let (cards, desired) = watch::channel(None);
    let is_paused = paused.subscribe();
    let wires = Wires {
        settings_file: places.settings.clone(),
        settings: choices.clone(),
        paused,
        autostart: Autostart {
            is_on: autostart::is_on,
            set: autostart::set,
        },
        live: desired.clone(),
        delivery,
        projects,
        // Looked up each time, so that the page notices when the user has mended it.
        problems: Box::new(move || {
            if manage_hooks {
                install::obstacles(&claude_settings, port).unwrap_or_else(|_| {
                    vec!["the file cannot be read, perhaps because of a typing mistake"]
                })
            } else {
                Vec::new()
            }
        }),
    };
    let mut serving = pin!(server::serve(listener, token, report));
    let result = tokio::select! {
        // A server that has ended cannot answer while the hooks are taken out.
        result = &mut serving => return if manage_hooks { take_out(places).await.and(result) } else { result },
        result = engine::run(chosen, new_show(), &places.claude_dir, events, is_paused, cards, found) => result,
        () = show(desired, report_delivery, dry_run) => Ok(()),
        () = serve_page(page, wires, new_show()) => Ok(()),
        () = stop => Ok(()),
    };

    // The card goes by itself: Discord drops it with the connection. The hooks are answered until
    // running sessions have noticed that they are gone.
    if manage_hooks {
        let removed = tokio::select! {
            removed = async {
                let removed = take_out(places).await;
                sleep(Duration::from_secs(1)).await;
                removed
            } => removed,
            served = &mut serving => served,
        };
        return result.and(removed);
    }
    result
}

/// Windows leaves a closed console about five seconds, and the file may be busy for a moment.
async fn take_out(places: Places) -> AppResult<()> {
    const TRIES: u32 = 10;
    for n in 1..=TRIES {
        match install::remove(&places.claude_settings, &places.backup) {
            Ok(()) => break,
            Err(error) if n == TRIES => {
                return Err(AppError::InvalidInput(format!(
                    "ClawdStage's hooks are still in {}: {error}. Start ClawdStage and quit it again, or run `clawdstage-cli hooks uninstall`",
                    places.claude_settings.display()
                )));
            }
            Err(_) => sleep(Duration::from_millis(200)).await,
        }
    }
    tracing::info!("hooks are taken out");
    Ok(())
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
    delivery: watch::Sender<Delivery>,
    dry_run: bool,
) {
    if !dry_run {
        return publish(
            || DiscordClient::connect(identity::DISCORD_CLIENT_ID),
            desired,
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
    run(dry_run, watch::Sender::new(false), None, stop.wait()).await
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
