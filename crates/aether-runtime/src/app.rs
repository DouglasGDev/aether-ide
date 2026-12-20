use std::collections::HashMap;

use crate::{state::ComponentState, widget::Widget};

/// Handle passado aos handlers do usuário durante a execução da tela.
pub struct App {
    pub(crate) state: HashMap<String, ComponentState>,
    pub(crate) message: Option<String>,
}

impl App {
    pub(crate) fn new(state: HashMap<String, ComponentState>) -> Self {
        Self {
            state,
            message: None,
        }
    }

    pub fn state(&self, name: &str) -> Option<&ComponentState> {
        self.state.get(name)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.state.get(name).map(|s| s.text.as_str())
    }

    pub fn checked(&self, name: &str) -> Option<bool> {
        self.state.get(name).map(|s| s.checked)
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        self.state.get(name).map(|s| s.value)
    }

    pub fn selected(&self, name: &str) -> Option<usize> {
        self.state.get(name).map(|s| s.selected)
    }

    pub fn set_text(&mut self, name: &str, value: &str) {
        self.entry(name).text = value.to_string();
    }

    pub fn set_checked(&mut self, name: &str, value: bool) {
        self.entry(name).checked = value;
    }

    pub fn set_value(&mut self, name: &str, value: f64) {
        self.entry(name).value = value;
    }

    pub fn set_selected(&mut self, name: &str, index: usize) {
        self.entry(name).selected = index;
    }

    /// Mostra uma mensagem temporária na barra inferior da tela.
    pub fn message(&mut self, text: &str) {
        self.message = Some(text.to_string());
    }

    fn entry(&mut self, name: &str) -> &mut ComponentState {
        self.state.entry(name.to_string()).or_default()
    }
}

/// Preenche o estado inicial a partir dos valores declarados no design.
pub(crate) fn seed_state(widget: &Widget, state: &mut HashMap<String, ComponentState>) {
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

/// Abre a janela desktop com a tela gerada. Chamado pelo `main.rs` gerado.
pub fn run(title: &str, root: crate::widget::Widget) {
    crate::gpu::run(title, root);
}

/// Igual a [`run`], mas com os tokens de design e a biblioteca de classes do
/// documento — versão que o código gerado pelo IDE usa.
pub fn run_styled(title: &str, root: crate::widget::Widget, context: &crate::style::StyleContext) {
    crate::gpu::run_styled(title, root, context);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_state_roundtrip_and_message() {
        let mut state = HashMap::new();
        state.insert(
            "Edit_1".into(),
            ComponentState {
                text: "oi".into(),
                ..Default::default()
            },
        );
        let mut app = App::new(state);
        assert_eq!(app.text("Edit_1"), Some("oi"));
        app.set_text("Edit_1", "tchau");
        assert_eq!(app.text("Edit_1"), Some("tchau"));
        app.set_checked("Check_2", true);
        assert_eq!(app.checked("Check_2"), Some(true));
        app.message("pronto");
        assert_eq!(app.message.as_deref(), Some("pronto"));
    }
}
