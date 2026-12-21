use std::collections::HashMap;

use crate::data::Dataset;
use crate::state::ComponentState;
use crate::style::StyleContext;
use crate::widget::{Widget, WidgetKind};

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
    /// Fontes abertas do projeto, por nome — o que os handlers mexem o cursor.
    pub(crate) datasets: HashMap<String, Dataset>,
}

impl App {
    pub(crate) fn new(state: HashMap<String, ComponentState>) -> Self {
        Self {
            state,
            message: None,
            nav: None,
            datasets: HashMap::new(),
        }
    }

    /// A fonte aberta, para ler o registro atual.
    pub fn fonte(&self, nome: &str) -> Option<&Dataset> {
        self.datasets.get(nome)
    }

    /// A fonte aberta, para mover o cursor e editar o registro.
    pub fn fonte_mut(&mut self, nome: &str) -> Option<&mut Dataset> {
        self.datasets.get_mut(nome)
    }

    /// O app tem dados? É o que faz a tela trocar de registro sozinha ao navegar.
    pub fn tem_fontes(&self) -> bool {
        !self.datasets.is_empty()
    }

    /// Alguma fonte mexeu desde a última vez? O Runner recoloca os valores na tela.
    pub fn fontes_mudaram(&mut self) -> bool {
        let mut mudou = false;
        for dataset in self.datasets.values_mut() {
            mudou |= dataset.mudou();
        }
        mudou
    }

    /// Escreve o registro atual nos widgets ligados — o que o `TDataSource` faz
    /// quando o cursor anda ou um campo muda.
    pub fn aplicar_ligacoes(&mut self, root: &Widget) {
        let mut achados: Vec<Ligacao> = Vec::new();
        coletar_ligacoes(root, &self.datasets, &mut achados);
        for achado in achados {
            match achado.kind {
                WidgetKind::Text | WidgetKind::TextInput | WidgetKind::Memo => {
                    self.set_text(&achado.nome, &achado.texto);
                }
                WidgetKind::CheckBox | WidgetKind::Switch => {
                    let ligado = achado.logico.unwrap_or(false);
                    self.set_checked(&achado.nome, ligado);
                }
                WidgetKind::Slider => {
                    if let Some(valor) = achado.numero {
                        let valor = valor.clamp(achado.min, achado.max);
                        self.set_value(&achado.nome, valor);
                    }
                }
                _ => {}
            }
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

/// O que uma ligação resolveu no registro atual da fonte.
struct Ligacao {
    nome: String,
    kind: WidgetKind,
    texto: String,
    numero: Option<f64>,
    logico: Option<bool>,
    min: f64,
    max: f64,
}

fn coletar_ligacoes(widget: &Widget, datasets: &HashMap<String, Dataset>, out: &mut Vec<Ligacao>) {
    if let Some((fonte, campo)) = &widget.bind
        && let Some(dataset) = datasets.get(fonte)
    {
        out.push(Ligacao {
            nome: widget.name.clone(),
            kind: widget.kind,
            texto: dataset.texto(campo),
            numero: dataset.numero(campo),
            logico: dataset.logico(campo),
            min: widget.props.min,
            max: widget.props.max,
        });
    }
    for child in &widget.children {
        coletar_ligacoes(child, datasets, out);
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

/// Igual a [`run_project`], mas com as fontes de dados do projeto abertas — é a
/// entrada do `main.rs` gerado quando o manifesto declara alguma fonte.
pub fn run_project_data(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: Vec<(&str, Dataset)>,
) {
    crate::gpu::run_project_data(title, start, screens, fontes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{DataValue, FieldType};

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

    fn pedidos() -> Dataset {
        Dataset::novo("pedido")
            .coluna("cliente", FieldType::Texto)
            .coluna("pago", FieldType::Logico)
            .coluna("total", FieldType::Decimal)
            .linha(vec![
                DataValue::texto("Ana"),
                DataValue::logico(true),
                DataValue::Decimal(90.0),
            ])
            .linha(vec![
                DataValue::texto("Bruno"),
                DataValue::logico(false),
                DataValue::Decimal(15.0),
            ])
    }

    #[test]
    fn o_registro_atual_manda_no_widget_ligado() {
        let mut root = Widget::container("Painel");
        root.children
            .push(Widget::text("Cliente").bind("pedido", "cliente"));
        root.children
            .push(Widget::check_box("Pago").bind("pedido", "pago"));
        root.children.push(
            Widget::slider("Desconto")
                .range(0.0, 50.0)
                .bind("pedido", "total"),
        );
        let mut state = HashMap::new();
        seed_state(&root, &mut state);
        assert_eq!(
            state["Cliente"].text, "",
            "o design ainda manda até aplicar"
        );

        let mut app = App::new(state);
        app.datasets.insert("pedido".into(), pedidos());
        app.aplicar_ligacoes(&root);
        assert_eq!(app.text("Cliente"), Some("Ana"));
        assert_eq!(app.checked("Pago"), Some(true));
        assert_eq!(
            app.value("Desconto"),
            Some(50.0),
            "fora do range, entra o teto"
        );

        app.fonte_mut("pedido").unwrap().proximo();
        assert!(app.fontes_mudaram());
        app.aplicar_ligacoes(&root);
        assert_eq!(app.text("Cliente"), Some("Bruno"));
        assert_eq!(app.checked("Pago"), Some(false));
        assert_eq!(app.value("Desconto"), Some(15.0));
        assert!(!app.fontes_mudaram(), "a mudança já foi consumida");
    }

    #[test]
    fn ligacao_de_fonte_que_nao_existe_nao_toca_no_estado() {
        let mut root = Widget::container("Painel");
        root.children.push(
            Widget::text("Cliente")
                .text_value("do design")
                .bind("some", "cliente"),
        );
        let mut app = App::new(HashMap::new());
        app.aplicar_ligacoes(&root);
        assert_eq!(app.text("Cliente"), None);
        assert_eq!(root.children[0].props.text, "do design");
    }
}
