//! A árvore da tela — o painel Estrutura.
//!
//! Uma linha por componente, com o glifo do tipo, o nome e a seleção. A única
//! frase fixa é o cabeçalho: a dica de multi-seleção mora no selo `info` e a
//! contagem de selecionados só aparece quando existe seleção.

use crate::*;

impl AetherIde {
    /// Cabeçalho + árvore + estado vazio, no lugar do conteúdo.
    pub(crate) fn draw_structure(&mut self, ui: &mut egui::Ui) {
        let selecionados = self.selection.count();
        panel::panel_header(ui, "Estrutura", |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if selecionados > 0 {
                panel::chip(ui, &format!("{selecionados}"), Tone::Accent)
                    .on_hover_text(panel::plural(selecionados, "selecionado", "selecionados"));
            }
            panel::info(
                ui,
                "Clique troca a seleção · Ctrl+clique soma · a ordem é a de pintura",
            );
        });
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("tree_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.doc.root.children.is_empty() {
                    panel::empty_state(ui, "A tela ainda não tem componente.");
                } else {
                    draw_tree(ui, &self.doc.root, &mut self.selection);
                }
            });
    }
}

/// Uma linha da árvore e, embaixo indentado, as linhas dos filhos.
pub(crate) fn draw_tree(ui: &mut egui::Ui, node: &ComponentNode, selection: &mut Selection) {
    ui.push_id(node.id.0, |ui| {
        let label = node
            .name
            .clone()
            .unwrap_or_else(|| format!("{:?}", node.component_type));
        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), 28.0),
            egui::Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                selection.is_selected(node.id),
                &label,
            )
        });
        let selected = selection.is_selected(node.id);
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 4.0, design::SELECTED);
        }
        if selected {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, egui::Vec2::new(3.0, rect.height())),
                2.0,
                ACCENT,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let color = if !node.visible {
            MUTED
        } else if selected {
            ACCENT
        } else {
            TEXT
        };
        design::paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 17.0, rect.center().y),
                egui::Vec2::splat(14.0),
            ),
            design::component_icon(&node.component_type),
            color,
        );
        let text_rect =
            egui::Rect::from_min_max(egui::pos2(rect.left() + 30.0, rect.top()), rect.max);
        ui.painter()
            .with_clip_rect(text_rect.intersect(ui.clip_rect()))
            .text(
                text_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                &label,
                egui::FontId::proportional(12.0),
                color,
            );
        let response = response.on_hover_text(format!(
            "{} · {}",
            label,
            design::component_name(&node.component_type)
        ));
        if response.clicked() {
            if ui.input(|i| i.modifiers.ctrl) {
                selection.toggle(node.id);
            } else {
                selection.select(node.id);
            }
        }
        if !node.children.is_empty() {
            ui.indent("children", |ui| {
                for child in &node.children {
                    draw_tree(ui, child, selection);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um quadro da árvore com o ponteiro onde o teste quer bater.
    fn quadro(
        ctx: &egui::Context,
        node: &ComponentNode,
        sel: &mut Selection,
        ponto: egui::Pos2,
        pressionado: bool,
        ctrl: bool,
        instante: f64,
    ) {
        let mut entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 400.0),
            )),
            time: Some(instante),
            modifiers: if ctrl {
                egui::Modifiers::CTRL
            } else {
                egui::Modifiers::NONE
            },
            ..Default::default()
        };

        entrada.events.push(egui::Event::PointerMoved(ponto));
        entrada.events.push(egui::Event::PointerButton {
            pos: ponto,
            button: egui::PointerButton::Primary,
            pressed: pressionado,
            modifiers: if ctrl {
                egui::Modifiers::CTRL
            } else {
                egui::Modifiers::NONE
            },
        });
        let _ = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("arvore"))
                .fixed_pos(egui::pos2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(300.0);
                    draw_tree(ui, node, sel);
                });
        });
    }

    /// Clique completo: pousar, apertar, soltar — como o egui resolve `clicked`.
    /// O relógio do contexto só anda para a frente, então cada quadro soma.
    fn bater(
        ctx: &egui::Context,
        node: &ComponentNode,
        sel: &mut Selection,
        ponto: egui::Pos2,
        ctrl: bool,
    ) {
        for pressionado in [false, false, true, false] {
            let instante = ctx.input(|i| i.time) + 0.01;
            quadro(ctx, node, sel, ponto, pressionado, ctrl, instante);
        }
    }

    fn arvore() -> (egui::Context, ComponentNode, ComponentId) {
        let mut pai = ComponentNode::new(ComponentType::Container).with_name("Grupo");
        let filho = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id = filho.id;
        pai.children.push(filho);
        (egui::Context::default(), pai, id)
    }

    #[test]
    fn bater_na_linha_do_filho_seleciona_o_filho() {
        let (ctx, pai, id) = arvore();
        let mut sel = Selection::default();
        // linha zero = raiz (28 px), linha um = o filho, já dentro do indent.
        bater(&ctx, &pai, &mut sel, egui::pos2(40.0, 45.0), false);
        assert!(
            sel.is_selected(id),
            "a segunda linha da árvore não selecionou o filho: {:?}",
            sel.ids()
        );
    }

    #[test]
    fn ctrl_bater_soma_sem_derrubar_a_linha_anterior() {
        let (ctx, pai, id) = arvore();
        let mut sel = Selection::default();
        bater(&ctx, &pai, &mut sel, egui::pos2(40.0, 8.0), false);
        bater(&ctx, &pai, &mut sel, egui::pos2(40.0, 40.0), true);
        assert_eq!(
            sel.count(),
            2,
            "ctrl+clique trocou a seleção em vez de somar"
        );
        assert!(sel.is_selected(pai.id) && sel.is_selected(id));
    }
}
