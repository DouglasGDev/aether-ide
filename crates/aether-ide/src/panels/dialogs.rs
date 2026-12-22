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
