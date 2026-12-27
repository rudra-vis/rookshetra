//! The Rookshetra desktop app. A Tauri window shows the UI in `ui/`; everything the UI can ask
//! for is a plain function here (`commands`, `state`), so it is tested without a window. The only
//! Tauri code is `main.rs`, which registers those functions as commands and forwards progress as
//! events.

pub mod browser;
pub mod commands;
pub mod drawing;
pub mod drills;
pub mod engine;
pub mod explore;
pub mod human;
pub mod play;
pub mod practice;
pub mod queue;
pub mod settings;
pub mod smoke;
pub mod state;
pub mod tables;
