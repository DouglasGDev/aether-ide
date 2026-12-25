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
    type_key, unique_snake, vinculo_que_roda,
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

/// Uma função escrita no `handlers.rs` — pública ou não, livre ou dentro de `impl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Funcao {
    pub nome: String,
    /// Linha (1-based) da declaração — é para onde o IDE salta.
    pub linha: usize,
    /// Linha da chave que fecha o corpo; `linha..=fim` é o domínio do corpo no arquivo.
    pub fim: usize,
    /// Corpo que o autor ainda não escreveu (vazio, ou o molde antigo do IDE).
    pub stub: bool,
    /// A declaração é `pub` — sem isto o `ui.rs` gerado não alcança a função.
    pub publica: bool,
    /// A declaração está dentro de um bloco (`impl App`), não livre no arquivo.
    pub metodo: bool,
    /// O que o corpo faz, lido do texto.
    pub prosa: Prosa,
}

impl Funcao {
    /// O que o runtime pode chamar de fora: `pub fn` livre no arquivo. Ajuda privada e método
    /// de `impl` são do autor — o índice as conhece e busca, mas nenhuma ação do desenho aponta
    /// para elas, então não são handlers e não ficam órfãs quando ninguém as chama.
    pub fn alcanca(&self) -> bool {
        self.publica && !self.metodo
    }

    /// A palavra que a janela põe na linha: nada para um handler, `ajuda` para o resto.
    pub fn papel(&self) -> Option<&'static str> {
        if self.alcanca() {
            None
        } else if self.metodo {
            Some("método")
        } else {
            Some("ajuda")
        }
    }
}

/// O que o corpo de uma função faz.
///
/// Não é análise de fluxo: é o que dá para saber olhando chamada por chamada, linha a linha,
/// sem comentário nem texto entre aspas contar como código. Serve para o autor buscar
/// "qual função lê a fonte pedido" sem ter que abrir o `handlers.rs`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prosa {
    /// `app.fonte("pedido")`, `app.fonte_mut("pedido")`.
    pub fontes: Vec<String>,
    /// Campos lidos: `fonte.texto("cliente")`, `app.text("nome")`, `app.value(…)`, `app.checked(…)`.
    pub le: Vec<String>,
    /// Campos escritos: `app.set_text("nome", …)`, `app.set_value(…)`, `app.set_checked(…)`.
    pub escreve: Vec<String>,
    /// Destinos: `app.goto("Pedido")`, `app.push("Pedido")`, e `app.back()` como `voltar`.
    pub vai: Vec<String>,
    /// `app.message(…)`.
    pub mensagem: bool,
    /// Irmãs chamadas no corpo: `ir_embora(app)` ou `crate::handlers::ir_embora(app)`.
    pub chama: Vec<String>,
}

impl Prosa {
    fn guarda(lista: &mut Vec<String>, valor: &str) {
        if !valor.is_empty() && !lista.iter().any(|v| v == valor) {
            lista.push(valor.to_string());
        }
    }

    /// Alguma coisa acontece aqui além da mensagem de origem?
    pub fn faz_algo(&self) -> bool {
        !self.fontes.is_empty()
            || !self.le.is_empty()
            || !self.escreve.is_empty()
            || !self.vai.is_empty()
            || !self.chama.is_empty()
    }

    /// As fichas que a janela mostra: nas mesmas palavras do `Acao::resumo`, para o autor
    /// não ter que aprender outro vocabulário entre o desenho e o código.
    pub fn rotulos(&self) -> Vec<String> {
        let mut out = Vec::new();
        for fonte in &self.fontes {
            out.push(format!("lê a fonte «{fonte}»"));
        }
        for campo in &self.le {
            out.push(format!("lê «{campo}»"));
        }
        for campo in &self.escreve {
            out.push(format!("escreve em «{campo}»"));
        }
        for destino in &self.vai {
            out.push(if destino == "voltar" {
                "vai para voltar".to_string()
            } else {
                format!("vai para «{destino}»")
            });
        }
        for outra in &self.chama {
            out.push(format!("chama «{outra}»"));
        }
        if self.mensagem {
            out.push("mostra mensagem".to_string());
        }
        out
    }
}

/// Uma linha do `handlers.rs` onde a palavra procurada aparece dentro de um corpo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Achado {
    pub funcao: String,
    pub linha: usize,
    /// A linha do arquivo, tal qual escrita, aparada nos espaços.
    pub trecho: String,
}

/// Lê o `handlers.rs` de verdade: nome, linhas do corpo, se ainda é placeholder, o que ele faz
/// e se é um handler que o runtime alcança ou código de ajuda do autor.
///
/// Chaves dentro de texto, caractere e comentário não contam — é o que impede um
/// `app.message("{")` de fechar a função antes da hora.
pub fn funcoes_do_arquivo(fonte: &str) -> Vec<Funcao> {
    let linhas: Vec<&str> = fonte.lines().collect();
    let profundidade = profundidades(&linhas);
    let mut brutas: Vec<(String, usize, usize, String, bool, bool)> = Vec::new();
    let mut i = 0;
    while i < linhas.len() {
        let Some((nome, publica)) = nome_da_declaracao(linhas[i]) else {
            i += 1;
            continue;
        };
        let metodo = profundidade[i] > 0;
        let inicio = i;
        let mut profundidade_corpo = 0;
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
            profundidade_corpo += delta;
            i += 1;
            if aberto && profundidade_corpo == 0 {
                break;
            }
        }
        brutas.push((nome, inicio + 1, i, corpo, publica, metodo));
    }
    let nomes: Vec<String> = brutas.iter().map(|(n, _, _, _, _, _)| n.clone()).collect();
    brutas
        .into_iter()
        .map(|(nome, linha, fim, corpo, publica, metodo)| {
            let prosa = prosa_do_corpo(&corpo, &nome, &nomes);
            Funcao {
                stub: corpo_e_placeholder(&corpo, &nome),
                nome,
                linha,
                fim,
                publica,
                metodo,
                prosa,
            }
        })
        .collect()
}

/// A profundidade de chaves antes de cada linha. É o que distingue um `fn` livre no arquivo de
/// um `fn` escrito dentro de `impl App` — indentação sozinha não diz, porque o arquivo gerado é
/// indentado por costume de quem escreve, não por regra.
fn profundidades(linhas: &[&str]) -> Vec<i32> {
    let mut out = Vec::with_capacity(linhas.len());
    let mut fundo = 0i32;
    for linha in linhas {
        out.push(fundo);
        let (delta, _) = saldo_de_chaves(linha);
        fundo = (fundo + delta).max(0);
    }
    out
}

/// Varre o corpo chamando cada linha de `metodo("texto")` que conhece. Chamada sem literal
/// (`app.goto(destino)`) não inventa destino: fica de fora.
fn prosa_do_corpo(corpo: &str, dona: &str, nomes: &[String]) -> Prosa {
    let mut p = Prosa::default();
    for bruta in corpo.lines() {
        let linha = sem_comentario(bruta);
        for metodo in ["fonte", "fonte_mut"] {
            if let Some(alvo) = argumento_texto(&linha, metodo) {
                Prosa::guarda(&mut p.fontes, &alvo);
            }
        }
        for metodo in ["texto", "text", "value", "checked", "selected", "state"] {
            if let Some(alvo) = argumento_texto(&linha, metodo) {
                Prosa::guarda(&mut p.le, &alvo);
            }
        }
        for metodo in ["set_text", "set_value", "set_checked"] {
            if let Some(alvo) = argumento_texto(&linha, metodo) {
                Prosa::guarda(&mut p.escreve, &alvo);
            }
        }
        for metodo in ["goto", "push"] {
            if let Some(alvo) = argumento_texto(&linha, metodo) {
                Prosa::guarda(&mut p.vai, &alvo);
            }
        }
        if linha.contains(".back()") {
            Prosa::guarda(&mut p.vai, "voltar");
        }
        if linha.contains(".message(") {
            p.mensagem = true;
        }
        for irma in chamada_de_irma(&linha, nomes) {
            if irma != dona {
                Prosa::guarda(&mut p.chama, irma);
            }
        }
    }
    p
}

/// A linha sem comentário — de cauda (`//`) e de bloco fechado na mesma linha (`/* … */`) —
/// e só fora de texto: `"http://x"` não é comentário.
fn sem_comentario(linha: &str) -> String {
    let mut out = String::with_capacity(linha.len());
    let mut texto = false;
    let mut escape = false;
    let mut bloco = false;
    let chars: Vec<char> = linha.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if bloco {
            if ch == '*' && chars.get(i + 1) == Some(&'/') {
                bloco = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if texto {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                texto = false;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        match ch {
            '"' => {
                texto = true;
                out.push(ch);
                i += 1;
            }
            '/' if chars.get(i + 1) == Some(&'/') => break,
            '/' if chars.get(i + 1) == Some(&'*') => {
                bloco = true;
                i += 2;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// O literal entre aspas que abre o argumento de `.metodo(`, nesta linha.
fn argumento_texto(linha: &str, metodo: &str) -> Option<String> {
    let chave = format!(".{metodo}(");
    let mut busca = 0;
    while let Some(pos) = linha[busca..].find(&chave) {
        let apos = busca + pos + chave.len();
        let resto = linha[apos..].trim_start();
        if let Some(literal) = literal_aberta(resto) {
            return Some(literal);
        }
        busca = apos;
    }
    None
}

/// Lê `"…"` no começo de `s`, devolvendo o conteúdo sem as aspas e sem os escapes.
fn literal_aberta(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut escape = false;
    let mut chars = s.chars();
    if chars.next()? != '"' {
        return None;
    }
    for ch in chars {
        if escape {
            out.push(ch);
            escape = false;
        } else if ch == '\\' {
            escape = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// `ir_embora(app` e `crate::handlers::ir_embora(app` são as duas formas de chamar irmã.
fn chamada_de_irma<'a>(linha: &'a str, nomes: &[String]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let bytes = linha.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !(bytes[i] as char).is_ascii_alphanumeric() && bytes[i] as char != '_' {
            i += 1;
            continue;
        }
        let inicio = i;
        while i < bytes.len()
            && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] as char == '_')
        {
            i += 1;
        }
        let depois = linha[i..].trim_start();
        if depois.starts_with("(app") && nomes.iter().any(|n| n == &linha[inicio..i]) {
            out.push(&linha[inicio..i]);
        }
    }
    out
}

/// Minúsculas e sem cedilha nem agudo: quem busca `funcao` acha `função`, e quem cola uma
/// palavra do código — sem acento por natureza — acha o texto comentado da mesma forma.
fn normaliza(texto: &str) -> String {
    let de: Vec<char> = "áàâãäéèêëíìîïóòôõöúùûüçñ".chars().collect();
    let para: Vec<char> = "aaaaaeeeeiiiiooooouuuucn".chars().collect();
    let mut out = String::with_capacity(texto.len());
    for ch in texto.to_lowercase().chars() {
        match de.iter().position(|d| *d == ch) {
            Some(i) => out.push(para[i]),
            None => out.push(ch),
        }
    }
    out
}

/// Onde a palavra é dita dentro dos corpos. Linha de declaração, `use` e comentário de cabeçalho
/// ficam de fora: é o corpo que responde "o que esta função faz".
pub fn busca_no_corpo(fonte: &str, alvo: &str) -> Vec<Achado> {
    let alvo = normaliza(alvo.trim());
    if alvo.is_empty() {
        return Vec::new();
    }
    let funcoes = funcoes_do_arquivo(fonte);
    let mut out = Vec::new();
    for (n, linha) in fonte.lines().enumerate() {
        let numero = n + 1;
        let Some(dona) = funcoes
            .iter()
            .find(|f| numero > f.linha && numero <= f.fim && sem_comentario(linha).trim() != "")
        else {
            continue;
        };
        if normaliza(linha).contains(&alvo) {
            out.push(Achado {
                funcao: dona.nome.clone(),
                linha: numero,
                trecho: linha.trim().to_string(),
            });
        }
    }
    out
}

/// O nome declarado na linha e se ele é `pub`. Vale `pub fn`, `pub(crate) fn` e o `fn` pelado
/// que se escreve à mão para uma ajuda — os três moram no mesmo arquivo e o autor espera
/// encontrar qualquer um deles pelo buscador.
fn nome_da_declaracao(linha: &str) -> Option<(String, bool)> {
    let trim = linha.trim_start();
    let (apos, publica) = if let Some(apos) = trim
        .strip_prefix("pub fn ")
        .or_else(|| trim.strip_prefix("pub(crate) fn "))
    {
        (apos, true)
    } else if let Some(apos) = trim.strip_prefix("fn ") {
        (apos, false)
    } else {
        return None;
    };
    let nome = apos.split(['(', '<', ' ']).next()?;
    if nome.is_empty() || !nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some((nome.to_string(), publica))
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

/// Placeholder do IDE: corpo vazio ou só comentários — ou o aviso com o próprio nome que as
/// versões anteriores geravam. Um `app.message("Salvo!")` já é código do autor.
fn corpo_e_placeholder(corpo: &str, nome: &str) -> bool {
    let molde = format!("app.message(\"{nome}\");");
    for linha in corpo.lines() {
        let limpa = linha.trim();
        if limpa.is_empty() || limpa.starts_with("//") || limpa == molde || limpa == "}" {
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
    /// Nomes do arquivo que nenhum evento pode apontar: `fn` privado e método de `impl`.
    pub ajudas: Vec<String>,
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

    /// Quem chama esta função dentro do arquivo — as irmãs que o índice viu no corpo das outras.
    /// É a resposta de "posso mexer nisto?" para uma ajuda, que o desenho nunca chama.
    pub fn quem_chama_no_arquivo(&self, funcao: &str) -> Vec<String> {
        self.funcoes
            .iter()
            .filter(|f| f.nome != funcao && f.prosa.chama.iter().any(|c| c == funcao))
            .map(|f| f.nome.clone())
            .collect()
    }

    /// O que a função faz no corpo — `None` quando o nome não tem corpo nenhum no arquivo.
    pub fn prosa_de(&self, funcao: &str) -> Option<&Prosa> {
        self.funcoes
            .iter()
            .find(|f| f.nome == funcao)
            .map(|f| &f.prosa)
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
        .filter(|f| f.alcanca() && !chamadas.contains(f.nome.as_str()))
        .map(|f| f.nome.clone())
        .collect();
    orfas.sort_unstable();
    orfas.dedup();
    let stubs = funcoes
        .iter()
        .filter(|f| f.alcanca() && f.stub)
        .map(|f| f.nome.clone())
        .collect();
    let mut ajudas: Vec<String> = funcoes
        .iter()
        .filter(|f| !f.alcanca())
        .map(|f| f.nome.clone())
        .collect();
    ajudas.sort_unstable();
    ajudas.dedup();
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
        ajudas,
    }
}

/// O fim do órfão silencioso: todo nome derivado que **já tem corpo escrito** vira vínculo
/// explícito, para renomear ou colar um componente não deixar a função do autor fora do
/// caminho. Devolve `(componente, evento, função)` na ordem da árvore; o IDE aplica como
/// `CallFunction` e a lista vira estável a partir daí.
pub fn congelar_nomes(doc: &DesignDocument, fonte: &str) -> Vec<(ComponentId, String, String)> {
    let mut out = congelar(acoes(doc), fonte);
    let prefixes = prefix_map_with(doc, &mut HashSet::new());
    ligadas_pelo_nome(&doc.root, &prefixes, &funcoes_escritas(fonte), &mut out);
    out
}

/// Os nomes das funções que o autor já escreveu — é o que continua ligado sem vínculo.
pub fn funcoes_escritas(fonte: &str) -> HashSet<String> {
    funcoes_do_arquivo(fonte)
        .into_iter()
        .filter(|f| f.alcanca() && !f.stub)
        .map(|f| f.nome)
        .collect()
}

/// Eventos sem vínculo que a geração liga só porque existe uma função escrita com o nome do
/// componente.
fn ligadas_pelo_nome(
    node: &ComponentNode,
    prefixes: &BTreeMap<u64, String>,
    escritas: &HashSet<String>,
    out: &mut Vec<(ComponentId, String, String)>,
) {
    let prefix = prefixes
        .get(&node.id.0)
        .cloned()
        .unwrap_or_else(|| "widget".into());
    for event in supported_events_for(&type_key(&node.component_type)) {
        if !RUNTIME_EVENTS.contains(event) || vinculo_que_roda(node, event).is_some() {
            continue;
        }
        let nome = handler_name(&prefix, event);
        if escritas.contains(&nome) {
            out.push((node.id, event.to_string(), nome));
        }
    }
    for child in &node.children {
        ligadas_pelo_nome(child, prefixes, escritas, out);
    }
}

/// As mesmas contas de [`congelar_nomes`] para um app multi-tela, com o nome que a geração
/// daquele conjunto usa em cada tela.
pub fn congelar_nomes_do_projeto(
    screens: &[ProjectScreen<'_>],
    fonte: &str,
) -> Vec<(ComponentId, String, String)> {
    let mut out = congelar(acoes_do_projeto(screens), fonte);
    let escritas = funcoes_escritas(fonte);
    for ((_, doc), (_, prefixes)) in screens.iter().zip(project_names(screens)) {
        ligadas_pelo_nome(&doc.root, &prefixes, &escritas, &mut out);
    }
    out
}

/// O nome que a função de um evento ganha no projeto inteiro — duas telas com um botão
/// "Entrar" têm cada uma a sua, como cada form do Delphi.
pub fn nome_no_projeto(
    screens: &[ProjectScreen<'_>],
    tela: &str,
    id: ComponentId,
    evento: &str,
) -> Option<String> {
    let (_, prefixes) = screens
        .iter()
        .zip(project_names(screens))
        .find(|((nome, _), _)| *nome == tela)?
        .1;
    let (_, doc) = screens.iter().find(|(nome, _)| *nome == tela)?;
    let node = doc.root.find(id)?;
    Some(nome_do_evento(node, evento, prefixes.get(&id.0)?).0)
}

fn congelar(acoes: Vec<Acao>, fonte: &str) -> Vec<(ComponentId, String, String)> {
    let funcoes = funcoes_do_arquivo(fonte);
    let escritas: HashSet<&str> = funcoes
        .iter()
        .filter(|f| f.alcanca() && !f.stub)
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

/// O `handlers.rs` com uma função trocada de nome: a declaração e cada chamada que o índice viu
/// no arquivo mudam juntos; o resto do corpo é do autor. Recusa antes de tocar em qualquer coisa.
///
/// Trocar a chamada junto é o que impede o rename de um `fn` privado — que o desenho nunca
/// aponta, mas três corpos chamam — de deixar o projeto sem compilar.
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
    let declaracoes = existentes.iter().filter(|f| f.nome == de).count();
    if declaracoes == 0 {
        return Err(format!("não há função «{de}» no handlers.rs"));
    }
    if declaracoes > 1 {
        return Err(format!(
            "«{de}» está declarado {declaracoes} vezes no arquivo — renomeie uma por uma"
        ));
    }
    if existentes.iter().any(|f| f.nome == alvo) {
        return Err(format!("já existe uma função «{alvo}» no handlers.rs"));
    }
    let saida: Vec<String> = fonte
        .split('\n')
        .map(|linha| troca_token(linha, de, &alvo).0)
        .collect();
    Ok(saida.join("\n"))
}

/// As linhas do arquivo onde o nome é chamado em código de verdade — declaração e texto entre
/// aspas fora. É o número que o IDE mostra quando troca um nome de função ajudante.
pub fn chamadas_no_arquivo(fonte: &str, nome: &str) -> Vec<usize> {
    let declaracao = funcoes_do_arquivo(fonte)
        .into_iter()
        .find(|f| f.nome == nome)
        .map(|f| f.linha);
    let mut out = Vec::new();
    for (i, linha) in fonte.split('\n').enumerate() {
        if troca_token(linha, nome, nome).1 > 0 && declaracao != Some(i + 1) {
            out.push(i + 1);
        }
    }
    out
}

/// Troca o token seguido de `(` numa linha, olhando só o que é código. Devolve a linha nova e
/// quantas vezes trocou — com o nome igual, a mesma conta diz quantas chamadas a linha tem.
fn troca_token(linha: &str, de: &str, para: &str) -> (String, usize) {
    let chars: Vec<char> = linha.chars().collect();
    let mascara = mascara_de_codigo(linha);
    let agulha: Vec<char> = format!("{de}(").chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut trocados = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let comeca_token = i == 0 || {
            let anterior = chars[i - 1];
            !(anterior.is_ascii_alphanumeric() || anterior == '_')
        };
        let bate = comeca_token
            && mascara.len() >= i + agulha.len()
            && mascara[i..i + agulha.len()] == agulha[..];
        if bate {
            out.extend(para.chars());
            out.push('(');
            i += agulha.len();
            trocados += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    (out.into_iter().collect(), trocados)
}

/// A linha com o que não é código virado `\u{1}`: dentro de texto entre aspas, de caractere, ou
/// depois de `//`. Buscar na máscara e cortar na linha original é o que impede um
/// `app.message("salvar(")` de sair renomeado da operação.
fn mascara_de_codigo(linha: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(linha.chars().count());
    let mut texto = false;
    let mut caractere = false;
    let mut escape = false;
    let mut comentario = false;
    let mut anterior = '\0';
    for ch in linha.chars() {
        if comentario {
            out.push('\u{1}');
            continue;
        }
        if texto || caractere {
            let fechar = if texto { '"' } else { '\'' };
            out.push('\u{1}');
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
        if ch == '/' && anterior == '/' {
            if let Some(ultimo) = out.last_mut() {
                *ultimo = '\u{1}';
            }
            out.push('\u{1}');
            comentario = true;
            continue;
        }
        match ch {
            '"' => {
                texto = true;
                out.push(ch);
            }
            '\'' => {
                caractere = true;
                out.push(ch);
            }
            _ => out.push(ch),
        }
        anterior = ch;
    }
    out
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

/// Mesma forma do stub da geração. Como no Delphi, o corpo nasce vazio, com o recuo pronto.
pub fn stub_fn_de(nome: &str) -> String {
    format!("pub fn {nome}(app: &mut App) {{\n    \n}}\n")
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
            vec![("abra", 1, false), ("feche", 6, true)]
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
            "\n/// chamado por: Pedido · Salvar [onClick]\npub fn confirmar(app: &mut App) {\n    \n}\n"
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
        let longo = nomes
            .iter()
            .find(|nome| nome.id == btn_id && nome.evento == "onLongPress")
            .expect("o botão segura, então o toque longo também tem nome antes de alguém vincular");
        assert_eq!(longo.funcao, "salvar_on_long_press");
        assert!(
            longo.mudo,
            "toque longo que ninguém amarrou é o botão que ninguém programou"
        );
        assert!(
            !nomes
                .iter()
                .any(|nome| nome.id == caixa_id && nome.evento == "onLongPress"),
            "campo de texto não tem gesto de pressão longa: {nomes:?}"
        );
    }

    #[test]
    fn prosa_diz_o_que_o_corpo_faz_em_vozes_do_autor() {
        let fonte = "\
pub fn pedir_on_click(app: &mut App) {
    let Some(fonte) = app.fonte_mut(\"pedido\") else { return };
    app.set_text(\"cliente\", fonte.texto(\"nome\"));
    app.goto(\"Confirmar\");
    app.message(\"pedir_on_click\");
}
";
        let f = &funcoes_do_arquivo(fonte)[0];
        assert!(!f.stub, "corpo escrito não é mais placeholder");
        assert_eq!(f.prosa.fontes, vec!["pedido".to_string()]);
        assert_eq!(f.prosa.le, vec!["nome".to_string()]);
        assert_eq!(f.prosa.escreve, vec!["cliente".to_string()]);
        assert_eq!(f.prosa.vai, vec!["Confirmar".to_string()]);
        assert!(f.prosa.mensagem);
        assert!(f.prosa.faz_algo());
        assert_eq!(
            f.prosa.rotulos(),
            vec![
                "lê a fonte «pedido»".to_string(),
                "lê «nome»".to_string(),
                "escreve em «cliente»".to_string(),
                "vai para «Confirmar»".to_string(),
                "mostra mensagem".to_string(),
            ]
        );
    }

    #[test]
    fn stub_so_mostra_mensagem_e_nao_faz_nada() {
        let fonte =
            "pub fn vazio_on_click(app: &mut App) {\n    app.message(\"vazio_on_click\");\n}\n";
        let f = &funcoes_do_arquivo(fonte)[0];
        assert!(f.stub);
        assert!(!f.prosa.faz_algo());
        assert_eq!(f.prosa.rotulos(), vec!["mostra mensagem".to_string()]);
    }

    #[test]
    fn comentario_e_url_na_finge_prosa() {
        let fonte = "\
pub fn falar_on_click(app: &mut App) {
    // app.fonte(\"fantasma\") ficou de fora porque está comentado
    app.message(\"site: http://exemplo.com/função\");
    /* app.goto(\"Rodape\") ainda é comentário de bloco */
}
";
        let f = &funcoes_do_arquivo(fonte)[0];
        assert!(f.prosa.fontes.is_empty(), "{:?}", f.prosa.fontes);
        assert!(f.prosa.vai.is_empty(), "{:?}", f.prosa.vai);
        assert!(f.prosa.mensagem);
    }

    #[test]
    fn chamar_irma_aparece_e_a_propria_fica_de_fora() {
        let fonte = "\
pub fn salvar(app: &mut App) {
    avisar(app);
}

pub fn avisar(app: &mut App) {
    salvar(app);
    avisar(app);
    app.message(\"oi\");
}
";
        let funcoes = funcoes_do_arquivo(fonte);
        assert_eq!(funcoes[0].prosa.chama, vec!["avisar".to_string()]);
        assert_eq!(
            funcoes[1].prosa.chama,
            vec!["salvar".to_string()],
            "a função não se chama a si mesma no resumo: {:?}",
            funcoes[1].prosa.chama
        );
        assert_eq!(funcoes[1].linha, 5);
        assert_eq!(funcoes[1].fim, 9, "o corpo não fechou na linha certa");
    }

    #[test]
    fn busca_no_corpo_da_a_linha_e_o_trecho_do_arquivo() {
        let fonte = "\
pub fn pedidos_on_change(app: &mut App) {
    let aviso = match app.fonte(\"pedido\") {
        Some(fonte) => fonte.texto(\"cliente\"),
        None => return,
    };
    app.message(&aviso);
}
";
        let achados = busca_no_corpo(fonte, "cliente");
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].funcao, "pedidos_on_change");
        assert_eq!(achados[0].linha, 3);
        assert_eq!(
            achados[0].trecho,
            "Some(fonte) => fonte.texto(\"cliente\"),"
        );
    }

    #[test]
    fn busca_no_corpo_nao_ped_acento_e_nao_le_fora_do_corpo() {
        let fonte = "\
pub fn confirmar_on_click(app: &mut App) {
    app.message(\"Confirmação do pedido\");
}
";
        assert_eq!(busca_no_corpo(fonte, "confirmacao").len(), 1);
        assert_eq!(busca_no_corpo(fonte, "CONFIRMAÇÃO").len(), 1);
        assert_eq!(
            busca_no_corpo(fonte, "pub").len(),
            0,
            "linha de declaração não é corpo"
        );
        assert!(busca_no_corpo(fonte, "   ").is_empty());
    }

    #[test]
    fn prosa_no_handlers_rs_de_verdade_da_loja() {
        // Cópia versionada: o app gerado em examples/loja/loja_app é ignorado pelo git,
        // e os dois corpos escritos à mão só existiriam na máquina de quem os escreveu.
        let fonte = include_str!("../tests/fixtures/loja_handlers.rs");
        let funcoes = funcoes_do_arquivo(fonte);
        assert_eq!(funcoes.len(), 29, "uma função por pub fn do arquivo");
        assert_eq!(
            funcoes.iter().filter(|f| !f.stub).count(),
            2,
            "só pedidos_on_change e fornecedor_on_change têm corpo escrito na loja"
        );
        let achados = busca_no_corpo(fonte, "cliente");
        assert_eq!(
            achados
                .iter()
                .map(|a| (a.funcao.as_str(), a.linha))
                .collect::<Vec<_>>(),
            vec![("pedidos_on_change", 99)],
            "{achados:?}"
        );
        let f = funcoes
            .iter()
            .find(|f| f.nome == "fornecedor_on_change")
            .unwrap();
        assert_eq!(f.prosa.fontes, vec!["fornecedores".to_string()]);
        assert_eq!(f.prosa.le, vec!["nome".to_string(), "prazo".to_string()]);
        assert!(f.prosa.mensagem);
        assert_eq!(
            f.prosa.rotulos()[0],
            "lê a fonte «fornecedores»".to_string(),
            "{:?}",
            f.prosa.rotulos()
        );
        assert_eq!(f.linha, 110);
        assert_eq!(f.fim, 120);
    }

    #[test]
    fn indice_empresta_a_prosa_de_cada_funcao() {
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        botao.events.push(EventBinding::new(
            botao.id,
            "onClick",
            EventHandler::CallFunction("confirmar".into()),
        ));
        let doc = documento(vec![botao]);
        let fonte = "pub fn confirmar(app: &mut App) {\n    app.back();\n}\n";
        let idx = indice(&doc, fonte);
        let prosa = idx.prosa_de("confirmar").expect("a função está no arquivo");
        assert_eq!(prosa.vai, vec!["voltar".to_string()]);
        assert_eq!(prosa.rotulos(), vec!["vai para voltar".to_string()]);
        assert!(idx.prosa_de("inexistente").is_none());
    }

    /// O arquivo não é só o que o IDE escreve: `fn` privado e método de `impl` também estão
    /// lá, e é neles que a palavra procurada mora quando o autor ajuda a si mesmo.
    #[test]
    fn o_indice_ve_a_ajuda_privada_e_o_metodo_de_impl() {
        let fonte = "use aether_runtime::prelude::*;\n\npub fn salvar(app: &mut App) {\n    confirma(app);\n}\n\nfn confirma(app: &mut App) {\n    app.goto(\"Pedido\");\n}\n\nimpl App {\n    fn reinicia(&mut self) {}\n}\n";
        let funcoes = funcoes_do_arquivo(fonte);
        assert_eq!(
            funcoes
                .iter()
                .map(|f| (f.nome.as_str(), f.alcanca(), f.papel()))
                .collect::<Vec<_>>(),
            vec![
                ("salvar", true, None),
                ("confirma", false, Some("ajuda")),
                ("reinicia", false, Some("método")),
            ],
            "{funcoes:?}"
        );
        assert_eq!(funcoes[0].prosa.chama, vec!["confirma".to_string()]);
        assert_eq!(
            funcoes[1].linha, 7,
            "a ajuda tem linha no arquivo como qualquer função"
        );
        let achados = busca_no_corpo(fonte, "goto");
        assert_eq!(
            achados.iter().map(|a| a.linha).collect::<Vec<_>>(),
            vec![8],
            "a busca acha o corpo da ajuda, não só o do handler"
        );
    }

    #[test]
    fn ajuda_nao_fica_orfa_nem_conta_como_stub() {
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        botao.events.push(EventBinding::new(
            botao.id,
            "onClick",
            EventHandler::CallFunction("salvar".into()),
        ));
        let doc = documento(vec![botao]);
        let fonte = "pub fn salvar(app: &mut App) {\n    ajuda(app);\n}\n\nfn ajuda(app: &mut App) {\n    app.message(\"ajuda\");\n}\n";
        let idx = indice(&doc, fonte);
        assert!(idx.orfas.is_empty(), "{:?}", idx.orfas);
        assert!(idx.stubs.is_empty(), "{:?}", idx.stubs);
        assert_eq!(idx.ajudas, vec!["ajuda".to_string()]);
        assert_eq!(
            idx.quem_chama_no_arquivo("ajuda"),
            vec!["salvar".to_string()]
        );
        assert_eq!(idx.linha_de("ajuda"), Some(5));
    }

    /// Renomear uma ajuda que três corpos chamam sem repontar as chamadas é quebrar o build do
    /// autor pela janela de índice. E o `prepara(app)` citado em texto ou em comentário não é
    /// chamada de nada.
    #[test]
    fn renomear_troca_a_declaracao_e_as_chamadas_do_arquivo() {
        let fonte = "pub fn salvar(app: &mut App) {\n    prepara(app);\n    app.message(\"use prepara(app) antes\");\n    prepara_tudo(app);\n}\n\n// prepara(app) era o nome antigo\nfn prepara(app: &mut App) {\n    limpa(app);\n    crate::handlers::prepara(app);\n}\n";
        let novo = renomear_no_arquivo(fonte, "prepara", "prepara_tela").unwrap();
        assert_eq!(novo.matches("fn prepara_tela(").count(), 1);
        assert!(
            novo.contains("app.message(\"use prepara(app) antes\");"),
            "{novo}"
        );
        assert!(novo.contains("// prepara(app) era o nome antigo"), "{novo}");
        assert!(novo.contains("    prepara_tudo(app);"), "{novo}");
        assert!(novo.contains("crate::handlers::prepara_tela(app);"));
        assert!(novo.contains("    prepara_tela(app);"), "{novo}");
        assert!(novo.contains("crate::handlers::prepara_tela(app);"));
        assert_eq!(chamadas_no_arquivo(fonte, "prepara"), vec![2, 10]);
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
            11,
            "um nome por evento vivível — a raiz tem o clique e os dois de deslizar; cada botão, \
             os dois toques e os dois de deslizar: {nomes:?}"
        );
        for nome in ["salvar_on_long_press", "cancelar_on_long_press"] {
            assert!(
                nomes.iter().any(|n| n.funcao == nome),
                "o toque longo ficou sem nome: {nomes:?}"
            );
            // Sem atribuição o gesto não é ligado; com a função já escrita, é.
            let chamada = format!("crate::handlers::{nome}");
            assert!(!ui.contains(&chamada), "{ui}");
            let escritas = std::iter::once(nome.to_string()).collect();
            let com = crate::generator::ui_source_com(&doc, &escritas);
            assert!(com.contains(&chamada), "{com}");
        }
    }

    #[test]
    fn so_o_corpo_do_autor_conta_como_funcao_escrita() {
        let fonte = "pub fn vazia(app: &mut App) {\n    \n}\n\npub fn antiga(app: &mut App) {\n    app.message(\"antiga\");\n}\n\npub fn aviso(app: &mut App) {\n    app.message(\"Salvo!\");\n}\n\nfn ajuda(app: &mut App) {\n    app.grava();\n}\n";
        let escritas = funcoes_escritas(fonte);
        assert_eq!(escritas.len(), 1, "{escritas:?}");
        assert!(escritas.contains("aviso"));
    }

    #[test]
    fn congelar_tambem_fixa_a_funcao_escrita_sem_vinculo() {
        let btn = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        let id = btn.id;
        let fonte = "pub fn salvar_on_click(app: &mut App) {\n    app.grava();\n}\n";
        assert_eq!(
            congelar_nomes(&documento(vec![btn]), fonte),
            vec![(id, "onClick".to_string(), "salvar_on_click".to_string())]
        );
    }
}
