use aether_core::{
    AddComponentCommand, CommandHistory, ComponentId, ComponentNode, ComponentType, DesignDocument,
    Dimension, PropertyValue, UpdateComponentCommand,
};
use aether_widgets::{
    all_widget_defs,
    ui::{ACCENT, BORDER, MUTED, TEXT},
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::selection::Selection;

/// Preferências do designer persistidas pelo IDE (Tools → Options do Delphi).
#[derive(Debug, Clone)]
pub struct CanvasOptions {
    pub show_grid: bool,
    pub snap: bool,
    pub snap_px: f32,
    pub show_tab_order: bool,
}

impl Default for CanvasOptions {
    fn default() -> Self {
        Self {
            show_grid: true,
            snap: true,
            snap_px: 8.0,
            show_tab_order: false,
        }
    }
}

/// Componentes que recebem foco no runtime — a ordem de tabulação do canvas
/// espelha `interactive()` do aether-runtime (ordem de pintura/árvore).
fn tab_focusable(kind: &ComponentType) -> bool {
    matches!(
        kind,
        ComponentType::Button
            | ComponentType::CheckBox
            | ComponentType::RadioButton
            | ComponentType::Switch
            | ComponentType::TextInput
            | ComponentType::ComboBox
            | ComponentType::ListView
            | ComponentType::Slider
    )
}

struct PlacedNode {
    id: ComponentId,
    parent: Option<ComponentId>,
    rect: Rect,
    clip: Rect,
}

struct Gesture {
    original: ComponentNode,
    preview: ComponentNode,
    press: Pos2,
    parent: Rect,
    resize: bool,
}

pub struct DesignerCanvas {
    pub zoom: f32,
    gesture: Option<Gesture>,
    /// Componente atingido por duplo clique — o IDE abre o handler, como no Delphi.
    pub pending_open_code: Option<ComponentId>,
}

impl Default for DesignerCanvas {
    fn default() -> Self {
        Self {
            zoom: 0.9,
            gesture: None,
            pending_open_code: None,
        }
    }
}

impl DesignerCanvas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel_gesture(&mut self) {
        self.gesture = None;
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        doc: &mut DesignDocument,
        selection: &mut Selection,
        history: &mut CommandHistory,
        options: &CanvasOptions,
    ) {
        let form_size =
            Vec2::new(doc.metadata.target_width, doc.metadata.target_height) * self.zoom;
        let available = ui.available_size();
        let size = Vec2::new(
            available.x.max(form_size.x + 112.0),
            available.y.max(form_size.y + 104.0),
        );
        let (canvas, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let form = Rect::from_min_size(
            canvas.min + Vec2::new(((canvas.width() - form_size.x) / 2.0).max(56.0), 64.0),
            form_size,
        );
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel_gesture();
        }
        if let Some(gesture) = &mut self.gesture
            && let Some(pos) = pointer
        {
            let delta = (pos - gesture.press) / self.zoom;
            let original_size = node_size(&gesture.original, gesture.parent.size() / self.zoom);
            if gesture.resize {
                let parent_size = gesture.parent.size() / self.zoom;
                gesture.preview.layout.width = Dimension::Px(
                    snap_to(original_size.x + delta.x, options)
                        .clamp(16.0, (parent_size.x - gesture.original.layout.x).max(16.0)),
                );
                gesture.preview.layout.height = Dimension::Px(
                    snap_to(original_size.y + delta.y, options)
                        .clamp(16.0, (parent_size.y - gesture.original.layout.y).max(16.0)),
                );
            } else {
                let position = bounded_position(
                    Vec2::new(gesture.original.layout.x, gesture.original.layout.y) + delta,
                    original_size,
                    gesture.parent.size() / self.zoom,
                    options,
                );
                gesture.preview.layout.x = position.x;
                gesture.preview.layout.y = position.y;
            }
        }

        let mut placed = Vec::new();
        collect_nodes(
            &doc.root,
            form,
            None,
            form,
            self.zoom,
            self.gesture.as_ref().map(|g| &g.preview),
            &mut placed,
        );
        let painter = ui.painter_at(canvas);
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(18),
            }
            .as_shape(form, 2.0),
        );
        painter.rect_filled(form, 2.0, Color32::WHITE);
        painter.rect_stroke(form, 2.0, Stroke::new(1.0, BORDER), StrokeKind::Outside);
        painter.text(
            form.min - Vec2::new(0.0, 12.0),
            egui::Align2::LEFT_BOTTOM,
            &doc.name,
            egui::FontId::proportional(12.0),
            MUTED,
        );
        draw_rulers(&painter, canvas, form, self.zoom);
        if options.show_grid {
            let grid_painter = painter.with_clip_rect(form);
            let spacing = 16.0 * self.zoom;
            let mut x = form.left() + spacing;
            while x < form.right() {
                let mut y = form.top() + spacing;
                while y < form.bottom() {
                    grid_painter.circle_filled(
                        Pos2::new(x, y),
                        0.65,
                        Color32::from_rgb(227, 233, 237),
                    );
                    y += spacing;
                }
                x += spacing;
            }
        }
        if doc.root.children.is_empty() {
            let icon =
                Rect::from_center_size(form.center() - Vec2::new(0.0, 52.0), Vec2::splat(32.0));
            aether_widgets::ui::paint_icon(
                &painter,
                icon,
                aether_widgets::ui::Icon::Container,
                ACCENT,
            );
            painter.text(
                form.center() - Vec2::new(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "Sua tela começa aqui",
                egui::FontId::proportional(17.0),
                TEXT,
            );
            painter.text(
                form.center() + Vec2::new(0.0, 20.0),
                egui::Align2::CENTER_CENTER,
                "Arraste um componente da biblioteca",
                egui::FontId::proportional(12.0),
                MUTED,
            );
        }
        for item in &placed {
            if item.parent.is_none() {
                continue;
            }
            let node = self
                .gesture
                .as_ref()
                .filter(|g| g.preview.id == item.id)
                .map(|g| &g.preview)
                .unwrap_or_else(|| doc.root.find(item.id).unwrap());
            draw_widget(
                &painter.with_clip_rect(item.clip),
                node,
                item.rect,
                self.zoom,
            );
        }
        if options.show_tab_order {
            let mut order = 0;
            for item in placed.iter() {
                let Some(node) = doc.root.find(item.id) else {
                    continue;
                };
                if item.parent.is_none() || !tab_focusable(&node.component_type) {
                    continue;
                }
                order += 1;
                let badge =
                    Rect::from_min_size(item.rect.min + Vec2::new(-4.0, -4.0), Vec2::splat(16.0));
                painter.circle_filled(badge.center(), 8.0, ACCENT);
                painter.text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    order.to_string(),
                    egui::FontId::monospace(10.0),
                    Color32::WHITE,
                );
            }
        }
        for selected in selection.ids() {
            if let Some(item) = placed.iter().find(|p| p.id == *selected) {
                painter.rect_stroke(
                    item.rect,
                    2.0,
                    Stroke::new(1.5, ACCENT),
                    StrokeKind::Outside,
                );
            }
        }
        if let Some(selected) = selection.primary()
            && let Some(item) = placed.iter().find(|p| p.id == selected)
        {
            let painter = painter.with_clip_rect(form.expand(6.0));
            if item.parent.is_some() {
                painter.rect_filled(resize_handle(item.rect), 1.0, Color32::WHITE);
                painter.rect_stroke(
                    resize_handle(item.rect),
                    1.0,
                    Stroke::new(1.5, ACCENT),
                    StrokeKind::Inside,
                );
                let dimensions = format!(
                    "{} × {}",
                    (item.rect.width() / self.zoom).round(),
                    (item.rect.height() / self.zoom).round()
                );
                let text = painter.layout_no_wrap(
                    dimensions,
                    egui::FontId::monospace(10.0),
                    Color32::WHITE,
                );
                let badge = Rect::from_min_size(
                    item.rect.left_bottom() + Vec2::new(0.0, 10.0),
                    text.size() + Vec2::new(12.0, 8.0),
                );
                painter.rect_filled(badge, 3.0, ACCENT);
                painter.galley(badge.min + Vec2::new(6.0, 4.0), text, Color32::WHITE);
                if pointer.is_some_and(|pos| resize_handle(item.rect).expand(4.0).contains(pos)) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
            }
        }

        if let Some(payload) = response.dnd_hover_payload::<ComponentType>()
            && let Some(pos) = pointer.filter(|pos| form.contains(*pos))
            && let Some(parent) = drop_parent(doc, &placed, pos)
        {
            painter.rect_stroke(
                parent.rect,
                2.0,
                Stroke::new(2.0, ACCENT),
                StrokeKind::Inside,
            );
            if let Some(def) = all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == *payload)
            {
                let size = Vec2::new(def.default_size.0, def.default_size.1)
                    .min(parent.rect.size() / self.zoom);
                let local = bounded_position(
                    (pos - parent.rect.min) / self.zoom,
                    size,
                    parent.rect.size() / self.zoom,
                    options,
                );
                painter.rect_filled(
                    Rect::from_min_size(parent.rect.min + local * self.zoom, size * self.zoom),
                    4.0,
                    ACCENT.linear_multiply(0.2),
                );
            }
        }
        if let Some(payload) = response.dnd_release_payload::<ComponentType>()
            && let Some(pos) = pointer.filter(|pos| form.contains(*pos))
        {
            insert_at(
                doc, &placed, pos, self.zoom, &payload, selection, history, options,
            );
        }
        if response.clicked() && self.gesture.is_none() {
            if let Some(item) = pointer.and_then(|pos| hit_test(&placed, pos)) {
                if ui.input(|i| i.modifiers.ctrl) {
                    selection.toggle(item.id);
                } else {
                    selection.select(item.id);
                }
            } else {
                selection.deselect();
            }
        }
        if response.double_clicked() && self.gesture.is_none() {
            self.pending_open_code = pointer
                .and_then(|pos| hit_test(&placed, pos))
                .map(|item| item.id);
        }
        if response.drag_started()
            && !egui::DragAndDrop::has_any_payload(ui.ctx())
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
        {
            let handle = selection
                .primary()
                .and_then(|id| placed.iter().find(|p| p.id == id))
                .filter(|p| {
                    p.parent.is_some() && resize_handle(p.rect).expand(4.0).contains(press)
                });
            if let Some(item) = handle.or_else(|| hit_test(&placed, press))
                && let Some(parent_id) = item.parent
            {
                let node = doc.root.find(item.id).unwrap().clone();
                let parent = placed.iter().find(|p| p.id == parent_id).unwrap().rect;
                selection.select(item.id);
                self.gesture = Some(Gesture {
                    original: node.clone(),
                    preview: node,
                    press,
                    parent,
                    resize: handle.is_some(),
                });
            }
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
            && let Some(gesture) = self.gesture.take()
            && gesture.original.layout != gesture.preview.layout
        {
            history.execute(Box::new(UpdateComponentCommand::new(gesture.preview)), doc);
        }
    }
}

fn draw_rulers(painter: &egui::Painter, canvas: Rect, form: Rect, scale: f32) {
    let fill = Color32::from_rgb(246, 248, 250);
    let top = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), 24.0));
    let left = Rect::from_min_size(
        canvas.min + Vec2::new(0.0, 24.0),
        Vec2::new(28.0, canvas.height() - 24.0),
    );
    painter.rect_filled(top, 0.0, fill);
    painter.rect_filled(left, 0.0, fill);
    painter.line_segment(
        [top.left_bottom(), top.right_bottom()],
        Stroke::new(1.0, BORDER),
    );
    painter.line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, BORDER),
    );
    for value in (0..=(form.width() / scale) as u32).step_by(50) {
        let x = form.left() + value as f32 * scale;
        let major = value % 100 == 0;
        painter.line_segment(
            [
                Pos2::new(x, top.bottom() - if major { 7.0 } else { 4.0 }),
                Pos2::new(x, top.bottom()),
            ],
            Stroke::new(1.0, BORDER),
        );
        if major {
            painter.text(
                Pos2::new(x + 3.0, top.top() + 3.0),
                egui::Align2::LEFT_TOP,
                value.to_string(),
                egui::FontId::monospace(10.0),
                MUTED,
            );
        }
    }
    for value in (0..=(form.height() / scale) as u32).step_by(50) {
        let y = form.top() + value as f32 * scale;
        let major = value % 100 == 0;
        painter.line_segment(
            [
                Pos2::new(left.right() - if major { 7.0 } else { 4.0 }, y),
                Pos2::new(left.right(), y),
            ],
            Stroke::new(1.0, BORDER),
        );
        if major {
            painter.text(
                Pos2::new(left.left() + 2.0, y + 3.0),
                egui::Align2::LEFT_TOP,
                value.to_string(),
                egui::FontId::monospace(9.0),
                MUTED,
            );
        }
    }
}

fn snap_to(value: f32, options: &CanvasOptions) -> f32 {
    if options.snap && options.snap_px > 0.0 {
        (value / options.snap_px).round() * options.snap_px
    } else {
        value
    }
}

fn bounded_position(position: Vec2, size: Vec2, parent: Vec2, options: &CanvasOptions) -> Vec2 {
    Vec2::new(
        snap_to(position.x, options).clamp(0.0, (parent.x - size.x).max(0.0)),
        snap_to(position.y, options).clamp(0.0, (parent.y - size.y).max(0.0)),
    )
}

fn dimension(value: Dimension, parent: f32, default: f32) -> f32 {
    match value {
        Dimension::Px(value) => value,
        Dimension::Percent(value) => parent * value / 100.0,
        Dimension::Auto => default,
    }
}

fn node_size(node: &ComponentNode, parent: Vec2) -> Vec2 {
    Vec2::new(
        dimension(node.layout.width, parent.x, 120.0),
        dimension(node.layout.height, parent.y, 44.0),
    )
}

fn collect_nodes(
    node: &ComponentNode,
    rect: Rect,
    parent: Option<ComponentId>,
    clip: Rect,
    scale: f32,
    preview: Option<&ComponentNode>,
    placed: &mut Vec<PlacedNode>,
) {
    if !node.visible {
        return;
    }
    placed.push(PlacedNode {
        id: node.id,
        parent,
        rect,
        clip: clip.intersect(rect),
    });
    for child in &node.children {
        let child = preview
            .filter(|draft| draft.id == child.id)
            .unwrap_or(child);
        let child_rect = Rect::from_min_size(
            rect.min + Vec2::new(child.layout.x, child.layout.y) * scale,
            node_size(child, rect.size() / scale) * scale,
        );
        collect_nodes(
            child,
            child_rect,
            Some(node.id),
            clip.intersect(rect),
            scale,
            preview,
            placed,
        );
    }
}

fn hit_test(placed: &[PlacedNode], pointer: Pos2) -> Option<&PlacedNode> {
    placed.iter().rev().find(|p| p.clip.contains(pointer))
}

fn drop_parent<'a>(
    doc: &DesignDocument,
    placed: &'a [PlacedNode],
    pointer: Pos2,
) -> Option<&'a PlacedNode> {
    placed.iter().rev().find(|p| {
        p.clip.contains(pointer)
            && doc
                .root
                .find(p.id)
                .unwrap()
                .component_type
                .accepts_children()
    })
}

#[allow(clippy::too_many_arguments)]
fn insert_at(
    doc: &mut DesignDocument,
    placed: &[PlacedNode],
    pointer: Pos2,
    scale: f32,
    component_type: &ComponentType,
    selection: &mut Selection,
    history: &mut CommandHistory,
    options: &CanvasOptions,
) {
    let Some(parent) = drop_parent(doc, placed, pointer) else {
        return;
    };
    let Some(def) = all_widget_defs()
        .into_iter()
        .find(|d| &d.component_type == component_type)
    else {
        return;
    };
    let mut node = def.create_node();
    let parent_size = parent.rect.size() / scale;
    let size = Vec2::new(def.default_size.0, def.default_size.1).min(parent_size);
    let position = bounded_position(
        (pointer - parent.rect.min) / scale,
        size,
        parent_size,
        options,
    );
    node.layout.x = position.x;
    node.layout.y = position.y;
    node.layout.width = Dimension::Px(size.x);
    node.layout.height = Dimension::Px(size.y);
    let id = node.id;
    let index = doc.root.find(parent.id).unwrap().children.len();
    history.execute(
        Box::new(AddComponentCommand::new(Some(parent.id), node, index)),
        doc,
    );
    selection.select(id);
}

fn resize_handle(rect: Rect) -> Rect {
    Rect::from_center_size(rect.right_bottom(), Vec2::splat(8.0))
}

fn property_color(node: &ComponentNode, key: &str, default: Color32) -> Color32 {
    if let Some(PropertyValue::Color(color)) = node.properties.get(key) {
        Color32::from_rgba_unmultiplied(
            (color.r * 255.0) as u8,
            (color.g * 255.0) as u8,
            (color.b * 255.0) as u8,
            (color.a * 255.0) as u8,
        )
    } else {
        default
    }
}

fn property_text<'a>(node: &'a ComponentNode, key: &str) -> &'a str {
    match node.properties.get(key) {
        Some(PropertyValue::String(text)) => text,
        _ => "",
    }
}

fn property_number(node: &ComponentNode, key: &str, default: f32) -> f32 {
    match node.properties.get(key) {
        Some(PropertyValue::Number(value)) => *value as f32,
        _ => default,
    }
}

fn property_items(node: &ComponentNode, key: &str) -> Vec<String> {
    match node.properties.get(key) {
        Some(PropertyValue::String(text)) => text.lines().map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

fn draw_widget(painter: &egui::Painter, node: &ComponentNode, rect: Rect, scale: f32) {
    let painter = painter.with_clip_rect(rect);
    let background = property_color(node, "background", Color32::WHITE);
    let foreground = property_color(node, "foreground", Color32::from_gray(40));
    let font_size = match node.properties.get("font_size") {
        Some(PropertyValue::Number(value)) => (*value as f32).clamp(6.0, 96.0),
        _ => 16.0,
    } * scale;
    let font = egui::FontId::proportional(font_size);
    match node.component_type {
        ComponentType::Container => {
            painter.rect_filled(rect, 4.0, background);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(190)),
                StrokeKind::Inside,
            );
        }
        ComponentType::Text => {
            painter.rect_filled(rect, 0.0, background);
            painter.text(
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                property_text(node, "text"),
                font,
                foreground,
            );
        }
        ComponentType::Button => {
            let enabled = node.properties.get("enabled") != Some(&PropertyValue::Boolean(false));
            painter.rect_filled(
                rect,
                6.0,
                if enabled {
                    background
                } else {
                    Color32::from_gray(185)
                },
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                property_text(node, "label"),
                font,
                foreground,
            );
        }
        ComponentType::TextInput => {
            painter.rect_filled(rect, 4.0, background);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(170)),
                StrokeKind::Inside,
            );
            let text = property_text(node, "text");
            let (text, color) = if text.is_empty() {
                (property_text(node, "placeholder"), Color32::from_gray(140))
            } else {
                (text, foreground)
            };
            painter.text(
                rect.left_center() + Vec2::new(10.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                text,
                font,
                color,
            );
        }
        ComponentType::CheckBox | ComponentType::RadioButton => {
            let side = (18.0 * scale).min(rect.height());
            let marker = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - side / 2.0),
                egui::vec2(side, side),
            );
            let checked = node.properties.get("checked") == Some(&PropertyValue::Boolean(true));
            if matches!(node.component_type, ComponentType::CheckBox) {
                painter.rect_filled(marker, 3.0, background);
                painter.rect_stroke(
                    marker,
                    3.0,
                    Stroke::new(1.0, Color32::from_gray(170)),
                    StrokeKind::Inside,
                );
                if checked {
                    painter.add(egui::Shape::line(
                        vec![
                            egui::pos2(
                                marker.left() + side * 0.22,
                                marker.center().y + side * 0.02,
                            ),
                            egui::pos2(marker.center().x, marker.center().y + side * 0.22),
                            egui::pos2(marker.right() - side * 0.18, marker.top() + side * 0.24),
                        ],
                        Stroke::new(2.0 * scale.max(1.0), ACCENT),
                    ));
                }
            } else {
                painter.circle_filled(marker.center(), side / 2.0, background);
                painter.circle_stroke(
                    marker.center(),
                    side / 2.0,
                    Stroke::new(1.0, Color32::from_gray(170)),
                );
                if checked {
                    painter.circle_filled(marker.center(), side * 0.22, ACCENT);
                }
            }
            painter.text(
                egui::pos2(rect.left() + side + 8.0 * scale, rect.center().y),
                egui::Align2::LEFT_CENTER,
                property_text(node, "text"),
                font,
                foreground,
            );
        }
        ComponentType::ComboBox => {
            painter.rect_filled(rect, 4.0, background);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(170)),
                StrokeKind::Inside,
            );
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0)
                .clamp(0.0, items.len().saturating_sub(1) as f32)
                as usize;
            painter.text(
                rect.left_center() + Vec2::new(10.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                items.get(selected).map(String::as_str).unwrap_or(""),
                font,
                foreground,
            );
            let arrow = rect.right() - 14.0 * scale;
            let half = 4.5 * scale;
            painter.add(egui::Shape::closed_line(
                vec![
                    egui::pos2(arrow - half, rect.center().y - half * 0.5),
                    egui::pos2(arrow + half, rect.center().y - half * 0.5),
                    egui::pos2(arrow, rect.center().y + half * 0.6),
                ],
                Stroke::new(1.5, Color32::from_gray(120)),
            ));
        }
        ComponentType::Memo => {
            painter.rect_filled(rect, 4.0, background);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(170)),
                StrokeKind::Inside,
            );
            let galley = painter.layout(
                property_text(node, "text").to_string(),
                font.clone(),
                foreground,
                (rect.size().x - 16.0 * scale).max(0.0),
            );
            painter.galley(
                rect.min + Vec2::new(8.0 * scale, 6.0 * scale),
                galley,
                foreground,
            );
        }
        ComponentType::ListView => {
            painter.rect_filled(rect, 4.0, background);
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(170)),
                StrokeKind::Inside,
            );
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0) as usize;
            let row_height = 22.0 * scale;
            for (index, item) in items.iter().enumerate() {
                let row = Rect::from_min_size(
                    rect.min + Vec2::new(0.0, index as f32 * row_height),
                    Vec2::new(rect.width(), row_height.min(rect.height())),
                );
                if index == selected {
                    painter.rect_filled(row, 0.0, Color32::from_rgb(231, 243, 241));
                }
                painter.text(
                    row.left_center() + Vec2::new(8.0 * scale, 0.0),
                    egui::Align2::LEFT_CENTER,
                    item,
                    font.clone(),
                    foreground,
                );
            }
        }
        ComponentType::GroupBox => {
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(170)),
                StrokeKind::Inside,
            );
            let caption = property_text(node, "caption");
            if !caption.is_empty() {
                let galley = painter.layout_no_wrap(caption.to_string(), font, foreground);
                let padding = 4.0 * scale;
                let patch = Rect::from_min_size(
                    egui::pos2(rect.left() + 10.0 * scale, rect.top()),
                    egui::vec2(
                        galley.size().x + padding * 2.0,
                        galley.size().y + 4.0 * scale,
                    ),
                );
                painter.rect_filled(patch, 0.0, background);
                painter.galley(
                    patch.min + Vec2::new(padding, 2.0 * scale),
                    galley,
                    foreground,
                );
            }
        }
        ComponentType::ProgressBar => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            painter.rect_filled(rect, 4.0, Color32::from_gray(232));
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(190)),
                StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_max(rect.min, rect.min + rect.size() * fraction),
                4.0,
                ACCENT,
            );
        }
        ComponentType::Slider => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            painter.line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(2.0, Color32::from_gray(180)),
            );
            let thumb = Pos2::new(rect.left() + rect.width() * fraction, rect.center().y);
            painter.circle_filled(thumb, 7.0 * scale.max(1.0), Color32::WHITE);
            painter.circle_stroke(
                thumb,
                7.0 * scale.max(1.0),
                Stroke::new(1.5, Color32::from_gray(120)),
            );
        }
        ComponentType::Image => {
            painter.rect_filled(rect, 2.0, Color32::from_gray(240));
            painter.rect_stroke(
                rect,
                2.0,
                Stroke::new(1.0, Color32::from_gray(190)),
                StrokeKind::Inside,
            );
            let width = rect.width() * 0.6;
            let height = rect.height() * 0.5;
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(
                        rect.center().x - width / 2.0,
                        rect.center().y + height / 2.0,
                    ),
                    egui::pos2(
                        rect.center().x - width * 0.1,
                        rect.center().y - height * 0.2,
                    ),
                    egui::pos2(
                        rect.center().x + width * 0.15,
                        rect.center().y + height * 0.1,
                    ),
                    egui::pos2(
                        rect.center().x + width / 2.0,
                        rect.center().y + height / 2.0,
                    ),
                ],
                Stroke::new(1.5, Color32::from_gray(150)),
            ));
            painter.circle_filled(
                egui::pos2(
                    rect.center().x + width * 0.28,
                    rect.center().y - height * 0.3,
                ),
                rect.width() * 0.06,
                Color32::from_gray(150),
            );
        }
        _ => {
            painter.rect_filled(rect, 0.0, Color32::from_gray(220));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Preview não disponível",
                font,
                foreground,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(doc: &DesignDocument) -> Vec<PlacedNode> {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0));
        let mut placed = Vec::new();
        collect_nodes(&doc.root, rect, None, rect, 1.0, None, &mut placed);
        placed
    }

    #[test]
    fn nested_hit_test_uses_absolute_bounds_and_topmost_sibling() {
        let mut doc = DesignDocument::default();
        let mut container = all_widget_defs()[0].create_node();
        container.layout.x = 24.0;
        container.layout.y = 32.0;
        let mut button = all_widget_defs()[2].create_node();
        button.layout.x = 16.0;
        button.layout.y = 24.0;
        let button_id = button.id;
        container.children.push(button);
        doc.root.children.push(container);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(48.0, 64.0)).unwrap().id,
            button_id
        );
        let mut sibling = all_widget_defs()[1].create_node();
        sibling.layout.x = 40.0;
        sibling.layout.y = 56.0;
        let sibling_id = sibling.id;
        doc.root.children.push(sibling);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(48.0, 64.0)).unwrap().id,
            sibling_id
        );
    }

    #[test]
    fn drop_into_container_is_bounded_and_undoable() {
        let mut doc = DesignDocument::default();
        doc.root.children.push(all_widget_defs()[0].create_node());
        let mut history = CommandHistory::new();
        let mut selection = Selection::new();
        let options = CanvasOptions::default();
        insert_at(
            &mut doc,
            &placed(&DesignDocument::default()),
            Pos2::new(-10.0, -10.0),
            1.0,
            &ComponentType::Button,
            &mut selection,
            &mut history,
            &options,
        );
        assert_eq!(history.undo_count(), 0);
        let nodes = placed(&doc);
        insert_at(
            &mut doc,
            &nodes,
            Pos2::new(230.0, 150.0),
            1.0,
            &ComponentType::Button,
            &mut selection,
            &mut history,
            &options,
        );
        let button = &doc.root.children[0].children[0];
        assert_eq!(button.layout.x, 120.0);
        assert_eq!(button.layout.y, 116.0);
        assert_eq!(selection.primary(), Some(button.id));
        assert!(history.undo(&mut doc));
        assert!(doc.root.children[0].children.is_empty());
        assert!(history.redo(&mut doc));
        assert_eq!(doc.root.children[0].children.len(), 1);
    }

    #[test]
    fn snap_respects_options_and_can_be_disabled() {
        let snapped = CanvasOptions::default();
        assert_eq!(snap_to(13.0, &snapped), 16.0);
        let coarse = CanvasOptions {
            snap_px: 24.0,
            ..Default::default()
        };
        assert_eq!(snap_to(35.0, &coarse), 24.0);
        let off = CanvasOptions {
            snap: false,
            ..Default::default()
        };
        assert_eq!(snap_to(13.0, &off), 13.0);
        let position = bounded_position(
            Vec2::new(13.4, 20.2),
            Vec2::new(40.0, 20.0),
            Vec2::new(360.0, 640.0),
            &off,
        );
        assert_eq!(position, Vec2::new(13.4, 20.2));
    }

    #[test]
    fn tab_focusable_mirrors_runtime_interactive_set() {
        for kind in [
            ComponentType::Button,
            ComponentType::CheckBox,
            ComponentType::RadioButton,
            ComponentType::Switch,
            ComponentType::TextInput,
            ComponentType::ComboBox,
            ComponentType::ListView,
            ComponentType::Slider,
        ] {
            assert!(tab_focusable(&kind), "{kind:?} deve receber foco");
        }
        for kind in [
            ComponentType::Text,
            ComponentType::Container,
            ComponentType::Memo,
            ComponentType::Image,
            ComponentType::GroupBox,
            ComponentType::ScrollView,
            ComponentType::ProgressBar,
        ] {
            assert!(!tab_focusable(&kind), "{kind:?} não recebe foco");
        }
    }

    #[test]
    fn invisible_and_clipped_children_do_not_capture_pointer() {
        let mut doc = DesignDocument::default();
        let mut container = all_widget_defs()[0].create_node();
        let mut child = all_widget_defs()[2].create_node();
        child.layout.x = 230.0;
        container.children.push(child);
        doc.root.children.push(container);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(260.0, 20.0)).unwrap().id,
            doc.root.id
        );
        doc.root.children[0].visible = false;
        assert_eq!(placed(&doc).len(), 1);
    }
}
