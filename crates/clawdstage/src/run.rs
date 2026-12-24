//! `clawdstage run`: the whole thing, without a window.

use clawdstage_core::{
    AppError, AppResult,
    discord::DiscordClient,
    engine, identity,
    presence::{Card, publish},
    server,
    settings::Settings,
    sources::claude::{custom_verbs, install},
    verbs::Verbs,
};
use tokio::{
    signal::windows,
    sync::{mpsc, watch},
};

use crate::hooks::{Places, warn_about_obstacles};

/// With `dry_run` the cards are logged instead of published.
pub async fn run(dry_run: bool) -> AppResult<()> {
    let places = Places::find()?;
    let settings = Settings::load(&places.settings)?;
    let token = places.token()?;
    let port = settings.port;
    // Before the hooks: they must never point to an address nobody listens on.
    let listener = server::bind(port).await.map_err(|error| match error {
        AppError::Io(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            AppError::InvalidInput(format!(
                "port {port} is taken: is ClawdStage already running?"
            ))
        }
        error => error,
    })?;
    // From here on every way out goes through the end of this function.
    let mut stop = Stop::listen()?;

    let manage_hooks = settings.manage_hooks;
    if manage_hooks {
        install::add(&places.claude_settings, &places.backup, port, &token)?;
        warn_about_obstacles(&places, port)?;
        tracing::info!("hooks are in place");
    } else {
        tracing::warn!("no hooks: run `clawdstage hooks install` once to let ClawdStage add them");
    }

    let verbs = Verbs::new(custom_verbs(&places.claude_dir), engine::now());
    let (report, events) = mpsc::channel(256);
    let (cards, desired) = watch::channel(None);
    let result = tokio::select! {
        result = server::serve(listener, token, report) => result,
        result = engine::run(settings, verbs, &places.claude_dir, events, cards) => result,
        () = show(desired, dry_run) => Ok(()),
        () = stop.wait() => Ok(()),
    };

    // The card goes by itself: Discord drops it with the connection.
    if manage_hooks {
        install::remove(&places.claude_settings)?;
        tracing::info!("hooks are taken out");
    }
    result
}

async fn show(mut desired: watch::Receiver<Option<Card>>, dry_run: bool) {
    if !dry_run {
        return publish(
            || DiscordClient::connect(identity::DISCORD_CLIENT_ID),
            desired,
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
