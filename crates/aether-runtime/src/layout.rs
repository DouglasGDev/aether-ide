//! Layout da tela gerada com Taffy.
//!
//! O design usa coordenadas absolutas, então cada componente vira um node
//! `Position::Absolute` no Taffy; os filhos recebem inset relativo ao node
//! pai porque o pai posicionado vira containing block.

use taffy::prelude::*;

use aether_core::BoxF;

use crate::widget::Widget;

/// Retângulo axis-aligned em coordenadas lógicas da tela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Parte comum de dois retângulos, ou `None` quando não se encostam. É como o
    /// recorte de uma caixa dentro de outra: o filho nunca mostra além do pai.
    pub fn intersection(&self, outro: &RectF) -> Option<RectF> {
        let x = self.x.max(outro.x);
        let y = self.y.max(outro.y);
        let right = self.right().min(outro.right());
        let bottom = self.bottom().min(outro.bottom());
        (x < right && y < bottom).then_some(RectF::new(x, y, right - x, bottom - y))
    }
}

impl From<aether_core::BoxF> for RectF {
    fn from(boxe: aether_core::BoxF) -> Self {
        Self::new(boxe.x, boxe.y, boxe.width, boxe.height)
    }
}

impl From<RectF> for aether_core::BoxF {
    fn from(rect: RectF) -> Self {
        Self::new(rect.x, rect.y, rect.width, rect.height)
    }
}

/// Components em pré-ordem; o índice acompanha os nodes do Taffy e os rects.
pub fn flatten<'a>(widget: &'a Widget, out: &mut Vec<&'a Widget>) {
    out.push(widget);
    for child in &widget.children {
        flatten(child, out);
    }
}

/// Índice do pai de cada componente na ordem de `flatten`; `usize::MAX` no root.
pub fn parents_of(root: &Widget) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    fn walk(widget: &Widget, parent: usize, out: &mut Vec<usize>) {
        let index = out.len();
        out.push(parent);
        for child in &widget.children {
            walk(child, index, out);
        }
    }
    walk(root, usize::MAX, &mut out);
    out
}

/// Desloca os descendentes de cada `ScrollView` pelo scroll vertical guardado
/// em `scrolls` (índice do componente em `flatten`).
pub fn apply_scroll(rects: &[RectF], parents: &[usize], scrolls: &[(usize, f32)]) -> Vec<RectF> {
    let mut out = rects.to_vec();
    if scrolls.is_empty() {
        return out;
    }
    for (index, offset) in scrolls {
        if *offset == 0.0 {
            continue;
        }
        for (child, rect) in out.iter_mut().enumerate() {
            let mut cursor = parents[child];
            while cursor != usize::MAX {
                if cursor == *index {
                    rect.y -= offset;
                    break;
                }
                cursor = parents[cursor];
            }
        }
    }
    out
}

const NO_PARENT: usize = usize::MAX;

/// Aplica as âncoras do design: `design` são os rects no tamanho do documento e
/// `root_atual` é a área real (a janela). O root sempre preenche a área; os
/// demais seguem as bordas marcadas no pai já resolvido — por isso a pré-ordem.
pub fn apply_anchors(
    design: &[RectF],
    parents: &[usize],
    widgets: &[&Widget],
    root_atual: RectF,
) -> Vec<RectF> {
    let mut out = design.to_vec();
    if out.is_empty() {
        return out;
    }
    out[0] = root_atual;
    for index in 1..out.len() {
        let parent = parents[index];
        let caixa = BoxF::from(design[index]);
        let design_pai = BoxF::from(design[parent]);
        let atual_pai = BoxF::from(out[parent]);
        let resolvido = widgets[index].anchors.apply(caixa, design_pai, atual_pai);
        out[index] = RectF::from(resolvido);
    }
    out
}
fn build(
    tree: &mut TaffyTree,
    widget: &Widget,
    origin: (f32, f32),
    nodes: &mut Vec<NodeId>,
    parents: &mut Vec<usize>,
    parent: usize,
) -> NodeId {
    let style = Style {
        position: Position::Absolute,
        inset: Rect {
            left: LengthPercentageAuto::from_length(widget.x - origin.0),
            top: LengthPercentageAuto::from_length(widget.y - origin.1),
            right: LengthPercentageAuto::AUTO,
            bottom: LengthPercentageAuto::AUTO,
        },
        size: Size {
            width: Dimension::from_length(widget.width),
            height: Dimension::from_length(widget.height),
        },
        ..Default::default()
    };
    let node = tree.new_leaf(style).expect("node Taffy");
    let index = nodes.len();
    nodes.push(node);
    parents.push(parent);
    for child in &widget.children {
        let child_node = build(tree, child, (widget.x, widget.y), nodes, parents, index);
        tree.add_child(node, child_node).expect("child Taffy");
    }
    node
}

/// Roda o layout e devolve um rect por componente, na mesma ordem de `flatten`.
/// Se o Taffy falhar, cai no retângulo declarado no design.
pub fn layout(root: &Widget) -> Vec<RectF> {
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(root, &mut flat);
    let fallback: Vec<RectF> = flat
        .iter()
        .map(|w| RectF::new(w.x, w.y, w.width, w.height))
        .collect();
    let mut tree = TaffyTree::new();
    let mut nodes: Vec<NodeId> = Vec::with_capacity(flat.len());
    let mut parents: Vec<usize> = Vec::with_capacity(flat.len());
    let root_node = build(
        &mut tree,
        root,
        (0.0, 0.0),
        &mut nodes,
        &mut parents,
        NO_PARENT,
    );
    let available = Size {
        width: AvailableSpace::Definite(root.width),
        height: AvailableSpace::Definite(root.height),
    };
    if tree.compute_layout(root_node, available).is_err() || nodes.len() != flat.len() {
        return fallback;
    }
    // O Taffy reporta cada location relativa ao containing block; acumula a
    // origem do pai para chegar às coordenadas de tela.
    let mut origins: Vec<(f32, f32)> = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let layout = tree.layout(*node).expect("layout Taffy");
        let parent_origin = if parents[index] == NO_PARENT {
            (0.0, 0.0)
        } else {
            origins[parents[index]]
        };
        origins.push((
            parent_origin.0 + layout.location.x,
            parent_origin.1 + layout.location.y,
        ));
    }
    nodes
        .iter()
        .zip(&origins)
        .map(|(node, origin)| {
            let layout = tree.layout(*node).expect("layout Taffy");
            RectF::new(origin.0, origin.1, layout.size.width, layout.size.height)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::Widget;
    use aether_core::Anchors;

    fn rect_of(widget: &Widget, name: &str) -> RectF {
        let mut flat = Vec::new();
        flatten(widget, &mut flat);
        let rects = layout(widget);
        let index = flat
            .iter()
            .position(|w| w.name == name)
            .expect("componente");
        rects[index]
    }

    #[test]
    fn absolute_layout_keeps_design_coordinates() {
        let root = Widget::container("Root").rect(0.0, 0.0, 360.0, 640.0);
        let rect = rect_of(&root, "Root");
        assert_eq!(rect, RectF::new(0.0, 0.0, 360.0, 640.0));
    }

    #[test]
    fn child_inside_container_uses_screen_coordinates() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![Widget::text("Text_2").rect(180.0, 56.0, 180.0, 32.0)]);
        let rect = rect_of(&root, "Text_2");
        assert_eq!(rect, RectF::new(180.0, 56.0, 180.0, 32.0));
    }

    #[test]
    fn nested_child_offset_is_relative_to_parent() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![
                Widget::container("Box")
                    .rect(40.0, 40.0, 200.0, 200.0)
                    .children(vec![Widget::button("Btn").rect(100.0, 150.0, 80.0, 30.0)]),
            ]);
        let rect = rect_of(&root, "Btn");
        assert_eq!(rect, RectF::new(100.0, 150.0, 80.0, 30.0));
    }

    fn anchors_de(design: &[RectF], root: &Widget, area: RectF) -> Vec<RectF> {
        let mut flat = Vec::new();
        flatten(root, &mut flat);
        apply_anchors(design, &parents_of(root), &flat, area)
    }

    #[test]
    fn ancora_propaga_o_novo_tamanho_da_janela() {
        let rodape = Widget::button("Rodape")
            .rect(120.0, 580.0, 120.0, 40.0)
            .anchors(Anchors {
                left: true,
                right: true,
                bottom: true,
                top: false,
            });
        let rotulo = Widget::text("Rotulo").rect(120.0, 20.0, 80.0, 20.0);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![rodape, rotulo]);
        let design = layout(&root);
        let maior = anchors_de(&design, &root, RectF::new(0.0, 0.0, 560.0, 840.0));
        assert_eq!(maior[0], RectF::new(0.0, 0.0, 560.0, 840.0));
        // left+right esticam, bottom desce junto com a janela.
        assert_eq!(maior[1], RectF::new(120.0, 780.0, 320.0, 40.0));
        // Sem âncora, o rótulo continua no topo do design.
        assert_eq!(maior[2], RectF::new(120.0, 20.0, 80.0, 20.0));
        // Janela do tamanho exato do design não move nada.
        let igual = anchors_de(&design, &root, RectF::new(0.0, 0.0, 360.0, 640.0));
        assert_eq!(igual, design);
    }

    #[test]
    fn ancora_filha_segue_o_container_ancorado() {
        let dentro = Widget::button("Dentro")
            .rect(180.0, 100.0, 60.0, 30.0)
            .anchors(Anchors {
                right: true,
                ..Default::default()
            });
        let caixa = Widget::container("Caixa")
            .rect(40.0, 40.0, 200.0, 120.0)
            .anchors(Anchors {
                left: true,
                right: true,
                ..Default::default()
            })
            .children(vec![dentro]);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![caixa]);
        let design = layout(&root);
        let largo = anchors_de(&design, &root, RectF::new(0.0, 0.0, 560.0, 640.0));
        assert_eq!(largo[1], RectF::new(40.0, 40.0, 400.0, 120.0));
        // Botão a 20 px da borda direita da caixa: 440-60 = 380.
        assert_eq!(largo[2], RectF::new(380.0, 100.0, 60.0, 30.0));
    }
}
