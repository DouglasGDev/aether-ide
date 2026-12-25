//! As peças de painel do IDE — o vocabulário que toda janela e painel usa.
//!
//! A regra que organiza a casa: **uma peça diz cada coisa, e a explicação só
//! aparece quando pedem.** Daí:
//!
//! - [`panel_header`] é o único título de painel: nome à esquerda, contagens e
//!   ações à direita. Não se desenha cabeçalho com `label(strong)` solto.
//! - [`chip`] é a única forma de mostrar contagem ou estado ("4 ligações",
//!   "quebrada"). Texto corrido no rodapé não conta nada.
//! - [`info`] é a única forma de mostrar documentação: um selo que revela o
//!   texto no hover. Legenda permanente embaixo de um controle é poluição —
//!   o usuário lê uma vez e paga o espaço para sempre.
//! - [`group`] rótulo + [`card`] conteúdo: o agrupamento visível de um conjunto
//!   de campos. Separador + rótulo solto não agrupam nada.
//! - [`section`] é o mesmo rótulo de grupo para o inspetor, onde o espaço é curto:
//!   uma linha, com a frase no selo. Não se escreve `label(strong)` solto.
//! - [`row`] e [`key_value`] são as duas linhas de um formulário: uma editável,
//!   a outra leitura. Não se improvise `ui.horizontal` com dois `label`.
//! - [`line_row`], [`item`] e [`cell`] são a lista de um painel: a linha clicável, a
//!   linha de identificador (nome à esquerda, o resto na ponta) e a célula de grade com
//!   cabeçalho. O dado se lê na linha — não escondido no hover de um `selectable_label`.
//! - [`empty_state`] é a única frase de "nada aqui". Uma, curta, no lugar do
//!   conteúdo — nunca embaixo dele.
//! - [`rail`] e [`rail_line`] são a régua entre as duas metades de um painel: o vão se
//!   reserva na linha e o traço se pinta quando a linha já tem altura. `ui.separator()`
//!   numa linha horizontal pede a altura disponível e a janela cresce atrás dela.
//! - [`footer`] é a única barra de ações de janela: a ação principal primeiro,
//!   ela fica na ponta direita. Comando que já mora na barra de ferramentas do
//!   IDE (Gerar, Rodar) não se repete aqui.
//! - [`tool_group`] é o agrupamento da barra de ferramentas: comando afim mora
//!   na mesma caixa, sem rótulo escrito.
use egui::{Align, Color32, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::ui::{ACCENT, BORDER, MUTED, SELECTED, TEXT};

/// Fundo e traço de estado: neutro é contexto, destaque é ação, aviso e erro
/// são o que impede o app de gerar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Warn,
    Bad,
}

pub const WARN: Color32 = Color32::from_rgb(156, 102, 10);
pub const BAD: Color32 = Color32::from_rgb(158, 40, 32);

impl Tone {
    /// A cor da letra e do traço daquele tom — vale para a pílula e para o
    /// glifo de um achado, para o painel não inventar tom sozinho.
    pub fn cor(self) -> Color32 {
        match self {
            Tone::Neutral => MUTED,
            Tone::Accent => ACCENT,
            Tone::Warn => WARN,
            Tone::Bad => BAD,
        }
    }

    fn fg(self) -> Color32 {
        self.cor()
    }

    pub fn bg(self) -> Color32 {
        match self {
            Tone::Neutral => Color32::from_rgb(247, 249, 250),
            Tone::Accent => SELECTED,
            Tone::Warn => Color32::from_rgb(253, 246, 232),
            Tone::Bad => Color32::from_rgb(253, 238, 236),
        }
    }
}

/// Altura de uma linha de lista ou de grade: cabeçalho, fonte, coluna, registro.
pub const LINE_H: f32 = 22.0;

/// Escreve texto dentro de uma caixa, cortado no que coube — sem pedir espaço ao
/// layout. É o que mantém o prumo de uma grade: a largura combinada manda, não o
/// tamanho do conteúdo. A cor vem do chamador, não do [`egui::RichText`].
fn pinta_cortado(ui: &Ui, rico: egui::RichText, caixa: Rect, direita: bool, cor: Color32) {
    let mut job = egui::WidgetText::from(rico).into_layout_job(
        ui.style(),
        egui::FontSelection::Default,
        Align::Center,
    );
    job.halign = if direita { Align::RIGHT } else { Align::LEFT };
    job.wrap.max_width = caixa.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let x = if direita { caixa.max.x } else { caixa.min.x };
    let topo = caixa.center().y - galley.rect.height() / 2.0;
    ui.painter().galley(Pos2::new(x, topo), galley, cor);
}

/// Linha clicável de largura cheia: o fundo marca a escolhida. É a base das listas
/// de um painel — fonte, coluna, registro, achado. O conteúdo tem a linha inteira.
pub fn line_row(ui: &mut Ui, selected: bool, contents: impl FnOnce(&mut Ui)) -> Response {
    let (rect, response) = ui.allocate_at_least(
        Vec2::new(ui.available_width(), LINE_H + 2.0),
        Sense::click().union(Sense::hover()),
    );
    if selected || response.hovered() {
        let painter = ui.painter();
        let caixa = rect.shrink(1.0);
        let fundo = if selected {
            SELECTED
        } else {
            Color32::from_rgb(244, 247, 250)
        };
        painter.rect_filled(caixa, 5.0, fundo);
        if selected {
            painter.rect_stroke(caixa, 5.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
        }
    }
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
            contents(ui);
        });
    });
    // Quadra: quem manda no avanço é a linha, não o que coube dentro dela.
    ui.advance_cursor_after_rect(rect);
    response
}

/// Linha de lista de identificador: o nome monoespaçado à esquerda, o detalhe na
/// ponta direita. É como se mostra uma fonte, uma coluna ou um achado — o nome se lê
/// e o resto acompanha. O detalhe é medido antes de qualquer coisa: ele tem a ponta
/// garantida e o nome recebe o resto, então nada empurra nada e a linha não estoura.
pub fn item(ui: &mut Ui, nome: &str, detalhe: &str, selecionado: bool) -> Response {
    let resposta = line_row(ui, selecionado, |ui| {
        let total = ui.available_width();
        let medida = medir(ui, detalhe, 10.5).min(total);
        let folga = if medida > 0.0 {
            ui.spacing().item_spacing.x
        } else {
            0.0
        };
        let (caixa, _) = ui.allocate_exact_size(
            Vec2::new((total - medida - folga).max(0.0), LINE_H),
            Sense::hover(),
        );
        pinta_cortado(
            ui,
            egui::RichText::new(nome).monospace().size(11.5),
            caixa,
            false,
            TEXT,
        );
        if medida > 0.0 {
            let (caixa, _) = ui.allocate_exact_size(Vec2::new(medida, LINE_H), Sense::hover());
            pinta_cortado(
                ui,
                egui::RichText::new(detalhe).size(10.5),
                caixa,
                true,
                MUTED,
            );
        }
    });
    if detalhe.is_empty() {
        resposta.on_hover_text(nome)
    } else {
        resposta.on_hover_text(format!("{nome} · {detalhe}"))
    }
}

/// Célula de grade: texto monoespaçado na largura combinada, o cabeçalho e as linhas
/// no mesmo prumo. `cabeca` é o nome da coluna — discreto, para a letra não brigar
/// com o valor.
pub fn cell(ui: &mut Ui, texto: &str, largura: f32, cabeca: bool) -> Response {
    let (caixa, resposta) = ui.allocate_exact_size(Vec2::new(largura, LINE_H), Sense::hover());
    let rico = if cabeca {
        egui::RichText::new(texto).monospace().size(10.5).strong()
    } else {
        egui::RichText::new(texto).monospace().size(11.0)
    };
    pinta_cortado(ui, rico, caixa, false, if cabeca { MUTED } else { TEXT });
    resposta
}

/// Célula em edição: o campo tem a mesma largura combinada do cabeçalho, para a linha
/// digitável não desalinhar a grade. Quem manda no avanço é a caixa, não o texto.
pub fn cell_editor(ui: &mut Ui, texto: &mut String, largura: f32) -> Response {
    let caixa = Rect::from_min_size(ui.cursor().min, Vec2::new(largura, LINE_H));
    let resposta = ui.put(
        caixa,
        egui::TextEdit::singleline(texto)
            .desired_width((largura - 10.0).max(24.0))
            .font(egui::TextStyle::Monospace)
            .char_limit(120),
    );
    ui.advance_cursor_after_rect(caixa);
    resposta
}

/// O vão entre as duas metades de um painel: reserva o espaço na linha horizontal e devolve
/// o centro x para [`rail_line`] pintar a régua depois. Um `egui::Separator` vertical dentro
/// de `ui.horizontal` pede ao layout a altura *disponível* — numa janela isso é uma escada:
/// a cada quadro ela pede um pouco mais e nunca para de crescer.
pub fn rail(ui: &mut Ui) -> f32 {
    let folga = ui.spacing().item_spacing.x.max(9.0);
    let (caixa, _) = ui.allocate_exact_size(Vec2::new(folga, 1.0), Sense::hover());
    caixa.center().x
}

/// A régua do vão, do topo ao fundo da linha que a contem. Chame depois que a linha
/// horizontal fechou: só então a altura dela é conhecida.
pub fn rail_line(ui: &Ui, x: f32, de: f32, ate: f32) {
    if ate <= de {
        return;
    }
    ui.painter().vline(
        x.round(),
        de.round()..=ate.round(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// Largura que o texto de fato ocupa, sem quebrar linha: serve para reservar lugar
/// antes de desenhar, em vez de deixar o conteúdo empurrar o vizinho.
fn medir(ui: &Ui, texto: &str, tamanho: f32) -> f32 {
    if texto.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(texto.into(), egui::FontId::proportional(tamanho), MUTED)
            .size()
            .x
    }
}

/// Título do painel à esquerda e o resto (contagens, ações) à direita.
pub fn panel_header(ui: &mut Ui, title: &str, trailing: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add(
            egui::Label::new(egui::RichText::new(title).size(13.5).strong().color(TEXT)).truncate(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    });
    ui.add_space(2.0);
}

/// Pílula de contagem ou estado. É o único lugar onde número de registro,
/// ligação ou achado aparece — e ela cabe no cabeçalho, não no texto corrido.
pub fn chip(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let font = egui::FontId::proportional(11.0);
    let measure = ui
        .painter()
        .layout_no_wrap(text.into(), font.clone(), tone.fg())
        .size();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(measure.x + 14.0, 18.0), Sense::hover());
    let contorno = if tone == Tone::Neutral {
        BORDER
    } else {
        tone.fg()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, tone.bg());
    painter.rect_stroke(rect, 9.0, Stroke::new(1.0, contorno), StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        tone.fg(),
    );
    response
}

/// Selo de ajuda: a documentação do controle mora aqui, revelada no hover.
/// Usar no rótulo de um grupo ou ao lado de um campo que tem sintaxe própria.
pub fn info(ui: &mut Ui, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    let painter = ui.painter();
    let raio = 6.5;
    painter.circle_stroke(rect.center(), raio, Stroke::new(1.0, MUTED));
    painter.text(
        rect.center() + Vec2::new(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "i",
        egui::FontId::proportional(9.5),
        MUTED,
    );
    response.on_hover_text(text)
}

/// Rótulo de seção (caixa alta, discreta) com o selo de explicação ao lado.
/// Uma linha só: a frase que acompanhava o rótulo mora no selo, nunca embaixo.
pub fn section(ui: &mut Ui, title: &str, hint: Option<&str>) -> Response {
    ui.add_space(8.0);
    let resposta = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new(title.to_uppercase())
                    .size(11.0)
                    .strong()
                    .color(MUTED),
            );
            if let Some(texto) = hint {
                info(ui, texto);
            }
        })
        .response;
    ui.add_space(2.0);
    resposta
}

/// Rótulo de grupo (caixa alta, discreta) com o bloco de campos embaixo.
/// A `hint` vai no selo do próprio rótulo — não vira linha permanente.
pub fn group(ui: &mut Ui, label: &str, hint: Option<&str>, contents: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label.to_uppercase())
                .size(10.5)
                .strong()
                .color(MUTED),
        );
        if let Some(texto) = hint {
            info(ui, texto);
        }
    });
    ui.add_space(4.0);
    contents(ui);
}

/// Caixa que agrupa campos: fundo discreto, borda, respiro interno.
pub fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(249, 251, 252))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 7));
    let largura = (ui.available_width() - frame.total_margin().sum().x).max(0.0);
    frame.show(ui, |ui| {
        ui.set_width(largura);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            contents(ui);
        });
    });
}

/// Linha de formulário: rótulo à esquerda, o controle à direita ocupando o resto.
pub fn row(
    ui: &mut Ui,
    label: &str,
    editor_width: f32,
    editor: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    ui.horizontal(|ui| {
        let label_width =
            (ui.available_width() - editor_width - ui.spacing().item_spacing.x).max(0.0);
        let label_response = ui
            .allocate_ui_with_layout(
                Vec2::new(label_width, 26.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(label_width);
                    ui.add(
                        egui::Label::new(egui::RichText::new(label).size(12.0).color(MUTED))
                            .truncate(),
                    )
                    .on_hover_text(label)
                },
            )
            .inner;
        ui.allocate_ui_with_layout(
            Vec2::new(editor_width, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(editor_width);
                editor(ui).labelled_by(label_response.id)
            },
        )
        .inner
    })
    .inner
}

/// Leitura rotulada: chave discreta, valor monoespaçado na ponta direita.
pub fn key_value(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(egui::RichText::new(key).size(11.5).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .monospace()
                    .size(11.5)
                    .color(TEXT),
            );
        });
    });
}

/// A frase de "nada aqui" — uma só, no lugar do conteúdo.
pub fn empty_state(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).size(11.5).color(MUTED));
}

/// Caixa da barra de ferramentas: um punhado de comandos afins dentro de uma
/// borda discreta. Agrupa sem precisar escrever o nome do grupo.
pub fn tool_group(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(249, 251, 252))
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(4, 2));
    frame.show(ui, |ui| {
        ui.horizontal(contents);
    });
}

/// Barra de ações da janela. O primeiro item vira a ponta direita: é onde mora
/// a ação principal. Comando que já está na barra de ferramentas não se repete.
pub fn footer(ui: &mut Ui, actions: impl FnOnce(&mut Ui)) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
}

/// `1 fonte · 4 ligações`: as pílulas de um cabeçalho, separadas por espaço.
pub fn plural(contagem: usize, um: &str, varios: &str) -> String {
    format!("{contagem} {}", if contagem == 1 { um } else { varios })
}

/// Corta no tamanho do espaço disponível sem quebrar linha embaixo do controle.
pub fn compacta(texto: &str, largura: usize) -> String {
    let caracteres: Vec<char> = texto.chars().collect();
    if caracteres.len() <= largura {
        return texto.to_string();
    }
    caracteres[..largura.saturating_sub(1)]
        .iter()
        .collect::<String>()
        + "…"
}

/// Um QR code pronto para a câmera: preto no branco, com a margem que o leitor pede.
/// `modulos` é a matriz sem margem, `true` = escuro.
pub fn qr(ui: &mut Ui, modulos: &[Vec<bool>], tamanho: f32) -> Response {
    const MARGEM: usize = 4;
    let casas = modulos.len() + 2 * MARGEM;
    // Módulos de um número inteiro de pixels: sem isso sobram riscos entre eles.
    let densidade = ui.ctx().pixels_per_point();
    let modulo = (tamanho * densidade / casas as f32).floor().max(1.0) / densidade;
    let lado = modulo * casas as f32;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(lado, lado), egui::Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Image, true, "QR code do endereço")
    });
    let pintor = ui.painter();
    pintor.rect_filled(rect, 0.0, Color32::WHITE);
    for (y, linha) in modulos.iter().enumerate() {
        for (x, escuro) in linha.iter().enumerate() {
            if *escuro {
                let canto =
                    rect.min + egui::vec2((x + MARGEM) as f32, (y + MARGEM) as f32) * modulo;
                pintor.rect_filled(
                    egui::Rect::from_min_size(canto, egui::vec2(modulo, modulo)),
                    0.0,
                    Color32::BLACK,
                );
            }
        }
    }
    response
}

/// Amostra clicável de um tema: o fundo dele, um botão na cor de destaque e o nome.
pub fn amostra_de_tema(
    ui: &mut Ui,
    nome: &str,
    fundo: Color32,
    destaque: Color32,
    texto: Color32,
    selecionado: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(104.0, 58.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selecionado, nome)
    });
    let borda = if selecionado || response.hovered() {
        egui::Stroke::new(2.0, ui.visuals().selection.stroke.color)
    } else {
        egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
    };
    let pintor = ui.painter();
    pintor.rect(rect, 8.0, fundo, borda, egui::StrokeKind::Inside);
    let botao =
        egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 10.0), egui::vec2(52.0, 14.0));
    pintor.rect_filled(botao, 6.0, destaque);
    pintor.text(
        rect.left_bottom() + egui::vec2(10.0, -8.0),
        egui::Align2::LEFT_BOTTOM,
        nome,
        egui::FontId::proportional(12.0),
        texto,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_amostra_de_tema_pinta_o_nome_com_as_cores_dadas() {
        let ctx = egui::Context::default();
        let mut tamanho = egui::Vec2::ZERO;
        let saida = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                tamanho = amostra_de_tema(
                    ui,
                    "Oceano",
                    Color32::WHITE,
                    Color32::BLUE,
                    Color32::BLACK,
                    true,
                )
                .rect
                .size();
            });
        });
        assert_eq!(tamanho, egui::vec2(104.0, 58.0));
        assert!(saida.shapes.iter().any(|forma| matches!(
            &forma.shape,
            egui::Shape::Text(texto) if texto.galley.text() == "Oceano"
        )));
    }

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

    #[test]
    fn todo_tom_de_chip_se_le_sobre_o_proprio_fundo() {
        for tone in [Tone::Neutral, Tone::Accent, Tone::Warn, Tone::Bad] {
            let fundo = tone.bg();
            let letra = tone.fg();
            let (maior, menor) = if luminance(fundo) > luminance(letra) {
                (fundo, letra)
            } else {
                (letra, fundo)
            };
            assert!(
                (luminance(maior) + 0.05) / (luminance(menor) + 0.05) >= 4.5,
                "tom {tone:?} ilegível"
            );
        }
    }

    #[test]
    fn o_plural_concorda_com_a_contagem() {
        assert_eq!(plural(1, "fonte", "fontes"), "1 fonte");
        assert_eq!(plural(4, "ligação", "ligações"), "4 ligações");
        assert_eq!(plural(0, "tela", "telas"), "0 telas");
    }

    #[test]
    fn compactar_cabe_e_marca_o_corte() {
        assert_eq!(compacta("sqlite:loja.db", 20), "sqlite:loja.db");
        assert_eq!(compacta("sqlite:loja.db", 8), "sqlite:…");
        assert_eq!(compacta("acentuação", 5).chars().count(), 5);
    }

    #[test]
    fn a_medeira_do_painel_tem_o_formato_esperado() {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut medida: Option<(egui::Rect, egui::Response, egui::Response)> = None;
        let _ = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("cabeca"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    ui.set_width(300.0);
                    let titulo = ui.label("Fontes de dados").rect;
                    panel_header(ui, "Fontes de dados", |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            chip(ui, "3 fontes", Tone::Accent);
                            chip(ui, "1 ligação quebrada", Tone::Bad);
                        });
                    });
                    let selo = info(ui, "o token fica no ambiente, nunca no projeto");
                    let linha = row(ui, "Origem", 120.0, |ui| ui.label("editar"));
                    card(ui, |ui| {
                        key_value(ui, "plano", "sqlite");
                    });
                    empty_state(ui, "Nenhuma fonte ainda.");
                    footer(ui, |ui| {
                        let _ = ui.button("desfazer");
                    });
                    medida = Some((titulo, selo, linha));
                });
        });
        let (titulo, selo, linha) = medida.expect("a área não pintou nada");
        assert_eq!((selo.rect.width(), selo.rect.height()), (14.0, 14.0));
        assert!(linha.rect.width() <= 121.0, "a linha estourou o campo");
        assert!(
            linha.rect.min.x > titulo.max.x,
            "o campo não ficou à direita"
        );
    }

    /// A linha de lista é quadra: largura cheia, altura fixa e o detalhe da ponta não
    /// empurra o nome nem estoura a linha.
    #[test]
    fn a_linha_de_lista_e_quadra_e_o_detalle_nao_estoura() {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut fileira: Vec<egui::Rect> = Vec::new();
        let _ = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("listas"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    ui.set_width(240.0);
                    fileira.push(item(ui, "pedido", "4 registros", true).rect);
                    fileira.push(
                        item(
                            ui,
                            "fornecedores_de_produtos_da_zona_norte_que_n_cabe",
                            "3 registros · 2 ligações",
                            false,
                        )
                        .rect,
                    );
                    fileira.push(
                        line_row(ui, false, |ui| {
                            ui.label("cabeçalho");
                        })
                        .rect,
                    );
                });
        });
        assert_eq!(fileira.len(), 3, "a área não pintou as três linhas");
        for caixa in &fileira {
            assert_eq!(caixa.width(), 240.0, "a linha não ocupou a largura");
            assert_eq!(caixa.height(), 24.0, "a linha saiu da altura de lista");
        }
        assert!(fileira[1].min.y >= fileira[0].max.y, "as linhas se pisaram");
        assert!(
            fileira[1].min.y - fileira[0].max.y <= 8.0,
            "o conteúdo magro encolheu ou empurrou a fila de linhas"
        );
        assert!(fileira[2].min.y >= fileira[1].max.y, "as linhas se pisaram");
    }

    /// A grade é prumo: cada célula tem a largura combinada, o cabeçalho e a linha batem
    /// coluna a coluna e texto comprido corta em vez de empurrar a vizinha.
    #[test]
    fn a_celula_pruma_a_grade_e_nao_empurra_a_coluna() {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut linhas: Vec<Vec<egui::Rect>> = Vec::new();
        let _ = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("grade"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    ui.set_width(300.0);
                    for cabeca in [true, false] {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                            linhas.push(
                                [
                                    "#",
                                    "pedido",
                                    "um texto que não cabe de jeito nenhum nesta coluna",
                                ]
                                .iter()
                                .map(|texto| cell(ui, texto, 90.0, cabeca).rect)
                                .collect(),
                            );
                        });
                    }
                    // A linha digitável tem que ficar no prumo das outras.
                    let mut texto = "café com leite que não cabe nesta coluna".to_string();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        linhas.push(
                            [0, 1, 2]
                                .iter()
                                .map(|_| cell_editor(ui, &mut texto, 90.0).rect)
                                .collect(),
                        );
                    });
                });
        });
        assert_eq!(linhas.len(), 3, "a área não pintou as três linhas");
        for linha in &linhas[..2] {
            assert_eq!(linha.len(), 3);
            for caixa in linha.iter() {
                assert_eq!(caixa.width(), 90.0, "a célula saiu da largura combinada");
                assert_eq!(caixa.height(), LINE_H, "a célula saiu da altura da linha");
            }
        }
        for linha in &linhas {
            for caixa in linha.iter() {
                assert!(
                    caixa.max.x <= 10.0 + 300.0 + 1.0,
                    "a grade estourou a largura do painel"
                );
                assert!(
                    caixa.width() <= 91.0,
                    "a célula passou da largura combinada"
                );
            }
        }
        for (coluna, cabeca) in linhas[0].iter().enumerate() {
            assert_eq!(
                cabeca.min.x, linhas[1][coluna].min.x,
                "a coluna {coluna} não bate com o cabeçalho"
            );
            assert!(
                (linhas[2][coluna].min.x - cabeca.min.x).abs() <= 6.0,
                "a linha em edição desalinhou a coluna {coluna}"
            );
        }
    }

    /// A régua do vão não pede altura ao pai: `ui.separator()` numa linha horizontal aloca a
    /// altura *disponível*, e dentro de uma janela isso é uma escada sem fim — a janela
    /// cresce um tique por quadro tentando atender.
    #[test]
    fn a_regua_do_vao_nao_estica_a_linha() {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            ..Default::default()
        };
        let mut x_do_vão = 0.0;
        let mut saida = None;
        // O primeiro quadro de um Context novo não tem fontes carregadas: nada pinta.
        for _ in 0..3 {
            saida = Some(ctx.run(entrada.clone(), |ctx| {
                let mut aberto = true;
                egui::Window::new("vão")
                    .id(egui::Id::new("vao"))
                    .fixed_pos(egui::pos2(10.0, 10.0))
                    // Caixa combinada, como a de um painel: sem altura sobrando não há
                    // o que engolir, e o defeito não aparece.
                    .default_size([400.0, 300.0])
                    .open(&mut aberto)
                    .show(ctx, |ui| {
                        ui.set_width(400.0);
                        let topo = ui.cursor().min.y;
                        ui.horizontal_top(|ui| {
                            ui.label("esquerda");
                            x_do_vão = rail(ui);
                            ui.label("direita");
                        });
                        let fundo = ui.cursor().min.y;
                        assert!(
                            fundo - topo < 40.0,
                            "a linha do vão esticou para {} px",
                            fundo - topo
                        );
                        rail_line(ui, x_do_vão, topo, fundo);
                    });
            }));
        }
        let saida = saida.unwrap();
        assert!(x_do_vão > 10.0, "o vão não reservou lugar na linha");
        let régua = saida.shapes.iter().find_map(|forma| match &forma.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.width > 0.0 => Some(*points),
            _ => None,
        });
        let [de, ate] = régua.expect("a régua não foi pintada");
        assert!((de.x - x_do_vão).abs() <= 1.0, "a régua fugiu do vão");
        assert!(de.y < ate.y, "a régua não desceu a linha");
        assert!(
            ate.y - de.y < 40.0,
            "a régua pediu mais altura do que a linha tem"
        );
    }

    #[test]
    fn a_secao_e_uma_linha_e_a_explicacao_nao_vira_texto_corrido() {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut medida: Option<(f32, egui::Rect, f32, egui::Rect)> = None;
        let _ = ctx.run(entrada, |ctx| {
            egui::Area::new(egui::Id::new("secoes"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .show(ctx, |ui| {
                    ui.set_width(240.0);
                    let antes = ui.cursor().min.y;
                    let sem = section(ui, "geometria", None).rect;
                    let sem_avanco = ui.cursor().min.y - antes;
                    let antes = ui.cursor().min.y;
                    let com = section(ui, "geometria", Some("arraste na tela para mudar")).rect;
                    let com_avanco = ui.cursor().min.y - antes;
                    medida = Some((sem_avanco, sem, com_avanco, com));
                });
        });
        let (sem_avanco, sem, com_avanco, com) = medida.expect("a área não pintou nada");
        assert!(
            sem.height() <= 20.0 && com.height() <= 20.0,
            "a seção passou de uma linha"
        );
        assert!(
            (sem_avanco - com_avanco).abs() <= 2.0,
            "o selo de ajuda empurrou o conteúdo para baixo"
        );
        assert!(
            com.width() > sem.width(),
            "o selo não abriu espaço no rótulo"
        );
    }
}
