use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use egui::Context;
use shortcut_context::ScreenCapture;
use shortcut_core::actions::RunOutcome;
use shortcut_core::provider::ProviderStatus;

use crate::clipboard::ClipboardPayload;
use crate::update::UpdateInfo;

#[derive(Debug)]
pub enum AppEvent {
    HotkeyClipboard,
    HotkeyScreen,
    TraySettings,
    TrayScreen,
    TrayQuit,
    ClipboardReady {
        generation: u64,
        payload: ClipboardPayload,
    },
    ClipboardError(String),
    ScreenCaptured {
        generation: u64,
    },
    ScreenReady {
        generation: u64,
        hwnd: isize,
        capture: ScreenCapture,
    },
    ScreenDenied {
        generation: u64,
        hwnd: isize,
        app: String,
        app_name: String,
    },
    ScreenError {
        generation: u64,
        hwnd: isize,
        message: String,
    },
    StreamChunk {
        id: u64,
        text: String,
    },
    StreamDone {
        id: u64,
        outcome: RunOutcome,
    },
    StreamError {
        id: u64,
        message: String,
    },
    ProvidersReady(Vec<ProviderStatus>),
    Update {
        status: String,
        progress: Option<f32>,
        finished: bool,
        exit: bool,
    },
    UpdateChecked(Result<Option<UpdateInfo>, String>),
}

static EVENTS_TX: OnceLock<Sender<AppEvent>> = OnceLock::new();
static UI_CTX: OnceLock<Context> = OnceLock::new();
static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn init_events(tx: Sender<AppEvent>) {
    let _ = EVENTS_TX.set(tx);
}

pub fn set_ui_ctx(ctx: Context) {
    let _ = UI_CTX.set(ctx);
}

pub fn send(event: AppEvent) {
    let is_stream_chunk = matches!(&event, AppEvent::StreamChunk { .. });
    if let Some(tx) = EVENTS_TX.get() {
        let _ = tx.send(event);
    }
    if let Some(ctx) = UI_CTX.get() {
        if is_stream_chunk {
            // Coalesce token-by-token updates to ~30 fps instead of redrawing
            // (and re-rendering markdown) on every single chunk.
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            ctx.request_repaint();
        }
    }
}

pub fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}
