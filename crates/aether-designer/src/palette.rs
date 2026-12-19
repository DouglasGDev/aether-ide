use aether_widgets::all_widget_defs;
use egui::{Sense, Ui, Vec2};

pub struct Palette;

impl Palette {
    pub fn draw(ui: &mut Ui) {
        ui.heading("Componentes");
        ui.label(egui::RichText::new("Arraste para a tela").small().weak());
        ui.separator();
        let mut category = "";
        for def in all_widget_defs() {
            if def.category != category {
                category = def.category;
                ui.add_space(12.0);
                ui.label(egui::RichText::new(category).small().strong());
            }
            let response = ui.add_sized(
                Vec2::new(ui.available_width(), 32.0),
                egui::Button::new(def.display_name).sense(Sense::click_and_drag()),
            );
            response.dnd_set_drag_payload(def.component_type);
            response.on_hover_cursor(egui::CursorIcon::Grab);
        }
    }
}
