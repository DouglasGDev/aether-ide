use aether_widgets::{
    all_widget_defs,
    panel::{self, Tone},
    ui::{ACCENT, BORDER, MUTED, SELECTED, TEXT, component_icon, paint_icon},
};
use egui::{Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// A biblioteca de componentes da lateral esquerda: agrupada por categoria,
/// fechável, e filtrável pelo nome — a lista não cresce mais que a janela.
#[derive(Default)]
pub struct Palette {
    busca: String,
}

impl Palette {
    pub fn draw(&mut self, ui: &mut Ui) {
        let grupos = grupos(&self.busca);
        let achados: usize = grupos.iter().map(|(_, defs)| defs.len()).sum();
        panel::panel_header(ui, "Componentes", |ui| {
            panel::info(
                ui,
                "Arraste o componente para a prancheta: ele nasce com o tamanho padrão.",
            );
            panel::chip(
                ui,
                &panel::plural(achados, "tipo", "tipos"),
                if achados == 0 {
                    Tone::Warn
                } else {
                    Tone::Neutral
                },
            );
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.busca)
                .hint_text("buscar componente")
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(8.0, 5.0)),
        );
        if achados == 0 {
            panel::empty_state(ui, "nenhum componente com esse nome.");
            return;
        }
        for (categoria, defs) in grupos {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("{categoria} · {}", defs.len()))
                    .size(11.5)
                    .strong()
                    .color(MUTED),
            )
            .id_salt(&categoria)
            .default_open(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for def in &defs {
                    widget_row(ui, def);
                }
            });
        }
    }
}

/// O texto digitado deixa passar o nome, a categoria ou o tipo do componente:
/// `barra`, `Barras` e `ProgressBar` acham a mesma linha.
fn grupos(busca: &str) -> Vec<(String, Vec<aether_widgets::WidgetDef>)> {
    let filtro = busca.trim().to_lowercase();
    let combina = |def: &aether_widgets::WidgetDef| {
        filtro.is_empty()
            || def.display_name.to_lowercase().contains(&filtro)
            || def.category.to_lowercase().contains(&filtro)
            || format!("{:?}", def.component_type)
                .to_lowercase()
                .contains(&filtro)
    };
    let mut grupos: Vec<(String, Vec<aether_widgets::WidgetDef>)> = Vec::new();
    for def in all_widget_defs() {
        if !combina(&def) {
            continue;
        }
        if let Some((_, itens)) = grupos.iter_mut().find(|(nome, _)| *nome == def.category) {
            itens.push(def);
        } else {
            grupos.push((def.category.to_string(), vec![def]));
        }
    }
    grupos
}

fn widget_row(ui: &mut Ui, def: &aether_widgets::WidgetDef) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 34.0),
        Sense::click_and_drag(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), def.display_name)
    });
    let active = response.hovered() || response.dragged() || response.has_focus();
    ui.painter().rect_filled(
        rect,
        6.0,
        if active {
            SELECTED
        } else {
            Color32::from_rgb(249, 250, 251)
        },
    );
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, if active { ACCENT } else { BORDER }),
        StrokeKind::Inside,
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(18.0),
        ),
        component_icon(&def.component_type),
        ACCENT,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        def.display_name,
        egui::FontId::proportional(12.5),
        TEXT,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{}×{}", def.default_size.0, def.default_size.1),
        egui::FontId::proportional(10.0),
        MUTED,
    );
    response.dnd_set_drag_payload(def.component_type.clone());
    response
        .on_hover_text(format!(
            "Arraste {} para a prancheta · {} × {} px",
            def.display_name, def.default_size.0, def.default_size.1
        ))
        .on_hover_cursor(egui::CursorIcon::Grab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_filtro_agrupa_por_nome_categoria_e_tipo() {
        let todas = grupos("").len();
        assert!(todas >= 3, "as categorias sumiram da biblioteca");
        let barras = grupos("barra");
        assert!(
            barras
                .iter()
                .any(|(_, defs)| defs.iter().any(|d| d.display_name.contains("Barra"))),
            "barra não achou a Barra de progresso"
        );
        assert_eq!(grupos("progress").len(), 1, "o tipo também deveria achá-lo");
        assert!(
            grupos("nada-assim").is_empty(),
            "filtro sem hit inventa linha"
        );
    }
}
