use aether_core::{
    Color, ComponentId, ComponentNode, ComponentType, Dimension, EventHandler, PropertyValue,
    RUNTIME_EVENTS, supported_events_for,
};
use aether_widgets::ui::{
    ACCENT, BORDER, CANVAS, MUTED, SELECTED, SURFACE, TEXT, component_icon, component_name,
    paint_icon, section,
};
use egui::{Response, RichText, Ui};

/// Abas do Object Inspector no estilo Delphi: Propriedades e Eventos.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    #[default]
    Properties,
    Events,
}

#[derive(Default)]
pub struct ObjectInspector {
    draft: Option<ComponentNode>,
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
                    for binding in &draft.events {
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
                    if let Some(event) = removed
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
            let mut rgba = color_bytes(*color);
            let response = ui.color_edit_button_srgba_unmultiplied(&mut rgba);
            if response.changed() {
                *color = Color::rgba(
                    rgba[0] as f32 / 255.0,
                    rgba[1] as f32 / 255.0,
                    rgba[2] as f32 / 255.0,
                    rgba[3] as f32 / 255.0,
                );
            }
            ui.label(
                RichText::new(color_hex(*color))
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

fn dimension_text(dimension: &Dimension) -> String {
    match dimension {
        Dimension::Px(value) => format!("{value} px"),
        Dimension::Percent(value) => format!("{value}%"),
        Dimension::Auto => "Automática".into(),
    }
}

fn color_bytes(color: Color) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|channel| (channel * 255.0) as u8)
}

fn color_hex(color: Color) -> String {
    let [r, g, b, a] = color_bytes(color);
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

fn handler_name(handler: &EventHandler) -> String {
    match handler {
        EventHandler::CallFunction(name)
        | EventHandler::RustCode(name)
        | EventHandler::NavigateTo(name) => name.clone(),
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
    fn color_hex_and_picker_use_document_srgba_channels() {
        let color = Color::from_hex("#11685F").unwrap();
        assert_eq!(color_bytes(color), [17, 104, 95, 255]);
        assert_eq!(color_hex(color), "#11685F");
        assert_eq!(
            color_hex(Color::from_hex("#11685F80").unwrap()),
            "#11685F80"
        );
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
    fn unbind_event_removes_only_the_target_binding() {
        let mut node = ComponentNode::new(ComponentType::Button);
        node.events.push(EventBinding {
            source: node.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("ok_on_click".into()),
        });
        node.events.push(EventBinding {
            source: node.id,
            event_name: "onLongPress".into(),
            handler: EventHandler::CallFunction("ok_on_long_press".into()),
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
}
