use egui::{Color32, Key, RichText, Ui};

use crate::app::{DesktopApp, ScreenPhase};
use crate::theme;
use crate::ui_widgets::{self, LangAction};

impl DesktopApp {
    pub(crate) fn draw_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if !self.screen.capture_excluded {
            if let Some(hwnd) = crate::platform::find_window(std::process::id(), "layar") {
                let skip =
                    cfg!(debug_assertions) && std::env::var_os("SHORTCUT_AI_SKIP_WDA").is_some();
                if !skip {
                    crate::platform::exclude_from_capture(hwnd);
                }
                self.screen.capture_excluded = true;
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                let (app_name, title) = match &self.screen.phase {
                    ScreenPhase::Loading {
                        app_name, title, ..
                    } => (app_name.clone(), title.clone()),
                    ScreenPhase::Ready => self
                        .screen
                        .capture
                        .as_ref()
                        .map(|capture| {
                            (
                                capture.context.app_name.clone(),
                                capture.context.title.clone(),
                            )
                        })
                        .unwrap_or_default(),
                    ScreenPhase::Denied { app_name, .. } => (app_name.clone(), String::new()),
                    ScreenPhase::Error(_) => ("Layar".to_string(), String::new()),
                };

                ui_widgets::title_bar(ui, format!("● {app_name}"), |ui| {
                    ui_widgets::close_button(ui);
                });
                if !title.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&title)
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        );
                    });
                    ui.separator();
                }

                let body_margin = egui::Margin {
                    left: 16,
                    right: 16,
                    top: 10,
                    bottom: 14,
                };

                if self.screen.lang_open {
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.screen.lang_open = false;
                        self.screen.pending_action = None;
                        return;
                    }
                    egui::Frame::new().inner_margin(body_margin).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        if let Some(action) = &self.screen.pending_action {
                            ui.label(
                                RichText::new(format!("{} — pilih bahasa", action.name))
                                    .size(13.0)
                                    .color(theme::text_secondary()),
                            );
                        }
                        match ui_widgets::language_picker(ui) {
                            LangAction::Pick(code) => {
                                let action = self.screen.pending_action.take();
                                self.screen.lang_open = false;
                                if let Some(action) = action {
                                    self.execute_screen_action(
                                        &ctx,
                                        &action,
                                        None,
                                        Some(code.to_string()),
                                    );
                                }
                            }
                            LangAction::Back => {
                                self.screen.lang_open = false;
                                self.screen.pending_action = None;
                            }
                            LangAction::None => {}
                        }
                    });
                    return;
                }

                if ui.input(|i| i.viewport().focused).unwrap_or(false)
                    && ui.input(|i| i.key_pressed(Key::Escape))
                {
                    self.screen.open = false;
                    return;
                }

                let phase = match &self.screen.phase {
                    ScreenPhase::Loading {
                        app,
                        app_name,
                        title,
                    } => ScreenPhase::Loading {
                        app: app.clone(),
                        app_name: app_name.clone(),
                        title: title.clone(),
                    },
                    ScreenPhase::Ready => ScreenPhase::Ready,
                    ScreenPhase::Denied { app, app_name } => ScreenPhase::Denied {
                        app: app.clone(),
                        app_name: app_name.clone(),
                    },
                    ScreenPhase::Error(message) => ScreenPhase::Error(message.clone()),
                };
                egui::Frame::new().inner_margin(body_margin).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    match &phase {
                        ScreenPhase::Loading { .. } => {
                            ui.add_space(10.0);
                            ui.spinner();
                            ui.label(
                                RichText::new("Membaca konteks layar…")
                                    .size(13.0)
                                    .color(theme::text_tertiary()),
                            );
                            ui.add_space(10.0);
                            for width in [0.9_f32, 0.7, 0.8, 0.55] {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width() * width, 10.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(rect, 5.0, theme::raised());
                            }
                        }
                        ScreenPhase::Denied { app, app_name } => {
                            ui.add_space(22.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("🔒").size(26.0));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{} dikecualikan dari pembacaan layar.",
                                            app_name.if_empty(app)
                                        ))
                                        .size(13.0)
                                        .color(theme::text_secondary()),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if ui.button("Buka Pengaturan").clicked() {
                                        self.screen.open = false;
                                        self.open_settings(
                                            crate::ui_settings::SettingsSection::Screen,
                                        );
                                    }
                                    if ui.button("Tutup").clicked() {
                                        self.screen.open = false;
                                    }
                                });
                            });
                        }
                        ScreenPhase::Error(message) => {
                            ui.add_space(22.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("⚠️").size(26.0));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(message)
                                            .size(13.0)
                                            .color(theme::text_secondary()),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                if ui.add(theme::accent_button("Coba lagi")).clicked() {
                                    self.retry_screen(&ctx);
                                }
                                if ui.button("Tutup").clicked() {
                                    self.screen.open = false;
                                }
                            });
                        }
                        ScreenPhase::Ready => {
                            self.draw_screen_ready(ui, &ctx);
                        }
                    }

                    if let Some(toast) = &self.toast {
                        ui.label(
                            RichText::new(&toast.message)
                                .size(12.5)
                                .color(if toast.error {
                                    theme::danger()
                                } else {
                                    theme::accent_hover()
                                }),
                        );
                    }
                });
            });
    }

    fn draw_screen_ready(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(capture) = self.screen.capture.clone() else {
            return;
        };
        let context = capture.context.clone();

        egui::Frame::new()
            .fill(theme::elevated())
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(texture) = &self.screen.thumb_texture {
                        ui_widgets::show_texture(ui, texture, egui::vec2(72.0, 72.0), 8.0);
                    }
                    ui.vertical(|ui| {
                        let source = match context.text_source.as_str() {
                            "uia" => "Teks aplikasi",
                            "ocr" => "Teks gambar (OCR)",
                            _ => "Teks tidak tersedia",
                        };
                        ui.horizontal(|ui| {
                            ui_widgets::pill(ui, source, theme::text_secondary());
                            ui.label(
                                RichText::new(format!(
                                    "{} karakter",
                                    context.visible_text.chars().count()
                                ))
                                .size(12.0)
                                .color(theme::text_tertiary()),
                            );
                        });
                        if context.redactions > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "{} data sensitif disamarkan",
                                    context.redactions
                                ))
                                .size(12.0)
                                .color(theme::accent()),
                            );
                        }
                        ui.horizontal(|ui| {
                            let mut include = self.screen.include_image;
                            let has_image = capture.image.is_some();
                            if ui
                                .add_enabled(
                                    has_image,
                                    egui::Checkbox::new(&mut include, "Sertakan gambar"),
                                )
                                .changed()
                            {
                                self.screen.include_image = include;
                            }
                            let can_copy = !context.visible_text.trim().is_empty();
                            if ui
                                .add_enabled(can_copy, egui::Button::new("Salin teks"))
                                .clicked()
                            {
                                match crate::capture::copy_screen_text(&capture) {
                                    Ok(count) => {
                                        self.screen.status_message = Some((
                                            format!("{count} karakter disalin"),
                                            std::time::Instant::now(),
                                        ));
                                    }
                                    Err(error) => {
                                        self.screen.status_message =
                                            Some((error, std::time::Instant::now()));
                                    }
                                }
                            }
                        });
                    });
                });
            });

        egui::Frame::new()
            .fill(theme::inset())
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .corner_radius(8)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("screen-preview")
                    .max_height(92.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let preview = context.visible_text.trim();
                        let text = if preview.is_empty() {
                            "Tidak ada teks yang bisa dibaca. Coba aksi berbasis gambar."
                        } else {
                            preview
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .size(12.5)
                                    .color(theme::text_secondary()),
                            )
                            .selectable(true),
                        );
                    });
            });

        let actions = self.screen.actions.clone();
        let has_image = capture.image.is_some();
        let ask_id = egui::Id::unique("screen_ask_input");
        let ask_focused = ui.ctx().memory(|memory| memory.focused() == Some(ask_id));
        if !ask_focused {
            let number_keys = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
                Key::Num9,
            ];
            for (index, key) in number_keys.iter().enumerate() {
                if ui.input(|i| i.key_pressed(*key)) {
                    if let Some(action) = actions.get(index).cloned() {
                        if !(action.needs_vision && !has_image) {
                            self.trigger_screen_action(ctx, action);
                        }
                    }
                    break;
                }
            }
            if ui.input(|i| i.key_pressed(Key::Slash)) {
                ui.memory_mut(|memory| memory.request_focus(ask_id));
            }
        }

        // Reserve room for the ask row and the privacy/deny footer so the
        // action list scrolls instead of pushing them out of the capsule.
        let actions_max_height = (ui.available_height() - 136.0).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("screen-actions")
            .max_height(actions_max_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, action) in actions.iter().enumerate() {
                    let disabled = action.needs_vision && !has_image;
                    let description = if action.needs_vision {
                        format!("{} · Perlu gambar", action.description)
                    } else {
                        action.description.clone()
                    };
                    let interaction = if disabled {
                        egui::Sense::hover()
                    } else {
                        egui::Sense::click()
                    };
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 52.0),
                        egui::Sense::hover(),
                    );
                    if !disabled && ui.rect_contains_pointer(rect) {
                        ui.painter().rect_filled(rect, 9.0, theme::hover());
                    }
                    let color = if disabled {
                        theme::text_tertiary()
                    } else {
                        theme::text()
                    };
                    let mut content_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.shrink2(egui::vec2(10.0, 5.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    content_ui.horizontal_centered(|ui| {
                        egui::Frame::new()
                            .fill(theme::raised())
                            .stroke(egui::Stroke::new(1.0, theme::border()))
                            .corner_radius(8)
                            .inner_margin(4)
                            .show(ui, |ui| {
                                ui.label(RichText::new(&action.icon).size(14.0));
                            });
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&action.name).strong().size(13.5).color(color),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(description)
                                        .size(12.0)
                                        .color(theme::text_tertiary()),
                                )
                                .truncate(),
                            );
                        });
                        if index < 9 {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui_widgets::pill(
                                        ui,
                                        &format!("{}", index + 1),
                                        theme::text_tertiary(),
                                    );
                                },
                            );
                        }
                    });
                    let clickable = if disabled {
                        None
                    } else {
                        Some(
                            ui.interact(
                                rect,
                                ui.scope_id().with(("screen-action", &action.id)),
                                interaction,
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand),
                        )
                    };
                    if clickable.is_some_and(|response| response.clicked()) {
                        self.trigger_screen_action(ctx, action.clone());
                    }
                }
            });

        let mut submit = false;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 54.0).max(120.0);
            let edit = egui::TextEdit::singleline(&mut self.screen.ask_input)
                .id(ask_id)
                .hint_text("Tanya tentang layar ini…  ( / )")
                .desired_width(width)
                .margin(egui::Margin::symmetric(12, 8));
            let response = ui.add(edit);
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                submit = true;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("↵").strong().color(theme::on_accent()))
                        .fill(theme::accent()),
                )
                .clicked()
            {
                submit = true;
            }
        });
        if submit {
            let prompt = self.screen.ask_input.trim().to_string();
            if !prompt.is_empty() {
                let action = actions
                    .iter()
                    .find(|action| action.id == "screen_ask")
                    .cloned()
                    .unwrap_or_else(|| shortcut_core::config::CustomPrompt {
                        id: "screen_ask".to_string(),
                        name: "Tanya Layar".to_string(),
                        icon: "❓".to_string(),
                        ..Default::default()
                    });
                self.screen.ask_input.clear();
                self.execute_screen_action(ctx, &action, Some(prompt), None);
            }
        }

        if let Some((message, _)) = &self.screen.status_message {
            ui.label(
                RichText::new(message)
                    .size(12.5)
                    .color(theme::accent_hover()),
            );
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Kecualikan aplikasi ini")
                                .size(11.5)
                                .color(theme::text_tertiary()),
                        )
                        .fill(Color32::TRANSPARENT),
                    )
                    .clicked()
                {
                    self.deny_screen_app();
                }
                ui.add(
                    egui::Label::new(
                        RichText::new("🔒 Tidak dikirim")
                            .size(11.5)
                            .color(theme::text_tertiary()),
                    )
                    .truncate(),
                )
                .on_hover_text("Tidak ada data yang dikirim sampai kamu memilih aksi");
            });
        });
    }

    fn trigger_screen_action(
        &mut self,
        ctx: &egui::Context,
        action: shortcut_core::config::CustomPrompt,
    ) {
        if shortcut_core::prompts::has_target_lang(&action) {
            self.screen.pending_action = Some(action);
            self.screen.lang_open = true;
            ctx.request_repaint();
        } else {
            self.execute_screen_action(ctx, &action, None, None);
        }
    }
}

trait IfEmpty {
    fn if_empty<'a>(&'a self, fallback: &'a str) -> &'a str;
}

impl IfEmpty for String {
    fn if_empty<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.is_empty() {
            fallback
        } else {
            self.as_str()
        }
    }
}
