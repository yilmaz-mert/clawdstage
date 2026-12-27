//! Everything in ClawdStage that does not need a window.
//!
//! An agent's hooks reach [`server`], which has [`sources`] translate them into [`event`]s. [`state`]
//! turns those into one scene, [`presence`] filters it for privacy, makes it a card and hands it to
//! [`discord`]. [`engine`] connects the parts,
//! and [`page`] is where the user sees and changes them.

pub mod discord;
pub mod engine;
pub mod error;
pub mod event;
pub mod identity;
pub mod page;
mod paths;
pub mod presence;
mod random;
pub mod repository;
pub mod server;
pub mod settings;
pub mod sources;
pub mod state;
pub mod verbs;

pub use error::{AppError, AppResult};
