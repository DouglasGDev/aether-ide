use serde::{Deserialize, Serialize};

use crate::properties::Dimension;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutConstraints {
    pub x: f32,
    pub y: f32,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub min_height: Dimension,
    pub max_width: Dimension,
    pub max_height: Dimension,
    pub margin: Edges,
    pub padding: Edges,
    /// Liga o flex deste container: os filhos são distribuídos pelo Taffy em vez de
    /// posicionados por coordenadas absolutas. Falso por padrão — ligar em silêncio
    /// reescreveria a tela de quem já a desenhou.
    #[serde(default)]
    pub flex: bool,
    pub flex_direction: FlexDirection,
    pub justify_content: JustifyContent,
    pub align_items: AlignItems,
    pub gap: f32,
    /// Quanto este item cresce para ocupar a sobra do eixo principal, como `flex-grow`.
    /// Zero por padrão: o item fica do tamanho que o próprio `width`/`height` dá.
    #[serde(default)]
    pub flex_grow: f32,
    /// O `TabOrder` do Delphi: a casa deste componente entre os irmãos na ordem do Tab.
    /// `None` é o caso normal — o componente fica onde foi desenhado. Mora no layout porque
    /// é por aqui que o `Widget` do runtime já recebe o desenho do `.aether`: um campo, uma
    /// cópia, e a prancheta, o teclado e o leitor de tela andam pela mesma ordem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_order: Option<i32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub fn zero() -> Self {
        Self::all(0.0)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum FlexDirection {
    #[default]
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

/// Caixa em coordenadas de tela usada por [`Anchors::apply`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoxF {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Âncoras estilo Delphi: o componente preserva a distância até as bordas marcadas
/// quando o pai muda de tamanho. Sem âncora, ele fica onde foi desenhado.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Anchors {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

impl Anchors {
    pub fn is_none(&self) -> bool {
        !(self.left || self.top || self.right || self.bottom)
    }

    pub fn is_some(&self) -> bool {
        !self.is_none()
    }

    /// Resolve `child` (coordenadas de tela no design) para o pai em
    /// `parent_atual`. `parent_design` é o retângulo do pai no documento.
    pub fn apply(self, child: BoxF, parent_design: BoxF, parent_atual: BoxF) -> BoxF {
        let desloc_x = parent_atual.x - parent_design.x;
        let desloc_y = parent_atual.y - parent_design.y;
        let cresce_x = parent_atual.width - parent_design.width;
        let cresce_y = parent_atual.height - parent_design.height;
        let mut out = child;
        if self.right && !self.left {
            out.x += cresce_x;
        }
        if self.bottom && !self.top {
            out.y += cresce_y;
        }
        if self.left && self.right {
            out.width = (child.width + cresce_x).max(0.0);
        }
        if self.top && self.bottom {
            out.height = (child.height + cresce_y).max(0.0);
        }
        out.x += desloc_x;
        out.y += desloc_y;
        out
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum JustifyContent {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum AlignItems {
    #[default]
    Stretch,
    Start,
    End,
    Center,
    Baseline,
}

impl Default for LayoutConstraints {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_width: Dimension::Auto,
            max_height: Dimension::Auto,
            margin: Edges::zero(),
            padding: Edges::zero(),
            flex: false,
            flex_direction: FlexDirection::default(),
            justify_content: JustifyContent::default(),
            align_items: AlignItems::default(),
            gap: 0.0,
            flex_grow: 0.0,
            tab_order: None,
        }
    }
}
