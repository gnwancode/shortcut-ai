//! Lightweight Markdown renderer for egui (headings, lists, code blocks,
//! inline bold/code/links).

use egui::{Color32, RichText, Stroke, Ui};

use crate::theme::{
    ACCENT, ACCENT_HOVER, BORDER, ELEVATED, INSET, TEXT, TEXT_SECONDARY, TEXT_TERTIARY,
};

pub fn render(ui: &mut Ui, text: &str) {
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<&str> = Vec::new();
    let mut table_rows: Vec<String> = Vec::new();

    for line in text.lines() {
        let trimmed_start = line.trim_start();
        if trimmed_start.starts_with("```") {
            if !table_rows.is_empty() {
                render_table(ui, &table_rows);
                table_rows.clear();
            }
            if in_code {
                render_code_block(ui, &code_lang, &code_lines.join("\n"));
                code_lines.clear();
                in_code = false;
                code_lang.clear();
            } else {
                in_code = true;
                code_lang = trimmed_start.trim_start_matches("```").trim().to_string();
            }
            continue;
        }
        if in_code {
            code_lines.push(line);
            continue;
        }
        if is_table_row(line) {
            table_rows.push(line.trim().to_string());
            continue;
        }
        if !table_rows.is_empty() {
            render_table(ui, &table_rows);
            table_rows.clear();
        }
        render_line(ui, line);
    }
    if !table_rows.is_empty() {
        render_table(ui, &table_rows);
    }

    if in_code && !code_lines.is_empty() {
        render_code_block(ui, &code_lang, &code_lines.join("\n"));
    }
}

fn is_table_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.len() > 2
        && trimmed.starts_with('|')
        && trimmed.ends_with('|')
        && trimmed[1..trimmed.len() - 1].contains('|')
}

fn is_table_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let trimmed = cell.trim_matches(':');
            trimmed.len() >= 3 && trimmed.chars().all(|ch| ch == '-')
        })
}

fn render_table(ui: &mut Ui, rows: &[String]) {
    let parsed: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            row.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_string())
                .collect()
        })
        .filter(|cells: &Vec<String>| !is_table_separator(cells))
        .collect();
    if parsed.is_empty() {
        return;
    }
    let columns = parsed.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let grid_id = ui.next_auto_id();
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(ELEVATED)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(8)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(("table-scroll", grid_id))
                .show(ui, |ui| {
                    egui::Grid::new(grid_id)
                        .num_columns(columns)
                        .spacing([18.0, 6.0])
                        .striped(true)
                        .show(ui, |ui| {
                            for (row_index, cells) in parsed.iter().enumerate() {
                                for column in 0..columns {
                                    let cell = cells.get(column).map(String::as_str).unwrap_or("");
                                    let text = if row_index == 0 {
                                        RichText::new(cell).strong().color(TEXT)
                                    } else {
                                        RichText::new(cell).color(TEXT_SECONDARY)
                                    };
                                    ui.add(egui::Label::new(text).wrap());
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    ui.add_space(4.0);
}

fn render_line(ui: &mut Ui, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        ui.add_space(6.0);
        return;
    }

    if matches!(trimmed, "---" | "***" | "___") {
        ui.separator();
        return;
    }

    if let Some(rest) = trimmed.strip_prefix("#### ") {
        ui.add_space(4.0);
        ui.add(egui::Label::new(
            RichText::new(rest).strong().size(13.0).color(TEXT),
        ));
        return;
    }
    if let Some(rest) = trimmed.strip_prefix("### ") {
        ui.add_space(6.0);
        ui.add(egui::Label::new(
            RichText::new(rest).strong().size(14.5).color(TEXT),
        ));
        return;
    }
    if let Some(rest) = trimmed.strip_prefix("## ") {
        ui.add_space(8.0);
        ui.add(egui::Label::new(
            RichText::new(rest).strong().size(16.5).color(TEXT),
        ));
        return;
    }
    if let Some(rest) = trimmed.strip_prefix("# ") {
        ui.add_space(8.0);
        ui.add(egui::Label::new(
            RichText::new(rest).strong().size(19.0).color(TEXT),
        ));
        return;
    }

    if let Some(rest) = trimmed
        .strip_prefix("> ")
        .or_else(|| trimmed.strip_prefix('>'))
    {
        egui::Frame::new()
            .fill(ELEVATED)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(rest.trim()).italics().color(TEXT_SECONDARY))
                        .selectable(true),
                );
            });
        ui.add_space(4.0);
        return;
    }

    if let Some((checked, rest)) = trimmed
        .strip_prefix("- [x] ")
        .or_else(|| trimmed.strip_prefix("- [X] "))
        .map(|rest| (true, rest))
        .or_else(|| trimmed.strip_prefix("- [ ] ").map(|rest| (false, rest)))
    {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(
                RichText::new(if checked { "☑" } else { "☐" }).color(if checked {
                    ACCENT
                } else {
                    TEXT_TERTIARY
                }),
            );
            ui.add_space(6.0);
            render_inline(ui, rest);
        });
        return;
    }

    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("• "))
    {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new("•").color(ACCENT));
            ui.add_space(6.0);
            render_inline(ui, rest);
        });
        return;
    }

    if let Some(dot) = trimmed.find(". ") {
        if dot > 0 && trimmed[..dot].chars().all(|c| c.is_ascii_digit()) {
            let marker = &trimmed[..dot + 1];
            let rest = &trimmed[dot + 2..];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new(marker).color(TEXT_TERTIARY));
                ui.add_space(6.0);
                render_inline(ui, rest);
            });
            return;
        }
    }

    ui.horizontal_wrapped(|ui| {
        render_inline(ui, trimmed);
    });
}

fn render_code_block(ui: &mut Ui, lang: &str, code: &str) {
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(INSET)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let label = if lang.is_empty() { "code" } else { lang };
                ui.label(RichText::new(label).size(11.0).color(TEXT_TERTIARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Salin").size(11.0))
                                .fill(Color32::TRANSPARENT),
                        )
                        .clicked()
                    {
                        let _ = crate::clipboard::copy_text(code);
                    }
                });
            });
            ui.add(
                egui::Label::new(RichText::new(code).monospace().size(12.0).color(TEXT))
                    .selectable(true),
            );
        });
    ui.add_space(4.0);
}

#[derive(Debug)]
enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    Strike(String),
    Code(String),
    Link(String, String),
}

fn parse_inline(input: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut rest = input;
    let mut plain = String::new();

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Bold(after[..end].to_string()));
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("~~") {
            if let Some(end) = after.find("~~") {
                if end > 0 {
                    if !plain.is_empty() {
                        spans.push(Span::Text(std::mem::take(&mut plain)));
                    }
                    spans.push(Span::Strike(after[..end].to_string()));
                    rest = &after[end + 2..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix('*') {
            if let Some(end) = after.find('*') {
                if end > 0 && !after.starts_with('*') {
                    if !plain.is_empty() {
                        spans.push(Span::Text(std::mem::take(&mut plain)));
                    }
                    spans.push(Span::Italic(after[..end].to_string()));
                    rest = &after[end + 1..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                if !plain.is_empty() {
                    spans.push(Span::Text(std::mem::take(&mut plain)));
                }
                spans.push(Span::Code(after[..end].to_string()));
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[') {
            if let Some(close) = after.find("](") {
                let label = &after[..close];
                let url_rest = &after[close + 2..];
                if let Some(end) = url_rest.find(')') {
                    let url = &url_rest[..end];
                    if url.starts_with("http://")
                        || url.starts_with("https://")
                        || url.starts_with("mailto:")
                    {
                        if !plain.is_empty() {
                            spans.push(Span::Text(std::mem::take(&mut plain)));
                        }
                        spans.push(Span::Link(label.to_string(), url.to_string()));
                        rest = &url_rest[end + 1..];
                        continue;
                    }
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !plain.is_empty() {
        spans.push(Span::Text(plain));
    }
    spans
}

fn render_inline(ui: &mut Ui, text: &str) {
    let spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    for span in parse_inline(text) {
        match span {
            Span::Text(value) => {
                ui.add(egui::Label::new(RichText::new(value).color(TEXT)).selectable(true));
            }
            Span::Bold(value) => {
                ui.add(
                    egui::Label::new(RichText::new(value).strong().color(TEXT)).selectable(true),
                );
            }
            Span::Italic(value) => {
                ui.add(
                    egui::Label::new(RichText::new(value).italics().color(TEXT)).selectable(true),
                );
            }
            Span::Strike(value) => {
                ui.add(
                    egui::Label::new(RichText::new(value).strikethrough().color(TEXT_SECONDARY))
                        .selectable(true),
                );
            }
            Span::Code(value) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .monospace()
                            .color(ACCENT_HOVER)
                            .background_color(INSET),
                    )
                    .selectable(true),
                );
            }
            Span::Link(label, url) => {
                let response = ui.add(
                    egui::Label::new(RichText::new(label).color(ACCENT_HOVER).underline())
                        .sense(egui::Sense::click()),
                );
                if response.clicked() {
                    crate::platform::open_external(&url);
                }
                response.on_hover_text(url);
            }
        }
    }
    ui.spacing_mut().item_spacing.x = spacing;
}
