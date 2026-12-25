//! A árvore de acessibilidade da tela — o que o leitor de tela fala e a ordem em que fala.
//!
//! O runtime desenha na GPU, então nada aqui vem de um controle nativo: a árvore é construída
//! do mesmo `Widget` achatado e dos mesmos retângulos que o `scene` pinta. Nome e papel vêm do
//! design model ([`aether_core::acessibilidade`]); o que é vivo — o texto digitado, a caixa
//! marcada, a mensagem do handler — vem do [`App`], porque isso é o que mudou desde o desenho.

use accesskit::{Live, Node, NodeId, Rect, Role, Toggled, Tree, TreeUpdate};
use aether_core::{AccessibleRole, NomeA11y, nome_acessivel, papel_acessivel};

use crate::app::App;
use crate::layout::RectF;
use crate::widget::{Widget, WidgetKind};

/// O nó da janela. As casas do documento começam em 1 porque o índice achatado 0 é a raiz, e
/// o id de um nó não pode se confundir com a posição dele na árvore.
pub const RAIZ: NodeId = NodeId(0);

/// O nó da barra de status do app, fora do espaço das casas do documento.
pub const STATUS: NodeId = NodeId(u64::MAX);

/// O nó de uma casa da árvore achatada.
pub fn no_da_casa(indice: usize) -> NodeId {
    NodeId(indice as u64 + 1)
}

/// O texto que o controle tem em si, agora: a legenda do botão, o texto do rótulo, a legenda
/// da caixa de grupo. Campo de edição não tem — o que está nele é o valor, não o nome.
fn legenda_viva(widget: &Widget, app: &App) -> Option<String> {
    if !aether_core::tem_fala_propriia(&widget.kind.component_type()) {
        return None;
    }
    let texto = if matches!(widget.kind, WidgetKind::GroupBox | WidgetKind::TabPage) {
        widget.props.caption.clone()
    } else {
        let state = app.state.get(&widget.name);
        state.map_or(widget.props.text.clone(), |s| s.text.clone())
    };
    (!texto.trim().is_empty()).then_some(texto)
}

/// O nome que o leitor fala de um widget vivo. A precedência é a do design model; o que muda é
/// a matéria-prima: a legenda é o texto que está na tela agora, não o que foi gravado.
pub fn nome_do_widget(widget: &Widget, app: &App, rotulo_antes: Option<&str>) -> String {
    nome_acessivel(&NomeA11y {
        escrito: widget.accessible_name.as_deref(),
        legenda: legenda_viva(widget, app).as_deref(),
        rotulo_antes,
        dica: (!widget.props.placeholder.trim().is_empty())
            .then_some(widget.props.placeholder.as_str()),
        nome: &widget.name,
    })
}

fn linha_viva(widget: &Widget, app: &App) -> usize {
    app.state
        .get(&widget.name)
        .map_or(widget.props.selected, |s| s.selected)
}

fn numero_vivo(widget: &Widget, app: &App) -> f64 {
    app.state
        .get(&widget.name)
        .map_or(widget.props.value, |s| s.value)
}

/// O valor vivo do controle: o que foi digitado, a opção escolhida, o número do registro, o
/// ponto do slider. É o que o leitor fala depois do nome, e é o que o desenho não sabia.
pub fn valor_do_widget(widget: &Widget, app: &App) -> Option<String> {
    match widget.kind {
        WidgetKind::TextInput | WidgetKind::Memo => Some(
            app.state
                .get(&widget.name)
                .map_or(widget.props.text.clone(), |s| s.text.clone()),
        ),
        WidgetKind::ComboBox => Some(crate::app::opcao_da_caixa(
            widget,
            app,
            linha_viva(widget, app),
        )),
        WidgetKind::ListView => {
            let total = crate::app::contagem_da_caixa(widget, app);
            if total == 0 {
                return None;
            }
            Some(format!(
                "registro {} de {}",
                linha_viva(widget, app).min(total - 1) + 1,
                total
            ))
        }
        WidgetKind::Slider | WidgetKind::ProgressBar => Some(numero(numero_vivo(widget, app))),
        // O que se ouve do conjunto de abas é qual página ele mostra: "Cartão, conjunto de
        // abas: Notas" diz ao autor da navegação onde a tela está, sem precisar ver o realce.
        WidgetKind::PageControl => crate::interact::aba_da_frente(widget, app)
            .and_then(|casa| widget.children.get(casa))
            .map(|aba| aba.props.caption.clone())
            .filter(|legenda| !legenda.trim().is_empty()),
        _ => None,
    }
}

fn numero(valor: f64) -> String {
    if valor.fract() == 0.0 {
        format!("{}", valor as i64)
    } else {
        format!("{valor:.2}")
    }
}

/// Uma peça da árvore: o índice na árvore achatada de pintura, o papel, o nome, o valor vivo e
/// a casa dela na ordem do Tab.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// O índice achatado — o mesmo que o `scene`, o `probe` e os retângulos usam.
    pub indice: usize,
    pub papel: AccessibleRole,
    pub nome: String,
    pub valor: Option<String>,
    pub marcado: Option<bool>,
    /// `Some` só numa aba de `PageControl`: é ela a página na frente do controle. A plataforma lê
    /// como `Selected`, para quem percorre a tela com o cursor virtual. Na frase do Tab a página
    /// aberta aparece pelo valor do controle — a aba não é ponto de parada, então anunciar por ela
    /// não teria quando.
    pub na_frente: Option<bool>,
    /// A casa na ordem do Tab, começando de 1; `0` para quem o Tab não visita.
    pub passo: usize,
    /// Quantas peças o Tab visita nesta tela.
    pub total: usize,
}

impl Item {
    /// O que se ouve quando o foco chega aqui: `Salvar, botão, 2 de 4`. Rótulo e botão têm o
    /// texto em si — repetir como valor seria ouvir a mesma palavra duas vezes.
    pub fn anuncio(&self) -> String {
        let mut out = match self.papel.rotulo() {
            "" => self.nome.clone(),
            rotulo => format!("{}, {}", self.nome, rotulo),
        };
        if self.passo > 0 {
            out.push_str(&format!(", {} de {}", self.passo, self.total));
        }
        if let Some(marcado) = self.marcado {
            out.push_str(if marcado { ", marcado" } else { ", desmarcado" });
        }
        let repete_o_nome = matches!(
            self.papel,
            AccessibleRole::LabelText | AccessibleRole::Button | AccessibleRole::Image
        );
        if let Some(valor) = &self.valor
            && !repete_o_nome
            && !valor.is_empty()
        {
            out.push_str(&format!(": {valor}"));
        }
        out
    }
}

/// As peças da tela na ordem de pintura, cada uma com a sua casa na ordem do Tab. Quem está
/// apagado continua na árvore — o leitor tem de dizer que o botão existe e está desabilitado —
/// mas sai da contagem, porque o Tab não o visita.
///
/// A contagem e o rótulo que empresta fala vêm do percurso do autor (`layout.tab_order`), não
/// da pintura: é a casa que a prancheta do IDE escreve no desenho. A ordem da lista devolvida
/// continua a de pintura porque a árvore da plataforma é o empilhamento da tela — quem lê com o
/// cursor virtual ouve a tela como ela aparece, e quem navega com o Tab anda pela ordem escrita.
pub fn itens(root: &Widget, app: &App) -> Vec<Item> {
    let mut flat: Vec<&Widget> = Vec::new();
    crate::layout::flatten(root, &mut flat);
    // O que está atrás de outra aba não está na tela: sai da contagem do Tab e entra na árvore
    // marcado como oculto, senão o leitor anunciaria um formulário que ninguém alcança.
    let na_tela = crate::interact::na_tela(&flat, app);
    let pais = crate::layout::parents_of(root);
    let visitaveis = flat
        .iter()
        .enumerate()
        .filter(|(indice, widget)| {
            crate::interact::interactive(widget.kind) && widget.props.enabled && na_tela[*indice]
        })
        .count();
    let mut out = Vec::with_capacity(flat.len());
    let mut rotulo_antes: Option<String> = None;
    let mut passo = 0usize;
    for indice in crate::layout::percurso_do_tab(root) {
        let widget = flat[indice];
        let tipo = widget.kind.component_type();
        let visita =
            crate::interact::interactive(widget.kind) && widget.props.enabled && na_tela[indice];
        if visita {
            passo += 1;
        }
        let empresta = aether_core::empresta_o_rotulo(&tipo)
            .then_some(rotulo_antes.as_deref())
            .flatten();
        let nome = nome_do_widget(widget, app, empresta);
        let marcado = matches!(
            widget.kind,
            WidgetKind::CheckBox | WidgetKind::RadioButton | WidgetKind::Switch
        )
        .then(|| {
            app.state
                .get(&widget.name)
                .map_or(widget.props.checked, |s| s.checked)
        });
        out.push(Item {
            indice,
            papel: papel_acessivel(&tipo),
            nome: nome.clone(),
            valor: valor_do_widget(widget, app),
            marcado,
            na_frente: crate::interact::aba_na_frente(&flat, &pais, indice, app),
            passo: if visita { passo } else { 0 },
            total: visitaveis,
        });
        // Só um rótulo que se lê — não o nome interno do componente — empresta fala a quem vem
        // depois. Senão um container sem título chamaria todos os campos de "Container1".
        let e_rotulo = matches!(
            widget.kind,
            WidgetKind::Text | WidgetKind::GroupBox | WidgetKind::Memo
        );
        if e_rotulo && widget.props.enabled && nome != widget.name {
            rotulo_antes = Some(nome);
        }
    }
    out.sort_by_key(|item| item.indice);
    out
}

/// A frase anunciada quando o foco está em `indice`, ou `None` se a casa não recebe Tab.
pub fn anuncio(root: &Widget, app: &App, indice: usize) -> Option<String> {
    itens(root, app)
        .into_iter()
        .find(|item| item.indice == indice && item.passo > 0)
        .map(|item| item.anuncio())
}

fn caixa(rect: &RectF) -> Rect {
    Rect {
        x0: rect.x as f64,
        y0: rect.y as f64,
        x1: (rect.x + rect.width) as f64,
        y1: (rect.y + rect.height) as f64,
    }
}

/// A árvore inteira no formato da plataforma: nós com bounds, valor, foco e o título da janela.
/// `rects` são os retângulos já no espaço de pixels da janela — os mesmos que o renderer pinta,
/// para o leitor apontar para onde o olho aponta.
pub fn arvore(
    titulo: &str,
    root: &Widget,
    rects: &[RectF],
    app: &App,
    foco: Option<usize>,
) -> TreeUpdate {
    let mut flat: Vec<&Widget> = Vec::new();
    crate::layout::flatten(root, &mut flat);
    let mostra = crate::interact::na_tela(&flat, app);
    let itens = itens(root, app);
    let mut nodes: Vec<(NodeId, Node)> = Vec::with_capacity(itens.len() + 2);
    let mut raiz = Node::new(Role::Window);
    raiz.set_label(titulo.to_string());
    if let Some(rect) = rects.first() {
        raiz.set_bounds(caixa(rect));
    }
    let mut children: Vec<NodeId> = Vec::with_capacity(itens.len());
    for item in &itens {
        let widget = flat[item.indice];
        let mut node = Node::new(aether_core::papel_da_plataforma(item.papel));
        if item.papel == AccessibleRole::LabelText {
            node.set_value(item.nome.clone());
        } else {
            node.set_label(item.nome.clone());
        }
        if let Some(rect) = rects.get(item.indice) {
            node.set_bounds(caixa(rect));
        }
        if item.passo > 0 {
            node.set_position_in_set(item.passo);
            node.set_size_of_set(item.total);
        }
        // A folha da frente se marca como selecionada e as outras como desmarcadas: `Selected` leva
        // o valor nas duas direções, senão uma aba sem estado nenhum não se lê como aba do conjunto.
        // `Hidden` é bandeira — só o que a aba escondida guarda sai da leitura.
        if let Some(na_frente) = item.na_frente {
            node.set_selected(na_frente);
        }
        if !mostra[item.indice] {
            node.set_hidden();
        }
        if let Some(marcado) = item.marcado {
            node.set_toggled(if marcado {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        if !widget.props.enabled {
            node.set_disabled();
        }
        match item.papel {
            AccessibleRole::Slider | AccessibleRole::ProgressBar => {
                node.set_numeric_value(numero_vivo(widget, app));
                node.set_min_numeric_value(widget.props.min);
                node.set_max_numeric_value(widget.props.max);
            }
            AccessibleRole::ListBox => {
                let total = crate::app::contagem_da_caixa(widget, app);
                if total > 0 {
                    node.set_row_count(total);
                    node.set_row_index(linha_viva(widget, app).min(total - 1));
                }
            }
            _ => {
                if let Some(valor) = &item.valor
                    && !valor.is_empty()
                {
                    node.set_value(valor.clone());
                }
            }
        }
        children.push(no_da_casa(item.indice));
        nodes.push((no_da_casa(item.indice), node));
    }
    raiz.set_children(children);
    // A mensagem do handler é o "registro salvo" que só existe em pixels. Como `Role::Status`
    // vivo, o leitor fala sozinho quando o autor escreve `app.message(...)`.
    if let Some(mensagem) = app.message.as_deref() {
        let mut status = Node::new(Role::Status);
        status.set_live(Live::Polite);
        status.set_value(mensagem.to_string());
        raiz.push_child(STATUS);
        nodes.push((STATUS, status));
    }
    nodes.insert(0, (RAIZ, raiz));
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(RAIZ)),
        focus: foco.map(no_da_casa).unwrap_or(RAIZ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, seed_state};
    use crate::layout::{flatten, layout};
    use std::collections::HashMap;

    fn sem_handler(_: &mut App) {}

    /// Uma tela de cadastro: rótulo + campo, botão, caixa, um botão apagado e um slider.
    /// É o bastante para as quatro regras que importam: o nome vem de onde?, quem o Tab
    /// visita, o que se ouve do estado vivo, e o que a plataforma recebe.
    fn tela() -> Widget {
        Widget::container("Forma")
            .rect(0.0, 0.0, 320.0, 320.0)
            .children(vec![
                Widget::text("Cliente_rotulo")
                    .rect(16.0, 16.0, 120.0, 20.0)
                    .text_value("Cliente"),
                Widget::text_input("Cliente")
                    .rect(16.0, 40.0, 288.0, 28.0)
                    .placeholder("nome do cliente")
                    .on_change(sem_handler),
                Widget::button("SalvarBtn")
                    .rect(16.0, 80.0, 120.0, 32.0)
                    .text_value("Salvar")
                    .on_click(sem_handler),
                Widget::check_box("Termos")
                    .rect(16.0, 124.0, 200.0, 24.0)
                    .text_value("Aceito os termos")
                    .on_click(sem_handler),
                Widget::button("ExcluirBtn")
                    .rect(16.0, 160.0, 120.0, 32.0)
                    .text_value("Excluir")
                    .enabled(false)
                    .on_click(sem_handler),
                Widget::slider("Volume")
                    .rect(16.0, 204.0, 200.0, 24.0)
                    .range(0.0, 10.0)
                    .value(3.0)
                    .on_change(sem_handler),
            ])
    }

    fn app_de(root: &Widget) -> App {
        let mut state = HashMap::new();
        seed_state(root, &mut state);
        App::new(state)
    }

    fn casa(itens: &[Item], indice: usize) -> &Item {
        itens
            .iter()
            .find(|item| item.indice == indice)
            .expect("casa na árvore")
    }

    fn no(arvore: &TreeUpdate, id: NodeId) -> &Node {
        &arvore
            .nodes
            .iter()
            .find(|(n, _)| *n == id)
            .expect("nó na árvore")
            .1
    }

    /// O nó que a plataforma publica para um componente nomeado, na árvore montada por `arvore`.
    fn no_da<'a>(rvore: &'a TreeUpdate, root: &Widget, nome: &str) -> &'a Node {
        no(rvore, no_da_casa(indice_de(root, nome)))
    }

    fn indice_de(root: &Widget, nome: &str) -> usize {
        let mut flat: Vec<&Widget> = Vec::new();
        flatten(root, &mut flat);
        flat.iter()
            .position(|w| w.name == nome)
            .expect("widget achatado")
    }

    #[test]
    fn a_ordem_anunciada_e_a_mesma_do_tab_e_o_apagado_fora_da_contagem() {
        let root = tela();
        let app = app_de(&root);
        let pecas = itens(&root, &app);
        let visitadas: Vec<(usize, &str)> = pecas
            .iter()
            .filter(|item| item.passo > 0)
            .map(|item| (item.passo, item.nome.as_str()))
            .collect();
        assert_eq!(
            visitadas,
            vec![
                (1, "Cliente"),
                (2, "Salvar"),
                (3, "Aceito os termos"),
                (4, "Volume"),
            ]
        );
        assert!(pecas.iter().all(|item| item.total == 4));
        // O botão apagado continua na árvore — tem de se ouvir que existe — mas o Tab não o visita.
        let excluido = casa(&pecas, indice_de(&root, "ExcluirBtn"));
        assert_eq!(excluido.papel, AccessibleRole::Button);
        assert_eq!(excluido.nome, "Excluir");
        assert_eq!(excluido.passo, 0);
    }

    #[test]
    fn o_campo_sem_nome_em_si_rouba_o_rotulo_de_antes() {
        let root = tela();
        let app = app_de(&root);
        let pecas = itens(&root, &app);
        let campo = casa(&pecas, indice_de(&root, "Cliente"));
        assert_eq!(campo.papel, AccessibleRole::TextInput);
        // Não "nome do cliente" (a dica) nem "Cliente" de sobra: o rótulo que o antecede.
        assert_eq!(
            campo.valor.as_deref(),
            Some(""),
            "campo vazio tem valor vazio, não a dica"
        );
        // Sem o rótulo de antes, a dica é o que sobra.
        let sem_rotulo = Widget::container("Forma").children(vec![
            Widget::text_input("Cliente").placeholder("nome do cliente"),
        ]);
        let app2 = app_de(&sem_rotulo);
        assert_eq!(
            itens(&sem_rotulo, &app2)[1].nome,
            "nome do cliente",
            "a dica chama o campo quando ninguém o rotula"
        );
        // E o que o autor escreveu vence todo o resto.
        let escrito = Widget::container("Forma").children(vec![
            Widget::button("SalvarBtn")
                .text_value("Salvar")
                .accessible_name("Gravar o pedido"),
        ]);
        let app3 = app_de(&escrito);
        assert_eq!(itens(&escrito, &app3)[1].nome, "Gravar o pedido");
    }

    #[test]
    fn o_anuncio_junta_nome_papel_casa_e_estado_vivo() {
        let root = tela();
        let mut app = app_de(&root);
        let indice = indice_de(&root, "SalvarBtn");
        assert_eq!(
            anuncio(&root, &app, indice).as_deref(),
            Some("Salvar, botão, 2 de 4")
        );
        let caixa = indice_de(&root, "Termos");
        assert_eq!(
            anuncio(&root, &app, caixa).as_deref(),
            Some("Aceito os termos, caixa de seleção, 3 de 4, desmarcado")
        );
        app.set_checked("Termos", true);
        assert_eq!(
            anuncio(&root, &app, caixa).as_deref(),
            Some("Aceito os termos, caixa de seleção, 3 de 4, marcado")
        );
        // O texto digitado é o valor; o nome continua o rótulo — não se ouve "Ana" duas vezes.
        let campo = indice_de(&root, "Cliente");
        assert_eq!(
            anuncio(&root, &app, campo).as_deref(),
            Some("Cliente, campo de texto, 1 de 4")
        );
        app.set_text("Cliente", "Ana");
        assert_eq!(
            anuncio(&root, &app, campo).as_deref(),
            Some("Cliente, campo de texto, 1 de 4: Ana")
        );
        assert_eq!(
            anuncio(&root, &app, indice_de(&root, "Volume")).as_deref(),
            Some("Volume, controle deslizante, 4 de 4: 3")
        );
        // Quem não recebe Tab não tem anúncio, e o rótulo de texto não repete o texto.
        assert_eq!(anuncio(&root, &app, indice_de(&root, "ExcluirBtn")), None);
        let rotulo = indice_de(&root, "Cliente_rotulo");
        let item = itens(&root, &app)
            .into_iter()
            .find(|item| item.indice == rotulo)
            .unwrap();
        assert_eq!(item.anuncio(), "Cliente, texto");
    }

    #[test]
    fn a_arvore_da_plataforma_tem_uma_casa_por_widget_e_o_foco() {
        let root = tela();
        let app = app_de(&root);
        let mut flat: Vec<&Widget> = Vec::new();
        flatten(&root, &mut flat);
        let rects = layout(&root, RectF::new(0.0, 0.0, 320.0, 320.0));
        let foco = indice_de(&root, "SalvarBtn");
        let arvore = arvore("Pedido", &root, &rects, &app, Some(foco));

        assert_eq!(arvore.nodes.len(), flat.len() + 1);
        assert_eq!(arvore.focus, no_da_casa(foco));
        let raiz = no(&arvore, RAIZ);
        assert_eq!(raiz.role(), Role::Window);
        assert_eq!(raiz.label(), Some("Pedido"));
        assert_eq!(raiz.children().len(), flat.len());

        // Os retângulos da árvore são os mesmos que o renderer pinta.
        let salvar = no(&arvore, no_da_casa(foco));
        assert_eq!(salvar.role(), Role::Button);
        assert_eq!(salvar.label(), Some("Salvar"));
        assert_eq!(salvar.position_in_set(), Some(2));
        assert_eq!(salvar.size_of_set(), Some(4));
        let caixa = &rects[foco];
        assert_eq!(
            salvar.bounds(),
            Some(Rect {
                x0: caixa.x as f64,
                y0: caixa.y as f64,
                x1: (caixa.x + caixa.width) as f64,
                y1: (caixa.y + caixa.height) as f64,
            })
        );

        // Rótulo de texto leva o texto no valor, como Role::Label pede; container não anuncia.
        let rotulo = no(&arvore, no_da_casa(indice_de(&root, "Cliente_rotulo")));
        assert_eq!(rotulo.role(), Role::Label);
        assert_eq!(rotulo.value(), Some("Cliente"));
        assert_eq!(rotulo.label(), None);
        assert_eq!(
            no(&arvore, no_da_casa(0)).role(),
            Role::GenericContainer,
            "a forma não tem papel próprio"
        );

        let excluido = no(&arvore, no_da_casa(indice_de(&root, "ExcluirBtn")));
        assert!(excluido.is_disabled());
        assert_eq!(excluido.position_in_set(), None);

        let volume = no(&arvore, no_da_casa(indice_de(&root, "Volume")));
        assert_eq!(volume.role(), Role::Slider);
        assert_eq!(volume.numeric_value(), Some(3.0));
        assert_eq!(volume.min_numeric_value(), Some(0.0));
        assert_eq!(volume.max_numeric_value(), Some(10.0));

        let termos = no(&arvore, no_da_casa(indice_de(&root, "Termos")));
        assert_eq!(termos.role(), Role::CheckBox);
        assert_eq!(termos.toggled(), Some(Toggled::False));
    }

    #[test]
    fn a_mensagem_do_handler_e_um_status_que_fala_soazinho() {
        let root = tela();
        let mut app = app_de(&root);
        let rects = layout(&root, RectF::new(0.0, 0.0, 320.0, 320.0));

        // Sem mensagem não há nó de status: a árvore é só a tela.
        let limpa = arvore("Pedido", &root, &rects, &app, None);
        assert!(!limpa.nodes.iter().any(|(id, _)| *id == STATUS));
        assert_eq!(limpa.focus, RAIZ, "sem foco a leitura começa pela janela");

        app.message("Registro salvo");
        let arvore = arvore("Pedido", &root, &rects, &app, None);
        let status = no(&arvore, STATUS);
        assert_eq!(status.role(), Role::Status);
        assert_eq!(status.live(), Some(Live::Polite));
        assert_eq!(status.value(), Some("Registro salvo"));
        assert!(
            no(&arvore, RAIZ).children().contains(&STATUS),
            "o status é filho da janela, senão o leitor não o alcança"
        );
    }

    #[test]
    fn caixas_e_listas_falam_a_linha_escolhida() {
        let root = Widget::container("Forma").children(vec![
            Widget::combo_box("UF")
                .rect(0.0, 0.0, 120.0, 28.0)
                .items(&["SP", "RJ", "MG"])
                .selected(1)
                .on_change(sem_handler),
            Widget::list_view("Clientes")
                .rect(0.0, 40.0, 200.0, 120.0)
                .items(&["Ana", "Bruno", "Carla"])
                .on_click(sem_handler),
        ]);
        let mut app = app_de(&root);
        let pecas = itens(&root, &app);
        assert_eq!(pecas[1].valor.as_deref(), Some("RJ"));
        assert_eq!(pecas[2].valor.as_deref(), Some("registro 1 de 3"));
        app.set_selected("UF", 2);
        app.set_selected("Clientes", 2);
        let pecas = itens(&root, &app);
        assert_eq!(pecas[1].valor.as_deref(), Some("MG"));
        assert_eq!(pecas[2].valor.as_deref(), Some("registro 3 de 3"));
        // A suspensa e a lista se chamam pelo autor, não pelo próprio texto: elas não têm fala.
        assert_eq!(pecas[1].nome, "UF");
        let arvore = arvore(
            "Pedido",
            &root,
            &layout(&root, RectF::new(0.0, 0.0, 320.0, 320.0)),
            &app,
            None,
        );
        let lista = no(&arvore, no_da_casa(2));
        assert_eq!(lista.role(), Role::ListBox);
        assert_eq!(lista.row_count(), Some(3));
        assert_eq!(lista.row_index(), Some(2));
        assert_eq!(no(&arvore, no_da_casa(1)).role(), Role::ComboBox);
    }

    /// Um controle de abas com duas folhas e um botão em cada — a tela que a paleta monta, escrita
    /// à mão para a árvore ter o que falar sobre a página aberta. Os botões ficam em alturas
    /// diferentes senão os dois retângulos caem no mesmo ponto e o teste não distingue página.
    fn tela_de_abas() -> Widget {
        Widget::container("Forma").children(vec![
            Widget::page_control("Painel")
                .rect(16.0, 16.0, 288.0, 160.0)
                .children(vec![
                    Widget::tab_page("Dados").caption("Dados").children(vec![
                        Widget::button("SalvarDados")
                            .rect(8.0, 8.0, 120.0, 32.0)
                            .text_value("Salvar")
                            .on_click(sem_handler),
                    ]),
                    Widget::tab_page("Itens").caption("Itens").children(vec![
                        Widget::button("SalvarItens")
                            .rect(8.0, 64.0, 120.0, 32.0)
                            .text_value("Item")
                            .on_click(sem_handler),
                    ]),
                ]),
            Widget::text_input("Nota")
                .rect(16.0, 192.0, 200.0, 28.0)
                .on_change(sem_handler),
        ])
    }

    /// O Tab para no controle, não em cada folha: uma parada por tela, como no `TPageControl`. As
    /// abas continuam na árvore para o cursor virtual, mas o teclado não anda por elas — e o botão
    /// da folha escondida sai da contagem, porque não tem como alcançá-lo.
    #[test]
    fn o_controle_de_abas_e_a_para_do_teclado_e_a_folha_nao() {
        let root = tela_de_abas();
        let app = app_de(&root);
        let pecas = itens(&root, &app);
        assert_eq!(casa(&pecas, indice_de(&root, "Painel")).passo, 1);
        assert_eq!(
            casa(&pecas, indice_de(&root, "Dados")).passo,
            0,
            "a aba da frente não é ponto de parada"
        );
        assert_eq!(casa(&pecas, indice_de(&root, "Itens")).passo, 0);
        assert_eq!(
            casa(&pecas, indice_de(&root, "SalvarDados")).passo,
            2,
            "o botão da página aberta vem logo depois do controle"
        );
        assert_eq!(
            casa(&pecas, indice_de(&root, "Nota")).total,
            3,
            "o botão da folha que está atrás não entra na conta do Tab"
        );
    }

    /// A frase do controle diz qual página está aberta: é como quem não vê a tela sabe onde caiu,
    /// sem depender do realce da tira.
    #[test]
    fn a_frase_do_controle_de_abas_diz_a_pagina_aberta() {
        let root = tela_de_abas();
        let mut app = app_de(&root);
        assert_eq!(
            anuncio(&root, &app, indice_de(&root, "Painel")).as_deref(),
            Some("Painel, conjunto de abas, 1 de 3: Dados")
        );
        app.set_selected("Painel", 1);
        assert_eq!(
            anuncio(&root, &app, indice_de(&root, "Painel")).as_deref(),
            Some("Painel, conjunto de abas, 1 de 3: Itens"),
            "virar a página muda a frase, não só o desenho"
        );
    }

    /// Na árvore da plataforma a folha aberta é `Selected` e o conteúdo da outra é `Hidden` — os
    /// dois estados mudam de lado juntos quando a página vira, senão o leitor descreve uma tela
    /// que não existe.
    #[test]
    fn a_arvore_da_plataforma_marca_a_pagina_da_frente_e_esconde_a_de_tras() {
        let root = tela_de_abas();
        let mut app = app_de(&root);
        let rects = layout(&root, RectF::new(0.0, 0.0, 320.0, 260.0));
        // `Selected` na plataforma é um valor (`Option<bool>`), `Hidden` é bandeira: as duas
        // leituras têm de ser exatas, senão o teste passa com o estado ausente.
        let antes = crate::a11y::arvore("Pedido", &root, &rects, &app, None);
        assert_eq!(no_da(&antes, &root, "Painel").role(), Role::TabList);
        assert_eq!(no_da(&antes, &root, "Dados").role(), Role::Tab);
        assert_eq!(no_da(&antes, &root, "Dados").label(), Some("Dados"));
        assert_eq!(
            no_da(&antes, &root, "Dados").is_selected(),
            Some(true),
            "a folha aberta é a selecionada do conjunto"
        );
        assert_eq!(no_da(&antes, &root, "Itens").is_selected(), Some(false));
        assert!(
            no_da(&antes, &root, "SalvarItens").is_hidden(),
            "o que a outra folha esconde não se lê"
        );
        assert!(!no_da(&antes, &root, "SalvarDados").is_hidden());
        app.set_selected("Painel", 1);
        let depois = crate::a11y::arvore("Pedido", &root, &rects, &app, None);
        assert_eq!(no_da(&depois, &root, "Dados").is_selected(), Some(false));
        assert_eq!(no_da(&depois, &root, "Itens").is_selected(), Some(true));
        assert!(no_da(&depois, &root, "SalvarDados").is_hidden());
        assert!(!no_da(&depois, &root, "SalvarItens").is_hidden());
    }
}
