use serde::{Deserialize, Serialize};

use crate::model::ComponentId;
use crate::properties::PropertyValue;

/// Para onde uma ação leva o app. `Voltar` despe o histórico, igual ao
/// `Close` de um form modal no Delphi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavMode {
    /// Mostra a tela no lugar da atual.
    Replace,
    /// Mostra a tela guardando a atual no histórico.
    Push,
    /// Volta para a tela de onde veio.
    Back,
}

/// Destino declarado no designer: cada ação sabe para onde vai.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavTarget {
    pub screen: String,
    pub mode: NavMode,
}

impl NavTarget {
    pub fn to(screen: &str, mode: NavMode) -> Self {
        Self {
            screen: screen.to_string(),
            mode,
        }
    }

    pub fn back() -> Self {
        Self {
            screen: String::new(),
            mode: NavMode::Back,
        }
    }

    /// Nome da tela de destino; vazio quando a ação só volta.
    pub fn target(&self) -> Option<&str> {
        match self.mode {
            NavMode::Back => None,
            _ if self.screen.is_empty() => None,
            _ => Some(self.screen.as_str()),
        }
    }

    /// O destino dito em português, como o autor lê em qualquer lista do IDE.
    /// Dono único da frase: auditoria, índice de ações e painel de navegação copiam daqui.
    pub fn rotulo(&self) -> String {
        match self.mode {
            NavMode::Back => "voltar".to_string(),
            NavMode::Replace => format!("{} (trocar)", self.screen),
            NavMode::Push => format!("{} (empilhar)", self.screen),
        }
    }

    /// `vai para Cardapio (trocar)` — a forma longa que entra no resumo de uma ação.
    pub fn resumo(&self) -> String {
        format!("vai para {}", self.rotulo())
    }

    /// Como o modo se chama sozinho, sem nome de tela: para o seletor do inspetor.
    pub fn modo_rotulo(mode: NavMode) -> &'static str {
        match mode {
            NavMode::Back => "voltar",
            NavMode::Replace => "trocar",
            NavMode::Push => "empilhar",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventBinding {
    pub source: ComponentId,
    pub event_name: String,
    pub handler: EventHandler,
    /// Navegação amarrada ao mesmo evento — roda depois da função Rust.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav: Option<NavTarget>,
    /// Cursor da fonte mexido pelo mesmo evento — o botão do DBNavigator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<crate::CursorAction>,
}

impl EventBinding {
    pub fn new(source: ComponentId, event_name: &str, handler: EventHandler) -> Self {
        Self {
            source,
            event_name: event_name.to_string(),
            handler,
            nav: None,
            cursor: None,
        }
    }

    pub fn going_to(mut self, target: NavTarget) -> Self {
        self.nav = Some(target);
        self
    }

    pub fn moving_cursor(mut self, action: crate::CursorAction) -> Self {
        self.cursor = Some(action);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EventHandler {
    RustCode(String),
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
pub const EVENT_ON_SWIPE_LEFT: &str = "onSwipeLeft";
pub const EVENT_ON_SWIPE_RIGHT: &str = "onSwipeRight";

/// Eventos que o runtime desktop dispara. O que está fora da lista não ganha ligação no
/// `ui.rs` nem stub no `handlers.rs`: a auditoria avisa que o autor amarrou uma ação em um
/// gesto que a tela não faz.
pub const RUNTIME_EVENTS: &[&str] = &[
    EVENT_ON_CLICK,
    EVENT_ON_LONG_PRESS,
    EVENT_ON_CHANGE,
    EVENT_ON_SUBMIT,
    EVENT_ON_FOCUS,
    EVENT_ON_BLUR,
    EVENT_ON_SCROLL,
    EVENT_ON_SWIPE_LEFT,
    EVENT_ON_SWIPE_RIGHT,
];

pub fn supported_events_for(component_type: &str) -> &'static [&'static str] {
    match component_type {
        "Button" => &[
            EVENT_ON_CLICK,
            EVENT_ON_LONG_PRESS,
            EVENT_ON_SWIPE_LEFT,
            EVENT_ON_SWIPE_RIGHT,
        ],
        "TextInput" => &[
            EVENT_ON_CHANGE,
            EVENT_ON_SUBMIT,
            EVENT_ON_FOCUS,
            EVENT_ON_BLUR,
        ],
        "CheckBox" | "RadioButton" | "ComboBox" => &[EVENT_ON_CLICK, EVENT_ON_CHANGE],
        "Memo" => &[EVENT_ON_CHANGE, EVENT_ON_FOCUS, EVENT_ON_BLUR],
        "ProgressBar" => &[],
        // O `onChange` é a resposta do aparelho que chega neles: a foto e a localização.
        "Image" | "Text" => &[
            EVENT_ON_CHANGE,
            EVENT_ON_CLICK,
            EVENT_ON_SWIPE_LEFT,
            EVENT_ON_SWIPE_RIGHT,
        ],
        "GroupBox" => &[EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT],
        "Switch" => &[EVENT_ON_CHANGE],
        "Slider" => &[EVENT_ON_CHANGE],
        // A aba que virou é a mudança: o autor amarra ali o que depende de qual página está na
        // frente. Uma `TabPage` não tem gesto próprio — quem responde é o `PageControl` dela.
        "PageControl" => &[EVENT_ON_CHANGE],
        "TabPage" => &[],
        "ScrollView" => &[EVENT_ON_SCROLL, EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT],
        "ListView" => &[
            EVENT_ON_CHANGE,
            EVENT_ON_SCROLL,
            EVENT_ON_SWIPE_LEFT,
            EVENT_ON_SWIPE_RIGHT,
        ],
        _ => &[EVENT_ON_CLICK, EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT],
    }
}
