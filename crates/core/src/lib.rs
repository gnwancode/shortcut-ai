//! Shortcut AI core — configuration, prompts, detection, history and AI providers.
//!
//! This crate is UI-agnostic. The native desktop app in `apps/desktop` is a thin
//! shell around [`App`].

pub mod actions;
pub mod app;
pub mod config;
pub mod detect;
pub mod error;
pub mod history;
pub mod paths;
pub mod prompts;
pub mod provider;
pub mod retry;
pub mod secret;
pub mod sse;
pub(crate) mod util;

pub use app::{App, RunExtras};
pub use config::{CustomPrompt, ProviderConfig, Settings};
pub use error::{Error, Result};
pub use provider::{Completion, ImageAttachment, Message, Usage};
