use egui::{Align2, Color32, Id, RichText, Sense, Ui, ViewportCommand};

use crate::app::Toast;
use crate::theme;

pub enum LangAction {
    None,
    Pick(&'static str),
    Back,
}

pub fn title_bar(ui: &mut Ui, title: impl Into<String>, right: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme::elevated())
        .inner_margin(egui::Margin::symmetric(14, 0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 44.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let label = ui.add(
                        egui::Label::new(
                            RichText::new(title.into())
                                .strong()
                                .size(14.5)
                                .color(theme::text()),
                        )
                        .sense(Sense::click_and_drag()),
                    );
                    if label.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        right(ui);
                    });
                },
            );
        });
    ui.separator();
}

pub fn close_button(ui: &mut Ui) {
    if ui
        .add(
            egui::Button::new(RichText::new("✕").size(15.0).color(theme::text_secondary()))
                .fill(Color32::TRANSPARENT)
                .stroke(egui::Stroke::NONE),
        )
        .on_hover_text("Tutup")
        .clicked()
    {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
}

pub fn language_picker(ui: &mut Ui) -> LangAction {
    let mut action = LangAction::None;
    ui.horizontal(|ui| {
        if ui
            .add(
                egui::Button::new(RichText::new("←").color(theme::text_secondary()))
                    .fill(Color32::TRANSPARENT),
            )
            .clicked()
        {
            action = LangAction::Back;
        }
        ui.label(
            RichText::new("Pilih bahasa tujuan")
                .strong()
                .size(14.5)
                .color(theme::text()),
        );
    });
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("lang-grid")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (index, (code, label)) in shortcut_core::prompts::LANGUAGES.iter().enumerate() {
                    if ui
                        .add_sized(
                            [ui.available_width() / 2.0 - 8.0, 38.0],
                            egui::Button::new(RichText::new(*label).color(theme::text()))
                                .fill(theme::raised()),
                        )
                        .clicked()
                    {
                        action = LangAction::Pick(code);
                    }
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
    });
    action
}

pub fn show_texture(
    ui: &mut Ui,
    texture: &egui::TextureHandle,
    max_size: egui::Vec2,
    corner: f32,
) -> egui::Response {
    let size = texture.resolution_vec2();
    let scale = (max_size.x / size.x.max(1.0))
        .min(max_size.y / size.y.max(1.0))
        .min(1.0);
    let size = size * scale;
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, corner, theme::inset());
    painter.image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    response
}

pub fn toast_overlay(ui: &mut Ui, toast: &Option<Toast>) {
    let Some(toast) = toast else {
        return;
    };
    let color = if toast.error {
        theme::danger()
    } else {
        theme::accent_hover()
    };
    egui::Area::new(Id::unique("shortcut-toast"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -14.0])
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::raised())
                .stroke(egui::Stroke::new(1.0, theme::border_strong()))
                .corner_radius(255)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.label(RichText::new(&toast.message).size(13.0).color(color));
                });
        });
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(theme::raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(255)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(color));
        });
}

pub fn key_capture_text(hotkey: &str) -> String {
    hotkey
        .replace("CommandOrControl", "Ctrl")
        .replace("Control", "Ctrl")
}
