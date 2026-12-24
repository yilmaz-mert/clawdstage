//! Claude Code, in the terminal and in VS Code. What it really sends is recorded in docs/milestone-0.md.

pub mod hook;
pub mod install;
pub mod sessions;
mod user;

pub use user::{config_dir, custom_verbs};

/// The first version with the `Interrupt` hook. Older ones warn about it at every start.
pub const MIN_VERSION: (u32, u32, u32) = (2, 1, 335);
