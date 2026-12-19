use std::collections::HashMap;

use aether_core::{
    EVENT_ON_BLUR, EVENT_ON_CHANGE, EVENT_ON_CLICK, EVENT_ON_FOCUS, EVENT_ON_SUBMIT,
};
use aether_widgets::ui::{BORDER, CANVAS, TEXT};
use egui::{Color32, Pos2, Rect, RichText, Stroke, Ui, Vec2};

use crate::app::App;
use crate::state::ComponentState;
use crate::widget::{Handler, Widget, WidgetKind};

pub struct DesktopApp {
    root: Widget,
    app: App,
}

impl DesktopApp {
    pub fn new(root: Widget) -> Self {
        let mut state = HashMap::new();
        seed_state(&root, &mut state);
        Self {
            root,
            app: App::new(state),
        }
    }
}

fn seed_state(widget: &Widget, state: &mut HashMap<String, ComponentState>) {
    state.insert(
        widget.name.clone(),
        ComponentState {
            text: widget.props.text.clone(),
            checked: widget.props.checked,
            value: widget.props.value,
            selected: widget.props.selected,
        },
    );
    for child in &widget.children {
        seed_state(child, state);
    }
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                let origin = ui.cursor().min;
                let mut fired: Vec<Handler> = Vec::new();
                draw_widget(ui, origin, &self.root, &mut self.app, &mut fired);
                for handler in fired {
                    handler(&mut self.app);
                }
                if let Some(message) = self.app.message.clone() {
                    let rect = Rect::from_min_size(
                        origin + Vec2::new(12.0, self.root.height - 36.0),
                        Vec2::new(self.root.width.max(240.0) - 24.0, 24.0),
                    );
                    ui.put(
                        rect,
                        egui::Label::new(RichText::new(message).size(12.0).color(TEXT)),
                    );
                }
            });
    }
}

fn to_color32(color: aether_core::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (color.r.clamp(0.0, 1.0) * 255.0) as u8,
        (color.g.clamp(0.0, 1.0) * 255.0) as u8,
        (color.b.clamp(0.0, 1.0) * 255.0) as u8,
        (color.a.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn fire(widget: &Widget, event: &str, fired: &mut Vec<Handler>) {
    if let Some((_, handler)) = widget.handlers.iter().find(|(name, _)| *name == event) {
        fired.push(*handler);
    }
}

fn widget_rect(origin: Pos2, widget: &Widget) -> Rect {
    Rect::from_min_size(
        origin + Vec2::new(widget.x, widget.y),
        Vec2::new(widget.width, widget.height),
    )
}

fn draw_widget(
    ui: &mut Ui,
    origin: Pos2,
    widget: &Widget,
    app: &mut App,
    fired: &mut Vec<Handler>,
) {
    let rect = widget_rect(origin, widget);
    let bg = to_color32(widget.props.background);
    let fg = to_color32(widget.props.foreground);
    let font_size = widget.props.font_size;
    let enabled = widget.props.enabled;
    let state = app.state.entry(widget.name.clone()).or_default();
    match widget.kind {
        WidgetKind::Container | WidgetKind::ScrollView => {
            ui.painter().rect_filled(rect, 2.0, bg);
        }
        WidgetKind::GroupBox => {
            ui.painter().rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
            if !widget.props.caption.is_empty() {
                let pos = Pos2::new(rect.left() + 12.0, rect.top());
                ui.put(
                    Rect::from_min_size(pos, Vec2::new(rect.width() - 16.0, 18.0)),
                    egui::Label::new(
                        RichText::new(&widget.props.caption)
                            .size(font_size)
                            .color(fg),
                    ),
                );
            }
        }
        WidgetKind::Text => {
            ui.put(
                rect,
                egui::Label::new(RichText::new(&widget.props.text).size(font_size).color(fg)),
            );
        }
        WidgetKind::Button => {
            let response = ui.put(
                rect,
                egui::Button::new(RichText::new(&widget.props.text).size(font_size).color(fg))
                    .fill(bg)
                    .min_size(rect.size()),
            );
            if response.clicked() && enabled {
                fire(widget, EVENT_ON_CLICK, fired);
            }
        }
        WidgetKind::TextInput | WidgetKind::Memo => {
            let multiline = widget.kind == WidgetKind::Memo;
            let mut text = state.text.clone();
            let mut edit = if multiline {
                egui::TextEdit::multiline(&mut text)
            } else {
                egui::TextEdit::singleline(&mut text)
            };
            edit = edit
                .desired_width((rect.width() - 12.0).max(10.0))
                .font(egui::FontId::proportional(font_size))
                .hint_text(&widget.props.placeholder);
            let response = ui.put(rect, edit);
            if response.changed() {
                state.text = text.clone();
                fire(widget, EVENT_ON_CHANGE, fired);
            }
            if response.gained_focus() {
                fire(widget, EVENT_ON_FOCUS, fired);
            }
            if response.lost_focus() {
                fire(widget, EVENT_ON_BLUR, fired);
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter {
                    fire(widget, EVENT_ON_SUBMIT, fired);
                }
            }
        }
        WidgetKind::CheckBox | WidgetKind::Switch => {
            let mut checked = state.checked;
            let label = if widget.kind == WidgetKind::Switch {
                String::new()
            } else {
                widget.props.text.clone()
            };
            let response = ui.put(
                rect,
                egui::Checkbox::new(&mut checked, RichText::new(label).size(font_size).color(fg)),
            );
            if response.changed() {
                state.checked = checked;
                fire(widget, EVENT_ON_CHANGE, fired);
            }
        }
        WidgetKind::RadioButton => {
            ui.painter().rect_filled(rect, 2.0, Color32::TRANSPARENT);
            let radius = (rect.height() * 0.35).min(9.0);
            let center = Pos2::new(rect.left() + radius + 4.0, rect.center().y);
            ui.painter()
                .circle(center, radius, Color32::WHITE, Stroke::new(1.5, BORDER));
            if state.checked {
                ui.painter().circle_filled(center, radius * 0.5, fg);
            }
            ui.put(
                Rect::from_min_max(Pos2::new(center.x + radius + 6.0, rect.top()), rect.max),
                egui::Label::new(RichText::new(&widget.props.text).size(font_size).color(fg))
                    .sense(egui::Sense::click()),
            );
            let response = ui.interact(rect, ui.id().with(&widget.name), egui::Sense::click());
            if response.clicked() && !state.checked {
                state.checked = true;
                fire(widget, EVENT_ON_CLICK, fired);
                fire(widget, EVENT_ON_CHANGE, fired);
            }
        }
        WidgetKind::ComboBox => {
            let items = widget.props.items.clone();
            let mut selected = state.selected.min(items.len().saturating_sub(1));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                let combo = egui::ComboBox::from_id_salt(&widget.name)
                    .width(rect.width())
                    .selected_text(items.get(selected).cloned().unwrap_or_default());
                let response = combo.show_index(ui, &mut selected, items.len(), |index: usize| {
                    items[index].clone()
                });
                if response.changed() {
                    state.selected = selected;
                    fire(widget, EVENT_ON_CHANGE, fired);
                }
            });
        }
        WidgetKind::ListView => {
            let items = widget.props.items.clone();
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (index, item) in items.iter().enumerate() {
                            let selected = state.selected == index;
                            if ui.add(egui::SelectableLabel::new(selected, item)).clicked() {
                                state.selected = index;
                                fire(widget, EVENT_ON_CHANGE, fired);
                            }
                        }
                    });
            });
        }
        WidgetKind::ProgressBar => {
            let span = (widget.props.max - widget.props.min).max(f64::EPSILON);
            let fraction = ((state.value - widget.props.min) / span).clamp(0.0, 1.0) as f32;
            ui.put(rect, egui::ProgressBar::new(fraction).text(""));
        }
        WidgetKind::Slider => {
            let mut value = state.value;
            let response = ui.put(
                rect,
                egui::Slider::new(&mut value, widget.props.min..=widget.props.max)
                    .show_value(false),
            );
            if response.changed() {
                state.value = value;
                fire(widget, EVENT_ON_CHANGE, fired);
            }
        }
        WidgetKind::Image => {
            ui.painter().rect_filled(rect, 4.0, bg);
            ui.painter().rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
            let inset = rect.shrink(rect.width().min(rect.height()) * 0.22);
            ui.painter().circle_filled(
                Pos2::new(
                    inset.right() - inset.width() * 0.22,
                    inset.top() + inset.height() * 0.25,
                ),
                inset.width() * 0.09,
                fg.linear_multiply(0.55),
            );
            let base = inset.bottom() - 2.0;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(inset.left() + 2.0, base),
                    Pos2::new(
                        inset.left() + inset.width() * 0.42,
                        base - inset.height() * 0.55,
                    ),
                    Pos2::new(inset.left() + inset.width() * 0.78, base),
                ],
                fg.linear_multiply(0.55),
                Stroke::NONE,
            ));
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(inset.left() + inset.width() * 0.45, base),
                    Pos2::new(
                        inset.left() + inset.width() * 0.78,
                        base - inset.height() * 0.4,
                    ),
                    Pos2::new(inset.right() - 2.0, base),
                ],
                fg.linear_multiply(0.30),
                Stroke::NONE,
            ));
        }
    }
    for child in &widget.children {
        draw_widget(ui, origin, child, app, fired);
    }
}
