use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use egui::Context;
use shortcut_context::ScreenCapture;
use shortcut_core::actions::RunOutcome;
use shortcut_core::provider::ProviderStatus;

use crate::clipboard::ClipboardPayload;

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
    if let Some(tx) = EVENTS_TX.get() {
        let _ = tx.send(event);
    }
    if let Some(ctx) = UI_CTX.get() {
        ctx.request_repaint();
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
