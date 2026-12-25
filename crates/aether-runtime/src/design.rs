//! Roda o `.aether` sem gerar código: a mesma árvore que o codegen escreve em
//! `screens/*.rs`, montada em memória com a ação declarada no lugar do handler.
//!
//! É por aqui que o validador confere navegação, cursor da fonte e cor de letra de
//! um desenho que o autor ainda não compilou — com o [`crate::Probe`] no lugar da
//! janela.

use std::collections::HashMap;
use std::rc::Rc;

use aether_core::{
    Color, ComponentId, ComponentNode, ComponentType, DesignDocument, Dimension, EventHandler,
    NavMode, PropertyValue, RUNTIME_EVENTS, supported_events_for,
};

use crate::action::AcaoDeclarada;
use crate::data::Dataset;
use crate::layout::{RectF, flatten, resolve_na_janela};
use crate::router::{Router, TelaFn};
use crate::style::StyleContext;
use crate::widget::Widget;

/// Os eventos que o runtime desktop dispara, como `&'static str` para o widget.
fn evento_runtime(nome: &str) -> Option<&'static str> {
    [
        aether_core::EVENT_ON_CLICK,
        aether_core::EVENT_ON_LONG_PRESS,
        aether_core::EVENT_ON_CHANGE,
        aether_core::EVENT_ON_SUBMIT,
        aether_core::EVENT_ON_FOCUS,
        aether_core::EVENT_ON_BLUR,
        aether_core::EVENT_ON_SCROLL,
        aether_core::EVENT_ON_SWIPE_LEFT,
        aether_core::EVENT_ON_SWIPE_RIGHT,
    ]
    .into_iter()
    .find(|evento| *evento == nome)
}

/// Um componente do desenho virando widget: retângulo, estilo, ligação e ação.
pub fn widget_do_componente(node: &ComponentNode, doc: &DesignDocument) -> Widget {
    let nome = node
        .name
        .clone()
        .unwrap_or_else(|| format!("{:?}", node.component_type));
    let mut w = construir(&node.component_type, &nome);
    let (x, y, largura, altura) = if node.id == doc.root.id {
        (
            0.0,
            0.0,
            doc.metadata.target_width,
            doc.metadata.target_height,
        )
    } else {
        let largura = match node.layout.width {
            Dimension::Px(valor) => valor,
            Dimension::Percent(percentual) => doc.metadata.target_width * percentual / 100.0,
            Dimension::Auto => 120.0,
        };
        let altura = match node.layout.height {
            Dimension::Px(valor) => valor,
            Dimension::Percent(percentual) => doc.metadata.target_height * percentual / 100.0,
            Dimension::Auto => 40.0,
        };
        (node.layout.x, node.layout.y, largura, altura)
    };
    w = w.rect(x, y, largura, altura);
    if node.anchors.is_some() {
        w.anchors = node.anchors;
    }
    w.layout = node.layout.clone();
    w.id = node.id;
    w.accessible_name = node.accessible_name.clone();
    if !node.classes.is_empty() {
        let classes: Vec<&str> = node.classes.iter().map(String::as_str).collect();
        w = w.classes(&classes);
    }
    w = propriedades(node, w);
    if !node.visible {
        w = w.enabled(false);
    }
    if let Some(bind) = &node.data_bind {
        w = w.bind(&bind.fonte, &bind.campo);
    }
    for acao in acoes_do_no(node) {
        w = w.acao(acao.0, acao.1);
    }
    if node.component_type.accepts_children() || !node.children.is_empty() {
        w = w.children(
            node.children
                .iter()
                .map(|f| widget_do_componente(f, doc))
                .collect(),
        );
    }
    w
}

/// A tela do documento, pronta para o `Router`: árvore + tokens do próprio arquivo.
pub fn tela_do_documento(doc: &DesignDocument) -> (Widget, StyleContext) {
    let contexto = StyleContext::new(doc.theme.clone(), doc.styles.clone(), doc.mode);
    (widget_do_componente(&doc.root, doc), contexto)
}

/// Os retângulos de cada componente do documento, como o app os veria numa janela do
/// tamanho de `area`: flex distribuído, âncoras acompanhando a borda, neto no canto do
/// container. É a ponte que faz a prancheta do IDE desenhar a tela responsiva em vez das
/// coordenadas gravadas no arquivo.
///
/// Vem keyed por [`ComponentId`] porque nome de componente se repete de propósito no design
/// (`Ok`, `Ok_copia`, `Ok_copia2`) e o rect precisa voltar para o nó certo da árvore.
pub fn retangulos_do_documento(doc: &DesignDocument, area: RectF) -> HashMap<ComponentId, RectF> {
    let root = widget_do_componente(&doc.root, doc);
    let (rects, _) = resolve_na_janela(&root, area);
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(&root, &mut flat);
    flat.iter().zip(rects).map(|(w, r)| (w.id, r)).collect()
}

/// Registro de telas a partir dos desenhos abertos, sem codegen no meio.
pub fn router_dos_desenhos(start: &str, docs: &[(String, DesignDocument)]) -> Router {
    let telas: Vec<(String, TelaFn)> = docs
        .iter()
        .map(|(nome, doc)| {
            let doc = doc.clone();
            (
                nome.clone(),
                Rc::new(move || tela_do_documento(&doc)) as TelaFn,
            )
        })
        .collect();
    Router::com_telas(start, telas)
}

/// Uma fonte vazia por `DataSource` do manifesto — o esqueleto que o desenho declara.
pub fn fontes_do_projeto(projeto: &aether_core::AppProject) -> Vec<(String, Dataset)> {
    projeto
        .sources
        .iter()
        .map(|fonte| (fonte.nome.clone(), Dataset::desde(fonte)))
        .collect()
}

fn construir(kind: &ComponentType, nome: &str) -> Widget {
    match kind {
        ComponentType::Container | ComponentType::Custom(_) => Widget::container(nome),
        ComponentType::GroupBox => Widget::group_box(nome),
        ComponentType::ScrollView => Widget::scroll_view(nome),
        ComponentType::Text => Widget::text(nome),
        ComponentType::Memo => Widget::memo(nome),
        ComponentType::Image => Widget::image(nome),
        ComponentType::ListView => Widget::list_view(nome),
        ComponentType::Button => Widget::button(nome),
        ComponentType::TextInput => Widget::text_input(nome),
        ComponentType::CheckBox => Widget::check_box(nome),
        ComponentType::RadioButton => Widget::radio_button(nome),
        ComponentType::ComboBox => Widget::combo_box(nome),
        ComponentType::ProgressBar => Widget::progress_bar(nome),
        ComponentType::Slider => Widget::slider(nome),
        ComponentType::Switch => Widget::switch(nome),
        ComponentType::PageControl => Widget::page_control(nome),
        ComponentType::TabPage => Widget::tab_page(nome),
    }
}

fn propriedades(node: &ComponentNode, mut w: Widget) -> Widget {
    let texto_direto = matches!(
        node.component_type,
        ComponentType::Text | ComponentType::Memo | ComponentType::TextInput
    );
    if let Some(PropertyValue::String(s)) = node.properties.get("text") {
        w = if texto_direto {
            w.text_value(s.trim_end_matches('\n'))
        } else {
            w.label(s)
        };
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("label") {
        w = w.label(s);
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("placeholder") {
        w = w.placeholder(s);
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("caption") {
        w = w.caption(s);
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("items") {
        let itens: Vec<&str> = s
            .lines()
            .map(str::trim)
            .filter(|linha| !linha.is_empty())
            .collect();
        w = w.items(&itens);
    }
    if let Some(PropertyValue::Boolean(valor)) = node.properties.get("checked") {
        w = w.checked(*valor);
    }
    if let Some(PropertyValue::Boolean(valor)) = node.properties.get("enabled") {
        w = w.enabled(*valor);
    }
    if let Some(PropertyValue::Number(valor)) = node.properties.get("font_size") {
        w = w.font_size(*valor as f32);
    }
    if let Some(cor) = cor(node, "foreground") {
        w = w.color(cor);
    }
    if let Some(cor) = cor(node, "background") {
        w = w.background(cor);
    }
    let min = numero(node, "min");
    let max = numero(node, "max");
    if let (Some(min), Some(max)) = (min, max) {
        w = w.range(min, max);
    }
    if let Some(posicao) = numero(node, "position") {
        w = w.value(posicao);
    }
    if let Some(selecionado) = numero(node, "selected") {
        w = w.selected(selecionado as usize);
    }
    w
}

fn numero(node: &ComponentNode, chave: &str) -> Option<f64> {
    node.properties.get(chave).and_then(|valor| match valor {
        PropertyValue::Number(n) => Some(*n),
        _ => None,
    })
}

fn cor(node: &ComponentNode, chave: &str) -> Option<Color> {
    node.properties.get(chave).and_then(|valor| match valor {
        PropertyValue::Color(c) => Some(*c),
        _ => None,
    })
}

/// As ações de um componente, evento por evento — o que o autor amarrou na janela
/// de propriedades e o runtime vai atender sem código gerado.
pub fn acoes_do_no(node: &ComponentNode) -> Vec<(&'static str, AcaoDeclarada)> {
    let tipo = chave_do_tipo(&node.component_type);
    let mut saida = Vec::new();
    for event in supported_events_for(&tipo) {
        if !RUNTIME_EVENTS.contains(event) {
            continue;
        }
        let Some(nome) = evento_runtime(event) else {
            continue;
        };
        for binding in node
            .events
            .iter()
            .filter(|binding| binding.event_name == *event)
        {
            let funcao = match &binding.handler {
                EventHandler::CallFunction(nome) => nome.clone(),
                _ => String::new(),
            };
            if binding.nav.is_none() && binding.cursor.is_none() && funcao.is_empty() {
                continue;
            }
            let mut acao = AcaoDeclarada::nova(&funcao);
            if let Some(cursor) = &binding.cursor {
                acao = acao.movendo(&cursor.fonte, cursor.op);
            }
            if let Some(nav) = &binding.nav {
                acao = match nav.mode {
                    NavMode::Back => acao.voltando(),
                    NavMode::Replace => acao.indo_para(&nav.screen, false),
                    NavMode::Push => acao.indo_para(&nav.screen, true),
                };
            }
            saida.push((nome, acao));
        }
    }
    saida
}

fn chave_do_tipo(kind: &ComponentType) -> String {
    match kind {
        ComponentType::Custom(nome) => nome.clone(),
        outra => format!("{outra:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::Probe;
    use aether_core::{
        ComponentNode, CursorAction, CursorOp, DataField, DataSource, DataValue, EventBinding,
        FieldType, LayoutConstraints, NavTarget,
    };

    fn fonte() -> DataSource {
        DataSource {
            nome: "pedido".into(),
            campos: vec![
                DataField {
                    nome: "cliente".into(),
                    tipo: FieldType::Texto,
                },
                DataField {
                    nome: "itens".into(),
                    tipo: FieldType::Inteiro,
                },
            ],
            linhas: vec![
                vec![DataValue::texto("Ana"), DataValue::Inteiro(2)],
                vec![DataValue::texto("Bruno"), DataValue::Inteiro(5)],
            ],
            origem: None,
            ttl: None,
            escrita: None,
        }
    }

    fn botao(
        nome: &str,
        funcao: &str,
        nav: Option<NavTarget>,
        cursor: Option<CursorAction>,
    ) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::Button).with_name(nome);
        node.events.push(EventBinding {
            source: node.id,
            event_name: aether_core::EVENT_ON_CLICK.to_string(),
            handler: EventHandler::CallFunction(funcao.to_string()),
            nav,
            cursor,
        });
        node
    }

    fn rotulo(nome: &str, x: f32, y: f32) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::Text).with_name(nome);
        node.layout = LayoutConstraints {
            x,
            y,
            width: Dimension::Px(160.0),
            height: Dimension::Px(28.0),
            ..LayoutConstraints::default()
        };
        node
    }

    fn tela_de(nome: &str, filhos: Vec<ComponentNode>) -> DesignDocument {
        let mut doc = DesignDocument::new(nome);
        doc.root = ComponentNode::new(ComponentType::Container).with_name("Tela");
        doc.root.children = filhos;
        doc
    }

    fn sonda(pares: &[(&str, DesignDocument)]) -> Probe {
        Probe::desenho(
            pares[0].0,
            pares,
            vec![("pedido", Dataset::desde(&fonte()))],
        )
    }

    #[test]
    fn a_acao_declarada_abre_a_tela_e_o_voltar_date_o_caminho_de_volta() {
        let pedido = tela_de(
            "Pedido",
            vec![botao(
                "Ir",
                "abrir_cardapio_on_click",
                Some(NavTarget::to("Cardapio", NavMode::Push)),
                None,
            )],
        );
        let cardapio = tela_de(
            "Cardapio",
            vec![
                rotulo("Cliente", 20.0, 20.0).com_ligacao("pedido", "cliente"),
                botao("Volta", "voltar_on_click", Some(NavTarget::back()), None),
            ],
        );
        let pares = [("Pedido", pedido), ("Cardapio", cardapio)];
        let mut probe = sonda(&pares);
        assert_eq!(probe.tela_atual(), "Pedido");
        probe.clicar("Ir");
        assert_eq!(probe.tela_atual(), "Cardapio");
        assert_eq!(probe.historico().to_vec(), vec!["Pedido".to_string()]);
        assert_eq!(probe.texto("Cliente").as_deref(), Some("Ana"));
        probe.clicar("Volta");
        assert_eq!(probe.tela_atual(), "Pedido");
        assert!(probe.historico().is_empty());
    }

    /// A pressão longa declarada no desenho abre a tela na prévia: o runtime desktop mede o tempo
    /// do dedo, então o vínculo deixa de aviso e vira caminho andado — e o toque rápido no mesmo
    /// botão não leva a lugar nenhum.
    #[test]
    fn a_pressao_longa_declarada_no_desenho_abre_a_tela() {
        let mut segura = ComponentNode::new(ComponentType::Button).with_name("Segura");
        segura.events.push(EventBinding {
            source: segura.id,
            event_name: aether_core::EVENT_ON_LONG_PRESS.to_string(),
            handler: EventHandler::CallFunction("abrir_cardapio_on_long_press".into()),
            nav: Some(NavTarget::to("Cardapio", NavMode::Push)),
            cursor: None,
        });
        let pedido = tela_de("Pedido", vec![segura]);
        let cardapio = tela_de("Cardapio", vec![rotulo("Menu", 20.0, 20.0)]);
        let mut probe = sonda(&[("Pedido", pedido), ("Cardapio", cardapio)]);
        probe.clicar("Segura");
        assert_eq!(
            probe.tela_atual(),
            "Pedido",
            "o toque curto roubou o gesto longo"
        );
        probe.pressionar_longo("Segura");
        assert_eq!(probe.tela_atual(), "Cardapio");
    }

    #[test]
    fn o_cursor_do_desenho_move_a_fonte_e_a_tela_acompanha() {
        let doc = tela_de(
            "Pedido",
            vec![
                botao(
                    "Prox",
                    "proximo_on_click",
                    None,
                    Some(CursorAction::novo("pedido", CursorOp::Proximo)),
                ),
                rotulo("Cliente", 20.0, 120.0).com_ligacao("pedido", "cliente"),
            ],
        );
        let mut probe = sonda(&[("Pedido", doc)]);
        assert_eq!(probe.texto("Cliente").as_deref(), Some("Ana"));
        assert_eq!(
            probe.registro("pedido"),
            Some((1, 2)),
            "o desenho abre no primeiro registro"
        );
        probe.clicar("Prox");
        assert_eq!(probe.registro("pedido"), Some((2, 2)));
        assert_eq!(probe.texto("Cliente").as_deref(), Some("Bruno"));
    }

    #[test]
    fn a_acao_so_de_codigo_anuncia_o_que_rodou() {
        let doc = tela_de(
            "Pedido",
            vec![botao("Salvar", "confirmar_on_click", None, None)],
        );
        let mut probe = sonda(&[("Pedido", doc)]);
        probe.clicar("Salvar");
        assert_eq!(probe.mensagem(), Some("executou confirmar_on_click"));
    }

    #[test]
    fn a_cor_de_letra_do_desenho_e_medida_na_tela() {
        let branco = PropertyValue::Color(Color::rgb(1.0, 1.0, 1.0));
        let preto = PropertyValue::Color(Color::rgb(0.05, 0.05, 0.06));
        let mut cartao = ComponentNode::new(ComponentType::Container).with_name("Cartao");
        cartao.properties.set("background", branco.clone());
        cartao.layout = LayoutConstraints {
            x: 0.0,
            y: 0.0,
            width: Dimension::Px(360.0),
            height: Dimension::Px(300.0),
            ..LayoutConstraints::default()
        };
        let invisivel = rotulo("Invisivel", 20.0, 20.0)
            .with_property("text", PropertyValue::String("título".into()))
            .with_property("foreground", branco);
        let legivel = rotulo("Legivel", 20.0, 80.0)
            .with_property("text", PropertyValue::String("título".into()))
            .with_property("foreground", preto);
        cartao.children.push(invisivel);
        cartao.children.push(legivel);
        let doc = tela_de("Pedido", vec![cartao]);
        let probe = sonda(&[("Pedido", doc)]);
        assert!(
            probe.contraste("Invisivel").unwrap() < 1.2,
            "letra branca em cartão branco tinha de sair invisível"
        );
        assert!(probe.contraste("Legivel").unwrap() > 12.0);
    }

    #[test]
    fn a_arvore_vem_como_o_codegen_monta() {
        let mut combo = ComponentNode::new(ComponentType::ComboBox).with_name("Status");
        combo.properties.set(
            "items",
            PropertyValue::String("novo\npago\n entregue\n".into()),
        );
        combo.layout = LayoutConstraints {
            x: 12.0,
            y: 24.0,
            width: Dimension::Percent(50.0),
            height: Dimension::Px(44.0),
            ..LayoutConstraints::default()
        };
        let mut oculto = ComponentNode::new(ComponentType::Text).with_name("Oculto");
        oculto.visible = false;
        let raiz = ComponentNode::new(ComponentType::Container)
            .with_name("Tela")
            .with_child(combo)
            .with_child(oculto);
        let mut doc = DesignDocument::new("Pedido");
        doc.root = raiz;
        let w = widget_do_componente(&doc.root, &doc);
        assert_eq!(
            (w.x, w.y, w.width, w.height),
            (
                0.0,
                0.0,
                doc.metadata.target_width,
                doc.metadata.target_height
            ),
            "a raiz ocupa a tela-alvo, como no código gerado"
        );
        let combo = w.find("Status").expect("combo na árvore");
        assert_eq!(
            (combo.x, combo.y, combo.width, combo.height),
            (12.0, 24.0, 180.0, 44.0)
        );
        assert_eq!(
            combo.props.items,
            vec!["novo".to_string(), "pago".into(), "entregue".into()]
        );
        assert!(!w.find("Oculto").expect("texto").props.enabled);
    }

    /// O caminho que o IDE percorre a cada moldura da prancheta: documento → rect do app por
    /// [`ComponentId`]. Nome de componente se repete de propósito no desenho, e um mapa por nome
    /// entregaria a um rótulo o retângulo do irmão — os dois desenhariam no mesmo lugar. Vem
    /// também a conta da janela, não a do arquivo: a barra ancorada estica aqui e só aqui.
    #[test]
    fn a_ponte_do_ide_devolve_o_rect_da_janela_keyed_por_id() {
        use crate::layout::RectF;
        use aether_core::Anchors;

        let mut barra = ComponentNode::new(ComponentType::Container).with_name("Barra");
        barra.layout = LayoutConstraints {
            x: 0.0,
            y: 0.0,
            width: Dimension::Px(200.0),
            height: Dimension::Px(60.0),
            ..LayoutConstraints::default()
        };
        barra.anchors = Anchors {
            left: true,
            top: true,
            right: true,
            bottom: false,
        };
        let um = rotulo("Marca", 20.0, 20.0);
        let dois = rotulo("Marca", 200.0, 20.0);
        let ids = (um.id, dois.id);
        barra.children.push(um);
        barra.children.push(dois);
        let desenhado = Dimension::Px(200.0);
        let doc = tela_de("Pedido", vec![barra]);
        let mapa = retangulos_do_documento(&doc, RectF::new(0.0, 0.0, 560.0, 840.0));

        assert_eq!(
            mapa.len(),
            4,
            "raiz, barra e os dois rótulos, cada um com o seu"
        );
        assert_eq!(
            mapa[&doc.root.children[0].id].width, 400.0,
            "colada nas laterais, a barra acompanhou a janela"
        );
        assert_eq!(
            doc.root.children[0].layout.width, desenhado,
            "e o documento continuou nos 200 px gravados no arquivo"
        );
        assert_ne!(ids.0, ids.1, "nós gêmeos têm ids diferentes");
        assert_eq!(mapa[&ids.0].x, 20.0);
        assert_eq!(
            mapa[&ids.1].x, 200.0,
            "o segundo 'Marca' não herdou o canto do primeiro"
        );
    }

    /// O caminho que o IDE e a sonda percorrem: documento → widget → Taffy. Os testes
    /// de `layout` provam o flex em widget montado à mão; este prova que ele chega ao
    /// app pelo documento, que é o que o `Ctrl+G` e o `F5` de verdade entregam.
    #[test]
    fn o_documento_com_flex_reflui_com_a_janela() {
        use crate::layout::{RectF, flatten, layout};

        let um = rotulo("Um", 0.0, 0.0);
        let mut dois = rotulo("Dois", 0.0, 0.0);
        dois.layout.width = Dimension::Percent(50.0);
        let mut doc = tela_de("Tela", vec![um, dois]);
        doc.root.layout = LayoutConstraints {
            flex: true,
            flex_direction: aether_core::FlexDirection::Column,
            gap: 6.0,
            ..LayoutConstraints::default()
        };
        let (arvore, _) = tela_do_documento(&doc);
        let mut flat = Vec::new();
        flatten(&arvore, &mut flat);
        let de = |rects: &[RectF], nome: &str| {
            let index = flat
                .iter()
                .position(|w| w.name == nome)
                .expect("componente");
            rects[index]
        };

        let estreita = layout(&arvore, RectF::new(0.0, 0.0, 360.0, 640.0));
        let larga = layout(&arvore, RectF::new(0.0, 0.0, 720.0, 640.0));

        // Column empilha: o segundo filho começa depois do primeiro (28) mais o gap.
        assert_eq!(de(&estreita, "Dois").y, 34.0);
        // Largura fixa não se mexe: o flex não reescreve o que o desenho cravou.
        assert_eq!(de(&estreita, "Um").width, 160.0);
        assert_eq!(de(&larga, "Um").width, 160.0);
        // Metade da janela, nas duas janelas — é isto que "responsivo" quer dizer.
        assert_eq!(de(&estreita, "Dois").width, 180.0);
        assert_eq!(de(&larga, "Dois").width, 360.0);
    }

    fn com_texto(mut node: ComponentNode, texto: &str) -> ComponentNode {
        node.properties
            .set("text", PropertyValue::String(texto.into()));
        node
    }

    fn campo(nome: &str, y: f32) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::TextInput).with_name(nome);
        node.layout = LayoutConstraints {
            x: 20.0,
            y,
            width: Dimension::Px(200.0),
            height: Dimension::Px(28.0),
            ..LayoutConstraints::default()
        };
        node
    }

    fn caixa(nome: &str, texto: &str, y: f32) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::CheckBox).with_name(nome);
        node.layout = LayoutConstraints {
            x: 20.0,
            y,
            width: Dimension::Px(200.0),
            height: Dimension::Px(24.0),
            ..LayoutConstraints::default()
        };
        node.properties
            .set("text", PropertyValue::String(texto.into()));
        node
    }

    /// Os nomes do documento na ordem do Tab do design model — o número que a prancheta pinta.
    fn nomes_da_ordem(doc: &DesignDocument) -> Vec<String> {
        let mut mapa = HashMap::new();
        fn mapear(node: &ComponentNode, out: &mut HashMap<aether_core::ComponentId, String>) {
            out.insert(node.id, node.name.clone().unwrap_or_default());
            for filho in &node.children {
                mapear(filho, out);
            }
        }
        mapear(&doc.root, &mut mapa);
        aether_core::ordem_de_tab(&doc.root)
            .iter()
            .map(|id| mapa[id].clone())
            .collect()
    }

    /// A prancheta numera pelo design model e o app anda pelo widget vivo. Se as duas contas
    /// divergirem, o autor vê "Tab 2" numa peça e o teclado foca outra.
    #[test]
    fn a_ordem_do_app_e_a_ordem_que_a_prancheta_numero() {
        let mut fantasma = botao("Fantasma", "fantasma_on_click", None, None);
        fantasma.visible = false;
        let doc = tela_de(
            "Pedido",
            vec![
                com_texto(rotulo("Cliente_rotulo", 20.0, 20.0), "Cliente"),
                campo("Cliente_campo", 52.0),
                botao("Salvar", "salvar_on_click", None, None),
                caixa("Termos", "Aceito os termos", 160.0),
                fantasma,
            ],
        );
        let esperado = nomes_da_ordem(&doc);
        assert_eq!(esperado, vec!["Cliente_campo", "Salvar", "Termos"]);

        let mut probe = sonda(&[("Pedido", doc.clone())]);
        let visitados: Vec<String> = (0..esperado.len())
            .map(|_| {
                probe.tab(false);
                probe.focado().expect("o Tab foca alguma coisa")
            })
            .collect();
        assert_eq!(visitados, esperado, "o teclado visita na ordem numerada");
        probe.tab(false);
        assert_eq!(
            probe.focado().as_deref(),
            Some("Cliente_campo"),
            "depois do último, o Tab recomeça o ciclo sem parar no apagado"
        );
        // A árvore entrega os mesmos três, só que chamados pelo nome que o leitor fala.
        assert_eq!(
            probe.ordem_de_tab(),
            vec!["Cliente", "Salvar", "Aceito os termos"]
        );
    }

    /// O `TabOrder` escrito no `.aether` é a ordem do teclado, do anúncio e da prancheta. As
    /// três contas têm de bater com o design model: se divergissem, o autor veria "Tab 1" num
    /// campo e o app focaria outro.
    #[test]
    fn o_tab_order_do_documento_manda_no_teclado_e_na_fala() {
        let mut doc = tela_de(
            "Pedido",
            vec![
                com_texto(rotulo("Cliente_rotulo", 20.0, 20.0), "Cliente"),
                campo("Cliente_campo", 52.0),
                botao("Salvar", "salvar_on_click", None, None),
            ],
        );
        doc.root.children[2].layout.tab_order = Some(0);
        let esperado = nomes_da_ordem(&doc);
        assert_eq!(esperado, vec!["Salvar", "Cliente_campo"]);

        let mut probe = sonda(&[("Pedido", doc.clone())]);
        let visitados: Vec<String> = (0..esperado.len())
            .map(|_| {
                probe.tab(false);
                probe.focado().expect("o Tab foca alguma coisa")
            })
            .collect();
        assert_eq!(visitados, esperado, "o teclado anda pela casa escrita");
        assert_eq!(
            probe.ordem_de_tab(),
            vec!["Salvar", "Cliente"],
            "o rótulo continua emprestando a fala a quem vem depois dele no Tab escrito"
        );
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Salvar"));
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Salvar, botão, 1 de 2"),
            "a casa anunciada é a do autor, não a da pintura"
        );
    }

    /// O `AccessibleName` do desenho é o que o leitor fala; sem ele a tela continua tendo nome.
    #[test]
    fn o_nome_acessivel_do_documento_chega_na_fala() {
        let mut doc = tela_de(
            "Pedido",
            vec![botao("Ok", "ok_on_click", None, None), campo("Campo", 90.0)],
        );
        doc.root.children[0].accessible_name = Some("Confirmar o pedido".into());
        let (arvore, ctx) = tela_do_documento(&doc);
        let mut probe = Probe::tela(arvore, &ctx);
        probe.tab(false);
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Confirmar o pedido, botão, 1 de 2")
        );
        probe.tab(false);
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Campo, campo de texto, 2 de 2"),
            "sem rótulo de antes e sem nome escrito, sobra o nome do componente"
        );
    }

    /// Widget gerado e documento falam o mesmo nome: é a ponte que faz a prévia do IDE
    /// coincidir com o app.
    #[test]
    fn o_widget_do_documento_carrega_o_nome_acessivel() {
        let mut node = ComponentNode::new(ComponentType::Button).with_name("Ok");
        node.accessible_name = Some("Confirmar".into());
        let doc = tela_de("Pedido", vec![node.clone()]);
        let w = widget_do_componente(&doc.root.children[0], &doc);
        assert_eq!(w.accessible_name.as_deref(), Some("Confirmar"));
        let sem = widget_do_componente(&rotulo("Titulo", 0.0, 0.0), &doc);
        assert_eq!(sem.accessible_name, None);
    }
}
