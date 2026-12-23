//! Obsidian + amber visual theme shared by every native window.

use base64::Engine;
use egui::{Color32, Context, FontFamily, Stroke, TextureHandle, TextureOptions};

pub const BG: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0b);
pub const ELEVATED: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
pub const RAISED: Color32 = Color32::from_rgb(0x17, 0x17, 0x1a);
pub const HOVER: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x22);
pub const INSET: Color32 = Color32::from_rgb(0x0d, 0x0d, 0x0f);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x2b);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x34, 0x34, 0x3b);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xed, 0xef);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xa1, 0xa1, 0xaa);
pub const TEXT_TERTIARY: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x96);
pub const ACCENT: Color32 = Color32::from_rgb(0xf5, 0xa5, 0x24);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xff, 0xc7, 0x66);
pub const ACCENT_SUBTLE: Color32 = Color32::from_rgba_premultiplied(0x1f, 0x15, 0x05, 0x1f);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0x5a, 0x3f, 0x12);
pub const SUCCESS: Color32 = Color32::from_rgb(0x3d, 0xd6, 0x8c);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x5c, 0x5c);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0b);

pub fn apply(ctx: &Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = ELEVATED;
    visuals.extreme_bg_color = INSET;
    visuals.faint_bg_color = RAISED;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = ACCENT_SUBTLE;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = ELEVATED;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.inactive.weak_bg_fill = RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.bg_fill = RAISED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_BORDER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.open.bg_fill = RAISED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT_BORDER);
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(160),
    };
    ctx.set_visuals(visuals);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_global_style(style);
}

pub fn load_icon() -> egui::IconData {
    let bytes = include_bytes!("../icons/128x128.png");
    match image::load_from_memory(bytes) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => egui::IconData::default(),
    }
}

pub fn load_tray_icon() -> Option<tray_icon::Icon> {
    let bytes = include_bytes!("../icons/32x32.png");
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    tray_icon::Icon::from_rgba(rgba.into_raw(), width, height).ok()
}

pub fn texture_from_bytes(ctx: &Context, bytes: &[u8], name: &str) -> Option<TextureHandle> {
    let image = image::load_from_memory(bytes).ok()?;
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name.to_string(), color_image, TextureOptions::LINEAR))
}

pub fn texture_from_base64(ctx: &Context, encoded: &str, name: &str) -> Option<TextureHandle> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    texture_from_bytes(ctx, &bytes, name)
}

pub fn accent_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).strong().color(ON_ACCENT))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT))
}

pub fn ghost_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(TEXT_SECONDARY))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(ELEVATED)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(12)
        .inner_margin(14)
}

pub fn inner_panel_frame() -> egui::Frame {
    egui::Frame::new().fill(BG)
}

pub fn title_bar(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ELEVATED)
        .inner_margin(egui::Margin::symmetric(12, 0))
        .show(ui, |ui| {
            let height = 40.0;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new(title).strong().size(12.5).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        right(ui);
                    });
                },
            );
        });
    ui.separator();
}

/// Make the current window draggable when the user drags an empty header area.
pub fn drag_area(ui: &mut egui::Ui, sense: egui::Sense) -> egui::Response {
    let response = ui.allocate_response(ui.available_size(), sense);
    if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    response
}
