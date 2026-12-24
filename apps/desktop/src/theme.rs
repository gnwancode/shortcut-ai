//! Native theme: soft slate dark palette, light alternative, Segoe UI typography.
//!
//! Colors are exposed through small accessor functions backed by a global
//! palette so the whole UI can switch between "dark", "light" and "system"
//! without restarting.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use base64::Engine;
use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, Stroke, TextureHandle, TextureOptions,
    Theme, ThemePreference,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub elevated: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub inset: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_subtle: Color32,
    pub accent_border: Color32,
    pub success: Color32,
    pub danger: Color32,
    pub on_accent: Color32,
}

pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x12, 0x15, 0x1b),
    elevated: Color32::from_rgb(0x1a, 0x1f, 0x28),
    raised: Color32::from_rgb(0x22, 0x28, 0x33),
    hover: Color32::from_rgb(0x2c, 0x34, 0x42),
    inset: Color32::from_rgb(0x0e, 0x11, 0x16),
    border: Color32::from_rgb(0x36, 0x40, 0x4f),
    border_strong: Color32::from_rgb(0x4b, 0x59, 0x6d),
    text: Color32::from_rgb(0xf3, 0xf6, 0xfb),
    text_secondary: Color32::from_rgb(0xcb, 0xd3, 0xdf),
    text_tertiary: Color32::from_rgb(0x9d, 0xa9, 0xbb),
    accent: Color32::from_rgb(0xf2, 0xb0, 0x4a),
    accent_hover: Color32::from_rgb(0xff, 0xd1, 0x8a),
    accent_subtle: Color32::from_rgba_premultiplied(0x3a, 0x2a, 0x12, 0x3a),
    accent_border: Color32::from_rgb(0xa7, 0x7a, 0x2c),
    success: Color32::from_rgb(0x4f, 0xd6, 0x8f),
    danger: Color32::from_rgb(0xff, 0x84, 0x84),
    on_accent: Color32::from_rgb(0x1a, 0x14, 0x08),
};

pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xf3, 0xf5, 0xf9),
    elevated: Color32::from_rgb(0xff, 0xff, 0xff),
    raised: Color32::from_rgb(0xe8, 0xed, 0xf4),
    hover: Color32::from_rgb(0xdc, 0xe3, 0xee),
    inset: Color32::from_rgb(0xe9, 0xed, 0xf3),
    border: Color32::from_rgb(0xc6, 0xcf, 0xdc),
    border_strong: Color32::from_rgb(0xa6, 0xb2, 0xc5),
    text: Color32::from_rgb(0x16, 0x1f, 0x2b),
    text_secondary: Color32::from_rgb(0x3c, 0x49, 0x5b),
    text_tertiary: Color32::from_rgb(0x5c, 0x6a, 0x7f),
    accent: Color32::from_rgb(0xc5, 0x78, 0x0a),
    accent_hover: Color32::from_rgb(0x8f, 0x54, 0x00),
    accent_subtle: Color32::from_rgba_premultiplied(0xfa, 0xe8, 0xc8, 0xee),
    accent_border: Color32::from_rgb(0xc4, 0x8d, 0x36),
    success: Color32::from_rgb(0x17, 0x83, 0x4f),
    danger: Color32::from_rgb(0xc2, 0x31, 0x31),
    on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
};

static PALETTE: RwLock<Option<Palette>> = RwLock::new(None);
static LIGHT_ACTIVE: AtomicBool = AtomicBool::new(false);
static FONTS_READY: OnceLock<()> = OnceLock::new();

pub fn palette() -> Palette {
    PALETTE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .unwrap_or(DARK)
}

pub fn set_palette(palette: Palette, light: bool) {
    *PALETTE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(palette);
    LIGHT_ACTIVE.store(light, Ordering::Relaxed);
}

fn p() -> Palette {
    palette()
}

pub fn bg() -> Color32 {
    p().bg
}
pub fn elevated() -> Color32 {
    p().elevated
}
pub fn raised() -> Color32 {
    p().raised
}
pub fn hover() -> Color32 {
    p().hover
}
pub fn inset() -> Color32 {
    p().inset
}
pub fn border() -> Color32 {
    p().border
}
pub fn border_strong() -> Color32 {
    p().border_strong
}
pub fn text() -> Color32 {
    p().text
}
pub fn text_secondary() -> Color32 {
    p().text_secondary
}
pub fn text_tertiary() -> Color32 {
    p().text_tertiary
}
pub fn accent() -> Color32 {
    p().accent
}
pub fn accent_hover() -> Color32 {
    p().accent_hover
}
pub fn accent_subtle() -> Color32 {
    p().accent_subtle
}
pub fn accent_border() -> Color32 {
    p().accent_border
}
pub fn success() -> Color32 {
    p().success
}
pub fn danger() -> Color32 {
    p().danger
}
pub fn on_accent() -> Color32 {
    p().on_accent
}

fn resolved_theme(ctx: &Context, mode: &str) -> (Theme, Palette) {
    match mode {
        "light" => (Theme::Light, LIGHT),
        "dark" => (Theme::Dark, DARK),
        _ => match ctx.system_theme().unwrap_or(Theme::Dark) {
            Theme::Light => (Theme::Light, LIGHT),
            Theme::Dark => (Theme::Dark, DARK),
        },
    }
}

/// Returns true when the OS color scheme changed while following the system.
pub fn system_scheme_changed(ctx: &Context) -> bool {
    let light = matches!(ctx.system_theme(), Some(Theme::Light));
    light != LIGHT_ACTIVE.load(Ordering::Relaxed)
}

fn install_fonts(ctx: &Context) {
    if FONTS_READY.get().is_some() {
        return;
    }
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let font_dir = windir.join("Fonts");

    let candidates = [
        (
            "segoe_ui",
            font_dir.join("segoeui.ttf"),
            FontFamily::Proportional,
        ),
        (
            "segui_emj",
            font_dir.join("seguiemj.ttf"),
            FontFamily::Proportional,
        ),
        (
            "consolas",
            font_dir.join("consola.ttf"),
            FontFamily::Monospace,
        ),
    ];
    for (name, path, family) in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            if let Some(list) = fonts.families.get_mut(&family) {
                list.insert(0, name.to_string());
            }
        }
    }
    ctx.set_fonts(fonts);
    let _ = FONTS_READY.set(());
}

pub fn apply(ctx: &Context, mode: &str) {
    install_fonts(ctx);
    let (theme, palette) = resolved_theme(ctx, mode);
    let is_light = theme == Theme::Light;
    set_palette(palette, is_light);
    ctx.set_theme(match theme {
        Theme::Light => ThemePreference::Light,
        Theme::Dark => ThemePreference::Dark,
    });

    let mut visuals = if is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.elevated;
    visuals.extreme_bg_color = palette.inset;
    visuals.faint_bg_color = palette.raised;
    visuals.override_text_color = Some(palette.text);
    visuals.hyperlink_color = palette.accent_hover;
    visuals.selection.bg_fill = palette.accent_subtle;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.noninteractive.bg_fill = palette.elevated;
    visuals.widgets.noninteractive.weak_bg_fill = palette.elevated;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_secondary);
    visuals.widgets.inactive.bg_fill = palette.raised;
    visuals.widgets.inactive.weak_bg_fill = palette.raised;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.5, palette.text);
    visuals.widgets.hovered.bg_fill = palette.hover;
    visuals.widgets.hovered.weak_bg_fill = palette.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, palette.accent_hover);
    visuals.widgets.active.bg_fill = palette.raised;
    visuals.widgets.active.weak_bg_fill = palette.raised;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent_border);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, palette.accent_hover);
    visuals.widgets.open.bg_fill = palette.raised;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.accent_border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.5, palette.text);
    visuals.window_corner_radius = egui::CornerRadius::same(14);
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    ctx.set_visuals(visuals);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(9.0, 9.0);
    style.spacing.button_padding = egui::vec2(13.0, 7.0);
    style.spacing.interact_size = egui::vec2(40.0, 30.0);
    style.spacing.icon_width = 20.0;
    style.spacing.icon_width_inner = 12.0;
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(13.0, FontFamily::Monospace),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(21.0, FontFamily::Proportional),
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
    egui::Button::new(egui::RichText::new(text.into()).strong().color(on_accent()))
        .fill(accent())
        .stroke(Stroke::new(1.0, accent_border()))
}

pub fn ghost_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(text_secondary()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, border()))
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(elevated())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(14)
        .inner_margin(16)
}

pub fn inner_panel_frame() -> egui::Frame {
    egui::Frame::new().fill(bg())
}

pub fn title_bar(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(elevated())
        .inner_margin(egui::Margin::symmetric(14, 0))
        .show(ui, |ui| {
            let height = 44.0;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new(title).strong().size(14.0).color(text()));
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
