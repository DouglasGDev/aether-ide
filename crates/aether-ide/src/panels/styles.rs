//! A biblioteca de estilos: classes nomeadas aplicadas à seleção.

use crate::*;

impl AetherIde {
    /// Biblioteca de estilos: as classes nomeadas do projeto — o camada de
    /// "componente" do Tailwind. Cada linha é `nome → utilitários`, com amostra
    /// do que a classe faz num botão e um botão para aplicar à seleção.
    pub(crate) fn show_styles_window(&mut self, ctx: &egui::Context) {
        if !self.styles_window {
            return;
        }
        let mut open = true;
        egui::Window::new(format!("Estilos — {}", self.doc.name))
            .id(egui::Id::new("styles_window"))
            .default_pos([360.0, 150.0])
            .default_size([540.0, 520.0])
            .open(&mut open)
            .show(ctx, |ui| {
                panel::panel_header(ui, &self.doc.name.clone(), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let selected = self.selection.count();
                    let rows = self.style_rows();
                    panel::chip(
                        ui,
                        &panel::plural(rows.len(), "classe", "classes"),
                        Tone::Neutral,
                    );
                    if selected > 0 {
                        panel::chip(
                            ui,
                            &panel::plural(selected, "selecionado", "selecionados"),
                            Tone::Accent,
                        )
                        .on_hover_text("bater numa linha aplica a classe à seleção");
                    }
                    panel::info(
                        ui,
                        "As classes embutidas (btn, btn-primary, card, title, input…) já valem sem \
                         copiar; definir no documento permite editar. Use na aba Estilo do inspetor.",
                    );
                });
                ui.add_space(6.0);
                for row in self.style_rows() {
                    self.draw_style_row(ui, row, self.selection.count());
                }
                panel::footer(ui, |ui| {
                    let presets: Vec<String> = aether_core::class_names(&StyleSheet::default());
                    let mut chosen: Option<String> = None;
                    if ui
                        .button("+ classe")
                        .on_hover_text("Cria uma classe com os utilitários de botão padrão")
                        .clicked()
                    {
                        let name = next_class_name(&self.doc.styles);
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&name, &["btn", "bg-primary"]);
                        self.style_step(StyleLayer::Styles, antes, "Classe criada");
                    }
                    ui.menu_button("Da galeria", |ui| {
                        for preset in presets {
                            if ui.button(&preset).clicked() {
                                chosen = Some(preset);
                                ui.close_menu();
                            }
                        }
                    });
                    if let Some(preset) = chosen {
                        let utilities = aether_core::builtin_presets()
                            .get(&preset)
                            .cloned()
                            .unwrap_or_default();
                        let refs: Vec<&str> = utilities.iter().map(String::as_str).collect();
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&preset, &refs);
                        self.style_step(StyleLayer::Styles, antes, "Preset copiado");
                        self.message = format!(
                            "Preset `{preset}` copiado para a biblioteca — Ctrl+Z desfaz."
                        );
                    }
                });
            });
        self.styles_window = open;
        if !open {
            self.flush_style_gesture();
        }
    }

    /// Fotografia das classes do documento com a amostra resolvida — resolver
    /// antes deixa `self.doc` livre para a edição.
    pub(crate) fn style_rows(&self) -> Vec<StyleRow> {
        let resolver = StyleResolver::new(&self.doc.theme, &self.doc.styles, self.doc.mode);
        let base = resolver.default_style(&ComponentType::Button);
        self.doc
            .styles
            .classes
            .keys()
            .cloned()
            .map(|name| {
                let utilities = self.doc.styles.get(&name).cloned().unwrap_or_default();
                let preview = resolver.resolve_classes(&base, &utilities);
                StyleRow {
                    name,
                    utilities,
                    preview: preview.state.base,
                }
            })
            .collect()
    }

    pub(crate) fn draw_style_row(&mut self, ui: &mut egui::Ui, row: StyleRow, selected: usize) {
        let StyleRow {
            name,
            utilities,
            preview,
        } = row;
        ui.push_id(&name, |ui| {
            egui::Frame::new()
                .fill(SURFACE)
                .inner_margin(6.0)
                .corner_radius(6.0)
                .stroke(egui::Stroke::new(1.0, BORDER))
                .show(ui, |ui| {
                    let mut edited = name.clone();
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut edited)
                                .desired_width(120.0)
                                .font(egui::TextStyle::Monospace),
                        );
                        if field.lost_focus() && field.changed() && class_name_ok(&edited) {
                            let antes = self.snapshot(StyleLayer::Styles);
                            self.doc.styles.rename(&name, &edited);
                            self.style_step(StyleLayer::Styles, antes, "Classe renomeada");
                        }
                        let (rect, _) = ui.allocate_exact_size(
                            egui::Vec2::new(46.0, 22.0),
                            egui::Sense::hover(),
                        );
                        design::paint_style_rect(ui.painter(), rect.shrink(2.0), &preview);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button("×")
                                    .on_hover_text("Apagar esta classe do documento")
                                    .clicked()
                                {
                                    let antes = self.snapshot(StyleLayer::Styles);
                                    self.doc.styles.classes.remove(&name);
                                    self.style_step(StyleLayer::Styles, antes, "Classe apagada");
                                }
                                if ui
                                    .button("usar")
                                    .on_hover_text(format!(
                                        "Acrescenta `{name}` às classes de {selected} componente(s) selecionado(s)"
                                    ))
                                    .clicked()
                                {
                                    self.apply_class_to_selection(&name);
                                }
                            },
                        );
                    });
                    let mut text = aether_core::format_class_list(&utilities);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(ui.available_width())
                            .font(egui::TextStyle::Monospace)
                            .hint_text("bg-primary text-white px-4 hover:bg-blue-700"),
                    );
                    if field.lost_focus() && field.changed() {
                        let parsed = aether_core::parse_class_list(&text);
                        let refs: Vec<&str> = parsed.iter().map(String::as_str).collect();
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&edited, &refs);
                        self.style_step(StyleLayer::Styles, antes, "Utilitários da classe");
                    }
                });
            ui.add_space(4.0);
        });
    }

    /// Acrescenta uma classe a todos os selecionados num único passo de undo —
    /// o "aplicar estilo" do Delphi.
    pub(crate) fn apply_class_to_selection(&mut self, class: &str) {
        self.flush_inspector();
        let root = self.doc.root.id;
        let ids: Vec<ComponentId> = self
            .selection
            .ids()
            .iter()
            .copied()
            .filter(|id| *id != root)
            .collect();
        if ids.is_empty() {
            self.message = "Selecione componentes para receber o estilo.".into();
            return;
        }
        let mut updates: Vec<ComponentNode> = Vec::new();
        for id in ids {
            let Some(node) = self.doc.root.find(id) else {
                continue;
            };
            if node.classes.iter().any(|existing| existing == class) {
                continue;
            }
            let mut updated = node.clone();
            updated.classes.push(class.to_string());
            updates.push(updated);
        }
        if updates.is_empty() {
            self.message = format!("A seleção já usa `{class}`.");
            return;
        }
        let count = updates.len();
        self.history
            .execute(Box::new(BatchCommand::new(updates)), &mut self.doc);
        self.message = format!("`{class}` aplicada a {count} componente(s) — Ctrl+Z desfaz.");
    }
}
