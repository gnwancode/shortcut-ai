//! System tray icon and menu.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

use crate::windows;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let screen = MenuItem::with_id(app, "screen", "Lihat Layar", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit shortcutAI", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&screen, &settings, &quit])?;

    let icon = app
        .default_window_icon()
        .map(|image| {
            tauri::image::Image::new_owned(image.rgba().to_vec(), image.width(), image.height())
        })
        .unwrap_or_else(fallback_icon);

    let builder = TrayIconBuilder::with_id("main")
        .tooltip("shortcutAI — Ctrl+Shift+Q / Ctrl+Shift+S")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "screen" => crate::screen::open(app),
            "settings" => windows::show_settings(app),
            "quit" => app.exit(0),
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
