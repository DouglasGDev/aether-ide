use aether_core::{
    AccessibleRole, AlignItems, Color, ComponentId, ComponentNode, ComponentType, CursorAction,
    CursorOp, DataBind, DataSource, DataValue, DesignDocument, Dimension, EventBinding,
    EventHandler, FlexDirection, JustifyContent, NavMode, NavTarget, PropertyValue, RUNTIME_EVENTS,
    ResolvedStyle, StyleResolver, Variant, aceita_ligacao, builtin_utility_suggestions,
    casa_na_tela, class_names, document_utility_suggestions, format_class_list, nome_na_tela,
    ordem_de_tab, papel_acessivel, parse_class_list, supported_events_for,
};
use aether_widgets::panel::{self, Tone};
use aether_widgets::ui::{
    ACCENT, BORDER, CANVAS, MUTED, SELECTED, SURFACE, TEXT, component_icon, component_name,
    draw_style_swatch, paint_icon, paint_style_rect,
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
    /// A tela inteira. O rascunho isolado não sabe quem vem antes dele no Tab nem quantos têm
    /// casa — é pela raiz que a acessibilidade responde as duas coisas enquanto se edita.
    raiz: &'a ComponentNode,
}

impl<'a> StyleHints<'a> {
    pub fn new(doc: &'a DesignDocument) -> Self {
        Self {
            resolver: StyleResolver::new(&doc.theme, &doc.styles, doc.mode),
            extras: document_utility_suggestions(&doc.theme),
            presets: class_names(&doc.styles),
            raiz: &doc.root,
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

/// O que a geração vai escrever para um evento do desenho.
///
/// O inspetor não conhece o `handlers.rs` — ele mostra o nome que o desenho declara e de
/// onde ele veio (batizado pelo autor ou derivado do componente). Se a função existe no
/// arquivo é a janela "Ações do app" que responde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NomeEvento {
    pub id: ComponentId,
    pub evento: String,
    pub funcao: String,
    /// `true` quando o nome veio de um vínculo `CallFunction`.
    pub batizada: bool,
    /// Vínculo que não chama função, não viaja e não mexe em cursor: nada roda nele.
    pub mudo: bool,
    /// Há uma função escrita com o nome do componente: ela roda mesmo sem vínculo.
    pub herdada: bool,
}

#[derive(Default)]
pub struct ObjectInspector {
    draft: Option<ComponentNode>,
    /// Telas do projeto — a lista que o evento pode escolher como destino.
    pub screens: Vec<String>,
    /// Fontes do projeto — o que a aba Dados oferece para ligar o componente.
    pub fontes: Vec<DataSource>,
    /// Os nomes que a geração escreve, para a aba Eventos não esconder de onde vêm.
    pub nomes: Vec<NomeEvento>,
    /// As funções do `handlers.rs` que um evento pode chamar.
    pub funcoes: Vec<String>,
    dirty: bool,
    pending_handler: Option<(ComponentId, String)>,
    pending_acoes: Option<String>,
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

    /// Pedido de abrir o buscador de ações já filtrado por este componente.
    pub fn take_pending_acoes(&mut self) -> Option<String> {
        self.pending_acoes.take()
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
            panel::empty_state(ui, "Nada selecionado — escolha um item na tela.");
            return updates;
        };
        let mut changed = false;
        let mut commit = false;
        let mut pending_handler: Option<(ComponentId, String)> = None;
        let mut pending_acoes: Option<String> = None;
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
                    panel::section(
                        ui,
                        "identidade",
                        Some("o nome é o que aparece na estrutura; o identificador é fixo"),
                    );
                    let label = field_label(ui, "Nome");
                    let name = draft.name.get_or_insert_with(String::new);
                    let response = text_field(ui, name, "name").labelled_by(label.id);
                    changed |= response.changed();
                    commit |= response.lost_focus();
                    panel::key_value(ui, "Identificador", &format!("#{}", draft.id.0));
                    let response = panel::row(ui, "Visível", 32.0, |ui| {
                        ui.add_enabled(!is_root, egui::Checkbox::without_text(&mut draft.visible))
                    });
                    changed |= response.changed();
                    commit |= response.changed();

                    panel::section(
                        ui,
                        "acessibilidade",
                        Some("o que o leitor de tela fala e em que ordem o Tab chega"),
                    );
                    let label = field_label(ui, "Nome para o leitor");
                    let mut escrito = draft.accessible_name.clone().unwrap_or_default();
                    let resposta =
                        text_field(ui, &mut escrito, "accessible_name").labelled_by(label.id);
                    let novo = (!escrito.trim().is_empty()).then(|| escrito.trim().to_string());
                    if draft.accessible_name != novo && (resposta.changed() || resposta.lost_focus())
                    {
                        draft.accessible_name = novo;
                        changed = true;
                        commit |= resposta.lost_focus();
                    }
                    panel::key_value(
                        ui,
                        "O leitor fala",
                        &format!(
                            "{fala}, {rotulo}",
                            fala = nome_na_tela(hints.raiz, draft),
                            rotulo = rotulo_do_papel(papel_acessivel(&draft.component_type))
                        ),
                    );
                    panel::key_value(
                        ui,
                        "Ordem do Tab",
                        &match casa_na_tela(hints.raiz, draft) {
                            Some(casa) => format!(
                                "{casa} de {total}",
                                total = ordem_de_tab(hints.raiz).len()
                            ),
                            None => "o Tab não passa aqui".to_string(),
                        },
                    );
                    if !is_root {
                        draw_tab_order(ui, hints.raiz, draft, &mut changed, &mut commit);
                    }

                    panel::section(
                        ui,
                        "geometria",
                        Some("posição e tamanho em pixels da tela; os marcadores abaixo travam a distância até as bordas do pai"),
                    );
                    if is_root {
                        panel::empty_state(ui, "A raiz é a própria tela.");
                    } else {
                        draw_geometry(ui, draft, &mut changed, &mut commit);
                    }
                    if pai_distribui(hints.raiz, draft) {
                        panel::section(
                            ui,
                            "distribuição",
                            Some(
                                "o pai distribui os filhos por flex: estes números valem para o \
                                 app, em px ou %",
                            ),
                        );
                        draw_distribuicao(ui, draft, &mut changed, &mut commit);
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
                        ("conteúdo", content, "Nada aqui."),
                        ("estado", state, "Nada aqui."),
                        ("aparência", appearance, "Nada aqui."),
                    ] {
                        panel::section(ui, title, None);
                        if properties.is_empty() {
                            panel::empty_state(ui, empty_label);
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
                    panel::section(
                        ui,
                        "dados",
                        Some("o componente mostra o campo do registro atual da fonte"),
                    );
                    if draw_data_bind(ui, draft, &self.fontes) {
                        changed = true;
                        commit = true;
                    }
                }
                InspectorTab::Style => {
                    let prontos = estilos_prontos(&draft.component_type);
                    if !prontos.is_empty() {
                        panel::section(
                            ui,
                            "estilos prontos",
                            Some("um clique veste o componente; clicar no marcado tira o estilo"),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for (rotulo, classe) in prontos {
                                let usado = draft.classes.iter().any(|c| c == classe);
                                if ui.selectable_label(usado, *rotulo).clicked() {
                                    vestir_estilo(draft, classe, &hints.resolver);
                                    changed = true;
                                    commit = true;
                                }
                            }
                        });
                    }
                    panel::section(
                        ui,
                        "classes",
                        Some("tokens separados por espaço, como no Tailwind; prefixos hover:, pressed:, focus: e disabled: criam variantes"),
                    );
                    let mut text = format_class_list(&draft.classes);
                    let response = text_field(ui, &mut text, "classes").on_hover_text(
                        "Tokens separados por espaço, como no Tailwind: bg-blue-600 rounded-lg p-4. Prefixos hover:, pressed:, focus: e disabled: criam variantes.",
                    );
                    if response.changed() {
                        draft.classes = parse_class_list(&text);
                        changed = true;
                    }
                    commit |= response.lost_focus();
                    let completa_id = ui.id().with("class-complete");
                    // No quadro do aperto o egui já devolve o foco do campo, então a
                    // lista precisa continuar de pé pela suspensa aberta: se depender
                    // só do foco, ela fecha antes do escolha existir.
                    let aberta = ui.memory(|m| m.is_popup_open(completa_id));
                    let partial = text.rsplit(' ').next().unwrap_or("").to_string();
                    let options = if response.has_focus() || aberta {
                        hints.completions(&partial)
                    } else {
                        Vec::new()
                    };
                    if (response.has_focus() || aberta) && !options.is_empty() {
                        // A suspensa do egui só é desenhada quando alguém a abre; sem
                        // isto o autocompletar ficava escrito no código mas nunca na tela.
                        ui.memory_mut(|m| m.open_popup(completa_id));
                        let mut picked: Option<String> = None;
                        egui::containers::popup::popup_below_widget(
                            ui,
                            completa_id,
                            &response,
                            egui::containers::popup::PopupCloseBehavior::IgnoreClicks,
                            |ui| {
                                ui.set_min_width(response.rect.width().max(190.0));
                                ui.spacing_mut().item_spacing.y = 1.0;
                                for option in &options {
                                    // O escolha pega no aperto, não na soltura: a
                                    // suspensa não sobrevive ao quadro seguinte.
                                    if ui
                                        .selectable_label(
                                            false,
                                            RichText::new(option).monospace().size(12.0),
                                        )
                                        .is_pointer_button_down_on()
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
                            ui.memory_mut(|m| m.close_popup());
                        }
                    } else if aberta {
                        ui.memory_mut(|m| m.close_popup());
                    }
                    let resolution = hints.resolver.resolve_node(draft);
                    if !resolution.unknown.is_empty() {
                        panel::chip(
                            ui,
                            &panel::plural(
                                resolution.unknown.len(),
                                "token não reconhecido",
                                "tokens não reconhecidos",
                            ),
                            Tone::Bad,
                        )
                        .on_hover_text(format!(
                            "a cascata ignora: {}",
                            resolution.unknown.join(", ")
                        ));
                    }
                    if !hints.presets.is_empty() {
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
                    panel::section(
                        ui,
                        "resolvido",
                        Some("o estilo que resulta da cascata: tema + classes + estilo do componente"),
                    );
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
                        panel::key_value(ui, label, &value);
                    }
                    panel::section(
                        ui,
                        "estados",
                        Some("a roupa do componente em cada estado do mouse; \"herda\" usa a do estado normal"),
                    );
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
                                    panel::chip(
                                        ui,
                                        if style == base { "herda" } else { "próprio" },
                                        if style == base {
                                            Tone::Neutral
                                        } else {
                                            Tone::Accent
                                        },
                                    );
                                },
                            );
                        });
                    }
                }
                InspectorTab::Events => {
                    panel::section(
                        ui,
                        "eventos",
                        Some("escolha a função de cada evento, ou dê duplo clique no nome dele para criar e escrever"),
                    );
                    let contexto = ContextoEventos {
                        nomes: self
                            .nomes
                            .iter()
                            .filter(|nome| nome.id == draft.id)
                            .collect(),
                        funcoes: &self.funcoes,
                        telas: &self.screens,
                        fontes: self.fontes.iter().map(|f| f.nome.clone()).collect(),
                    };
                    let tipo = format!("{:?}", draft.component_type);
                    let (vivos, parados): (Vec<&str>, Vec<&str>) = supported_events_for(&tipo)
                        .iter()
                        .copied()
                        .partition(|event| RUNTIME_EVENTS.contains(event));
                    if vivos.is_empty() {
                        panel::empty_state(ui, "Este componente não dispara eventos no app desktop.");
                    }
                    for event in &vivos {
                        let pedido = linha_de_evento(ui, draft, event, &contexto);
                        changed |= pedido.mudou;
                        commit |= pedido.mudou;
                        if pedido.abrir {
                            pending_handler = Some((draft.id, (*event).to_string()));
                        }
                    }
                    // Vínculo em evento que o app não dispara: só dá para tirar.
                    let soltos: Vec<String> = draft
                        .events
                        .iter()
                        .map(|binding| binding.event_name.clone())
                        .filter(|event| !vivos.contains(&event.as_str()))
                        .collect();
                    for event in soltos {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{} não é disparado", event_name(&event)))
                                    .size(11.0)
                                    .color(panel::BAD),
                            );
                            if ui.small_button("Remover").clicked() && unbind_event(draft, &event) {
                                changed = true;
                                commit = true;
                            }
                        });
                    }
                    if !parados.is_empty() {
                        let lista = parados
                            .iter()
                            .map(|event| event_name(event))
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.label(
                            RichText::new(format!("Ainda não disparados pelo app: {lista}."))
                                .size(10.5)
                                .color(MUTED),
                        );
                    }

                    ui.add_space(6.0);
                    if ui
                        .small_button("Buscar ações deste componente")
                        .on_hover_text(
                            "abre o índice de ações com a busca já escrita no nome deste componente",
                        )
                        .clicked()
                    {
                        pending_acoes = Some(
                            draft
                                .name
                                .clone()
                                .unwrap_or_else(|| format!("{:?}", draft.component_type)),
                        );
                    }
                }
            }
        });
        self.tab = new_tab;
        self.pending_handler = pending_handler;
        self.pending_acoes = pending_acoes;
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

/// A palavra que se ouve junto do nome. Container e ScrollView não têm fala própria; dizer
/// "sem papel próprio" é mais honesto que deixar a linha de leitura em branco.
fn rotulo_do_papel(papel: AccessibleRole) -> &'static str {
    if papel.rotulo().is_empty() {
        "sem papel próprio"
    } else {
        papel.rotulo()
    }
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
    if node.component_type.accepts_children() {
        draw_flex(ui, node, changed, commit);
    }
}

/// O container passa a distribuir os filhos pelo flex em vez de guardá-los na posição do
/// desenho. Só aparece em quem aceita filhos: num botão ou num texto não há quem distribua.
fn draw_flex(ui: &mut Ui, node: &mut ComponentNode, changed: &mut bool, commit: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        field_label(ui, "Flex");
        let resposta = ui.add(egui::Checkbox::new(
            &mut node.layout.flex,
            RichText::new("ligado").size(12.0).color(TEXT),
        ));
        record_edit(&resposta, changed, commit);
        if !node.layout.flex {
            return;
        }
        ui.push_id("flex", |ui| {
            field_label(ui, "Sentido");
            egui::ComboBox::from_id_salt("flex_sentido")
                .width(140.0)
                .selected_text(RichText::new(sentido_texto(node.layout.flex_direction)).size(11.5))
                .show_ui(ui, |ui| {
                    for (rotulo, valor) in [
                        ("linha", FlexDirection::Row),
                        ("coluna", FlexDirection::Column),
                        ("linha invertida", FlexDirection::RowReverse),
                        ("coluna invertida", FlexDirection::ColumnReverse),
                    ] {
                        if ui
                            .selectable_value(&mut node.layout.flex_direction, valor, rotulo)
                            .changed()
                        {
                            *changed = true;
                            *commit = true;
                        }
                    }
                });
            if troca(
                ui,
                "flex_justifica",
                "Distribui",
                justificacao_texto(node.layout.justify_content),
                JUSTIFICAS,
                &mut node.layout.justify_content,
            ) {
                *changed = true;
                *commit = true;
            }
            if troca(
                ui,
                "flex_alinha",
                "Alinha",
                alinhamento_texto(node.layout.align_items),
                ALINHAMENTOS,
                &mut node.layout.align_items,
            ) {
                *changed = true;
                *commit = true;
            }
            let rotulo_espaco = field_label(ui, "Espaço");
            let resposta = ui
                .add(
                    egui::DragValue::new(&mut node.layout.gap)
                        .range(0.0..=200.0)
                        .suffix(" px"),
                )
                .labelled_by(rotulo_espaco.id);
            record_edit(&resposta, changed, commit);
            let rotulo_padding = field_label(ui, "Padding");
            let bordas = &mut node.layout.padding;
            for (letra, lado) in [
                ("c", &mut bordas.top),
                ("b", &mut bordas.bottom),
                ("d", &mut bordas.right),
                ("e", &mut bordas.left),
            ] {
                let resposta = ui.add(
                    egui::DragValue::new(lado)
                        .range(0.0..=200.0)
                        .speed(0.5)
                        .prefix(letra),
                );
                record_edit(&resposta, changed, commit);
            }
            rotulo_padding.on_hover_text(
                "O ar dentro do container, em px de cada lado: c cima, b baixo, d direita, \
                 e esquerda. Empurra os filhos para longe da borda e é o mesmo padding que o app \
                 em execução usa. Não confunda com a Margem de cima, que é o espaço do componente \
                 dentro do pai dele.",
            );
        });
    })
    .response
    .on_hover_text(
        "Delphi: o container distribui os filhos em vez de deixá-los na posição do desenho. \
         Sentido é o eixo (linha empilha ao lado, coluna empilha embaixo), distribui é a sobra do \
         eixo (no começo, no fim, no centro ou repartida entre os filhos), alinha é o cruzamento \
         (esticar, topo, base ou centro) e espaço é o intervalo. Com flex ligado os filhos medem \
         o pai em Largura/Altura — px, % ou automático — e a tela acompanha o redimensionamento \
         da janela. Vale para o app em execução.",
    );
}

const JUSTIFICAS: &[(JustifyContent, &str)] = &[
    (JustifyContent::Start, "no começo"),
    (JustifyContent::End, "no fim"),
    (JustifyContent::Center, "no centro"),
    (JustifyContent::SpaceBetween, "repartida entre"),
    (JustifyContent::SpaceAround, "folga em volta"),
    (JustifyContent::SpaceEvenly, "folga igual"),
];

const ALINHAMENTOS: &[(AlignItems, &str)] = &[
    (AlignItems::Stretch, "esticar"),
    (AlignItems::Start, "no topo"),
    (AlignItems::End, "na base"),
    (AlignItems::Center, "no centro"),
    (AlignItems::Baseline, "na linha de base"),
];

/// Um combo curto para os valores fechados do layout: rótulo, texto da escolha atual, e a
/// lista. Devolve `true` quando o autor marcou outra — quem chama registra a mudança e fecha
/// o rascunho, como fazem os combos de sentido acima.
fn troca<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    titulo: &str,
    atual: &'static str,
    opcoes: &[(T, &'static str)],
    valor: &mut T,
) -> bool {
    field_label(ui, titulo);
    let mut marcou = false;
    egui::ComboBox::from_id_salt(id)
        .width(120.0)
        .selected_text(RichText::new(atual).size(11.5))
        .show_ui(ui, |ui| {
            for (opcao, rotulo) in opcoes {
                if ui.selectable_value(valor, *opcao, *rotulo).changed() {
                    marcou = true;
                }
            }
        });
    marcou
}

fn justificacao_texto(valor: JustifyContent) -> &'static str {
    JUSTIFICAS
        .iter()
        .find(|(opcao, _)| *opcao == valor)
        .map(|(_, rotulo)| *rotulo)
        .unwrap_or("no começo")
}

fn alinhamento_texto(valor: AlignItems) -> &'static str {
    ALINHAMENTOS
        .iter()
        .find(|(opcao, _)| *opcao == valor)
        .map(|(_, rotulo)| *rotulo)
        .unwrap_or("esticar")
}

fn sentido_texto(valor: FlexDirection) -> &'static str {
    match valor {
        FlexDirection::Row => "linha",
        FlexDirection::Column => "coluna",
        FlexDirection::RowReverse => "linha invertida",
        FlexDirection::ColumnReverse => "coluna invertida",
    }
}

/// O pai deste componente distribui os filhos por flex? É a única pergunta que decide se
/// limite, margem e crescimento existem: fora de um container flex o filho fica no `(x, y)`
/// do desenho e o Taffy nem olha para estes números.
///
/// Olha o documento gravado, não o rascunho: quem edita o flex do pai perde o rascunho ao
/// trocar de componente, então os dois nunca estão em edição ao mesmo tempo.
fn pai_distribui(raiz: &ComponentNode, alvo: &ComponentNode) -> bool {
    fn procura(node: &ComponentNode, alvo: ComponentId) -> Option<bool> {
        for child in &node.children {
            if child.id == alvo {
                return Some(node.layout.flex);
            }
            if let Some(resposta) = procura(child, alvo) {
                return Some(resposta);
            }
        }
        None
    }
    procura(raiz, alvo.id).unwrap_or(false)
}

/// O número que entra quando o autor tira um limite do `auto`: a medida que o componente já
/// tem, ou um valor que não fecha a caixa quando ela foi desenhada em `%` ou automática.
fn semente(dim: &Dimension, padrao: f32) -> f32 {
    match dim {
        Dimension::Px(valor) => *valor,
        _ => padrao,
    }
}

/// Limite, margem e crescimento de um componente dentro do pai flex — o `Constraints` e o
/// `Align` do Delphi, que hoje só se escreviam à mão no `.aether`.
fn draw_distribuicao(ui: &mut Ui, node: &mut ComponentNode, changed: &mut bool, commit: &mut bool) {
    let largura = semente(&node.layout.width, 160.0);
    let altura = semente(&node.layout.height, 32.0);
    for (id, titulo, valor, piso) in [
        (
            "min_width",
            "Largura mínima",
            &mut node.layout.min_width,
            largura,
        ),
        (
            "max_width",
            "Largura máxima",
            &mut node.layout.max_width,
            (largura * 4.0).max(480.0),
        ),
        (
            "min_height",
            "Altura mínima",
            &mut node.layout.min_height,
            altura,
        ),
        (
            "max_height",
            "Altura máxima",
            &mut node.layout.max_height,
            (altura * 6.0).max(240.0),
        ),
    ] {
        campo_medida(ui, id, titulo, valor, piso, changed, commit);
    }
    ui.horizontal_wrapped(|ui| {
        field_label(ui, "Margem");
        let bordas = &mut node.layout.margin;
        for (letra, lado) in [
            ("c", &mut bordas.top),
            ("b", &mut bordas.bottom),
            ("d", &mut bordas.right),
            ("e", &mut bordas.left),
        ] {
            let resposta = ui.add(
                egui::DragValue::new(lado)
                    .range(-200.0..=600.0)
                    .speed(0.5)
                    .prefix(letra),
            );
            record_edit(&resposta, changed, commit);
        }
    })
    .response
    .on_hover_text(
        "Margem em px de cada lado do componente dentro do pai: c cima, b baixo, d direita, \
         e esquerda. É o espaço que o flex respeita entre o vizinho e este aqui.",
    );
    ui.horizontal_wrapped(|ui| {
        let rotulo = field_label(ui, "Cresce");
        let resposta = ui
            .add(
                egui::DragValue::new(&mut node.layout.flex_grow)
                    .range(0.0..=10.0)
                    .speed(0.25),
            )
            .labelled_by(rotulo.id);
        record_edit(&resposta, changed, commit);
        ui.label(RichText::new("da sobra do eixo").size(11.0).color(MUTED));
    })
    .response
    .on_hover_text(
        "O `flex-grow` do CSS: quanto este componente ocupa da sobra do eixo do pai. Zero deixa \
         ele do tamanho do próprio Largura/Altura; dois componentes com 1 dividem a sobra meio a \
         meio, e um com 2 contra um com 1 leva dois terços.",
    );
}

/// O `TabOrder` da Object Inspector do Delphi: a casa do componente entre os irmãos quando o
/// Tab percorre a tela. Sem número ele fica onde foi desenhado; `numerar` escreve a casa que
/// ele já tem, para o clique não mover nada sozinho, e o número seguinte troca de lugar. A
/// linha de cima («2 de 4») é sempre a conta de quem percorre — a mesma da prancheta.
fn draw_tab_order(
    ui: &mut egui::Ui,
    raiz: &ComponentNode,
    draft: &mut ComponentNode,
    changed: &mut bool,
    commit: &mut bool,
) {
    ui.horizontal(|ui| {
        let casa_de_pintura = casa_de_pintura(raiz, draft);
        match &mut draft.layout.tab_order {
            Some(ordem) => {
                let rotulo = field_label(ui, "TabOrder");
                let resposta = ui
                    .add(egui::DragValue::new(ordem).range(0..=64).speed(1.0))
                    .labelled_by(rotulo.id);
                record_edit(&resposta, changed, commit);
                if ui
                    .add(egui::Button::new(RichText::new("auto").size(11.0)))
                    .clicked()
                {
                    draft.layout.tab_order = None;
                    *changed = true;
                    *commit = true;
                }
            }
            None => {
                ui.label(
                    RichText::new("TabOrder: onde foi desenhado")
                        .size(11.5)
                        .color(MUTED),
                );
                if ui
                    .add(egui::Button::new(RichText::new("numerar").size(11.0)))
                    .clicked()
                {
                    draft.layout.tab_order = casa_de_pintura;
                    *changed = true;
                    *commit = true;
                }
            }
        }
    })
    .response
    .on_hover_text(
        "O `TabOrder` do Delphi. Sem número, o Tab visita o componente na ordem em que ele foi \
         desenhado; com um número, ele troca de lugar com os irmãos — zero vai para a frente, \
         mesmo contra quem só estava lá por acaso. Quem lê com o leitor de tela ouve a casa \
         («2 de 4») e anda pelo mesmo caminho.",
    );
}

/// A casa que o componente ocupa hoje por ter sido desenhado nesta posição entre os irmãos.
fn casa_de_pintura(raiz: &ComponentNode, alvo: &ComponentNode) -> Option<i32> {
    fn procura(node: &ComponentNode, alvo: &ComponentNode) -> Option<i32> {
        for (casa, filho) in node.children.iter().enumerate() {
            if filho.id == alvo.id {
                return Some(casa as i32);
            }
            if let Some(casa) = procura(filho, alvo) {
                return Some(casa);
            }
        }
        None
    }
    procura(raiz, alvo)
}

/// O editor de uma `Dimension`: o modo (`auto`, `px`, `%`) num combo curto e o número quando
/// ele existe. Sair do `auto` semeia com a medida que o componente já tem, senão trocar de
/// modo apagaria a caixa que o autor acabou de desenhar.
fn campo_medida(
    ui: &mut Ui,
    id: &str,
    titulo: &str,
    valor: &mut Dimension,
    semente: f32,
    changed: &mut bool,
    commit: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.push_id(id, |ui| {
            field_label(ui, titulo);
            let modo = match valor {
                Dimension::Auto => "auto",
                Dimension::Px(_) => "px",
                Dimension::Percent(_) => "%",
            };
            let mut novo_modo = modo;
            let mut escolheu = false;
            egui::ComboBox::from_id_salt("modo")
                .width(54.0)
                .selected_text(RichText::new(modo).size(11.5))
                .show_ui(ui, |ui| {
                    for opcao in ["auto", "px", "%"] {
                        if ui.selectable_value(&mut novo_modo, opcao, opcao).clicked() {
                            escolheu = true;
                        }
                    }
                });
            if escolheu {
                *valor = match novo_modo {
                    "px" => Dimension::Px(semente),
                    "%" => Dimension::Percent(50.0),
                    _ => Dimension::Auto,
                };
                *changed = true;
                *commit = true;
                return;
            }
            if let Dimension::Px(numero) | Dimension::Percent(numero) = valor {
                let resposta = ui.add(
                    egui::DragValue::new(numero)
                        .range(0.0..=if modo == "%" { 100.0 } else { 4096.0 })
                        .suffix(if modo == "%" { "%" } else { " px" }),
                );
                record_edit(&resposta, changed, commit);
            }
        });
    });
}

/// Os estilos prontos de cada componente, com o nome que se lê e a classe que aplica.
fn estilos_prontos(tipo: &ComponentType) -> &'static [(&'static str, &'static str)] {
    match tipo {
        ComponentType::Text => &[
            ("Título", "title"),
            ("Subtítulo", "subtitle"),
            ("Legenda", "caption"),
            ("Link", "link"),
            ("Etiqueta", "chip"),
        ],
        ComponentType::Button => &[
            ("Principal", "btn-primary"),
            ("Secundário", "btn-secondary"),
            ("Discreto", "btn-ghost"),
            ("Perigo", "btn-danger"),
        ],
        ComponentType::Container | ComponentType::GroupBox | ComponentType::ScrollView => {
            &[("Cartão", "card")]
        }
        _ => &[],
    }
}

/// Um estilo de cada vez: o novo tira os outros da mesma família, e clicar no que já está
/// tira. A caixa cresce quando a letra nova não caberia nela.
fn vestir_estilo(draft: &mut ComponentNode, classe: &str, resolver: &StyleResolver) {
    let tinha = draft.classes.iter().any(|c| c == classe);
    let familia = estilos_prontos(&draft.component_type);
    draft
        .classes
        .retain(|c| familia.iter().all(|(_, outra)| c != outra));
    if tinha {
        return;
    }
    draft.classes.push(classe.to_string());
    if draft.component_type == ComponentType::Text
        && let Dimension::Px(altura) = draft.layout.height
    {
        let linha = (resolver.resolve_node(draft).state.base.font_size * 1.35).ceil();
        draft.layout.height = Dimension::Px(altura.max(linha));
    }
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
        PropertyValue::Number(number) => Some(panel::row(ui, &label, 88.0, |ui| {
            ui.add_sized(
                [88.0, 28.0],
                egui::DragValue::new(number).range(number_range(key)),
            )
        })),
        PropertyValue::Boolean(value) => Some(panel::row(ui, &label, 32.0, |ui| {
            ui.add(egui::Checkbox::without_text(value))
        })),
        PropertyValue::Color(color) => Some(panel::row(ui, &label, 120.0, |ui| {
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
        panel::empty_state(ui, "Este componente não mostra campos de fonte.");
        return false;
    }
    if fontes.is_empty() {
        panel::empty_state(
            ui,
            "Nenhuma fonte no projeto — use Projeto › Fontes de dados.",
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
        let tipo = campos
            .iter()
            .find(|(nome, _)| nome == &nome_campo)
            .map(|(_, tipo)| *tipo)
            .unwrap_or("");
        // A coluna se escolhe digitando, não rolando a lista inteira: o campo mostra a
        // coluna ligada e vira busca enquanto tem o cursor. Numa tabela importada de 40
        // colunas, achar `telefone` no suspenso era rolar até o fim.
        let filtro_id = ui.id().with("campo_filtro");
        let mut texto = ui
            .data(|d| d.get_temp::<String>(filtro_id))
            .unwrap_or_else(|| nome_campo.clone());
        let resposta = ui
            .horizontal(|ui| {
                field_label(ui, "Campo");
                let caixa = ui.add_sized(
                    [150.0, 24.0],
                    egui::TextEdit::singleline(&mut texto)
                        .id_salt("data_campo")
                        .hint_text("escolher…")
                        .font(egui::FontId::monospace(11.5))
                        .margin(egui::vec2(6.0, 3.0)),
                );
                if !tipo.is_empty() {
                    ui.label(RichText::new(tipo).size(10.5).color(MUTED));
                }
                caixa
            })
            .inner;
        // Igual ao valor não é busca: sem digitar nada a lista se mostra inteira.
        let alvo = if texto == nome_campo {
            String::new()
        } else {
            texto.trim().to_lowercase()
        };
        let opções: Vec<&str> = campos
            .iter()
            .filter(|(nome, _)| alvo.is_empty() || nome.to_lowercase().contains(&alvo))
            .map(|(nome, _)| nome.as_str())
            .collect();
        let busca_id = ui.id().with("campo_busca");
        // O egui só desenha a suspensa que alguém abriu: sem `open_popup` o
        // `popup_below_widget` devolve `None` e a lista nunca aparece.
        let aberta = ui.memory(|m| m.is_popup_open(busca_id));
        if (resposta.has_focus() || aberta) && !opções.is_empty() {
            ui.memory_mut(|m| m.open_popup(busca_id));
            let mut marcio: Option<String> = None;
            egui::containers::popup::popup_below_widget(
                ui,
                busca_id,
                &resposta,
                egui::containers::popup::PopupCloseBehavior::IgnoreClicks,
                |ui| {
                    ui.set_min_width(resposta.rect.width().max(150.0));
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for nome in &opções {
                        // Pega no aperto, não na soltura: no quadro do aperto o egui já
                        // devolve o foco do campo, então na soltura a suspensa não estaria
                        // desenhada e o escolha se perderia.
                        if ui
                            .selectable_label(
                                *nome == nome_campo.as_str(),
                                RichText::new(*nome).monospace().size(12.0),
                            )
                            .is_pointer_button_down_on()
                        {
                            marcio = Some((*nome).to_string());
                        }
                    }
                },
            );
            if let Some(nome) = marcio {
                nome_campo = nome;
                texto = nome_campo.clone();
                ui.memory_mut(|m| m.close_popup());
            }
        } else if aberta {
            ui.memory_mut(|m| m.close_popup());
        }
        // Enter fecha o gesto: um acerto escolhe; mais de um deixa o autor bater na lista.
        let confirmou = resposta.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if confirmou && opções.len() == 1 {
            nome_campo = opções[0].to_string();
        }
        if confirmou || resposta.lost_focus() || !resposta.has_focus() {
            texto = nome_campo.clone();
        }
        ui.data_mut(|d| d.insert_temp(filtro_id, texto));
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
    aplicar_previa_caixa(draft, fontes);
    true
}

/// Quantas linhas da fonte entram na prévia do desenho. É mostra, não cópia do banco:
/// o app lê a fonte inteira quando abre.
const LINHAS_DA_PRANCHETA: usize = 40;

/// A coluna inteira de uma fonte, um texto por registro — o que a lista ou a caixa mostra.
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

/// Liga o `ListView` ou o `ComboBox` e traz a coluna para a prancheta: o retângulo
/// mostra as linhas reais da fonte em vez de ficar vazio. Itens escritos à mão não
/// são apagados.
fn aplicar_previa_caixa(draft: &mut ComponentNode, fontes: &[DataSource]) {
    if !matches!(
        draft.component_type,
        ComponentType::ListView | ComponentType::ComboBox
    ) || !itens_estao_vazios(draft)
    {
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
        Some(acao) => format!("{} › {}", acao.fonte, acao.op.rotulo()),
        None => "dados…".into(),
    };
    let cor = if cursor.is_some() { ACCENT } else { MUTED };
    ui.menu_button(RichText::new(rotulo).size(11.0).color(cor), |ui| {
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
    })
    .response
    .on_hover_text("Move o cursor de uma fonte quando este evento dispara");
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
        None => "ir para…".into(),
    };
    let cor = if nav.is_some() { ACCENT } else { MUTED };
    ui.menu_button(RichText::new(rotulo).size(11.0).color(cor), |ui| {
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
    })
    .response
    .on_hover_text("Para onde este evento leva o app");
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

/// O que uma linha da aba Eventos precisa saber do resto do projeto.
struct ContextoEventos<'a> {
    nomes: Vec<&'a NomeEvento>,
    funcoes: &'a [String],
    telas: &'a [String],
    fontes: Vec<String>,
}

#[derive(Default)]
struct PedidoEvento {
    mudou: bool,
    abrir: bool,
}

/// A função que o evento chama hoje, se chama alguma.
fn funcao_do_evento(
    draft: &ComponentNode,
    quem: Option<&NomeEvento>,
    evento: &str,
) -> Option<String> {
    let derivada = || quem.map(|q| q.funcao.clone());
    match draft.events.iter().find(|b| b.event_name == evento) {
        Some(binding) => match &binding.handler {
            EventHandler::CallFunction(nome) => Some(nome.clone()),
            EventHandler::RustCode(_) => derivada(),
            EventHandler::SetProperty(..) => {
                (binding.nav.is_some() || binding.cursor.is_some()).then(derivada)?
            }
        },
        None => quem.filter(|q| q.herdada).map(|q| q.funcao.clone()),
    }
}

/// Aponta o evento para `funcao`, criando o vínculo quando não há.
fn atribuir(draft: &mut ComponentNode, evento: &str, funcao: &str) {
    let handler = EventHandler::CallFunction(funcao.to_string());
    match draft.events.iter_mut().find(|b| b.event_name == evento) {
        Some(binding) => binding.handler = handler,
        None => {
            let binding = EventBinding::new(draft.id, evento, handler);
            draft.events.push(binding);
        }
    }
}

/// Nome de função Rust a partir do que o autor digitou.
fn nome_de_funcao(digitado: &str) -> String {
    let mut nome = String::new();
    for c in digitado.trim().chars() {
        let c = match c.to_lowercase().next().unwrap_or(c) {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            outro => outro,
        };
        if c.is_ascii_alphanumeric() {
            nome.push(c);
        } else if !nome.is_empty() && !nome.ends_with('_') {
            nome.push('_');
        }
    }
    let nome = nome.trim_end_matches('_').to_string();
    if nome.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n_{nome}")
    } else {
        nome
    }
}

/// Uma linha do Object Inspector: o evento, a função que ele chama e o botão de ir ao código.
fn linha_de_evento(
    ui: &mut Ui,
    draft: &mut ComponentNode,
    evento: &str,
    contexto: &ContextoEventos<'_>,
) -> PedidoEvento {
    let mut pedido = PedidoEvento::default();
    let quem = contexto.nomes.iter().copied().find(|n| n.evento == evento);
    let atual = funcao_do_evento(draft, quem, evento);
    let vinculado = draft.events.iter().any(|b| b.event_name == evento);
    let pela_escrita = !vinculado && atual.is_some();

    let rotulo = ui
        .add(
            egui::Label::new(
                RichText::new(event_name(evento))
                    .size(12.0)
                    .strong()
                    .color(TEXT),
            )
            .sense(egui::Sense::click())
            .selectable(false),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Duplo clique cria a função, se faltar, e abre o código");
    pedido.abrir = rotulo.double_clicked();

    let mut escolha: Option<Option<String>> = None;
    let mut digitada: Option<String> = None;
    ui.horizontal(|ui| {
        let texto = match &atual {
            Some(nome) => RichText::new(nome).monospace().size(11.5).color(ACCENT),
            None => RichText::new("nenhuma função").size(11.5).color(MUTED),
        };
        egui::ComboBox::from_id_salt(("funcao_do_evento", evento))
            .width((ui.available_width() - 76.0).max(90.0))
            .truncate()
            .selected_text(texto)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                if pela_escrita {
                    ui.label(
                        RichText::new("ligada pelo nome do componente")
                            .size(10.5)
                            .color(MUTED),
                    );
                } else if ui.selectable_label(atual.is_none(), "(nenhuma)").clicked() {
                    escolha = Some(None);
                }
                for funcao in contexto.funcoes {
                    if ui
                        .selectable_label(
                            atual.as_deref() == Some(funcao.as_str()),
                            RichText::new(funcao).monospace().size(11.5),
                        )
                        .clicked()
                    {
                        escolha = Some(Some(funcao.clone()));
                    }
                }
                ui.separator();
                let id = egui::Id::new(("funcao_nova", draft.id.0, evento));
                let mut nova: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                let campo = ui.add(
                    egui::TextEdit::singleline(&mut nova)
                        .hint_text("outro nome + Enter")
                        .desired_width(f32::INFINITY),
                );
                if campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let nome = nome_de_funcao(&nova);
                    if !nome.is_empty() {
                        digitada = Some(nome);
                        nova.clear();
                    }
                }
                ui.data_mut(|d| d.insert_temp(id, nova));
                if escolha.is_some() || digitada.is_some() {
                    ui.memory_mut(|m| m.close_popup());
                }
            });
        let (texto, dica) = if atual.is_some() {
            ("Código", "Abre a função no editor")
        } else {
            ("Criar", "Cria a função deste evento e abre o editor")
        };
        pedido.abrir |= ui.button(texto).on_hover_text(dica).clicked();
    });

    if let Some(nome) = digitada {
        atribuir(draft, evento, &nome);
        pedido.mudou = true;
        pedido.abrir = true;
    } else if let Some(escolha) = escolha {
        match escolha {
            Some(nome) => {
                atribuir(draft, evento, &nome);
                pedido.mudou = true;
            }
            None => pedido.mudou = unbind_event(draft, evento),
        }
    }

    if draft
        .events
        .iter()
        .any(|b| b.event_name == evento && matches!(b.handler, EventHandler::RustCode(_)))
    {
        ui.label(
            RichText::new("código solto do modelo antigo: não roda. Escolha ou crie uma função.")
                .size(10.5)
                .color(panel::BAD),
        );
    }

    // O que o evento faz além da função: trocar de tela e mover o cursor de uma fonte.
    let binding = draft.events.iter().find(|b| b.event_name == evento);
    let mut nav = binding.and_then(|b| b.nav.clone());
    let mut cursor = binding.and_then(|b| b.cursor.clone());
    let antes = (nav.clone(), cursor.clone());
    ui.horizontal(|ui| {
        ui.label(RichText::new("e também").size(10.5).color(MUTED));
        nav_button(ui, &mut nav, contexto.telas);
        cursor_button(ui, &mut cursor, &contexto.fontes);
    });
    if antes != (nav.clone(), cursor.clone()) {
        // Navegar sem código ainda precisa de um vínculo: a função nasce vazia.
        if !draft.events.iter().any(|b| b.event_name == evento)
            && let Some(quem) = quem
        {
            atribuir(draft, evento, &quem.funcao);
        }
        if let Some(binding) = draft.events.iter_mut().find(|b| b.event_name == evento) {
            binding.nav = nav;
            binding.cursor = cursor;
            pedido.mudou = true;
        }
    }
    ui.add_space(8.0);
    pedido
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
        "onSwipeLeft" => "Deslizar ← esquerda",
        "onSwipeRight" => "Deslizar direita →",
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
    fn um_estilo_pronto_troca_o_outro_e_a_caixa_acompanha_a_letra() {
        let doc = DesignDocument::default();
        let resolver = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
        let mut texto = ComponentNode::new(ComponentType::Text);
        texto.layout.height = Dimension::Px(20.0);
        texto.classes = vec!["italico-meu".into()];
        vestir_estilo(&mut texto, "title", &resolver);
        assert_eq!(texto.classes, ["italico-meu", "title"]);
        let Dimension::Px(altura) = texto.layout.height else {
            panic!("altura em px");
        };
        assert!(altura >= 32.0, "o título de 24 px não cabe em 20: {altura}");
        vestir_estilo(&mut texto, "caption", &resolver);
        assert_eq!(texto.classes, ["italico-meu", "caption"], "um de cada vez");
        assert_eq!(texto.layout.height, Dimension::Px(altura), "nunca encolhe");
        vestir_estilo(&mut texto, "caption", &resolver);
        assert_eq!(texto.classes, ["italico-meu"], "clicar no marcado tira");
    }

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
    fn nome_digitado_vira_identificador_rust() {
        assert_eq!(nome_de_funcao("  Salvar Pedido! "), "salvar_pedido");
        assert_eq!(nome_de_funcao("Ação_já"), "acao_ja");
        assert_eq!(nome_de_funcao("2 vias"), "n_2_vias");
        assert_eq!(nome_de_funcao("?!"), "");
    }

    #[test]
    fn atribuir_cria_o_vinculo_e_troca_sem_duplicar() {
        let mut node = ComponentNode::new(ComponentType::Button);
        assert_eq!(funcao_do_evento(&node, None, "onClick"), None);
        atribuir(&mut node, "onClick", "salvar");
        atribuir(&mut node, "onClick", "gravar");
        assert_eq!(node.events.len(), 1);
        assert_eq!(
            funcao_do_evento(&node, None, "onClick").as_deref(),
            Some("gravar")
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
            ttl: None,
            escrita: None,
        }]
    }

    #[test]
    fn a_lista_e_a_caixa_ligadas_recebem_as_linhas_da_fonte_na_prancheta() {
        let fontes = fornecedores();
        let bind = DataBind {
            fonte: "fornecedor".into(),
            campo: "razao".into(),
        };

        let mut lista = ComponentNode::new(ComponentType::ListView);
        lista.data_bind = Some(bind.clone());
        aplicar_previa_caixa(&mut lista, &fontes);
        assert_eq!(
            lista.properties.get("items"),
            Some(&PropertyValue::String("Delta\nEcho".into())),
            "a prancheta mostra as linhas reais, não um retângulo vazio"
        );

        // A caixa ligada recebe a mesma coluna: o preview do ComboBox lê `items`.
        let mut caixa = ComponentNode::new(ComponentType::ComboBox);
        caixa.data_bind = Some(bind.clone());
        aplicar_previa_caixa(&mut caixa, &fontes);
        assert_eq!(
            caixa.properties.get("items"),
            Some(&PropertyValue::String("Delta\nEcho".into())),
            "a suspensa mostra as opções reais da fonte"
        );

        // Item escrito à mão manda: ligar a fonte não apaga o desenho do autor.
        let mut autoral = ComponentNode::new(ComponentType::ListView)
            .with_property("items", PropertyValue::String("um\ndois".into()));
        autoral.data_bind = Some(bind.clone());
        aplicar_previa_caixa(&mut autoral, &fontes);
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
        aplicar_previa_caixa(&mut torto, &fontes);
        assert!(torto.properties.get("items").is_none());
    }

    /// A busca de coluna precisa de uma tabela larga para ter o que filtrar.
    fn doze_colunas() -> Vec<DataSource> {
        use aether_core::{DataField, FieldType};
        let nomes = [
            "id", "nome", "razao", "endereco", "telefone", "cidade", "ativo", "cep", "pais",
            "moeda", "notas", "selo",
        ];
        vec![DataSource {
            nome: "fornecedor".into(),
            campos: nomes
                .iter()
                .map(|n| DataField {
                    nome: (*n).to_string(),
                    tipo: FieldType::Texto,
                })
                .collect(),
            linhas: Vec::new(),
            origem: None,
            ttl: None,
            escrita: None,
        }]
    }

    /// O que o quadro pintou de texto, com a caixa de cada trecho.
    fn textos_pintados(formas: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn desce(forma: &egui::Shape, fora: &mut Vec<(String, egui::Rect)>) {
            match forma {
                egui::Shape::Text(t) => fora.push((
                    t.galley.text().to_string(),
                    egui::Rect::from_min_size(t.pos, t.galley.size()),
                )),
                egui::Shape::Vec(lista) => {
                    for s in lista {
                        desce(s, fora);
                    }
                }
                _ => {}
            }
        }
        let mut fora = Vec::new();
        for forma in formas {
            desce(&forma.shape, &mut fora);
        }
        fora
    }

    /// A coluna se escolhe digitando: com o cursor no campo, o que se digita filtra a
    /// lista, um clique na linha que sobrou liga a coluna, e o texto torto que não virou
    /// escolha não deixa rastro no desenho.
    #[test]
    fn a_busca_de_coluna_filtra_e_escolhe() {
        let ctx = egui::Context::default();
        let fontes = doze_colunas();
        let mut draft = ComponentNode::new(ComponentType::ListView);
        draft.data_bind = Some(DataBind {
            fonte: "fornecedor".into(),
            campo: String::new(),
        });
        let entrada_base = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let desenhar = |app: &mut ComponentNode, entrada: egui::RawInput| {
            let fontes = fontes.clone();
            ctx.run(entrada, |ctx| {
                egui::Area::new(egui::Id::new("ligacao"))
                    .fixed_pos(egui::pos2(20.0, 20.0))
                    .show(ctx, |ui| {
                        ui.set_width(360.0);
                        draw_data_bind(ui, app, &fontes);
                    });
            })
        };
        let mut entrada = entrada_base.clone();
        // O primeiro quadro de um Context novo não pinta texto: aquece antes de medir.
        desenhar(&mut draft, entrada.clone());
        let saida = desenhar(&mut draft, entrada.clone());
        let rótulos = textos_pintados(&saida.shapes);
        let campo = rótulos
            .iter()
            .find(|(t, _)| t == "Campo")
            .map(|(_, c)| *c)
            .expect("o inspetor não pintou o rótulo Campo");
        assert_eq!(
            rótulos.iter().filter(|(t, _)| t == "telefone").count(),
            0,
            "a lista de colunas se mostra sem o autor pedir"
        );

        // Clique no campo: a caixa fica à direita do rótulo.
        let ponto = egui::pos2(campo.max.x + 26.0, campo.center().y);
        let mut caixa = None;
        for quadro in 0..4 {
            entrada.events = if quadro == 0 {
                vec![egui::Event::PointerMoved(ponto)]
            } else if quadro == 1 {
                vec![botao(ponto, true)]
            } else if quadro == 2 {
                vec![botao(ponto, false)]
            } else {
                "tel"
                    .chars()
                    .map(|c| egui::Event::Text(c.to_string()))
                    .collect()
            };
            let saida = desenhar(&mut draft, entrada.clone());
            let pintados = textos_pintados(&saida.shapes);
            caixa = pintados
                .iter()
                .find(|(t, _)| t == "telefone")
                .map(|(_, c)| *c)
                .or(caixa);
            if quadro == 3 {
                assert_eq!(
                    pintados.iter().filter(|(t, _)| t == "telefone").count(),
                    1,
                    "a busca por `tel` não revelou a coluna"
                );
                for torto in ["endereco", "cidade", "moeda"] {
                    assert!(
                        !pintados.iter().any(|(t, _)| t == torto),
                        "a busca por `tel` ainda pinta {torto}"
                    );
                }
            }
        }
        let caixa = caixa.expect("a coluna filtrada não apareceu na lista");

        // Clique na linha que sobrou: é a ligação que entra no desenho.
        let alvo = caixa.center();
        for quadro in 0..3 {
            entrada.events = if quadro == 0 {
                vec![egui::Event::PointerMoved(alvo)]
            } else if quadro == 1 {
                vec![botao(alvo, true)]
            } else {
                vec![botao(alvo, false)]
            };
            desenhar(&mut draft, entrada.clone());
        }
        assert_eq!(
            draft.data_bind.as_ref().map(|b| b.campo.as_str()),
            Some("telefone"),
            "clicar a linha filtrada não ligou a coluna"
        );

        // A lista era a busca, não uma janela: escolhida a coluna e saído do campo,
        // ela some e o rótulo volta a ser só o nome ligado.
        let saida = desenhar(&mut draft, entrada.clone());
        let pintados = textos_pintados(&saida.shapes);
        for torto in ["endereco", "cidade", "moeda"] {
            assert!(
                !pintados.iter().any(|(t, _)| t == torto),
                "a lista de colunas ficou aberta depois da escolha"
            );
        }
        let no_campo = |c: egui::Rect| {
            c.center().y > campo.center().y - 14.0
                && c.center().y < campo.center().y + 14.0
                && c.center().x > campo.max.x
        };
        assert!(
            pintados
                .iter()
                .any(|(t, c)| t == "telefone" && no_campo(*c)),
            "o campo não mostra a coluna escolhida"
        );
    }

    /// O autocompletar de classes estava escrito no código mas nunca aparecia na tela:
    /// a suspensa do egui só é desenhada para quem a abre. Bater no campo, digitar e
    /// pegar a sugestão pelo aperto é o gesto do autor.
    #[test]
    fn o_autocompletar_de_classe_surge_na_tela_e_escolhe() {
        let ctx = egui::Context::default();
        let doc = DesignDocument::default();
        let hints = StyleHints::new(&doc);
        let node = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let mut inspetor = ObjectInspector {
            tab: InspectorTab::Style,
            ..Default::default()
        };
        let mut entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..Default::default()
        };
        let mut gravados: Vec<ComponentNode> = Vec::new();
        let mut pintar = |events: Vec<egui::Event>| {
            entrada.events = events;
            let saida = ctx.run(entrada.clone(), |ctx| {
                egui::Area::new(egui::Id::new("inspetor"))
                    .fixed_pos(egui::pos2(20.0, 20.0))
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        gravados.extend(inspetor.draw(ui, Some(&node), false, &hints));
                    });
            });
            textos_pintados(&saida.shapes)
        };
        let _ = pintar(Vec::new());
        let títulos = pintar(Vec::new());
        assert!(
            !títulos.iter().any(|(t, _)| t == "bg-blue-600"),
            "a sugestão aparece sem o autor pedir"
        );
        let titulo = títulos
            .iter()
            .find(|(t, _)| t == "CLASSES")
            .map(|(_, c)| *c)
            .expect("a aba Estilo não pintou o rótulo CLASSES");
        // A caixa de classes é a linha inteira logo abaixo do rótulo da seção.
        let ponto = egui::pos2(titulo.center().x, titulo.max.y + 16.0);
        pintar(vec![egui::Event::PointerMoved(ponto)]);
        pintar(vec![botao(ponto, true)]);
        pintar(vec![botao(ponto, false)]);
        let _ = pintar(
            "bg-blue-6"
                .chars()
                .map(|c| egui::Event::Text(c.to_string()))
                .collect(),
        );
        // Um `Area` novo gasta o primeiro quadro medindo a si mesmo: a lista aparece
        // no quadro seguinte, igual ao que o autor vê na janela.
        let pintados = pintar(Vec::new());
        let sugestão = pintados
            .iter()
            .find(|(t, _)| t == "bg-blue-600")
            .map(|(_, c)| *c)
            .expect("o autocompletar não pintou a sugestão");
        assert!(
            sugestão.min.y >= ponto.y,
            "a sugestão saiu da suspensa: {sugestão:?}"
        );

        let alvo = sugestão.center();
        pintar(vec![egui::Event::PointerMoved(alvo)]);
        pintar(vec![botao(alvo, true)]);
        let token = gravados
            .last()
            .and_then(|g| g.classes.first())
            .map(String::as_str);
        assert_eq!(
            token,
            Some("bg-blue-600"),
            "apertar a sugestão não escreveu o token no desenho"
        );
    }

    /// A seção de acessibilidade do inspetor lê o rascunho, não o arquivo: o nome que se digita
    /// muda a fala pintada no mesmo quadro, e a casa do Tab vem dos vizinhos reais da tela.
    #[test]
    fn o_inspetor_escreve_o_nome_que_o_leitor_fala() {
        let mut rotulo = ComponentNode::new(ComponentType::Text).with_name("Cliente_rotulo");
        rotulo
            .properties
            .set("text", PropertyValue::String("Cliente".into()));
        let mut campo = ComponentNode::new(ComponentType::TextInput).with_name("Cliente_campo");
        campo.layout.y = 60.0;
        let campo_id = campo.id;
        let doc = DesignDocument::new("Pedido").with_root(
            ComponentNode::new(ComponentType::Container)
                .with_name("Forma")
                .with_child(rotulo)
                .with_child(campo),
        );
        let hints = StyleHints::new(&doc);
        assert_eq!(
            hints.raiz.id, doc.root.id,
            "o inspetor lê a tela do documento"
        );
        let alvo = doc.root.find(campo_id).unwrap();

        let ctx = egui::Context::default();
        let mut inspetor = ObjectInspector::default();
        let mut entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..Default::default()
        };
        let mut gravados: Vec<ComponentNode> = Vec::new();
        let mut pintar = |events: Vec<egui::Event>| {
            entrada.events = events;
            let saida = ctx.run(entrada.clone(), |ctx| {
                egui::Area::new(egui::Id::new("inspetor"))
                    .fixed_pos(egui::pos2(20.0, 20.0))
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        gravados.extend(inspetor.draw(ui, Some(alvo), false, &hints));
                    });
            });
            textos_pintados(&saida.shapes)
        };
        let _ = pintar(Vec::new());
        let pintados = pintar(Vec::new());
        assert!(
            pintados.iter().any(|(t, _)| t == "Cliente, campo de texto"),
            "sem nome escrito a fala tinha de vir do rótulo de antes: {pintados:?}"
        );
        assert!(
            pintados.iter().any(|(t, _)| t == "1 de 1"),
            "a casa do Tab não apareceu na tela"
        );

        let rótulo = pintados
            .iter()
            .find(|(t, _)| t == "Nome para o leitor")
            .map(|(_, c)| *c)
            .expect("a seção de acessibilidade não pintou o campo do nome");
        let ponto = egui::pos2(rótulo.center().x, rótulo.max.y + 12.0);
        pintar(vec![egui::Event::PointerMoved(ponto)]);
        pintar(vec![botao(ponto, true)]);
        pintar(vec![botao(ponto, false)]);
        let ditado = pintar(
            "Nome do cliente"
                .chars()
                .map(|c| egui::Event::Text(c.to_string()))
                .collect(),
        );
        assert!(
            ditado
                .iter()
                .any(|(t, _)| t == "Nome do cliente, campo de texto"),
            "o nome digitado não mudou a fala na hora: {ditado:?}"
        );
        pintar(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let gravado = gravados.last().expect("Enter não devolveu o rascunho");
        assert_eq!(
            gravado.accessible_name.as_deref(),
            Some("Nome do cliente"),
            "o que o autor escreveu não chegou ao documento"
        );
    }

    #[test]
    fn o_papel_de_cada_controle_e_o_que_se_ouve() {
        assert_eq!(
            rotulo_do_papel(papel_acessivel(&ComponentType::TextInput)),
            "campo de texto"
        );
        assert_eq!(
            rotulo_do_papel(papel_acessivel(&ComponentType::Memo)),
            "área de texto"
        );
        assert_eq!(
            rotulo_do_papel(papel_acessivel(&ComponentType::Container)),
            "sem papel próprio"
        );
    }

    /// A tela de trabalho: um botão de 120×32 dentro de um container que distribui — ou não.
    fn tela_caixa(flex: bool) -> (DesignDocument, ComponentId) {
        let mut filho = ComponentNode::new(ComponentType::Button).with_name("Ok");
        filho.layout.width = Dimension::Px(120.0);
        filho.layout.height = Dimension::Px(32.0);
        let id = filho.id;
        let mut caixa = ComponentNode::new(ComponentType::Container).with_name("Caixa");
        caixa.layout.flex = flex;
        let doc = DesignDocument::new("T").with_root(caixa.with_child(filho));
        (doc, id)
    }

    /// Uma caixa flex dentro de outra caixa flex: quem está no meio tem Margem (da mãe, que
    /// distribui) e Padding (da própria, que também distribui). É o desenho que obriga a escolha
    /// do campo a ser provada, e não presumida.
    fn caixa_no_meio() -> (DesignDocument, ComponentId) {
        let neto = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let mut meio = ComponentNode::new(ComponentType::Container).with_name("Meio");
        meio.layout.flex = true;
        meio.layout.margin.top = 3.0;
        let id = meio.id;
        let mut raiz = ComponentNode::new(ComponentType::Container).with_name("Raiz");
        raiz.layout.flex = true;
        let doc = DesignDocument::new("T").with_root(raiz.with_child(meio.with_child(neto)));
        (doc, id)
    }

    /// Pinta o inspetor sobre o documento e devolve o que escreveu na tela.
    fn pintar(
        ctx: &egui::Context,
        doc: &DesignDocument,
        alvo: &ComponentNode,
        inspetor: &mut ObjectInspector,
        eventos: Vec<egui::Event>,
        gravados: &mut Vec<ComponentNode>,
    ) -> Vec<(String, egui::Rect)> {
        let hints = StyleHints::new(doc);
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                // Alto o bastante para a prancheta inteira caber: quando o conteúdo passa da
                // tela, o egui empurra a Area para cima e o retângulo lido no quadro anterior
                // já não é o do botão que se aperta.
                egui::vec2(1280.0, 1600.0),
            )),
            events: eventos,
            ..Default::default()
        };
        let saida = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("inspetor"))
                .fixed_pos(egui::pos2(20.0, 20.0))
                .show(ctx, |ui| {
                    ui.set_width(340.0);
                    gravados.extend(inspetor.draw(ui, Some(alvo), false, &hints));
                });
        });
        textos_pintados(&saida.shapes)
    }

    /// O retângulo de quem pintou `texto`, ou o pânico — sem o campo na tela o teste abaixo
    /// não tem o que apertar.
    fn caixa_de(pintado: &[(String, egui::Rect)], texto: &str) -> egui::Rect {
        pintado
            .iter()
            .find(|(t, _)| t == texto)
            .map(|(_, c)| *c)
            .unwrap_or_else(|| {
                panic!(
                    "o inspetor não pintou «{texto}»: {:?}",
                    pintado.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
                )
            })
    }

    /// Move o cursor e aperta: os dois quadros que o egui precisa para chamar isto de clique.
    fn aperta(
        ctx: &egui::Context,
        doc: &DesignDocument,
        alvo: &ComponentNode,
        inspetor: &mut ObjectInspector,
        gravados: &mut Vec<ComponentNode>,
        ponto: egui::Pos2,
    ) {
        quadro(
            ctx,
            doc,
            alvo,
            inspetor,
            gravados,
            vec![egui::Event::PointerMoved(ponto)],
        );
        quadro(ctx, doc, alvo, inspetor, gravados, vec![botao(ponto, true)]);
        quadro(
            ctx,
            doc,
            alvo,
            inspetor,
            gravados,
            vec![botao(ponto, false)],
        );
    }

    fn quadro(
        ctx: &egui::Context,
        doc: &DesignDocument,
        alvo: &ComponentNode,
        inspetor: &mut ObjectInspector,
        gravados: &mut Vec<ComponentNode>,
        eventos: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        pintar(ctx, doc, alvo, inspetor, eventos, gravados)
    }

    /// O pai é quem decide: limite, margem e crescimento só existem para quem vive dentro de
    /// um container flex. Num desenho todo absoluto o Taffy nem olha estes números, e mostrar
    /// o campo seria prometer o que a tela não faz.
    #[test]
    fn a_distribuicao_e_dos_filhos_de_quem_distribui() {
        let ctx = egui::Context::default();
        let (doc, id) = tela_caixa(false);
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        for ausente in ["Largura mínima", "Altura máxima", "Margem", "Cresce"] {
            assert!(
                !pintado.iter().any(|(t, _)| t == ausente),
                "o inspetor oferece {ausente} a quem tem pai absoluto"
            );
        }

        let (doc, id) = tela_caixa(true);
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        for presente in [
            "DISTRIBUIÇÃO",
            "Largura mínima",
            "Largura máxima",
            "Altura mínima",
            "Altura máxima",
            "Margem",
            "Cresce",
        ] {
            assert!(
                pintado.iter().any(|(t, _)| t == presente),
                "filho de container flex sem o campo {presente}: {:?}",
                pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
            );
        }
    }

    /// Margem é um lado de cada vez: apertar o `c` e digitar 8 move a borda de cima e deixa as
    /// outras três onde o autor as deixou.
    #[test]
    fn a_margem_escreve_so_no_lado_marcado() {
        let ctx = egui::Context::default();
        let (doc, id) = tela_caixa(true);
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let campo = caixa_de(&pintado, "c0.0");
        let ponto = campo.center();
        aperta(&ctx, &doc, alvo, &mut inspetor, &mut gravados, ponto);
        quadro(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Text("8".into())],
        );
        quadro(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let gravado = gravados.last().expect("a margem não chegou ao desenho");
        assert_eq!(
            gravado.layout.margin.top, 8.0,
            "{:?}",
            gravado.layout.margin
        );
        assert_eq!(
            (
                gravado.layout.margin.left,
                gravado.layout.margin.right,
                gravado.layout.margin.bottom
            ),
            (0.0, 0.0, 0.0),
            "mexer num lado mexeu nos outros"
        );
    }

    /// Padding é o ar de dentro do container e só quem distribui tem ar a abrir: sem flex
    /// ligado o Taffy guarda cada filho na posição do desenho, então o campo não aparece.
    /// Ligado, é um lado de cada vez — o `c` da linha do Padding, não o `c` da Margem.
    #[test]
    fn o_padding_do_container_mexe_so_no_lado_marcado() {
        let ctx = egui::Context::default();
        let (doc, _) = tela_caixa(false);
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(
            &ctx,
            &doc,
            &doc.root,
            &mut inspetor,
            Vec::new(),
            &mut gravados,
        );
        let pintado = pintar(
            &ctx,
            &doc,
            &doc.root,
            &mut inspetor,
            Vec::new(),
            &mut gravados,
        );
        assert!(
            !pintado.iter().any(|(texto, _)| texto == "Padding"),
            "o inspetor oferece padding a um container que não distribui: {:?}",
            pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );

        let (doc, id) = caixa_no_meio();
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        // A Margem da mãe começa em 3 e o Padding em zero: os dois campos da mesma letra se
        // distinguem pelo que pintam, então o clique não pode cair no campo vizinho por acaso.
        assert_eq!(
            pintado.iter().filter(|(texto, _)| texto == "c3.0").count(),
            1,
            "a Margem não pintou o seu «c» de cima"
        );
        let lado: Vec<egui::Rect> = pintado
            .iter()
            .filter(|(texto, rect)| {
                texto == "c0.0" && {
                    (rect.center().y - caixa_de(&pintado, "Padding").center().y).abs() < 10.0
                }
            })
            .map(|(_, rect)| *rect)
            .collect();
        assert_eq!(
            lado.len(),
            1,
            "o «c» do Padding não é o único zero da tela: {:?}",
            pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        let ponto = lado[0].center();
        aperta(&ctx, &doc, alvo, &mut inspetor, &mut gravados, ponto);
        quadro(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Text("12".into())],
        );
        quadro(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let gravado = gravados.last().expect("o padding não chegou ao desenho");
        assert_eq!(
            gravado.layout.padding.top, 12.0,
            "{:?}",
            gravado.layout.padding
        );
        assert_eq!(
            (
                gravado.layout.padding.left,
                gravado.layout.padding.right,
                gravado.layout.padding.bottom
            ),
            (0.0, 0.0, 0.0),
            "mexer num lado do padding mexeu nos outros"
        );
        assert_eq!(
            gravado.layout.margin.top, 3.0,
            "o clique caiu na Margem da mãe, não no Padding: {:?}",
            gravado.layout.margin
        );
    }

    /// Tirar um limite do `auto` semeia com a medida que o componente já tem: trocar de modo
    /// não pode fechar a caixa que o autor acabou de desenhar.
    #[test]
    fn o_modo_do_limite_pega_a_medida_que_o_componente_tem() {
        let ctx = egui::Context::default();
        let (doc, id) = tela_caixa(true);
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        assert_eq!(alvo.layout.min_width, Dimension::Auto);
        let combo = caixa_de(&pintado, "auto");
        aperta(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            combo.center(),
        );
        // O segundo quadro é o que abre a suspensa; a escolha mora nela.
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let opcao = caixa_de(&pintado, "px");
        let ponto = opcao.center();
        aperta(&ctx, &doc, alvo, &mut inspetor, &mut gravados, ponto);
        let gravado = gravados.last().expect("o modo não chegou ao desenho");
        assert_eq!(
            gravado.layout.min_width,
            Dimension::Px(120.0),
            "sair do auto não semeou com a largura do componente: {:?}",
            gravado.layout.min_width
        );
    }

    /// `Distribui` e `Alinha` são as duas palavras do flex que faltavam no inspetor: o autor
    /// escolhe em texto e o documento guarda o valor que o Taffy entende.
    #[test]
    fn o_inspetor_escolhe_como_o_pai_distribui_os_filhos() {
        let ctx = egui::Context::default();
        let mut caixa = ComponentNode::new(ComponentType::Container).with_name("Caixa");
        caixa.layout.flex = true;
        caixa
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Ok"));
        let id = caixa.id;
        let doc = DesignDocument::new("T").with_root(
            ComponentNode::new(ComponentType::Container)
                .with_name("Forma")
                .with_child(caixa),
        );
        let alvo = doc.root.find(id).unwrap();

        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        assert_eq!(alvo.layout.justify_content, JustifyContent::Start);
        assert!(
            pintado.iter().any(|(t, _)| t == "Alinha"),
            "o container com flex ligado não oferece alinha: {:?}",
            pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        let combo = caixa_de(&pintado, "no começo");
        aperta(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            combo.center(),
        );
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let opcao = caixa_de(&pintado, "no centro");
        let ponto = opcao.center();
        aperta(&ctx, &doc, alvo, &mut inspetor, &mut gravados, ponto);
        let gravado = gravados.last().expect("a escolha não chegou ao desenho");
        assert_eq!(
            gravado.layout.justify_content,
            JustifyContent::Center,
            "escolher «no centro» não escreveu Center no documento"
        );
    }

    /// Tela com dois botões lado a lado para o autor numerar: a ordem do Tab é deles.
    fn dois_botoes() -> (DesignDocument, ComponentId) {
        let mut caixa = ComponentNode::new(ComponentType::Container).with_name("Caixa");
        caixa
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Salvar"));
        caixa
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Cancelar"));
        let alvo = caixa.children[1].id;
        (DesignDocument::new("T").with_root(caixa), alvo)
    }

    /// Numerar escreve a casa que o componente já tem por ter sido desenhado ali, então a
    /// tela não se move com o clique — e `auto` apaga o número de volta.
    #[test]
    fn o_inspetor_numerar_nao_move_nada_sozinho() {
        let ctx = egui::Context::default();
        let (doc, id) = dois_botoes();
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        assert!(
            pintado.iter().any(|(t, _)| t == "2 de 2"),
            "o segundo botão não aponta a casa dele: {:?}",
            pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
        let numero = caixa_de(&pintado, "numerar");
        aperta(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            numero.center(),
        );
        let gravado = gravados.last().expect("numerar não chegou ao desenho");
        assert_eq!(gravado.layout.tab_order, Some(1));
        assert_eq!(
            ordem_de_tab(&doc.root).len(),
            2,
            "a casa escrita não mudou quantos o Tab visita"
        );

        // O número volta para a tela pelo documento, como no IDE: é dele que o inspetor relê
        // o rascunho, e é assim que o `auto` aparece ao lado do campo.
        let com_numero = gravado.clone();
        let pintado = pintar(
            &ctx,
            &doc,
            &com_numero,
            &mut inspetor,
            Vec::new(),
            &mut gravados,
        );
        let apagar = caixa_de(&pintado, "auto");
        let antes = gravados.len();
        aperta(
            &ctx,
            &doc,
            &com_numero,
            &mut inspetor,
            &mut gravados,
            apagar.center(),
        );
        assert_eq!(
            gravados[antes..].last().map(|n| n.layout.tab_order),
            Some(None),
            "o auto tinha de apagar o número"
        );
    }

    /// Trocar a casa no inspetor troca a visita na tela — e a linha «2 de 2» vira «1 de 2»
    /// enquanto o autor escreve, porque o número que se mostra é o do rascunho, não o do disco.
    #[test]
    fn escrever_o_tab_order_no_inspetor_move_o_teclado() {
        let ctx = egui::Context::default();
        let (doc, id) = dois_botoes();
        let alvo = doc.root.find(id).unwrap();
        let mut inspetor = ObjectInspector::default();
        let mut gravados = Vec::new();
        pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, alvo, &mut inspetor, Vec::new(), &mut gravados);
        aperta(
            &ctx,
            &doc,
            alvo,
            &mut inspetor,
            &mut gravados,
            caixa_de(&pintado, "numerar").center(),
        );

        let numerado = gravados.last().expect("numerar").clone();
        let pintado = pintar(
            &ctx,
            &doc,
            &numerado,
            &mut inspetor,
            Vec::new(),
            &mut gravados,
        );
        let campo = caixa_de(&pintado, "1");
        let ponto = campo.center();
        aperta(&ctx, &doc, &numerado, &mut inspetor, &mut gravados, ponto);
        quadro(
            &ctx,
            &doc,
            &numerado,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Text("0".into())],
        );
        quadro(
            &ctx,
            &doc,
            &numerado,
            &mut inspetor,
            &mut gravados,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let gravado = gravados
            .last()
            .expect("a casa digitada não chegou ao desenho");
        assert_eq!(gravado.layout.tab_order, Some(0), "{gravado:?}");

        // A casa anunciada na própria linha acompanha o rascunho: o autor vê o efeito do número
        // antes de fechar o inspetor.
        let escrito = gravado.clone();
        let pintado = pintar(
            &ctx,
            &doc,
            &escrito,
            &mut inspetor,
            Vec::new(),
            &mut gravados,
        );
        assert!(
            pintado.iter().any(|(t, _)| t == "1 de 2"),
            "escrito zero, o inspetor ainda diz a casa antiga: {:?}",
            pintado.iter().map(|(t, _)| t).collect::<Vec<_>>()
        );
    }

    /// A linha de vínculo mostra o nome que o `ui.rs` escreve e de onde ele veio — o autor
    /// não descobre que "renomear o botão solta a função" lendo o código gerado.
    #[test]
    fn a_aba_eventes_diz_de_onde_vem_cada_nome() {
        let ctx = egui::Context::default();
        let doc = DesignDocument::default();
        let mut alvo = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        alvo.events.push(EventBinding {
            source: alvo.id,
            event_name: "onClick".into(),
            handler: EventHandler::SetProperty(
                ComponentId(9),
                "text".into(),
                PropertyValue::String("x".into()),
            ),
            nav: Some(NavTarget::to("Cardapio", NavMode::Replace)),
            cursor: None,
        });
        let mut inspetor = ObjectInspector {
            tab: InspectorTab::Events,
            nomes: vec![NomeEvento {
                id: alvo.id,
                evento: "onClick".into(),
                funcao: "salvar_on_click".into(),
                batizada: false,
                mudo: false,
                herdada: false,
            }],
            ..Default::default()
        };
        let mut gravados: Vec<ComponentNode> = Vec::new();
        let _ = pintar(&ctx, &doc, &alvo, &mut inspetor, Vec::new(), &mut gravados);
        let pintado = pintar(&ctx, &doc, &alvo, &mut inspetor, Vec::new(), &mut gravados);
        assert!(
            pintado.iter().any(|(t, _)| t == "salvar_on_click"),
            "o vínculo de destino não mostra a função que a geração chama: {:?}",
            pintado.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
        assert!(
            !pintado.iter().any(|(t, _)| t.starts_with("#9/")),
            "o ajuste de desenho disfarçado de handler continua na tela"
        );
        let alvo_botao = caixa_de(&pintado, "Buscar ações deste componente").center();
        aperta(&ctx, &doc, &alvo, &mut inspetor, &mut gravados, alvo_botao);
        assert_eq!(
            inspetor.take_pending_acoes().as_deref(),
            Some("Salvar"),
            "o buscador abre com o componente escrito na busca"
        );

        // O vínculo mudo não promete código nenhum.
        let mut enfeite = ComponentNode::new(ComponentType::Button).with_name("Enfeite");
        enfeite.events.push(EventBinding::new(
            enfeite.id,
            "onClick",
            EventHandler::SetProperty(
                ComponentId(9),
                "text".into(),
                PropertyValue::String("x".into()),
            ),
        ));
        let mut mudo = ObjectInspector {
            tab: InspectorTab::Events,
            nomes: vec![NomeEvento {
                id: enfeite.id,
                evento: "onClick".into(),
                funcao: "enfeite_on_click".into(),
                batizada: false,
                mudo: true,
                herdada: false,
            }],
            ..Default::default()
        };
        let pintado = pintar(&ctx, &doc, &enfeite, &mut mudo, Vec::new(), &mut gravados);
        assert!(
            pintado.iter().any(|(t, _)| t == "nenhuma função"),
            "o vínculo que não roda nada ainda promete uma função: {:?}",
            pintado.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
    }

    /// Apertar ou soltar o botão esquerdo em `ponto`.
    fn botao(ponto: egui::Pos2, pressionado: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: ponto,
            button: egui::PointerButton::Primary,
            pressed: pressionado,
            modifiers: egui::Modifiers::NONE,
        }
    }
}
