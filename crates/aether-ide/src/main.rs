use aether_core::{
    CommandHistory, ComponentNode, DesignDocument, RemoveComponentCommand, UpdateComponentCommand,
};
use aether_designer::{DesignerCanvas, Palette, Selection};
use aether_inspector::ObjectInspector;
use eframe::egui;
use std::path::Path;

#[derive(Clone, Copy)]
enum FileAction {
    Open,
    Save,
}

struct FileDialog {
    action: FileAction,
    path: String,
    overwrite: bool,
}

struct AetherIde {
    doc: DesignDocument,
    saved_document: String,
    canvas: DesignerCanvas,
    selection: Selection,
    history: CommandHistory,
    inspector: ObjectInspector,
    file_path: String,
    file_dialog: Option<FileDialog>,
    confirm_new: bool,
    message: String,
}

impl Default for AetherIde {
    fn default() -> Self {
        let doc = DesignDocument::new("Tela Principal");
        Self {
            saved_document: doc.to_ron().unwrap(),
            doc,
            canvas: DesignerCanvas::new(),
            selection: Selection::new(),
            history: CommandHistory::new(),
            inspector: ObjectInspector::default(),
            file_path: "tela.aether".into(),
            file_dialog: None,
            confirm_new: false,
            message: "Designer de telas · layout absoluto · preview de design".into(),
        }
    }
}

impl AetherIde {
    fn flush_inspector(&mut self) {
        if let Some(node) = self.inspector.flush() {
            self.history
                .execute(Box::new(UpdateComponentCommand::new(node)), &mut self.doc);
        }
    }

    fn is_dirty(&self) -> bool {
        self.doc
            .to_ron()
            .is_ok_and(|ron| ron != self.saved_document)
    }

    fn new_document(&mut self) {
        *self = Self::default();
    }

    fn show_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut open = true;
        let title = match dialog.action {
            FileAction::Open => "Abrir projeto",
            FileAction::Save => "Salvar projeto",
        };
        egui::Window::new(title)
            .id(egui::Id::new("file_dialog"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Caminho do arquivo .aether");
                if ui
                    .add(egui::TextEdit::singleline(&mut dialog.path).desired_width(440.0))
                    .changed()
                {
                    dialog.overwrite = false;
                }
                if matches!(dialog.action, FileAction::Open) && self.is_dirty() {
                    ui.colored_label(
                        egui::Color32::DARK_RED,
                        "Abrir substituirá as alterações não salvas.",
                    );
                }
                if dialog.overwrite {
                    ui.colored_label(
                        egui::Color32::DARK_RED,
                        "O arquivo já existe. Confirme para substituí-lo.",
                    );
                }
                ui.horizontal(|ui| {
                    let label = if dialog.overwrite {
                        "Confirmar substituição"
                    } else {
                        title
                    };
                    if ui.button(label).clicked() {
                        if dialog.path.trim().is_empty() {
                            self.message = "Informe um caminho de arquivo.".into();
                            return;
                        }
                        match dialog.action {
                            FileAction::Save => {
                                if Path::new(&dialog.path).exists() && !dialog.overwrite {
                                    dialog.overwrite = true;
                                    return;
                                }
                                self.flush_inspector();
                                let result = self.doc.validate().and_then(|()| {
                                    self.doc.to_ron().map_err(aether_core::AetherError::from)
                                });
                                match result {
                                    Ok(ron) => match std::fs::write(&dialog.path, &ron) {
                                        Ok(()) => {
                                            self.saved_document = ron;
                                            self.file_path = dialog.path.clone();
                                            self.message =
                                                format!("Projeto salvo: {}", dialog.path);
                                            keep = false;
                                        }
                                        Err(error) => {
                                            self.message =
                                                format!("Não foi possível salvar: {error}")
                                        }
                                    },
                                    Err(error) => {
                                        self.message = format!("Projeto inválido: {error}")
                                    }
                                }
                            }
                            FileAction::Open => match load_document(Path::new(&dialog.path)) {
                                Ok(doc) => {
                                    self.saved_document = doc.to_ron().unwrap();
                                    self.doc = doc;
                                    self.selection.deselect();
                                    self.history.clear();
                                    self.inspector = ObjectInspector::default();
                                    self.canvas.cancel_gesture();
                                    self.file_path = dialog.path.clone();
                                    self.message = format!("Projeto aberto: {}", dialog.path);
                                    keep = false;
                                }
                                Err(error) => {
                                    self.message = format!("Não foi possível abrir: {error}")
                                }
                            },
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                });
            });
        if keep && open {
            self.file_dialog = Some(dialog);
        }
    }
}

impl eframe::App for AetherIde {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let text_editing = ctx.wants_keyboard_input();
        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("AETHER").strong());
                ui.separator();
                if ui.button("Novo").clicked() {
                    self.flush_inspector();
                    if self.is_dirty() {
                        self.confirm_new = true;
                    } else {
                        self.new_document();
                    }
                }
                if ui.button("Abrir").clicked() {
                    self.file_dialog = Some(FileDialog {
                        action: FileAction::Open,
                        path: self.file_path.clone(),
                        overwrite: false,
                    });
                }
                if ui.button("Salvar").clicked() {
                    self.file_dialog = Some(FileDialog {
                        action: FileAction::Save,
                        path: self.file_path.clone(),
                        overwrite: false,
                    });
                }
                ui.separator();
                if ui
                    .add_enabled(self.history.can_undo(), egui::Button::new("Desfazer"))
                    .clicked()
                {
                    self.flush_inspector();
                    self.history.undo(&mut self.doc);
                }
                if ui
                    .add_enabled(self.history.can_redo(), egui::Button::new("Refazer"))
                    .clicked()
                {
                    self.history.redo(&mut self.doc);
                }
                ui.separator();
                ui.label("Zoom");
                ui.add(egui::Slider::new(&mut self.canvas.zoom, 0.4..=1.4).show_value(false));
                ui.label(format!("{}%", (self.canvas.zoom * 100.0).round()));
            });
        });
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(if self.is_dirty() {
                        "Não salvo"
                    } else {
                        "Salvo"
                    });
                    ui.label(format!(
                        "{} × {}",
                        self.doc.metadata.target_width as u32,
                        self.doc.metadata.target_height as u32
                    ));
                });
            });
        });
        egui::SidePanel::left("toolbox")
            .default_width(200.0)
            .min_width(180.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    Palette::draw(ui);
                    ui.add_space(24.0);
                    ui.heading("Estrutura");
                    ui.separator();
                    draw_tree(ui, &self.doc.root, &mut self.selection);
                });
            });
        egui::SidePanel::right("inspector")
            .default_width(310.0)
            .min_width(280.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let node = self
                        .selection
                        .selected_id
                        .and_then(|id| self.doc.root.find(id));
                    let is_root = self.selection.selected_id == Some(self.doc.root.id);
                    for update in self.inspector.draw(ui, node, is_root) {
                        self.history
                            .execute(Box::new(UpdateComponentCommand::new(update)), &mut self.doc);
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(&self.doc.name);
                ui.label(egui::RichText::new("Preview de design").small().weak());
            });
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| {
                self.canvas
                    .draw(ui, &mut self.doc, &mut self.selection, &mut self.history);
            });
        });

        if self.file_dialog.is_none() && !self.confirm_new {
            if !text_editing {
                if ctx.input(|i| {
                    i.modifiers.ctrl
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z)))
                }) {
                    self.history.redo(&mut self.doc);
                } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
                    self.history.undo(&mut self.doc);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Delete))
                    && let Some(id) = self
                        .selection
                        .selected_id
                        .filter(|id| *id != self.doc.root.id)
                {
                    self.history
                        .execute(Box::new(RemoveComponentCommand::new(id)), &mut self.doc);
                    self.selection.deselect();
                }
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
                self.file_dialog = Some(FileDialog {
                    action: FileAction::Save,
                    path: self.file_path.clone(),
                    overwrite: false,
                });
            }
        }
        if let Some(id) = self.selection.selected_id
            && self.doc.root.find(id).is_none()
        {
            self.selection.deselect();
        }
        self.show_file_dialog(ctx);
        if self.confirm_new {
            egui::Window::new("Descartar alterações?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("O projeto atual tem alterações não salvas.");
                    ui.horizontal(|ui| {
                        if ui.button("Descartar e criar novo").clicked() {
                            self.new_document();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.confirm_new = false;
                        }
                    });
                });
        }
    }
}

fn draw_tree(ui: &mut egui::Ui, node: &ComponentNode, selection: &mut Selection) {
    ui.push_id(node.id.0, |ui| {
        let label = node
            .name
            .clone()
            .unwrap_or_else(|| format!("{:?}", node.component_type));
        if ui
            .selectable_label(selection.is_selected(node.id), label)
            .clicked()
        {
            selection.select(node.id);
        }
        ui.indent("children", |ui| {
            for child in &node.children {
                draw_tree(ui, child, selection);
            }
        });
    });
}

fn load_document(path: &Path) -> Result<DesignDocument, String> {
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > 2 * 1024 * 1024 {
        return Err("Arquivo excede o limite de 2 MiB.".into());
    }
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    DesignDocument::from_ron(&text).map_err(|error| error.to_string())
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Aether IDE")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([900.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Aether IDE",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(AetherIde::default()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{AddComponentCommand, ComponentType};

    #[test]
    fn new_document_resets_selection_history_and_dirty_flag() {
        let mut app = AetherIde::default();
        let node = ComponentNode::new(ComponentType::Button);
        app.selection.select(node.id);
        app.history.execute(
            Box::new(AddComponentCommand::new(None, node, 0)),
            &mut app.doc,
        );
        assert!(app.is_dirty());
        app.new_document();
        assert!(!app.is_dirty());
        assert!(!app.selection.has_selection());
        assert!(!app.history.can_undo());
    }

    #[test]
    fn reopening_saved_document_preserves_edited_properties_and_geometry() {
        let mut doc = DesignDocument::default();
        let mut node = ComponentNode::new(ComponentType::Button)
            .with_property("label", aether_core::PropertyValue::String("Entrar".into()));
        node.layout.x = 32.0;
        node.layout.y = 48.0;
        doc.root.children.push(node);
        let path = std::env::temp_dir().join(format!(
            "aether-ide-roundtrip-{}.aether",
            std::process::id()
        ));
        std::fs::write(&path, doc.to_ron().unwrap()).unwrap();
        let restored = load_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(restored.to_ron().unwrap(), doc.to_ron().unwrap());
    }
}
