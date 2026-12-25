//! Interação da tela gerada sem GPU: hit-test, foco, edição de texto e
//! eventos disparados pelos componentes. A janela só repassa input cru.

use aether_core::{
    EVENT_ON_BLUR, EVENT_ON_CHANGE, EVENT_ON_CLICK, EVENT_ON_FOCUS, EVENT_ON_LONG_PRESS,
    EVENT_ON_SCROLL, EVENT_ON_SUBMIT, EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT,
};
use std::time::{Duration, Instant};

use crate::toque::Lado;
use crate::{
    app::App,
    layout::RectF,
    widget::{Widget, WidgetKind},
};

/// Evento disparado por um componente: índice no `flatten` + nome do evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fired {
    pub widget: usize,
    pub event: &'static str,
}

/// Estado de interação mantido entre frames.
#[derive(Debug, Clone, Default)]
pub struct Interaction {
    pub focused: Option<usize>,
    pub caret: usize,
    pub selection: Option<(usize, usize)>,
    pub hovered: Option<usize>,
    pub pressed: Option<usize>,
    /// O instante em que o dedo encostou no componente pressionado. É por ele que a soltura
    /// distingue o toque da pressão longa. A sonda envelhece esta marca (`envelhecer_pressao`)
    /// em vez de dormir, para o teste rodar em milissegundos.
    pub pressed_at: Option<Instant>,
    pub slider_drag: Option<usize>,
    /// Âncora da seleção por arrasto (posição do clique).
    pub anchor: usize,
    /// TextInput sendo arrastado para seleção de texto.
    pub text_drag: Option<usize>,
    /// ComboBox com lista suspensa aberta.
    pub combo_open: Option<usize>,
    /// Deslocamento vertical da suspensa aberta, em pixels. Só existe uma suspensa por
    /// vez, então um único valor basta — e ele volta a zero quando a caixa é aberta.
    pub combo_scroll: f32,
    /// Deslocamento vertical por índice de ScrollView.
    pub scrolls: Vec<(usize, f32)>,
}

/// Altura de linha da lista suspensa do ComboBox.
pub const POPUP_ROW: f32 = 28.0;

/// Teto de linhas da suspensa: dez bastam para escolher e a caixa continua dentro da
/// tela. O que passa do teto é alcançado pela rolagem, não por uma caixa de 140.000 px.
pub const POPUP_TETO_LINHAS: usize = 10;

/// O dedo em cima do botão por pelo menos meio segundo é pressão longa, e não toque: o
/// `onClick` fica de fora para o autor não ter de escrever dois handlers que se pisam.
/// Meio segundo é o tempo que o Android e o Windows usam para o mesmo gesto.
pub const PRESSAO_LONGA: f64 = 0.5;

impl Interaction {
    /// Quanto este componente já rolou, em pixels verticais.
    pub fn rolagem(&self, index: usize) -> f32 {
        self.scrolls
            .iter()
            .find(|(scroll_index, _)| *scroll_index == index)
            .map_or(0.0, |(_, value)| *value)
    }

    fn andar(&mut self, index: usize, valor: f32) {
        match self
            .scrolls
            .iter_mut()
            .find(|(scroll_index, _)| *scroll_index == index)
        {
            Some(entry) => entry.1 = valor,
            None => self.scrolls.push((index, valor)),
        }
    }

    /// Envelhece a pressão em `segundos`, como se o dedo tivesse ficado em cima. É o caminho
    /// da sonda: o teste de pressão longa precisa do tempo sem esperar o tempo de verdade.
    pub fn envelhecer_pressao(&mut self, segundos: f64) {
        if let Some(at) = self.pressed_at
            && let Some(mais_velho) = at.checked_sub(Duration::from_secs_f64(segundos))
        {
            self.pressed_at = Some(mais_velho);
        }
    }
}

/// Quantas linhas a suspensa mostra de uma vez: o teto, ou a coluna inteira quando ela
/// é menor que o teto. É a mesma conta da pintura e da contagem de rolagem.
pub fn linhas_da_suspensa(total: usize) -> usize {
    total.min(POPUP_TETO_LINHAS)
}

/// Quantas linhas inteiras cabem numa altura de suspensa. A caixa é cortada pela janela,
/// então a altura pode não ser múltipla da linha — a linha pela metade não conta como
/// inteira, mas continua pintada e cortada pelo recorte.
pub fn linhas_na_altura(altura: f32) -> usize {
    (altura / POPUP_ROW).floor().max(0.0) as usize
}

/// Até onde a suspensa rola, em pixels: a coluna inteira menos o teto que já cabe na
/// caixa. Coluna que cabe toda não rola.
pub fn fundo_da_suspensa(total: usize, altura: f32) -> f32 {
    (total as f32 * POPUP_ROW - altura).max(0.0)
}

/// A fatia de linhas que a suspensa pinta: `(primeira, quantas)`. A janela visível é
/// `rolagem..rolagem+altura`, então pintar só as linhas inteiras deixaria uma faixa em
/// branco no pé da caixa enquanto ela rola fora do passo da linha — a linha cortada é
/// pintada e o recorte da caixa é que a aparata.
pub fn fatia_da_suspensa(total: usize, rolagem: f32, altura: f32) -> (usize, usize) {
    if total == 0 || altura <= 0.0 {
        return (0, 0);
    }
    let primeira = (rolagem / POPUP_ROW).floor().max(0.0) as usize;
    if primeira >= total {
        return (total, 0);
    }
    let ultima = (((rolagem + altura) / POPUP_ROW).ceil() as usize).saturating_sub(1);
    let cabem = ultima.saturating_sub(primeira) + 1;
    (primeira, cabem.min(total - primeira))
}

pub fn interactive(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Button
            | WidgetKind::CheckBox
            | WidgetKind::RadioButton
            | WidgetKind::Switch
            | WidgetKind::TextInput
            | WidgetKind::ComboBox
            | WidgetKind::ListView
            | WidgetKind::Slider
            // O `PageControl` recebe o mouse por causa da tira: é clicando numa aba que a
            // página vira. O corpo do controle não faz nada com o clique.
            | WidgetKind::PageControl
    )
}

/// Retângulo da lista suspensa de um ComboBox: abaixo da caixa, como no Delphi, ou acima
/// dela quando embaixo não cabe a lista inteira. `janela` é a área da tela (`rects[0]`) e
/// a suspensa nunca sai dela — sem espaço dos dois lados, é cortada no lado que tem mais.
/// `total` é a contagem de opções, não a coluna materializada: o teto de linhas vale e o
/// resto é rolado.
pub fn popup_rect(caixa: &RectF, total: usize, janela: RectF) -> RectF {
    let desejada = POPUP_ROW * linhas_da_suspensa(total) as f32;
    let embaixo = (janela.bottom() - caixa.bottom()).max(0.0);
    let em_cima = (caixa.y - janela.y).max(0.0);
    // Abaixo tem preferência; acima só quando a lista inteira não cabe embaixo.
    let abre_embaixo = embaixo >= desejada || embaixo >= em_cima;
    let altura = desejada.min(embaixo.max(em_cima));
    let y = if abre_embaixo {
        caixa.bottom()
    } else {
        caixa.y - altura
    };
    RectF::new(caixa.x, y, caixa.width, altura)
}

/// Topmost widget interativo sob o ponto: filhos vêm depois do pai no
/// `flatten`, então a varredura reversa prioriza o que foi pintado por cima.
/// Quem recebe o mouse e o Tab: um componente apagado (`enabled = false`) não
/// responde — é o comportamento do controle desabilitado no Delphi.
pub fn pode_interagir(widget: &Widget) -> bool {
    interactive(widget.kind) && widget.props.enabled
}

/// O que a tela mostra, um por componente na ordem de `flatten`. Um `PageControl` põe na frente
/// a aba que o estado dele marca; o conteúdo das outras continua na árvore — com retângulo, com
/// índice, fora da tela. Sem esta máscara, um botão escondido atrás de outra aba receberia o
/// clique de quem vê outra coisa, e o Tab visitaria formulário que ninguém enxerga.
///
/// A aba em si fica `true`: ela é a peça que o teclado alcança para virar página. O que se
/// esconde são os filhos dela.
pub fn na_tela(widgets: &[&Widget], app: &App) -> Vec<bool> {
    let mut out = vec![true; widgets.len()];
    if !out.is_empty() {
        marcar(widgets, app, 0, false, &mut out);
    }
    out
}

fn marcar(widgets: &[&Widget], app: &App, index: usize, herdado: bool, out: &mut Vec<bool>) {
    out[index] = !herdado;
    let widget = widgets[index];
    let ativa = aba_da_frente(widget, app);
    let mut cursor = index + 1;
    for ordem in 0..widget.children.len() {
        // Fora da aba da frente, o conteúdo some — e some junto com os netos dele.
        let escondida = herdado || ativa.is_some_and(|ativa| ativa != ordem);
        marcar(widgets, app, cursor, escondida, out);
        cursor += contando(widgets, cursor);
    }
}

/// Qual aba do controle está na frente, ou `None` se ele não é um `PageControl`. É o estado do
/// app (o que o clique e o teclado mudam) com o valor do desenho por trás.
pub fn aba_da_frente(widget: &Widget, app: &App) -> Option<usize> {
    if widget.kind != WidgetKind::PageControl {
        return None;
    }
    let total = widget.children.len();
    let escolhida = app
        .state
        .get(&widget.name)
        .map_or(widget.props.selected, |state| state.selected);
    // Índice fora da faixa é arquivo escrito à mão: a última aba segura a tela em vez de deixar
    // o controle sem página nenhuma.
    Some(escolhida.min(total.saturating_sub(1)))
}

/// Quantos componentes o achatamento gasta com um widget e seus descendentes — é assim que se
/// anda na árvore a partir da lista plana, que vem em pré-ordem.
fn contando(widgets: &[&Widget], index: usize) -> usize {
    let mut total = 1;
    for _ in 0..widgets[index].children.len() {
        total += contando(widgets, index + total);
    }
    total
}

/// Os retângulos das abas de um `PageControl`, na ordem dos filhos. Fora do controle, lista vazia.
pub fn abas_do(widget: &Widget, rect: RectF) -> Vec<RectF> {
    if widget.kind != WidgetKind::PageControl {
        return Vec::new();
    }
    let rotulos: Vec<String> = widget
        .children
        .iter()
        .map(|aba| aba.props.caption.clone())
        .collect();
    crate::layout::rects_das_abas(
        RectF::new(rect.x, rect.y, rect.width, crate::layout::ABA_ALTURA),
        &rotulos,
    )
}

/// A aba tocada num `PageControl`, pelo ponto do clique. `None` é o corpo do controle: ali o
/// clique não tem o que fazer.
pub fn aba_no_ponto(widget: &Widget, rect: RectF, point: (f32, f32)) -> Option<usize> {
    abas_do(widget, rect)
        .into_iter()
        .position(|aba| aba.width > 0.0 && aba.contains(point.0, point.1))
}

pub fn hit_test(
    widgets: &[&Widget],
    rects: &[RectF],
    mostra: &[bool],
    point: (f32, f32),
) -> Option<usize> {
    widgets
        .iter()
        .enumerate()
        .rev()
        .find(|(index, widget)| {
            pode_interagir(widget)
                && mostra.get(*index).copied().unwrap_or(true)
                && rects[*index].contains(point.0, point.1)
        })
        .map(|(index, _)| index)
}

/// O componente tem o que rodar neste evento?
fn responde(widget: &Widget, event: &str) -> bool {
    widget.handlers.iter().any(|(name, _)| *name == event)
        || widget.acao.iter().any(|(name, _)| *name == event)
}

fn fire(widget: &Widget, event: &'static str, out: &mut Vec<Fired>, index: usize) {
    if responde(widget, event) {
        out.push(Fired {
            widget: index,
            event,
        });
    }
}

fn text_length(widget: &Widget, app: &App) -> usize {
    app.state
        .get(&widget.name)
        .map_or(widget.props.text.len(), |s| s.text.len())
}

fn char_index_to_byte(text: &str, caret: usize) -> usize {
    text.chars().take(caret).map(|c| c.len_utf8()).sum()
}

/// Esta aba é a que está na frente do controle? `None` para quem não é aba de um `PageControl`.
/// É a conta que põe o estado `Selected` na árvore da plataforma — sem ela, quem não vê a tela não
/// sabe qual página abriu.
pub fn aba_na_frente(widgets: &[&Widget], pais: &[usize], index: usize, app: &App) -> Option<bool> {
    let aba = widgets.get(index)?;
    if aba.kind != WidgetKind::TabPage {
        return None;
    }
    let controle = pais.get(index).copied()?;
    if controle == usize::MAX || widgets[controle].kind != WidgetKind::PageControl {
        return None;
    }
    let pai = widgets[controle];
    let ordem = pai
        .children
        .iter()
        .position(|filho| std::ptr::eq(filho, *aba))?;
    Some(aba_da_frente(pai, app) == Some(ordem))
}

/// Enter no controle de abas focado: a próxima página vem para a frente e o `onChange` dispara, o
/// mesmo caminho do clique na tira. É o `Ctrl+Tab` do Delphi na tecla que alguém sem mouse
/// experimenta. `reverse` é o Shift+Tab dele.
pub fn virar_pagina_ao_lado(
    widgets: &[&Widget],
    app: &mut App,
    index: usize,
    reverse: bool,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let controle = widgets[index];
    if controle.kind != WidgetKind::PageControl {
        return fired;
    }
    let total = controle.children.len();
    if total == 0 {
        return fired;
    }
    let atual = aba_da_frente(controle, app).unwrap_or(0);
    let proxima = if reverse {
        (atual + total - 1) % total
    } else {
        (atual + 1) % total
    };
    let state = app.state.entry(controle.name.clone()).or_default();
    if state.selected == proxima {
        return fired;
    }
    state.selected = proxima;
    fire(controle, EVENT_ON_CHANGE, &mut fired, index);
    fired
}

/// Clique em componente editável rouba o foco do anterior (onBlur/onFocus).
pub fn pointer_down(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    app: &mut App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    // Popup aberto tem prioridade: linha seleciona, fora dele fecha.
    if let Some(combo) = inter.combo_open.take() {
        let widget = widgets[combo];
        let total = crate::app::contagem_da_caixa(widget, app);
        let popup = popup_rect(&rects[combo], total, rects[0]);
        if total > 0 && popup.contains(point.0, point.1) {
            // A linha escolhida é o índice da coluna, não o da fatia pintada: com a
            // suspensa rolada o clique cai onde a opção está desenhada, e somar a
            // rolagem devolve o índice verdadeiro.
            let rolagem = inter
                .combo_scroll
                .min(fundo_da_suspensa(total, popup.height));
            let row = (((point.1 - popup.y + rolagem) / POPUP_ROW) as usize).min(total - 1);
            let mudou = if widget.bind.is_some() {
                crate::app::escolher_opcao(widget, app, row)
            } else {
                let state = app.state.entry(widget.name.clone()).or_default();
                if state.selected == row {
                    false
                } else {
                    state.selected = row;
                    true
                }
            };
            if mudou {
                fire(widget, EVENT_ON_CHANGE, &mut fired, combo);
            }
            return fired;
        }
    }
    let mostra = na_tela(widgets, app);
    let hit = hit_test(widgets, rects, &mostra, point);
    if let Some(index) = hit {
        let widget = widgets[index];
        if widget.kind == WidgetKind::PageControl {
            // A tira é o alvo: aba tocada é aba na frente. No corpo do controle o clique não tem
            // o que fazer, e não vira pressed nem blur — a página continua mandando.
            let Some(ordem) = aba_no_ponto(widget, rects[index], point) else {
                return fired;
            };
            let state = app.state.entry(widget.name.clone()).or_default();
            if state.selected == ordem {
                return fired;
            }
            state.selected = ordem;
            fire(widget, EVENT_ON_CHANGE, &mut fired, index);
            return fired;
        }
        if widget.kind == WidgetKind::ComboBox {
            inter.combo_open = Some(index);
            inter.combo_scroll = 0.0;
            return fired;
        }
        if widget.kind == WidgetKind::TextInput {
            if inter.focused != Some(index) {
                if let Some(previous) = inter.focused {
                    fire(widgets[previous], EVENT_ON_BLUR, &mut fired, previous);
                }
                inter.focused = Some(index);
                inter.caret = text_length(widget, app);
                fire(widget, EVENT_ON_FOCUS, &mut fired, index);
            }
            inter.selection = None;
            inter.anchor = inter.caret;
            inter.text_drag = Some(index);
            return fired;
        }
        inter.pressed = Some(index);
        inter.pressed_at = Some(Instant::now());
        if widget.kind == WidgetKind::Slider {
            inter.slider_drag = Some(index);
        }
    } else if let Some(previous) = inter.focused {
        inter.focused = None;
        inter.selection = None;
        fire(widgets[previous], EVENT_ON_BLUR, &mut fired, previous);
    }
    fired
}

pub fn pointer_up(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    parents: &[usize],
    app: &mut App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let mostra = na_tela(widgets, app);
    let released = inter.pressed.take();
    let dedos = inter.pressed_at.map(|at| at.elapsed().as_secs_f64());
    inter.pressed_at = None;
    inter.slider_drag = None;
    inter.text_drag = None;
    let Some(index) = released else { return fired };
    if hit_test(widgets, rects, &mostra, point) != Some(index) {
        return fired;
    }
    let widget = widgets[index];
    match widget.kind {
        // O dedo que ficou meio segundo em cima de quem tem toque longo não quer um clique.
        // Disparar as duas no mesmo aperto obrigaria o autor a escrever um handler que se
        // pisa com o outro.
        WidgetKind::Button => {
            let demorou = dedos.is_some_and(|segundos| segundos >= PRESSAO_LONGA);
            let evento = if demorou && responde(widget, EVENT_ON_LONG_PRESS) {
                EVENT_ON_LONG_PRESS
            } else {
                EVENT_ON_CLICK
            };
            fire(widget, evento, &mut fired, index);
        }
        WidgetKind::CheckBox | WidgetKind::Switch => {
            let state = app.state.entry(widget.name.clone()).or_default();
            state.checked = !state.checked;
            fire(widget, EVENT_ON_CHANGE, &mut fired, index);
        }
        WidgetKind::RadioButton => {
            let state = app.state.entry(widget.name.clone()).or_default();
            if !state.checked {
                state.checked = true;
                fire(widget, EVENT_ON_CLICK, &mut fired, index);
                fire(widget, EVENT_ON_CHANGE, &mut fired, index);
            }
        }
        WidgetKind::ComboBox => {}
        WidgetKind::ListView => {
            // Linha de altura fixa, deslocada pela rolagem: o clique acerta a linha
            // que está na tela, não uma fatia elástica da caixa. Só a contagem é
            // pedida — a lista virtualizada não tem as linhas todas na memória.
            let total = crate::app::contagem_da_caixa(widget, app);
            let caixa = crate::scene::area_das_linhas(widget, rects[index]);
            let fundo = (total as f32 * crate::app::LINHA_DA_LISTA - caixa.height).max(0.0);
            let rolagem = inter.rolagem(index).min(fundo);
            let altura = crate::app::LINHA_DA_LISTA;
            let escolha = (point.1 - caixa.y + rolagem) / altura;
            let linha = if escolha < 0.0 {
                usize::MAX
            } else {
                escolha as usize
            };
            if linha < total {
                let mudou = if widget.bind.is_some() {
                    crate::app::escolher_opcao(widget, app, linha)
                } else {
                    let state = app.state.entry(widget.name.clone()).or_default();
                    if state.selected == linha {
                        false
                    } else {
                        state.selected = linha;
                        true
                    }
                };
                if mudou {
                    fire(widget, EVENT_ON_CHANGE, &mut fired, index);
                }
            }
        }
        _ => {}
    }
    // Mesmo container: marcar um RadioButton desmarca os irmãos.
    if widget.kind == WidgetKind::RadioButton {
        let group = parents[index];
        for (sibling, other) in widgets.iter().enumerate() {
            if sibling != index
                && parents[sibling] == group
                && other.kind == WidgetKind::RadioButton
                && let Some(state) = app.state.get_mut(&other.name)
            {
                state.checked = false;
            }
        }
    }
    fired
}

/// O dedo ficou parado em cima: quem tem toque longo responde já, e soltar depois não
/// clica. Quem chama é o relógio do dedo, que já esperou o tempo.
pub fn toque_longo(inter: &mut Interaction, widgets: &[&Widget]) -> Vec<Fired> {
    let mut fired = Vec::new();
    let Some(index) = inter.pressed else {
        return fired;
    };
    if widgets[index].kind == WidgetKind::Button && responde(widgets[index], EVENT_ON_LONG_PRESS) {
        inter.pressed = None;
        inter.pressed_at = None;
        fire(widgets[index], EVENT_ON_LONG_PRESS, &mut fired, index);
    }
    fired
}

/// Quem fica com o deslizar que começa em `inicio`: o componente mais de cima, sob o dedo,
/// que tenha o evento, ou uma Página de abas que ainda tem para onde virar (e aí vem junto
/// a aba). Na ponta das abas o gesto segue para quem está atrás, como no celular.
pub fn alvo_do_deslizar(
    widgets: &[&Widget],
    rects: &[RectF],
    app: &App,
    inicio: (f32, f32),
    lado: Lado,
) -> Option<(usize, Option<usize>)> {
    let mostra = na_tela(widgets, app);
    for index in (0..widgets.len()).rev() {
        let widget = widgets[index];
        if !mostra[index] || !widget.props.enabled || !rects[index].contains(inicio.0, inicio.1) {
            continue;
        }
        if responde(widget, evento_de_lado(lado)) {
            return Some((index, None));
        }
        let Some(atual) = aba_da_frente(widget, app) else {
            continue;
        };
        // Na tira o toque já escolheu a aba; deslizar ali não anda outra.
        if aba_no_ponto(widget, rects[index], inicio).is_some() {
            return None;
        }
        let proxima = match lado {
            Lado::Esquerda => (atual + 1).min(widget.children.len().saturating_sub(1)),
            Lado::Direita => atual.saturating_sub(1),
        };
        if proxima != atual {
            return Some((index, Some(proxima)));
        }
    }
    None
}

fn evento_de_lado(lado: Lado) -> &'static str {
    match lado {
        Lado::Esquerda => EVENT_ON_SWIPE_LEFT,
        Lado::Direita => EVENT_ON_SWIPE_RIGHT,
    }
}

/// O dedo deslizou: dispara o evento de quem ficou com o gesto, ou vira a aba.
pub fn deslizou(
    widgets: &[&Widget],
    rects: &[RectF],
    app: &mut App,
    inicio: (f32, f32),
    lado: Lado,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    match alvo_do_deslizar(widgets, rects, app, inicio, lado) {
        Some((index, None)) => fire(widgets[index], evento_de_lado(lado), &mut fired, index),
        Some((index, Some(aba))) => {
            let widget = widgets[index];
            app.state.entry(widget.name.clone()).or_default().selected = aba;
            fire(widget, EVENT_ON_CHANGE, &mut fired, index);
        }
        None => {}
    }
    fired
}

pub fn pointer_move(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    app: &mut App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    inter.hovered = hit_test(widgets, rects, &na_tela(widgets, app), point);
    if let Some(index) = inter.slider_drag {
        let widget = widgets[index];
        let rect = rects[index];
        let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
        let track = (rect.width - 16.0).max(1.0);
        let ratio = ((point.0 - rect.x - 8.0) / track).clamp(0.0, 1.0);
        let value = widget.props.min + ratio as f64 * span;
        let state = app.state.entry(widget.name.clone()).or_default();
        if (state.value - value).abs() > f64::EPSILON {
            state.value = value;
            fire(widget, EVENT_ON_CHANGE, &mut fired, index);
        }
    }
    fired
}

/// Roda do mouse: rola a suspensa aberta do ComboBox quando o cursor está sobre ela,
/// ou o scroll do ScrollView — ou o deslocamento das linhas de um ListView — mais
/// profundo sob o cursor, e dispara `onScroll` nele. `rects` são os retângulos sem
/// scroll; o bool diz se algo deslocou.
pub fn wheel(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    parents: &[usize],
    app: &App,
    point: (f32, f32),
    delta: f32,
) -> (bool, Vec<Fired>) {
    let mut fired = Vec::new();
    // Suspensa aberta tem prioridade sobre o que está por baixo: a roda rola as opções
    // dela enquanto o cursor está sobre a caixa. Sem isto, uma caixa ligada a uma fonte
    // grande abriria um teto de dez linhas e o resto ficaria fora de alcance.
    if let Some(combo) = inter.combo_open {
        let total = crate::app::contagem_da_caixa(widgets[combo], app);
        let popup = popup_rect(&rects[combo], total, rects[0]);
        if popup.contains(point.0, point.1) {
            let current = inter.combo_scroll;
            let updated = (current + delta).clamp(0.0, fundo_da_suspensa(total, popup.height));
            if (updated - current).abs() <= f32::EPSILON {
                return (false, fired);
            }
            inter.combo_scroll = updated;
            fire(widgets[combo], EVENT_ON_SCROLL, &mut fired, combo);
            return (true, fired);
        }
    }
    let mostra = na_tela(widgets, app);
    let target = widgets
        .iter()
        .enumerate()
        .rev()
        .find(|(index, widget)| {
            matches!(widget.kind, WidgetKind::ScrollView | WidgetKind::ListView)
                && mostra[*index]
                && rects[*index].contains(point.0, point.1)
        })
        .map(|(index, _)| index);
    let Some(index) = target else {
        return (false, fired);
    };
    let max_scroll = if widgets[index].kind == WidgetKind::ListView {
        // A lista não tem filhos para medir: o conteúdo são as linhas dela, e a
        // contagem basta — materializar a coluna inteira só para rolar seria o
        // trabalho que a virtualização veio evitar.
        let linhas = crate::app::contagem_da_caixa(widgets[index], app) as f32;
        let caixa = crate::scene::area_das_linhas(widgets[index], rects[index]);
        (linhas * crate::app::LINHA_DA_LISTA - caixa.height).max(0.0)
    } else {
        let extent = widgets
            .iter()
            .enumerate()
            .filter(|(child, _)| {
                let mut cursor = parents[*child];
                while cursor != usize::MAX {
                    if cursor == index {
                        return true;
                    }
                    cursor = parents[cursor];
                }
                false
            })
            .map(|(child, _)| rects[child].bottom())
            .fold(rects[index].y, f32::max)
            - rects[index].y;
        (extent - rects[index].height).max(0.0)
    };
    let current = inter.rolagem(index);
    let updated = (current + delta).clamp(0.0, max_scroll);
    if (updated - current).abs() <= f32::EPSILON {
        return (false, fired);
    }
    inter.andar(index, updated);
    fire(widgets[index], EVENT_ON_SCROLL, &mut fired, index);
    (true, fired)
}

/// Tab/Shift+Tab move o foco pela ordem que o autor escreveu: `layout.tab_order` troca os
/// irmãos, e quem não escreveu nada fica na ordem de pintura. É o `TabOrder` do Delphi — a
/// mesma conta que a prancheta do IDE numera e que a árvore de acessibilidade anuncia.
pub fn tab_focus(inter: &mut Interaction, root: &Widget, app: &App, reverse: bool) -> Vec<Fired> {
    let mut fired = Vec::new();
    let mut widgets: Vec<&Widget> = Vec::new();
    crate::layout::flatten(root, &mut widgets);
    let mostra = na_tela(&widgets, app);
    let targets: Vec<usize> = crate::layout::percurso_do_tab(root)
        .into_iter()
        .filter(|index| pode_interagir(widgets[*index]) && mostra[*index])
        .collect();
    let Some(&first) = targets.first() else {
        return fired;
    };
    let position = inter
        .focused
        .and_then(|focused| targets.iter().position(|index| *index == focused));
    let next = match position {
        None => first,
        Some(position) => {
            let step = if reverse { targets.len() - 1 } else { 1 };
            targets[(position + step) % targets.len()]
        }
    };
    if let Some(previous) = inter.focused.replace(next)
        && previous != next
    {
        fire(widgets[previous], EVENT_ON_BLUR, &mut fired, previous);
    }
    inter.caret = text_length(widgets[next], app);
    inter.selection = None;
    inter.anchor = inter.caret;
    fire(widgets[next], EVENT_ON_FOCUS, &mut fired, next);
    fired
}

fn replace_selection(app: &mut App, widget: &Widget, inter: &Interaction, text: &str) -> usize {
    let state = app.state.entry(widget.name.clone()).or_default();
    if let Some((start, end)) = inter.selection {
        let (start, end) = (start.min(end), end.max(start));
        let mut updated = state.text.clone();
        updated.replace_range(start..end, text);
        state.text = updated;
        start + text.chars().count()
    } else {
        let mut updated = state.text.clone();
        let byte = char_index_to_byte(&state.text, inter.caret);
        updated.insert_str(byte, text);
        state.text = updated;
        inter.caret + text.chars().count()
    }
}

pub fn type_text(
    app: &mut App,
    widget: &Widget,
    inter: &mut Interaction,
    index: usize,
    text: &str,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    inter.caret = replace_selection(app, widget, inter, text);
    inter.selection = None;
    fire(widget, EVENT_ON_CHANGE, &mut fired, index);
    fired
}

pub fn backspace(
    app: &mut App,
    widget: &Widget,
    inter: &mut Interaction,
    index: usize,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let state = app.state.entry(widget.name.clone()).or_default();
    if let Some((start, end)) = inter.selection {
        let (start, end) = (start.min(end), end.max(start));
        let mut updated = state.text.clone();
        updated.replace_range(start..end, "");
        state.text = updated;
        inter.caret = start;
        inter.selection = None;
    } else if inter.caret > 0 {
        let mut updated = state.text.clone();
        updated.replace_range(
            char_index_to_byte(&state.text, inter.caret - 1)
                ..char_index_to_byte(&state.text, inter.caret),
            "",
        );
        state.text = updated;
        inter.caret -= 1;
    } else {
        return fired;
    }
    fire(widget, EVENT_ON_CHANGE, &mut fired, index);
    fired
}

pub fn delete_forward(
    app: &mut App,
    widget: &Widget,
    inter: &mut Interaction,
    index: usize,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let state = app.state.entry(widget.name.clone()).or_default();
    if let Some((start, end)) = inter.selection {
        let (start, end) = (start.min(end), end.max(start));
        let mut updated = state.text.clone();
        updated.replace_range(start..end, "");
        state.text = updated;
        inter.caret = start;
        inter.selection = None;
    } else if inter.caret < state.text.chars().count() {
        let mut updated = state.text.clone();
        let from = char_index_to_byte(&state.text, inter.caret);
        updated.replace_range(from..char_index_to_byte(&state.text, inter.caret + 1), "");
        state.text = updated;
    } else {
        return fired;
    }
    fire(widget, EVENT_ON_CHANGE, &mut fired, index);
    fired
}

/// `delta` em caracteres; `extend` transforma o movimento em seleção.
pub fn move_caret(widget: &Widget, app: &App, inter: &mut Interaction, delta: isize, extend: bool) {
    let length = text_length(widget, app) as isize;
    let anchor = inter
        .selection
        .map_or(inter.caret as isize, |(start, end)| start.min(end) as isize);
    let target = (inter.caret as isize + delta).clamp(0, length) as usize;
    inter.caret = target;
    inter.selection = if extend {
        Some((anchor as usize, target))
    } else {
        None
    };
}

/// Remove o foco do componente atual, disparando onBlur.
pub fn blur(inter: &mut Interaction, widgets: &[&Widget]) -> Vec<Fired> {
    let mut fired = Vec::new();
    if let Some(previous) = inter.focused.take() {
        inter.selection = None;
        fire(widgets[previous], EVENT_ON_BLUR, &mut fired, previous);
    }
    fired
}

/// Enter no componente focado. No controle de abas é virar a página, no campo é o submit, noutro
/// controle não é nada. A janela e a prancheta chamam esta função — separá-las em duas regras é
/// como o teste passaria numa tecla que o app não trata.
pub fn enter(widgets: &[&Widget], app: &mut App, index: usize) -> Vec<Fired> {
    let widget = widgets[index];
    if widget.kind == WidgetKind::PageControl {
        return virar_pagina_ao_lado(widgets, app, index, false);
    }
    submit(widget, index)
}

/// O controle de abas que é `index` ou o contém, o de dentro primeiro. A lista vem em pré-ordem:
/// um ancestral é quem, contado o seu ramo inteiro, ainda alcança o índice.
fn controle_de_abas_de(widgets: &[&Widget], index: usize) -> Option<usize> {
    (0..=index).rev().find(|&casa| {
        widgets[casa].kind == WidgetKind::PageControl && casa + contando(widgets, casa) > index
    })
}

/// O Tab com Ctrl é da tira, os demais casos são do foco. A tecla tem dois donos, então um lugar
/// só decide qual deles atende: a janela, a sonda e qualquer outra boca chamam esta função.
pub fn tecla_tab(
    inter: &mut Interaction,
    root: &Widget,
    app: &mut App,
    ctrl: bool,
    shift: bool,
) -> Vec<Fired> {
    if ctrl {
        let mut widgets = Vec::new();
        crate::layout::flatten(root, &mut widgets);
        if let Some(focado) = inter.focused
            && let Some(controle) = controle_de_abas_de(&widgets, focado)
        {
            let mut fired = Vec::new();
            if controle != focado {
                // O que tinha o foco vai para trás da aba: o foco sobe para a tira.
                inter.focused = Some(controle);
                inter.caret = 0;
                inter.anchor = 0;
                inter.selection = None;
                fire(widgets[focado], EVENT_ON_BLUR, &mut fired, focado);
                fire(widgets[controle], EVENT_ON_FOCUS, &mut fired, controle);
            }
            fired.extend(virar_pagina_ao_lado(&widgets, app, controle, shift));
            return fired;
        }
    }
    tab_focus(inter, root, app, shift)
}

pub fn submit(widget: &Widget, index: usize) -> Vec<Fired> {
    let mut fired = Vec::new();
    fire(widget, EVENT_ON_SUBMIT, &mut fired, index);
    fired
}

/// Trecho selecionado do texto do componente (para copiar/cortar).
pub fn selected_text(app: &App, widget: &Widget, inter: &Interaction) -> Option<String> {
    let (start, end) = inter.selection?;
    let (start, end) = (start.min(end), end.max(start));
    if start == end {
        return None;
    }
    let text = app.state.get(&widget.name).map(|s| s.text.clone())?;
    let from = char_index_to_byte(&text, start);
    let to = char_index_to_byte(&text, end);
    Some(text[from..to].to_string())
}

/// Remove a seleção atual sem inserir nada; devolve true se alterou.
pub fn delete_selection(app: &mut App, widget: &Widget, inter: &mut Interaction) -> bool {
    let Some((start, end)) = inter.selection else {
        return false;
    };
    let (start, end) = (start.min(end), end.max(start));
    let state = app.state.entry(widget.name.clone()).or_default();
    let from = char_index_to_byte(&state.text, start);
    let to = char_index_to_byte(&state.text, end);
    let mut updated = state.text.clone();
    updated.replace_range(from..to, "");
    state.text = updated;
    inter.caret = start;
    inter.selection = None;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::Widget;
    use std::collections::HashMap;

    fn noop_handler(_app: &mut App) {}

    fn tres_clientes() -> crate::data::Dataset {
        use aether_core::{DataValue, FieldType};
        crate::data::Dataset::novo("pedido")
            .coluna("cliente", FieldType::Texto)
            .linha(vec![DataValue::texto("Ana")])
            .linha(vec![DataValue::texto("Bruno")])
            .linha(vec![DataValue::texto("Caio")])
    }

    #[test]
    fn deslizar_troca_a_aba_e_para_nas_pontas() {
        let abas = Widget::page_control("Abas")
            .rect(0.0, 0.0, 300.0, 200.0)
            .on_change(noop_handler)
            .children(vec![Widget::tab_page("Um"), Widget::tab_page("Dois")]);
        let um = Widget::tab_page("Um");
        let dois = Widget::tab_page("Dois");
        let widgets = [&abas, &um, &dois];
        let rects = vec![RectF::new(0.0, 0.0, 300.0, 200.0); 3];
        let mut app = App::new(HashMap::new());
        let meio = (150.0, 100.0);

        // Na primeira, deslizar para a direita não dá a volta.
        assert!(deslizou(&widgets, &rects, &mut app, meio, Lado::Direita).is_empty());
        let fired = deslizou(&widgets, &rects, &mut app, meio, Lado::Esquerda);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(aba_da_frente(&abas, &app), Some(1));
        assert!(deslizou(&widgets, &rects, &mut app, meio, Lado::Esquerda).is_empty());
        deslizou(&widgets, &rects, &mut app, meio, Lado::Direita);
        assert_eq!(aba_da_frente(&abas, &app), Some(0));

        // Na ponta, o gesto passa para quem está atrás das abas.
        let tela = Widget::container("Tela").on_swipe_right(noop_handler);
        let com_tela = [&tela, &abas, &um, &dois];
        let rects = vec![RectF::new(0.0, 0.0, 300.0, 200.0); 4];
        let fired = deslizou(&com_tela, &rects, &mut app, meio, Lado::Direita);
        assert_eq!((fired[0].widget, fired[0].event), (0, EVENT_ON_SWIPE_RIGHT));
    }

    #[test]
    fn o_deslizar_sobe_ate_quem_responde() {
        let tela = Widget::container("Tela")
            .on_swipe_left(noop_handler)
            .children(vec![Widget::button("Ok")]);
        let botao = Widget::button("Ok").on_click(noop_handler);
        let widgets = [&tela, &botao];
        let rects = vec![
            RectF::new(0.0, 0.0, 300.0, 300.0),
            RectF::new(10.0, 10.0, 80.0, 40.0),
        ];
        let mut app = App::new(HashMap::new());
        let fired = deslizou(&widgets, &rects, &mut app, (20.0, 20.0), Lado::Esquerda);
        assert_eq!(fired.len(), 1);
        assert_eq!((fired[0].widget, fired[0].event), (0, EVENT_ON_SWIPE_LEFT));
        assert!(deslizou(&widgets, &rects, &mut app, (20.0, 20.0), Lado::Direita).is_empty());
    }

    #[test]
    fn o_toque_longo_responde_com_o_dedo_em_cima_so_para_quem_tem() {
        let com = Widget::button("Ok")
            .on_click(noop_handler)
            .on_long_press(noop_handler);
        let sem = Widget::button("Ok").on_click(noop_handler);
        let rects = vec![RectF::new(0.0, 0.0, 80.0, 30.0)];
        let mut app = App::new(HashMap::new());

        let mut inter = Interaction::default();
        pointer_down(&mut inter, &[&com], &rects, &mut app, (10.0, 10.0));
        let fired = toque_longo(&mut inter, &[&com]);
        assert_eq!(fired[0].event, EVENT_ON_LONG_PRESS);
        assert!(inter.pressed.is_none(), "o botão continuou afundado");

        // Quem não tem toque longo continua apertado, e soltar ainda é um clique.
        let mut inter = Interaction::default();
        pointer_down(&mut inter, &[&sem], &rects, &mut app, (10.0, 10.0));
        assert!(toque_longo(&mut inter, &[&sem]).is_empty());
        inter.envelhecer_pressao(PRESSAO_LONGA + 0.1);
        let fired = pointer_up(
            &mut inter,
            &[&sem],
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert_eq!(fired[0].event, EVENT_ON_CLICK);
    }

    #[test]
    fn hit_test_prefers_child_over_parent() {
        let child = Widget::button("Btn").rect(10.0, 10.0, 40.0, 20.0);
        let parent = Widget::container("Box").rect(0.0, 0.0, 100.0, 100.0);
        let widgets = [&parent, &child];
        let rects = vec![
            RectF::new(0.0, 0.0, 100.0, 100.0),
            RectF::new(10.0, 10.0, 40.0, 20.0),
        ];
        let mostra = vec![true; widgets.len()];
        assert_eq!(hit_test(&widgets, &rects, &mostra, (20.0, 15.0)), Some(1));
        assert_eq!(hit_test(&widgets, &rects, &mostra, (80.0, 80.0)), None);
    }

    #[test]
    fn text_input_focus_fires_focus_then_blur() {
        let input = Widget::text_input("Edit")
            .rect(0.0, 0.0, 100.0, 30.0)
            .on_focus(noop_handler)
            .on_blur(noop_handler);
        let widgets = [&input];
        let rects = vec![RectF::new(0.0, 0.0, 100.0, 30.0)];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_FOCUS);
        assert_eq!(inter.focused, Some(0));
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (500.0, 500.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_BLUR);
        assert_eq!(inter.focused, None);
    }

    #[test]
    fn button_click_fires_on_click_only_on_release() {
        let button = Widget::button("Ok")
            .rect(0.0, 0.0, 80.0, 30.0)
            .on_click(noop_handler);
        let widgets = [&button];
        let rects = vec![RectF::new(0.0, 0.0, 80.0, 30.0)];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert!(fired.is_empty());
        assert_eq!(inter.pressed, Some(0));
        let fired = pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (700.0, 700.0),
        );
        assert!(fired.is_empty());
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert!(fired.is_empty());
        let fired = pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CLICK);
    }

    /// Apertar e soltar na hora é clique. O dedo que fica meio segundo em cima é pressão longa,
    /// e só ela: disparar as duas no mesmo aperto obrigaria o autor a escrever um handler que se
    /// pisa com o vizinho.
    #[test]
    fn o_dedo_que_fica_dispara_pressao_longa_no_lugar_do_clique() {
        let button = Widget::button("Ok")
            .rect(0.0, 0.0, 80.0, 30.0)
            .on_click(noop_handler)
            .on_long_press(noop_handler);
        let widgets = [&button];
        let rects = vec![RectF::new(0.0, 0.0, 80.0, 30.0)];
        let mut app = App::new(HashMap::new());

        let mut inter = Interaction::default();
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert!(inter.pressed_at.is_some(), "o aperto não registrou a hora");
        let fired = pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CLICK, "toque rápido virou longo");
        assert!(
            inter.pressed_at.is_none(),
            "a soltura esqueceu o instante da pressão"
        );

        let mut inter = Interaction::default();
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        inter.envelhecer_pressao(PRESSAO_LONGA + 0.1);
        let fired = pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_LONG_PRESS);

        // O gesto longo não inventa clique em quem só tem pressão longa.
        let mut so_longo = Interaction::default();
        let button_sem_clique = Widget::button("Só")
            .rect(0.0, 0.0, 80.0, 30.0)
            .on_long_press(noop_handler);
        let sem_clique = [&button_sem_clique];
        pointer_down(&mut so_longo, &sem_clique, &rects, &mut app, (10.0, 10.0));
        let fired = pointer_up(
            &mut so_longo,
            &sem_clique,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert!(
            fired.is_empty(),
            "toque rápido disparou o gesto longo de quem só segura"
        );
    }

    #[test]
    fn check_box_toggles_and_fires_change() {
        let check = Widget::check_box("Agree")
            .rect(0.0, 0.0, 120.0, 24.0)
            .on_change(noop_handler);
        let widgets = [&check];
        let rects = vec![RectF::new(0.0, 0.0, 120.0, 24.0)];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        let fired = pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert!(app.checked("Agree").unwrap());
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        pointer_up(
            &mut inter,
            &widgets,
            &rects,
            &[usize::MAX],
            &mut app,
            (10.0, 10.0),
        );
        assert!(!app.checked("Agree").unwrap());
    }

    #[test]
    fn typing_inserts_at_caret_and_fires_change() {
        let input = Widget::text_input("Edit").rect(0.0, 0.0, 100.0, 30.0);
        let widgets = [&input];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        inter.focused = Some(0);
        type_text(&mut app, widgets[0], &mut inter, 0, "abc");
        assert_eq!(app.text("Edit"), Some("abc"));
        move_caret(widgets[0], &app, &mut inter, -1, false);
        type_text(&mut app, widgets[0], &mut inter, 0, "X");
        assert_eq!(app.text("Edit"), Some("abXc"));
        backspace(&mut app, widgets[0], &mut inter, 0);
        assert_eq!(app.text("Edit"), Some("abc"));
    }

    #[test]
    fn selection_is_replaced_by_typing() {
        let input = Widget::text_input("Edit").rect(0.0, 0.0, 100.0, 30.0);
        let widgets = [&input];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        app.set_text("Edit", "hello");
        inter.focused = Some(0);
        inter.caret = 5;
        move_caret(widgets[0], &app, &mut inter, -3, true);
        type_text(&mut app, widgets[0], &mut inter, 0, "HE");
        assert_eq!(app.text("Edit"), Some("heHE"));
        move_caret(widgets[0], &app, &mut inter, -2, true);
        delete_forward(&mut app, widgets[0], &mut inter, 0);
        assert_eq!(app.text("Edit"), Some("he"));
    }

    #[test]
    fn slider_drag_updates_value() {
        let slider = Widget::slider("Vol")
            .rect(0.0, 0.0, 100.0, 20.0)
            .range(0.0, 100.0)
            .on_change(noop_handler);
        let widgets = [&slider];
        let rects = vec![RectF::new(0.0, 0.0, 100.0, 20.0)];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        let fired = pointer_move(&mut inter, &widgets, &rects, &mut app, (50.0, 10.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert!((app.value("Vol").unwrap() - 50.0).abs() < 0.001);
    }

    #[test]
    fn radio_group_unchecks_siblings() {
        let first = Widget::radio_button("A").rect(10.0, 10.0, 80.0, 24.0);
        let second = Widget::radio_button("B").rect(10.0, 40.0, 80.0, 24.0);
        let root = Widget::container("Box")
            .rect(0.0, 0.0, 200.0, 100.0)
            .children(vec![first, second]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let parents = crate::layout::parents_of(&root);
        let rects = vec![
            RectF::new(0.0, 0.0, 200.0, 100.0),
            RectF::new(10.0, 10.0, 80.0, 24.0),
            RectF::new(10.0, 40.0, 80.0, 24.0),
        ];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        pointer_down(&mut inter, &flat, &rects, &mut app, (20.0, 20.0));
        pointer_up(&mut inter, &flat, &rects, &parents, &mut app, (20.0, 20.0));
        assert!(app.checked("A").unwrap());
        pointer_down(&mut inter, &flat, &rects, &mut app, (20.0, 50.0));
        pointer_up(&mut inter, &flat, &rects, &parents, &mut app, (20.0, 50.0));
        assert!(!app.checked("A").unwrap());
        assert!(app.checked("B").unwrap());
    }

    #[test]
    fn combo_popup_selects_row_and_closes() {
        let combo = Widget::combo_box("Cor")
            .rect(20.0, 20.0, 120.0, 30.0)
            .items(&["Um", "Dois", "Tres"])
            .on_change(noop_handler);
        let tela = Widget::container("Tela").rect(0.0, 0.0, 400.0, 400.0);
        let widgets = [&tela, &combo];
        let rects = vec![
            RectF::new(0.0, 0.0, 400.0, 400.0),
            RectF::new(20.0, 20.0, 120.0, 30.0),
        ];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (30.0, 30.0));
        assert!(fired.is_empty());
        assert_eq!(inter.combo_open, Some(1));
        // Linha 2 do popup: y = 50 + 28*2 + 4 = 110.
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (30.0, 110.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].widget, 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(app.selected("Cor"), Some(2));
        assert_eq!(inter.combo_open, None);
        // Clique fora fecha sem alterar.
        pointer_down(&mut inter, &widgets, &rects, &mut app, (30.0, 30.0));
        assert_eq!(inter.combo_open, Some(1));
        pointer_down(&mut inter, &widgets, &rects, &mut app, (390.0, 390.0));
        assert_eq!(inter.combo_open, None);
        assert_eq!(app.selected("Cor"), Some(2));
    }

    #[test]
    fn a_suspensa_tem_teto_e_a_roda_rola_o_que_passa_dele() {
        let combo = Widget::combo_box("Cliente")
            .rect(0.0, 0.0, 160.0, 30.0)
            .on_change(noop_handler)
            .on_scroll(noop_handler)
            .bind("pedido", "cliente");
        let tela = Widget::container("Tela").rect(0.0, 0.0, 400.0, 400.0);
        let widgets = [&tela, &combo];
        let rects = vec![
            RectF::new(0.0, 0.0, 400.0, 400.0),
            RectF::new(0.0, 0.0, 160.0, 30.0),
        ];
        let parents = vec![usize::MAX, 0];
        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), clientes_grandes());
        let mut inter = Interaction::default();

        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(inter.combo_open, Some(1));
        let total = crate::app::contagem_da_caixa(&combo, &app);
        assert_eq!(total, 5_000);
        let popup = popup_rect(&rects[1], total, rects[0]);
        assert_eq!(
            popup.height,
            POPUP_ROW * POPUP_TETO_LINHAS as f32,
            "5.000 opções não podem fazer uma suspensa de {:.0} px",
            5_000.0 * POPUP_ROW
        );

        // A roda sobre a suspensa rola até o fim da coluna e dispara onScroll nela.
        let meio = (popup.x + popup.width / 2.0, popup.y + popup.height / 2.0);
        let (moved, fired) = wheel(
            &mut inter, &widgets, &rects, &parents, &app, meio, 200_000.0,
        );
        assert!(moved);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_SCROLL);
        assert_eq!(fired[0].widget, 1);
        let fim = fundo_da_suspensa(total, popup.height);
        assert_eq!(inter.combo_scroll, fim);

        // Rolada até o fim, o clique na última linha visível escolhe o último registro.
        let ultima = popup.bottom() - POPUP_ROW * 0.5;
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, ultima));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(
            app.fonte("pedido").unwrap().cursor(),
            4_999,
            "a linha clicada é a da coluna, não a da fatia pintada"
        );
        assert_eq!(inter.combo_open, None);

        // Abrir a caixa de novo volta ao topo da coluna.
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(inter.combo_open, Some(1));
        assert_eq!(inter.combo_scroll, 0.0);
    }

    #[test]
    fn a_suspensa_pequena_nao_rola_e_fora_dela_a_roda_passa_direto() {
        let combo = Widget::combo_box("Cor")
            .rect(0.0, 0.0, 120.0, 30.0)
            .items(&["Um", "Dois", "Tres"])
            .on_scroll(noop_handler);
        let tela = Widget::container("Tela").rect(0.0, 0.0, 400.0, 400.0);
        let widgets = [&tela, &combo];
        let rects = vec![
            RectF::new(0.0, 0.0, 400.0, 400.0),
            RectF::new(0.0, 0.0, 120.0, 30.0),
        ];
        let parents = vec![usize::MAX, 0];
        let mut app = App::new(HashMap::new());
        let mut inter = Interaction::default();

        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(inter.combo_open, Some(1));
        let popup = popup_rect(&rects[1], 3, rects[0]);
        assert_eq!(
            popup.height,
            POPUP_ROW * 3.0,
            "coluna que cabe na caixa não tem teto"
        );
        let (moved, fired) = wheel(
            &mut inter,
            &widgets,
            &rects,
            &parents,
            &app,
            (10.0, popup.y + 10.0),
            50.0,
        );
        assert!(!moved, "três opções não têm o que rolar");
        assert!(fired.is_empty());
        assert_eq!(inter.combo_scroll, 0.0);

        // Fora da suspensa a roda não rola nada: o gesto não é dela.
        let (moved, _) = wheel(
            &mut inter,
            &widgets,
            &rects,
            &parents,
            &app,
            (10.0, 10.0),
            50.0,
        );
        assert!(!moved);
        assert_eq!(inter.combo_scroll, 0.0);
    }

    #[test]
    fn a_suspensa_perto_do_rodape_abre_para_cima() {
        let combo = Widget::combo_box("Cliente")
            .rect(24.0, 560.0, 160.0, 30.0)
            .on_change(noop_handler)
            .on_scroll(noop_handler)
            .bind("pedido", "cliente");
        let tela = Widget::container("Tela").rect(0.0, 0.0, 400.0, 640.0);
        let widgets = [&tela, &combo];
        let rects = vec![
            RectF::new(0.0, 0.0, 400.0, 640.0),
            RectF::new(24.0, 560.0, 160.0, 30.0),
        ];
        let parents = vec![usize::MAX, 0];
        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), clientes_grandes());
        let mut inter = Interaction::default();

        pointer_down(&mut inter, &widgets, &rects, &mut app, (30.0, 570.0));
        assert_eq!(inter.combo_open, Some(1));
        let total = crate::app::contagem_da_caixa(&combo, &app);
        let popup = popup_rect(&rects[1], total, rects[0]);
        // Só 50 px abaixo da caixa: a lista inteira vira para cima e cabe na janela.
        assert_eq!(popup.height, POPUP_ROW * POPUP_TETO_LINHAS as f32);
        assert_eq!(popup.bottom(), rects[1].y);
        assert!(popup.y >= rects[0].y, "a suspensa não sai da janela");
        assert!(popup.bottom() <= rects[0].bottom());

        let fim = fundo_da_suspensa(total, popup.height);
        let meio = (popup.x + popup.width / 2.0, popup.y + popup.height / 2.0);
        let (moved, _) = wheel(
            &mut inter, &widgets, &rects, &parents, &app, meio, 200_000.0,
        );
        assert!(moved);
        assert_eq!(inter.combo_scroll, fim);

        // Rolada até o fim, a última linha pintada é a da coluna: o registro 5.000.
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (104.0, 546.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 4_999);
        assert_eq!(inter.combo_open, None);
    }

    #[test]
    fn a_suspensa_cabida_na_janela_rola_dentro_do_que_cabou() {
        let combo = Widget::combo_box("Cliente")
            .rect(0.0, 60.0, 160.0, 30.0)
            .on_change(noop_handler)
            .on_scroll(noop_handler)
            .bind("pedido", "cliente");
        let tela = Widget::container("Tela").rect(0.0, 0.0, 400.0, 120.0);
        let widgets = [&tela, &combo];
        let rects = vec![
            RectF::new(0.0, 0.0, 400.0, 120.0),
            RectF::new(0.0, 60.0, 160.0, 30.0),
        ];
        let parents = vec![usize::MAX, 0];
        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), clientes_grandes());
        let mut inter = Interaction::default();

        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 70.0));
        assert_eq!(inter.combo_open, Some(1));
        let total = crate::app::contagem_da_caixa(&combo, &app);
        let popup = popup_rect(&rects[1], total, rects[0]);
        // 30 px abaixo e 60 px acima: a caixa é cortada no lado que tem mais espaço.
        assert_eq!(popup.height, 60.0);
        assert_eq!(popup.y, 0.0);
        assert_eq!(fatia_da_suspensa(total, 0.0, popup.height), (0, 3));

        let meio = (popup.x + popup.width / 2.0, popup.y + popup.height / 2.0);
        let (moved, _) = wheel(
            &mut inter, &widgets, &rects, &parents, &app, meio, 200_000.0,
        );
        assert!(moved);
        let fim = fundo_da_suspensa(total, popup.height);
        assert_eq!(inter.combo_scroll, fim);
        assert_eq!(
            fatia_da_suspensa(total, inter.combo_scroll, popup.height),
            (4_997, 3),
            "a fatia acompanha a rolagem e para no último registro"
        );

        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (80.0, 46.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 4_999);
    }

    #[test]
    fn a_fatia_da_suspensa_cobre_a_janela_visivel() {
        // A fatia cobre a janela visível inteira: a linha cortada pelo pé conta, porque
        // pintar só as inteiras deixaria uma faixa em branco enquanto a caixa rola.
        assert_eq!(fatia_da_suspensa(100, 0.0, 280.0), (0, 10));
        assert_eq!(fatia_da_suspensa(100, 10.0, 280.0), (0, 11));
        assert_eq!(fatia_da_suspensa(100, 0.0, 20.0), (0, 1));
        assert_eq!(fatia_da_suspensa(3, 0.0, 280.0), (0, 3));
        assert_eq!(fatia_da_suspensa(0, 0.0, 280.0), (0, 0));
        assert_eq!(fatia_da_suspensa(100, 0.0, 0.0), (0, 0));
        assert_eq!(fatia_da_suspensa(100, 2_800.0, 280.0), (100, 0));
    }

    #[test]
    fn wheel_scrolls_only_scroll_views() {
        let tall = Widget::text("Conteudo").rect(0.0, 0.0, 100.0, 400.0);
        let view = Widget::scroll_view("Lista")
            .rect(0.0, 0.0, 100.0, 100.0)
            .children(vec![tall]);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 200.0, 500.0)
            .children(vec![view]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let parents = crate::layout::parents_of(&root);
        let rects = vec![
            RectF::new(0.0, 0.0, 200.0, 500.0),
            RectF::new(0.0, 0.0, 100.0, 100.0),
            RectF::new(0.0, 0.0, 100.0, 400.0),
        ];
        let mut inter = Interaction::default();
        let app = App::new(HashMap::new());
        assert!(
            wheel(
                &mut inter,
                &flat,
                &rects,
                &parents,
                &app,
                (50.0, 50.0),
                60.0
            )
            .0
        );
        assert_eq!(inter.scrolls, vec![(1, 60.0)]);
        // Clampa no fim do conteúdo: extent 400, altura 100 → máximo 300.
        assert!(
            wheel(
                &mut inter,
                &flat,
                &rects,
                &parents,
                &app,
                (50.0, 50.0),
                500.0
            )
            .0
        );
        assert_eq!(inter.scrolls, vec![(1, 300.0)]);
        let fora = wheel(
            &mut inter,
            &flat,
            &rects,
            &parents,
            &app,
            (150.0, 50.0),
            10.0,
        );
        assert!(!fora.0);
        assert!(fora.1.is_empty());
        let scrolled = crate::layout::apply_scroll(&rects, &parents, &inter.scrolls);
        assert_eq!(scrolled[2].y, -300.0);
        assert_eq!(scrolled[1].y, 0.0);
    }

    fn scroll_tree(bound: bool) -> Widget {
        let tall = Widget::text("Conteudo").rect(0.0, 0.0, 100.0, 400.0);
        let view = Widget::scroll_view("Lista")
            .rect(0.0, 0.0, 100.0, 100.0)
            .children(vec![tall]);
        let view = if bound {
            view.on_scroll(noop_handler)
        } else {
            view
        };
        Widget::container("Root")
            .rect(0.0, 0.0, 200.0, 500.0)
            .children(vec![view])
    }

    #[test]
    fn wheel_dispara_on_scroll_so_quem_tem_handler() {
        let rects = vec![
            RectF::new(0.0, 0.0, 200.0, 500.0),
            RectF::new(0.0, 0.0, 100.0, 100.0),
            RectF::new(0.0, 0.0, 100.0, 400.0),
        ];
        let mut inter = Interaction::default();
        let app = App::new(HashMap::new());
        let solto = scroll_tree(false);
        let mut flat = Vec::new();
        crate::layout::flatten(&solto, &mut flat);
        let parents = crate::layout::parents_of(&solto);
        let (moved, fired) = wheel(
            &mut inter,
            &flat,
            &rects,
            &parents,
            &app,
            (50.0, 50.0),
            40.0,
        );
        assert!(moved);
        assert!(fired.is_empty());

        let vinculado = scroll_tree(true);
        let mut flat = Vec::new();
        crate::layout::flatten(&vinculado, &mut flat);
        let parents = crate::layout::parents_of(&vinculado);
        let mut inter = Interaction::default();
        let fired = wheel(
            &mut inter,
            &flat,
            &rects,
            &parents,
            &app,
            (50.0, 50.0),
            40.0,
        )
        .1;
        assert_eq!(
            fired,
            vec![Fired {
                widget: 1,
                event: EVENT_ON_SCROLL
            }]
        );
        // Até o fim do conteúdo (extent 400, altura 100 → máximo 300) ainda dispara.
        assert!(
            wheel(
                &mut inter,
                &flat,
                &rects,
                &parents,
                &app,
                (50.0, 50.0),
                260.0
            )
            .1
            .len()
                == 1
        );
        // Passou do fim: não desloca, então nada dispara.
        let parado = wheel(
            &mut inter,
            &flat,
            &rects,
            &parents,
            &app,
            (50.0, 50.0),
            40.0,
        );
        assert!(!parado.0);
        assert!(parado.1.is_empty());
    }

    #[test]
    fn wheel_then_click_hits_scrolled_button() {
        let hit_count = Widget::button("R4")
            .rect(10.0, 125.0, 180.0, 28.0)
            .on_click(noop_handler);
        let view = Widget::scroll_view("Rolagem")
            .rect(0.0, 0.0, 220.0, 90.0)
            .children(vec![hit_count]);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 480.0, 640.0)
            .children(vec![view]);
        let mut flat = Vec::new();
        crate::layout::flatten(&root, &mut flat);
        let parents = crate::layout::parents_of(&root);
        let raw = vec![
            RectF::new(0.0, 0.0, 480.0, 640.0),
            RectF::new(0.0, 0.0, 220.0, 90.0),
            RectF::new(10.0, 125.0, 180.0, 28.0),
        ];
        let mut app = App::new(HashMap::new());
        let mut inter = Interaction::default();
        assert!(
            wheel(
                &mut inter,
                &flat,
                &raw,
                &parents,
                &app,
                (110.0, 45.0),
                120.0
            )
            .0
        );
        let scrolled = crate::layout::apply_scroll(&raw, &parents, &inter.scrolls);
        // Botão sobe para y=62..90 e fica clicável dentro da janela de 90px.
        assert_eq!(scrolled[2], RectF::new(10.0, 62.0, 180.0, 28.0));
        pointer_down(&mut inter, &flat, &scrolled, &mut app, (100.0, 76.0));
        let fired = pointer_up(
            &mut inter,
            &flat,
            &scrolled,
            &parents,
            &mut app,
            (100.0, 76.0),
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CLICK);
    }

    /// Clique na linha de uma lista ligada: move o cursor da fonte — o efeito DBGrid —
    /// e dispara `onChange` só quando o registro mudou.
    #[test]
    fn clique_na_linha_move_o_cursor_da_fonte() {
        let caixa = RectF::new(0.0, 0.0, 200.0, 90.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 200.0, 90.0)
            .on_change(noop_handler)
            .bind("pedido", "cliente");
        let widgets = [&lista];
        let rects = vec![caixa];
        let parents = vec![usize::MAX];
        let dentro = crate::scene::area_das_linhas(&lista, caixa);
        let linha = |n: f32| dentro.y + (n + 0.5) * crate::app::LINHA_DA_LISTA;

        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), tres_clientes());
        let mut inter = Interaction::default();
        let ponto = (10.0, linha(2.0));
        pointer_down(&mut inter, &widgets, &rects, &mut app, ponto);
        let fired = pointer_up(&mut inter, &widgets, &rects, &parents, &mut app, ponto);
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 2);
        assert_eq!(
            fired,
            vec![Fired {
                widget: 0,
                event: EVENT_ON_CHANGE
            }]
        );

        pointer_down(&mut inter, &widgets, &rects, &mut app, ponto);
        let fired = pointer_up(&mut inter, &widgets, &rects, &parents, &mut app, ponto);
        assert!(
            fired.is_empty(),
            "clicar o registro atual não repete a ação"
        );

        let vazio = (10.0, linha(3.0));
        pointer_down(&mut inter, &widgets, &rects, &mut app, vazio);
        let fired = pointer_up(&mut inter, &widgets, &rects, &parents, &mut app, vazio);
        assert!(
            fired.is_empty(),
            "depois da última linha não há o que escolher"
        );
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 2);
    }

    /// A roda do mouse rola as linhas dentro da caixa, para no fim do conteúdo e a
    /// escolha acompanha a rolagem.
    #[test]
    fn roda_do_mouse_rola_as_linhas_da_lista() {
        let caixa = RectF::new(0.0, 0.0, 200.0, 90.0);
        let nomes: Vec<String> = (0..12).map(|i| format!("linha {i}")).collect();
        let itens: Vec<&str> = nomes.iter().map(String::as_str).collect();
        let lista = Widget::list_view("Cor")
            .rect(0.0, 0.0, 200.0, 90.0)
            .on_change(noop_handler)
            .items(&itens);
        let widgets = [&lista];
        let rects = vec![caixa];
        let parents = vec![usize::MAX];
        let app = App::new(HashMap::new());
        let mut inter = Interaction::default();
        assert!(
            wheel(
                &mut inter,
                &widgets,
                &rects,
                &parents,
                &app,
                (10.0, 40.0),
                40.0
            )
            .0
        );
        assert_eq!(inter.scrolls, vec![(0, 40.0)]);
        // 12 linhas de 22px numa caixa de 90px: o fim da rolagem é 174.
        assert!(
            wheel(
                &mut inter,
                &widgets,
                &rects,
                &parents,
                &app,
                (10.0, 40.0),
                500.0
            )
            .0
        );
        assert_eq!(inter.scrolls, vec![(0, 174.0)]);
        assert!(
            !wheel(
                &mut inter,
                &widgets,
                &rects,
                &parents,
                &app,
                (10.0, 40.0),
                30.0
            )
            .0,
            "passou do fim: nada se move"
        );

        // Depois de rolar, o clique pega a linha que está na tela.
        let dentro = crate::scene::area_das_linhas(&lista, caixa);
        let ponto = (10.0, dentro.y + crate::app::LINHA_DA_LISTA * 0.5);
        let mut app = App::new(HashMap::new());
        crate::app::seed_state(&lista, &mut app.state);
        pointer_down(&mut inter, &widgets, &rects, &mut app, ponto);
        let fired = pointer_up(&mut inter, &widgets, &rects, &parents, &mut app, ponto);
        assert_eq!(fired.len(), 1);
        assert_eq!(app.selected("Cor"), Some(8));
    }

    /// Uma fonte com milhares de registros, como um catálogo de verdade.
    fn clientes_grandes() -> crate::data::Dataset {
        use aether_core::{DataValue, FieldType};
        let mut dataset = crate::data::Dataset::novo("pedido").coluna("cliente", FieldType::Texto);
        for i in 0..5_000 {
            let nome = format!("registro {i}");
            dataset = dataset.linha(vec![DataValue::texto(&nome)]);
        }
        dataset
    }

    /// A roda alcança o fim de uma fonte grande e o clique escolhe o registro que está
    /// na tela — a contagem vem da coluna ligada, sem materializar o texto dela.
    #[test]
    fn a_roda_e_o_clique_alcancam_um_registro_grande() {
        let caixa = RectF::new(0.0, 0.0, 200.0, 90.0);
        let lista = Widget::list_view("Clientes")
            .rect(0.0, 0.0, 200.0, 90.0)
            .on_change(noop_handler)
            .bind("pedido", "cliente");
        let widgets = [&lista];
        let rects = vec![caixa];
        let parents = vec![usize::MAX];
        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), clientes_grandes());
        let mut inter = Interaction::default();
        assert!(
            wheel(
                &mut inter,
                &widgets,
                &rects,
                &parents,
                &app,
                (10.0, 40.0),
                200_000.0
            )
            .0
        );
        let dentro = crate::scene::area_das_linhas(&lista, caixa);
        let fim = (5_000.0 * crate::app::LINHA_DA_LISTA - dentro.height).max(0.0);
        assert_eq!(
            inter.rolagem(0),
            fim,
            "5.000 registros numa caixa de {:.0} px: o fim da rolagem é {fim}",
            dentro.height
        );
        // Rolada até o fim, o clique pega o registro que está na tela, não o primeiro.
        let ponto = (10.0, dentro.y + crate::app::LINHA_DA_LISTA * 0.5);
        pointer_down(&mut inter, &widgets, &rects, &mut app, ponto);
        let fired = pointer_up(&mut inter, &widgets, &rects, &parents, &mut app, ponto);
        assert_eq!(fired.len(), 1);
        let cursor = app.fonte("pedido").unwrap().cursor();
        assert!(
            cursor >= 4_990,
            "rolada até o fim o clique caiu no registro {cursor}"
        );
    }

    #[test]
    fn tab_cycles_focus_and_fires_events() {
        let button = Widget::button("Ok")
            .rect(0.0, 0.0, 80.0, 30.0)
            .on_blur(noop_handler);
        let input = Widget::text_input("Edit")
            .rect(0.0, 40.0, 100.0, 30.0)
            .text_value("ab")
            .on_blur(noop_handler);
        let raiz = Widget::container("Tela").children(vec![button, input]);
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        app.set_text("Edit", "abc");
        app.set_text("Edit", "abc");
        let fired = tab_focus(&mut inter, &raiz, &app, false);
        assert_eq!(inter.focused, Some(1));
        assert!(fired.is_empty());
        let fired = tab_focus(&mut inter, &raiz, &app, false);
        assert_eq!(inter.focused, Some(2));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_BLUR);
        assert_eq!(inter.caret, 3);
        let fired = tab_focus(&mut inter, &raiz, &app, true);
        assert_eq!(inter.focused, Some(1));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_BLUR);
    }

    /// O `TabOrder` do desenho manda no teclado: o widget desenhado por último, escrito na casa
    /// zero, é o primeiro que o Tab encontra. É a mesma ordem que a prancheta do IDE numera.
    #[test]
    fn o_tab_order_do_design_manda_no_teclado() {
        let raiz = Widget::container("Tela").children(vec![
            Widget::button("Ok").rect(0.0, 0.0, 80.0, 30.0),
            Widget::button("Cancelar").rect(0.0, 80.0, 80.0, 30.0),
            Widget::text_input("Edit")
                .rect(0.0, 40.0, 100.0, 30.0)
                .tab_order(0),
        ]);
        let mut inter = Interaction::default();
        let app = App::new(HashMap::new());
        let mut visitados = Vec::new();
        for _ in 0..3 {
            tab_focus(&mut inter, &raiz, &app, false);
            visitados.push(inter.focused.unwrap());
        }
        assert_eq!(
            visitados,
            vec![3, 1, 2],
            "o campo escrito na casa zero passa na frente dos botões desenhados antes dele"
        );
        tab_focus(&mut inter, &raiz, &app, false);
        assert_eq!(inter.focused, Some(3), "o ciclo volta ao escrito zero");
        tab_focus(&mut inter, &raiz, &app, true);
        assert_eq!(
            inter.focused,
            Some(2),
            "Shift+Tab anda ao contrário da ordem escrita"
        );
    }

    #[test]
    fn selection_helpers_copy_and_cut() {
        let input = Widget::text_input("Edit").rect(0.0, 0.0, 100.0, 30.0);
        let widgets = [&input];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        app.set_text("Edit", "hello world");
        inter.focused = Some(0);
        inter.caret = 5;
        inter.selection = Some((0, 5));
        assert_eq!(
            selected_text(&app, widgets[0], &inter).as_deref(),
            Some("hello")
        );
        assert!(delete_selection(&mut app, widgets[0], &mut inter));
        assert_eq!(app.text("Edit"), Some(" world"));
        assert_eq!(inter.caret, 0);
        assert_eq!(inter.selection, None);
        assert!(!delete_selection(&mut app, widgets[0], &mut inter));
    }
}
