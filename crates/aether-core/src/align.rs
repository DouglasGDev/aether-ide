use crate::model::ComponentNode;
use crate::properties::Dimension;

/// Operações de alinhamento/distribuição no estilo Delphi (Position → Align).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignOp {
    Left,
    Right,
    Top,
    Bottom,
    CenterH,
    CenterV,
    DistributeH,
    DistributeV,
}

impl AlignOp {
    pub fn label(&self) -> &'static str {
        match self {
            AlignOp::Left => "Esquerda",
            AlignOp::Right => "Direita",
            AlignOp::Top => "Topo",
            AlignOp::Bottom => "Base",
            AlignOp::CenterH => "Centro horizontal",
            AlignOp::CenterV => "Centro vertical",
            AlignOp::DistributeH => "Espaço horizontal",
            AlignOp::DistributeV => "Espaço vertical",
        }
    }
}

/// Resolve uma dimensão contra o tamanho do pai; `Auto` vale 0 porque o
/// alinhamento só reposiciona o que tem tamanho conhecido.
pub fn effective_size(node: &ComponentNode, parent: (f32, f32)) -> (f32, f32) {
    let resolve = |dimension: &Dimension, along: f32| match dimension {
        Dimension::Px(value) => *value,
        Dimension::Percent(value) => along * value / 100.0,
        Dimension::Auto => 0.0,
    };
    (
        resolve(&node.layout.width, parent.0),
        resolve(&node.layout.height, parent.1),
    )
}

/// Aplica a operação in-place sobre irmãos que compartilham o mesmo pai.
/// `parent` é o tamanho resolvido do pai; posições ficam dentro de `0..parent`.
pub fn apply_align(nodes: &mut [ComponentNode], parent: (f32, f32), op: AlignOp) {
    if nodes.len() < 2 {
        return;
    }
    let sizes: Vec<(f32, f32)> = nodes
        .iter()
        .map(|node| effective_size(node, parent))
        .collect();
    match op {
        AlignOp::Left => {
            let edge = nodes
                .iter()
                .fold(f32::MAX, |acc, node| acc.min(node.layout.x))
                .max(0.0);
            for node in nodes.iter_mut() {
                node.layout.x = edge;
            }
        }
        AlignOp::Right => {
            let edge = nodes
                .iter()
                .zip(&sizes)
                .fold(0.0_f32, |acc, (node, size)| acc.max(node.layout.x + size.0));
            for (node, size) in nodes.iter_mut().zip(&sizes) {
                node.layout.x = (edge - size.0).max(0.0);
            }
        }
        AlignOp::Top => {
            let edge = nodes
                .iter()
                .fold(f32::MAX, |acc, node| acc.min(node.layout.y))
                .max(0.0);
            for node in nodes.iter_mut() {
                node.layout.y = edge;
            }
        }
        AlignOp::Bottom => {
            let edge = nodes
                .iter()
                .zip(&sizes)
                .fold(0.0_f32, |acc, (node, size)| acc.max(node.layout.y + size.1));
            for (node, size) in nodes.iter_mut().zip(&sizes) {
                node.layout.y = (edge - size.1).max(0.0);
            }
        }
        AlignOp::CenterH => {
            for (node, size) in nodes.iter_mut().zip(&sizes) {
                node.layout.x = ((parent.0 - size.0) / 2.0).max(0.0);
            }
        }
        AlignOp::CenterV => {
            for (node, size) in nodes.iter_mut().zip(&sizes) {
                node.layout.y = ((parent.1 - size.1) / 2.0).max(0.0);
            }
        }
        AlignOp::DistributeH | AlignOp::DistributeV => {
            let horizontal = op == AlignOp::DistributeH;
            let mut order: Vec<usize> = (0..nodes.len()).collect();
            order.sort_by(|&a, &b| {
                let ka = if horizontal {
                    nodes[a].layout.x
                } else {
                    nodes[a].layout.y
                };
                let kb = if horizontal {
                    nodes[b].layout.x
                } else {
                    nodes[b].layout.y
                };
                ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
            });
            if order.len() < 3 {
                return;
            }
            let key = |index: usize| {
                if horizontal {
                    nodes[index].layout.x
                } else {
                    nodes[index].layout.y
                }
            };
            let span = |index: usize| {
                if horizontal {
                    sizes[index].0
                } else {
                    sizes[index].1
                }
            };
            let first = order[0];
            let last = order[order.len() - 1];
            // gap igual entre bordas: os extremos ficam fixos, o resto desliza.
            let total = key(last) - key(first);
            let used: f32 = sizes.iter().enumerate().fold(0.0, |acc, (index, size)| {
                acc + if index == last {
                    0.0
                } else if horizontal {
                    size.0
                } else {
                    size.1
                }
            });
            let free = (total - used).max(0.0);
            let gap = free / (order.len() as f32 - 1.0);
            let mut cursor = key(first);
            for &index in &order {
                if horizontal {
                    nodes[index].layout.x = cursor;
                } else {
                    nodes[index].layout.y = cursor;
                }
                cursor += span(index) + gap;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ComponentType;

    fn button(x: f32, y: f32, w: f32, h: f32) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::Button);
        node.layout.x = x;
        node.layout.y = y;
        node.layout.width = Dimension::Px(w);
        node.layout.height = Dimension::Px(h);
        node
    }

    #[test]
    fn fewer_than_two_nodes_is_unchanged() {
        let mut single = vec![button(10.0, 10.0, 40.0, 20.0)];
        let before = single[0].layout.clone();
        apply_align(&mut single, (360.0, 640.0), AlignOp::Left);
        assert_eq!(single[0].layout, before);
        let mut empty: Vec<ComponentNode> = Vec::new();
        apply_align(&mut empty, (360.0, 640.0), AlignOp::DistributeH);
        assert!(empty.is_empty());
    }

    #[test]
    fn left_right_top_bottom_use_outermost_edges() {
        let mut nodes = vec![
            button(30.0, 50.0, 40.0, 20.0),
            button(10.0, 20.0, 60.0, 30.0),
            button(80.0, 90.0, 40.0, 20.0),
        ];
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::Left);
        assert!(nodes.iter().all(|node| node.layout.x == 10.0));
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::Right);
        // borda direita = 10 + 60 = 70 para todos
        assert!(
            nodes
                .iter()
                .zip(&[40.0, 60.0, 40.0])
                .all(|(node, width)| node.layout.x + width == 70.0)
        );
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::Top);
        assert!(nodes.iter().all(|node| node.layout.y == 20.0));
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::Bottom);
        // borda inferior = 20 + 30 = 50 para todos
        assert!(
            nodes
                .iter()
                .zip(&[20.0, 30.0, 20.0])
                .all(|(node, height)| node.layout.y + height == 50.0)
        );
    }

    #[test]
    fn centers_place_nodes_mid_parent() {
        let mut nodes = vec![
            button(0.0, 0.0, 40.0, 20.0),
            button(200.0, 300.0, 100.0, 50.0),
        ];
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::CenterH);
        assert_eq!(nodes[0].layout.x, 160.0);
        assert_eq!(nodes[1].layout.x, 130.0);
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::CenterV);
        assert_eq!(nodes[0].layout.y, 310.0);
        assert_eq!(nodes[1].layout.y, 295.0);
    }

    #[test]
    fn distribute_equalizes_gaps_keeping_extremes() {
        let mut nodes = vec![
            button(200.0, 0.0, 40.0, 20.0),
            button(20.0, 0.0, 40.0, 20.0),
            button(120.0, 0.0, 40.0, 20.0),
            button(90.0, 0.0, 40.0, 20.0),
        ];
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::DistributeH);
        let xs: Vec<f32> = nodes.iter().map(|node| node.layout.x).collect();
        // ordem original [200, 20, 120, 90]; ordenados: 20, 90, 120, 200;
        // extremos fixos; folga 180-120=60, gap 20 → 20, 80, 140, 200
        assert_eq!(xs, vec![200.0, 20.0, 140.0, 80.0]);
    }

    #[test]
    fn distribute_vertical_uses_y_axis() {
        let mut nodes = vec![
            button(0.0, 300.0, 40.0, 20.0),
            button(0.0, 20.0, 40.0, 20.0),
            button(0.0, 150.0, 40.0, 20.0),
            button(0.0, 80.0, 40.0, 20.0),
        ];
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::DistributeV);
        let ys: Vec<f32> = nodes.iter().map(|node| node.layout.y).collect();
        // ordem original [300, 20, 150, 80]; ordenados: 20, 80, 150, 300;
        // extremos fixos; folga 280-120=160, gap 160/3
        let gap = 160.0 / 3.0;
        assert_eq!(ys[0], 300.0);
        assert_eq!(ys[1], 20.0);
        assert!((ys[2] - (20.0 + 2.0 * (40.0 + gap))).abs() < 0.01);
        assert!((ys[3] - (20.0 + 40.0 + gap)).abs() < 0.01);
    }

    #[test]
    fn distribute_with_two_nodes_leaves_positions_untouched() {
        let mut nodes = vec![
            button(10.0, 0.0, 40.0, 20.0),
            button(120.0, 0.0, 40.0, 20.0),
        ];
        let before: Vec<_> = nodes.iter().map(|node| node.layout.clone()).collect();
        apply_align(&mut nodes, (360.0, 640.0), AlignOp::DistributeH);
        let after: Vec<_> = nodes.iter().map(|node| node.layout.clone()).collect();
        assert_eq!(after, before);
    }

    #[test]
    fn effective_size_resolves_percent_and_auto() {
        let mut node = button(0.0, 0.0, 0.0, 0.0);
        node.layout.width = Dimension::Percent(50.0);
        node.layout.height = Dimension::Auto;
        let (width, height) = effective_size(&node, (360.0, 640.0));
        assert_eq!(width, 180.0);
        assert_eq!(height, 0.0);
    }
}
