//! O que o leitor de tela fala de cada componente e em que ordem o Tab o visita.
//!
//! É a conta do design model, sem AccessKit no meio: o runtime traduz estes papéis para a
//! árvore de acessibilidade da janela, o inspetor escreve o nome que o autor escolheu e a
//! prancheta pinta o número do Tab. Um dono só para as três telas — se a ordem divergisse,
//! o autor veria um número no designer e o app focaria outro.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::{ComponentId, ComponentNode, ComponentType, PropertyValue};

/// O papel do controle na voz do leitor. Mapeado 1:1 em `aether_runtime::a11y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibleRole {
    /// A raiz da tela.
    Window,
    /// Caixa de grupo: agrupa e anuncia o que agrupa.
    Grouping,
    /// Texto que se lê, não se aperta.
    LabelText,
    Button,
    CheckBox,
    RadioButton,
    Switch,
    Slider,
    /// Caixa de seleção de uma lista suspensa.
    ComboBox,
    /// Campo de texto de linha única.
    TextInput,
    /// Campo de texto de várias linhas.
    MultilineTextInput,
    /// A lista de registros do `ListView`.
    ListBox,
    ProgressBar,
    Image,
    /// A tira de abas de um `PageControl`.
    TabList,
    /// Uma aba da tira: é o que o leitor anuncia e o que diz se ela está na frente.
    Tab,
    /// Container sem papel próprio: o leitor atravessa, não anuncia.
    Generic,
}

impl AccessibleRole {
    /// A palavra que se ouve junto do nome. Em português porque é o que fala um app feito
    /// aqui; a árvore de acessibilidade leva o papel da plataforma, não esta string.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Window => "janela",
            Self::Grouping => "grupo",
            Self::LabelText => "texto",
            Self::Button => "botão",
            Self::CheckBox => "caixa de seleção",
            Self::RadioButton => "botão de opção",
            Self::Switch => "interruptor",
            Self::Slider => "controle deslizante",
            Self::ComboBox => "caixa de combinação",
            Self::TextInput => "campo de texto",
            Self::MultilineTextInput => "área de texto",
            Self::ListBox => "lista",
            Self::ProgressBar => "barra de progresso",
            Self::Image => "imagem",
            Self::TabList => "conjunto de abas",
            Self::Tab => "aba",
            Self::Generic => "",
        }
    }
}

/// O papel na plataforma. É uma tradução 1:1, sem estado: quem pinta a árvore — o runtime na
/// janela do app e a prancheta do IDE — chama esta função, então as duas falam o mesmo papel
/// para o mesmo componente. `LabelText` leva o texto no valor, como o AccessKit pede para
/// `Role::Label`; container sem papel vira `GenericContainer`, que a árvore nativa descarta.
pub fn papel_da_plataforma(papel: AccessibleRole) -> accesskit::Role {
    use accesskit::Role;
    match papel {
        AccessibleRole::Window => Role::Window,
        AccessibleRole::Grouping => Role::Group,
        AccessibleRole::LabelText => Role::Label,
        AccessibleRole::Button => Role::Button,
        AccessibleRole::CheckBox => Role::CheckBox,
        AccessibleRole::RadioButton => Role::RadioButton,
        AccessibleRole::Switch => Role::Switch,
        AccessibleRole::Slider => Role::Slider,
        AccessibleRole::ComboBox => Role::ComboBox,
        AccessibleRole::TextInput => Role::TextInput,
        AccessibleRole::MultilineTextInput => Role::MultilineTextInput,
        AccessibleRole::ListBox => Role::ListBox,
        AccessibleRole::ProgressBar => Role::ProgressIndicator,
        AccessibleRole::Image => Role::Image,
        AccessibleRole::TabList => Role::TabList,
        AccessibleRole::Tab => Role::Tab,
        AccessibleRole::Generic => Role::GenericContainer,
    }
}

/// O papel de um tipo de componente. Container e ScrollView são `Generic`: anunciar caixa a
/// cada container enche a fala de ruído que o autor não pediu.
pub fn papel_acessivel(kind: &ComponentType) -> AccessibleRole {
    match kind {
        ComponentType::Container | ComponentType::ScrollView => AccessibleRole::Generic,
        ComponentType::GroupBox => AccessibleRole::Grouping,
        ComponentType::Text => AccessibleRole::LabelText,
        ComponentType::Button => AccessibleRole::Button,
        ComponentType::TextInput => AccessibleRole::TextInput,
        ComponentType::Memo => AccessibleRole::MultilineTextInput,
        ComponentType::CheckBox => AccessibleRole::CheckBox,
        ComponentType::RadioButton => AccessibleRole::RadioButton,
        ComponentType::Switch => AccessibleRole::Switch,
        ComponentType::Slider => AccessibleRole::Slider,
        ComponentType::ComboBox => AccessibleRole::ComboBox,
        ComponentType::ListView => AccessibleRole::ListBox,
        ComponentType::ProgressBar => AccessibleRole::ProgressBar,
        ComponentType::Image => AccessibleRole::Image,
        ComponentType::PageControl => AccessibleRole::TabList,
        ComponentType::TabPage => AccessibleRole::Tab,
        ComponentType::Custom(_) => AccessibleRole::Generic,
    }
}

/// Quem o Tab visita. É o conjunto que o runtime aceita no teclado; invisível e apagado saem
/// depois, porque quem tem o estado é quem desenha.
pub fn focavel_por_tab(kind: &ComponentType) -> bool {
    matches!(
        kind,
        ComponentType::Button
            | ComponentType::CheckBox
            | ComponentType::RadioButton
            | ComponentType::Switch
            | ComponentType::TextInput
            | ComponentType::ComboBox
            | ComponentType::ListView
            | ComponentType::Slider
            // O `TPageControl` é o que o teclado alcança, não cada folha: no Delphi o controle é o
            // ponto de parada e as abas são o que ele mostra. Pôr as folhas na lista daria um
            // passo de Tab por página, e quem navega sem mouse andaria mais do que quer.
            | ComponentType::PageControl
    )
}

/// As peças de onde sai o nome. Separar a coleta da precedência é o que faz o inspetor (que
/// lê o documento) e o runtime (que lê o widget vivo, com o texto digitado) falarem o mesmo
/// nome sem copiar a regra.
#[derive(Debug, Default)]
pub struct NomeA11y<'a> {
    /// O nome escrito pelo autor no inspetor.
    pub escrito: Option<&'a str>,
    /// O texto que o controle tem em si — a legenda do botão, o rótulo da caixa.
    pub legenda: Option<&'a str>,
    /// O rótulo que vem antes dele na ordem do Tab, como o Windows rotula um campo de
    /// edição pelo texto que o antecede.
    pub rotulo_antes: Option<&'a str>,
    /// A dica do campo vazio (`placeholder`).
    pub dica: Option<&'a str>,
    /// O nome do componente no designer; último recurso, e por isso nunca vazio na tela.
    pub nome: &'a str,
}

fn preenchido(texto: Option<&str>) -> Option<&str> {
    let texto = texto?.trim();
    (!texto.is_empty()).then_some(texto)
}

/// A precedência do nome: o que o autor escreveu → a legenda do controle → o rótulo de antes
/// → a dica → o nome do componente. Um controle sem nome é invisível para quem não vê a tela,
/// então sempre sobra alguma coisa.
pub fn nome_acessivel(p: &NomeA11y) -> String {
    [
        preenchido(p.escrito),
        preenchido(p.legenda),
        preenchido(p.rotulo_antes),
        preenchido(p.dica),
        preenchido(Some(p.nome)),
    ]
    .into_iter()
    .flatten()
    .map(str::to_string)
    .next()
    .unwrap_or_default()
}

/// Quais tipos têm fala própria — a legenda é o nome do controle. Os que não têm
/// (`TextInput`, `Memo`, `ComboBox`, `ListView`, `Slider`…) recebem o nome de fora: o que o
/// autor escreveu, o rótulo que vem antes no Tab, ou o nome do componente.
pub fn tem_fala_propriia(kind: &ComponentType) -> bool {
    matches!(
        kind,
        ComponentType::Button
            | ComponentType::CheckBox
            | ComponentType::RadioButton
            | ComponentType::Switch
            | ComponentType::GroupBox
            | ComponentType::Text
            | ComponentType::TabPage
    )
}

/// Quais tipos pegam emprestado o rótulo que vem antes deles na ordem do Tab. Botão e caixa
/// não precisam: já se chamam pelo próprio texto.
pub fn empresta_o_rotulo(kind: &ComponentType) -> bool {
    matches!(
        kind,
        ComponentType::TextInput | ComponentType::Memo | ComponentType::ComboBox
    )
}

/// A propriedade que tem o texto do próprio componente — a legenda de um botão, o rótulo de
/// uma caixa. Campo de edição e área de texto não têm: o que está nelas é o valor, e chamar
/// todo campo de "seu nome" seria pior que não chamá-lo.
pub fn legenda_por_chave(node: &ComponentNode) -> Option<&str> {
    let chaves: &[&str] = match node.component_type {
        ComponentType::Button | ComponentType::GroupBox => &["label", "caption", "text"],
        // A aba se chama pelo que está escrito nela, como a caixa de grupo.
        ComponentType::TabPage => &["caption", "text", "label"],
        ComponentType::CheckBox
        | ComponentType::RadioButton
        | ComponentType::Switch
        | ComponentType::Text => &["text", "label"],
        _ => return None,
    };
    chaves
        .iter()
        .find_map(|chave| match node.properties.get(chave) {
            Some(PropertyValue::String(texto)) => Some(texto.as_str()),
            _ => None,
        })
}

fn placeholder_do_no(node: &ComponentNode) -> Option<&str> {
    match node.properties.get("placeholder") {
        Some(PropertyValue::String(texto)) => Some(texto.as_str()),
        _ => None,
    }
}

/// Nome de um nó isolado, sem vizinhos: o que o inspetor mostra enquanto o autor escreve.
pub fn nome_acessivel_do_no(node: &ComponentNode) -> String {
    nome_acessivel(&NomeA11y {
        escrito: node.accessible_name.as_deref(),
        legenda: legenda_por_chave(node),
        rotulo_antes: None,
        dica: placeholder_do_no(node),
        nome: node.name.as_deref().unwrap_or(""),
    })
}

/// A tela com um nó no lugar do que está gravado. É o rascunho do inspetor: enquanto o autor
/// digita, o nome e a casa no Tab têm de ser os do que está na tela, mas a vizinhança — o
/// rótulo que empresta fala, quem conta antes — é a do documento.
fn tela_com_rascunho<'a>(
    root: &'a ComponentNode,
    alvo: &'a ComponentNode,
) -> Cow<'a, ComponentNode> {
    if root.id == alvo.id {
        return Cow::Borrowed(alvo);
    }
    let mut tela = root.clone();
    if substituir_no(&mut tela, alvo) {
        Cow::Owned(tela)
    } else {
        Cow::Borrowed(root)
    }
}

fn substituir_no(node: &mut ComponentNode, alvo: &ComponentNode) -> bool {
    if node.id == alvo.id {
        *node = alvo.clone();
        return true;
    }
    node.children.iter_mut().any(|f| substituir_no(f, alvo))
}

/// O nome que o leitor fala de um nó em edição, com os vizinhos reais. É o que o inspetor
/// mostra enquanto se escreve; sem o documento, só `nome_acessivel_do_no`.
pub fn nome_na_tela(root: &ComponentNode, alvo: &ComponentNode) -> String {
    let tela = tela_com_rascunho(root, alvo);
    nomes_acessiveis(&tela)
        .get(&alvo.id)
        .cloned()
        .unwrap_or_else(|| nome_acessivel_do_no(alvo))
}

/// A casa do nó em edição na ordem do Tab, começando de 1, e `None` para quem o Tab não
/// visita — o "2 de 4" que o inspetor e a prancheta mostram juntos.
pub fn casa_na_tela(root: &ComponentNode, alvo: &ComponentNode) -> Option<usize> {
    let tela = tela_com_rascunho(root, alvo);
    ordem_de_tab(&tela)
        .iter()
        .position(|id| *id == alvo.id)
        .map(|casa| casa + 1)
}

/// A ordem dos irmãos no Tab, dada a chave de cada um. É a regra do `TabOrder` do Delphi: o
/// número escrito é a casa que o componente ocupa, e quem não escreveu nada fica onde foi
/// desenhado — a chave de quem não tem número é a própria posição de pintura, então um
/// documento intocado não muda de ordem e um `TabOrder` 0 vai para a frente.
///
/// Empate (número repetido, ou o 0 escrito contra o 0 automático) resolve assim: primeiro quem
/// tem número, depois pela ordem de pintura. O autor pediu aquela casa; o outro só estava lá.
pub fn ordem_por_tab_order(chaves: &[Option<i32>]) -> Vec<usize> {
    let mut out: Vec<usize> = (0..chaves.len()).collect();
    out.sort_by_key(|casa| {
        (
            chaves[*casa].unwrap_or(*casa as i32),
            chaves[*casa].is_none(),
            *casa,
        )
    });
    out
}

/// Os filhos de um nó na ordem em que o Tab os visita. Os filhos de quem o Tab não visita
/// continuam no percurso: o Tab entra no container e anda dentro dele, como no Delphi.
fn filhos_na_ordem_do_tab(node: &ComponentNode) -> Vec<&ComponentNode> {
    let chaves: Vec<Option<i32>> = node.children.iter().map(|f| f.layout.tab_order).collect();
    ordem_por_tab_order(&chaves)
        .into_iter()
        .map(|casa| &node.children[casa])
        .collect()
}

/// A ordem do Tab sobre a árvore: pré-ordem, que é a ordem de pintura, pulando o que não
/// recebe foco e o que está invisível. É o `Tab 1..=n` que a prancheta pinta, o caminho que
/// o teclado do app percorre e a ordem dos filhos na árvore de acessibilidade. Entre irmãos,
/// manda o `TabOrder` escrito pelo autor — ver [`ordem_por_tab_order`].
pub fn ordem_de_tab(root: &ComponentNode) -> Vec<ComponentId> {
    let mut out = Vec::new();
    collect_ordem(root, &mut out);
    out
}

fn collect_ordem(node: &ComponentNode, out: &mut Vec<ComponentId>) {
    if node.visible && focavel_por_tab(&node.component_type) {
        out.push(node.id);
    }
    for child in filhos_na_ordem_do_tab(node) {
        collect_ordem(child, out);
    }
}

/// O nome de todos os nós do documento, já com o rótulo emprestado de quem vem antes no Tab
/// — e "antes no Tab" é a ordem que o autor escreveu, não a ordem em que a peça foi desenhada.
/// É a conta que o inspetor, a prancheta e a auditoria consultam. O runtime refaz a mesma
/// precedência sobre os widgets vivos porque lá o texto digitado mudou de dono.
pub fn nomes_acessiveis(root: &ComponentNode) -> HashMap<ComponentId, String> {
    let mut out = HashMap::new();
    let mut anterior = None;
    recolher(root, &mut anterior, &mut out);
    out
}

fn recolher(
    node: &ComponentNode,
    anterior: &mut Option<String>,
    out: &mut HashMap<ComponentId, String>,
) {
    let legenda = preenchido(legenda_por_chave(node)).map(str::to_string);
    let nome = nome_acessivel(&NomeA11y {
        escrito: node.accessible_name.as_deref(),
        legenda: legenda.as_deref(),
        // Só os campos que não têm fala própria pegam o rótulo emprestado.
        rotulo_antes: empresta_o_rotulo(&node.component_type)
            .then_some(anterior.as_deref())
            .flatten(),
        dica: placeholder_do_no(node),
        nome: node.name.as_deref().unwrap_or(""),
    });
    out.insert(node.id, nome);
    if node.visible
        && matches!(
            node.component_type,
            ComponentType::Text | ComponentType::GroupBox
        )
        && legenda.is_some()
    {
        *anterior = legenda;
    }
    for child in filhos_na_ordem_do_tab(node) {
        recolher(child, anterior, out);
    }
}

/// Os irmãos que têm `TabOrder` repetido no mesmo container. O Delphi aceita e desempata pela
/// criação; aqui o desempate é a ordem de pintura, então nada quebra — mas dois campos com o
/// mesmo número quase sempre significam que o autor escreveu um a menos.
pub fn tab_orders_duplicados(node: &ComponentNode) -> Vec<(i32, Vec<String>)> {
    let mut out = Vec::new();
    let mut vistos: HashMap<i32, Vec<String>> = HashMap::new();
    for child in &node.children {
        if let Some(ordem) = child.layout.tab_order {
            vistos.entry(ordem).or_default().push(
                child
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("#{}", child.id.0)),
            );
        }
    }
    for (ordem, nomes) in vistos {
        if nomes.len() > 1 {
            out.push((ordem, nomes));
        }
    }
    out.sort_by_key(|(ordem, _)| *ordem);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O par do Delphi no teclado: o controle é o ponto de parada, a folha é o que ele mostra. Pôr
    /// as abas na lista daria ao autor uma numeração que o app nunca visita.
    #[test]
    fn o_controle_de_abas_e_focavel_e_a_folha_nao() {
        assert!(focavel_por_tab(&ComponentType::PageControl));
        assert!(
            !focavel_por_tab(&ComponentType::TabPage),
            "uma parada por controle, não uma por página"
        );
        assert_eq!(
            papel_acessivel(&ComponentType::PageControl),
            AccessibleRole::TabList
        );
        assert_eq!(
            papel_acessivel(&ComponentType::TabPage),
            AccessibleRole::Tab
        );
        assert_eq!(
            papel_da_plataforma(AccessibleRole::TabList),
            accesskit::Role::TabList
        );
        assert_eq!(
            papel_da_plataforma(AccessibleRole::Tab),
            accesskit::Role::Tab
        );
        assert_eq!(AccessibleRole::TabList.rotulo(), "conjunto de abas");
        assert_eq!(AccessibleRole::Tab.rotulo(), "aba");
        // A folha se chama pela legenda da tira; o controle, pelo nome que o autor escreveu.
        assert!(tem_fala_propriia(&ComponentType::TabPage));
        assert!(!tem_fala_propriia(&ComponentType::PageControl));
    }

    /// A aba lê a legenda pela chave que a paleta escreve, na ordem do Delphi: `caption` manda, e o
    /// `text` fica por trás para uma folha chamada pelo texto não sair muda.
    #[test]
    fn a_folha_empresta_o_nome_da_legenda_da_tira() {
        let mut aba = ComponentNode::new(ComponentType::TabPage);
        aba.properties
            .set("text", PropertyValue::String("segunda".into()));
        assert_eq!(
            legenda_por_chave(&aba),
            Some("segunda"),
            "sem caption o texto da folha empresta o nome"
        );
        aba.properties
            .set("caption", PropertyValue::String("Dados".into()));
        assert_eq!(
            legenda_por_chave(&aba),
            Some("Dados"),
            "a legenda da tira vem antes do texto"
        );
        let controle = ComponentNode::new(ComponentType::PageControl);
        assert_eq!(
            legenda_por_chave(&controle),
            None,
            "o controle não tem texto próprio: quem o nomeia é o autor"
        );
    }
}
