use std::collections::HashMap;

use crate::{state::ComponentState, style::StyleContext, widget::Widget};

/// Fábrica de uma tela do app: a árvore pronta + os tokens do documento dela.
/// O `main.rs` gerado entrega uma lista dessas para o runtime abrir o projeto.
pub type ScreenFn = fn() -> (Widget, StyleContext);

/// Troca de tela pedida por um handler e atendida pelo Runner no mesmo frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavAction {
    /// Mostra a tela no lugar da atual.
    Goto(String),
    /// Mostra a tela guardando a atual no histórico.
    Push(String),
    /// Desempilha para a tela de onde veio.
    Back,
}

/// Handle passado aos handlers do usuário durante a execução da tela.
pub struct App {
    pub(crate) state: HashMap<String, ComponentState>,
    pub(crate) message: Option<String>,
    pub(crate) nav: Option<NavAction>,
}

impl App {
    pub(crate) fn new(state: HashMap<String, ComponentState>) -> Self {
        Self {
            state,
            message: None,
            nav: None,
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

    /// Troca para outra tela do projeto, sem guardar a atual.
    pub fn goto(&mut self, screen: &str) {
        self.nav = Some(NavAction::Goto(screen.to_string()));
    }

    /// Mostra outra tela guardando a atual: [`App::back`] volta para ela.
    pub fn push(&mut self, screen: &str) {
        self.nav = Some(NavAction::Push(screen.to_string()));
    }

    /// Desempilha para a tela anterior do histórico.
    pub fn back(&mut self) {
        self.nav = Some(NavAction::Back);
    }

    /// Tela pedida pelo handler, se houver.
    pub fn nav_request(&self) -> Option<&NavAction> {
        self.nav.as_ref()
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

/// Abre a janela com o app inteiro do projeto: todas as telas e a
/// navegação entre elas. Chamado pelo `main.rs` gerado de um `.aetherproj`.
pub fn run_project(title: &str, start: &str, screens: &[(&str, ScreenFn)]) {
    crate::gpu::run_project(title, start, screens);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_handler_pode_pedir_navegacao() {
        let mut app = App::new(HashMap::new());
        app.push("Cadastro");
        assert_eq!(
            app.nav_request(),
            Some(&NavAction::Push("Cadastro".to_string()))
        );
        app.back();
        assert_eq!(app.nav_request(), Some(&NavAction::Back));
        app.goto("TelaPrincipal");
        assert_eq!(
            app.nav_request(),
            Some(&NavAction::Goto("TelaPrincipal".to_string()))
        );
    }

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
