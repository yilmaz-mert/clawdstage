//! Discord Rich Presence over the local IPC pipe.

mod activity;
mod client;
mod frame;

pub use activity::{Activity, ActivityType, Image, ImageUrl, StatusDisplay};
pub use client::DiscordClient;
