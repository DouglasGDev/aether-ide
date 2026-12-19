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
            ComponentType::CheckBox => {
                node.properties
                    .set("text", PropertyValue::String("Caixa de seleção".into()));
                node.properties
                    .set("checked", PropertyValue::Boolean(false));
            }
            ComponentType::RadioButton => {
                node.properties
                    .set("text", PropertyValue::String("Botão de opção".into()));
                node.properties
                    .set("checked", PropertyValue::Boolean(false));
            }
            ComponentType::ComboBox => {
                node.properties.set(
                    "items",
                    PropertyValue::String("Opção um\nOpção dois\nOpção três".into()),
                );
                node.properties.set("selected", PropertyValue::Number(0.0));
            }
            ComponentType::Memo => {
                node.properties
                    .set("text", PropertyValue::String("Linha um\nLinha dois".into()));
            }
            ComponentType::GroupBox => {
                node.properties
                    .set("caption", PropertyValue::String("Grupo".into()));
            }
            ComponentType::ProgressBar => {
                node.properties.set("min", PropertyValue::Number(0.0));
                node.properties.set("max", PropertyValue::Number(100.0));
                node.properties.set("position", PropertyValue::Number(40.0));
            }
            ComponentType::Slider => {
                node.properties.set("min", PropertyValue::Number(0.0));
                node.properties.set("max", PropertyValue::Number(100.0));
                node.properties.set("position", PropertyValue::Number(30.0));
            }
            ComponentType::ListView => {
                node.properties.set(
                    "items",
                    PropertyValue::String("Item um\nItem dois\nItem três".into()),
                );
                node.properties.set("selected", PropertyValue::Number(0.0));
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
            component_type: ComponentType::GroupBox,
            display_name: "Caixa de grupo",
            category: "Layout",
            default_size: (220.0, 140.0),
        },
        WidgetDef {
            component_type: ComponentType::Text,
            display_name: "Texto",
            category: "Conteúdo",
            default_size: (180.0, 32.0),
        },
        WidgetDef {
            component_type: ComponentType::Memo,
            display_name: "Memo",
            category: "Conteúdo",
            default_size: (220.0, 120.0),
        },
        WidgetDef {
            component_type: ComponentType::Image,
            display_name: "Imagem",
            category: "Conteúdo",
            default_size: (120.0, 90.0),
        },
        WidgetDef {
            component_type: ComponentType::ListView,
            display_name: "Lista",
            category: "Conteúdo",
            default_size: (200.0, 140.0),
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
        WidgetDef {
            component_type: ComponentType::CheckBox,
            display_name: "Caixa de seleção",
            category: "Entrada",
            default_size: (160.0, 28.0),
        },
        WidgetDef {
            component_type: ComponentType::RadioButton,
            display_name: "Botão de opção",
            category: "Entrada",
            default_size: (160.0, 28.0),
        },
        WidgetDef {
            component_type: ComponentType::ComboBox,
            display_name: "Caixa de combinação",
            category: "Entrada",
            default_size: (200.0, 36.0),
        },
        WidgetDef {
            component_type: ComponentType::ProgressBar,
            display_name: "Barra de progresso",
            category: "Barras",
            default_size: (200.0, 24.0),
        },
        WidgetDef {
            component_type: ComponentType::Slider,
            display_name: "Controle deslizante",
            category: "Barras",
            default_size: (200.0, 32.0),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_creates_typed_editable_widgets() {
        let defs = all_widget_defs();
        assert_eq!(defs.len(), 13);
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
    fn delphi_catalog_defaults_are_typed() {
        let find = |kind: ComponentType| {
            all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == kind)
                .unwrap()
                .create_node()
        };
        let checkbox = find(ComponentType::CheckBox);
        assert_eq!(
            checkbox.properties.get("checked"),
            Some(&PropertyValue::Boolean(false))
        );
        let combo = find(ComponentType::ComboBox);
        assert!(matches!(
            combo.properties.get("items"),
            Some(PropertyValue::String(items)) if items.contains('\n')
        ));
        let progress = find(ComponentType::ProgressBar);
        assert_eq!(
            progress.properties.get("position"),
            Some(&PropertyValue::Number(40.0))
        );
        assert!(ComponentType::GroupBox.accepts_children());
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
