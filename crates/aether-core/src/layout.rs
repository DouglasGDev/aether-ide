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

/// Altura da tira de abas de um `TPageControl`, em pixels do desenho. Dono único: a prancheta,
/// o runtime e a paleta medem a página por este número — senão a caixa pintada e a área onde o
/// autor desenha deixariam de bater.
pub const ABA_ALTURA: f32 = 28.0;

/// Quanto uma aba pede de largura pelo que está escrito nela. A medição de glifos mora em quem
/// desenha, então a tira é contada em caracteres, com folga para a borda e teto para que uma
/// legenda longa não empurre as outras para fora do controle.
fn largura_pedida(rotulo: &str) -> f32 {
    (rotulo.chars().count() as f32 * 8.0 + 24.0).clamp(48.0, 200.0)
}

/// As larguras das abas de uma tira, na ordem dos rótulos, dentro da largura do controle. Cabendo
/// as larguras naturais, cada aba mede o que pede — como no Delphi. Não cabendo, as abas dividem a
/// tira em partes iguais e a legenda que sobra é cortada pela pintura: a tira nunca sai do
/// controle, porque uma aba fora da tela é uma página impossível de alcançar.
///
/// Devolve só as larguras: runtime e prancheta têm tipos de retângulo próprios e cada um aplica a
/// sua origem — é a conta que é única, não o retângulo.
pub fn larguras_das_abas(rotulos: &[String], largura: f32) -> Vec<f32> {
    if rotulos.is_empty() || largura <= 0.0 {
        return Vec::new();
    }
    let naturais: f32 = rotulos.iter().map(|r| largura_pedida(r)).sum();
    let igual = naturais > largura;
    let passo = (largura / rotulos.len() as f32).max(1.0);
    rotulos
        .iter()
        .map(|rotulo| {
            if igual {
                passo
            } else {
                largura_pedida(rotulo).min(largura)
            }
        })
        .collect()
}

/// A caixa da página dentro de um controle de abas: a tira toma o topo e a borda toma o resto.
/// Devolve `(deslocamento_y, largura, altura)` relativos ao canto do controle, pelo mesmo motivo
/// de [`larguras_das_abas`] — quem pinta e quem calcula o retângulo têm tipos diferentes.
///
/// `escala` é o zoom de quem desenha: a app pinta em 1 e a prancheta do IDE pinta ampliada, e as
/// duas têm de mostrar a mesma página no mesmo lugar da caixa.
pub fn caixa_da_pagina(largura: f32, altura: f32, borda: f32, escala: f32) -> (f32, f32, f32) {
    let tira = ABA_ALTURA * escala;
    (
        tira + borda,
        (largura - borda * 2.0).max(1.0),
        (altura - tira - borda * 2.0).max(1.0),
    )
}
