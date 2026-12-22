//! O mapa de navegação: para onde cada ação do app vai.

use crate::*;

impl AetherIde {
    /// As ações com destino do projeto inteiro, marcando as que apontam para fora.
    pub(crate) fn nav_rows(&self) -> Vec<NavRow> {
        let telas: Vec<&str> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.as_str())
            .collect();
        let mut out = Vec::new();
        for (screen, doc) in self.project_docs() {
            for flow in aether_core::nav_flows(&doc) {
                let solto = !matches!(flow.target.mode, aether_core::NavMode::Back)
                    && !telas.contains(&flow.target.screen.as_str());
                out.push(NavRow {
                    screen: screen.clone(),
                    flow,
                    solto,
                });
            }
        }
        out
    }

    /// O mapa de navegação do app: cada tela, cada ação que troca de tela e para
    /// onde ela vai. Destino fora do projeto aparece marcado — é o "Form not found"
    /// do Delphi, porém visto antes de rodar.
    pub(crate) fn show_nav_window(&mut self, ctx: &egui::Context) {
        if !self.nav_window {
            return;
        }
        if self.quadro >= self.nav_refresh {
            self.nav_refresh = self.quadro + 24;
            self.nav_snapshot = self.nav_rows();
        }
        let inicial = self.project.start.clone();
        let nomes: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .collect();
        let linhas = self.nav_snapshot.clone();
        let mut vistos: HashSet<String> = HashSet::new();
        let soltos: Vec<String> = linhas
            .iter()
            .filter(|linha| linha.solto)
            .map(|linha| linha.flow.target.screen.clone())
            .filter(|nome| vistos.insert(nome.clone()))
            .collect();
        let mut aberto = true;
        egui::Window::new("Navegação do app")
            .id(egui::Id::new("nav_window"))
            .default_size([640.0, 460.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                panel::panel_header(ui, &self.project.name.clone(), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    panel::chip(
                        ui,
                        &panel::plural(linhas.len(), "ação", "ações"),
                        Tone::Neutral,
                    )
                    .on_hover_text("ações do projeto que mudam de tela");
                    panel::chip(ui, &format!("inicial {inicial}"), Tone::Accent);
                    if nomes.len() < 2 {
                        panel::chip(ui, "uma tela", Tone::Warn).on_hover_text(
                            "um app com uma tela só não tem para onde ir — Projeto › Nova tela",
                        );
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for nome in &nomes {
                            let aqui: Vec<&NavRow> = linhas
                                .iter()
                                .filter(|linha| &linha.screen == nome)
                                .collect();
                            let rotulo = if nome == &inicial {
                                format!("{nome} · inicial")
                            } else {
                                nome.clone()
                            };
                            panel::group(ui, &rotulo, None, |ui| {
                                if aqui.is_empty() {
                                    panel::empty_state(ui, "nenhuma ação troca de tela");
                                }
                            });
                            for linha in aqui {
                                let modo = match linha.flow.target.mode {
                                    aether_core::NavMode::Back => "volta para",
                                    aether_core::NavMode::Replace => "troca por",
                                    aether_core::NavMode::Push => "empilha",
                                };
                                let destino = match linha.flow.target.mode {
                                    aether_core::NavMode::Back => "a tela anterior".to_string(),
                                    _ => linha.flow.target.screen.clone(),
                                };
                                let origem = if linha.flow.component.is_empty() {
                                    "componente sem nome"
                                } else {
                                    linha.flow.component.as_str()
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if linha.solto { "⚠" } else { "·" })
                                            .size(12.0)
                                            .color(if linha.solto { ACCENT } else { MUTED }),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} {modo} {destino}",
                                            origem, linha.flow.event
                                        ))
                                        .size(11.5)
                                        .color(TEXT),
                                    );
                                    if linha.solto {
                                        panel::chip(ui, "fora do projeto", Tone::Bad)
                                            .on_hover_text("nenhuma tela do projeto tem esse nome");
                                    }
                                });
                            }
                            ui.add_space(4.0);
                        }
                    });
                if !soltos.is_empty() {
                    panel::group(
                        ui,
                        "Destinos que ainda não são tela",
                        Some("criar a tela aqui fecha o caminho da ação"),
                        |ui| {
                            ui.horizontal(|ui| {
                                for nome in &soltos {
                                    if ui.button(format!("Criar {nome}")).clicked() {
                                        self.add_screen(nome);
                                        self.nav_refresh = 0;
                                    }
                                }
                            });
                        },
                    );
                }
                panel::footer(ui, |ui| {
                    if ui
                        .button("Atualizar o mapa")
                        .on_hover_text("Relê as telas abertas do projeto.")
                        .clicked()
                    {
                        self.nav_refresh = 0;
                    }
                });
            });
        self.nav_window = aberto;
    }
}
