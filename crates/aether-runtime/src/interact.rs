//! Interação da tela gerada sem GPU: hit-test, foco, edição de texto e
//! eventos disparados pelos componentes. A janela só repassa input cru.

use aether_core::{
    EVENT_ON_BLUR, EVENT_ON_CHANGE, EVENT_ON_CLICK, EVENT_ON_FOCUS, EVENT_ON_SUBMIT,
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
    )
}

/// Topmost widget interativo sob o ponto: filhos vêm depois do pai no
/// `flatten`, então a varredura reversa prioriza o que foi pintado por cima.
pub fn hit_test(widgets: &[&Widget], rects: &[RectF], point: (f32, f32)) -> Option<usize> {
    widgets
        .iter()
        .enumerate()
        .rev()
        .find(|(index, widget)| {
            interactive(widget.kind) && rects[*index].contains(point.0, point.1)
        })
        .map(|(index, _)| index)
}

fn fire(widget: &Widget, event: &'static str, out: &mut Vec<Fired>, index: usize) {
    if widget.handlers.iter().any(|(name, _)| *name == event) {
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
    app: &App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let hit = hit_test(widgets, rects, point);
    if let Some(index) = hit {
        if widgets[index].kind == WidgetKind::TextInput {
            if inter.focused != Some(index) {
                if let Some(previous) = inter.focused {
                    fire(widgets[previous], EVENT_ON_BLUR, &mut fired, previous);
                }
                inter.focused = Some(index);
                inter.caret = text_length(widgets[index], app);
                inter.selection = None;
                fire(widgets[index], EVENT_ON_FOCUS, &mut fired, index);
            }
            return fired;
        }
        inter.pressed = Some(index);
        if widgets[index].kind == WidgetKind::Slider {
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
    app: &mut App,
    point: (f32, f32),
) -> Vec<Fired> {
    let mut fired = Vec::new();
    let released = inter.pressed.take();
    inter.slider_drag = None;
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
        WidgetKind::ComboBox => {
            if !widget.props.items.is_empty() {
                state.selected = (state.selected + 1) % widget.props.items.len();
                fire(widget, EVENT_ON_CHANGE, &mut fired, index);
            }
        }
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
        let app = App::new(HashMap::new());
        let fired = pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_FOCUS);
        assert_eq!(inter.focused, Some(0));
        let fired = pointer_down(&mut inter, &widgets, &rects, &app, (500.0, 500.0));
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
        let fired = pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        assert!(fired.is_empty());
        assert_eq!(inter.pressed, Some(0));
        let fired = pointer_up(&mut inter, &widgets, &rects, &mut app, (700.0, 700.0));
        assert!(fired.is_empty());
        let fired = pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        assert!(fired.is_empty());
        let fired = pointer_up(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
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
        pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        let fired = pointer_up(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert!(app.checked("Agree").unwrap());
        pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        pointer_up(&mut inter, &widgets, &rects, &mut app, (10.0, 10.0));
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
        pointer_down(&mut inter, &widgets, &rects, &app, (10.0, 10.0));
        let fired = pointer_move(&mut inter, &widgets, &rects, &mut app, (50.0, 10.0));
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].event, EVENT_ON_CHANGE);
        assert!((app.value("Vol").unwrap() - 50.0).abs() < 0.001);
    }
}
