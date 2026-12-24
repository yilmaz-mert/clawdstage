//! The icon by the clock and its menu.
//!
//! The window behind it is never shown. It is a real one all the same: only those are told that Windows
//! is shutting down, which is the last moment to take the hooks out of Claude Code's settings.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use clawdstage_app::{
    autostart,
    run::{self, Outside},
};
use clawdstage_core::{
    AppError, AppResult,
    identity::APP_NAME,
    page::{Autostart, Page},
};
use tokio::sync::watch;
use winsafe::{
    AnyResult, BmpPtrStr, GetCursorPos, GetSystemMetrics, HICON, HINSTANCE, HMENU, IdMenu,
    IdOicStr, NOTIFYICONDATA, PostQuitMessage, SIZE, Shell_NotifyIcon, SysResult, co,
    gui::{WindowMain, WindowMainOpts},
    prelude::*,
};

const CLICKED: co::WM = co::WM::APP;
const VERSION_4: u32 = 4;
/// With version 4: selected with the mouse, with the keyboard.
const NIN_SELECT: u32 = 0x400;
const NIN_KEYSELECT: u32 = 0x401;

const PAUSE: u16 = 1;
const AUTOSTART: u16 = 2;
const QUIT: u16 = 3;
const SETTINGS: u16 = 4;

const LOOK: usize = 1;
/// The page can pause as well; the icon follows within this time.
const LOOK_EVERY_MS: u32 = 1_000;
/// Explorer forgets all icons when it restarts, and may not be there yet when Windows has just
/// started. Every so many looks the icon is put back if it is gone.
const RESTORE_EVERY: u32 = 10;

/// Windows gives a program about five seconds.
const SHUTDOWN: Duration = Duration::from_secs(4);

/// Blocks until the user quits, Windows shuts down or the work cannot go on.
pub fn run() -> AppResult<()> {
    let window = WindowMain::new(WindowMainOpts {
        class_name: "ClawdStage",
        title: APP_NAME,
        size: (1, 1),
        style: co::WS::POPUP,
        process_dlg_msgs: false,
        ..Default::default()
    });
    let (stop, stopped) = watch::channel(false);
    let pause = watch::Sender::new(false);
    let page = Page::open()?;
    let address = page.address();
    let (report, result) = mpsc::channel();
    let icon = Rc::new(Icon::load().map_err(std::io::Error::other)?);
    let result = Rc::new(result);
    let ended = Rc::new(Cell::new(false));

    window.on().wm_create({
        let (window, icon) = (window.clone(), Rc::clone(&icon));
        let work = Cell::new(Some((stopped, pause.clone(), page, report)));
        move |_| {
            icon.show(&window)?;
            window.hwnd().SetTimer(LOOK, LOOK_EVERY_MS, None)?;
            if let Some((stopped, paused, page, report)) = work.take() {
                let window = window.clone();
                std::thread::Builder::new()
                    .name("work".to_owned())
                    .spawn(move || {
                        // The receiver outlives the window, so this cannot fail while anyone cares.
                        let _ = report.send(work_until(stopped, paused, page));
                        // Not the window's end: that frees its handlers, and one of them may be waiting
                        // in an open menu. The end of the message loop closes the menu too.
                        window.run_ui_thread(|| {
                            PostQuitMessage(0);
                            Ok(())
                        });
                    })?;
            }
            Ok(0)
        }
    });
    window.on().wm_timer(LOOK, {
        let (icon, pause) = (Rc::clone(&icon), pause.clone());
        let looks = Cell::new(0_u32);
        move || {
            let paused = *pause.borrow();
            icon.set_paused(paused);
            looks.set(looks.get().wrapping_add(1));
            if looks.get().is_multiple_of(RESTORE_EVERY) {
                icon.restore();
            }
            Ok(())
        }
    });
    window.on().wm(CLICKED, {
        let (window, pause) = (window.clone(), pause.clone());
        move |message| {
            let event = u32::try_from(message.lparam & 0xffff).unwrap_or_default();
            if [NIN_SELECT, NIN_KEYSELECT, co::WM::CONTEXTMENU.raw()].contains(&event) {
                // A menu that cannot be shown is no reason to end.
                let paused = *pause.borrow();
                if let Err(error) = open_menu(&window, paused) {
                    tracing::debug!("menu: {error}");
                }
            }
            Ok(0)
        }
    });
    window.on().wm_command_acc_menu(PAUSE, {
        let icon = Rc::clone(&icon);
        move || {
            pause.send_modify(|paused| *paused = !*paused);
            let paused = *pause.borrow();
            icon.set_paused(paused);
            Ok(())
        }
    });
    window.on().wm_command_acc_menu(AUTOSTART, || {
        let on = !autostart::is_on();
        match autostart::set(on) {
            Ok(()) => tracing::info!(on, "start with Windows"),
            Err(error) => tracing::error!("start with Windows: {error}"),
        }
        Ok(())
    });
    let stop = Rc::new(stop);
    window.on().wm_command_acc_menu(QUIT, {
        let stop = Rc::clone(&stop);
        move || {
            stop.send_replace(true);
            Ok(())
        }
    });
    // Asked to close from outside: the window goes when the work has ended.
    window.on().wm_close({
        let stop = Rc::clone(&stop);
        move || {
            stop.send_replace(true);
            Ok(())
        }
    });
    window.on().wm_end_session({
        let (result, ended) = (Rc::clone(&result), Rc::clone(&ended));
        move |message| {
            if message.is_session_being_ended && !ended.replace(true) {
                tracing::info!("Windows is shutting down");
                stop.send_replace(true);
                if let Ok(Err(error)) = result.recv_timeout(SHUTDOWN) {
                    tracing::error!("{error}");
                }
            }
            Ok(())
        }
    });
    window.on().wm_command_acc_menu(SETTINGS, {
        let window = window.clone();
        move || {
            let opened =
                window
                    .hwnd()
                    .ShellExecute("open", &address, None, None, co::SW::SHOWNORMAL);
            if let Err(error) = opened {
                tracing::error!("the settings page did not open: {error}");
            }
            Ok(())
        }
    });

    let outcome = window.run_main(Some(co::SW::HIDE));
    icon.remove();
    outcome.map_err(|error| AppError::InvalidInput(error.to_string()))?;
    if ended.get() {
        Ok(())
    } else {
        result.try_recv().unwrap_or(Ok(()))
    }
}

fn work_until(
    mut stopped: watch::Receiver<bool>,
    paused: watch::Sender<bool>,
    page: Page,
) -> AppResult<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let outside = Outside {
        dry_run: false,
        paused,
        page: Some(page),
        autostart: Some(Autostart {
            is_on: autostart::is_on,
            set: autostart::set,
        }),
    };
    let result = runtime.block_on(run::run(outside, |_, _| Ok(()), async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    }));
    // A question to Claude Code that is still open is not waited for.
    runtime.shutdown_background();
    result
}

/// Built anew every time, so its ticks are always right. The choice arrives as a command.
fn open_menu(window: &WindowMain, paused: bool) -> AnyResult<()> {
    let mut menu = HMENU::CreatePopupMenu()?;
    let item = |id: u16, text: &str, ticked: bool| {
        let flags = if ticked {
            co::MF::STRING | co::MF::CHECKED
        } else {
            co::MF::STRING
        };
        menu.AppendMenu(flags, IdMenu::Id(id), BmpPtrStr::from_str(text))
    };
    let filled = item(SETTINGS, "Settings", false)
        .and_then(|()| item(PAUSE, "Pause", paused))
        .and_then(|()| item(AUTOSTART, "Start with Windows", autostart::is_on()))
        .and_then(|()| menu.AppendMenu(co::MF::SEPARATOR, IdMenu::None, BmpPtrStr::None))
        .and_then(|()| item(QUIT, "Quit ClawdStage", false));
    let shown = filled.and_then(|()| {
        let hwnd = window.hwnd();
        menu.track_popup_menu_at_point(hwnd.ScreenToClient(GetCursorPos()?)?, hwnd, hwnd)
    });
    menu.DestroyMenu()?;
    Ok(shown?)
}

struct Icon {
    data: RefCell<NOTIFYICONDATA>,
    /// The picture for the other state.
    spare: RefCell<HICON>,
    paused: Cell<bool>,
    /// Explorer has agreed to the version our clicks come in.
    heard: Cell<bool>,
}

impl Icon {
    fn load() -> SysResult<Self> {
        let program = HINSTANCE::GetModuleHandle(None)?;
        let size = SIZE::with(
            GetSystemMetrics(co::SM::CXSMICON),
            GetSystemMetrics(co::SM::CYSMICON),
        );
        // They live as long as the program.
        let picture = |id| {
            program
                .LoadImageIcon(IdOicStr::Id(id), size, co::LR::DEFAULTCOLOR)
                .map(|mut icon| icon.leak())
        };
        let mut data = NOTIFYICONDATA::default();
        data.uID = 1;
        data.uFlags = co::NIF::MESSAGE | co::NIF::ICON | co::NIF::TIP | co::NIF::SHOWTIP;
        data.uCallbackMessage = CLICKED;
        data.uVersion = VERSION_4;
        data.hIcon = picture(1)?;
        data.set_szTip(APP_NAME);
        Ok(Self {
            data: RefCell::new(data),
            spare: RefCell::new(picture(2)?),
            paused: Cell::new(false),
            heard: Cell::new(false),
        })
    }

    fn show(&self, window: &WindowMain) -> AnyResult<()> {
        self.data.borrow_mut().hWnd = window
            .hwnd()
            .GetAncestor(co::GA::ROOT)
            .ok_or("the window has no handle")?;
        self.restore();
        Ok(())
    }

    /// Puts the icon (back) in its place if it is not there. Explorer can add it and still report a
    /// failure when it is busy, so the version is settled on its own: without it clicks go unheard.
    fn restore(&self) {
        let data = self.data.borrow();
        if Shell_NotifyIcon(co::NIM::MODIFY, &data).is_err() {
            self.heard.set(false);
            if Shell_NotifyIcon(co::NIM::ADD, &data).is_err() {
                return;
            }
        }
        if !self.heard.get() && Shell_NotifyIcon(co::NIM::SETVERSION, &data).is_ok() {
            self.heard.set(true);
            tracing::info!("the icon is by the clock");
        }
    }

    fn set_paused(&self, paused: bool) {
        if self.paused.replace(paused) == paused {
            return;
        }
        {
            let mut data = self.data.borrow_mut();
            std::mem::swap(&mut data.hIcon, &mut self.spare.borrow_mut());
            data.set_szTip(if paused {
                "ClawdStage (paused)"
            } else {
                APP_NAME
            });
        }
        tracing::info!(paused, "the user paused or resumed");
        self.restore();
    }

    fn remove(&self) {
        // Fails when Explorer has forgotten it already.
        let _ = Shell_NotifyIcon(co::NIM::DELETE, &self.data.borrow());
    }
}
