//! A janela de validação: o que a sonda achou ao rodar o desenho.

use crate::*;

impl AetherIde {
    /// Roda o app desenhado sem abrir janela nem gerar código: a sonda clica cada ação
    /// declarada e confere se ela foi para a tela prometida, mexeu o registro prometido
    /// e deixou a letra legível nos estados do mouse. É o `aether-valida` dentro do IDE.
    pub(crate) fn validar_app(&mut self) {
        self.flush_inspector();
        self.flush_style_gesture();
        let docs = self.project_docs();
        let rel = aether_runtime::validar::conferir(&self.project, &docs);
        self.message = match (rel.bloqueios().len(), rel.avisos().len()) {
            (0, 0) => format!(
                "Validação: {} ações conferidas, nada a apontar.",
                rel.acoes.len()
            ),
            (b, 0) => format!("Validação: {b} bloqueio(s) para consertar antes de gerar."),
            (0, a) => format!("Validação: {a} aviso(s), nada bloqueia."),
            (b, a) => format!("Validação: {b} bloqueio(s) e {a} aviso(s)."),
        };
        self.relatorio = rel;
        self.validar_window = true;
    }

    /// A janela do relatório: o inventário das ações e o que a sonda apontou ao clicar
    /// cada uma, com o atalho que leva o cursor ao componente do problema.
    pub(crate) fn show_validar_window(&mut self, ctx: &egui::Context) {
        if !self.validar_window {
            return;
        }
        let rel = self.relatorio.clone();
        let nome_projeto = self.project.name.clone();
        let bloqueios = rel.bloqueios();
        let avisos = rel.avisos();
        let mut aberto = true;
        egui::Window::new(format!("Validação — {nome_projeto}"))
            .id(egui::Id::new("validar_window"))
            .default_size([700.0, 480.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                panel::panel_header(ui, &nome_projeto, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if !bloqueios.is_empty() {
                        panel::chip(
                            ui,
                            &panel::plural(bloqueios.len(), "bloqueio", "bloqueios"),
                            Tone::Bad,
                        )
                        .on_hover_text("isso impede o app de funcionar como o desenho manda");
                    }
                    if !avisos.is_empty() {
                        panel::chip(
                            ui,
                            &panel::plural(avisos.len(), "aviso", "avisos"),
                            Tone::Warn,
                        );
                    }
                    panel::chip(
                        ui,
                        &panel::plural(rel.acoes.len(), "ação", "ações"),
                        Tone::Neutral,
                    );
                    panel::info(
                        ui,
                        "A sonda clicou cada ação do desenho sem abrir janela: conferiu a tela \
                         que abriu, o registro que mexeu e a letra nos estados do mouse.",
                    );
                });
                ui.add_space(4.0);
                if rel.esta_limpo() {
                    panel::empty_state(ui, "Nada a apontar: as ações levam aonde o desenho manda.");
                }
                for (titulo, lista, tone, marca) in [
                    ("Para consertar antes de gerar", &bloqueios, Tone::Bad, "×"),
                    ("Avisos", &avisos, Tone::Warn, "⚠"),
                ] {
                    if lista.is_empty() {
                        continue;
                    }
                    panel::group(ui, titulo, None, |ui| {
                        for achado in lista.iter().copied() {
                            let origem = if achado.componente.is_empty() {
                                achado.tela.as_str()
                            } else {
                                &achado.componente
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(marca).size(12.0).color(tone.cor()));
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {}",
                                        achado.tela, origem, achado.codigo
                                    ))
                                    .size(11.5)
                                    .color(TEXT)
                                    .strong(),
                                );
                                ui.label(RichText::new(&achado.descricao).size(11.0).color(MUTED));
                                if ui
                                    .small_button("ir")
                                    .on_hover_text("Mostra o componente na tela.")
                                    .clicked()
                                {
                                    if achado.tela != self.screen_active {
                                        self.switch_screen(&achado.tela);
                                    }
                                    self.select_by_name(origem);
                                }
                            });
                        }
                    });
                }
                panel::group(
                    ui,
                    "O que cada ação faz",
                    Some("o mesmo texto que o rodar.bat validar cobra"),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .max_height(220.0)
                            .show(ui, |ui| {
                                if rel.acoes.is_empty() {
                                    panel::empty_state(
                                        ui,
                                        "nenhuma ação declarada — os botões ainda não fazem nada",
                                    );
                                }
                                for acao in &rel.acoes {
                                    ui.label(
                                        RichText::new(acao.linha())
                                            .monospace()
                                            .size(11.0)
                                            .color(TEXT),
                                    );
                                }
                            });
                    },
                );
                panel::footer(ui, |ui| {
                    if ui
                        .button("Revalidar")
                        .on_hover_text("Roda a sonda de novo com o desenho atual.")
                        .clicked()
                    {
                        self.validar_app();
                    }
                });
            });
        self.validar_window = aberto;
    }
}
