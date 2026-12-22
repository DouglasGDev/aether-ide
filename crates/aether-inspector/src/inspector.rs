use aether_core::{
    Color, ComponentId, ComponentNode, ComponentType, CursorAction, CursorOp, DataBind, DataSource,
    DataValue, DesignDocument, Dimension, EventHandler, NavMode, NavTarget, PropertyValue,
    RUNTIME_EVENTS, ResolvedStyle, StyleResolver, Variant, aceita_ligacao,
    builtin_utility_suggestions, class_names, document_utility_suggestions, format_class_list,
    parse_class_list, supported_events_for,
};
use aether_widgets::ui::{
    ACCENT, BORDER, CANVAS, MUTED, SELECTED, SURFACE, TEXT, component_icon, component_name,
    draw_style_swatch, paint_icon, paint_style_rect, section,
};
use egui::{Response, RichText, Ui};

/// Abas do Object Inspector no estilo Delphi: Propriedades, Estilo e Eventos.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    #[default]
    Properties,
    Style,
    Events,
}

/// O que a aba de estilo precisa do documento: resolver a cascata do rascunho e
/// saber que tokens existem. Monta-se uma vez por pintura do inspetor.
pub struct StyleHints<'a> {
    resolver: StyleResolver<'a>,
    extras: Vec<String>,
    presets: Vec<String>,
}

impl<'a> StyleHints<'a> {
    pub fn new(doc: &'a DesignDocument) -> Self {
        Self {
            resolver: StyleResolver::new(&doc.theme, &doc.styles, doc.mode),
            extras: document_utility_suggestions(&doc.theme),
            presets: class_names(&doc.styles),
        }
    }

    /// Sugestões que começam com o pedaço digitado, mais curtas primeiro.
    fn completions(&self, partial: &str) -> Vec<String> {
        if partial.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<String> = builtin_utility_suggestions()
            .iter()
            .chain(self.extras.iter())
            .filter(|token| token.starts_with(partial) && token.as_str() != partial)
            .cloned()
            .collect();
        hits.sort_by_key(|token| (token.len(), token.clone()));
        hits.truncate(9);
        hits
    }
}

#[derive(Default)]
pub struct ObjectInspector {
    draft: Option<ComponentNode>,
    /// Telas do projeto — a lista que o evento pode escolher como destino.
    pub screens: Vec<String>,
    /// Fontes do projeto — o que a aba Dados oferece para ligar o componente.
    pub fontes: Vec<DataSource>,
    dirty: bool,
    pending_handler: Option<(ComponentId, String)>,
    tab: InspectorTab,
}

impl ObjectInspector {
    pub fn flush(&mut self) -> Option<ComponentNode> {
        if self.dirty {
            self.dirty = false;
            self.draft.clone()
        } else {
            None
        }
    }

    /// Pedido de "abrir o handler" vindo do duplo clique numa linha de evento.
    pub fn take_pending_handler(&mut self) -> Option<(ComponentId, String)> {
        self.pending_handler.take()
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        node: Option<&ComponentNode>,
        is_root: bool,
        hints: &StyleHints<'_>,
    ) -> Vec<ComponentNode> {
        let mut updates = Vec::new();
        if self.draft.as_ref().map(|draft| draft.id) != node.map(|node| node.id)
            && let Some(pending) = self.flush()
        {
            updates.push(pending);
        }
        if !self.dirty {
            self.draft = node.cloned();
        }
        let Some(draft) = &mut self.draft else {
            ui.label(
                RichText::new("Selecione um componente")
                    .size(13.0)
                    .color(TEXT),
            );
            ui.label(
                RichText::new(
                    "Escolha um item na estrutura ou na tela para ver suas propriedades.",
                )
                .size(12.0)
                .color(MUTED),
            );
            return updates;
        };
        let mut changed = false;
        let mut commit = false;
        let mut pending_handler: Option<(ComponentId, String)> = None;
        let tab = self.tab;
        let mut new_tab = tab;
        ui.push_id(("component_properties", draft.id.0), |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
            ui.spacing_mut().interact_size.y = 28.0;
            ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
            draw_component_header(ui, draft);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(tab == InspectorTab::Properties, "Propriedades")
                    .clicked()
                {
                    new_tab = InspectorTab::Properties;
                }
                if ui
                    .selectable_label(tab == InspectorTab::Style, "Estilo")
                    .on_hover_text("Classes utilitárias e o estilo que resulta da cascata")
                    .clicked()
                {
                    new_tab = InspectorTab::Style;
                }
                if ui
                    .selectable_label(tab == InspectorTab::Events, "Eventos")
                    .clicked()
                {
                    new_tab = InspectorTab::Events;
                }
            });
            ui.separator();

            match tab {
                InspectorTab::Properties => {
                    section(ui, "IDENTIDADE");
                    let label = field_label(ui, "Nome");
                    let name = draft.name.get_or_insert_with(String::new);
                    let response = text_field(ui, name, "name").labelled_by(label.id);
                    changed |= response.changed();
                    commit |= response.lost_focus();
                    ui.horizontal(|ui| {
                        field_label(ui, "Identificador");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("#{}", draft.id.0))
                                    .monospace()
                                    .size(11.0)
                                    .color(MUTED),
                            );
                        });
                    });
                    let response = compact_row(ui, "Visível", 32.0, |ui| {
                        ui.add_enabled(!is_root, egui::Checkbox::without_text(&mut draft.visible))
                    });
                    changed |= response.changed();
                    commit |= response.changed();

                    section(ui, "GEOMETRIA");
                    if is_root {
                        ui.label(
                            RichText::new("A geometria da raiz é definida pela tela.")
                                .size(12.0)
                                .color(MUTED),
                        );
                    } else {
                        draw_geometry(ui, draft, &mut changed, &mut commit);
                    }

                    let mut content = Vec::new();
                    let mut appearance = Vec::new();
                    let mut state = Vec::new();
                    for (key, value) in draft.properties.iter() {
                        let entry = (key.clone(), value.clone());
                        match key.as_str() {
                            "font_size" | "foreground" | "background" | "enabled" => {
                                appearance.push(entry)
                            }
                            "checked" | "selected" | "min" | "max" | "position" => {
                                state.push(entry)
                            }
                            _ => content.push(entry),
                        }
                    }
                    for (title, properties, empty_label) in [
                        ("CONTEÚDO", content, "Sem propriedades de conteúdo."),
                        ("ESTADO", state, "Sem propriedades de estado."),
                        ("APARÊNCIA", appearance, "Sem propriedades de aparência."),
                    ] {
                        section(ui, title);
                        if properties.is_empty() {
                            ui.label(RichText::new(empty_label).size(12.0).color(MUTED));
                        }
                        for (key, mut value) in properties {
                            let immediate = matches!(
                                &value,
                                PropertyValue::Boolean(_) | PropertyValue::Color(_)
                            );
                            let multiline = key == "items"
                                || (key == "text" && draft.component_type == ComponentType::Memo);
                            let response = ui
                                .push_id(&key, |ui| {
                                    property_editor(ui, &key, &mut value, multiline)
                                })
                                .inner;
                            if let Some(response) = response {
                                if response.changed() {
                                    draft.properties.set(&key, value);
                                    changed = true;
                                    commit |= immediate;
                                }
                                commit |= response.lost_focus() || response.drag_stopped();
                            }
                        }
                    }
                    section(ui, "DADOS");
                    if draw_data_bind(ui, draft, &self.fontes) {
                        changed = true;
                        commit = true;
                    }
                }
                InspectorTab::Style => {
                    section(ui, "CLASSES");
                    let mut text = format_class_list(&draft.classes);
                    let response = text_field(ui, &mut text, "classes").on_hover_text(
                        "Tokens separados por espaço, como no Tailwind: bg-blue-600 rounded-lg p-4. Prefixos hover:, pressed:, focus: e disabled: criam variantes.",
                    );
                    if response.changed() {
                        draft.classes = parse_class_list(&text);
                        changed = true;
                    }
                    commit |= response.lost_focus();
                    let partial = text.rsplit(' ').next().unwrap_or("").to_string();
                    let options = if response.has_focus() {
                        hints.completions(&partial)
                    } else {
                        Vec::new()
                    };
                    if !options.is_empty() {
                        let mut picked: Option<String> = None;
                        egui::containers::popup::popup_below_widget(
                            ui,
                            ui.id().with("class-complete"),
                            &response,
                            egui::containers::popup::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(response.rect.width().max(190.0));
                                ui.spacing_mut().item_spacing.y = 1.0;
                                for option in &options {
                                    if ui
                                        .selectable_label(
                                            false,
                                            RichText::new(option).monospace().size(12.0),
                                        )
                                        .clicked()
                                    {
                                        picked = Some(option.clone());
                                    }
                                }
                            },
                        );
                        if let Some(option) = picked {
                            let head = text.len() - partial.len();
                            text.truncate(head);
                            text.push_str(&option);
                            text.push(' ');
                            draft.classes = parse_class_list(&text);
                            changed = true;
                            commit = true;
                            response.request_focus();
                        }
                    }
                    let resolution = hints.resolver.resolve_node(draft);
                    if !resolution.unknown.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "não reconhece: {}",
                                resolution.unknown.join(", ")
                            ))
                            .size(11.0)
                            .color(egui::Color32::from_rgb(206, 78, 64)),
                        );
                    }
                    if !hints.presets.is_empty() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Clique para aplicar uma classe nomeada:")
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for preset in &hints.presets {
                                let used = draft
                                    .classes
                                    .iter()
                                    .any(|class| class.trim() == preset.as_str());
                                let label = if used {
                                    format!("✓ {preset}")
                                } else {
                                    preset.clone()
                                };
                                if ui
                                    .small_button(RichText::new(label).monospace().size(11.0))
                                    .on_hover_text(if used {
                                        "Tira esta classe do componente"
                                    } else {
                                        "Aplica esta classe ao componente"
                                    })
                                    .clicked()
                                {
                                    if used {
                                        draft.classes.retain(|class| {
                                            class.trim() != preset.as_str()
                                        });
                                    } else {
                                        draft.classes.push(preset.clone());
                                    }
                                    changed = true;
                                    commit = true;
                                }
                            }
                        });
                    }
                    section(ui, "RESOLVIDO");
                    let base = &resolution.state.base;
                    draw_style_swatch(ui, base, "Aa");
                    for (label, value) in [
                        ("fundo", base.background.to_hex()),
                        ("texto", base.foreground.to_hex()),
                        ("destaque", base.accent.to_hex()),
                        ("raio", format!("{:.0} px", base.radius)),
                        (
                            "borda",
                            if base.border_width > 0.0 {
                                format!("{:.1} px · {}", base.border_width, base.border_color.to_hex())
                            } else {
                                "nenhuma".into()
                            },
                        ),
                        (
                            "padding",
                            format!(
                                "{} {} {} {}",
                                base.padding.top, base.padding.right, base.padding.bottom, base.padding.left
                            ),
                        ),
                        (
                            "fonte",
                            format!("{:.0} px · {}", base.font_size, base.font_weight.value()),
                        ),
                        (
                            "sombra",
                            if base.shadow.blur > 0.0 {
                                format!("{} px", base.shadow.blur)
                            } else {
                                "nenhuma".into()
                            },
                        ),
                        ("opacidade", format!("{:.0}%", base.opacity * 100.0)),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(12.0).color(MUTED));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(value).monospace().size(11.0).color(TEXT),
                                    );
                                },
                            );
                        });
                    }
                    section(ui, "ESTADOS");
                    for (label, variant) in [
                        ("normal", Variant::Base),
                        ("hover", Variant::Hover),
                        ("pressionado", Variant::Pressed),
                        ("foco", Variant::Focus),
                        ("desabilitado", Variant::Disabled),
                    ] {
                        let style = resolution.state.get(variant);
                        ui.horizontal(|ui| {
                            draw_mini_swatch(ui, style);
                            ui.label(RichText::new(label).size(12.0).color(TEXT));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(if style == base {
                                            "herda"
                                        } else {
                                            "próprio"
                                        })
                                        .size(11.0)
                                        .color(if style == base { MUTED } else { ACCENT }),
                                    );
                                },
                            );
                        });
                    }
                }
                InspectorTab::Events => {
                    section(ui, "VÍNCULOS");
                    if draft.events.is_empty() {
                        ui.label(
                            RichText::new("Nenhum evento vinculado ainda.")
                                .size(12.0)
                                .color(MUTED),
                        );
                    }
                    let mut removed: Option<String> = None;
                    let mut navs: Vec<Option<NavTarget>> =
                        draft.events.iter().map(|b| b.nav.clone()).collect();
                    let mut cursors: Vec<Option<CursorAction>> =
                        draft.events.iter().map(|b| b.cursor.clone()).collect();
                    let nomes_fontes: Vec<String> =
                        self.fontes.iter().map(|f| f.nome.clone()).collect();
                    for (index, binding) in draft.events.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(event_name(&binding.event_name))
                                    .size(12.0)
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(handler_name(&binding.handler))
                                    .monospace()
                                    .size(11.0)
                                    .color(ACCENT),
                            );
                            nav_button(ui, &mut navs[index], &self.screens.clone());
                            cursor_button(ui, &mut cursors[index], &nomes_fontes);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("Remover")
                                        .on_hover_text("Desvincula o handler deste evento")
                                        .clicked()
                                    {
                                        removed = Some(binding.event_name.clone());
                                    }
                                },
                            );
                        });
                    }
                    let nav_mudou =
                        navs.iter().enumerate().any(|(index, nav)| {
                            *nav != draft.events[index].nav
                        });
                    let cursor_mudou = cursors.iter().enumerate().any(|(index,acao)| {
                        *acao != draft.events[index].cursor
                    });
                    if nav_mudou || cursor_mudou {
                        for (index, nav) in navs.into_iter().enumerate() {
                            draft.events[index].nav = nav;
                        }
                        for (index, acao) in cursors.into_iter().enumerate() {
                            draft.events[index].cursor = acao;
                        }
                        changed = true;
                        commit = true;
                    } else if let Some(event) = removed
                        && unbind_event(draft, &event)
                    {
                        changed = true;
                        commit = true;
                    }

                    ui.add_space(6.0);
                    section(ui, "DISPONÍVEIS");
                    for event in supported_events_for(&format!("{:?}", draft.component_type)) {
                        let bound = draft
                            .events
                            .iter()
                            .any(|binding| binding.event_name == *event);
                        let color = if bound { ACCENT } else { TEXT };
                        let row = ui.horizontal(|ui| {
                            ui.label(RichText::new(event_name(event)).size(12.0).color(color));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(*event).monospace().size(11.0).color(MUTED),
                                    );
                                },
                            );
                        });
                        let live = RUNTIME_EVENTS.contains(event);
                        let response = ui
                            .interact(
                                row.response.rect,
                                ui.id().with(("event-row", *event)),
                                egui::Sense::click(),
                            )
                            .on_hover_text(if live {
                                "Duplo clique abre o handler Rust na janela de código"
                            } else {
                                "Este evento ainda não é disparado pelo runtime desktop"
                            });
                        if live
                            && response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .double_clicked()
                        {
                            pending_handler = Some((draft.id, (*event).to_string()));
                        }
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("As funções Rust serão conectadas na geração de código.")
                            .size(11.0)
                            .color(MUTED),
                    );
                }
            }
        });
        self.tab = new_tab;
        self.pending_handler = pending_handler;
        self.dirty |= changed;
        commit |= ui.input(|i| i.key_pressed(egui::Key::Enter));
        if commit && let Some(update) = self.flush() {
            updates.push(update);
        }
        updates
    }
}

fn draw_component_header(ui: &mut Ui, node: &ComponentNode) {
    let kind = component_name(&node.component_type);
    let name = node
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(kind);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 6.0, SELECTED);
        paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(20.0)),
            component_icon(&node.component_type),
            ACCENT,
        );
        ui.vertical(|ui| {
            ui.add(
                egui::Label::new(RichText::new(name).size(13.0).strong().color(TEXT)).truncate(),
            )
            .on_hover_text(name);
            ui.label(RichText::new(kind).size(11.0).color(MUTED));
        });
    });
}

fn field_label(ui: &mut Ui, label: &str) -> Response {
    ui.label(RichText::new(label).size(12.0).color(MUTED))
}

fn text_field(ui: &mut Ui, text: &mut String, id: &str) -> Response {
    ui.add_sized(
        [ui.available_width(), 28.0],
        egui::TextEdit::singleline(text)
            .id_salt(id)
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(13.0))
            .margin(egui::vec2(8.0, 5.0))
            .text_color(TEXT)
            .background_color(SURFACE),
    )
}

fn multiline_field(ui: &mut Ui, text: &mut String, id: &str) -> Response {
    ui.add_sized(
        [ui.available_width(), 64.0],
        egui::TextEdit::multiline(text)
            .id_salt(id)
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .font(egui::FontId::proportional(13.0))
            .margin(egui::vec2(8.0, 5.0))
            .text_color(TEXT)
            .background_color(SURFACE),
    )
}

fn compact_row(
    ui: &mut Ui,
    label: &str,
    editor_width: f32,
    editor: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    ui.horizontal(|ui| {
        let label_width =
            (ui.available_width() - editor_width - ui.spacing().item_spacing.x).max(0.0);
        let label_response = ui
            .allocate_ui_with_layout(
                egui::vec2(label_width, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(label_width);
                    ui.add(
                        egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).truncate(),
                    )
                    .on_hover_text(label)
                },
            )
            .inner;
        ui.allocate_ui_with_layout(
            egui::vec2(editor_width, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(editor_width);
                editor(ui).labelled_by(label_response.id)
            },
        )
        .inner
    })
    .inner
}

fn read_only_field(ui: &mut Ui, text: &str) {
    let frame = egui::Frame::new()
        .fill(CANVAS)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(8, 5));
    let width = (ui.available_width() - frame.total_margin().sum().x).max(0.0);
    frame.show(ui, |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(RichText::new(text).size(13.0).color(MUTED)).wrap());
    });
}

fn draw_mini_swatch(ui: &mut Ui, style: &ResolvedStyle) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 18.0), egui::Sense::hover());
    paint_style_rect(ui.painter(), rect.shrink(1.0), style);
}

fn record_edit(response: &Response, changed: &mut bool, commit: &mut bool) {
    *changed |= response.changed();
    *commit |= response.drag_stopped() || response.lost_focus();
}

fn draw_geometry(ui: &mut Ui, node: &mut ComponentNode, changed: &mut bool, commit: &mut bool) {
    ui.columns(2, |columns| {
        for (ui, (label, value)) in columns
            .iter_mut()
            .zip([("X", &mut node.layout.x), ("Y", &mut node.layout.y)])
        {
            ui.push_id(label, |ui| {
                let label_response = field_label(ui, label);
                let response = ui
                    .add_sized(
                        [ui.available_width(), 28.0],
                        egui::DragValue::new(value)
                            .range(0.0..=4096.0)
                            .suffix(" px"),
                    )
                    .labelled_by(label_response.id);
                record_edit(&response, changed, commit);
            });
        }
    });
    ui.columns(2, |columns| {
        for (ui, (label, value)) in columns.iter_mut().zip([
            ("Largura", &mut node.layout.width),
            ("Altura", &mut node.layout.height),
        ]) {
            ui.push_id(label, |ui| {
                let label_response = field_label(ui, label);
                if let Dimension::Px(number) = value {
                    let response = ui
                        .add_sized(
                            [ui.available_width(), 28.0],
                            egui::DragValue::new(number)
                                .range(16.0..=4096.0)
                                .suffix(" px"),
                        )
                        .labelled_by(label_response.id);
                    record_edit(&response, changed, commit);
                } else {
                    read_only_field(ui, &dimension_text(value));
                }
            });
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Âncoras").size(12.0).color(MUTED));
        for (label, flag) in [
            ("esq", &mut node.anchors.left),
            ("cima", &mut node.anchors.top),
            ("dir", &mut node.anchors.right),
            ("baixo", &mut node.anchors.bottom),
        ] {
            let response = ui.add(egui::Checkbox::new(
                flag,
                RichText::new(label).size(12.0).color(TEXT),
            ));
            *changed |= response.changed();
            *commit |= response.changed();
        }
    })
    .response
    .on_hover_text(
        "Delphi: o componente mantém a distância até as bordas marcadas quando o pai \
         muda de tamanho. esq+cima fixa o canto, dir+baixo estica, nada marcado deixa \
         o componente parado. Vale para o app em execução.",
    );
}

fn property_name(key: &str) -> String {
    match key {
        "text" => "Texto".into(),
        "label" => "Rótulo".into(),
        "placeholder" => "Texto de exemplo".into(),
        "items" => "Itens".into(),
        "caption" => "Título".into(),
        "checked" => "Marcado".into(),
        "selected" => "Selecionado".into(),
        "min" => "Mínimo".into(),
        "max" => "Máximo".into(),
        "position" => "Posição".into(),
        "font_size" => "Tamanho da fonte".into(),
        "foreground" => "Cor do texto".into(),
        "background" => "Cor de fundo".into(),
        "enabled" => "Habilitado".into(),
        _ => key.replace(['_', '-'], " "),
    }
}

fn number_range(key: &str) -> std::ops::RangeInclusive<f64> {
    match key {
        "font_size" => 6.0..=96.0,
        "selected" => 0.0..=99.0,
        _ => 0.0..=100.0,
    }
}

fn property_editor(
    ui: &mut Ui,
    key: &str,
    value: &mut PropertyValue,
    multiline: bool,
) -> Option<Response> {
    let label = property_name(key);
    match value {
        PropertyValue::String(text) => {
            let label_response = field_label(ui, &label);
            let field = if multiline {
                multiline_field(ui, text, "value")
            } else {
                text_field(ui, text, "value")
            };
            Some(field.labelled_by(label_response.id))
        }
        PropertyValue::Number(number) => Some(compact_row(ui, &label, 88.0, |ui| {
            ui.add_sized(
                [88.0, 28.0],
                egui::DragValue::new(number).range(number_range(key)),
            )
        })),
        PropertyValue::Boolean(value) => Some(compact_row(ui, &label, 32.0, |ui| {
            ui.add(egui::Checkbox::without_text(value))
        })),
        PropertyValue::Color(color) => Some(compact_row(ui, &label, 120.0, |ui| {
            let mut rgba = color.to_rgba_bytes();
            let response = ui.color_edit_button_srgba_unmultiplied(&mut rgba);
            if response.changed() {
                *color = Color::from_rgba_bytes(rgba);
            }
            ui.label(
                RichText::new(color.to_hex())
                    .monospace()
                    .size(12.0)
                    .color(TEXT),
            );
            response
        })),
        PropertyValue::Dimension(dimension) => {
            field_label(ui, &label);
            read_only_field(ui, &dimension_text(dimension));
            None
        }
        PropertyValue::Enum(_, text) | PropertyValue::Expression(text) => {
            field_label(ui, &label);
            read_only_field(ui, text);
            None
        }
    }
}

/// Ligação do componente a uma fonte e um campo, como `DataSource` + `DataField`
/// no Delphi: a tela não guarda o valor, ela mostra o registro atual da fonte.
fn draw_data_bind(ui: &mut Ui, draft: &mut ComponentNode, fontes: &[DataSource]) -> bool {
    if !aceita_ligacao(&draft.component_type) {
        ui.label(
            RichText::new("Este componente não mostra campos de uma fonte.")
                .size(11.5)
                .color(MUTED),
        );
        return false;
    }
    if fontes.is_empty() {
        ui.label(
            RichText::new("Nenhuma fonte no projeto — Projeto › Fontes de dados…")
                .size(11.5)
                .color(MUTED),
        );
        return false;
    }
    let bind = draft.data_bind.clone();
    let mut nome_fonte = bind.as_ref().map(|b| b.fonte.clone()).unwrap_or_default();
    let mut nome_campo = bind.map(|b| b.campo).unwrap_or_default();
    let rotulo_fonte = if nome_fonte.is_empty() {
        "nenhuma".to_string()
    } else {
        nome_fonte.clone()
    };
    let mut linhas = Vec::new();
    for fonte in fontes {
        linhas.push((
            fonte.nome.clone(),
            fonte
                .campos
                .iter()
                .map(|c| (c.nome.clone(), c.tipo.rotulo()))
                .collect::<Vec<_>>(),
        ));
    }
    let mut escolhido_fonte = nome_fonte.clone();
    ui.horizontal(|ui| {
        field_label(ui, "Fonte");
        egui::ComboBox::from_id_salt("data_fonte")
            .width(150.0)
            .selected_text(RichText::new(rotulo_fonte).monospace().size(11.5))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut escolhido_fonte, String::new(), "nenhuma");
                for (nome, campos) in &linhas {
                    ui.selectable_value(
                        &mut escolhido_fonte,
                        nome.clone(),
                        format!("{nome} · {} colunas", campos.len()),
                    );
                }
            });
    });
    if escolhido_fonte != nome_fonte {
        nome_fonte = escolhido_fonte;
        // Coluna de outra fonte não vale: trocar a fonte deixa escolher o campo de novo.
        nome_campo.clear();
    }
    if let Some((_, campos)) = linhas.iter().find(|(nome, _)| nome == &nome_fonte)
        && !nome_fonte.is_empty()
    {
        let rotulo_campo = if nome_campo.is_empty() {
            "escolher…".to_string()
        } else {
            nome_campo.clone()
        };
        let tipo = campos
            .iter()
            .find(|(nome, _)| nome == &nome_campo)
            .map(|(_, tipo)| *tipo)
            .unwrap_or("");
        let mut escolhido_campo = nome_campo.clone();
        ui.horizontal(|ui| {
            field_label(ui, "Campo");
            egui::ComboBox::from_id_salt("data_campo")
                .width(150.0)
                .selected_text(RichText::new(rotulo_campo).monospace().size(11.5))
                .show_ui(ui, |ui| {
                    for (nome, _) in campos {
                        ui.selectable_value(&mut escolhido_campo, nome.clone(), nome.as_str());
                    }
                });
            if !nome_campo.is_empty() {
                ui.label(RichText::new(tipo).size(10.5).color(MUTED));
            }
        });
        nome_campo = escolhido_campo;
    }
    let desejado = if nome_fonte.is_empty() {
        None
    } else {
        Some(DataBind {
            fonte: nome_fonte,
            campo: nome_campo,
        })
    };
    if desejado == draft.data_bind {
        return false;
    }
    draft.data_bind = desejado;
    aplicar_previa_lista(draft, fontes);
    true
}

/// Quantas linhas da fonte entram na prévia do desenho. É mostra, não cópia do banco:
/// o app lê a fonte inteira quando abre.
const LINHAS_DA_PRANCHETA: usize = 40;

/// A coluna inteira de uma fonte, um texto por registro — o que o `ListView` mostra.
fn coluna_da_fonte(fontes: &[DataSource], fonte: &str, campo: &str) -> Vec<String> {
    let Some(fonte) = fontes.iter().find(|f| f.nome == fonte) else {
        return Vec::new();
    };
    let Some(coluna) = fonte.campos.iter().position(|c| c.nome == campo) else {
        return Vec::new();
    };
    fonte
        .linhas
        .iter()
        .take(LINHAS_DA_PRANCHETA)
        .map(|l| {
            l.get(coluna)
                .map(DataValue::texto_exibicao)
                .unwrap_or_default()
        })
        .collect()
}

/// O autor ainda não escreveu itens no desenho?
fn itens_estao_vazios(draft: &ComponentNode) -> bool {
    match draft.properties.get("items") {
        None => true,
        Some(PropertyValue::String(texto)) => texto.trim().is_empty(),
        Some(_) => false,
    }
}

/// Liga o `ListView` e traz a coluna para a prancheta: o retângulo mostra as linhas
/// reais da fonte em vez de ficar vazio. Itens escritos à mão não são apagados.
fn aplicar_previa_lista(draft: &mut ComponentNode, fontes: &[DataSource]) {
    if draft.component_type != ComponentType::ListView || !itens_estao_vazios(draft) {
        return;
    }
    let Some(DataBind { fonte, campo }) = draft.data_bind.as_ref() else {
        return;
    };
    let (fonte, campo) = (fonte.clone(), campo.clone());
    let itens = coluna_da_fonte(fontes, &fonte, &campo);
    if itens.is_empty() {
        return;
    }
    draft
        .properties
        .set("items", PropertyValue::String(itens.join("\n")));
}

/// Botão do movimento de cursor na fonte: os botões do `DBNavigator` do Delphi,
/// declarados no evento em vez de escritos à mão no handler.
fn cursor_button(ui: &mut Ui, cursor: &mut Option<CursorAction>, fontes: &[String]) {
    let rotulo = match cursor.as_ref() {
        Some(acao) => format!("⌁ {} › {}", acao.fonte, acao.op.rotulo()),
        None => "dados…".into(),
    };
    let cor = if cursor.is_some() { ACCENT } else { MUTED };
    let resposta = ui
        .small_button(RichText::new(rotulo).size(11.0).color(cor))
        .on_hover_text("Move o cursor de uma fonte quando esta ação dispara");
    resposta.context_menu(|ui| {
        if ui.button("Sem movimento de fonte").clicked() {
            *cursor = None;
            ui.close_menu();
            return;
        }
        if fontes.is_empty() {
            ui.label(
                RichText::new("nenhuma fonte no projeto")
                    .size(10.5)
                    .color(MUTED),
            );
            return;
        }
        ui.separator();
        for fonte in fontes {
            if ui.button(format!("fonte {fonte}")).clicked() {
                let op = cursor.as_ref().map_or(CursorOp::Proximo, |acao| acao.op);
                *cursor = Some(CursorAction::novo(fonte, op));
                ui.close_menu();
            }
        }
        if cursor.is_some() {
            ui.separator();
            for op in CursorOp::todos() {
                if ui
                    .button(op.rotulo())
                    .on_hover_text("O que este botão faz com o registro atual")
                    .clicked()
                {
                    let nome = cursor
                        .as_ref()
                        .map(|acao| acao.fonte.clone())
                        .unwrap_or_default();
                    *cursor = Some(CursorAction { fonte: nome, op });
                    ui.close_menu();
                }
            }
        }
    });
}

/// Botão que mostra e muda para onde a ação vai: nenhuma tela, trocar,
/// empilhar ou voltar — o "Form2.Show" do designer.
fn nav_button(ui: &mut Ui, nav: &mut Option<NavTarget>, screens: &[String]) {
    let rotulo = match nav.as_ref() {
        Some(target) => match target.mode {
            NavMode::Back => "→ voltar".into(),
            NavMode::Replace => format!("→ {}", target.screen),
            NavMode::Push => format!("→ {}", target.screen),
        },
        None => "ir…".into(),
    };
    let cor = if nav.is_some() { ACCENT } else { MUTED };
    let resposta = ui
        .small_button(RichText::new(rotulo).size(11.0).color(cor))
        .on_hover_text("Para onde esta ação leva o app");
    resposta.context_menu(|ui| {
        if ui.button("Sem navegação").clicked() {
            *nav = None;
            ui.close_menu();
        }
        if ui.button("← Voltar").clicked() {
            *nav = Some(NavTarget::back());
            ui.close_menu();
        }
        if !screens.is_empty() {
            ui.separator();
        }
        for screen in screens {
            if ui.button(format!("Abrir {screen}")).clicked() {
                *nav = Some(NavTarget::to(screen, NavMode::Replace));
                ui.close_menu();
            }
            if ui
                .button(format!("Empilhar {screen}"))
                .on_hover_text("Deixa a tela atual no histórico (volta com Voltar).")
                .clicked()
            {
                *nav = Some(NavTarget::to(screen, NavMode::Push));
                ui.close_menu();
            }
        }
    });
    let pilha = nav
        .as_ref()
        .is_some_and(|target| target.mode == NavMode::Push);
    if nav
        .as_ref()
        .is_some_and(|target| target.mode != NavMode::Back)
        && ui
            .small_button(RichText::new(if pilha { "empilhada" } else { "no lugar" }).size(10.0))
            .on_hover_text("Alterna entre trocar a tela atual e guardá-la no histórico")
            .clicked()
        && let Some(target) = nav.as_mut()
    {
        target.mode = if pilha {
            NavMode::Replace
        } else {
            NavMode::Push
        };
    }
}

fn dimension_text(dimension: &Dimension) -> String {
    match dimension {
        Dimension::Px(value) => format!("{value} px"),
        Dimension::Percent(value) => format!("{value}%"),
        Dimension::Auto => "Automática".into(),
    }
}

fn handler_name(handler: &EventHandler) -> String {
    match handler {
        EventHandler::CallFunction(name) | EventHandler::RustCode(name) => name.clone(),
        EventHandler::SetProperty(id, key, _) => format!("#{}/{}", id.0, key),
    }
}

/// Remove o vínculo de um evento do rascunho; `true` quando algo mudou.
fn unbind_event(draft: &mut ComponentNode, event: &str) -> bool {
    let before = draft.events.len();
    draft.events.retain(|binding| binding.event_name != event);
    draft.events.len() != before
}

fn event_name(event: &str) -> &str {
    match event {
        "onClick" => "Clique",
        "onChange" => "Alteração",
        "onSubmit" => "Envio",
        "onFocus" => "Receber foco",
        "onBlur" => "Perder foco",
        "onLongPress" => "Pressão longa",
        "onScroll" => "Rolagem",
        _ => event,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{
        CommandHistory, ComponentId, ComponentType, DesignDocument, EventBinding,
        UpdateComponentCommand,
    };

    #[test]
    fn pending_property_edit_is_committed_once_and_can_be_undone() {
        let mut doc = DesignDocument::default();
        let node = ComponentNode::new(ComponentType::Button)
            .with_property("label", PropertyValue::String("Antes".into()));
        let id = node.id;
        doc.root.children.push(node.clone());
        let mut inspector = ObjectInspector {
            draft: Some(node),
            dirty: true,
            pending_handler: None,
            ..Default::default()
        };
        inspector
            .draft
            .as_mut()
            .unwrap()
            .properties
            .set("label", PropertyValue::String("Depois".into()));
        let mut history = CommandHistory::new();
        history.execute(
            Box::new(UpdateComponentCommand::new(inspector.flush().unwrap())),
            &mut doc,
        );
        assert!(inspector.flush().is_none());
        assert_eq!(
            doc.root.find(id).unwrap().properties.get("label"),
            Some(&PropertyValue::String("Depois".into()))
        );
        history.undo(&mut doc);
        assert_eq!(
            doc.root.find(id).unwrap().properties.get("label"),
            Some(&PropertyValue::String("Antes".into()))
        );
    }

    #[test]
    fn unbind_event_removes_only_the_target_binding() {
        let mut node = ComponentNode::new(ComponentType::Button);
        node.events.push(EventBinding {
            source: node.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("ok_on_click".into()),
            nav: None,
            cursor: None,
        });
        node.events.push(EventBinding {
            source: node.id,
            event_name: "onLongPress".into(),
            handler: EventHandler::CallFunction("ok_on_long_press".into()),
            nav: None,
            cursor: None,
        });
        assert!(unbind_event(&mut node, "onClick"));
        assert_eq!(node.events.len(), 1);
        assert_eq!(node.events[0].event_name, "onLongPress");
        assert!(!unbind_event(&mut node, "onClick"));
        assert_eq!(handler_name(&EventHandler::CallFunction("f".into())), "f");
        assert_eq!(
            handler_name(&EventHandler::SetProperty(
                ComponentId(7),
                "text".into(),
                PropertyValue::String("x".into())
            )),
            "#7/text"
        );
    }

    #[test]
    fn autocomplete_da_escala_padrao_e_dos_nomes_do_documento() {
        let plain = DesignDocument::default();
        let hints = StyleHints::new(&plain);
        assert!(
            hints
                .completions("bg-blue-6")
                .contains(&"bg-blue-600".into())
        );
        assert!(hints.completions("").is_empty());
        assert!(
            !hints
                .completions("bg-blue-600")
                .contains(&"bg-blue-600".to_string()),
            "o token já completo não deve aparecer"
        );
        let mut doc = DesignDocument::default();
        doc.theme.set_color("marrom", Color::rgb(0.5, 0.3, 0.1));
        let hints = StyleHints::new(&doc);
        assert!(hints.completions("bg-marr").contains(&"bg-marrom".into()));
        assert_eq!(hints.completions("bg-marr").len(), 1);
        assert!(hints.presets.iter().any(|p| p == "btn-primary"));
    }

    fn fornecedores() -> Vec<DataSource> {
        use aether_core::{DataField, FieldType};
        vec![DataSource {
            nome: "fornecedor".into(),
            campos: vec![
                DataField {
                    nome: "razao".into(),
                    tipo: FieldType::Texto,
                },
                DataField {
                    nome: "ativo".into(),
                    tipo: FieldType::Logico,
                },
            ],
            linhas: vec![
                vec![DataValue::texto("Delta"), DataValue::logico(true)],
                vec![DataValue::texto("Echo"), DataValue::logico(false)],
            ],
            origem: None,
        }]
    }

    #[test]
    fn a_lista_ligada_recebe_as_linhas_da_fonte_na_prancheta() {
        let fontes = fornecedores();
        let bind = DataBind {
            fonte: "fornecedor".into(),
            campo: "razao".into(),
        };

        let mut lista = ComponentNode::new(ComponentType::ListView);
        lista.data_bind = Some(bind.clone());
        aplicar_previa_lista(&mut lista, &fontes);
        assert_eq!(
            lista.properties.get("items"),
            Some(&PropertyValue::String("Delta\nEcho".into())),
            "a prancheta mostra as linhas reais, não um retângulo vazio"
        );

        // Item escrito à mão manda: ligar a fonte não apaga o desenho do autor.
        let mut autoral = ComponentNode::new(ComponentType::ListView)
            .with_property("items", PropertyValue::String("um\ndois".into()));
        autoral.data_bind = Some(bind.clone());
        aplicar_previa_lista(&mut autoral, &fontes);
        assert_eq!(
            autoral.properties.get("items"),
            Some(&PropertyValue::String("um\ndois".into()))
        );

        // Coluna que não existe na fonte deixa a lista como estava.
        let mut torto = ComponentNode::new(ComponentType::ListView);
        torto.data_bind = Some(DataBind {
            fonte: "fornecedor".into(),
            campo: "sumida".into(),
        });
        aplicar_previa_lista(&mut torto, &fontes);
        assert!(torto.properties.get("items").is_none());
    }
}
