use serde::{Deserialize, Serialize};

use crate::model::ComponentId;
use crate::properties::PropertyValue;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventBinding {
    pub source: ComponentId,
    pub event_name: String,
    pub handler: EventHandler,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EventHandler {
    RustCode(String),
    NavigateTo(String),
    SetProperty(ComponentId, String, PropertyValue),
    CallFunction(String),
}

pub const EVENT_ON_CLICK: &str = "onClick";
pub const EVENT_ON_CHANGE: &str = "onChange";
pub const EVENT_ON_SUBMIT: &str = "onSubmit";
pub const EVENT_ON_FOCUS: &str = "onFocus";
pub const EVENT_ON_BLUR: &str = "onBlur";
pub const EVENT_ON_LONG_PRESS: &str = "onLongPress";
pub const EVENT_ON_SCROLL: &str = "onScroll";

/// Eventos que o runtime desktop dispara hoje; os demais ganham stub no
/// `handlers.rs` mas não são conectados até a fase do toque longo (mobile).
pub const RUNTIME_EVENTS: &[&str] = &[
    EVENT_ON_CLICK,
    EVENT_ON_CHANGE,
    EVENT_ON_SUBMIT,
    EVENT_ON_FOCUS,
    EVENT_ON_BLUR,
    EVENT_ON_SCROLL,
];

pub fn supported_events_for(component_type: &str) -> &'static [&'static str] {
    match component_type {
        "Button" => &[EVENT_ON_CLICK, EVENT_ON_LONG_PRESS],
        "TextInput" => &[
            EVENT_ON_CHANGE,
            EVENT_ON_SUBMIT,
            EVENT_ON_FOCUS,
            EVENT_ON_BLUR,
        ],
        "CheckBox" | "RadioButton" | "ComboBox" => &[EVENT_ON_CLICK, EVENT_ON_CHANGE],
        "Memo" => &[EVENT_ON_CHANGE, EVENT_ON_FOCUS, EVENT_ON_BLUR],
        "GroupBox" | "ProgressBar" => &[],
        "Switch" => &[EVENT_ON_CHANGE],
        "Slider" => &[EVENT_ON_CHANGE],
        "ScrollView" => &[EVENT_ON_SCROLL],
        "ListView" => &[EVENT_ON_CHANGE, EVENT_ON_SCROLL],
        _ => &[EVENT_ON_CLICK],
    }
}
