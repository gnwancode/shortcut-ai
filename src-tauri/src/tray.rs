//! System tray icon and menu.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::state::AppState;
use crate::windows;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().core.config.settings();
    let settings_item = MenuItem::with_id(app, "settings", "Pengaturan", true, None::<&str>)?;
    let screen = MenuItem::with_id(app, "screen", "Baca Layar", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Keluar dari Shortcut AI", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&screen, &settings_item, &quit])?;

    let mut tooltip = format!("Shortcut AI — {}", pretty_hotkey(&settings.hotkey));
    if settings.screen_enabled {
        tooltip.push_str(" / ");
        tooltip.push_str(&pretty_hotkey(&settings.screen_hotkey));
    }
    let icon = app
        .default_window_icon()
        .map(|image| {
            tauri::image::Image::new_owned(image.rgba().to_vec(), image.width(), image.height())
        })
        .unwrap_or_else(fallback_icon);

    let builder = TrayIconBuilder::with_id("main")
        .tooltip(tooltip)
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "screen" => crate::screen::open(app),
            "settings" => windows::show_settings(app),
            "quit" => crate::shutdown(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                windows::show_settings(tray.app_handle());
            }
        });

    builder.build(app)?;
    tracing::info!(
        bundled_icon = app.default_window_icon().is_some(),
        "tray icon created"
    );
    Ok(())
}

fn pretty_hotkey(hotkey: &str) -> String {
    hotkey
        .replace("CommandOrControl", "Ctrl")
        .replace("Control", "Ctrl")
        .replace("Command", "Ctrl")
}

pub fn update_tooltip(
    app: &AppHandle,
    clipboard_hotkey: &str,
    screen_hotkey: &str,
    screen_enabled: bool,
) {
    let Some(tray) = app.tray_by_id("main") else {
        return;
    };
    let mut tooltip = format!("Shortcut AI — {}", pretty_hotkey(clipboard_hotkey));
    if screen_enabled {
        tooltip.push_str(" / ");
        tooltip.push_str(&pretty_hotkey(screen_hotkey));
    }
    let _ = tray.set_tooltip(Some(tooltip));
}

/// 16×16 amber dot, used only if the bundled icon is unavailable.
fn fallback_icon() -> tauri::image::Image<'static> {
    const SIZE: u32 = 16;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let inside = dx * dx + dy * dy <= 6.2 * 6.2;
            let index = ((y * SIZE + x) * 4) as usize;
            rgba[index] = 245;
            rgba[index + 1] = 165;
            rgba[index + 2] = 36;
            rgba[index + 3] = if inside { 255 } else { 0 };
        }
    }
    tauri::image::Image::new_owned(rgba, SIZE, SIZE)
}
