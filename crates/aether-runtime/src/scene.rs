//! Cena da tela: converte componentes + estado + interação em quads e textos
//! que o renderer wgpu desenha. Coordenadas lógicas; o renderer escala.

use aether_core::Color;

use crate::{
    app::App,
    interact::Interaction,
    layout::RectF,
    widget::{Widget, WidgetKind},
};

/// Paleta do runtime (espelha o tema do IDE para manter o visual consistente).
pub const CANVAS: [f32; 4] = [0.929, 0.945, 0.957, 1.0];
pub const BORDER: [f32; 4] = [0.847, 0.875, 0.9, 1.0];
pub const TEXT: [f32; 4] = [0.125, 0.165, 0.196, 1.0];
pub const MUTED: [f32; 4] = [0.329, 0.388, 0.443, 1.0];
pub const ACCENT: [f32; 4] = [0.067, 0.408, 0.373, 1.0];
pub const SURFACE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
pub const SELECTED: [f32; 4] = [0.906, 0.953, 0.945, 1.0];
pub const TRANSPARENT: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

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
}

#[derive(Debug, Clone)]
pub struct TextSpec {
    pub key: String,
    pub rect: RectF,
    pub text: String,
    pub size: f32,
    pub color: [f32; 4],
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

fn shade(color: [f32; 4], factor: f32) -> [f32; 4] {
    [
        color[0] * factor,
        color[1] * factor,
        color[2] * factor,
        color[3],
    ]
}

fn quad(rect: RectF, fill: [f32; 4]) -> Quad {
    Quad {
        rect,
        fill,
        radius: 0.0,
        border_width: 0.0,
        border: TRANSPARENT,
        shape: Shape::Rect,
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
    let text_of = |widget: &Widget| state.map_or(widget.props.text.clone(), |s| s.text.clone());
    let checked = state.map_or(widget.props.checked, |s| s.checked);
    let hovered = inter.hovered == Some(index);
    let pressed = inter.pressed == Some(index);
    let enabled = widget.props.enabled;
    match widget.kind {
        WidgetKind::Container | WidgetKind::ScrollView => {
            scene.quads.push(quad(rect, rgba(widget.props.background)));
        }
        WidgetKind::GroupBox => {
            scene.quads.push(Quad {
                rect,
                fill: TRANSPARENT,
                radius: 4.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            if !widget.props.caption.is_empty() {
                scene.texts.push(TextSpec {
                    key: format!("{}:caption", widget.name),
                    rect: RectF::new(rect.x + 12.0, rect.y + 2.0, rect.width - 24.0, 18.0),
                    text: widget.props.caption.clone(),
                    size: widget.props.font_size,
                    color: rgba(widget.props.foreground),
                    center: false,
                    wrap: false,
                    caret: None,
                });
            }
        }
        WidgetKind::Text => {
            scene.texts.push(TextSpec {
                key: format!("{}:label", widget.name),
                rect,
                text: text_of(widget),
                size: widget.props.font_size,
                color: rgba(widget.props.foreground),
                center: false,
                wrap: false,
                caret: None,
            });
        }
        WidgetKind::Memo => {
            scene.texts.push(TextSpec {
                key: format!("{}:memo", widget.name),
                rect,
                text: text_of(widget),
                size: widget.props.font_size,
                color: rgba(widget.props.foreground),
                center: false,
                wrap: true,
                caret: None,
            });
        }
        WidgetKind::Button => {
            let mut fill = rgba(widget.props.background);
            if hovered && enabled {
                fill = shade(fill, 0.94);
            }
            if pressed && enabled {
                fill = shade(fill, 0.86);
            }
            if !enabled {
                fill[3] = 0.5;
            }
            scene.quads.push(Quad {
                rect,
                fill,
                radius: 4.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            scene.texts.push(TextSpec {
                key: format!("{}:label", widget.name),
                rect,
                text: widget.props.text.clone(),
                size: widget.props.font_size,
                color: rgba(widget.props.foreground),
                center: true,
                wrap: false,
                caret: None,
            });
        }
        WidgetKind::TextInput => {
            let focused = inter.focused == Some(index);
            scene.quads.push(Quad {
                rect,
                fill: SURFACE,
                radius: 4.0,
                border_width: 1.0,
                border: if focused { ACCENT } else { BORDER },
                shape: Shape::Rect,
            });
            let current = text_of(widget);
            let placeholder = current.is_empty();
            scene.texts.push(TextSpec {
                key: format!("{}:edit", widget.name),
                rect,
                text: if placeholder {
                    widget.props.placeholder.clone()
                } else {
                    current
                },
                size: widget.props.font_size,
                color: if placeholder {
                    MUTED
                } else {
                    rgba(widget.props.foreground)
                },
                center: false,
                wrap: false,
                caret: focused.then_some(inter.caret),
            });
        }
        WidgetKind::CheckBox => {
            let side = rect.height.clamp(10.0, 18.0);
            let box_rect = RectF::new(rect.x, rect.y + (rect.height - side) / 2.0, side, side);
            scene.quads.push(Quad {
                rect: box_rect,
                fill: SURFACE,
                radius: 3.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            if checked {
                scene.quads.push(quad(
                    RectF::new(box_rect.x + 4.0, box_rect.y + 4.0, side - 8.0, side - 8.0),
                    ACCENT,
                ));
            }
            if !widget.props.text.is_empty() {
                scene.texts.push(TextSpec {
                    key: format!("{}:label", widget.name),
                    rect: RectF::new(
                        box_rect.right() + 8.0,
                        rect.y,
                        rect.right() - box_rect.right(),
                        rect.height,
                    ),
                    text: widget.props.text.clone(),
                    size: widget.props.font_size,
                    color: rgba(widget.props.foreground),
                    center: false,
                    wrap: false,
                    caret: None,
                });
            }
        }
        WidgetKind::Switch => {
            let height = rect.height.clamp(14.0, 24.0);
            let width = height * 1.8;
            let track_y = rect.y + (rect.height - height) / 2.0;
            scene.quads.push(Quad {
                rect: RectF::new(rect.x, track_y, width, height),
                fill: if checked { ACCENT } else { BORDER },
                radius: height / 2.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::Rect,
            });
            let knob_x = if checked {
                rect.x + width - height
            } else {
                rect.x
            };
            scene.quads.push(Quad {
                rect: RectF::new(knob_x + 2.0, track_y + 2.0, height - 4.0, height - 4.0),
                fill: SURFACE,
                radius: (height - 4.0) / 2.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::Circle,
            });
        }
        WidgetKind::RadioButton => {
            let side = rect.height.clamp(10.0, 18.0);
            let center = (rect.x + side / 2.0, rect.y + rect.height / 2.0);
            scene.quads.push(Quad {
                rect: RectF::new(rect.x, rect.y + (rect.height - side) / 2.0, side, side),
                fill: TRANSPARENT,
                radius: side / 2.0,
                border_width: 1.5,
                border: BORDER,
                shape: Shape::Circle,
            });
            if checked {
                scene.quads.push(Quad {
                    rect: RectF::new(center.0 - 3.0, center.1 - 3.0, 6.0, 6.0),
                    fill: rgba(widget.props.foreground),
                    radius: 3.0,
                    border_width: 0.0,
                    border: TRANSPARENT,
                    shape: Shape::Circle,
                });
            }
            if !widget.props.text.is_empty() {
                scene.texts.push(TextSpec {
                    key: format!("{}:label", widget.name),
                    rect: RectF::new(
                        rect.x + side + 8.0,
                        rect.y,
                        rect.right() - rect.x - side - 8.0,
                        rect.height,
                    ),
                    text: widget.props.text.clone(),
                    size: widget.props.font_size,
                    color: rgba(widget.props.foreground),
                    center: false,
                    wrap: false,
                    caret: None,
                });
            }
        }
        WidgetKind::ComboBox => {
            scene.quads.push(Quad {
                rect,
                fill: SURFACE,
                radius: 4.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            let selected = state.map_or(widget.props.selected, |s| s.selected);
            let label = widget
                .props
                .items
                .get(selected)
                .cloned()
                .unwrap_or_default();
            scene.texts.push(TextSpec {
                key: format!("{}:label", widget.name),
                rect: RectF::new(rect.x + 10.0, rect.y, rect.width - 30.0, rect.height),
                text: label,
                size: widget.props.font_size,
                color: rgba(widget.props.foreground),
                center: false,
                wrap: false,
                caret: None,
            });
            scene.quads.push(Quad {
                rect: RectF::new(rect.right() - 20.0, rect.center().1 - 4.0, 10.0, 8.0),
                fill: MUTED,
                radius: 0.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::TriangleDown,
            });
        }
        WidgetKind::ListView => {
            scene.quads.push(Quad {
                rect,
                fill: SURFACE,
                radius: 4.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            let rows = widget.props.items.len();
            if rows > 0 {
                let row_height = rect.height / rows as f32;
                let selected = state.map_or(0, |s| s.selected);
                for (row, item) in widget.props.items.iter().enumerate() {
                    let row_rect = RectF::new(
                        rect.x + 1.0,
                        rect.y + row as f32 * row_height,
                        rect.width - 2.0,
                        row_height,
                    );
                    if row == selected {
                        scene.quads.push(quad(row_rect, SELECTED));
                    }
                    scene.texts.push(TextSpec {
                        key: format!("{}:row{}", widget.name, row),
                        rect: RectF::new(
                            row_rect.x + 8.0,
                            row_rect.y,
                            row_rect.width - 16.0,
                            row_rect.height,
                        ),
                        text: item.clone(),
                        size: widget.props.font_size.min(row_height - 4.0).max(8.0),
                        color: rgba(widget.props.foreground),
                        center: false,
                        wrap: false,
                        caret: None,
                    });
                }
            }
        }
        WidgetKind::ProgressBar => {
            scene.quads.push(quad(rect, BORDER));
            let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
            let value = state.map_or(widget.props.value, |s| s.value);
            let fraction = ((value - widget.props.min) / span).clamp(0.0, 1.0);
            scene.quads.push(quad(
                RectF::new(rect.x, rect.y, rect.width * fraction as f32, rect.height),
                ACCENT,
            ));
        }
        WidgetKind::Slider => {
            let center_y = rect.center().1;
            scene.quads.push(quad(
                RectF::new(rect.x, center_y - 2.0, rect.width, 4.0),
                BORDER,
            ));
            let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
            let value = state.map_or(widget.props.value, |s| s.value);
            let ratio = ((value - widget.props.min) / span).clamp(0.0, 1.0);
            let thumb_x = rect.x + 8.0 + ratio as f32 * (rect.width - 16.0);
            scene.quads.push(Quad {
                rect: RectF::new(thumb_x - 8.0, center_y - 8.0, 16.0, 16.0),
                fill: SURFACE,
                radius: 8.0,
                border_width: 2.0,
                border: ACCENT,
                shape: Shape::Circle,
            });
        }
        WidgetKind::Image => {
            scene.quads.push(Quad {
                rect,
                fill: rgba(widget.props.background),
                radius: 4.0,
                border_width: 1.0,
                border: BORDER,
                shape: Shape::Rect,
            });
            let fg = rgba(widget.props.foreground);
            scene.quads.push(Quad {
                rect: RectF::new(
                    rect.x + rect.width * 0.58,
                    rect.y + rect.height * 0.2,
                    rect.width * 0.18,
                    rect.width * 0.18,
                ),
                fill: [fg[0], fg[1], fg[2], fg[3] * 0.55],
                radius: rect.width * 0.09,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::Circle,
            });
            scene.quads.push(Quad {
                rect: RectF::new(
                    rect.x + 4.0,
                    rect.y + rect.height * 0.45,
                    rect.width - 8.0,
                    rect.height * 0.5,
                ),
                fill: [fg[0], fg[1], fg[2], fg[3] * 0.55],
                radius: 0.0,
                border_width: 0.0,
                border: TRANSPARENT,
                shape: Shape::TriangleUp,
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
        let popup = crate::interact::popup_rect(&rects[combo], &widget.props.items);
        scene.quads.push(Quad {
            rect: popup,
            fill: SURFACE,
            radius: 4.0,
            border_width: 1.0,
            border: BORDER,
            shape: Shape::Rect,
        });
        scene.quad_clips.push(None);
        let selected = app
            .state
            .get(&widget.name)
            .map_or(widget.props.selected, |s| s.selected);
        for (row, item) in widget.props.items.iter().enumerate() {
            let row_rect = RectF::new(
                popup.x,
                popup.y + row as f32 * crate::interact::POPUP_ROW,
                popup.width,
                crate::interact::POPUP_ROW,
            );
            if row == selected {
                scene.quads.push(quad(row_rect, SELECTED));
                scene.quad_clips.push(None);
            }
            scene.texts.push(TextSpec {
                key: format!("{}:popup{}", widget.name, row),
                rect: RectF::new(
                    row_rect.x + 10.0,
                    row_rect.y,
                    row_rect.width - 20.0,
                    row_rect.height,
                ),
                text: item.clone(),
                size: widget.props.font_size,
                color: rgba(widget.props.foreground),
                center: false,
                wrap: false,
                caret: None,
            });
            scene.text_clips.push(None);
        }
    }
    if let Some(message) = app.message.as_deref() {
        let bar = RectF::new(0.0, rects[0].height - 32.0, rects[0].width, 32.0);
        scene.quads.push(quad(bar, [0.125, 0.165, 0.196, 0.95]));
        scene.quad_clips.push(None);
        scene.texts.push(TextSpec {
            key: "status".to_string(),
            rect: RectF::new(bar.x + 12.0, bar.y + 6.0, bar.width - 24.0, 20.0),
            text: message.to_string(),
            size: 12.0,
            color: SURFACE,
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
    fn placeholder_text_uses_muted_color() {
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
        assert_eq!(scene.texts[0].color, MUTED);
    }
}
