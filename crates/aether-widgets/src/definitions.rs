use aether_core::{Color, ComponentNode, ComponentType, Dimension, PropertyValue};

pub struct WidgetDef {
    pub component_type: ComponentType,
    pub display_name: &'static str,
    pub category: &'static str,
    pub default_size: (f32, f32),
}

impl WidgetDef {
    pub fn create_node(&self) -> ComponentNode {
        let mut node = ComponentNode::new(self.component_type.clone());
        node.name = Some(format!("{:?}_{}", self.component_type, node.id.0));
        node.layout.width = Dimension::Px(self.default_size.0);
        node.layout.height = Dimension::Px(self.default_size.1);
        node.properties
            .set("font_size", PropertyValue::Number(16.0));
        node.properties.set(
            "foreground",
            PropertyValue::Color(Color::rgb(0.15, 0.18, 0.23)),
        );
        let background = if self.component_type == ComponentType::Button {
            Color::rgb(0.16, 0.37, 0.83)
        } else {
            Color::rgb(1.0, 1.0, 1.0)
        };
        node.properties
            .set("background", PropertyValue::Color(background));
        match self.component_type {
            ComponentType::Text => node
                .properties
                .set("text", PropertyValue::String("Texto".into())),
            ComponentType::Button => {
                node.properties
                    .set("label", PropertyValue::String("Botão".into()));
                node.properties.set("enabled", PropertyValue::Boolean(true));
                node.properties.set(
                    "foreground",
                    PropertyValue::Color(Color::rgb(1.0, 1.0, 1.0)),
                );
            }
            ComponentType::TextInput => {
                node.properties
                    .set("text", PropertyValue::String(String::new()));
                node.properties
                    .set("placeholder", PropertyValue::String("Digite aqui".into()));
            }
            _ => {}
        }
        node
    }
}

pub fn all_widget_defs() -> Vec<WidgetDef> {
    vec![
        WidgetDef {
            component_type: ComponentType::Container,
            display_name: "Container",
            category: "Layout",
            default_size: (240.0, 160.0),
        },
        WidgetDef {
            component_type: ComponentType::Text,
            display_name: "Texto",
            category: "Conteúdo",
            default_size: (180.0, 32.0),
        },
        WidgetDef {
            component_type: ComponentType::Button,
            display_name: "Botão",
            category: "Entrada",
            default_size: (120.0, 44.0),
        },
        WidgetDef {
            component_type: ComponentType::TextInput,
            display_name: "Campo de texto",
            category: "Entrada",
            default_size: (220.0, 44.0),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_creates_typed_editable_widgets() {
        let defs = all_widget_defs();
        assert_eq!(defs.len(), 4);
        for def in defs {
            let node = def.create_node();
            assert_eq!(node.component_type, def.component_type);
            assert!(node.name.is_some());
            assert_eq!(node.layout.width, Dimension::Px(def.default_size.0));
            assert!(matches!(
                node.properties.get("background"),
                Some(PropertyValue::Color(_))
            ));
        }
    }

    #[test]
    fn button_has_label_and_enabled_state() {
        let def = all_widget_defs()
            .into_iter()
            .find(|d| d.component_type == ComponentType::Button)
            .unwrap();
        let node = def.create_node();
        assert_eq!(
            node.properties.get("label"),
            Some(&PropertyValue::String("Botão".into()))
        );
        assert_eq!(
            node.properties.get("enabled"),
            Some(&PropertyValue::Boolean(true))
        );
    }
}
