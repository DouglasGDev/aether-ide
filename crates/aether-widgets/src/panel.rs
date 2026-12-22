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
//! - [`empty_state`] é a única frase de "nada aqui". Uma, curta, no lugar do
//!   conteúdo — nunca embaixo dele.
//! - [`footer`] é a única barra de ações de janela: a ação principal primeiro,
//!   ela fica na ponta direita. Comando que já mora na barra de ferramentas do
//!   IDE (Gerar, Rodar) não se repete aqui.
//! - [`tool_group`] é o agrupamento da barra de ferramentas: comando afim mora
//!   na mesma caixa, sem rótulo escrito.
use egui::{Color32, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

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

    fn bg(self) -> Color32 {
        match self {
            Tone::Neutral => Color32::from_rgb(247, 249, 250),
            Tone::Accent => SELECTED,
            Tone::Warn => Color32::from_rgb(253, 246, 232),
            Tone::Bad => Color32::from_rgb(253, 238, 236),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
