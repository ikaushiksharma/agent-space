//! Runs agent terminals in a separate process, so they outlive the window.
//!
//! The window talks to it over a private Unix socket. See `protocol` for the messages.

mod claude;
mod codex;
mod hooks;
pub mod protocol;
mod relay;
pub mod server;
mod session;
mod status;
mod text;
mod title;
