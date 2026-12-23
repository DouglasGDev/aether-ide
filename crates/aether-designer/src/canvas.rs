use aether_core::{
    AddComponentCommand, CommandHistory, ComponentId, ComponentNode, ComponentType, DesignDocument,
    Dimension, PropertyValue, ResolvedStyle, StyleResolver, UpdateComponentCommand,
};
use aether_widgets::{
    all_widget_defs,
    ui::{ACCENT, BORDER, MUTED, TEXT},
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::selection::Selection;

/// Mesmas opacidades do `scene` do runtime: traços secundários/placeholder e a
/// linha selecionada da lista. Iguais nos dois lados é o que faz a prancheta
/// parecer o app executado.
const FAINT: f32 = 0.5;
const TINT: f32 = 0.24;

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
        let resolver = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
        let paper = canvas_color(&resolver.resolve_node(&doc.root).state.base.background, 1.0);
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(18),
            }
            .as_shape(form, 2.0),
        );
        painter.rect_filled(form, 2.0, paper);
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
            let disabled = node.properties.get("enabled") == Some(&PropertyValue::Boolean(false));
            let resolution = resolver.resolve_node(node);
            let state = &resolution.state;
            draw_widget(
                &painter.with_clip_rect(item.clip),
                node,
                item.rect,
                self.zoom,
                if disabled {
                    &state.disabled
                } else {
                    &state.base
                },
            );
        }
        // Container com flex ligado: o badge avisa que os filhos dele não ficam mais na
        // posição desenhada — quem posiciona é o layout, no app em execução.
        for item in placed.iter() {
            let Some(node) = doc.root.find(item.id) else {
                continue;
            };
            if !node.layout.flex {
                continue;
            }
            let galley = painter.layout_no_wrap(
                "flex".into(),
                egui::FontId::monospace(10.0),
                Color32::WHITE,
            );
            let caixa = galley.size() + Vec2::new(12.0, 8.0);
            let caixa = Rect::from_min_size(item.rect.max - caixa, caixa);
            painter.rect_filled(caixa, 3.0, ACCENT);
            painter.galley(caixa.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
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

fn property_text<'a>(node: &'a ComponentNode, key: &str) -> &'a str {
    match node.properties.get(key) {
        Some(PropertyValue::String(text)) => text,
        _ => "",
    }
}

/// A legenda do jeito que o codegen e o runtime a leem: `text` abre e `label` cobre.
/// Ler uma chave só deixa componente mudo na prancheta enquanto o app gerado mostra o
/// texto — foi o `label` do CheckBox do `examples/tela_demo.aether`.
fn legenda(node: &ComponentNode) -> String {
    let label = property_text(node, "label");
    if label.is_empty() {
        property_text(node, "text").to_string()
    } else {
        label.to_string()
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

/// Aparência de um componente já resolvida pela cascata e trazida para a
/// escala do canvas. É o mesmo `ResolvedStyle` que o runtime desenha, então a
/// prancheta e o app executado batem.
struct Look {
    rect: Rect,
    content: Rect,
    radius: f32,
    fill: Color32,
    ink: Color32,
    accent: Color32,
    border: Stroke,
    font: egui::FontId,
    bold: bool,
    shadow: Option<egui::epaint::Shadow>,
}

fn canvas_color(color: &aether_core::Color, opacity: f32) -> Color32 {
    let channel = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a * opacity.clamp(0.0, 1.0)),
    )
}

fn i8_offset(value: f32) -> i8 {
    value.round().clamp(-127.0, 127.0) as i8
}

impl Look {
    fn new(style: &ResolvedStyle, rect: Rect, scale: f32) -> Self {
        let pad = &style.padding;
        let left = rect.left() + pad.left * scale;
        let top = rect.top() + pad.top * scale;
        let content = Rect::from_min_max(
            egui::pos2(left, top),
            egui::pos2(
                (rect.right() - pad.right * scale).max(left),
                (rect.bottom() - pad.bottom * scale).max(top),
            ),
        );
        let opacity = style.opacity.clamp(0.0, 1.0);
        let blur = style.shadow.blur * scale;
        let shadow = if style.shadow.color.a > 0.001 && (blur > 0.5 || style.shadow.offset_y != 0.0)
        {
            Some(egui::epaint::Shadow {
                offset: [
                    i8_offset(style.shadow.offset_x * scale),
                    i8_offset(style.shadow.offset_y * scale),
                ],
                blur: blur.round().clamp(0.0, 255.0) as u8,
                spread: 0,
                color: canvas_color(&style.shadow.color, opacity),
            })
        } else {
            None
        };
        let border = Stroke::new(
            style.border_width * scale,
            canvas_color(&style.border_color, opacity),
        );
        Self {
            rect,
            content,
            radius: (style.radius * scale).max(0.0),
            fill: canvas_color(&style.background, opacity),
            ink: canvas_color(&style.foreground, opacity),
            accent: canvas_color(&style.accent, opacity),
            border,
            font: egui::FontId::proportional((style.font_size * scale).clamp(5.0, 160.0)),
            bold: style.font_weight.value() >= 600,
            shadow,
        }
    }

    /// Fundo, raio, borda e sombra — na ordem em que o runtime empilha.
    fn paint(&self, painter: &egui::Painter) {
        self.paint_rect(painter, self.rect);
    }

    fn paint_rect(&self, painter: &egui::Painter, rect: Rect) {
        if let Some(shadow) = self.shadow {
            painter.add(shadow.as_shape(rect, self.radius));
        }
        painter.rect_filled(rect, self.radius, self.fill);
        if self.border.width > 0.1 {
            painter.rect_stroke(rect, self.radius, self.border, StrokeKind::Inside);
        }
    }

    /// Círculo com a mesma roupa do retângulo — RadioButton e polegar do Slider.
    fn circle(&self, painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32) {
        painter.circle_filled(center, radius, fill);
        if self.border.width > 0.1 {
            painter.circle_stroke(center, radius, self.border);
        }
    }

    fn text(&self, painter: &egui::Painter, pos: Pos2, align: egui::Align2, text: &str) {
        self.text_with(painter, pos, align, text, self.ink);
    }

    fn text_with(
        &self,
        painter: &egui::Painter,
        pos: Pos2,
        align: egui::Align2,
        text: &str,
        color: Color32,
    ) {
        painter.text(pos, align, text, self.font.clone(), color);
        if self.bold {
            // egui não tem negrito na fonte padrão: o deslocamento sub-pixel
            // engrossa o traço, como o `Weight` faz no runtime.
            painter.text(
                pos + Vec2::new(0.35, 0.35),
                align,
                text,
                self.font.clone(),
                color,
            );
        }
    }
}

fn draw_widget(
    painter: &egui::Painter,
    node: &ComponentNode,
    rect: Rect,
    scale: f32,
    resolved: &ResolvedStyle,
) {
    let painter = painter.with_clip_rect(rect.expand(64.0));
    let look = Look::new(resolved, rect, scale);
    let content = look.content;
    match node.component_type {
        ComponentType::Container => look.paint(&painter),
        ComponentType::Text => {
            look.paint(&painter);
            look.text(
                &painter,
                content.left_center(),
                egui::Align2::LEFT_CENTER,
                &legenda(node),
            );
        }
        ComponentType::Button => {
            look.paint(&painter);
            look.text(
                &painter,
                content.center(),
                egui::Align2::CENTER_CENTER,
                &legenda(node),
            );
        }
        ComponentType::TextInput => {
            look.paint(&painter);
            let text = legenda(node);
            if text.is_empty() {
                look.text_with(
                    &painter,
                    content.left_center(),
                    egui::Align2::LEFT_CENTER,
                    property_text(node, "placeholder"),
                    look.ink.linear_multiply(FAINT),
                );
            } else {
                look.text(
                    &painter,
                    content.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &text,
                );
            }
        }
        ComponentType::CheckBox | ComponentType::RadioButton => {
            let side = rect.height().clamp(10.0 * scale, 18.0 * scale);
            let marker = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - side / 2.0),
                egui::vec2(side, side),
            );
            let checked = node.properties.get("checked") == Some(&PropertyValue::Boolean(true));
            if matches!(node.component_type, ComponentType::CheckBox) {
                look.paint_rect(&painter, marker);
                if checked {
                    let inset = (side * 0.28).max(2.0);
                    painter.rect_filled(marker.shrink(inset), (inset * 0.5).min(3.0), look.accent);
                }
            } else {
                look.circle(&painter, marker.center(), side / 2.0, look.fill);
                if checked {
                    painter.circle_filled(marker.center(), side * 0.22, look.accent);
                }
            }
            look.text(
                &painter,
                egui::pos2(
                    rect.left() + side + (resolved.padding.left + 8.0) * scale,
                    rect.center().y,
                ),
                egui::Align2::LEFT_CENTER,
                &legenda(node),
            );
        }
        ComponentType::ComboBox => {
            look.paint(&painter);
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0)
                .clamp(0.0, items.len().saturating_sub(1) as f32)
                as usize;
            look.text(
                &painter,
                content.left_center(),
                egui::Align2::LEFT_CENTER,
                items.get(selected).map(String::as_str).unwrap_or(""),
            );
            let arrow = rect.right() - 14.0 * scale;
            let half = 4.5 * scale;
            painter.add(egui::Shape::closed_line(
                vec![
                    egui::pos2(arrow - half, rect.center().y - half * 0.5),
                    egui::pos2(arrow + half, rect.center().y - half * 0.5),
                    egui::pos2(arrow, rect.center().y + half * 0.6),
                ],
                Stroke::new(1.5, look.ink.linear_multiply(FAINT)),
            ));
        }
        ComponentType::Memo => {
            look.paint(&painter);
            let galley = painter.layout(
                legenda(node),
                look.font.clone(),
                look.ink,
                content.width().max(0.0),
            );
            painter.galley(content.min, galley, Color32::WHITE);
        }
        ComponentType::ListView => {
            look.paint(&painter);
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0) as usize;
            let row_height = 22.0 * scale;
            for (index, item) in items.iter().enumerate() {
                let row = Rect::from_min_size(
                    egui::pos2(content.left(), content.top() + index as f32 * row_height),
                    Vec2::new(content.width(), row_height.min(content.height())),
                );
                if row.top() >= content.bottom() {
                    break;
                }
                if index == selected {
                    painter.rect_filled(row, 0.0, look.accent.linear_multiply(TINT));
                }
                look.text(
                    &painter,
                    row.left_center() + Vec2::new(4.0 * scale, 0.0),
                    egui::Align2::LEFT_CENTER,
                    item,
                );
            }
        }
        ComponentType::GroupBox => {
            look.paint(&painter);
            let caption = property_text(node, "caption");
            if !caption.is_empty() {
                let galley =
                    painter.layout_no_wrap(caption.to_string(), look.font.clone(), look.ink);
                let padding = 4.0 * scale;
                let patch = Rect::from_min_size(
                    egui::pos2(
                        rect.left() + (resolved.padding.left + 6.0) * scale,
                        rect.top(),
                    ),
                    egui::vec2(
                        galley.size().x + padding * 2.0,
                        galley.size().y + 4.0 * scale,
                    ),
                );
                painter.rect_filled(patch, 0.0, look.fill);
                painter.galley(
                    patch.min + Vec2::new(padding, 2.0 * scale),
                    galley,
                    Color32::WHITE,
                );
            }
        }
        ComponentType::ProgressBar => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            look.paint(&painter);
            painter.rect_filled(
                Rect::from_min_max(rect.min, rect.min + rect.size() * fraction),
                look.radius,
                look.accent,
            );
        }
        ComponentType::Slider => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            let track = (4.0 * scale).max(2.0);
            let rail = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - track / 2.0),
                Vec2::new(rect.width(), track),
            );
            painter.rect_filled(rail, track / 2.0, look.border.color);
            painter.rect_filled(
                Rect::from_min_max(
                    rail.min,
                    Pos2::new(rail.left() + rail.width() * fraction, rail.bottom()),
                ),
                track / 2.0,
                look.accent,
            );
            let thumb = Pos2::new(rect.left() + rect.width() * fraction, rect.center().y);
            look.circle(&painter, thumb, (7.0 * scale).max(5.0), look.fill);
        }
        ComponentType::Image => {
            look.paint(&painter);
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
                Stroke::new(1.5, look.ink.linear_multiply(FAINT)),
            ));
            painter.circle_filled(
                egui::pos2(
                    rect.center().x + width * 0.28,
                    rect.center().y - height * 0.3,
                ),
                rect.width() * 0.06,
                look.ink.linear_multiply(FAINT),
            );
        }
        _ => {
            look.paint(&painter);
            look.text(
                &painter,
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Preview não disponível",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{Color, Edges, FontWeight, Shadow};

    #[test]
    fn look_do_canvas_segue_o_estilo_resolvido() {
        let style = ResolvedStyle {
            radius: 12.0,
            padding: Edges::all(8.0),
            background: Color::rgb(1.0, 0.0, 0.0),
            opacity: 0.5,
            font_weight: FontWeight::Bold,
            ..Default::default()
        };
        let look = Look::new(
            &style,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 100.0)),
            0.5,
        );
        assert_eq!(look.radius, 6.0);
        assert_eq!(look.content.min, egui::pos2(4.0, 4.0));
        assert_eq!(look.content.max, egui::pos2(196.0, 96.0));
        assert_eq!(look.fill, Color32::from_rgba_unmultiplied(255, 0, 0, 128));
        assert_eq!(look.font.size, 8.0);
        assert!(look.bold);
    }

    #[test]
    fn sombra_do_preview_so_com_estilo_sombreado() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
        assert!(
            Look::new(&ResolvedStyle::default(), rect, 1.0)
                .shadow
                .is_none()
        );
        let style = ResolvedStyle {
            shadow: Shadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 12.0,
                color: Color::rgba(0.0, 0.0, 0.0, 0.25),
            },
            ..Default::default()
        };
        let shadow = Look::new(&style, rect, 1.0).shadow.expect("sombra");
        assert_eq!(shadow.offset, [0, 4]);
        assert_eq!(shadow.blur, 12);
    }

    #[test]
    fn padding_grande_nao_inverte_o_retangulo_de_conteudo() {
        let style = ResolvedStyle {
            padding: Edges::all(60.0),
            ..Default::default()
        };
        let look = Look::new(
            &style,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(40.0, 30.0)),
            1.0,
        );
        assert!(look.content.min.x <= look.content.max.x);
        assert!(look.content.min.y <= look.content.max.y);
    }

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

    /// O que foi pintado como letra, num stringão só para procurar frase.
    fn letra_pintada(forma: &egui::Shape, fora: &mut String) {
        match forma {
            egui::Shape::Text(t) => {
                fora.push_str(t.galley.text());
                fora.push('\n');
            }
            egui::Shape::Vec(lista) => {
                for s in lista {
                    letra_pintada(s, fora);
                }
            }
            _ => {}
        }
    }

    struct Previa<'a> {
        node: &'a ComponentNode,
    }

    impl egui::Widget for Previa<'_> {
        fn ui(self, ui: &mut Ui) -> egui::Response {
            let (caixa, resposta) = ui.allocate_exact_size(Vec2::new(200.0, 28.0), Sense::hover());
            draw_widget(
                ui.painter(),
                self.node,
                caixa,
                1.0,
                &ResolvedStyle::default(),
            );
            resposta
        }
    }

    #[test]
    fn a_prancheta_pinta_a_legenda_de_qualquer_das_duas_chaves() {
        // O codegen e o runtime leem `text` e `label` (label vence); a prévia lia uma
        // chave por tipo, então o CheckBox de `label` do exemplo saía mudo na prancheta
        // enquanto o app gerado mostrava a frase.
        let caixa = ComponentNode::new(ComponentType::CheckBox)
            .with_name("Aceito")
            .with_property("label", PropertyValue::String("Aceito os termos".into()));
        let botao = ComponentNode::new(ComponentType::Button)
            .with_name("Entrar")
            .with_property("text", PropertyValue::String("Entrar já".into()));
        let radio = ComponentNode::new(ComponentType::RadioButton)
            .with_name("Pagamento")
            .with_property("text", PropertyValue::String("Cartão".into()))
            .with_property("label", PropertyValue::String("Pix".into()));
        let rotulo = ComponentNode::new(ComponentType::Text)
            .with_name("Titulo")
            .with_property("label", PropertyValue::String("Bem-vindo".into()));
        let campo = ComponentNode::new(ComponentType::TextInput)
            .with_name("Nome")
            .with_property("label", PropertyValue::String("Maria".into()))
            .with_property("placeholder", PropertyValue::String("digite".into()));
        let ctx = egui::Context::default();
        let mut pintado = String::new();
        for _ in 0..3 {
            // O primeiro quadro de um Context novo não pinta letra nenhuma: as fontes
            // ainda não estão montadas.
            let saida = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("previa_legenda")).show(ctx, |ui| {
                    ui.add(Previa { node: &caixa });
                    ui.add(Previa { node: &botao });
                    ui.add(Previa { node: &radio });
                    ui.add(Previa { node: &rotulo });
                    ui.add(Previa { node: &campo });
                });
            });
            pintado.clear();
            for forma in &saida.shapes {
                letra_pintada(&forma.shape, &mut pintado);
            }
        }
        assert!(
            pintado.contains("Aceito os termos"),
            "a prancheta não pintou o `label` do CheckBox: {pintado:?}"
        );
        assert!(
            pintado.contains("Entrar já"),
            "a prancheta não pintou o `text` do Button: {pintado:?}"
        );
        assert!(
            pintado.contains("Pix") && !pintado.contains("Cartão"),
            "`label` não cobriu o `text` na prévia, ao contrário do app: {pintado:?}"
        );
        assert!(
            pintado.contains("Bem-vindo"),
            "a prancheta não pintou o `label` do Texto: {pintado:?}"
        );
        assert!(
            pintado.contains("Maria") && !pintado.contains("digite"),
            "o campo tinha `label` e a prévia mostrou o placeholder no lugar: {pintado:?}"
        );
    }
}
