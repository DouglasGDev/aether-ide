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
    /// Começa no alto da caixa mesmo cabendo numa linha só, como o `Memo`. Sem isto, uma
    /// linha sozinha fica centrada na altura.
    pub topo: bool,
    pub caret: Option<usize>,
}

/// Uma foto na cena: o arquivo e a moldura em que ela se encaixa.
#[derive(Debug, Clone, PartialEq)]
pub struct ImagemNaCena {
    pub caminho: String,
    pub rect: RectF,
    pub raio: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub quads: Vec<Quad>,
    pub texts: Vec<TextSpec>,
    /// Região de recorte (ScrollView) correspondente a cada quad/texto;
    /// `None` significa tela inteira.
    pub quad_clips: Vec<Option<RectF>>,
    pub text_clips: Vec<Option<RectF>>,
    /// As fotos, pintadas depois dos quads do desenho.
    pub imagens: Vec<ImagemNaCena>,
    pub recortes_das_imagens: Vec<Option<RectF>>,
    /// A partir deste quad vem o que cobre as fotos: a lista suspensa e a barra de aviso.
    pub quads_por_cima: usize,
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

/// Área onde as linhas de um ListView entram, medida pelo estilo do componente. É a
/// mesma conta que a pintura faz, para a roda do mouse rolar exatamente até o fim.
pub fn area_das_linhas(widget: &Widget, rect: RectF) -> RectF {
    let style = widget.style_for(!widget.props.enabled, false, false, false);
    content(rect, &style.padding)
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
        topo: false,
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
        WidgetKind::TabPage => {
            // A aba não desenha nada: quem pinta a caixa e a tira é o PageControl, e a página
            // é o retângulo onde o layout já pôs os filhos.
        }
        WidgetKind::PageControl => {
            scene.quads.push(frame(rect, style));
            let borda = style.border_width.max(1.0);
            let pagina = crate::layout::area_da_pagina(rect, borda);
            let mut caixa = frame(pagina, style);
            caixa.border_width = borda;
            scene.quads.push(caixa);
            let ativa = crate::interact::aba_da_frente(widget, app);
            for (ordem, aba) in crate::interact::abas_do(widget, rect).iter().enumerate() {
                if aba.width <= 0.0 {
                    continue;
                }
                let na_frente = ativa == Some(ordem);
                // A aba da frente tem o fundo da página, para continuar o contorno dela; as
                // outras ficam no tom secundário, como no Delphi.
                let mut folha = frame(*aba, style);
                folha.fill = if na_frente {
                    ink(style.background, style.opacity)
                } else {
                    faint(ink(style.background, style.opacity), FAINT)
                };
                folha.radius = style.radius;
                scene.quads.push(folha);
                let titulo = widget
                    .children
                    .get(ordem)
                    .map_or(String::new(), |filho| filho.props.caption.clone());
                if !titulo.is_empty() {
                    scene.texts.push(text_of(
                        widget,
                        &format!("aba-{ordem}"),
                        *aba,
                        titulo,
                        style,
                        if na_frente {
                            foreground
                        } else {
                            faint(foreground, FAINT)
                        },
                        true,
                        false,
                        None,
                    ));
                }
            }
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
            // Um texto com fundo ou borda (a etiqueta) pinta a caixa, como a prancheta mostra.
            if style.background.a > 0.0 || style.border_width > 0.0 {
                scene.quads.push(frame(rect, style));
            }
            let area = content(rect, pad);
            // Como o `WordWrap` do `TLabel`: a caixa com altura para duas linhas quebra o
            // texto; a de uma linha só continua numa linha.
            let quebra = area.height >= style.font_size * aether_core::ENTRELINHA * 2.0;
            scene.texts.push(text_of(
                widget, "label", area, label_text, style, foreground, false, quebra, None,
            ));
        }
        WidgetKind::Memo => {
            scene.quads.push(frame(rect, style));
            let mut spec = text_of(
                widget,
                "memo",
                content(rect, pad),
                label_text,
                style,
                foreground,
                false,
                true,
                None,
            );
            spec.topo = true;
            scene.texts.push(spec);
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
            if !widget.props.text.is_empty() {
                scene.texts.push(text_of(
                    widget,
                    "label",
                    RectF::new(
                        track.right() + 10.0,
                        rect.y,
                        (rect.right() - track.right() - 10.0).max(0.0),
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
            let value = crate::app::opcao_da_caixa(widget, app, selected);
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
            let inner = content(rect, pad);
            // Ligado a uma fonte, o ListView mostra a coluna da fonte e marca o cursor
            // do registro: a lista e os campos da tela acompanham um ao outro sem
            // ninguém sincronizar. Sem fonte aberta, são os itens do desenho.
            let ligada = crate::app::ligacao_da_lista(widget, app);
            let total = match &ligada {
                Some((dataset, campo)) => dataset.total_da_coluna(campo),
                None => widget.props.items.len(),
            };
            let marcada = match &ligada {
                Some((dataset, _)) => dataset.cursor(),
                None => state.map_or(0, |s| s.selected),
            };
            let altura = crate::app::LINHA_DA_LISTA;
            let fundo = (total as f32 * altura - inner.height).max(0.0);
            let rolagem = inter.rolagem(index).min(fundo);
            // A linha tem altura fixa, então a primeira visível sai da rolagem e o laço
            // para na borda de baixo: uma fonte com milhares de registros custa o mesmo
            // quadro do que uma com dez. O índice pintado é o da fonte, não o da fatia —
            // é ele que marca o cursor e o que fica na chave do texto no atlas de glifos.
            let primeira = (rolagem / altura).floor().max(0.0) as usize;
            let cabem = (inner.height / altura).ceil() as usize + 2;
            let fatia: Vec<String> = match &ligada {
                Some((dataset, campo)) => {
                    dataset.textos_na_faixa(campo, primeira, primeira + cabem)
                }
                None => widget
                    .props
                    .items
                    .iter()
                    .skip(primeira)
                    .take(cabem)
                    .cloned()
                    .collect(),
            };
            for (folha, item) in fatia.iter().enumerate() {
                let linha = primeira + folha;
                let y = inner.y + linha as f32 * altura - rolagem;
                if y >= inner.bottom() {
                    break;
                }
                let row_rect = RectF::new(inner.x, y, inner.width, altura);
                if linha == marcada {
                    scene.quads.push(quad(row_rect, faint(accent, TINT)));
                }
                scene.texts.push(text_of(
                    widget,
                    &format!("row{linha}"),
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
            // Na cor do fundo o marcador sumia na tela, no claro e no escuro.
            scene.quads.push(circle(
                RectF::new(thumb_x - 8.0, center_y - 8.0, 16.0, 16.0),
                style,
                accent,
            ));
        }
        WidgetKind::Image => {
            scene.quads.push(frame(rect, style));
            if let Some(caminho) = app.foto(&widget.name) {
                scene.imagens.push(ImagemNaCena {
                    caminho: caminho.to_string(),
                    rect,
                    raio: style.radius,
                });
                return;
            }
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

/// O que a travessia carrega de um nó para o próximo: a conta de layout, o estado vivo e a
/// máscara que esconde o que mora atrás de outra aba.
struct Caminhada<'a> {
    rects: &'a [RectF],
    app: &'a App,
    inter: &'a Interaction,
    na_tela: &'a [bool],
}

fn walk(
    scene: &mut Scene,
    widget: &Widget,
    index: usize,
    clip: Option<RectF>,
    c: &Caminhada,
) -> usize {
    // O que mora atrás de outra aba não aparece: nem quad, nem texto, nem glifo no atlas.
    if c.na_tela.get(index).copied().unwrap_or(true) {
        build_scene(scene, widget, index, c.rects[index], c.app, c.inter);
    }
    // O ListView rola por dentro da caixa, então a própria caixa corta as linhas.
    let recorte = if widget.kind == WidgetKind::ListView {
        Some(match clip {
            Some(antes) => antes
                .intersection(&c.rects[index])
                .unwrap_or(c.rects[index]),
            None => c.rects[index],
        })
    } else {
        clip
    };
    scene.quad_clips.resize(scene.quads.len(), recorte);
    scene.text_clips.resize(scene.texts.len(), recorte);
    scene
        .recortes_das_imagens
        .resize(scene.imagens.len(), recorte);
    let mut cursor = index + 1;
    for child in &widget.children {
        let child_clip = if widget.kind == WidgetKind::ScrollView {
            Some(c.rects[index])
        } else {
            clip
        };
        cursor = walk(scene, child, cursor, child_clip, c);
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
    let mostra = crate::interact::na_tela(widgets, app);
    let c = Caminhada {
        rects,
        app,
        inter,
        na_tela: &mostra,
    };
    walk(&mut scene, root, 0, None, &c);
    scene.quads_por_cima = scene.quads.len();
    if let Some(combo) = inter.combo_open {
        let widget = widgets[combo];
        let total = crate::app::contagem_da_caixa(widget, app);
        let style = widget.style_for(!widget.props.enabled, false, true, true);
        let popup = crate::interact::popup_rect(&rects[combo], total, rects[0]);
        scene.quads.push(frame(popup, style));
        scene.quad_clips.push(None);
        let selected = app
            .state
            .get(&widget.name)
            .map_or(widget.props.selected, |s| s.selected);
        let foreground = ink(style.foreground, style.opacity);
        let altura = crate::interact::POPUP_ROW;
        let rolagem = inter
            .combo_scroll
            .min(crate::interact::fundo_da_suspensa(total, popup.height));
        // A suspensa pinta só a fatia que a janela mostra, então uma fonte com milhares
        // de registros custa o mesmo quadro de uma coluna de dez. O índice pintado é o
        // da coluna, não o da fatia: é ele que marca a escolhida e o que fica na chave do
        // glifo no atlas, do contrário a rolagem trocaria a chave de cada linha a cada
        // passo. A caixa corta a linha que sobra pelo pé da janela, seja ela o teto de
        // linhas ou o rodapé da tela.
        let (primeira, cabem) = crate::interact::fatia_da_suspensa(total, rolagem, popup.height);
        let fatia: Vec<String> = match crate::app::ligacao_da_lista(widget, app) {
            Some((dataset, campo)) => dataset.textos_na_faixa(&campo, primeira, primeira + cabem),
            None => widget
                .props
                .items
                .iter()
                .skip(primeira)
                .take(cabem)
                .cloned()
                .collect(),
        };
        for (folha, item) in fatia.iter().enumerate() {
            let linha = primeira + folha;
            let row_rect = RectF::new(
                popup.x,
                popup.y + linha as f32 * altura - rolagem,
                popup.width,
                altura,
            );
            if linha == selected {
                scene.quads.push(quad(
                    row_rect,
                    faint(ink(style.accent, style.opacity), TINT),
                ));
                scene.quad_clips.push(Some(popup));
            }
            scene.texts.push(text_of(
                widget,
                &format!("popup{linha}"),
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
            scene.text_clips.push(Some(popup));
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
            topo: false,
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
    fn o_texto_quebra_quando_a_caixa_tem_altura_para_duas_linhas() {
        let pintar = |widget: Widget, altura: f32| {
            let mut app = App::new(std::collections::HashMap::new());
            crate::app::seed_state(&widget, &mut app.state);
            let mut scene = Scene::default();
            build_scene(
                &mut scene,
                &widget,
                0,
                RectF::new(0.0, 0.0, 120.0, altura),
                &app,
                &Interaction::default(),
            );
            (scene.texts[0].wrap, scene.texts[0].topo)
        };
        let rotulo = || Widget::text("Aviso").text_value("um aviso comprido demais");
        assert_eq!(pintar(rotulo(), 24.0), (false, false), "uma linha só");
        assert_eq!(
            pintar(rotulo(), 64.0),
            (true, false),
            "quebra, e uma linha fica centrada"
        );
        assert_eq!(
            pintar(Widget::memo("Nota"), 64.0),
            (true, true),
            "o memo começa no alto"
        );
    }

    #[test]
    fn o_texto_so_pinta_caixa_quando_tem_fundo_ou_borda() {
        let quadros = |estilo: aether_core::ResolvedStyle| {
            let mut widget = Widget::text("Selo").text_value("+18%");
            widget.style.base = estilo;
            let mut app = App::new(std::collections::HashMap::new());
            crate::app::seed_state(&widget, &mut app.state);
            let mut scene = Scene::default();
            build_scene(
                &mut scene,
                &widget,
                0,
                RectF::new(0.0, 0.0, 68.0, 28.0),
                &app,
                &Interaction::default(),
            );
            scene.quads.len()
        };
        let mut estilo = aether_core::ResolvedStyle::default();
        estilo.background.a = 0.0;
        assert_eq!(quadros(estilo), 0, "texto solto não desenha caixa");
        estilo.background.a = 0.25;
        assert_eq!(quadros(estilo), 1, "a etiqueta tem fundo");
    }

    #[test]
    fn o_interruptor_escreve_o_rotulo_ao_lado() {
        let widget = Widget::switch("Avisos")
            .label("Avisar")
            .rect(0.0, 0.0, 200.0, 32.0);
        let mut app = App::new(std::collections::HashMap::new());
        crate::app::seed_state(&widget, &mut app.state);
        let mut scene = Scene::default();
        build_scene(
            &mut scene,
            &widget,
            0,
            RectF::new(0.0, 0.0, 200.0, 32.0),
            &app,
            &Interaction::default(),
        );
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.texts[0].text, "Avisar");
        assert!(scene.texts[0].rect.x > scene.quads[0].rect.right());
    }

    fn clientes() -> crate::data::Dataset {
        use aether_core::{DataValue, FieldType};
        crate::data::Dataset::novo("cliente")
            .coluna("nome", FieldType::Texto)
            .linha(vec![DataValue::texto("Ana")])
            .linha(vec![DataValue::texto("Bruno")])
            .linha(vec![DataValue::texto("Caio")])
    }

    /// Uma lista ligada pinta a coluna inteira da fonte e marca o registro atual —
    /// o efeito DBGrid, sem ninguém sincronizar estado.
    #[test]
    fn a_lista_ligada_pinta_a_coluna_e_marca_o_cursor() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 90.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 160.0, 90.0)
            .bind("cliente", "nome");
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes());
        app.fonte_mut("cliente").unwrap().ir_para(1);
        let mut scene = Scene::default();
        build_scene(&mut scene, &lista, 0, caixa, &app, &Interaction::default());
        let linhas: Vec<&str> = scene.texts.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(linhas, ["Ana", "Bruno", "Caio"]);
        let dentro = area_das_linhas(&lista, caixa);
        // quads: moldura da caixa + faixa do registro marcado.
        assert_eq!(scene.quads.len(), 2);
        assert_eq!(scene.quads[1].rect.y, dentro.y + crate::app::LINHA_DA_LISTA);
    }

    /// Sem fonte aberta, a lista é a dos itens do desenho e a faixa segue o `selected`.
    #[test]
    fn a_lista_solta_usa_os_itens_do_desenho() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 90.0);
        let lista = Widget::list_view("Cor")
            .rect(0.0, 0.0, 160.0, 90.0)
            .items(&["vermelho", "azul"]);
        let mut app = App::new(std::collections::HashMap::new());
        crate::app::seed_state(&lista, &mut app.state);
        app.set_selected("Cor", 1);
        let mut scene = Scene::default();
        build_scene(&mut scene, &lista, 0, caixa, &app, &Interaction::default());
        let linhas: Vec<&str> = scene.texts.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(linhas, ["vermelho", "azul"]);
        assert_eq!(
            scene.quads[1].rect.y,
            area_das_linhas(&lista, caixa).y + crate::app::LINHA_DA_LISTA
        );
    }

    /// A linha que sai pela caixa não é desenhada: a lista rola por dentro dela.
    #[test]
    fn rolar_a_lista_empurra_as_linhas_e_corta_fora_da_caixa() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 90.0);
        let nomes: Vec<String> = (0..12).map(|i| format!("linha {i}")).collect();
        let itens: Vec<&str> = nomes.iter().map(String::as_str).collect();
        let lista = Widget::list_view("Cor")
            .rect(0.0, 0.0, 160.0, 90.0)
            .items(&itens);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 400.0)
            .children(vec![lista]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let app = App::new(std::collections::HashMap::new());
        let mut inter = Interaction::default();
        inter.scrolls.push((1, 44.0));
        let scene = build(
            &root,
            &flat,
            &[RectF::new(0.0, 0.0, 400.0, 400.0), caixa],
            &app,
            &inter,
        );
        assert_eq!(
            scene.texts[0].text, "linha 2",
            "duas linhas de 22px subiram do topo"
        );
        assert_eq!(scene.texts[0].rect.y, area_das_linhas(flat[1], caixa).y);
        assert!(
            scene.text_clips.iter().all(|c| *c == Some(caixa)),
            "nenhuma linha pinta fora da caixa"
        );
    }

    /// A suspensa de um ComboBox ligado a uma fonte grande pinta só o teto de linhas:
    /// cinco mil opções não viram cinco mil textos e quads por quadro.
    #[test]
    fn a_suspensa_pinta_so_o_teto_de_linhas() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 30.0);
        let combo = Widget::combo_box("Cliente")
            .rect(0.0, 0.0, 160.0, 30.0)
            .bind("cliente", "nome");
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 400.0)
            .children(vec![combo]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        let inter = Interaction {
            combo_open: Some(1),
            ..Default::default()
        };
        let scene = build(
            &root,
            &flat,
            &[RectF::new(0.0, 0.0, 400.0, 400.0), caixa],
            &app,
            &inter,
        );
        let popup = crate::interact::popup_rect(&caixa, 5_000, RectF::new(0.0, 0.0, 400.0, 400.0));
        assert_eq!(
            popup.height,
            crate::interact::POPUP_ROW * crate::interact::POPUP_TETO_LINHAS as f32
        );
        let indices: Vec<usize> = scene
            .texts
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.key.starts_with("Cliente:popup"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            indices.len(),
            crate::interact::POPUP_TETO_LINHAS,
            "5.000 opções pintaram {} linhas numa suspensa de teto",
            indices.len()
        );
        for (esperado, i) in indices.iter().enumerate() {
            assert_eq!(scene.texts[*i].key, format!("Cliente:popup{esperado}"));
            assert_eq!(scene.texts[*i].text, format!("registro {esperado}"));
            assert_eq!(
                scene.text_clips[*i],
                Some(popup),
                "a linha é cortada pela caixa da suspensa"
            );
            assert!(
                scene.texts[*i].rect.y < popup.bottom(),
                "a linha que passa do teto não é pintada"
            );
        }
    }

    /// Rolada, a suspensa pinta a fatia do meio com o índice da coluna na chave e na
    /// faixa: o registro marcado continua marcado onde quer que ele apareça.
    #[test]
    fn rolar_a_suspensa_pinta_a_fatia_do_meio() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 30.0);
        let combo = Widget::combo_box("Cliente")
            .rect(0.0, 0.0, 160.0, 30.0)
            .bind("cliente", "nome");
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 400.0)
            .children(vec![combo]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        app.set_selected("Cliente", 102);
        let altura = crate::interact::POPUP_ROW;
        let inter = Interaction {
            combo_open: Some(1),
            combo_scroll: altura * 100.0,
            ..Default::default()
        };
        let scene = build(
            &root,
            &flat,
            &[RectF::new(0.0, 0.0, 400.0, 400.0), caixa],
            &app,
            &inter,
        );
        let popup = crate::interact::popup_rect(&caixa, 5_000, RectF::new(0.0, 0.0, 400.0, 400.0));
        let pintadas: Vec<&TextSpec> = scene
            .texts
            .iter()
            .filter(|spec| spec.key.starts_with("Cliente:popup"))
            .collect();
        assert_eq!(
            pintadas.first().unwrap().text,
            "registro 100",
            "a fatia começa na rolagem, sem varrer as cem linhas de cima"
        );
        assert_eq!(pintadas.first().unwrap().key, "Cliente:popup100");
        assert_eq!(
            pintadas.first().unwrap().rect.y,
            popup.y,
            "a primeira linha pintada encosta no topo da suspensa"
        );
        // A faixa do registro 102 é a terceira linha pintada, no índice da coluna.
        let faixas: Vec<&Quad> = scene
            .quads
            .iter()
            .filter(|q| q.rect.y >= popup.y && q.rect.height == altura)
            .collect();
        assert_eq!(faixas.len(), 1);
        assert_eq!(faixas[0].rect.y, popup.y + altura * 2.0);
    }

    /// Coluna que cabe na caixa não tem teto nem rolagem: a rolagem que não tem fundo
    /// volta ao topo em vez de empurrar a fatia para fora da coluna.
    #[test]
    fn a_suspensa_pequena_ignora_a_rolagem_que_nao_tem_fundo() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 30.0);
        let combo = Widget::combo_box("Cor")
            .rect(0.0, 0.0, 160.0, 30.0)
            .items(&["um", "dois", "tres"]);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 400.0)
            .children(vec![combo]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let app = App::new(std::collections::HashMap::new());
        let inter = Interaction {
            combo_open: Some(1),
            combo_scroll: 10_000.0,
            ..Default::default()
        };
        let scene = build(
            &root,
            &flat,
            &[RectF::new(0.0, 0.0, 400.0, 400.0), caixa],
            &app,
            &inter,
        );
        let popup = crate::interact::popup_rect(&caixa, 3, RectF::new(0.0, 0.0, 400.0, 400.0));
        assert_eq!(popup.height, crate::interact::POPUP_ROW * 3.0);
        let pintadas: Vec<&TextSpec> = scene
            .texts
            .iter()
            .filter(|spec| spec.key.starts_with("Cor:popup"))
            .collect();
        let textos: Vec<&str> = pintadas.iter().map(|spec| spec.text.as_str()).collect();
        assert_eq!(textos, ["um", "dois", "tres"]);
        assert_eq!(
            pintadas[0].rect.y, popup.y,
            "sem fundo para rolar a suspensa começa na linha zero"
        );
    }

    /// Caixa perto do rodapé da janela: a suspensa abre para cima e nenhuma linha sai
    /// dela — é o comportamento do Delphi, e o que faz o teto de dez linhas ser útil.
    #[test]
    fn a_suspensa_perto_do_rodape_abre_para_cima_e_cabe_na_janela() {
        let caixa = RectF::new(24.0, 360.0, 160.0, 30.0);
        let combo = Widget::combo_box("Cliente")
            .rect(24.0, 360.0, 160.0, 30.0)
            .bind("cliente", "nome");
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 400.0)
            .children(vec![combo]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        let janela = RectF::new(0.0, 0.0, 400.0, 400.0);
        let inter = Interaction {
            combo_open: Some(1),
            ..Default::default()
        };
        let scene = build(&root, &flat, &[janela, caixa], &app, &inter);
        let popup = crate::interact::popup_rect(&caixa, 5_000, janela);
        assert_eq!(
            popup.height,
            crate::interact::POPUP_ROW * crate::interact::POPUP_TETO_LINHAS as f32
        );
        assert_eq!(
            popup.bottom(),
            caixa.y,
            "a suspensa encosta em cima da caixa"
        );
        assert!(
            popup.y >= janela.y,
            "a suspensa aberta para baixo sairia da janela de 400 px"
        );
        let pintadas: Vec<(usize, &TextSpec)> = scene
            .texts
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.key.starts_with("Cliente:popup"))
            .collect();
        assert_eq!(pintadas.len(), crate::interact::POPUP_TETO_LINHAS);
        for (esperado, (i, spec)) in pintadas.iter().enumerate() {
            assert_eq!(spec.text, format!("registro {esperado}"));
            assert_eq!(scene.text_clips[*i], Some(popup));
            assert!(
                spec.rect.y >= janela.y && spec.rect.bottom() <= janela.bottom(),
                "a linha {} foi pintada fora da janela",
                spec.key
            );
        }
    }

    /// Janela curta com a caixa no meio: os dois lados têm menos que o teto, então a
    /// suspensa é cortada no lado que tem mais espaço e a linha de baixo é pintada em
    /// vez de deixar faixa em branco no pé da caixa.
    #[test]
    fn a_suspensa_cortada_pela_janela_pinta_a_linha_de_baixo() {
        let caixa = RectF::new(0.0, 60.0, 160.0, 30.0);
        let combo = Widget::combo_box("Cliente")
            .rect(0.0, 60.0, 160.0, 30.0)
            .bind("cliente", "nome");
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 400.0, 120.0)
            .children(vec![combo]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        let janela = RectF::new(0.0, 0.0, 400.0, 120.0);
        let inter = Interaction {
            combo_open: Some(1),
            ..Default::default()
        };
        let scene = build(&root, &flat, &[janela, caixa], &app, &inter);
        let popup = crate::interact::popup_rect(&caixa, 5_000, janela);
        // Embaixo cabem 30 px e em cima 60: corta em cima, com 60 px de caixa.
        assert_eq!(popup.height, 60.0);
        assert_eq!(popup.y, 0.0);
        let pintadas: Vec<&TextSpec> = scene
            .texts
            .iter()
            .filter(|spec| spec.key.starts_with("Cliente:popup"))
            .collect();
        assert_eq!(
            pintadas.len(),
            3,
            "60 px de caixa pintam {} linhas: a de baixo é cortada, não omitida",
            pintadas.len()
        );
        assert_eq!(pintadas[2].text, "registro 2");
        assert_eq!(pintadas[2].key, "Cliente:popup2");
        assert!(
            pintadas[2].rect.y < popup.bottom(),
            "a linha cortada começa dentro da caixa"
        );
    }

    /// Uma fonte com milhares de registros, como um catálogo de verdade.
    fn clientes_grandes() -> crate::data::Dataset {
        use aether_core::{DataValue, FieldType};
        let mut dataset = crate::data::Dataset::novo("cliente").coluna("nome", FieldType::Texto);
        for i in 0..5_000 {
            let nome = format!("registro {i}");
            dataset = dataset.linha(vec![DataValue::texto(&nome)]);
        }
        dataset
    }

    /// Uma fonte com milhares de registros não pode custar um quadro por registro: a
    /// lista pinta só a fatia que cabe na caixa.
    #[test]
    fn uma_lista_grande_pinta_so_a_fatia_que_cabe_na_caixa() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 220.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 160.0, 220.0)
            .bind("cliente", "nome");
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        let mut scene = Scene::default();
        build_scene(&mut scene, &lista, 0, caixa, &app, &Interaction::default());
        let dentro = area_das_linhas(&lista, caixa);
        let cabem = (dentro.height / crate::app::LINHA_DA_LISTA).ceil() as usize;
        assert!(
            scene.texts.len() <= cabem + 1,
            "5.000 registros pintaram {} linhas numa caixa de {:.0} px",
            scene.texts.len(),
            dentro.height
        );
        for (esperado, spec) in scene.texts.iter().enumerate() {
            assert_eq!(
                spec.key,
                format!("Clientes:row{esperado}"),
                "a chave do texto guarda o índice da fonte — é ela que fica no atlas de glifos"
            );
        }
    }

    /// Rolada até o meio da fonte, a fatia é a do meio: o índice pintado é o da fonte e
    /// a faixa do cursor cai na linha do registro atual, não na da fatia.
    #[test]
    fn rolar_ate_o_meio_da_fonte_pinta_a_fatia_do_meio() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 220.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 160.0, 220.0)
            .bind("cliente", "nome");
        let mut app = App::new(std::collections::HashMap::new());
        let mut dados = clientes_grandes();
        dados.ir_para(2_502);
        app.datasets.insert("cliente".into(), dados);
        let mut inter = Interaction::default();
        inter
            .scrolls
            .push((0, crate::app::LINHA_DA_LISTA * 2_500.0));
        let mut scene = Scene::default();
        build_scene(&mut scene, &lista, 0, caixa, &app, &inter);
        let dentro = area_das_linhas(&lista, caixa);
        assert_eq!(scene.texts.first().unwrap().text, "registro 2500");
        assert_eq!(scene.texts.first().unwrap().key, "Clientes:row2500");
        assert_eq!(
            scene.texts.first().unwrap().rect.y,
            dentro.y,
            "a fatia começa no topo da caixa, sem varrer as 2.500 linhas de cima"
        );
        // quads: moldura da caixa + faixa do registro 2502, na terceira linha pintada.
        assert_eq!(scene.quads.len(), 2);
        assert_eq!(
            scene.quads[1].rect.y,
            dentro.y + crate::app::LINHA_DA_LISTA * 2.0
        );
    }

    /// A ligação que aponta para uma coluna que não existe deixa a lista vazia: a caixa
    /// não ganha fundo para rolar nem uma linha para pintar.
    #[test]
    fn a_coluna_que_nao_existe_deixa_a_lista_vazia() {
        let caixa = RectF::new(0.0, 0.0, 160.0, 220.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 160.0, 220.0)
            .bind("cliente", "inexistente");
        let mut app = App::new(std::collections::HashMap::new());
        app.datasets.insert("cliente".into(), clientes_grandes());
        let mut inter = Interaction::default();
        inter.scrolls.push((0, 500.0));
        let mut scene = Scene::default();
        build_scene(&mut scene, &lista, 0, caixa, &app, &inter);
        assert!(scene.texts.is_empty());
        assert_eq!(scene.quads.len(), 1, "só a moldura da caixa");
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
