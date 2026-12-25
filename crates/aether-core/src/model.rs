use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_COMPONENT_ID: AtomicU64 = AtomicU64::new(1);

use crate::events::{EventBinding, EventHandler};
use crate::layout::{Anchors, LayoutConstraints};
use crate::properties::{PropertyMap, PropertyValue};
use crate::style::{StyleSheet, Theme, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComponentId(pub u64);

impl ComponentId {
    fn next() -> Self {
        Self(NEXT_COMPONENT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignDocument {
    pub version: u32,
    pub name: String,
    pub root: ComponentNode,
    pub event_bindings: Vec<EventBinding>,
    pub metadata: DocumentMetadata,
    /// Tokens de design sobrescritos por este documento; vazio usa a escala padrão.
    #[serde(default, skip_serializing_if = "Theme::is_empty")]
    pub theme: Theme,
    /// Classes nomeadas (presets) reutilizáveis pelos componentes.
    #[serde(default, skip_serializing_if = "StyleSheet::is_empty")]
    pub styles: StyleSheet,
    #[serde(default)]
    pub mode: ThemeMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub target_width: f32,
    pub target_height: f32,
    pub target_platform: TargetPlatform,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum TargetPlatform {
    Android,
    IOS,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentNode {
    pub id: ComponentId,
    pub name: Option<String>,
    pub component_type: ComponentType,
    pub properties: PropertyMap,
    pub layout: LayoutConstraints,
    pub children: Vec<ComponentNode>,
    pub events: Vec<EventBinding>,
    pub visible: bool,
    /// Classes utilitárias/nomeadas aplicadas ao componente, em ordem de cascata.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// Âncoras estilo Delphi; sem nenhuma, o componente fica na posição do design.
    #[serde(default, skip_serializing_if = "Anchors::is_none")]
    pub anchors: Anchors,
    /// Ligação a um campo de fonte de dados (`DataSource` + `DataField` do Delphi).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_bind: Option<crate::DataBind>,
    /// `AccessibleName` do Delphi: o que o leitor de tela fala, por cima do texto do
    /// controle. Sem ele, o nome vem do próprio componente — ver `acessibilidade`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessible_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ComponentType {
    Container,
    Text,
    Button,
    TextInput,
    CheckBox,
    RadioButton,
    ComboBox,
    Memo,
    GroupBox,
    Image,
    ScrollView,
    ListView,
    Switch,
    Slider,
    ProgressBar,
    /// O `TPageControl` do Delphi: uma tira de abas e, diante delas, a página da vez. É como o
    /// autor põe várias telas dentro de um form sem sair dele.
    PageControl,
    /// O `TTabSheet`: só existe dentro de um [`ComponentType::PageControl`] e é o único filho
    /// que ele aceita. A legenda da aba é a propriedade `caption`.
    TabPage,
    Custom(String),
}

impl ComponentType {
    pub fn accepts_children(&self) -> bool {
        matches!(
            self,
            Self::Container
                | Self::ScrollView
                | Self::ListView
                | Self::GroupBox
                | Self::PageControl
                | Self::TabPage
        )
    }

    /// Um `PageControl` só sabe mostrar [`ComponentType::TabPage`]s: é o que faz a aba ter para
    /// onde mandar o conteúdo.
    pub fn is_page_control(&self) -> bool {
        matches!(self, Self::PageControl)
    }

    pub fn is_tab_page(&self) -> bool {
        matches!(self, Self::TabPage)
    }

    /// O par do Delphi: a aba só cabe num controle de abas, e o controle só aceita abas. É uma
    /// regra só porque as duas metades se definem — fora do controle a aba não tem tira para
    /// virar, e dentro do controle uma peça solta nunca apareceria na tela.
    pub fn aceita_como_filho(&self, child: &ComponentType) -> bool {
        self.is_page_control() == child.is_tab_page()
    }
}

impl ComponentNode {
    pub fn new(component_type: ComponentType) -> Self {
        Self {
            id: ComponentId::next(),
            name: None,
            component_type,
            properties: PropertyMap::new(),
            layout: LayoutConstraints::default(),
            children: Vec::new(),
            events: Vec::new(),
            visible: true,
            classes: Vec::new(),
            anchors: Anchors::default(),
            data_bind: None,
            accessible_name: None,
        }
    }

    /// Troca os ids do subtree por ids novos e remonta as referências internas.
    /// É o que permite colar uma cópia sem violar a unicidade do documento.
    pub fn renew(&mut self) {
        let mut mapa = std::collections::HashMap::new();
        self.renew_com(&mut mapa);
    }

    fn renew_com(&mut self, mapa: &mut std::collections::HashMap<ComponentId, ComponentId>) {
        let antigo = self.id;
        self.id = ComponentId::next();
        mapa.insert(antigo, self.id);
        for child in &mut self.children {
            child.renew_com(mapa);
        }
        for binding in &mut self.events {
            if let Some(novo) = mapa.get(&binding.source) {
                binding.source = *novo;
            }
            let alvo = match &mut binding.handler {
                EventHandler::SetProperty(alvo, _, _) => alvo,
                _ => continue,
            };
            if let Some(novo) = mapa.get(alvo) {
                *alvo = *novo;
            }
        }
    }

    /// Aplica classes utilitárias/nomeadas, ignorando as repetidas.
    pub fn with_classes(mut self, classes: &[&str]) -> Self {
        for class in classes {
            for token in crate::style::parse_class_list(class) {
                if !self.classes.contains(&token) {
                    self.classes.push(token);
                }
            }
        }
        self
    }

    pub fn find(&self, id: ComponentId) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    pub fn find_mut(&mut self, id: ComponentId) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.children
            .iter_mut()
            .find_map(|child| child.find_mut(id))
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = Some(name.to_string());
        self
    }

    pub fn with_property(mut self, key: &str, value: PropertyValue) -> Self {
        self.properties.set(key, value);
        self
    }

    pub fn with_child(mut self, child: ComponentNode) -> Self {
        self.children.push(child);
        self
    }

    /// O nome que o leitor de tela fala, como `AccessibleName` no Delphi.
    pub fn with_accessible_name(mut self, name: &str) -> Self {
        self.accessible_name = Some(name.to_string());
        self
    }

    /// Liga o componente a um campo de fonte de dados, como `DataSource`+`DataField`.
    pub fn com_ligacao(mut self, fonte: &str, campo: &str) -> Self {
        self.data_bind = Some(crate::DataBind {
            fonte: fonte.to_string(),
            campo: campo.to_string(),
        });
        self
    }
}

impl DesignDocument {
    pub fn new(name: &str) -> Self {
        Self {
            version: 1,
            name: name.to_string(),
            root: ComponentNode::new(ComponentType::Container),
            event_bindings: Vec::new(),
            metadata: DocumentMetadata {
                target_width: 360.0,
                target_height: 640.0,
                target_platform: TargetPlatform::Both,
            },
            theme: Theme::default(),
            styles: StyleSheet::default(),
            mode: ThemeMode::Light,
        }
    }

    /// Biblioteca de estilos padrão do projeto, pronta para uso no documento novo.
    pub fn with_default_styles(mut self) -> Self {
        self.styles = crate::style::default_stylesheet();
        self
    }

    pub fn with_root(mut self, root: ComponentNode) -> Self {
        self.root = root;
        self
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(s: &str) -> Result<Self, crate::AetherError> {
        let doc: Self = ron::from_str(s)?;
        doc.validate()?;
        let mut max_id = 0;
        fn highest_id(node: &ComponentNode, max_id: &mut u64) {
            *max_id = (*max_id).max(node.id.0);
            for child in &node.children {
                highest_id(child, max_id);
            }
        }
        highest_id(&doc.root, &mut max_id);
        NEXT_COMPONENT_ID.fetch_max(max_id + 1, Ordering::Relaxed);
        Ok(doc)
    }

    pub fn validate(&self) -> Result<(), crate::AetherError> {
        use crate::{AetherError, Dimension};
        use std::collections::HashSet;
        if self.version != 1 {
            return Err(AetherError::InvalidDocument("unsupported version".into()));
        }
        for size in [self.metadata.target_width, self.metadata.target_height] {
            if !size.is_finite() || !(1.0..=4096.0).contains(&size) {
                return Err(AetherError::InvalidDocument("invalid viewport size".into()));
            }
        }
        fn visit(node: &ComponentNode, ids: &mut HashSet<ComponentId>) -> Result<(), AetherError> {
            if node.id.0 == 0 || node.id.0 == u64::MAX || !ids.insert(node.id) {
                return Err(AetherError::InvalidDocument(
                    "invalid or duplicate component ID".into(),
                ));
            }
            if !node.layout.x.is_finite() || !node.layout.y.is_finite() {
                return Err(AetherError::InvalidDocument(
                    "invalid component position".into(),
                ));
            }
            for dimension in [node.layout.width, node.layout.height] {
                match dimension {
                    Dimension::Px(value) | Dimension::Percent(value)
                        if !value.is_finite() || value <= 0.0 =>
                    {
                        return Err(AetherError::InvalidDocument(
                            "invalid component size".into(),
                        ));
                    }
                    _ => {}
                }
            }
            for child in &node.children {
                visit(child, ids)?;
            }
            Ok(())
        }
        visit(&self.root, &mut HashSet::new())
    }
}

impl Default for DesignDocument {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Página de abas é um par: a folha só cabe no controle e o controle só aceita folha. Deixar o
    /// contrário passar cria conteúdo que nenhuma tira mostra — invisível no desenho e no app.
    #[test]
    fn a_pagina_de_abas_so_aceita_a_folha_e_a_folha_so_cabe_nela() {
        let controle = ComponentType::PageControl;
        let aba = ComponentType::TabPage;
        let form = ComponentType::Container;
        assert!(controle.aceita_como_filho(&aba));
        assert!(aba.aceita_como_filho(&controle));
        assert!(!controle.aceita_como_filho(&ComponentType::Button));
        assert!(!controle.aceita_como_filho(&controle));
        assert!(!aba.aceita_como_filho(&aba));
        assert!(!form.aceita_como_filho(&aba), "aba solta no form");
        assert!(form.aceita_como_filho(&ComponentType::Button));
        // Quem não aceita filho nenhum também não aceita aba.
        assert!(!ComponentType::Image.aceita_como_filho(&aba));
    }
}
