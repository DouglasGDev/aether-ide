//! O índice de ações: o que cada evento do desenho declara, o que de fato existe no
//! `handlers.rs`, e o que um lado promete e o outro não tem.
//!
//! Três regras mandam aqui:
//!
//! * **Um nome, uma origem.** O nome vem do vínculo `CallFunction` quando o autor batizou;
//!   vem do desenho (componente + evento) quando ninguém batizou. O índice diz qual dos
//!   dois casos é — porque renomear um componente desenhado move o nome derivado, e isso é
//!   a diferença entre a função continuar sua e virar órfã.
//! * **O arquivo é a verdade sobre o código.** "Existe" é o que está escrito no
//!   `handlers.rs`, lido de verdade (linha, corpo), não o que a geração sonha.
//! * **Código solto não roda.** `EventHandler::RustCode` é vestígio do modelo antigo: a
//!   geração só conecta nome de função. O índice mostra a ação como *não roda* em vez de
//!   fingir que ela faz alguma coisa.

use std::collections::{BTreeMap, HashSet};

use aether_core::events::{RUNTIME_EVENTS, supported_events_for};
use aether_core::{
    ComponentId, ComponentNode, CursorAction, DesignDocument, EventHandler, NavTarget,
};

use crate::generator::{
    ProjectScreen, display_name, handler_name, prefix_map_with, project_names, snake_case,
    type_key, unique_snake,
};

/// Uma ação declarada no desenho: quem dispara, que função chama e o que mais o evento faz
/// por fora da função (destino e cursor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acao {
    /// O componente dono do evento — é por ele que o IDE volta ao desenho, não pelo nome.
    pub id: ComponentId,
    pub tela: String,
    pub componente: String,
    pub evento: String,
    /// A função que o `ui.rs` gerado chama.
    pub funcao: String,
    /// `true` quando o nome veio de um vínculo `CallFunction` — o autor batizou.
    pub batizada: bool,
    /// Texto do vínculo `RustCode`, quando houver: ele não vira chamada nenhuma.
    pub codigo_solto: Option<String>,
    pub nav: Option<NavTarget>,
    pub cursor: Option<CursorAction>,
}

impl Acao {
    /// `Pedido · Salvar [onClick]` — como a linha se apresenta em qualquer lista.
    pub fn origem(&self) -> String {
        format!("{} · {} [{}]", self.tela, self.componente, self.evento)
    }

    /// O resumo do que a ação faz, na ordem em que roda: a função, o cursor, o destino.
    pub fn resumo(&self) -> String {
        let mut partes = vec![if self.codigo_solto.is_some() {
            format!("código solto em {}", self.funcao)
        } else {
            format!("→ {}", self.funcao)
        }];
        if let Some(cursor) = &self.cursor {
            partes.push(format!("fonte {}: {}", cursor.fonte, cursor.op.rotulo()));
        }
        if let Some(nav) = &self.nav {
            partes.push(nav.resumo());
        }
        partes.join(" · ")
    }

    /// A frase que explica o que está torto nesta linha, ou `None` quando ela é honesta.
    ///
    /// Nome derivado só é defeito quando há corpo escrito atrás dele: perder um stub vazio
    /// ao renomear um componente não custa nada ao autor — perder um corpo escrito custa.
    pub fn defeito(&self, no_arquivo: bool, corpo_escrito: bool) -> Option<&'static str> {
        if self.codigo_solto.is_some() {
            return Some("nada roda: o vínculo é código solto e a geração só chama nome de função");
        }
        if self.batizada {
            return (!no_arquivo).then_some("a função batizada não existe no handlers.rs");
        }
        corpo_escrito
            .then_some("nome derivado do componente: renomear ou colar deixa esta função órfã")
    }
}

/// As ações de uma tela, com os nomes que a geração daquele documento usa.
pub fn acoes(doc: &DesignDocument) -> Vec<Acao> {
    let mut usados: HashSet<String> = HashSet::new();
    let prefixes = prefix_map_with(doc, &mut usados);
    let mut out = Vec::new();
    coletar(&doc.root, &doc.name, &prefixes, &mut out);
    out
}

/// As ações do projeto inteiro, com a mesma numeração de nomes da geração multi-tela — duas
/// telas com botão "Entrar" têm funções diferentes aqui também.
pub fn acoes_do_projeto(screens: &[ProjectScreen<'_>]) -> Vec<Acao> {
    let mut out = Vec::new();
    for ((nome, doc), (_, prefixes)) in screens.iter().zip(project_names(screens)) {
        coletar(&doc.root, nome, &prefixes, &mut out);
    }
    out
}

/// O nome que a geração escreve no `ui.rs` para um evento de um componente, como
/// `(função, batizada, código solto)`. Dono único dessa conta: `write_events` e o índice
/// leem daqui para não discordarem.
pub(crate) fn nome_do_evento(
    node: &ComponentNode,
    event: &str,
    prefix: &str,
) -> (String, bool, Option<String>) {
    let binding = node.events.iter().find(|b| b.event_name == event);
    match binding.map(|b| &b.handler) {
        Some(EventHandler::CallFunction(nome)) => (nome.clone(), true, None),
        Some(EventHandler::RustCode(codigo)) => (
            handler_name(prefix, event),
            false,
            Some(codigo.trim().to_string()),
        ),
        Some(EventHandler::SetProperty(_, _, _)) | None => {
            (handler_name(prefix, event), false, None)
        }
    }
}

fn coletar(
    node: &ComponentNode,
    tela: &str,
    prefixes: &BTreeMap<u64, String>,
    out: &mut Vec<Acao>,
) {
    let prefix = prefixes
        .get(&node.id.0)
        .cloned()
        .unwrap_or_else(|| "widget".into());
    for event in supported_events_for(&type_key(&node.component_type)) {
        if !RUNTIME_EVENTS.contains(event) {
            continue;
        }
        // Evento sem vínculo é o botão que ninguém programou: o stub existe, mas não é uma
        // ação que o autor declarou — não entra no índice.
        let Some(binding) = node.events.iter().find(|b| b.event_name == *event) else {
            continue;
        };
        let (funcao, batizada, codigo_solto) = nome_do_evento(node, event, &prefix);
        // Vínculo que não chama função nenhuma e não move cursor nem viaja é o
        // `SetProperty` do modelo antigo, que a geração descarta igual ao código solto.
        if !batizada && codigo_solto.is_none() && binding.nav.is_none() && binding.cursor.is_none()
        {
            continue;
        }
        out.push(Acao {
            id: node.id,
            tela: tela.to_string(),
            componente: display_name(node),
            evento: event.to_string(),
            funcao,
            batizada,
            codigo_solto,
            nav: binding.nav.clone(),
            cursor: binding.cursor.clone(),
        });
    }
    for child in &node.children {
        coletar(child, tela, prefixes, out);
    }
}

/// Um evento vivível do desenho e o nome que a geração escreve para ele.
///
/// Diferente de [`Acao`]: aqui entra também o evento que ninguém declarou — o inspetor
/// precisa dizer qual nome vai sair do desenho *antes* de o autor escrever qualquer coisa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventoNominado {
    pub id: ComponentId,
    pub evento: String,
    pub funcao: String,
    /// `true` quando o nome veio de um vínculo `CallFunction`.
    pub batizada: bool,
    /// Vínculo que não chama função, não viaja e não mexe em cursor: a geração descarta.
    pub mudo: bool,
}

/// Todos os `(componente, evento)` que o runtime desktop conhece, na mesma conta de nomes
/// que o `ui.rs` usa.
pub fn eventos_nominados(doc: &DesignDocument) -> Vec<EventoNominado> {
    let mut usados: HashSet<String> = HashSet::new();
    let prefixes = prefix_map_with(doc, &mut usados);
    let mut out = Vec::new();
    let mut pilha: Vec<&ComponentNode> = vec![&doc.root];
    while let Some(node) = pilha.pop() {
        let prefix = prefixes
            .get(&node.id.0)
            .cloned()
            .unwrap_or_else(|| "widget".into());
        for event in supported_events_for(&type_key(&node.component_type)) {
            if !RUNTIME_EVENTS.contains(event) {
                continue;
            }
            let binding = node.events.iter().find(|b| b.event_name == *event);
            let (funcao, batizada, codigo_solto) = nome_do_evento(node, event, &prefix);
            let mudo = !batizada
                && codigo_solto.is_none()
                && binding.is_none_or(|b| b.nav.is_none() && b.cursor.is_none());
            out.push(EventoNominado {
                id: node.id,
                evento: event.to_string(),
                funcao,
                batizada,
                mudo,
            });
        }
        pilha.extend(node.children.iter().rev());
    }
    out
}

/// Uma função escrita no `handlers.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Funcao {
    pub nome: String,
    /// Linha (1-based) da declaração `pub fn` — é para onde o IDE salta.
    pub linha: usize,
    /// Corpo que ainda é só o placeholder do IDE (`app.message("nome")`).
    pub stub: bool,
}

/// Lê o `handlers.rs` de verdade: nome, linha e se o corpo ainda é placeholder.
///
/// Chaves dentro de texto, caractere e comentário não contam — é o que impede um
/// `app.message("{")` de fechar a função antes da hora.
pub fn funcoes_do_arquivo(fonte: &str) -> Vec<Funcao> {
    let mut out = Vec::new();
    let linhas: Vec<&str> = fonte.lines().collect();
    let mut i = 0;
    while i < linhas.len() {
        let Some(nome) = nome_da_declaracao(linhas[i]) else {
            i += 1;
            continue;
        };
        let inicio = i;
        let mut profundidade = 0;
        let mut corpo = String::new();
        let mut aberto = false;
        while i < linhas.len() {
            let (delta, resto) = saldo_de_chaves(linhas[i]);
            if !aberto && resto.is_some() {
                aberto = true;
            }
            if aberto {
                corpo.push_str(if i == inicio {
                    resto.unwrap_or("")
                } else {
                    linhas[i]
                });
                corpo.push('\n');
            }
            profundidade += delta;
            i += 1;
            if aberto && profundidade == 0 {
                break;
            }
        }
        out.push(Funcao {
            nome,
            linha: inicio + 1,
            stub: corpo_e_placeholder(&corpo),
        });
    }
    out
}

fn nome_da_declaracao(linha: &str) -> Option<String> {
    let apos = linha.trim_start().strip_prefix("pub fn ")?;
    let nome = apos.split(['(', '<', ' ']).next()?;
    if nome.is_empty() || !nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some(nome.to_string())
}

/// `+1` ao abrir, `-1` ao fechar, ignorando o que está dentro de texto, caractere ou
/// comentário de linha. `Some(texto)` é o resto da linha depois do primeiro `{`.
fn saldo_de_chaves(linha: &str) -> (i32, Option<&str>) {
    let mut saldo = 0i32;
    let mut texto = false;
    let mut caractere = false;
    let mut escape = false;
    let mut primeiro: Option<&str> = None;
    for (offset, ch) in linha.char_indices() {
        if texto || caractere {
            let fechar = if texto { '"' } else { '\'' };
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == fechar {
                texto = false;
                caractere = false;
            }
            continue;
        }
        match ch {
            '"' => texto = true,
            '\'' => caractere = true,
            '/' if linha[offset..].starts_with("//") => break,
            '{' => {
                saldo += 1;
                if primeiro.is_none() {
                    primeiro = Some(&linha[offset + ch.len_utf8()..]);
                }
            }
            '}' => saldo -= 1,
            _ => {}
        }
    }
    (saldo, primeiro)
}

/// Placeholder do IDE: corpo vazio, ou só `app.message(…)` e comentários.
fn corpo_e_placeholder(corpo: &str) -> bool {
    for linha in corpo.lines() {
        let limpa = linha.trim();
        if limpa.is_empty()
            || limpa.starts_with("//")
            || limpa.starts_with("app.message(")
            || limpa == "}"
        {
            continue;
        }
        return false;
    }
    true
}

/// O cruzamento das duas fontes de verdade: o desenho e o arquivo.
#[derive(Debug, Clone, Default)]
pub struct Indice {
    pub acoes: Vec<Acao>,
    pub funcoes: Vec<Funcao>,
    /// O autor batizou uma função que não está no arquivo.
    pub sem_funcao: Vec<String>,
    /// A função existe e nenhum evento a chama.
    pub orfas: Vec<String>,
    /// A função existe e ainda é placeholder.
    pub stubs: Vec<String>,
    /// A ação é código solto: nada roda.
    pub nao_rodam: Vec<String>,
}

impl Indice {
    /// A linha do arquivo que um nome abre — `None` quando ele não tem corpo nenhum.
    pub fn linha_de(&self, funcao: &str) -> Option<usize> {
        self.funcoes
            .iter()
            .find(|f| f.nome == funcao)
            .map(|f| f.linha)
    }

    /// Quem chama esta função, nas mesmas palavras do índice.
    pub fn quem_chama(&self, funcao: &str) -> Vec<String> {
        self.acoes
            .iter()
            .filter(|a| a.funcao == funcao)
            .map(|a| a.origem())
            .collect()
    }

    /// O que o índice sabe sobre uma ação: existe no arquivo? tem corpo escrito?
    pub fn estado(&self, acao: &Acao) -> (bool, bool) {
        let funcao = self.funcoes.iter().find(|f| f.nome == acao.funcao);
        (funcao.is_some(), funcao.is_some_and(|f| !f.stub))
    }

    /// A frase de defeito da linha, ou `None` quando ela é honesta.
    pub fn defeito(&self, acao: &Acao) -> Option<&'static str> {
        let (existe, escrita) = self.estado(acao);
        acao.defeito(existe, escrita)
    }

    /// (ações, batizadas pelo autor, tortas) — os três números do cabeçalho do painel.
    pub fn contagem(&self) -> (usize, usize, usize) {
        let batizadas = self.acoes.iter().filter(|a| a.batizada).count();
        let tortas = self
            .acoes
            .iter()
            .filter(|a| self.defeito(a).is_some())
            .count();
        (self.acoes.len(), batizadas, tortas)
    }
}

/// Índice de uma tela.
pub fn indice(doc: &DesignDocument, fonte: &str) -> Indice {
    cruzar(acoes(doc), fonte)
}

/// Índice do projeto.
pub fn indice_do_projeto(screens: &[ProjectScreen<'_>], fonte: &str) -> Indice {
    cruzar(acoes_do_projeto(screens), fonte)
}

fn cruzar(acoes: Vec<Acao>, fonte: &str) -> Indice {
    let funcoes = funcoes_do_arquivo(fonte);
    let nomes: HashSet<&str> = funcoes.iter().map(|f| f.nome.as_str()).collect();
    let chamadas: HashSet<&str> = acoes.iter().map(|a| a.funcao.as_str()).collect();
    let mut sem_funcao: Vec<String> = acoes
        .iter()
        .filter(|a| a.batizada && !nomes.contains(a.funcao.as_str()))
        .map(|a| a.funcao.clone())
        .collect();
    sem_funcao.sort_unstable();
    sem_funcao.dedup();
    let mut orfas: Vec<String> = funcoes
        .iter()
        .filter(|f| !chamadas.contains(f.nome.as_str()))
        .map(|f| f.nome.clone())
        .collect();
    orfas.sort_unstable();
    orfas.dedup();
    let stubs = funcoes
        .iter()
        .filter(|f| f.stub)
        .map(|f| f.nome.clone())
        .collect();
    let nao_rodam = acoes
        .iter()
        .filter(|a| a.codigo_solto.is_some())
        .map(|a| a.origem())
        .collect();
    Indice {
        acoes,
        funcoes,
        sem_funcao,
        orfas,
        stubs,
        nao_rodam,
    }
}

/// O fim do órfão silencioso: todo nome derivado que **já tem corpo escrito** vira vínculo
/// explícito, para renomear ou colar um componente não deixar a função do autor fora do
/// caminho. Devolve `(componente, evento, função)` na ordem da árvore; o IDE aplica como
/// `CallFunction` e a lista vira estável a partir daí.
pub fn congelar_nomes(doc: &DesignDocument, fonte: &str) -> Vec<(ComponentId, String, String)> {
    congelar(acoes(doc), fonte)
}

/// As mesmas contas de [`congelar_nomes`] para um app multi-tela, com o nome que a geração
/// daquele conjunto usa em cada tela.
pub fn congelar_nomes_do_projeto(
    screens: &[ProjectScreen<'_>],
    fonte: &str,
) -> Vec<(ComponentId, String, String)> {
    congelar(acoes_do_projeto(screens), fonte)
}

fn congelar(acoes: Vec<Acao>, fonte: &str) -> Vec<(ComponentId, String, String)> {
    let funcoes = funcoes_do_arquivo(fonte);
    let escritas: HashSet<&str> = funcoes
        .iter()
        .filter(|f| !f.stub)
        .map(|f| f.nome.as_str())
        .collect();
    acoes
        .into_iter()
        .filter(|a| !a.batizada && a.codigo_solto.is_none() && escritas.contains(a.funcao.as_str()))
        .map(|a| (a.id, a.evento, a.funcao))
        .collect()
}

/// Nome de função Rust que o IDE aceita escrever: `snake_case` do que o autor digitou, com
/// o sufixo de desambiguação quando o nome já está tomado.
pub fn sugestao(componente: &str, evento: &str, tomadas: &[String]) -> String {
    let raiz = format!("{}_{}", snake_case(componente), snake_case(evento));
    let mut usados: HashSet<String> = tomadas.iter().cloned().collect();
    unique_snake(&raiz, &mut usados)
}

/// O `handlers.rs` com uma função trocada de nome: só a declaração muda, o corpo é do autor.
/// Recusa antes de tocar em qualquer coisa.
pub fn renomear_no_arquivo(fonte: &str, de: &str, para: &str) -> Result<String, String> {
    let alvo = snake_case(para);
    if alvo.is_empty() {
        return Err("a função precisa de um nome".into());
    }
    if alvo != para {
        return Err(format!(
            "nome de função Rust é «{alvo}» — «{para}» tem acento, espaço ou maiúscula"
        ));
    }
    let existentes = funcoes_do_arquivo(fonte);
    if !existentes.iter().any(|f| f.nome == de) {
        return Err(format!("não há função «{de}» no handlers.rs"));
    }
    if existentes.iter().any(|f| f.nome == alvo) {
        return Err(format!("já existe uma função «{alvo}» no handlers.rs"));
    }
    let marker = format!("fn {de}(");
    if fonte.matches(&marker).count() != 1 {
        return Err(format!(
            "«{de}» aparece {} vezes no arquivo — renomeie uma por uma",
            fonte.matches(&marker).count()
        ));
    }
    Ok(fonte.replace(&marker, &format!("fn {alvo}(")))
}

/// A função nova, no formato dos stubs do IDE, com a linha de quem a chama em cima — é o
/// que responde "como cheguei aqui" dentro do próprio arquivo. Pronta para acrescentar ao
/// fim do `handlers.rs`, no mesmo estilo da geração.
pub fn funcao_nova(nome: &str, quem: &[String]) -> String {
    let mut out = String::from("\n");
    for origem in quem {
        out.push_str(&format!("/// chamado por: {origem}\n"));
    }
    out.push_str(&stub_fn_de(nome));
    out
}

/// Mesma forma do stub da geração: `app.message("nome")` como corpo de origem.
pub fn stub_fn_de(nome: &str) -> String {
    let escapado = nome.replace('\\', "\\\\").replace('"', "\\\"");
    format!("pub fn {nome}(app: &mut App) {{\n    app.message(\"{escapado}\");\n}}\n")
}

#[cfg(test)]
mod testes {
    use super::*;
    use aether_core::{
        ComponentType, CursorOp, DesignDocument, EventBinding, EventHandler, NavMode, PropertyValue,
    };

    fn documento(botoes: Vec<ComponentNode>) -> DesignDocument {
        let mut raiz = ComponentNode::new(ComponentType::Container).with_name("Raiz");
        raiz.children = botoes;
        DesignDocument::new("Pedido").with_root(raiz)
    }

    #[test]
    fn botao_sem_vinculo_nao_e_acao_declarada() {
        let btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        let doc = documento(vec![btn]);
        assert!(acoes(&doc).is_empty(), "botão vazio não é ação do autor");
    }

    #[test]
    fn nome_batizado_carrega_o_nome_do_vinculo() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::CallFunction("salvar_pedido".into()),
        ));
        let id = btn.id;
        let lista = acoes(&documento(vec![btn]));
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].funcao, "salvar_pedido");
        assert!(lista[0].batizada);
        assert_eq!(lista[0].id, id);
        assert_eq!(lista[0].origem(), "Pedido · Salvar [onClick]");
    }

    #[test]
    fn codigo_solto_nao_vira_chamada_mas_aparece_no_indice() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(
            EventBinding::new(
                btn.id,
                "onClick",
                EventHandler::RustCode("  println!(\"x\");  ".into()),
            )
            .going_to(NavTarget::to("Cardapio", NavMode::Replace)),
        );
        let lista = acoes(&documento(vec![btn]));
        assert_eq!(lista[0].funcao, "salvar_on_click");
        assert!(!lista[0].batizada);
        assert_eq!(lista[0].codigo_solto.as_deref(), Some("println!(\"x\");"));
        assert_eq!(
            lista[0].resumo(),
            "código solto em salvar_on_click · vai para Cardapio (trocar)"
        );
    }

    #[test]
    fn navegacao_sozinha_sem_funcao_batizada_tambem_e_acao() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Voltar");
        btn.events.push(
            EventBinding::new(
                btn.id,
                "onClick",
                EventHandler::SetProperty(
                    ComponentId(9),
                    "text".into(),
                    PropertyValue::String(String::new()),
                ),
            )
            .going_to(NavTarget::back()),
        );
        let lista = acoes(&documento(vec![btn]));
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].resumo(), "→ voltar_on_click · vai para voltar");
    }

    #[test]
    fn cursor_entrada_na_frase_com_a_palavra_do_operador() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Postar");
        btn.events.push(
            EventBinding::new(btn.id, "onClick", EventHandler::CallFunction("ir".into()))
                .moving_cursor(CursorAction::novo("pedidos", CursorOp::Postar)),
        );
        let lista = acoes(&documento(vec![btn]));
        assert_eq!(lista[0].resumo(), "→ ir · fonte pedidos: postar");
    }

    #[test]
    fn le_funcao_com_chave_dentro_de_texto_sem_fechar_antes_da_hora() {
        let fonte = "pub fn abra(app: &mut App) {\n    app.message(\"{\");\n    app.message(\"}\");\n}\n\npub fn feche(app: &mut App) {\n    app.message(\"feche\");\n}\n";
        let funcoes = funcoes_do_arquivo(fonte);
        assert_eq!(
            funcoes
                .iter()
                .map(|f| (f.nome.as_str(), f.linha, f.stub))
                .collect::<Vec<_>>(),
            vec![("abra", 1, true), ("feche", 6, true)]
        );
    }

    #[test]
    fn corpo_escrito_deixa_de_ser_stub() {
        let fonte = "pub fn salvar(app: &mut App) {\n    app.mutou();\n}\n";
        assert!(!funcoes_do_arquivo(fonte)[0].stub);
    }

    #[test]
    fn comentario_e_aspa_simples_nao_confundem_a_conta() {
        let fonte = "pub fn uma(app: &mut App) {\n    // pub fn duas\n    let _ = '}';\n    let _ = \"}\\\"{\";\n}\n";
        let funcoes = funcoes_do_arquivo(fonte);
        assert_eq!(funcoes.len(), 1);
        assert!(!funcoes[0].stub, "o corpo tem código depois do comentário");
    }

    #[test]
    fn indice_aponta_o_que_nao_existe_e_o_que_ninguem_chama() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::CallFunction("confirmar".into()),
        ));
        let fonte = "pub fn antiga(app: &mut App) {\n    app.message(\"antiga\");\n}\n";
        let idx = indice(&documento(vec![btn]), fonte);
        assert_eq!(idx.sem_funcao, vec!["confirmar".to_string()]);
        assert_eq!(idx.orfas, vec!["antiga".to_string()]);
        assert_eq!(idx.linha_de("antiga"), Some(1));
        assert_eq!(idx.linha_de("confirmar"), None);
        assert_eq!(
            idx.quem_chama("confirmar"),
            vec!["Pedido · Salvar [onClick]"]
        );
    }

    #[test]
    fn acao_de_codigo_solto_nao_roda_e_a_funcao_contada_como_chamada() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::RustCode("feito()".into()),
        ));
        let fonte =
            "pub fn salvar_on_click(app: &mut App) {\n    app.message(\"salvar_on_click\");\n}\n";
        let idx = indice(&documento(vec![btn]), fonte);
        assert_eq!(idx.nao_rodam, vec!["Pedido · Salvar [onClick]".to_string()]);
        assert!(
            idx.orfas.is_empty(),
            "a geração chama o nome derivado, então ele não é órfão"
        );
        assert!(idx.sem_funcao.is_empty());
    }

    #[test]
    fn congelar_vira_callfunction_so_a_funcao_com_corpo() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(
            EventBinding::new(
                btn.id,
                "onClick",
                EventHandler::SetProperty(
                    ComponentId(9),
                    "text".into(),
                    PropertyValue::String(String::new()),
                ),
            )
            .moving_cursor(CursorAction::novo("pedidos", CursorOp::Proximo)),
        );
        let id = btn.id;
        let doc = documento(vec![btn]);
        let fonte = "pub fn salvar_on_click(app: &mut App) {\n    app.grava();\n}\n";
        assert_eq!(
            congelar_nomes(&doc, fonte),
            vec![(id, "onClick".to_string(), "salvar_on_click".to_string())]
        );
        let stub =
            "pub fn salvar_on_click(app: &mut App) {\n    app.message(\"salvar_on_click\");\n}\n";
        assert!(
            congelar_nomes(&doc, stub).is_empty(),
            "corpo que ainda é placeholder não vale congelar"
        );
    }

    #[test]
    fn codigo_solto_nao_e_congelado_em_silencio() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::RustCode("app.grava();".into()),
        ));
        let doc = documento(vec![btn]);
        let fonte = "pub fn salvar_on_click(app: &mut App) {\n    app.grava();\n}\n";
        assert!(
            congelar_nomes(&doc, fonte).is_empty(),
            "converter código solto em função apaga texto do autor — é oferta do painel, não gesto automático"
        );
    }

    #[test]
    fn renomear_recusa_nome_torto_funcao_inexistente_e_repetida() {
        let fonte = "pub fn salvar(app: &mut App) {\n    app.grava();\n}\n";
        assert!(renomear_no_arquivo(fonte, "salvar", "Salvar Pedido").is_err());
        assert!(renomear_no_arquivo(fonte, "salvar", "salvar").is_err());
        assert!(renomear_no_arquivo(fonte, "ausente", "outro").is_err());
        let duas = "pub fn a(app: &mut App) {}\npub fn a(app: &mut App) {}\n";
        assert!(renomear_no_arquivo(duas, "a", "b").is_err());
        let novo = renomear_no_arquivo(fonte, "salvar", "gravar_pedido").unwrap();
        assert_eq!(
            novo,
            "pub fn gravar_pedido(app: &mut App) {\n    app.grava();\n}\n"
        );
    }

    #[test]
    fn sugestao_de_nome_evita_tomadas_e_sai_identificador_valido() {
        let tomadas = vec!["salvar_on_click".to_string()];
        assert_eq!(sugestao("Salvar", "onClick", &tomadas), "salvar_on_click_2");
        assert_eq!(sugestao("Nota", "onSubmit", &[]), "nota_on_submit");
        assert_eq!(sugestao("Ação", "onClick", &[]), "acao_on_click");
        assert_eq!(sugestao("2 fase", "onClick", &[]), "n_2_fase_on_click");
    }

    #[test]
    fn funcao_nova_carrega_a_linha_de_quem_chama() {
        let texto = funcao_nova("confirmar", &["Pedido · Salvar [onClick]".to_string()]);
        assert_eq!(
            texto,
            "\n/// chamado por: Pedido · Salvar [onClick]\npub fn confirmar(app: &mut App) {\n    app.message(\"confirmar\");\n}\n"
        );
        let dentro = format!("use aether_runtime::prelude::*;\n{texto}");
        let funcoes = funcoes_do_arquivo(&dentro);
        assert_eq!(
            funcoes[0].linha, 4,
            "o IDE salta na declaração, não no comentário"
        );
        assert!(funcoes[0].stub);
    }

    #[test]
    fn defeito_diz_o_que_esta_torto_na_linha() {
        let derivada = Acao {
            id: ComponentId(10),
            tela: "Pedido".into(),
            componente: "Salvar".into(),
            evento: "onClick".into(),
            funcao: "salvar_on_click".into(),
            batizada: false,
            codigo_solto: None,
            nav: None,
            cursor: None,
        };
        assert_eq!(
            derivada.defeito(true, false),
            None,
            "stub vazio pode morrer sem drama"
        );
        assert!(derivada.defeito(true, true).unwrap().contains("órfã"));
        let batizada = Acao {
            batizada: true,
            funcao: "confirmar".into(),
            ..derivada.clone()
        };
        assert_eq!(
            batizada.defeito(false, false).unwrap(),
            "a função batizada não existe no handlers.rs"
        );
        assert_eq!(batizada.defeito(true, true), None);
        let solto = Acao {
            codigo_solto: Some("x".into()),
            ..derivada
        };
        assert!(solto.defeito(true, true).unwrap().starts_with("nada roda"));
    }

    #[test]
    fn duas_telas_com_o_mesmo_botao_tem_funcoes_diferentes_no_indice() {
        let mut primeira = DesignDocument::new("TelaPrincipal");
        primeira
            .root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Entrar"));
        let mut segunda = DesignDocument::new("Cadastro");
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::CallFunction("entrar_cadastro".into()),
        ));
        segunda.root.children.push(btn);
        let telas = [("TelaPrincipal", &primeira), ("Cadastro", &segunda)];
        let lista = acoes_do_projeto(&telas);
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].tela, "Cadastro");
        assert_eq!(lista[0].funcao, "entrar_cadastro");
    }

    #[test]
    fn contagem_junta_acoes_batizadas_e_tortas() {
        let mut batizado = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        batizado.events.push(EventBinding::new(
            batizado.id,
            "onClick",
            EventHandler::CallFunction("confirmar".into()),
        ));
        let mut derivado = ComponentNode::new(ComponentType::Button).with_name("Cancelar");
        derivado.events.push(
            EventBinding::new(derivado.id, "onClick", EventHandler::RustCode("x".into()))
                .going_to(NavTarget::back()),
        );
        let fonte = "pub fn confirmar(app: &mut App) {\n    app.grava();\n}\n";
        let idx = indice(&documento(vec![batizado, derivado]), fonte);
        assert_eq!(idx.contagem(), (2, 1, 1));
        assert_eq!(idx.stubs, Vec::<String>::new());
    }

    #[test]
    fn o_inspetor_recebe_nome_ate_de_evento_sem_vinculo() {
        let mut btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        btn.events.push(EventBinding::new(
            btn.id,
            "onClick",
            EventHandler::SetProperty(
                ComponentId(9),
                "text".into(),
                PropertyValue::String("x".into()),
            ),
        ));
        let btn_id = btn.id;
        let caixa = ComponentNode::new(ComponentType::TextInput).with_name("Busca");
        let caixa_id = caixa.id;
        let doc = documento(vec![btn, caixa]);
        let nomes = eventos_nominados(&doc);
        let click = nomes
            .iter()
            .find(|nome| nome.id == btn_id && nome.evento == "onClick")
            .expect("o onClick do botão tem nome");
        assert_eq!(click.funcao, "salvar_on_click");
        assert!(!click.batizada);
        assert!(
            click.mudo,
            "SetProperty sem destino nem cursor não roda nada no runtime"
        );
        let change = nomes
            .iter()
            .find(|nome| nome.id == caixa_id && nome.evento == "onChange")
            .expect("o onChange da caixa tem nome antes de alguém vincular");
        assert_eq!(change.funcao, "busca_on_change");
        assert!(
            change.mudo,
            "evento sem vínculo é o botão que ninguém programou"
        );
        assert!(
            !nomes.iter().any(|nome| nome.evento == "onLongPress"),
            "o que o runtime desktop não dispara não entra na lista"
        );
    }

    #[test]
    fn indice_e_inspetor_nao_discordam_do_ui_rs() {
        let mut batizado = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        batizado.events.push(EventBinding::new(
            batizado.id,
            "onClick",
            EventHandler::CallFunction("confirmar".into()),
        ));
        let mut derivado = ComponentNode::new(ComponentType::Button).with_name("Cancelar");
        derivado.events.push(
            EventBinding::new(
                derivado.id,
                "onClick",
                EventHandler::SetProperty(
                    ComponentId(9),
                    "text".into(),
                    PropertyValue::String("x".into()),
                ),
            )
            .going_to(NavTarget::back()),
        );
        let doc = documento(vec![batizado, derivado]);
        let nomes = eventos_nominados(&doc);
        let ui = crate::generator::ui_source(&doc);
        for acao in acoes(&doc) {
            let nome = nomes
                .iter()
                .find(|nome| nome.id == acao.id && nome.evento == acao.evento)
                .unwrap_or_else(|| panic!("o inspetor perdeu {}", acao.origem()));
            assert_eq!(nome.funcao, acao.funcao, "{}", acao.origem());
            assert_eq!(nome.batizada, acao.batizada);
            assert!(
                ui.contains(&format!("crate::handlers::{}", acao.funcao)),
                "o índice promete {} mas o ui.rs escreve outra coisa:\n{ui}",
                acao.funcao
            );
        }
        assert_eq!(
            nomes.len(),
            3,
            "um nome por evento vivível — a raiz também tem onClick: {nomes:?}"
        );
    }
}
