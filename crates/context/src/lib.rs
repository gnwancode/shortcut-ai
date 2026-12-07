//! Screen context capture for the Shortcut AI desktop assistant.
//!
//! The engine is deliberately **on-demand**: it reads the active window only
//! when the user presses the screen hotkey. It combines, in order:
//!
//! 1. Windows UI Automation — structured text, roles and values (fast, no OCR)
//! 2. Windows.Media.Ocr — local OCR for canvas/Electron/game content
//! 3. A downscaled screenshot — only sent to a vision model when an action
//!    actually needs pixels
//!
//! Nothing here talks to a network. Privacy filtering (app denylist and secret
//! redaction) happens before the context leaves the process.

pub mod capture;
pub mod context;
pub mod error;
pub mod foreground;
pub mod model;
pub mod ocr;
pub mod privacy;
pub mod uia;

pub use context::capture_active_window;
pub use error::{ContextError, Result};
pub use model::{CaptureOptions, ScreenCapture, ScreenContext, TextSource, Timings, WindowInfo};
