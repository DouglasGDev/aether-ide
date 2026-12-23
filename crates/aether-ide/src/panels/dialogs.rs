//! Os diálogos modais do IDE: novo projeto sujo e as opções.

use crate::*;

impl AetherIde {
    /// O pedido de confirmação antes de perder as alterações do projeto.
    pub(crate) fn draw_confirm_new(&mut self, ctx: &egui::Context) {
        if self.confirm_new {
            egui::Window::new("Descartar alterações?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("Há alterações não salvas no projeto aberto.")
                            .size(12.5)
                            .color(TEXT),
                    );
                    panel::footer(ui, |ui| {
                        if ui.button("Descartar e criar novo").clicked() {
                            self.new_document();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.confirm_new = false;
                        }
                    });
                });
        }
    }

    /// O pedido de confirmação antes de gravar na tabela. Só aparece quando o ensaio
    /// achou linha para remover: atualizar e inserir não perde nada, remover apaga.
    pub(crate) fn draw_confirm_gravar(&mut self, ctx: &egui::Context) {
        let Some((nome, _, plano)) = self.confirm_gravar.clone() else {
            return;
        };
        egui::Window::new("Gravar na tabela?")
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "A tabela «{}» vai ficar igual à fonte «{}».",
                        plano.tabela, nome
                    ))
                    .size(12.5)
                    .color(TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "O ensaio contou: {} {} atualizada, {} {} nova, {} {} removida.",
                        plano.atualizadas,
                        panel::plural(plano.atualizadas, "linha", "linhas"),
                        plano.inseridas,
                        panel::plural(plano.inseridas, "linha", "linhas"),
                        plano.removidas,
                        panel::plural(plano.removidas, "linha", "linhas"),
                    ))
                    .size(12.5)
                    .weak()
                    .color(TEXT),
                );
                ui.label(
                    RichText::new("Remover apaga do banco — não há desfazer.")
                        .size(12.5)
                        .weak()
                        .color(TEXT),
                );
                panel::footer(ui, |ui| {
                    if ui.button("Gravar").clicked() {
                        self.gravar_confirmada();
                    }
                    if ui.button("Cancelar").clicked() {
                        self.confirm_gravar = None;
                    }
                });
            });
    }

    /// As opções do IDE: grade, encaixe e o que a prancheta mostra.
    pub(crate) fn draw_options(&mut self, ctx: &egui::Context) {
        if self.options_window {
            let mut open = true;
            egui::Window::new("Opções do IDE")
                .id(egui::Id::new("ide_options"))
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    panel::group(
                        ui,
                        "Prancheta",
                        Some("valem para todas as telas e ficam salvas entre sessões"),
                        |ui| {
                            if ui
                                .checkbox(&mut self.options.show_grid, "Mostrar grid de pontos")
                                .changed()
                            {
                                let _ = save_options(&self.options);
                            }
                            if ui
                                .checkbox(&mut self.options.snap, "Snap ao mover/redimensionar")
                                .changed()
                            {
                                let _ = save_options(&self.options);
                            }
                            ui.add_enabled_ui(self.options.snap, |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.options.snap_px, 2.0..=32.0)
                                            .suffix(" px"),
                                    )
                                    .changed()
                                {
                                    self.options.snap_px =
                                        (self.options.snap_px * 2.0).round() / 2.0;
                                    let _ = save_options(&self.options);
                                }
                            });
                            if ui
                                .checkbox(
                                    &mut self.options.show_tab_order,
                                    "Mostrar ordem de tabulação no canvas",
                                )
                                .on_hover_text(
                                    "Numera os componentes que recebem foco na ordem do Tab",
                                )
                                .changed()
                            {
                                let _ = save_options(&self.options);
                            }
                        },
                    );
                    panel::footer(ui, |ui| {
                        if ui
                            .button("Restaurar padrões")
                            .on_hover_text(options_path().display().to_string())
                            .clicked()
                        {
                            self.options = IdeOptions::default();
                            let _ = save_options(&self.options);
                        }
                    });
                });
            self.options_window = open;
        }
    }
}
