use std::collections::HashMap;

use crate::state::ComponentState;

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

/// Abre a janela desktop com a tela gerada. Chamado pelo `main.rs` gerado.
pub fn run(title: &str, root: crate::widget::Widget) {
    let size = [
        (root.width.max(240.0) + 16.0),
        (root.height.max(320.0) + 16.0),
    ];
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size([320.0, 480.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            aether_widgets::ui::configure(&cc.egui_ctx);
            Ok(Box::new(crate::render::DesktopApp::new(root)))
        }),
    );
    if let Err(error) = result {
        eprintln!("aether-runtime: não foi possível abrir a janela: {error}");
    }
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
