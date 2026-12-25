use std::collections::HashMap;

use crate::aparelho::{Pedido, Resposta};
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
    /// O que os handlers pediram ao aparelho e ainda não foi atendido.
    pub(crate) pedidos: Vec<Pedido>,
    /// A última posição que o aparelho informou.
    pub(crate) posicao: Option<(f64, f64)>,
}

impl App {
    pub(crate) fn new(state: HashMap<String, ComponentState>) -> Self {
        Self {
            state,
            message: None,
            nav: None,
            datasets: HashMap::new(),
            pedidos: Vec::new(),
            posicao: None,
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
                WidgetKind::ComboBox | WidgetKind::ListView => {
                    self.set_selected(&achado.nome, achado.cursor);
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

    /// Abre a câmera. A foto aparece no componente Imagem `destino`, e o "ao mudar" dele
    /// é chamado.
    pub fn tirar_foto(&mut self, destino: &str) {
        self.pedidos.push(Pedido::Foto(destino.to_string()));
    }

    /// Como [`tirar_foto`](Self::tirar_foto), com uma foto que já está no aparelho.
    pub fn escolher_foto(&mut self, destino: &str) {
        self.pedidos.push(Pedido::Galeria(destino.to_string()));
    }

    /// O arquivo que o componente Imagem está mostrando.
    pub fn foto(&self, nome: &str) -> Option<&str> {
        let caminho = self.state.get(nome)?.image.as_str();
        (!caminho.is_empty()).then_some(caminho)
    }

    /// Mostra num componente Imagem um arquivo PNG ou JPEG; vazio tira a foto.
    pub fn mostrar_foto(&mut self, nome: &str, caminho: &str) {
        self.entry(nome).image = caminho.to_string();
    }

    /// Pede a localização, com a permissão se ainda faltar. Ela é escrita no componente
    /// `destino` como `latitude, longitude`, e o "ao mudar" dele é chamado.
    pub fn pedir_localizacao(&mut self, destino: &str) {
        self.pedidos.push(Pedido::Localizacao(destino.to_string()));
    }

    /// A última posição recebida: latitude e longitude.
    pub fn localizacao(&self) -> Option<(f64, f64)> {
        self.posicao
    }

    /// Vibra o celular por tantos milissegundos.
    pub fn vibrar(&mut self, milissegundos: u32) {
        self.pedidos.push(Pedido::Vibrar(milissegundos));
    }

    /// Abre a folha de compartilhar do aparelho com o texto.
    pub fn compartilhar(&mut self, texto: &str) {
        self.pedidos.push(Pedido::Compartilhar(texto.to_string()));
    }

    /// Abre o endereço no app que o aparelho usa para ele (`https:`, `tel:`, `mailto:`…).
    pub fn abrir_link(&mut self, endereco: &str) {
        self.pedidos.push(Pedido::AbrirLink(endereco.to_string()));
    }

    /// Guarda o que o aparelho respondeu e devolve o componente que mudou.
    pub(crate) fn receber(&mut self, resposta: Resposta) -> Option<String> {
        match resposta {
            Resposta::Foto { destino, caminho } => {
                self.mostrar_foto(&destino, &caminho);
                Some(destino)
            }
            Resposta::Local {
                destino,
                latitude,
                longitude,
            } => {
                self.posicao = Some((latitude, longitude));
                self.set_text(&destino, &format!("{latitude:.5}, {longitude:.5}"));
                Some(destino)
            }
            Resposta::Nada => None,
            Resposta::Erro(aviso) => {
                self.message(&aviso);
                None
            }
        }
    }

    /// Os pedidos ainda não atendidos, que saem da fila.
    pub fn tomar_pedidos(&mut self) -> Vec<Pedido> {
        std::mem::take(&mut self.pedidos)
    }

    fn entry(&mut self, name: &str) -> &mut ComponentState {
        self.state.entry(name.to_string()).or_default()
    }
}

/// Altura de uma linha do ListView. Fixa, como no `TListBox` do Delphi: o que não
/// cabe na caixa rola com a roda do mouse, em vez de espremer as linhas.
pub const LINHA_DA_LISTA: f32 = 22.0;

/// A fonte e a coluna que alimentam um componente de lista. `None` quando a ligação
/// aponta para uma fonte que não está aberta — aí a lista vive dos itens do desenho.
pub fn ligacao_da_lista<'a>(widget: &Widget, app: &'a App) -> Option<(&'a Dataset, String)> {
    let (fonte, campo) = widget.bind.as_ref()?;
    Some((app.fonte(fonte)?, campo.clone()))
}

/// As opções que a caixa mostra na suspensa: a coluna inteira da fonte ligada, ou os
/// itens escritos no desenho. É a única que materializa o texto — a pintura da lista e
/// a roda do mouse pedem a fatia e a contagem, não a coluna toda.
pub fn opcoes_da_caixa(widget: &Widget, app: &App) -> Vec<String> {
    match ligacao_da_lista(widget, app) {
        Some((dataset, campo)) => dataset.textos(&campo),
        None => widget.props.items.clone(),
    }
}

/// Quantas opções a caixa tem, sem materializar o texto. A roda do mouse e o clique
/// só precisam da contagem — é ela que diz até onde rolar e até onde escolher — e uma
/// fonte com milhares de registros não pode pagar uma coluna inteira de `String` por
/// quadro para isso.
pub fn contagem_da_caixa(widget: &Widget, app: &App) -> usize {
    match ligacao_da_lista(widget, app) {
        Some((dataset, campo)) => dataset.total_da_coluna(&campo),
        None => widget.props.items.len(),
    }
}

/// A opção que a caixa mostra fechada: o texto do registro no índice `linha`. Ler uma
/// linha não precisa da coluna inteira.
pub fn opcao_da_caixa(widget: &Widget, app: &App, linha: usize) -> String {
    match ligacao_da_lista(widget, app) {
        Some((dataset, campo)) => dataset
            .textos_na_faixa(&campo, linha, linha + 1)
            .first()
            .cloned()
            .unwrap_or_default(),
        None => widget.props.items.get(linha).cloned().unwrap_or_default(),
    }
}

/// Clique numa opção de caixa ligada: move o cursor da fonte, que é o que faz os
/// outros componentes da tela acompanharem o registro — o efeito do DBGrid e do
/// DBLookupComboBox. Diz se o registro mudou, para o handler não rodar à toa em
/// clique repetido.
pub fn escolher_opcao(widget: &Widget, app: &mut App, linha: usize) -> bool {
    let Some((fonte, _)) = widget.bind.as_ref() else {
        return false;
    };
    match app.fonte_mut(fonte) {
        Some(dataset) if linha < dataset.total() && dataset.cursor() != linha => {
            dataset.ir_para(linha);
            true
        }
        _ => false,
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
    /// Linha da coluna que está no cursor: o que a caixa marca.
    cursor: usize,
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
            cursor: dataset.cursor(),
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
            image: String::new(),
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

/// Igual a [`run_project_data`], mas com o relógio das fontes vivas: cada entrada é
/// `(nome, origem para o app, prazo em segundos)` do manifesto, e `leitor` é a função
/// que abre a origem (`data::recarregar` no app gerado). Quando o prazo vence a
/// origem é lida numa thread e a tela acompanha — com a janela parada. É a entrada
/// do `main.rs` gerado quando o projeto declara alguma fonte viva.
pub fn run_project_vivo(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: Vec<(&str, Dataset)>,
    vivas: Vec<(&str, &str, u32)>,
    leitor: crate::vivo::Leitor,
) {
    crate::gpu::run_project_vivo(title, start, screens, fontes, vivas, leitor);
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
    fn a_lista_ligada_le_a_coluna_e_o_clique_move_o_cursor() {
        let mut root = Widget::container("Painel");
        root.children
            .push(Widget::text("Cliente").bind("pedido", "cliente"));
        root.children
            .push(Widget::list_view("Clientes").bind("pedido", "cliente"));
        let lista = &root.children[1];

        let mut app = App::new(HashMap::new());
        seed_state(&root, &mut app.state);
        app.datasets.insert("pedido".into(), pedidos());
        assert_eq!(opcoes_da_caixa(lista, &app), ["Ana", "Bruno"]);
        app.aplicar_ligacoes(&root);
        assert_eq!(app.text("Cliente"), Some("Ana"), "o cursor começa no 1º");

        assert!(escolher_opcao(lista, &mut app, 1));
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 1);
        app.aplicar_ligacoes(&root);
        assert_eq!(
            app.text("Cliente"),
            Some("Bruno"),
            "clicar a linha troca o registro da tela inteira"
        );

        assert!(
            !escolher_opcao(lista, &mut app, 1),
            "clique na linha atual não repete a ação"
        );
        assert!(
            !escolher_opcao(lista, &mut app, 9),
            "linha fora da fonte não existe"
        );

        // Sem fonte, a lista vive dos itens escritos no desenho.
        let solta = Widget::list_view("Cor").items(&["azul", "verde"]);
        assert_eq!(opcoes_da_caixa(&solta, &app), ["azul", "verde"]);
        assert!(
            !escolher_opcao(&solta, &mut app, 0),
            "sem fonte não há cursor para mover"
        );
    }

    /// A contagem e a opção única que a pintura e a roda pedem sem materializar a
    /// coluna inteira: uma fonte grande não pode pagar o texto todo por quadro.
    #[test]
    fn a_contagem_e_a_opcao_da_caixa_leram_a_fatia_de_um_registro() {
        let lista = Widget::list_view("Clientes").bind("pedido", "cliente");
        let caixa = Widget::combo_box("Fornecedor").bind("pedido", "cliente");
        let mut app = App::new(HashMap::new());
        app.datasets.insert("pedido".into(), pedidos());
        assert_eq!(contagem_da_caixa(&lista, &app), 2);
        assert_eq!(contagem_da_caixa(&caixa, &app), 2);
        assert_eq!(opcao_da_caixa(&caixa, &app, 1), "Bruno");
        assert_eq!(
            opcao_da_caixa(&caixa, &app, 9),
            "",
            "fora da fonte não há o que ler"
        );

        let sem_coluna = Widget::list_view("Clientes").bind("pedido", "inexistente");
        assert_eq!(contagem_da_caixa(&sem_coluna, &app), 0);

        let solta = Widget::list_view("Cor").items(&["azul", "verde"]);
        assert_eq!(contagem_da_caixa(&solta, &app), 2);
        assert_eq!(opcao_da_caixa(&solta, &app, 1), "verde");
    }

    /// O `DBLookupComboBox`: a lista suspensa é a coluna da fonte e o valor da caixa
    /// é o registro marcado — escolher ali move o cursor como escolher na grade.
    #[test]
    fn a_caixa_ligada_le_a_coluna_e_a_escolha_move_o_cursor() {
        let mut root = Widget::container("Painel");
        root.children
            .push(Widget::combo_box("Fornecedor").bind("pedido", "cliente"));
        root.children
            .push(Widget::text("Cliente").bind("pedido", "cliente"));
        let caixa = &root.children[0];

        let mut app = App::new(HashMap::new());
        seed_state(&root, &mut app.state);
        app.datasets.insert("pedido".into(), pedidos());
        assert_eq!(opcoes_da_caixa(caixa, &app), ["Ana", "Bruno"]);
        app.aplicar_ligacoes(&root);
        assert_eq!(app.selected("Fornecedor"), Some(0), "abre no 1º registro");

        assert!(escolher_opcao(caixa, &mut app, 1));
        app.aplicar_ligacoes(&root);
        assert_eq!(app.fonte("pedido").unwrap().cursor(), 1);
        assert_eq!(
            app.selected("Fornecedor"),
            Some(1),
            "a caixa acompanha o cursor andado por outro caminho"
        );
        assert_eq!(
            app.text("Cliente"),
            Some("Bruno"),
            "escolher na caixa troca o registro da tela inteira"
        );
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
