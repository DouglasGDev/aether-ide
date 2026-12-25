//! O editor de tema: tokens de cor, raio, fonte e sombra.

use crate::*;

impl AetherIde {
    pub(crate) fn snapshot(&self, layer: StyleLayer) -> StyleSnapshot {
        match layer {
            StyleLayer::Theme => StyleSnapshot::Theme(self.doc.theme.clone()),
            StyleLayer::Styles => StyleSnapshot::Styles(self.doc.styles.clone()),
            StyleLayer::Mode => StyleSnapshot::Mode(self.doc.mode),
        }
    }

    /// Marca que este quadro mexeu no token `chave` da camada `layer`. Chave
    /// repetida mantém o instantâneo original; chave nova fecha o gesto anterior.
    pub(crate) fn style_touch(&mut self, layer: StyleLayer, chave: &str, descricao: &str) {
        if let Some(gesto) = &mut self.style_gesture
            && gesto.chave == chave
        {
            gesto.quadro = self.quadro;
            return;
        }
        self.flush_style_gesture();
        self.style_gesture = Some(StyleGesture {
            chave: chave.to_string(),
            descricao: descricao.to_string(),
            antes: self.snapshot(layer),
            quadro: self.quadro,
        });
    }

    /// Ação discreta (derivar tema, apagar grupo, +token): um passo de undo na hora.
    pub(crate) fn style_step(&mut self, layer: StyleLayer, antes: StyleSnapshot, descricao: &str) {
        self.flush_style_gesture();
        let depois = self.snapshot(layer);
        if antes == depois {
            return;
        }
        self.history.execute(
            Box::new(UpdateStyleDocCommand::new(antes, depois, descricao)),
            &mut self.doc,
        );
    }

    /// Fecha o gesto em andamento empilhando o undo (se algo mudou de verdade).
    pub(crate) fn flush_style_gesture(&mut self) {
        let Some(gesto) = self.style_gesture.take() else {
            return;
        };
        let depois = match gesto.antes {
            StyleSnapshot::Theme(_) => StyleSnapshot::Theme(self.doc.theme.clone()),
            StyleSnapshot::Styles(_) => StyleSnapshot::Styles(self.doc.styles.clone()),
            StyleSnapshot::Mode(_) => StyleSnapshot::Mode(self.doc.mode),
        };
        if gesto.antes == depois {
            return;
        }
        self.history.execute(
            Box::new(UpdateStyleDocCommand::new(
                gesto.antes,
                depois,
                gesto.descricao,
            )),
            &mut self.doc,
        );
    }

    /// Editor de Tema: os tokens de design do projeto (cores por modo, raios,
    /// tamanhos de fonte, sombras). Grava em `doc.theme`, que é salvo no
    /// `.aether` e escrito no `theme.rs` gerado — só o que o autor mudou.
    pub(crate) fn show_theme_window(&mut self, ctx: &egui::Context) {
        if !self.theme_window {
            return;
        }
        let mut open = true;
        let sobrepostos = match self.theme_tab {
            ThemeTab::Colors => self.doc.theme.colors.len() + self.doc.theme.dark_colors.len(),
            ThemeTab::Radii => self.doc.theme.radii.len(),
            ThemeTab::Fonts => self.doc.theme.font_sizes.len(),
            ThemeTab::Shadows => self.doc.theme.shadows.len(),
        };
        egui::Window::new(format!("Tema — {}", self.doc.name))
            .id(egui::Id::new("theme_window"))
            .default_pos([300.0, 120.0])
            .default_size([470.0, 500.0])
            .open(&mut open)
            .show(ctx, |ui| {
                panel::panel_header(ui, &self.doc.name.clone(), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    panel::chip(
                        ui,
                        &panel::plural(sobrepostos, "token", "tokens"),
                        Tone::Neutral,
                    )
                    .on_hover_text("tokens que o projeto mudou; o resto vem da escala padrão");
                    panel::info(
                        ui,
                        "Mexer num token cria a sobreposição do projeto, que vai para o theme.rs \
                         gerado — Ctrl+Z desfaz cada gesto.",
                    );
                });
                ui.add_space(2.0);
                self.draw_temas_prontos(ui);
                ui.add_space(6.0);
                self.draw_theme_mode_row(ui);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (tab, label) in [
                        (ThemeTab::Colors, "Cores"),
                        (ThemeTab::Radii, "Raios"),
                        (ThemeTab::Fonts, "Fontes"),
                        (ThemeTab::Shadows, "Sombras"),
                    ] {
                        if ui
                            .selectable_label(
                                self.theme_tab == tab,
                                RichText::new(label).size(12.0),
                            )
                            .clicked()
                        {
                            self.theme_tab = tab;
                            self.theme_reset_confirm = false;
                        }
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("theme_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.theme_tab {
                        ThemeTab::Colors => self.draw_color_tokens(ui),
                        ThemeTab::Radii => self.draw_radius_tokens(ui),
                        ThemeTab::Fonts => self.draw_font_tokens(ui),
                        ThemeTab::Shadows => self.draw_shadow_tokens(ui),
                    });
                ui.add_space(6.0);
                ui.separator();
                self.draw_theme_actions(ui);
            });
        self.theme_window = open;
        if !open {
            self.theme_reset_confirm = false;
            self.flush_style_gesture();
        }
    }

    pub(crate) fn draw_temas_prontos(&mut self, ui: &mut egui::Ui) {
        panel::section(
            ui,
            "temas prontos",
            Some("um clique troca as cores e os cantos de todas as telas do app"),
        );
        let cor = |c: Color| {
            let [r, g, b, a] = c.to_rgba_bytes();
            egui::Color32::from_rgba_unmultiplied(r, g, b, a)
        };
        let mut escolhido = None;
        ui.horizontal_wrapped(|ui| {
            for tema in aether_core::temas_prontos() {
                let (fundo, destaque, texto) = tema.amostra();
                let atual = self.doc.theme.esta_com(tema) && self.doc.mode == tema.modo;
                if panel::amostra_de_tema(
                    ui,
                    tema.nome,
                    cor(fundo),
                    cor(destaque),
                    cor(texto),
                    atual,
                )
                .clicked()
                {
                    escolhido = Some(tema);
                }
            }
        });
        if let Some(tema) = escolhido {
            self.aplicar_tema(tema);
        }
    }

    /// Aplica o tema em todas as telas do projeto. Cada tela tem o seu histórico, então o
    /// desfazer vale para a tela em que ele é pedido.
    pub(crate) fn aplicar_tema(&mut self, tema: &aether_core::TemaPronto) {
        self.flush_inspector();
        self.flush_style_gesture();
        vestir(&mut self.doc, &mut self.history, tema);
        let outras: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .filter(|nome| *nome != self.screen_active)
            .collect();
        let mut faltaram = Vec::new();
        for nome in &outras {
            if !self.stored.contains_key(nome) && !self.guardar_tela_do_disco(nome) {
                faltaram.push(nome.clone());
            }
            if let Some(estado) = self.stored.get_mut(nome) {
                vestir(&mut estado.doc, &mut estado.history, tema);
            }
        }
        self.message = if faltaram.is_empty() {
            format!(
                "Tema «{}» em {} — Ctrl+S grava, Ctrl+Z desfaz nesta tela.",
                tema.nome,
                panel::plural(outras.len() + 1, "tela", "telas")
            )
        } else {
            format!(
                "Tema «{}» aplicado, menos em {} — o arquivo não abriu.",
                tema.nome,
                faltaram.join(", ")
            )
        };
    }

    /// Uma tela que ainda não foi aberta nesta sessão vem para o bolso, para ser alterada
    /// e salva junto com as outras.
    fn guardar_tela_do_disco(&mut self, nome: &str) -> bool {
        let caminho = self.screen_path(nome);
        let Ok(mut doc) = load_document(Path::new(&caminho)) else {
            return false;
        };
        doc.name = nome.to_string();
        let saved = doc.to_ron().unwrap_or_default();
        self.stored.insert(
            nome.to_string(),
            ScreenState {
                doc,
                saved,
                history: CommandHistory::new(),
                file_path: caminho,
                handlers: None,
                handlers_dirty: false,
            },
        );
        true
    }

    pub(crate) fn draw_theme_mode_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Modo").size(12.0).color(MUTED));
            if ui
                .selectable_label(self.doc.mode == ThemeMode::Light, "Claro")
                .on_hover_text("Como o app abre e como a prancheta desenha")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Mode);
                self.doc.mode = ThemeMode::Light;
                self.style_step(StyleLayer::Mode, antes, "Modo do tema");
            }
            if ui
                .selectable_label(self.doc.mode == ThemeMode::Dark, "Escuro")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Mode);
                self.doc.mode = ThemeMode::Dark;
                self.style_step(StyleLayer::Mode, antes, "Modo do tema");
            }
        });
    }

    pub(crate) fn draw_color_tokens(&mut self, ui: &mut egui::Ui) {
        let mut names: Vec<String> = Theme::semantic_colors()
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        names.extend(self.doc.theme.custom_color_names());
        for name in names {
            let overridden = self.doc.theme.colors.contains_key(&name)
                || self.doc.theme.dark_colors.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                for mode in [ThemeMode::Light, ThemeMode::Dark] {
                    let current = self
                        .doc
                        .theme
                        .color(&name, mode)
                        .unwrap_or(Color::rgb(0.0, 0.0, 0.0));
                    let mut bytes = current.to_rgba_bytes();
                    if ui
                        .color_edit_button_srgba_unmultiplied(&mut bytes)
                        .on_hover_text(if mode == ThemeMode::Light {
                            "Cor no modo claro"
                        } else {
                            "Cor no modo escuro"
                        })
                        .changed()
                    {
                        let color = Color::from_rgba_bytes(bytes);
                        self.style_touch(
                            StyleLayer::Theme,
                            &format!(
                                "color:{name}:{}",
                                if mode == ThemeMode::Light { "l" } else { "d" }
                            ),
                            "Cor do tema",
                        );
                        if mode == ThemeMode::Light {
                            self.doc.theme.set_color(&name, color);
                        } else {
                            self.doc.theme.set_dark_color(&name, color);
                        }
                    }
                    ui.label(
                        RichText::new(current.to_hex())
                            .monospace()
                            .size(11.0)
                            .color(if overridden { TEXT } else { MUTED }),
                    );
                }
                if overridden
                    && ui
                        .button("↺")
                        .on_hover_text("Voltar para o valor da escala padrão")
                        .clicked()
                {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.colors.remove(&name);
                    self.doc.theme.dark_colors.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de cor restaurado");
                }
            });
        }
    }

    pub(crate) fn draw_radius_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.radius_names();
        for name in names {
            let overridden = self.doc.theme.radii.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                let mut value = self.doc.theme.radius(&name).unwrap_or(0.0);
                ui.add(egui::Slider::new(&mut value, 0.0..=48.0).suffix(" px"));
                if value != self.doc.theme.radius(&name).unwrap_or(0.0) {
                    self.style_touch(StyleLayer::Theme, &format!("radius:{name}"), "Raio do tema");
                    self.doc.theme.set_radius(&name, value);
                }
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, value.min(12.0), design::SELECTED);
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.radii.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de raio restaurado");
                }
            });
        }
    }

    pub(crate) fn draw_font_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.font_size_names();
        for name in names {
            let overridden = self.doc.theme.font_sizes.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                let resolved = self.doc.theme.font_size(&name).unwrap_or(16.0);
                let mut value = resolved;
                ui.add(egui::Slider::new(&mut value, 6.0..=64.0).suffix(" px"));
                if value != resolved {
                    self.style_touch(StyleLayer::Theme, &format!("font:{name}"), "Fonte do tema");
                    self.doc.theme.set_font_size(&name, value);
                }
                ui.label(
                    RichText::new("Aa")
                        .size(resolved.clamp(8.0, 28.0))
                        .color(TEXT),
                );
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.font_sizes.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de fonte restaurado");
                }
            });
        }
    }

    pub(crate) fn draw_shadow_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.shadow_names();
        for name in names {
            let overridden = self.doc.theme.shadows.contains_key(&name);
            let resolved = self.doc.theme.shadow(&name).unwrap_or(Shadow::NONE);
            let mut shadow = resolved;
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                ui.add(
                    egui::Slider::new(&mut shadow.offset_y, 0.0..=40.0)
                        .text("y")
                        .suffix(" px"),
                );
                ui.add(
                    egui::Slider::new(&mut shadow.blur, 0.0..=80.0)
                        .text("blur")
                        .suffix(" px"),
                );
                let mut alpha = (shadow.color.a * 100.0).round();
                ui.add(
                    egui::Slider::new(&mut alpha, 0.0..=100.0)
                        .text("α")
                        .suffix("%"),
                );
                shadow.color.a = alpha / 100.0;
                if shadow != resolved {
                    self.style_touch(
                        StyleLayer::Theme,
                        &format!("shadow:{name}"),
                        "Sombra do tema",
                    );
                    self.doc.theme.set_shadow(&name, shadow);
                }
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(34.0, 24.0), egui::Sense::hover());
                let card = rect.shrink(6.0);
                if shadow.color.a > 0.001 {
                    ui.painter().add(
                        egui::epaint::Shadow {
                            offset: [shadow.offset_x as i8, shadow.offset_y as i8],
                            blur: shadow.blur as u8,
                            spread: 0,
                            color: egui_color(shadow.color),
                        }
                        .as_shape(card, 4.0),
                    );
                }
                ui.painter().rect_filled(card, 4.0, egui::Color32::WHITE);
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.shadows.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de sombra restaurado");
                }
            });
        }
    }

    pub(crate) fn draw_theme_actions(&mut self, ui: &mut egui::Ui) {
        let tab = self.theme_tab;
        panel::footer(ui, |ui| {
            if tab == ThemeTab::Colors
                && ui
                    .button("+ token")
                    .on_hover_text("Cria um token de cor próprio, tipo `marrom` → `bg-marrom`")
                    .clicked()
            {
                let name = next_token_name(&self.doc.theme);
                let antes = self.snapshot(StyleLayer::Theme);
                self.doc.theme.set_color(&name, Color::rgb(0.55, 0.6, 0.7));
                self.style_step(StyleLayer::Theme, antes, "Token de cor criado");
                self.theme_reset_confirm = false;
            }
            if ui
                .button("Derivar modo escuro")
                .on_hover_text("Cria os tokens escuros a partir das cores claras do projeto")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Theme);
                self.doc.theme.derive_dark_colors();
                self.style_step(StyleLayer::Theme, antes, "Modo escuro derivado");
                self.theme_reset_confirm = false;
                self.message = "Tokens escuros derivados das cores claras — Ctrl+Z desfaz.".into();
            }
            let label = if self.theme_reset_confirm {
                "Confirmar apagar"
            } else {
                match tab {
                    ThemeTab::Colors => "Apagar cores",
                    ThemeTab::Radii => "Apagar raios",
                    ThemeTab::Fonts => "Apagar fontes",
                    ThemeTab::Shadows => "Apagar sombras",
                }
            };
            if ui
                .button(label)
                .on_hover_text("Remove as sobreposições deste grupo; a escala padrão volta a valer")
                .clicked()
            {
                if self.theme_reset_confirm {
                    let antes = self.snapshot(StyleLayer::Theme);
                    match tab {
                        ThemeTab::Colors => {
                            self.doc.theme.colors.clear();
                            self.doc.theme.dark_colors.clear();
                        }
                        ThemeTab::Radii => self.doc.theme.radii.clear(),
                        ThemeTab::Fonts => self.doc.theme.font_sizes.clear(),
                        ThemeTab::Shadows => self.doc.theme.shadows.clear(),
                    }
                    self.style_step(StyleLayer::Theme, antes, "Sobreposições apagadas");
                    self.theme_reset_confirm = false;
                    self.message =
                        "Sobreposições removidas — a escala padrão vale de novo — Ctrl+Z desfaz."
                            .into();
                } else {
                    self.theme_reset_confirm = true;
                }
            }
        });
    }
}

/// Um passo de desfazer que leva as cores, os cantos e o modo do tema.
fn vestir(doc: &mut DesignDocument, history: &mut CommandHistory, tema: &aether_core::TemaPronto) {
    let (antes, modo) = (doc.theme.clone(), doc.mode);
    let mut depois = antes.clone();
    depois.aplicar(tema);
    if antes == depois && modo == tema.modo {
        return;
    }
    history.execute(
        Box::new(CompositeCommand::new(
            "Tema pronto",
            vec![
                Box::new(UpdateStyleDocCommand::new(
                    StyleSnapshot::Theme(antes),
                    StyleSnapshot::Theme(depois),
                    "Cores do tema",
                )),
                Box::new(UpdateStyleDocCommand::new(
                    StyleSnapshot::Mode(modo),
                    StyleSnapshot::Mode(tema.modo),
                    "Modo do tema",
                )),
            ],
        )),
        doc,
    );
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn o_tema_pronto_veste_todas_as_telas_e_a_nova_ja_nasce_vestida() {
        let mut app = AetherIde::default();
        let primeira = app.screen_active.clone();
        let segunda = app.add_screen("Detalhe");
        let tema = &aether_core::temas_prontos()[6];
        app.aplicar_tema(tema);
        app.switch_screen(&primeira);
        assert!(
            app.doc.theme.esta_com(tema),
            "a tela que estava atrás também"
        );
        assert_eq!(app.doc.mode, tema.modo);
        app.history.undo(&mut app.doc);
        assert!(
            !app.doc.theme.esta_com(tema),
            "um desfazer devolve a tela inteira"
        );
        assert_eq!(app.doc.mode, ThemeMode::Light);
        app.switch_screen(&segunda);
        assert!(app.doc.theme.esta_com(tema), "cada tela desfaz a sua");
        let terceira = app.add_screen("Outra");
        assert_eq!(app.screen_active, terceira);
        assert!(app.doc.theme.esta_com(tema));
        assert_eq!(app.doc.mode, tema.modo);
    }
}
