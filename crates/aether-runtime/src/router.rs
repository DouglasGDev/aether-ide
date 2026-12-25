//! Roteamento de telas do app gerado, sem janela e sem GPU: é o mesmo código que
//! o `Runner` executa quando um handler pede `goto`/`push`/`back`, então dá para
//! validar a navegação — e o estado que cada tela carrega — num teste.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::app::{App, NavAction, ScreenFn, seed_state};
use crate::state::ComponentState;
use crate::style::StyleContext;
use crate::widget::Widget;

/// Fábrica de tela que pode carregar dados capturados — é o que permite rodar um
/// `.aether` direto, sem gerar código. O `main.rs` gerado entrega ponteiros de
/// função normais e o [`Router::novo`] os embrulha aqui.
pub type TelaFn = Rc<dyn Fn() -> (Widget, StyleContext)>;

/// Junta o desenho novo com o que o usuário fez no antigo: onde o desenho não mudou o
/// valor, vale o do usuário.
pub(crate) fn mesclar_estado(
    antes: &HashMap<String, ComponentState>,
    agora: HashMap<String, ComponentState>,
    usado: &HashMap<String, ComponentState>,
) -> HashMap<String, ComponentState> {
    agora
        .into_iter()
        .map(|(nome, novo)| match usado.get(&nome) {
            Some(valor) if antes.get(&nome) == Some(&novo) => (nome, valor.clone()),
            _ => (nome, novo),
        })
        .collect()
}

/// O mapa de telas do projeto com a tela aberta e o histórico para trás.
#[derive(Default, Clone)]
pub struct Router {
    screens: Vec<(String, TelaFn)>,
    current: String,
    stack: Vec<String>,
    states: HashMap<String, HashMap<String, ComponentState>>,
}

impl fmt::Debug for Router {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Router")
            .field("telas", &self.telas())
            .field("current", &self.current)
            .field("stack", &self.stack)
            .finish()
    }
}

impl Router {
    /// App de tela única: sem registro, navegar avisa em vez de sumir a tela.
    pub fn novo(start: &str, screens: Vec<(String, ScreenFn)>) -> Self {
        Self::com_telas(
            start,
            screens
                .into_iter()
                .map(|(nome, build)| (nome, Rc::new(build) as TelaFn))
                .collect(),
        )
    }

    /// Registro com fábricas que capturam contexto, como as telas de um desenho.
    pub fn com_telas(start: &str, screens: Vec<(String, TelaFn)>) -> Self {
        let current = if screens.iter().any(|(nome, _)| *nome == start) {
            start.to_string()
        } else {
            screens
                .first()
                .map(|(nome, _)| nome.clone())
                .unwrap_or_default()
        };
        Self {
            screens,
            current,
            stack: Vec::new(),
            states: HashMap::new(),
        }
    }

    /// Traz o que foi feito nas telas que `anterior` guardou — recarregar o desenho não
    /// apaga o formulário preenchido na tela de trás.
    pub(crate) fn herdar(&mut self, anterior: &Router) {
        for (tela, usado) in &anterior.states {
            let (Some(antes), Some(agora)) = (anterior.padrao(tela), self.padrao(tela)) else {
                continue;
            };
            self.states
                .insert(tela.clone(), mesclar_estado(&antes, agora, usado));
        }
    }

    /// O estado com que a tela nasce.
    fn padrao(&self, nome: &str) -> Option<HashMap<String, ComponentState>> {
        let (_, build) = self.screens.iter().find(|(tela, _)| tela == nome)?;
        let (mut root, context) = build();
        context.resolve(&mut root);
        let mut state = HashMap::new();
        seed_state(&root, &mut state);
        Some(state)
    }

    pub fn atual(&self) -> &str {
        &self.current
    }

    pub fn historico(&self) -> &[String] {
        &self.stack
    }

    pub fn telas(&self) -> Vec<String> {
        self.screens.iter().map(|(nome, _)| nome.clone()).collect()
    }

    pub fn tem_registro(&self) -> bool {
        !self.screens.is_empty()
    }

    /// A tela inicial pronta: árvore com a cascata aplicada.
    pub fn abrir_inicio(&self) -> Option<Widget> {
        let build = self
            .screens
            .iter()
            .find(|(nome, _)| *nome == self.current)
            .map(|(_, build)| build.clone())?;
        let (mut root, context) = build();
        context.resolve(&mut root);
        Some(root)
    }

    /// Atende o `goto`/`push`/`back` que o handler pediu. Devolve a nova tela
    /// quando ela trocou; o chamador limpa o que dependia da árvore antiga.
    pub fn atender(&mut self, app: &mut App) -> Option<Widget> {
        let action = app.nav.take()?;
        if self.screens.is_empty() {
            if !matches!(action, NavAction::Back) {
                app.message = Some("o app tem uma tela só — gere o projeto para navegar".into());
            }
            return None;
        }
        let nome = match &action {
            NavAction::Back => self.stack.pop()?,
            NavAction::Goto(nome) | NavAction::Push(nome) => nome.clone(),
        };
        let Some(build) = self
            .screens
            .iter()
            .find(|(screen, _)| *screen == nome)
            .map(|(_, build)| build.clone())
        else {
            app.message = Some(format!("tela fora do projeto: {nome}"));
            return None;
        };
        if matches!(action, NavAction::Push(_)) {
            self.stack.retain(|screen| *screen != nome);
            self.stack.push(self.current.clone());
        }
        let (mut root, context) = build();
        context.resolve(&mut root);
        self.states
            .insert(self.current.clone(), std::mem::take(&mut app.state));
        let mut state = self.states.get(&nome).cloned().unwrap_or_default();
        if state.is_empty() {
            seed_state(&root, &mut state);
        }
        let mensagem = app.message.take();
        // A fonte é do projeto, não da tela: voltar não recomeça o cursor.
        let datasets = std::mem::take(&mut app.datasets);
        app.state = state;
        app.message = mensagem;
        app.datasets = datasets;
        self.current = nome;
        Some(root)
    }
}
