use aether_core::{ComponentNode, Dimension, PropertyValue, supported_events_for};
use egui::Ui;

#[derive(Default)]
pub struct ObjectInspector {
    draft: Option<ComponentNode>,
    dirty: bool,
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
        ui.heading("Object Inspector");
        ui.separator();
        let Some(draft) = &mut self.draft else {
            ui.label("Selecione um componente.");
            return updates;
        };
        ui.label(egui::RichText::new(format!("{:?}", draft.component_type)).strong());
        ui.label(
            egui::RichText::new(format!("ID {}", draft.id.0))
                .small()
                .weak(),
        );
        let mut changed = false;
        let mut commit = false;
        egui::Grid::new(("component_properties", draft.id.0))
            .num_columns(2)
            .spacing([10.0, 10.0])
            .show(ui, |ui| {
                ui.label("Nome");
                let name = draft.name.get_or_insert_with(String::new);
                let response = ui.add(egui::TextEdit::singleline(name).desired_width(155.0));
                changed |= response.changed();
                commit |= response.lost_focus();
                ui.end_row();
                ui.label("Visível");
                let response =
                    ui.add_enabled(!is_root, egui::Checkbox::without_text(&mut draft.visible));
                changed |= response.changed();
                commit |= response.changed();
                ui.end_row();
                if !is_root {
                    for (label, value) in [("X", &mut draft.layout.x), ("Y", &mut draft.layout.y)] {
                        ui.label(label);
                        let response = ui.add(egui::DragValue::new(value).range(0.0..=4096.0));
                        changed |= response.changed();
                        commit |= response.drag_stopped() || response.lost_focus();
                        ui.end_row();
                    }
                    for (label, value) in [
                        ("Largura", &mut draft.layout.width),
                        ("Altura", &mut draft.layout.height),
                    ] {
                        ui.label(label);
                        if let Dimension::Px(number) = value {
                            let response =
                                ui.add(egui::DragValue::new(number).range(16.0..=4096.0));
                            changed |= response.changed();
                            commit |= response.drag_stopped() || response.lost_focus();
                        } else {
                            ui.label(format!("{value:?}"));
                        }
                        ui.end_row();
                    }
                }
                let properties: Vec<_> = draft
                    .properties
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                for (key, mut value) in properties {
                    ui.label(&key);
                    let response = match &mut value {
                        PropertyValue::String(text) => {
                            Some(ui.add(egui::TextEdit::singleline(text).desired_width(155.0)))
                        }
                        PropertyValue::Number(number) => {
                            Some(ui.add(egui::DragValue::new(number).range(6.0..=96.0)))
                        }
                        PropertyValue::Boolean(value) => {
                            let response = ui.checkbox(value, "");
                            commit |= response.changed();
                            Some(response)
                        }
                        PropertyValue::Color(color) => {
                            let mut rgba = [color.r, color.g, color.b, color.a];
                            let response = ui.color_edit_button_rgba_unmultiplied(&mut rgba);
                            if response.changed() {
                                *color =
                                    aether_core::Color::rgba(rgba[0], rgba[1], rgba[2], rgba[3]);
                                commit = true;
                            }
                            Some(response)
                        }
                        _ => {
                            ui.label(format!("{value:?}"));
                            None
                        }
                    };
                    if let Some(response) = response {
                        if response.changed() {
                            draft.properties.set(&key, value);
                            changed = true;
                        }
                        commit |= response.lost_focus() || response.drag_stopped();
                    }
                    ui.end_row();
                }
            });
        self.dirty |= changed;
        commit |= ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(16.0);
        ui.separator();
        ui.label(egui::RichText::new("Eventos disponíveis").strong());
        for event in supported_events_for(&format!("{:?}", draft.component_type)) {
            ui.label(*event);
        }
        ui.label(
            egui::RichText::new("Handlers Rust serão conectados na etapa de codegen.")
                .small()
                .weak(),
        );
        if commit && let Some(update) = self.flush() {
            updates.push(update);
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{CommandHistory, ComponentType, DesignDocument, UpdateComponentCommand};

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
}
