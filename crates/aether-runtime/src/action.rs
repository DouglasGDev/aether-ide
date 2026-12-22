//! A ação que o autor declara no desenho, sem escrever uma linha de código.
//!
//! Um app gerado tem `fn(&mut App)` compilado em cada evento e nada aqui roda.
//! Um desenho ainda sem código tem só a declaração — é por ela que o runtime
//! move o cursor da fonte e troca de tela, e é por ela que o validador prova que
//! a ação faz o que a janela de propriedades promete.

use aether_core::CursorOp;

use crate::app::{App, NavAction};
use crate::widget::Widget;

/// O efeito de um evento: mexer numa fonte, ir para outra tela, ou ambos.
#[derive(Debug, Clone, PartialEq)]
pub struct AcaoDeclarada {
    /// Nome da função que o autor escolheu, só para o relatório apontar ela.
    pub funcao: String,
    pub nav: Option<NavAction>,
    pub cursor: Option<(String, CursorOp)>,
}

impl AcaoDeclarada {
    pub fn nova(funcao: &str) -> Self {
        Self {
            funcao: funcao.to_string(),
            nav: None,
            cursor: None,
        }
    }

    pub fn indo_para(mut self, tela: &str, empilhar: bool) -> Self {
        self.nav = Some(if empilhar {
            NavAction::Push(tela.to_string())
        } else {
            NavAction::Goto(tela.to_string())
        });
        self
    }

    pub fn voltando(mut self) -> Self {
        self.nav = Some(NavAction::Back);
        self
    }

    pub fn movendo(mut self, fonte: &str, op: CursorOp) -> Self {
        self.cursor = Some((fonte.to_string(), op));
        self
    }

    /// O que a tela faz depois desta ação, em uma linha: `cardápio (trocar)` ou
    /// `pedido.proximo`. É o texto que o validador imprime no inventário.
    pub fn destino(&self) -> Option<String> {
        let nav = match self.nav.as_ref()? {
            NavAction::Goto(tela) => format!("{tela} (trocar)"),
            NavAction::Push(tela) => format!("{tela} (empilhar)"),
            NavAction::Back => "voltar".to_string(),
        };
        Some(nav)
    }

    /// Atende a declaração: primeiro a fonte, depois a tela — a ordem que o
    /// `DBNavigator` do Delphi observa ao sair de uma tela com registro em edição.
    pub fn atender(&self, app: &mut App) {
        if let Some((fonte, op)) = &self.cursor
            && let Some(dataset) = app.fonte_mut(fonte)
        {
            dataset.mover_para(*op);
        }
        match &self.nav {
            Some(NavAction::Goto(tela)) => app.goto(tela),
            Some(NavAction::Push(tela)) => app.push(tela),
            Some(NavAction::Back) => app.back(),
            None => {
                // Sem navegação e sem cursor a ação é só o código do autor; o
                // desenho não tem o que provar aqui.
                if self.cursor.is_none() {
                    app.message(&format!("executou {}", self.funcao));
                }
            }
        }
    }
}

/// Roda o evento de um widget: o handler compilado tem prioridade e a declaração
/// do desenho entra só quando não há handler — assim um app gerado não faz duas
/// vezes a mesma navegação. Devolve `true` quando algo rodou.
pub fn atender_evento(widget: &Widget, event: &str, app: &mut App) -> bool {
    if let Some((_, handler)) = widget.handlers.iter().find(|(name, _)| *name == event) {
        handler(app);
        return true;
    }
    if let Some((_, acao)) = widget.acao.iter().find(|(name, _)| *name == event) {
        acao.atender(app);
        return true;
    }
    false
}
