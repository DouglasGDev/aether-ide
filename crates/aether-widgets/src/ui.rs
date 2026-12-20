use aether_core::{Color, ComponentType, ResolvedStyle};
use egui::{Color32, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(17, 104, 95);
pub const SELECTED: Color32 = Color32::from_rgb(231, 243, 241);
pub const TEXT: Color32 = Color32::from_rgb(32, 42, 50);
pub const MUTED: Color32 = Color32::from_rgb(84, 99, 113);
pub const BORDER: Color32 = Color32::from_rgb(216, 223, 229);
pub const CANVAS: Color32 = Color32::from_rgb(237, 241, 244);
pub const SURFACE: Color32 = Color32::WHITE;

pub fn configure(ctx: &egui::Context) {
    let mut style = egui::Style {
        text_styles: [
            (egui::TextStyle::Heading, egui::FontId::proportional(18.0)),
            (egui::TextStyle::Body, egui::FontId::proportional(13.0)),
            (egui::TextStyle::Button, egui::FontId::proportional(13.0)),
            (egui::TextStyle::Small, egui::FontId::proportional(11.0)),
            (egui::TextStyle::Monospace, egui::FontId::monospace(12.0)),
        ]
        .into(),
        visuals: egui::Visuals::light(),
        ..Default::default()
    };
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.interact_size = Vec2::new(32.0, 28.0);
    style.spacing.indent = 16.0;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.panel_fill = SURFACE;
    style.visuals.window_fill = SURFACE;
    style.visuals.extreme_bg_color = Color32::from_rgb(247, 249, 250);
    style.visuals.faint_bg_color = Color32::from_rgb(245, 247, 248);
    style.visuals.selection.bg_fill = SELECTED;
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(247, 249, 250);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(247, 249, 250);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.bg_fill = SELECTED;
    style.visuals.widgets.hovered.weak_bg_fill = SELECTED;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.active.bg_fill = SELECTED;
    style.visuals.widgets.active.weak_bg_fill = SELECTED;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.noninteractive,
    ] {
        widget.corner_radius = egui::CornerRadius::same(5);
    }
    style.visuals.window_corner_radius = egui::CornerRadius::same(8);
    ctx.set_style(style);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Container,
    Text,
    Button,
    Input,
    New,
    Open,
    Save,
    Undo,
    Redo,
    Pointer,
    Code,
}

pub fn component_icon(kind: &ComponentType) -> Icon {
    match kind {
        ComponentType::Text => Icon::Text,
        ComponentType::Button => Icon::Button,
        ComponentType::TextInput => Icon::Input,
        _ => Icon::Container,
    }
}

pub fn component_name(kind: &ComponentType) -> &str {
    match kind {
        ComponentType::Container => "Container",
        ComponentType::Text => "Texto",
        ComponentType::Button => "Botão",
        ComponentType::TextInput => "Campo de texto",
        ComponentType::CheckBox => "Caixa de seleção",
        ComponentType::RadioButton => "Botão de opção",
        ComponentType::ComboBox => "Caixa de combinação",
        ComponentType::Memo => "Memo",
        ComponentType::GroupBox => "Caixa de grupo",
        ComponentType::Image => "Imagem",
        ComponentType::ScrollView => "Rolagem",
        ComponentType::ListView => "Lista",
        ComponentType::Switch => "Interruptor",
        ComponentType::Slider => "Controle deslizante",
        ComponentType::ProgressBar => "Barra de progresso",
        ComponentType::Custom(_) => "Componente",
    }
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let point = |x: f32, y: f32| rect.min + Vec2::new(x, y) * rect.size();
    let line = |a, b| painter.line_segment([a, b], Stroke::new(1.5, color));
    let outline = |min, max, radius| {
        painter.rect_stroke(
            Rect::from_min_max(min, max),
            radius,
            Stroke::new(1.5, color),
            StrokeKind::Inside,
        )
    };
    match icon {
        Icon::Container => {
            outline(point(0.1, 0.1), point(0.9, 0.9), 2.0);
            line(point(0.1, 0.36), point(0.9, 0.36));
            line(point(0.4, 0.36), point(0.4, 0.9));
        }
        Icon::Text => {
            line(point(0.15, 0.2), point(0.85, 0.2));
            line(point(0.5, 0.2), point(0.5, 0.85));
            line(point(0.32, 0.85), point(0.68, 0.85));
        }
        Icon::Button => {
            outline(point(0.05, 0.24), point(0.95, 0.76), 3.0);
            line(point(0.32, 0.5), point(0.68, 0.5));
        }
        Icon::Input => {
            outline(point(0.05, 0.24), point(0.95, 0.76), 2.0);
            line(point(0.3, 0.37), point(0.3, 0.63));
            line(point(0.45, 0.5), point(0.72, 0.5));
        }
        Icon::New => {
            outline(point(0.18, 0.08), point(0.82, 0.92), 2.0);
            line(point(0.34, 0.5), point(0.66, 0.5));
            line(point(0.5, 0.34), point(0.5, 0.66));
        }
        Icon::Open => {
            painter.add(egui::Shape::line(
                vec![
                    point(0.1, 0.8),
                    point(0.1, 0.22),
                    point(0.42, 0.22),
                    point(0.52, 0.34),
                    point(0.88, 0.34),
                ],
                Stroke::new(1.5, color),
            ));
            painter.add(egui::Shape::closed_line(
                vec![
                    point(0.1, 0.8),
                    point(0.26, 0.46),
                    point(0.95, 0.46),
                    point(0.78, 0.8),
                ],
                Stroke::new(1.5, color),
            ));
        }
        Icon::Save => {
            outline(point(0.1, 0.1), point(0.9, 0.9), 2.0);
            outline(point(0.3, 0.1), point(0.7, 0.4), 0.0);
            outline(point(0.28, 0.6), point(0.72, 0.9), 0.0);
        }
        Icon::Undo | Icon::Redo => {
            let p = |x, y| {
                point(
                    if matches!(icon, Icon::Redo) {
                        1.0 - x
                    } else {
                        x
                    },
                    y,
                )
            };
            painter.add(egui::Shape::line(
                vec![p(0.16, 0.38), p(0.6, 0.38), p(0.82, 0.55), p(0.82, 0.78)],
                Stroke::new(1.5, color),
            ));
            line(p(0.16, 0.38), p(0.38, 0.16));
            line(p(0.16, 0.38), p(0.38, 0.6));
        }
        Icon::Pointer => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(0.2, 0.08),
                    point(0.82, 0.6),
                    point(0.52, 0.62),
                    point(0.36, 0.9),
                ],
                Stroke::new(1.5, color),
            ));
        }
        Icon::Code => {
            line(point(0.34, 0.2), point(0.1, 0.5));
            line(point(0.1, 0.5), point(0.34, 0.8));
            line(point(0.66, 0.2), point(0.9, 0.5));
            line(point(0.9, 0.5), point(0.66, 0.8));
        }
    }
}

pub fn action(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, primary: bool) -> Response {
    let width = if label.is_empty() {
        32.0
    } else {
        ui.painter()
            .layout_no_wrap(label.into(), egui::FontId::proportional(13.0), TEXT)
            .size()
            .x
            + 44.0
    };
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
        });
        let color = if primary {
            Color32::WHITE
        } else if ui.is_enabled() {
            TEXT
        } else {
            MUTED
        };
        let fill = if primary {
            ACCENT
        } else if response.hovered() || response.has_focus() {
            SELECTED
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 5.0, fill);
        if response.has_focus() {
            ui.painter()
                .rect_stroke(rect, 5.0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
        }
        paint_icon(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(rect.left() + 16.0, rect.center().y),
                Vec2::splat(16.0),
            ),
            icon,
            color,
        );
        if !label.is_empty() {
            ui.painter().text(
                Pos2::new(rect.left() + 30.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.0),
                color,
            );
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(title).size(11.0).strong().color(MUTED));
    ui.add_space(2.0);
}

/// Cor do estilo com a opacidade do próprio estilo já aplicada.
pub fn style_color(color: &Color, opacity: f32) -> Color32 {
    let channel = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a * opacity.clamp(0.0, 1.0)),
    )
}

/// Retângulo com a roupa do estilo: sombra, fundo, raio e borda — as mesmas
/// regras do canvas do runtime, para nenhuma amostra mentir.
pub fn paint_style_rect(painter: &egui::Painter, rect: Rect, style: &ResolvedStyle) {
    let radius = style
        .radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    if style.shadow.blur > 0.0 && style.shadow.color.a > 0.01 {
        painter.add(
            egui::epaint::Shadow {
                offset: [
                    style.shadow.offset_x.round().clamp(-127.0, 127.0) as i8,
                    style.shadow.offset_y.round().clamp(-127.0, 127.0) as i8,
                ],
                blur: style.shadow.blur.round().clamp(0.0, 255.0) as u8,
                spread: 0,
                color: style_color(&style.shadow.color, style.opacity),
            }
            .as_shape(rect, radius),
        );
    }
    painter.rect_filled(rect, radius, style_color(&style.background, style.opacity));
    if style.border_width > 0.1 {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(
                style.border_width,
                style_color(&style.border_color, style.opacity),
            ),
            StrokeKind::Inside,
        );
    }
}

/// Amostra de um estilo resolvido: caixa pintada com a classe + o texto dentro.
pub fn draw_style_swatch(ui: &mut Ui, style: &ResolvedStyle, text: &str) {
    let width = ui.available_width().min(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, CANVAS);
    painter.rect_stroke(rect, 5.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let box_rect = Rect::from_min_size(
        rect.min + Vec2::new(5.0, 5.0),
        Vec2::new(64.0, (rect.height() - 10.0).max(12.0)),
    );
    paint_style_rect(painter, box_rect, style);
    let pad = style.padding.left.max(4.0);
    painter.text(
        box_rect.left_center() + Vec2::new(pad, 0.0),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional((style.font_size * 0.7).clamp(9.0, 22.0)),
        style_color(&style.foreground, style.opacity),
    );
    let weight = if style.font_weight.value() >= 600 {
        "negrito"
    } else {
        "peso normal"
    };
    painter.text(
        rect.right_center() + Vec2::new(-6.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        format!("{:.0} px · {}", style.font_size, weight),
        egui::FontId::proportional(11.0),
        MUTED,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amostra_aplica_a_opacidade_do_estilo() {
        let style = ResolvedStyle {
            opacity: 0.5,
            background: Color::rgb(1.0, 0.0, 0.0),
            ..Default::default()
        };
        assert_eq!(
            style_color(&style.background, style.opacity),
            Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
        assert_eq!(
            style_color(&Color::rgb(0.0, 0.0, 0.0), 1.0),
            Color32::from_rgb(0, 0, 0)
        );
    }

    #[test]
    fn workspace_text_and_focus_have_readable_contrast() {
        fn luminance(color: Color32) -> f32 {
            let linear = |value: u8| {
                let value = value as f32 / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        }
        for foreground in [TEXT, MUTED, ACCENT] {
            assert!((luminance(SURFACE) + 0.05) / (luminance(foreground) + 0.05) >= 4.5);
        }
        assert!((luminance(SELECTED) + 0.05) / (luminance(ACCENT) + 0.05) >= 4.5);
    }
}
