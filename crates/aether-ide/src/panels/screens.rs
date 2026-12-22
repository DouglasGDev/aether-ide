//! As abas de tela e as janelas que pertencem ao projeto.

use crate::*;

impl AetherIde {
    /// Abas de tela no topo da prancheta: trocar, criar, renomear, duplicar,
    /// remover e escolher a inicial. A estrela marca a tela que abre o app.
    pub(crate) fn draw_screen_tabs(&mut self, ui: &mut egui::Ui) -> Option<ScreenAction> {
        let mut pedida: Option<ScreenAction> = None;
        let telas: Vec<(String, bool)> = self
            .project
            .screens
            .iter()
            .map(|s| (s.name.clone(), self.project.is_start(&s.name)))
            .collect();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            for (nome, inicial) in telas {
                let ativa = self.screen_active == nome;
                let sucio = self.screen_is_dirty(&nome);
                let sinal = if inicial { "* " } else { "" };
                let ponto = if sucio { " ." } else { "" };
                let arquivo = self.screen_file(&nome);
                let resp = ui.add_sized(
                    [64.0_f32.max(nome.len() as f32 * 6.4 + 18.0), 22.0],
                    egui::SelectableLabel::new(
                        ativa,
                        RichText::new(format!("{sinal}{nome}{ponto}")).size(12.5),
                    ),
                );
                resp.clone().on_hover_text(format!(
                    "{nome} · {arquivo}{} · botão direito para o resto",
                    if inicial { " · tela inicial" } else { "" }
                ));
                if resp.clicked() && !ativa {
                    pedida = Some(ScreenAction::Select(nome.clone()));
                }
                let alvo = nome.clone();
                resp.context_menu(|ui| {
                    if ui.button("Editar").clicked() {
                        pedida = Some(ScreenAction::Select(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Renomear…").clicked() {
                        pedida = Some(ScreenAction::Rename(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Duplicar").clicked() {
                        pedida = Some(ScreenAction::Duplicate(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Definir como inicial").clicked() {
                        pedida = Some(ScreenAction::SetStart(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Remover do projeto…").clicked() {
                        pedida = Some(ScreenAction::Delete(alvo.clone()));
                        ui.close_menu();
                    }
                });
            }
        });
        if ui
            .button("+")
            .on_hover_text("Nova tela (form) no projeto · Ctrl+S grava o arquivo")
            .clicked()
        {
            pedida = Some(ScreenAction::New);
        }
        pedida
    }

    pub(crate) fn apply_screen_action(&mut self, acao: ScreenAction) {
        match acao {
            ScreenAction::Select(nome) => self.switch_screen(&nome),
            ScreenAction::New => {
                self.add_screen("Tela");
            }
            ScreenAction::Duplicate(nome) => {
                self.duplicate_screen(&nome);
            }
            ScreenAction::Rename(nome) => {
                self.renaming = Some((nome.clone(), nome));
            }
            ScreenAction::Delete(nome) => self.confirm_delete_screen = Some(nome),
            ScreenAction::SetStart(nome) => self.set_start_screen(&nome),
        }
    }

    /// Janela de renomear tela e a confirmacao antes de remover — remover tira do
    /// projeto e nao apaga o `.aether` do disco.
    pub(crate) fn show_screen_windows(&mut self, ctx: &egui::Context) {
        if let Some((atual, editado)) = self.renaming.clone() {
            let mut open = true;
            let mut texto = editado;
            let mut aplicar = false;
            let mut fechar = false;
            egui::Window::new(format!("Renomear tela — {atual}"))
                .id(egui::Id::new("rename_screen"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    panel::row(ui, "Nome da tela", 260.0, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut texto)
                                .desired_width(260.0)
                                .font(egui::TextStyle::Monospace),
                        )
                    })
                    .on_hover_text(
                        "Nome da tela e do arquivo .aether · vira identificador Rust no código gerado",
                    );
                    panel::footer(ui, |ui| {
                        if ui.button("Renomear").clicked() {
                            aplicar = true;
                            fechar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            fechar = true;
                        }
                    });
                });
            if aplicar {
                self.rename_screen(&atual, &texto);
                self.renaming = None;
            } else if open && !fechar {
                self.renaming = Some((atual, texto));
            } else {
                self.renaming = None;
            }
        }
        if let Some(nome) = self.confirm_delete_screen.clone() {
            let mut open = true;
            let mut sim = false;
            let mut fechar = false;
            let arquivo = self.screen_file(&nome);
            egui::Window::new(format!("Remover tela — {nome}"))
                .id(egui::Id::new("delete_screen"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("Tira a tela {nome} do projeto."));
                    panel::key_value(ui, "arquivo no disco", &arquivo);
                    panel::footer(ui, |ui| {
                        if ui
                            .button("Remover")
                            .on_hover_text("O .aether continua no disco com o conteúdo atual")
                            .clicked()
                        {
                            sim = true;
                            fechar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            fechar = true;
                        }
                    });
                });
            if sim {
                self.remove_screen(&nome);
            }
            if fechar || !open {
                self.confirm_delete_screen = None;
            }
        }
    }
}
