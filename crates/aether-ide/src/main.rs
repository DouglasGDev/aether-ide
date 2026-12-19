use aether_core::{
    CommandHistory, ComponentNode, DesignDocument, RemoveComponentCommand, UpdateComponentCommand,
};
use aether_designer::{DesignerCanvas, Palette, Selection};
use aether_inspector::ObjectInspector;
use aether_widgets::ui::{self as design, ACCENT, BORDER, CANVAS, Icon, MUTED, SURFACE, TEXT};
use eframe::egui;
use std::path::{Path, PathBuf};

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
    code_window: bool,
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
            code_window: false,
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

    fn request_new(&mut self) {
        self.flush_inspector();
        if self.is_dirty() {
            self.confirm_new = true;
        } else {
            self.new_document();
        }
    }

    fn request_file(&mut self, action: FileAction) {
        self.file_dialog = Some(FileDialog {
            action,
            path: self.file_path.clone(),
            overwrite: false,
        });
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

    fn generate_project(&mut self) {
        self.flush_inspector();
        match write_project(&self.doc, &project_dir(&self.file_path)) {
            Ok(message) => self.message = message,
            Err(error) => self.message = format!("Não foi possível gerar o projeto: {error}"),
        }
    }
}

/// Pasta do projeto gerado: ao lado do documento salvo, `<nome>_app`.
fn project_dir(file_path: &str) -> PathBuf {
    let path = Path::new(file_path);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "tela".into());
    let name = if stem.to_lowercase().ends_with("_app") {
        stem
    } else {
        format!("{stem}_app")
    };
    path.parent().unwrap_or(Path::new(".")).join(name)
}

fn runtime_path() -> String {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dir.pop();
    dir.push("aether-runtime");
    dir.display().to_string().replace('\\', "/")
}

/// Escreve os arquivos do projeto; `handlers.rs` existente é mesclado,
/// nunca reescrito — a lógica do usuário pertence a ele.
fn write_project(doc: &DesignDocument, dir: &Path) -> Result<String, String> {
    let config = aether_codegen::CodegenConfig {
        project_name: aether_codegen::snake_case(&doc.name),
        runtime_path: runtime_path(),
    };
    let files = aether_codegen::generate(doc, &config)?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let mut handlers_merged = false;
    for file in &files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let content = if file.path == "src/handlers.rs" && path.exists() {
            let existing = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            let merged = aether_codegen::merge_handlers(&existing, doc);
            handlers_merged = merged != existing;
            merged
        } else {
            file.content.clone()
        };
        std::fs::write(&path, content).map_err(|error| error.to_string())?;
    }
    Ok(format!(
        "{} arquivos gerados em {}{}",
        files.len(),
        dir.display(),
        if handlers_merged {
            " · handlers.rs mesclado"
        } else {
            ""
        }
    ))
}

impl eframe::App for AetherIde {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let text_editing = ctx.wants_keyboard_input();
        let panel_frame = egui::Frame::new()
            .fill(SURFACE)
            .inner_margin(egui::Margin::symmetric(12, 8));
        egui::TopBottomPanel::top("menu_bar")
            .exact_height(48.0)
            .frame(panel_frame)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (mark, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
                    ui.painter().rect_filled(mark, 7.0, ACCENT);
                    ui.painter().text(
                        mark.center(),
                        egui::Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::proportional(20.0),
                        SURFACE,
                    );
                    ui.label(egui::RichText::new("Aether").size(20.0).strong());
                    ui.add_space(16.0);
                    egui::menu::bar(ui, |ui| {
                        ui.menu_button("Arquivo", |ui| {
                            if ui.button("Novo projeto").clicked() {
                                self.request_new();
                                ui.close_menu();
                            }
                            if ui.button("Abrir projeto…").clicked() {
                                self.request_file(FileAction::Open);
                                ui.close_menu();
                            }
                            if ui.button("Salvar projeto…     Ctrl+S").clicked() {
                                self.request_file(FileAction::Save);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button("Gerar projeto Rust…     Ctrl+G")
                                .on_hover_text(
                                    "Escreve Cargo.toml, src/main.rs e src/ui.rs; src/handlers.rs é seu",
                                )
                                .clicked()
                            {
                                self.generate_project();
                                ui.close_menu();
                            }
                            if ui
                                .button("Ver código gerado     F12")
                                .on_hover_text("Pré-visualiza o src/ui.rs gerado a partir do design")
                                .clicked()
                            {
                                self.code_window = !self.code_window;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Editar", |ui| {
                            if ui
                                .add_enabled(
                                    self.history.can_undo(),
                                    egui::Button::new("Desfazer     Ctrl+Z"),
                                )
                                .clicked()
                            {
                                self.flush_inspector();
                                self.history.undo(&mut self.doc);
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    self.history.can_redo(),
                                    egui::Button::new("Refazer     Ctrl+Shift+Z"),
                                )
                                .clicked()
                            {
                                self.history.redo(&mut self.doc);
                                ui.close_menu();
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(
                                Path::new(&self.file_path)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                            )
                            .color(MUTED)
                            .size(12.0),
                        )
                        .on_hover_text(&self.file_path);
                    });
                });
            });
        egui::TopBottomPanel::top("toolbar")
            .exact_height(46.0)
            .frame(panel_frame.stroke(egui::Stroke::new(1.0, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if design::action(ui, Icon::New, "Novo", true, false).clicked() {
                        self.request_new();
                    }
                    if design::action(ui, Icon::Open, "Abrir", true, false).clicked() {
                        self.request_file(FileAction::Open);
                    }
                    if design::action(ui, Icon::Save, "Salvar", true, true)
                        .on_hover_text("Salvar projeto · Ctrl+S")
                        .clicked()
                    {
                        self.request_file(FileAction::Save);
                    }
                    if design::action(ui, Icon::Code, "Gerar código", true, false)
                        .on_hover_text("Gerar projeto Rust · Ctrl+G · F12 mostra o ui.rs")
                        .clicked()
                    {
                        self.generate_project();
                    }
                    ui.separator();
                    if design::action(ui, Icon::Undo, "Desfazer", self.history.can_undo(), false)
                        .on_hover_text("Ctrl+Z")
                        .clicked()
                    {
                        self.flush_inspector();
                        self.history.undo(&mut self.doc);
                    }
                    if design::action(ui, Icon::Redo, "Refazer", self.history.can_redo(), false)
                        .on_hover_text("Ctrl+Y / Ctrl+Shift+Z")
                        .clicked()
                    {
                        self.history.redo(&mut self.doc);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}%", (self.canvas.zoom * 100.0).round()))
                                .monospace(),
                        );
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 96.0;
                            ui.add(
                                egui::Slider::new(&mut self.canvas.zoom, 0.4..=1.4)
                                    .show_value(false),
                            )
                            .on_hover_text("Zoom da prancheta");
                        });
                        ui.label(egui::RichText::new("Zoom").color(MUTED));
                    });
                });
            });
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let message_width = (ui.available_width() - 210.0).max(0.0);
                    ui.add_sized(
                        [message_width, 20.0],
                        egui::Label::new(
                            egui::RichText::new(&self.message).size(11.0).color(MUTED),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.message);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if self.is_dirty() {
                                "Não salvo"
                            } else {
                                "Salvo"
                            })
                            .size(11.0)
                            .color(MUTED),
                        );
                        ui.separator();
                        ui.label(egui::RichText::new("Snap 8 px").size(11.0).color(MUTED));
                    });
                });
            });
        egui::SidePanel::left("toolbox")
            .default_width(224.0)
            .min_width(204.0)
            .max_width(300.0)
            .frame(egui::Frame::new().fill(SURFACE))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("structure_panel")
                    .default_height((ui.available_height() - 400.0).clamp(160.0, 280.0))
                    .min_height(160.0)
                    .resizable(true)
                    .frame(
                        egui::Frame::new()
                            .fill(SURFACE)
                            .inner_margin(12)
                            .stroke(egui::Stroke::new(1.0, BORDER)),
                    )
                    .show_inside(ui, |ui| {
                        ui.label(egui::RichText::new("Estrutura").size(14.0).strong());
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .id_salt("tree_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                draw_tree(ui, &self.doc.root, &mut self.selection);
                                if self.doc.root.children.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Os componentes da tela aparecem aqui.",
                                        )
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                }
                            });
                    });
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(SURFACE).inner_margin(12))
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("palette_scroll")
                            .show(ui, Palette::draw);
                    });
            });
        egui::SidePanel::right("inspector")
            .default_width(300.0)
            .min_width(280.0)
            .max_width(380.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(12)
                    .stroke(egui::Stroke::new(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Propriedades").size(14.0).strong());
                ui.add_space(12.0);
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
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("document_tab")
                    .exact_height(40.0)
                    .frame(
                        egui::Frame::new()
                            .fill(SURFACE)
                            .inner_margin(egui::Margin::symmetric(16, 8)),
                    )
                    .show_inside(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            let (icon, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                            design::paint_icon(ui.painter(), icon, Icon::Container, ACCENT);
                            ui.label(egui::RichText::new(&self.doc.name).strong());
                            if self.is_dirty() {
                                let (dot, _) = ui.allocate_exact_size(
                                    egui::Vec2::splat(8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot.center(), 3.0, ACCENT);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} × {}",
                                            self.doc.metadata.target_width as u32,
                                            self.doc.metadata.target_height as u32
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                },
                            );
                        });
                    });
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
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::G)) {
                self.generate_project();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
                self.code_window = !self.code_window;
            }
        }
        if let Some(id) = self.selection.selected_id
            && self.doc.root.find(id).is_none()
        {
            self.selection.deselect();
        }
        self.show_file_dialog(ctx);
        if self.code_window {
            let mut open = true;
            egui::Window::new(format!("Código gerado — src/ui.rs · {}", self.doc.name))
                .id(egui::Id::new("code_window"))
                .default_size([620.0, 460.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.monospace(aether_codegen::ui_source(&self.doc));
                        });
                });
            self.code_window = open;
        }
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
            selection.select(node.id);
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
            design::configure(&cc.egui_ctx);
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

    #[test]
    fn project_dir_uses_file_stem_and_is_idempotent() {
        assert_eq!(project_dir("tela.aether").file_name().unwrap(), "tela_app");
        assert_eq!(
            project_dir("C:/x/meu_jogo.aether")
                .parent()
                .unwrap()
                .file_name()
                .unwrap(),
            "x"
        );
        assert_eq!(project_dir("ja_app.aether").file_name().unwrap(), "ja_app");
    }

    #[test]
    fn write_project_generates_files_and_preserves_user_handlers() {
        let mut doc = DesignDocument::new("Tela Teste");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Botao_1");
        button.events.push(aether_core::EventBinding {
            source: button.id,
            event_name: "onClick".into(),
            handler: aether_core::EventHandler::CallFunction("custom_click".into()),
        });
        doc.root.children.push(button);
        let dir = std::env::temp_dir().join(format!("aether-ide-gen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let message = write_project(&doc, &dir).unwrap();
        assert!(message.contains("arquivos gerados"));
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"tela_teste\""));
        let ui = std::fs::read_to_string(dir.join("src/ui.rs")).unwrap();
        assert!(ui.contains("crate::handlers::custom_click"));
        let handlers = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(handlers.contains("pub fn container_on_click(app: &mut App)"));
        assert!(handlers.contains("pub fn custom_click(app: &mut App)"));
        assert!(!handlers.contains("pub fn botao_1_on_click("));
        let user_code = handlers.replace(
            "pub fn container_on_click(app: &mut App) {",
            "pub fn minha_ajuda() {}\n\npub fn container_on_click(app: &mut App) {",
        );
        std::fs::write(dir.join("src/handlers.rs"), &user_code).unwrap();
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Switch).with_name("Alertas"));
        let message = write_project(&doc, &dir).unwrap();
        assert!(message.contains("handlers.rs mesclado"));
        let merged = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(merged.contains("pub fn minha_ajuda() {}"));
        assert!(merged.contains("pub fn alertas_on_change(app: &mut App)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
