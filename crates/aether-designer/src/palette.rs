use aether_widgets::{
    all_widget_defs,
    ui::{ACCENT, BORDER, MUTED, SELECTED, TEXT, component_icon, paint_icon},
};
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

pub struct Palette;

impl Palette {
    pub fn draw(ui: &mut Ui) {
        ui.label(egui::RichText::new("Componentes").size(14.0).strong());
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Arraste para a prancheta")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(8.0);
        let mut category = "";
        for def in all_widget_defs() {
            if def.category != category {
                category = def.category;
                aether_widgets::ui::section(ui, category);
            }
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 44.0),
                Sense::click_and_drag(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    def.display_name,
                )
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
            let icon = Rect::from_center_size(
                egui::pos2(rect.left() + 22.0, rect.center().y),
                Vec2::splat(19.0),
            );
            paint_icon(
                ui.painter(),
                icon,
                component_icon(&def.component_type),
                ACCENT,
            );
            ui.painter().text(
                egui::pos2(rect.left() + 42.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                def.display_name,
                egui::FontId::proportional(13.0),
                TEXT,
            );
            for y in [-3.0, 3.0] {
                for x in [-2.0, 2.0] {
                    ui.painter().circle_filled(
                        egui::pos2(rect.right() - 13.0 + x, rect.center().y + y),
                        0.9,
                        MUTED,
                    );
                }
            }
            response.dnd_set_drag_payload(def.component_type);
            response
                .on_hover_text(format!(
                    "Arrastar {} · {} × {} px",
                    def.display_name, def.default_size.0, def.default_size.1
                ))
                .on_hover_cursor(egui::CursorIcon::Grab);
        }
    }
}
