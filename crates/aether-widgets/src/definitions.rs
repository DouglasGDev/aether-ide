use aether_core::{ComponentNode, ComponentType, Dimension, PropertyValue};

pub struct WidgetDef {
    pub component_type: ComponentType,
    pub display_name: &'static str,
    pub category: &'static str,
    pub default_size: (f32, f32),
    /// Classes que o componente recebe ao ser solto na prancheta. A aparência em
    /// si vem dos tokens do tema, como uma propriedade do Delphi que só existe
    /// quando o autor mexe nela.
    pub default_classes: &'static [&'static str],
}

impl WidgetDef {
    pub fn create_node(&self) -> ComponentNode {
        let mut node =
            ComponentNode::new(self.component_type.clone()).with_classes(self.default_classes);
        node.name = Some(format!("{:?}_{}", self.component_type, node.id.0));
        node.layout.width = Dimension::Px(self.default_size.0);
        node.layout.height = Dimension::Px(self.default_size.1);
        match self.component_type {
            ComponentType::Text => node
                .properties
                .set("text", PropertyValue::String("Texto".into())),
            ComponentType::Button => {
                node.properties
                    .set("label", PropertyValue::String("Botão".into()));
                node.properties.set("enabled", PropertyValue::Boolean(true));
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
            ComponentType::Switch => {
                node.properties
                    .set("label", PropertyValue::String("Interruptor".into()));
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
            // Uma página nasce com duas abas: é o que faz a tira ter o que mostrar no primeiro
            // clique. As outras o autor acrescenta soltando "Aba" dentro dela.
            ComponentType::PageControl => {
                node.properties.set("selected", PropertyValue::Number(0.0));
                let (dy, largura, altura) = aether_core::caixa_da_pagina(
                    self.default_size.0,
                    self.default_size.1,
                    1.0,
                    1.0,
                );
                for rótulo in ["Aba 1", "Aba 2"] {
                    let mut aba = ComponentNode::new(ComponentType::TabPage);
                    aba.name = Some(format!("TabPage_{}", aba.id.0));
                    aba.properties
                        .set("caption", PropertyValue::String(rótulo.into()));
                    aba.layout.x = 1.0;
                    aba.layout.y = dy;
                    aba.layout.width = Dimension::Px(largura);
                    aba.layout.height = Dimension::Px(altura);
                    node.children.push(aba);
                }
            }
            ComponentType::TabPage => {
                node.properties
                    .set("caption", PropertyValue::String("Aba".into()));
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
            default_classes: &[],
            display_name: "Container",
            category: "Layout",
            default_size: (240.0, 160.0),
        },
        WidgetDef {
            component_type: ComponentType::GroupBox,
            default_classes: &[],
            display_name: "Caixa de grupo",
            category: "Layout",
            default_size: (220.0, 140.0),
        },
        WidgetDef {
            component_type: ComponentType::Text,
            default_classes: &[],
            display_name: "Texto",
            category: "Conteúdo",
            default_size: (180.0, 32.0),
        },
        WidgetDef {
            component_type: ComponentType::Memo,
            default_classes: &[],
            display_name: "Memo",
            category: "Conteúdo",
            default_size: (220.0, 120.0),
        },
        WidgetDef {
            component_type: ComponentType::Image,
            default_classes: &[],
            display_name: "Imagem",
            category: "Conteúdo",
            default_size: (120.0, 90.0),
        },
        WidgetDef {
            component_type: ComponentType::ListView,
            default_classes: &["card"],
            display_name: "Lista",
            category: "Conteúdo",
            default_size: (200.0, 140.0),
        },
        WidgetDef {
            component_type: ComponentType::Button,
            default_classes: &["btn-primary"],
            display_name: "Botão",
            category: "Entrada",
            default_size: (120.0, 44.0),
        },
        WidgetDef {
            component_type: ComponentType::TextInput,
            default_classes: &["input"],
            display_name: "Campo de texto",
            category: "Entrada",
            default_size: (220.0, 44.0),
        },
        WidgetDef {
            component_type: ComponentType::CheckBox,
            default_classes: &[],
            display_name: "Caixa de seleção",
            category: "Entrada",
            default_size: (160.0, 28.0),
        },
        WidgetDef {
            component_type: ComponentType::RadioButton,
            default_classes: &[],
            display_name: "Botão de opção",
            category: "Entrada",
            default_size: (160.0, 28.0),
        },
        WidgetDef {
            component_type: ComponentType::ComboBox,
            default_classes: &["input"],
            display_name: "Caixa de combinação",
            category: "Entrada",
            default_size: (200.0, 36.0),
        },
        WidgetDef {
            component_type: ComponentType::ProgressBar,
            default_classes: &[],
            display_name: "Barra de progresso",
            category: "Barras",
            default_size: (200.0, 24.0),
        },
        WidgetDef {
            component_type: ComponentType::Slider,
            default_classes: &[],
            display_name: "Controle deslizante",
            category: "Barras",
            default_size: (200.0, 32.0),
        },
        WidgetDef {
            component_type: ComponentType::ScrollView,
            default_classes: &[],
            display_name: "Caixa de rolagem",
            category: "Layout",
            default_size: (260.0, 180.0),
        },
        WidgetDef {
            component_type: ComponentType::Switch,
            default_classes: &[],
            display_name: "Interruptor",
            category: "Entrada",
            default_size: (160.0, 28.0),
        },
        WidgetDef {
            component_type: ComponentType::PageControl,
            default_classes: &[],
            display_name: "Página de abas",
            category: "Layout",
            default_size: (260.0, 180.0),
        },
        WidgetDef {
            component_type: ComponentType::TabPage,
            default_classes: &[],
            display_name: "Aba",
            category: "Layout",
            default_size: (256.0, 150.0),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_creates_typed_editable_widgets() {
        let defs = all_widget_defs();
        assert_eq!(defs.len(), 17);
        for def in defs {
            let node = def.create_node();
            assert_eq!(node.component_type, def.component_type);
            assert!(node.name.is_some());
            assert_eq!(node.layout.width, Dimension::Px(def.default_size.0));
            // a aparência vem do tema: nenhum componente nasce com cor gravada
            assert!(node.properties.get("background").is_none());
            assert!(node.properties.get("foreground").is_none());
            assert!(node.properties.get("font_size").is_none());
        }
    }

    #[test]
    fn componentes_nascem_com_as_classes_de_preset() {
        let find = |kind: ComponentType| {
            all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == kind)
                .unwrap()
                .create_node()
        };
        assert_eq!(
            find(ComponentType::Button).classes,
            vec!["btn-primary".to_string()]
        );
        assert_eq!(
            find(ComponentType::TextInput).classes,
            vec!["input".to_string()]
        );
        assert!(find(ComponentType::Text).classes.is_empty());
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

    /// Os componentes que o modelo desenha e o runtime constrói. `Custom` fica fora:
    /// é nome livre do autor, não peça de paleta.
    fn tipos_reais() -> Vec<ComponentType> {
        vec![
            ComponentType::Container,
            ComponentType::Text,
            ComponentType::Button,
            ComponentType::TextInput,
            ComponentType::CheckBox,
            ComponentType::RadioButton,
            ComponentType::ComboBox,
            ComponentType::Memo,
            ComponentType::GroupBox,
            ComponentType::Image,
            ComponentType::ScrollView,
            ComponentType::ListView,
            ComponentType::Switch,
            ComponentType::Slider,
            ComponentType::ProgressBar,
            ComponentType::PageControl,
            ComponentType::TabPage,
        ]
    }

    /// A paleta não pode esconder uma peça que o runtime desenha e o codegen gera:
    /// quem escreve `Widget::switch` à mão hoje não tem como chegar nela pela janela.
    #[test]
    fn cada_peca_do_modelo_tem_lugar_na_paleta() {
        let defs = all_widget_defs();
        assert_eq!(defs.len(), tipos_reais().len());
        for tipo in tipos_reais() {
            let vezes = defs.iter().filter(|def| def.component_type == tipo).count();
            assert_eq!(vezes, 1, "{tipo:?} aparece {vezes} vezes na paleta");
            let def = defs.iter().find(|d| d.component_type == tipo).unwrap();
            assert!(!def.display_name.is_empty(), "{tipo:?} sem nome na paleta");
            assert!(!def.category.is_empty(), "{tipo:?} sem categoria");
        }
    }

    #[test]
    fn interruptor_e_caixa_de_rolagem_nascem_editaveis() {
        let criar = |tipo: ComponentType| {
            all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == tipo)
                .unwrap()
                .create_node()
        };
        let interruptor = criar(ComponentType::Switch);
        assert_eq!(
            interruptor.properties.get("label"),
            Some(&PropertyValue::String("Interruptor".into()))
        );
        assert_eq!(
            interruptor.properties.get("checked"),
            Some(&PropertyValue::Boolean(false))
        );
        assert!(!ComponentType::Switch.accepts_children());
        let rolagem = criar(ComponentType::ScrollView);
        assert_eq!(rolagem.layout.height, Dimension::Px(180.0));
        assert!(ComponentType::ScrollView.accepts_children());
    }

    /// O par do Delphi nasce fechado: a página vem com duas abas, e nenhuma das duas cabe no
    /// lugar errado. É esta conta que a prancheta usa para decidir onde um arraste cai, então ela
    /// tem de estar na peça da paleta — não escondida no canvas.
    #[test]
    fn pagina_de_abas_nasce_com_abas_e_a_aba_so_cabe_nela() {
        let criar = |tipo: ComponentType| {
            all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == tipo)
                .unwrap()
                .create_node()
        };
        let pagina = criar(ComponentType::PageControl);
        assert_eq!(
            pagina.children.len(),
            2,
            "a página nasce sem abas para virar"
        );
        assert!(
            pagina
                .children
                .iter()
                .all(|aba| aba.component_type == ComponentType::TabPage),
            "filho de página de abas que não é aba"
        );
        assert_eq!(
            pagina.properties.get("selected"),
            Some(&PropertyValue::Number(0.0)),
            "a primeira aba é a que está na frente"
        );
        assert!(matches!(
            pagina.children[0].properties.get("caption"),
            Some(PropertyValue::String(c)) if c == "Aba 1"
        ));
        assert!(ComponentType::PageControl.aceita_como_filho(&ComponentType::TabPage));
        assert!(!ComponentType::PageControl.aceita_como_filho(&ComponentType::Button));
        assert!(!ComponentType::Container.aceita_como_filho(&ComponentType::TabPage));
        assert!(ComponentType::TabPage.accepts_children());
        let aba = criar(ComponentType::TabPage);
        assert!(matches!(
            aba.properties.get("caption"),
            Some(PropertyValue::String(_))
        ));
    }
}
