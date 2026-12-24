use egui::{Color32, Key, RichText, Ui};

use crate::app::DesktopApp;
use crate::theme;
use crate::ui_widgets;

impl DesktopApp {
    pub(crate) fn draw_result(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                if ui.input(|i| i.viewport().focused).unwrap_or(false)
                    && ui.input(|i| i.key_pressed(Key::Escape))
                {
                    if self.result.streaming {
                        self.cancel_stream();
                    }
                    self.result.open = false;
                    return;
                }

                if !self.result.full_text.is_empty()
                    && ui.memory(|memory| memory.focused().is_none())
                {
                    let copy = ui.input(|i| i.modifiers.command && i.key_pressed(Key::C));
                    let export = ui.input(|i| i.modifiers.command && i.key_pressed(Key::S));
                    if copy {
                        let _ = crate::clipboard::copy_text(&self.result.full_text);
                        self.toast("Jawaban disalin", false);
                    }
                    if export {
                        self.export_result();
                    }
                }

                let title = format!(
                    "{} {}",
                    if self.result.action_icon.is_empty() {
                        "⚡"
                    } else {
                        &self.result.action_icon
                    },
                    if self.result.action_name.is_empty() {
                        "Shortcut AI"
                    } else {
                        &self.result.action_name
                    }
                );
                let label = if self.result.is_screen {
                    self.result.app_label.clone()
                } else if !self.result.provider.is_empty() {
                    format!("Provider: {}", self.result.provider)
                } else {
                    String::new()
                };
                ui_widgets::title_bar(ui, title, |ui| {
                    ui_widgets::close_button(ui);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(if self.result.pinned { "●" } else { "⌖" }).color(
                                    if self.result.pinned {
                                        theme::accent()
                                    } else {
                                        theme::text_secondary()
                                    },
                                ),
                            )
                            .fill(Color32::TRANSPARENT),
                        )
                        .on_hover_text("Sematkan jendela")
                        .clicked()
                    {
                        self.result.pinned = !self.result.pinned;
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                if self.result.pinned {
                                    egui::WindowLevel::AlwaysOnTop
                                } else {
                                    egui::WindowLevel::Normal
                                },
                            ));
                    }
                });
                if !label.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(label.trim())
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        );
                    });
                    ui.separator();
                }

                if let Some(error) = self.result.error.clone() {
                    let has_retry = self.result.request.is_some();
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(24)
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(36.0);
                                ui.label(RichText::new("⚠️").size(26.0));
                                ui.label(RichText::new("Terjadi Kesalahan").strong().size(13.5));
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&error)
                                            .size(13.0)
                                            .color(theme::text_tertiary()),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    if has_retry
                                        && ui.add(theme::accent_button("Coba lagi")).clicked()
                                    {
                                        self.retry_result(&ctx);
                                    }
                                    if ui.button("Buka Pengaturan").clicked() {
                                        self.open_settings(
                                            crate::ui_settings::SettingsSection::Providers,
                                        );
                                    }
                                    if ui.button("Tutup").clicked() {
                                        self.result.open = false;
                                    }
                                });
                            });
                        });
                } else {
                    let footer_h = if self.result.streaming || self.result.error.is_none() {
                        48.0
                    } else {
                        0.0
                    };
                    let follow_up_h = if !self.result.streaming { 54.0 } else { 0.0 };
                    // The body frame adds 12 pt vertical padding on both sides,
                    // and the separators take a few more pixels. Reserve those
                    // so the footer stays inside the viewport.
                    let body_h = (ui.available_height() - footer_h - follow_up_h - 30.0).max(90.0);

                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(18, 12))
                        .show(ui, |ui| {
                            ui.set_min_height(body_h);
                            ui.set_max_height(body_h);
                            egui::ScrollArea::vertical()
                                .id_salt(("result-body", self.result.body_id))
                                .auto_shrink([false, false])
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    if self.result.full_text.is_empty() {
                                        if self.result.streaming {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(
                                                    RichText::new("Menunggu jawaban…")
                                                        .size(13.0)
                                                        .color(theme::text_tertiary()),
                                                );
                                            });
                                        }
                                    } else {
                                        crate::markdown::render(ui, &self.result.full_text);
                                    }
                                    if self.result.streaming && !self.result.full_text.is_empty() {
                                        ui.label(
                                            RichText::new("▍").color(theme::accent()).size(13.0),
                                        );
                                    }
                                });
                        });

                    if follow_up_h > 0.0 {
                        ui.separator();
                        let mut send = false;
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            let width = (ui.available_width() - 86.0).max(120.0);
                            let edit = egui::TextEdit::singleline(&mut self.result.follow_up_input)
                                .hint_text("Tanya lanjutan…")
                                .desired_width(width)
                                .margin(egui::Margin::symmetric(12, 8));
                            let response = ui.add(edit);
                            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                send = true;
                            }
                            if ui.add(theme::accent_button("Kirim")).clicked() {
                                send = true;
                            }
                        });
                        if send {
                            self.send_follow_up(&ctx);
                        }
                    }

                    if footer_h > 0.0 {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            let elapsed = if self.result.streaming {
                                self.result.started_at.elapsed().as_secs_f32()
                            } else {
                                self.result.elapsed_secs
                            };
                            let words = self.result.full_text.split_whitespace().count();
                            let mut stats = format!("{words} kata · {:.1}s", elapsed);
                            if let Some(usage) = &self.result.usage {
                                let total = usage.prompt_tokens + usage.completion_tokens;
                                if total > 0 {
                                    if total >= 1000 {
                                        stats.push_str(&format!(
                                            " · {:.1}k token",
                                            total as f32 / 1000.0
                                        ));
                                    } else {
                                        stats.push_str(&format!(" · {total} token"));
                                    }
                                }
                                if let Some(cost) = usage.cost {
                                    if cost > 0.0 {
                                        stats.push_str(&format!(" · ${cost:.4}"));
                                    }
                                }
                            }
                            ui.label(
                                RichText::new(stats)
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.result.streaming {
                                        if ui.button("Hentikan").clicked() {
                                            self.cancel_stream();
                                        }
                                    } else {
                                        if ui
                                            .add_enabled(
                                                !self.result.full_text.is_empty(),
                                                egui::Button::new("Ekspor"),
                                            )
                                            .clicked()
                                        {
                                            self.export_result();
                                        }
                                        if ui
                                            .add_enabled(
                                                !self.result.full_text.is_empty(),
                                                egui::Button::new("Salin"),
                                            )
                                            .clicked()
                                        {
                                            let _ =
                                                crate::clipboard::copy_text(&self.result.full_text);
                                            self.toast("Jawaban disalin", false);
                                        }
                                    }
                                },
                            );
                        });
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
    }

    fn export_result(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md"])
            .add_filter("Teks", &["txt"])
            .set_file_name("shortcut-ai-result.md")
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, self.result.full_text.as_bytes()) {
            Ok(()) => self.toast(format!("Tersimpan: {}", path.display()), false),
            Err(error) => self.toast(format!("Gagal menyimpan: {error}"), true),
        }
    }
}
