//! Cena da tela: converte componentes + estado + interação em quads e textos
//! que o renderer wgpu desenha. Coordenadas lógicas; o renderer escala.
//!
//! Tudo que era cor fixa aqui hoje vem do [`ResolvedStyle`] do widget — o mesmo
//! objeto que o preview do IDE resolve — então raio, borda, padding, sombra,
//! opacidade, peso da fonte e os estados de hover/foco/desabilitado funcionam
//! tanto no app gerado quanto na prancheta.

use aether_core::{Color, Edges, ResolvedStyle};

use crate::{
    app::App,
    interact::Interaction,
    layout::RectF,
    widget::{Widget, WidgetKind},
};

/// Cor da janela quando a própria tela não define um fundo.
pub const CANVAS: [f32; 4] = [0.929, 0.945, 0.957, 1.0];
pub const BORDER: [f32; 4] = [0.847, 0.875, 0.9, 1.0];
pub const TEXT: [f32; 4] = [0.125, 0.165, 0.196, 1.0];
pub const MUTED: [f32; 4] = [0.329, 0.388, 0.443, 1.0];
pub const ACCENT: [f32; 4] = [0.067, 0.408, 0.373, 1.0];
pub const SURFACE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
pub const SELECTED: [f32; 4] = [0.906, 0.953, 0.945, 1.0];
pub const TRANSPARENT: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

/// Alpha do texto de placeholder e dos traços "secundários" de um controle.
const FAINT: f32 = 0.5;
/// Alpha da faixa de seleção de texto e das linhas de separação de linhas.
const TINT: f32 = 0.24;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rect,
    Circle,
    TriangleDown,
    TriangleUp,
}

#[derive(Debug, Clone, Copy)]
pub struct Quad {
    pub rect: RectF,
    pub fill: [f32; 4],
    pub radius: f32,
    pub border_width: f32,
    pub border: [f32; 4],
    pub shape: Shape,
    /// Sombra `(dx, dy, blur, alpha)` em pixels lógicos; `alpha == 0` desliga.
    pub shadow: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct TextSpec {
    pub key: String,
    pub rect: RectF,
    pub text: String,
    pub size: f32,
    /// Peso da fonte em unidades CSS (400 normal, 500 médio, 700 negrito).
    pub weight: u16,
    pub color: [f32; 4],
    /// Cor de destaque do widget, para o cursor de edição.
    pub accent: [f32; 4],
    /// Faixa desenhada atrás da seleção de texto.
    pub highlight: [f32; 4],
    pub center: bool,
    pub wrap: bool,
    pub caret: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub quads: Vec<Quad>,
    pub texts: Vec<TextSpec>,
    /// Região de recorte (ScrollView) correspondente a cada quad/texto;
    /// `None` significa tela inteira.
    pub quad_clips: Vec<Option<RectF>>,
    pub text_clips: Vec<Option<RectF>>,
}

pub fn rgba(color: Color) -> [f32; 4] {
    [
        color.r.clamp(0.0, 1.0),
        color.g.clamp(0.0, 1.0),
        color.b.clamp(0.0, 1.0),
        color.a,
    ]
}

/// Cor de um canal do estilo já afetada pela opacidade do widget.
fn ink(color: Color, opacity: f32) -> [f32; 4] {
    let mut out = rgba(color);
    out[3] *= opacity.clamp(0.0, 1.0);
    out
}

/// Reduz o alpha de uma cor já convertida.
fn faint(color: [f32; 4], alpha: f32) -> [f32; 4] {
    [color[0], color[1], color[2], color[3] * alpha]
}

fn shadow_of(style: &ResolvedStyle) -> [f32; 4] {
    let shadow = style.shadow;
    [
        shadow.offset_x,
        shadow.offset_y,
        shadow.blur,
        (shadow.color.a * style.opacity).clamp(0.0, 1.0),
    ]
}

/// Quad "nu": sem raio, borda nem sombra — marcas, trilhos e realces.
fn quad(rect: RectF, fill: [f32; 4]) -> Quad {
    Quad {
        rect,
        fill,
        radius: 0.0,
        border_width: 0.0,
        border: TRANSPARENT,
        shape: Shape::Rect,
        shadow: TRANSPARENT,
    }
}

/// A caixa do componente: fundo, raio, borda e sombra vindos do estilo.
fn frame(rect: RectF, style: &ResolvedStyle) -> Quad {
    Quad {
        rect,
        fill: ink(style.background, style.opacity),
        radius: style.radius,
        border_width: style.border_width,
        border: ink(style.border_color, style.opacity),
        shape: Shape::Rect,
        shadow: shadow_of(style),
    }
}

/// Quad circular com a mesma paleta do estilo.
fn circle(rect: RectF, style: &ResolvedStyle, fill: [f32; 4]) -> Quad {
    Quad {
        rect,
        fill,
        radius: rect.width.min(rect.height) / 2.0,
        border_width: style.border_width,
        border: ink(style.border_color, style.opacity),
        shape: Shape::Circle,
        shadow: shadow_of(style),
    }
}

/// Área de conteúdo: o retângulo menos o padding do estilo.
fn content(rect: RectF, padding: &Edges) -> RectF {
    RectF::new(
        rect.x + padding.left,
        rect.y + padding.top,
        (rect.width - padding.left - padding.right).max(1.0),
        (rect.height - padding.top - padding.bottom).max(1.0),
    )
}

#[allow(clippy::too_many_arguments)]
fn text_of(
    widget: &Widget,
    suffix: &str,
    rect: RectF,
    value: String,
    style: &ResolvedStyle,
    color: [f32; 4],
    center: bool,
    wrap: bool,
    caret: Option<usize>,
) -> TextSpec {
    TextSpec {
        key: format!("{}:{}", widget.name, suffix),
        rect,
        text: value,
        size: style.font_size,
        weight: style.font_weight.value(),
        color,
        accent: ink(style.accent, 1.0),
        highlight: faint(ink(style.accent, 1.0), TINT),
        center,
        wrap,
        caret,
    }
}

fn build_scene(
    scene: &mut Scene,
    widget: &Widget,
    index: usize,
    rect: RectF,
    app: &App,
    inter: &Interaction,
) {
    let state = app.state.get(&widget.name);
    let enabled = widget.props.enabled;
    let hovered = inter.hovered == Some(index);
    let pressed = inter.pressed == Some(index);
    let focused = inter.focused == Some(index);
    let style = widget.style_for(!enabled, pressed, hovered, focused);
    let pad = &style.padding;
    let label_text = state.map_or(widget.props.text.clone(), |s| s.text.clone());
    let checked = state.map_or(widget.props.checked, |s| s.checked);
    let foreground = ink(style.foreground, style.opacity);
    let accent = ink(style.accent, style.opacity);
    match widget.kind {
        WidgetKind::Container | WidgetKind::ScrollView => {
            scene.quads.push(frame(rect, style));
        }
        WidgetKind::GroupBox => {
            scene.quads.push(frame(rect, style));
            if !widget.props.caption.is_empty() {
                let inner = content(rect, pad);
                scene.texts.push(text_of(
                    widget,
                    "caption",
                    RectF::new(
                        inner.x + 4.0,
                        rect.y,
                        (inner.width - 8.0).max(1.0),
                        (pad.top * 2.0).max(18.0),
                    ),
                    widget.props.caption.clone(),
                    style,
                    foreground,
                    false,
                    false,
                    None,
                ));
            }
        }
        WidgetKind::Text => {
            scene.texts.push(text_of(
                widget,
                "label",
                content(rect, pad),
                label_text,
                style,
                foreground,
                false,
                false,
                None,
            ));
        }
        WidgetKind::Memo => {
            scene.quads.push(frame(rect, style));
            scene.texts.push(text_of(
                widget,
                "memo",
                content(rect, pad),
                label_text,
                style,
                foreground,
                false,
                true,
                None,
            ));
        }
        WidgetKind::Button => {
            scene.quads.push(frame(rect, style));
            scene.texts.push(text_of(
                widget,
                "label",
                content(rect, pad),
                widget.props.text.clone(),
                style,
                foreground,
                true,
                false,
                None,
            ));
        }
        WidgetKind::TextInput => {
            scene.quads.push(frame(rect, style));
            let placeholder = label_text.is_empty();
            scene.texts.push(text_of(
                widget,
                "edit",
                content(rect, pad),
                if placeholder {
                    widget.props.placeholder.clone()
                } else {
                    label_text
                },
                style,
                if placeholder {
                    faint(foreground, FAINT)
                } else {
                    foreground
                },
                false,
                false,
                focused.then_some(inter.caret),
            ));
        }
        WidgetKind::CheckBox => {
            let side = rect.height.clamp(10.0, 18.0);
            let box_rect = RectF::new(rect.x, rect.y + (rect.height - side) / 2.0, side, side);
            scene.quads.push(frame(box_rect, style));
            if checked {
                let inset = (side * 0.28).max(2.0);
                scene.quads.push(Quad {
                    radius: inset.min(3.0),
                    ..quad(
                        RectF::new(
                            box_rect.x + inset,
                            box_rect.y + inset,
                            side - inset * 2.0,
                            side - inset * 2.0,
                        ),
                        accent,
                    )
                });
            }
            if !widget.props.text.is_empty() {
                scene.texts.push(text_of(
                    widget,
                    "label",
                    RectF::new(
                        box_rect.right() + 8.0,
                        rect.y,
                        rect.right() - box_rect.right(),
                        rect.height,
                    ),
                    widget.props.text.clone(),
                    style,
                    foreground,
                    false,
                    false,
                    None,
                ));
            }
        }
        WidgetKind::Switch => {
            let height = rect.height.clamp(14.0, 24.0);
            let width = height * 1.8;
            let track_y = rect.y + (rect.height - height) / 2.0;
            let track = RectF::new(rect.x, track_y, width, height);
            let knob = if checked {
                rect.x + width - height
            } else {
                rect.x
            };
            scene.quads.push(Quad {
                rect: track,
                fill: if checked {
                    accent
                } else {
                    ink(style.border_color, style.opacity)
                },
                radius: height / 2.0,
                border_width: style.border_width,
                border: ink(style.border_color, style.opacity),
                shape: Shape::Rect,
                shadow: shadow_of(style),
            });
            scene.quads.push(circle(
                RectF::new(knob + 2.0, track_y + 2.0, height - 4.0, height - 4.0),
                style,
                ink(style.background, style.opacity),
            ));
        }
        WidgetKind::RadioButton => {
            let side = rect.height.clamp(10.0, 18.0);
            let center = (rect.x + side / 2.0, rect.y + rect.height / 2.0);
            scene.quads.push(Quad {
                border_width: style.border_width.max(1.5),
                ..circle(
                    RectF::new(rect.x, rect.y + (rect.height - side) / 2.0, side, side),
                    style,
                    ink(style.background, style.opacity),
                )
            });
            if checked {
                let dot = (side * 0.28).max(3.0);
                scene.quads.push(Quad {
                    rect: RectF::new(center.0 - dot, center.1 - dot, dot * 2.0, dot * 2.0),
                    fill: accent,
                    radius: dot,
                    border_width: 0.0,
                    border: TRANSPARENT,
                    shape: Shape::Circle,
                    shadow: TRANSPARENT,
                });
            }
            if !widget.props.text.is_empty() {
                scene.texts.push(text_of(
                    widget,
                    "label",
                    RectF::new(
                        rect.x + side + 8.0,
                        rect.y,
                        rect.right() - rect.x - side - 8.0,
                        rect.height,
                    ),
                    widget.props.text.clone(),
                    style,
                    foreground,
                    false,
                    false,
                    None,
                ));
            }
        }
        WidgetKind::ComboBox => {
            scene.quads.push(frame(rect, style));
            let selected = state.map_or(widget.props.selected, |s| s.selected);
            let value = widget
                .props
                .items
                .get(selected)
                .cloned()
                .unwrap_or_default();
            let inner = content(rect, pad);
            scene.texts.push(text_of(
                widget,
                "label",
                RectF::new(inner.x, rect.y, (inner.width - 20.0).max(1.0), rect.height),
                value,
                style,
                foreground,
                false,
                false,
                None,
            ));
            scene.quads.push(Quad {
                rect: RectF::new(rect.right() - 20.0, rect.center().1 - 4.0, 10.0, 8.0),
                fill: faint(foreground, 0.75),
                radius: 0.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::TriangleDown,
                shadow: TRANSPARENT,
            });
        }
        WidgetKind::ListView => {
            scene.quads.push(frame(rect, style));
            let rows = widget.props.items.len();
            if rows > 0 {
                let row_height = rect.height / rows as f32;
                let selected = state.map_or(0, |s| s.selected);
                let inner = content(rect, pad);
                for (row, item) in widget.props.items.iter().enumerate() {
                    let row_rect = RectF::new(
                        inner.x,
                        rect.y + pad.top + row as f32 * row_height,
                        inner.width,
                        row_height,
                    );
                    if row == selected {
                        scene.quads.push(quad(row_rect, faint(accent, TINT)));
                    }
                    scene.texts.push(text_of(
                        widget,
                        &format!("row{row}"),
                        RectF::new(
                            row_rect.x + 4.0,
                            row_rect.y,
                            (row_rect.width - 8.0).max(1.0),
                            row_rect.height,
                        ),
                        item.clone(),
                        style,
                        foreground,
                        false,
                        false,
                        None,
                    ));
                }
            }
        }
        WidgetKind::ProgressBar => {
            let track = frame(rect, style);
            scene.quads.push(track);
            let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
            let value = state.map_or(widget.props.value, |s| s.value);
            let fraction = ((value - widget.props.min) / span).clamp(0.0, 1.0);
            scene.quads.push(Quad {
                radius: style.radius,
                ..quad(
                    RectF::new(rect.x, rect.y, rect.width * fraction as f32, rect.height),
                    accent,
                )
            });
        }
        WidgetKind::Slider => {
            let center_y = rect.center().1;
            let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
            let value = state.map_or(widget.props.value, |s| s.value);
            let ratio = ((value - widget.props.min) / span).clamp(0.0, 1.0);
            let thumb_x = rect.x + 8.0 + ratio as f32 * (rect.width - 16.0);
            scene.quads.push(Quad {
                radius: 2.0,
                ..quad(
                    RectF::new(rect.x, center_y - 2.0, rect.width, 4.0),
                    ink(style.border_color, style.opacity),
                )
            });
            scene.quads.push(Quad {
                radius: 2.0,
                ..quad(
                    RectF::new(rect.x, center_y - 2.0, thumb_x - rect.x, 4.0),
                    accent,
                )
            });
            scene.quads.push(circle(
                RectF::new(thumb_x - 8.0, center_y - 8.0, 16.0, 16.0),
                style,
                ink(style.background, style.opacity),
            ));
        }
        WidgetKind::Image => {
            scene.quads.push(frame(rect, style));
            scene.quads.push(Quad {
                rect: RectF::new(
                    rect.x + rect.width * 0.58,
                    rect.y + rect.height * 0.2,
                    rect.width * 0.18,
                    rect.width * 0.18,
                ),
                fill: faint(foreground, FAINT),
                radius: rect.width * 0.09,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::Circle,
                shadow: TRANSPARENT,
            });
            scene.quads.push(Quad {
                rect: RectF::new(
                    rect.x + 4.0,
                    rect.y + rect.height * 0.45,
                    rect.width - 8.0,
                    rect.height * 0.5,
                ),
                fill: faint(foreground, FAINT),
                radius: 0.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::TriangleUp,
                shadow: TRANSPARENT,
            });
        }
    }
}

fn walk(
    scene: &mut Scene,
    widget: &Widget,
    index: usize,
    rects: &[RectF],
    app: &App,
    inter: &Interaction,
    clip: Option<RectF>,
) -> usize {
    build_scene(scene, widget, index, rects[index], app, inter);
    scene.quad_clips.resize(scene.quads.len(), clip);
    scene.text_clips.resize(scene.texts.len(), clip);
    let mut cursor = index + 1;
    for child in &widget.children {
        let child_clip = if widget.kind == WidgetKind::ScrollView {
            Some(rects[index])
        } else {
            clip
        };
        cursor = walk(scene, child, cursor, rects, app, inter, child_clip);
    }
    cursor
}

/// Monta a cena completa: componentes na ordem de pintura, lista suspensa
/// aberta do ComboBox e barra de status com a mensagem do `App`, se houver.
pub fn build(
    root: &Widget,
    widgets: &[&Widget],
    rects: &[RectF],
    app: &App,
    inter: &Interaction,
) -> Scene {
    let mut scene = Scene::default();
    walk(&mut scene, root, 0, rects, app, inter, None);
    if let Some(combo) = inter.combo_open {
        let widget = widgets[combo];
        let style = widget.style_for(!widget.props.enabled, false, true, true);
        let popup = crate::interact::popup_rect(&rects[combo], &widget.props.items);
        scene.quads.push(frame(popup, style));
        scene.quad_clips.push(None);
        let selected = app
            .state
            .get(&widget.name)
            .map_or(widget.props.selected, |s| s.selected);
        let foreground = ink(style.foreground, style.opacity);
        for (row, item) in widget.props.items.iter().enumerate() {
            let row_rect = RectF::new(
                popup.x,
                popup.y + row as f32 * crate::interact::POPUP_ROW,
                popup.width,
                crate::interact::POPUP_ROW,
            );
            if row == selected {
                scene.quads.push(quad(
                    row_rect,
                    faint(ink(style.accent, style.opacity), TINT),
                ));
                scene.quad_clips.push(None);
            }
            scene.texts.push(text_of(
                widget,
                &format!("popup{row}"),
                RectF::new(
                    row_rect.x + style.padding.left + 4.0,
                    row_rect.y,
                    (row_rect.width - style.padding.left - 8.0).max(1.0),
                    row_rect.height,
                ),
                item.clone(),
                style,
                foreground,
                false,
                false,
                None,
            ));
            scene.text_clips.push(None);
        }
    }
    if let Some(message) = app.message.as_deref() {
        let style = root.base_style();
        let bar = RectF::new(0.0, rects[0].height - 32.0, rects[0].width, 32.0);
        scene
            .quads
            .push(quad(bar, faint(ink(style.foreground, 1.0), 0.94)));
        scene.quad_clips.push(None);
        scene.texts.push(TextSpec {
            key: "status".to_string(),
            rect: RectF::new(bar.x + 12.0, bar.y + 6.0, bar.width - 24.0, 20.0),
            text: message.to_string(),
            size: 12.0,
            weight: aether_core::FontWeight::Normal.value(),
            color: ink(style.background, 1.0),
            accent: ink(style.accent, 1.0),
            highlight: faint(ink(style.accent, 1.0), TINT),
            center: false,
            wrap: false,
            caret: None,
        });
        scene.text_clips.push(None);
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_text_usa_o_foreground_com_alpha_reduzido() {
        let input = Widget::text_input("Edit")
            .rect(0.0, 0.0, 100.0, 30.0)
            .placeholder("digite");
        let mut app = App::new(std::collections::HashMap::new());
        crate::app::seed_state(&input, &mut app.state);
        let mut scene = Scene::default();
        build_scene(
            &mut scene,
            &input,
            0,
            RectF::new(0.0, 0.0, 100.0, 30.0),
            &app,
            &Interaction::default(),
        );
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.texts[0].text, "digite");
        assert!(scene.texts[0].color[3] < 1.0);
    }

    #[test]
    fn estilo_controla_raio_borda_padding_e_sombra() {
        let ctx = crate::style::StyleContext::default();
        let mut button = Widget::button("B").rect(0.0, 0.0, 120.0, 40.0).classes(&[
            "rounded-2xl",
            "p-6",
            "shadow-lg",
            "border-2",
        ]);
        ctx.resolve(&mut button);
        let mut app = App::new(std::collections::HashMap::new());
        crate::app::seed_state(&button, &mut app.state);
        let mut scene = Scene::default();
        build_scene(
            &mut scene,
            &button,
            0,
            RectF::new(0.0, 0.0, 120.0, 40.0),
            &app,
            &Interaction::default(),
        );
        let box_quad = scene.quads[0];
        assert!(box_quad.radius > 12.0);
        assert!(box_quad.border_width > 1.0);
        assert!(box_quad.shadow[3] > 0.0);
        // o rótulo entra pelo padding
        assert!(scene.texts[0].rect.x > 20.0);
    }

    #[test]
    fn hover_e_desabilitado_vem_das_variantes_do_estilo() {
        let ctx = crate::style::StyleContext::default();
        let mut button = Widget::button("B").classes(&["bg-blue-600"]);
        ctx.resolve(&mut button);
        let mut app = App::new(std::collections::HashMap::new());
        crate::app::seed_state(&button, &mut app.state);
        let plain = {
            let mut scene = Scene::default();
            build_scene(
                &mut scene,
                &button,
                0,
                RectF::new(0.0, 0.0, 120.0, 40.0),
                &app,
                &Interaction::default(),
            );
            scene.quads[0].fill
        };
        let hot = {
            let inter = Interaction {
                hovered: Some(0),
                ..Default::default()
            };
            let mut scene = Scene::default();
            build_scene(
                &mut scene,
                &button,
                0,
                RectF::new(0.0, 0.0, 120.0, 40.0),
                &app,
                &inter,
            );
            scene.quads[0].fill
        };
        assert!(hot[0] < plain[0] && hot[2] <= plain[2]);
        let mut off = button.clone();
        off.props.enabled = false;
        let mut scene = Scene::default();
        build_scene(
            &mut scene,
            &off,
            0,
            RectF::new(0.0, 0.0, 120.0, 40.0),
            &app,
            &Interaction::default(),
        );
        assert!(scene.quads[0].fill[3] < 1.0);
    }
}
