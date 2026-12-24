//! The log file: a program without a window has no other place to say things.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::PathBuf,
    sync::Mutex,
};

use clawdstage_core::identity::APP_NAME;
use tracing_subscriber::EnvFilter;

/// A longer one is put aside at the next start; only one old file is kept.
const MAX_BYTES: u64 = 1024 * 1024;

/// Without a log the program still runs.
pub fn start() {
    let Ok(file) = open() else {
        return;
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_target(false)
        // To stderr, that is: a disk that is full must not end the program.
        .log_internal_errors(false)
        .init();
}

fn open() -> io::Result<File> {
    let folder = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or(io::ErrorKind::NotFound)?
        .join(APP_NAME);
    fs::create_dir_all(&folder)?;
    let path = folder.join("clawdstage.log");
    if fs::metadata(&path).is_ok_and(|file| file.len() > MAX_BYTES) {
        fs::rename(&path, folder.join("clawdstage.old.log"))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}
