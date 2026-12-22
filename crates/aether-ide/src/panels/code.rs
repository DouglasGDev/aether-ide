//! A janela de código: o generado do projeto e o buffer de handlers.

use crate::*;

impl AetherIde {
    /// A janela de código gerado e do buffer de handlers, com o salvamento em disco.
    pub(crate) fn draw_code_window(&mut self, ctx: &egui::Context) {
        if self.code_window {
            let mut open = true;
            egui::Window::new(format!("Código — {}", self.doc.name))
                .id(egui::Id::new("code_window"))
                .default_size([680.0, 480.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.code_tab == CodeTab::Handlers,
                                "handlers.rs · código do app",
                            )
                            .clicked()
                        {
                            self.code_tab = CodeTab::Handlers;
                            self.load_handlers();
                        }
                        if ui
                            .selectable_label(self.code_tab == CodeTab::Ui, "ui.rs · gerado")
                            .clicked()
                        {
                            self.code_tab = CodeTab::Ui;
                        }
                        if ui
                            .selectable_label(self.code_tab == CodeTab::Theme, "theme.rs · gerado")
                            .clicked()
                        {
                            self.code_tab = CodeTab::Theme;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.code_tab == CodeTab::Handlers {
                                if ui
                                    .add_enabled(
                                        self.handlers_dirty,
                                        egui::Button::new("Salvar handlers.rs"),
                                    )
                                    .on_hover_text(
                                        "Mescla os stubs novos e escreve no projeto gerado",
                                    )
                                    .clicked()
                                {
                                    self.save_handlers();
                                }
                                if self.handlers_dirty {
                                    ui.label(
                                        egui::RichText::new("alterado")
                                            .size(11.0)
                                            .color(design::ACCENT),
                                    );
                                }
                            }
                        });
                    });
                    ui.separator();
                    match self.code_tab {
                        CodeTab::Ui | CodeTab::Theme => {
                            let source = if self.code_tab == CodeTab::Theme {
                                aether_codegen::theme_source(&self.doc)
                            } else {
                                aether_codegen::ui_source(&self.doc)
                            };
                            egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.monospace(source);
                                });
                        }
                        CodeTab::Handlers => {
                            let mut text = self.handlers_buffer.clone().unwrap_or_default();
                            let jump = self.jump_fn.take();
                            let mut changed_now = false;
                            egui::ScrollArea::vertical()
                                .id_salt("handlers_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let line_h = ui.text_style_height(&egui::TextStyle::Monospace);
                                    let response = ui.add(
                                        egui::TextEdit::multiline(&mut text)
                                            .code_editor()
                                            .interactive(true),
                                    );
                                    changed_now = response.changed();
                                    if let Some(target) = jump {
                                        response.request_focus();
                                        let needle = format!("fn {target}(");
                                        if let Some(index) =
                                            text.lines().position(|line| line.contains(&needle))
                                        {
                                            let y = response.rect.min.y
                                                + (index as f32 - 2.0).max(0.0) * line_h;
                                            ui.scroll_to_rect(
                                                egui::Rect::from_min_size(
                                                    egui::pos2(response.rect.min.x, y),
                                                    egui::vec2(response.rect.width(), line_h * 6.0),
                                                ),
                                                None,
                                            );
                                        }
                                    }
                                });
                            if changed_now {
                                self.handlers_buffer = Some(text);
                                self.handlers_dirty = true;
                            } else if self.handlers_buffer.is_none() {
                                self.handlers_buffer = Some(text);
                            }
                        }
                    }
                });
            self.code_window = open;
        }
    }
}
