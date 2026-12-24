use egui::{Key, RichText, Ui};

use crate::app::DesktopApp;
use crate::theme;
use crate::ui_widgets::{self, LangAction};

impl DesktopApp {
    pub(crate) fn draw_popup(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                let type_label = match self.popup.content_type.as_str() {
                    "code" => "💻 Kode",
                    "image" => "🖼️ Gambar",
                    _ => "📝 Teks",
                };
                ui_widgets::title_bar(ui, "⚡ Shortcut AI", |ui| {
                    ui_widgets::pill(ui, type_label, theme::text_secondary());
                    ui_widgets::close_button(ui);
                });

                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 6,
                        bottom: 12,
                    })
                    .show(ui, |ui| {
                if self.popup.lang_open {
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.popup.lang_open = false;
                        self.popup.pending_action = None;
                        return;
                    }
                    if let Some(action) = self.popup.pending_action.clone() {
                        ui.label(
                            RichText::new(format!("{} — pilih bahasa", action.name))
                                .size(13.0)
                                .color(theme::text_secondary()),
                        );
                    }
                    match ui_widgets::language_picker(ui) {
                        LangAction::Pick(code) => {
                            let action = self.popup.pending_action.take();
                            self.popup.lang_open = false;
                            if let Some(action) = action {
                                self.execute_popup_action(&ctx, &action, Some(code.to_string()), None);
                            }
                        }
                        LangAction::Back => {
                            self.popup.lang_open = false;
                            self.popup.pending_action = None;
                        }
                        LangAction::None => {}
                    }
                    return;
                }

                if self.popup.loading || self.popup.payload.is_none() {
                    ui.add_space(18.0);
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new("Membaca clipboard…")
                                .size(13.0)
                                .color(theme::text_tertiary()),
                        );
                    });
                    return;
                }

                // Drag & drop an image file directly onto the popup.
                let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
                    i.raw
                        .dropped_files
                        .iter()
                        .map(|file| file.path().to_path_buf())
                        .collect()
                });
                if let Some(path) = dropped.into_iter().next() {
                    self.load_popup_image_file(&ctx, &path);
                    self.popup.unfocused_since = None;
                }
                if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    ui.label(
                        RichText::new("Lepaskan gambar di sini untuk memuatnya…")
                            .size(13.0)
                            .color(theme::accent_hover()),
                    );
                }

                // Keyboard shortcuts (only while the popup has focus).
                let ask_id = egui::Id::unique("popup_ask_input");
                let ask_focused = ui.ctx().memory(|memory| memory.focused() == Some(ask_id));
                if !ask_focused {
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.popup.open = false;
                        return;
                    }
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
                            if let Some(action) = self.popup.actions.get(index).cloned() {
                                self.trigger_popup_action(&ctx, action);
                            }
                            break;
                        }
                    }
                    if ui.input(|i| i.key_pressed(Key::Slash)) {
                        ui.memory_mut(|memory| memory.request_focus(ask_id));
                    }
                } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                    ui.memory_mut(|memory| memory.stop_text_input());
                }

                let payload = self.popup.payload.clone().unwrap_or_default();
                let preview: String = payload
                    .text
                    .replace('\n', " ")
                    .chars()
                    .take(72)
                    .collect();
                let preview = if payload.text.trim().is_empty() && !payload.has_image {
                    "Belum ada teks. Pilih gambar atau ketik pertanyaan.".to_string()
                } else if payload.text.chars().count() > 72 {
                    format!("{preview}…")
                } else {
                    preview
                };

                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if payload.has_image
                            && ui
                                .small_button("✕")
                                .on_hover_text("Hapus gambar")
                                .clicked()
                        {
                            self.clear_popup_image(&ctx);
                        }
                        if ui
                            .small_button("Gambar")
                            .on_hover_text("Pilih file gambar")
                            .clicked()
                        {
                            self.pick_popup_image(&ctx);
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(preview).size(13.0).color(theme::text_tertiary()),
                            )
                            .truncate(),
                        );
                    });
                });

                if payload.has_image {
                    if let Some(texture) = &self.popup.image_texture {
                        let texture = texture.clone();
                        egui::Frame::new()
                            .fill(theme::elevated())
                            .stroke(egui::Stroke::new(1.0, theme::border()))
                            .corner_radius(10)
                            .inner_margin(8)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui_widgets::show_texture(ui, &texture, egui::vec2(64.0, 64.0), 8.0);
                                    let approx_kb = (payload.image_base64.as_ref().map(|b| b.len()).unwrap_or(0) * 3 / 4) / 1024;
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · ~{} KB",
                                            payload.image_mime_type.as_deref().unwrap_or("image/png"),
                                            approx_kb
                                        ))
                                        .size(12.5)
                                        .color(theme::text_tertiary()),
                                    );
                                });
                            });
                    }
                }

                let onboarded = self.core.config.settings().onboarded;
                if !onboarded {
                    egui::Frame::new()
                        .fill(theme::elevated())
                        .stroke(egui::Stroke::new(1.0, theme::accent_border()))
                        .corner_radius(12)
                        .inner_margin(14)
                        .show(ui, |ui| {
                            ui.label(RichText::new("⚡ Siapkan Shortcut AI").strong().size(14.0));
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("Pilih provider dan masukkan kunci API. Setelah itu, sorot teks atau baca layar dan pilih aksi.")
                                    .size(13.0)
                                    .color(theme::text_secondary()),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(theme::accent_button("Atur provider"))
                                    .clicked()
                                {
                                    self.popup.open = false;
                                    self.open_settings(crate::ui_settings::SettingsSection::Providers);
                                }
                                if ui.button("Nanti saja").clicked() {
                                    let _ = self.apply_settings_patch(serde_json::json!({"onboarded": true}));
                                }
                            });
                        });
                    return;
                }

                // Actions list
                let actions = self.popup.actions.clone();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (index, action) in actions.iter().enumerate() {
                            let number = if index < 9 {
                                format!("{}", index + 1)
                            } else {
                                String::new()
                            };
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 52.0),
                                egui::Sense::hover(),
                            );
                            if ui.rect_contains_pointer(rect) {
                                ui.painter().rect_filled(rect, 9.0, theme::hover());
                            }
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
                                            RichText::new(&action.name).strong().size(13.5),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&action.description)
                                                .size(12.0)
                                                .color(theme::text_tertiary()),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !number.is_empty() {
                                            ui_widgets::pill(ui, &number, theme::text_tertiary());
                                        }
                                    },
                                );
                            });
                            // Register the click target after the row's children
                            // so clicking the icon or labels still triggers the row.
                            let response = ui
                                .interact(
                                    rect,
                                    ui.scope_id().with(("popup-action", index)),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if response.clicked() {
                                self.trigger_popup_action(&ctx, action.clone());
                            }
                        }
                    });

                // Ask AI input
                let mut submit = false;
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 54.0).max(120.0);
                    let edit = egui::TextEdit::singleline(&mut self.popup.ask_input)
                        .id(ask_id)
                        .hint_text("Tanya AI…  ( / )")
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
                        .on_hover_text("Kirim (Enter)")
                        .clicked()
                    {
                        submit = true;
                    }
                });
                if submit {
                    let prompt = self.popup.ask_input.trim().to_string();
                    if !prompt.is_empty() {
                        self.execute_ask_ai(&ctx, prompt);
                    }
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut auto_paste = self.popup.auto_paste;
                        if ui
                            .checkbox(
                                &mut auto_paste,
                                RichText::new("Tempel otomatis").size(12.0),
                            )
                            .changed()
                        {
                            self.popup.auto_paste = auto_paste;
                            let _ = self
                                .apply_settings_patch(serde_json::json!({"auto_paste": auto_paste}));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new("1–9 aksi · / tanya · Esc tutup")
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        );
                    });
                });

                if let Some(toast) = &self.toast {
                    ui.label(
                        RichText::new(&toast.message)
                            .size(12.5)
                            .color(if toast.error { theme::danger() } else { theme::accent_hover() }),
                    );
                }
                    });
            });

        // Auto-hide when the popup loses focus and the pointer is outside.
        // Ignore the brief startup window before the viewport gains focus for
        // the first time — otherwise a freshly opened popup can close itself.
        let focused = ui.input(|i| i.viewport().focused).unwrap_or(true);
        let pointer_inside = ui.rect_contains_pointer(ui.max_rect());
        if focused {
            self.popup.ever_focused = true;
            self.popup.unfocused_since = None;
        } else if self.popup.lang_open || !self.popup.ever_focused || pointer_inside {
            self.popup.unfocused_since = None;
        } else {
            let since = *self
                .popup
                .unfocused_since
                .get_or_insert_with(std::time::Instant::now);
            if since.elapsed().as_millis() > 350 {
                self.popup.open = false;
            }
        }
    }

    fn trigger_popup_action(
        &mut self,
        ctx: &egui::Context,
        action: shortcut_core::actions::ActionInfo,
    ) {
        if action.has_target_lang {
            self.popup.pending_action = Some(action);
            self.popup.lang_open = true;
            ctx.request_repaint();
        } else {
            self.execute_popup_action(ctx, &action, None, None);
        }
    }

    fn pick_popup_image(&mut self, ctx: &egui::Context) {
        let selected = rfd::FileDialog::new()
            .add_filter("Gambar", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
            .pick_file();
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.popup.unfocused_since = None;
        self.popup.ever_focused = false;
        let Some(path) = selected else {
            return;
        };
        self.load_popup_image_file(ctx, &path);
    }

    fn load_popup_image_file(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        if !path.is_file() {
            return;
        }
        if std::fs::metadata(path)
            .map(|meta| meta.len() > 8 * 1024 * 1024)
            .unwrap_or(false)
        {
            self.toast("Gambar terlalu besar (maks 8 MB)", true);
            return;
        }
        match image::open(path) {
            Ok(image) => {
                if let Some((base64, mime)) = crate::clipboard::encode_dynamic(image) {
                    let mut payload = self.popup.payload.clone().unwrap_or_default();
                    payload.image_base64 = Some(base64);
                    payload.image_mime_type = Some(mime);
                    payload.has_image = true;
                    self.popup.image_texture = payload
                        .image_base64
                        .as_deref()
                        .and_then(|b64| theme::texture_from_base64(ctx, b64, "popup-image"));
                    let detected = self.core.detect(&payload.text, true);
                    self.popup.actions = detected.available_actions;
                    self.popup.content_type = detected.content_type;
                    self.popup.payload = Some(payload);
                } else {
                    self.toast("Gambar tidak bisa dikodekan", true);
                }
            }
            Err(error) => self.toast(format!("Gagal membaca gambar: {error}"), true),
        }
    }

    fn clear_popup_image(&mut self, _ctx: &egui::Context) {
        self.popup.image_texture = None;
        if let Some(payload) = &mut self.popup.payload {
            payload.image_base64 = None;
            payload.image_mime_type = None;
            payload.has_image = false;
            let detected = self.core.detect(&payload.text, false);
            self.popup.actions = detected.available_actions;
            self.popup.content_type = detected.content_type;
        }
    }
}
