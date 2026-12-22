//! Interação da tela gerada sem GPU: hit-test, foco, edição de texto e
//! eventos disparados pelos componentes. A janela só repassa input cru.

use aether_core::{
    EVENT_ON_BLUR, EVENT_ON_CHANGE, EVENT_ON_CLICK, EVENT_ON_FOCUS, EVENT_ON_SCROLL,
    EVENT_ON_SUBMIT,
};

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
    pub slider_drag: Option<usize>,
    /// Âncora da seleção por arrasto (posição do clique).
    pub anchor: usize,
    /// TextInput sendo arrastado para seleção de texto.
    pub text_drag: Option<usize>,
    /// ComboBox com lista suspensa aberta.
    pub combo_open: Option<usize>,
    /// Deslocamento vertical por índice de ScrollView.
    pub scrolls: Vec<(usize, f32)>,
}

/// Altura de linha da lista suspensa do ComboBox.
pub const POPUP_ROW: f32 = 28.0;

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
    )
}

/// Retângulo da lista suspensa de um ComboBox logo abaixo do componente.
pub fn popup_rect(rect: &RectF, items: &[String]) -> RectF {
    RectF::new(
        rect.x,
        rect.bottom(),
        rect.width,
        POPUP_ROW * items.len() as f32,
    )
}

/// Topmost widget interativo sob o ponto: filhos vêm depois do pai no
/// `flatten`, então a varredura reversa prioriza o que foi pintado por cima.
/// Quem recebe o mouse e o Tab: um componente apagado (`enabled = false`) não
/// responde — é o comportamento do controle desabilitado no Delphi.
pub fn pode_interagir(widget: &Widget) -> bool {
    interactive(widget.kind) && widget.props.enabled
}

pub fn hit_test(widgets: &[&Widget], rects: &[RectF], point: (f32, f32)) -> Option<usize> {
    widgets
        .iter()
        .enumerate()
        .rev()
        .find(|(index, widget)| pode_interagir(widget) && rects[*index].contains(point.0, point.1))
        .map(|(index, _)| index)
}

fn fire(widget: &Widget, event: &'static str, out: &mut Vec<Fired>, index: usize) {
    let tem_o_que_rodar = widget.handlers.iter().any(|(name, _)| *name == event)
        || widget.acao.iter().any(|(name, _)| *name == event);
    if tem_o_que_rodar {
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
        let popup = popup_rect(&rects[combo], &widgets[combo].props.items);
        if popup.contains(point.0, point.1) {
            let rows = widgets[combo].props.items.len();
            let row = (((point.1 - popup.y) / POPUP_ROW) as usize).min(rows - 1);
            let state = app.state.entry(widgets[combo].name.clone()).or_default();
            state.selected = row;
            fire(widgets[combo], EVENT_ON_CHANGE, &mut fired, combo);
            return fired;
        }
    }
    let hit = hit_test(widgets, rects, point);
    if let Some(index) = hit {
        let widget = widgets[index];
        if widget.kind == WidgetKind::ComboBox {
            inter.combo_open = Some(index);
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
    let released = inter.pressed.take();
    inter.slider_drag = None;
    inter.text_drag = None;
    let Some(index) = released else { return fired };
    if hit_test(widgets, rects, point) != Some(index) {
        return fired;
    }
    let widget = widgets[index];
    let state = app.state.entry(widget.name.clone()).or_default();
    match widget.kind {
        WidgetKind::Button => fire(widget, EVENT_ON_CLICK, &mut fired, index),
        WidgetKind::CheckBox | WidgetKind::Switch => {
            state.checked = !state.checked;
            fire(widget, EVENT_ON_CHANGE, &mut fired, index);
        }
        WidgetKind::RadioButton => {
            if !state.checked {
                state.checked = true;
                fire(widget, EVENT_ON_CLICK, &mut fired, index);
                fire(widget, EVENT_ON_CHANGE, &mut fired, index);
            }
        }
        WidgetKind::ComboBox => {}
        WidgetKind::ListView => {
            let rows = widget.props.items.len().max(1);
            let row_height = rects[index].height / rows as f32;
            let row = ((point.1 - rects[index].y) / row_height) as usize;
            if row < widget.props.items.len() && row != state.selected {
                state.selected = row;
                fire(widget, EVENT_ON_CHANGE, &mut fired, index);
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

pub fn pointer_move(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    app: &mut App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    inter.hovered = hit_test(widgets, rects, point);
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

/// Roda do mouse: move o scroll do ScrollView mais profundo sob o cursor e dispara
/// `onScroll` nele. `rects` são os retângulos sem scroll; o bool diz se algo deslocou.
pub fn wheel(
    inter: &mut Interaction,
    widgets: &[&Widget],
    rects: &[RectF],
    parents: &[usize],
    point: (f32, f32),
    delta: f32,
) -> (bool, Vec<Fired>) {
    let mut fired = Vec::new();
    let target = widgets
        .iter()
        .enumerate()
        .rev()
        .find(|(index, widget)| {
            widget.kind == WidgetKind::ScrollView && rects[*index].contains(point.0, point.1)
        })
        .map(|(index, _)| index);
    let Some(index) = target else {
        return (false, fired);
    };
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
    let max_scroll = (extent - rects[index].height).max(0.0);
    let current = inter
        .scrolls
        .iter()
        .find(|(scroll_index, _)| *scroll_index == index)
        .map_or(0.0, |(_, value)| *value);
    let updated = (current + delta).clamp(0.0, max_scroll);
    if (updated - current).abs() <= f32::EPSILON {
        return (false, fired);
    }
    match inter
        .scrolls
        .iter_mut()
        .find(|(scroll_index, _)| *scroll_index == index)
    {
        Some(entry) => entry.1 = updated,
        None => inter.scrolls.push((index, updated)),
    }
    fire(widgets[index], EVENT_ON_SCROLL, &mut fired, index);
    (true, fired)
}

/// Tab/Shift+Tab move o foco entre componentes interativos na ordem de pintura.
pub fn tab_focus(
    inter: &mut Interaction,
    widgets: &[&Widget],
    app: &App,
    reverse: bool,
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let targets: Vec<usize> = (0..widgets.len())
        .filter(|index| pode_interagir(widgets[*index]))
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

    #[test]
    fn hit_test_prefers_child_over_parent() {
        let child = Widget::button("Btn").rect(10.0, 10.0, 40.0, 20.0);
        let parent = Widget::container("Box").rect(0.0, 0.0, 100.0, 100.0);
        let widgets = [&parent, &child];
        let rects = vec![
            RectF::new(0.0, 0.0, 100.0, 100.0),
            RectF::new(10.0, 10.0, 40.0, 20.0),
        ];
        assert_eq!(hit_test(&widgets, &rects, (20.0, 15.0)), Some(1));
        assert_eq!(hit_test(&widgets, &rects, (80.0, 80.0)), None);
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
            .rect(0.0, 0.0, 120.0, 30.0)
            .items(&["Um", "Dois", "Tres"])
            .on_change(noop_handler);
        let widgets = [&combo];
        let rects = vec![RectF::new(0.0, 0.0, 120.0, 30.0)];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert!(fired.is_empty());
        assert_eq!(inter.combo_open, Some(0));
        // Linha 2 do popup: y = 30 + 28*2 + 4 = 90.
        let fired = pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 90.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert_eq!(app.selected("Cor"), Some(2));
        assert_eq!(inter.combo_open, None);
        // Clique fora fecha sem alterar.
        pointer_down(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(inter.combo_open, Some(0));
        pointer_down(&mut inter, &widgets, &rects, &mut app, (400.0, 400.0));
        assert_eq!(inter.combo_open, None);
        assert_eq!(app.selected("Cor"), Some(2));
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
        assert!(wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 60.0).0);
        assert_eq!(inter.scrolls, vec![(1, 60.0)]);
        // Clampa no fim do conteúdo: extent 400, altura 100 → máximo 300.
        assert!(wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 500.0).0);
        assert_eq!(inter.scrolls, vec![(1, 300.0)]);
        let fora = wheel(&mut inter, &flat, &rects, &parents, (150.0, 50.0), 10.0);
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
        let solto = scroll_tree(false);
        let mut flat = Vec::new();
        crate::layout::flatten(&solto, &mut flat);
        let parents = crate::layout::parents_of(&solto);
        let (moved, fired) = wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 40.0);
        assert!(moved);
        assert!(fired.is_empty());

        let vinculado = scroll_tree(true);
        let mut flat = Vec::new();
        crate::layout::flatten(&vinculado, &mut flat);
        let parents = crate::layout::parents_of(&vinculado);
        let mut inter = Interaction::default();
        let fired = wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 40.0).1;
        assert_eq!(
            fired,
            vec![Fired {
                widget: 1,
                event: EVENT_ON_SCROLL
            }]
        );
        // Até o fim do conteúdo (extent 400, altura 100 → máximo 300) ainda dispara.
        assert!(
            wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 260.0)
                .1
                .len()
                == 1
        );
        // Passou do fim: não desloca, então nada dispara.
        let parado = wheel(&mut inter, &flat, &rects, &parents, (50.0, 50.0), 40.0);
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
        assert!(wheel(&mut inter, &flat, &raw, &parents, (110.0, 45.0), 120.0).0);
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

    #[test]
    fn tab_cycles_focus_and_fires_events() {
        let button = Widget::button("Ok")
            .rect(0.0, 0.0, 80.0, 30.0)
            .on_blur(noop_handler);
        let input = Widget::text_input("Edit")
            .rect(0.0, 40.0, 100.0, 30.0)
            .text_value("ab")
            .on_blur(noop_handler);
        let widgets = [&button, &input];
        let mut inter = Interaction::default();
        let mut app = App::new(HashMap::new());
        app.set_text("Edit", "abc");
        let fired = tab_focus(&mut inter, &widgets, &app, false);
        assert_eq!(inter.focused, Some(0));
        assert!(fired.is_empty());
        let fired = tab_focus(&mut inter, &widgets, &app, false);
        assert_eq!(inter.focused, Some(1));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_BLUR);
        assert_eq!(inter.caret, 3);
        let fired = tab_focus(&mut inter, &widgets, &app, true);
        assert_eq!(inter.focused, Some(0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_BLUR);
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
