//! Auditoria do app antes de gerar: lista o que cada ação faz e para onde vai, e
//! aponta o que está quebrado — tela fora do projeto, fonte que não existe,
//! ligação morta, evento que o componente nunca dispara e letra que não se lê.
//!
//! É a leitura estática do desenho. A mesma pergunta sobre cor e navegação, respondida
//! no código que roda de verdade, fica em `aether_runtime::probe`.

use std::collections::HashMap;

use crate::{
    AppProject, Color, ComponentId, ComponentNode, ComponentType, DesignDocument, EventHandler,
    NavMode, RUNTIME_EVENTS, StyleResolver, aceita_ligacao, data_binds, focavel_por_tab, nav_flows,
    nomes_acessiveis, supported_events_for, tem_fala_propriia,
};

/// Peso do achado: `Bloqueiro` impede gerar e navegar, `Aviso` informa sem impedir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravidade {
    Bloqueiro,
    Aviso,
}

impl Gravidade {
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Bloqueiro => "bloqueia",
            Self::Aviso => "aviso",
        }
    }
}

/// Um problema encontrado, com a tela e o componente onde mora.
#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    pub gravidade: Gravidade,
    /// Identificador estável, para quem quer filtrar sem casar texto.
    pub codigo: &'static str,
    pub tela: String,
    pub componente: String,
    pub descricao: String,
}

/// Uma ação declarada no desenho: a função, o cursor da fonte e o destino.
#[derive(Debug, Clone, PartialEq)]
pub struct AcaoDeTela {
    pub tela: String,
    pub componente: String,
    pub evento: String,
    pub funcao: String,
    pub cursor: Option<String>,
    pub destino: Option<String>,
}

impl AcaoDeTela {
    /// Uma linha legível: `Pedido · Salvar [onClick] → confirmar · pedido: postar · Cardapio (trocar)`.
    pub fn linha(&self) -> String {
        let mut out = format!(
            "{} · {} [{}] → {}",
            self.tela, self.componente, self.evento, self.funcao
        );
        if let Some(cursor) = &self.cursor {
            out.push_str(&format!(" · fonte {cursor}"));
        }
        if let Some(destino) = &self.destino {
            out.push_str(&format!(" · vai para {destino}"));
        }
        out
    }
}

/// O resultado de auditar uma tela ou o projeto inteiro.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Relatorio {
    pub acoes: Vec<AcaoDeTela>,
    pub achados: Vec<Achado>,
}

impl Relatorio {
    pub fn vazio() -> Self {
        Self::default()
    }

    pub fn bloqueios(&self) -> Vec<&Achado> {
        self.achados
            .iter()
            .filter(|a| a.gravidade == Gravidade::Bloqueiro)
            .collect()
    }

    pub fn avisos(&self) -> Vec<&Achado> {
        self.achados
            .iter()
            .filter(|a| a.gravidade == Gravidade::Aviso)
            .collect()
    }

    pub fn esta_limpo(&self) -> bool {
        self.achados.is_empty()
    }

    pub fn pode_gerar(&self) -> bool {
        self.bloqueios().is_empty()
    }

    /// Emenda o resultado de outra passada no deste — é como o validador
    /// acrescenta o que só se vê rodando o app.
    pub fn juntar(&mut self, outro: Relatorio) {
        self.acoes.extend(outro.acoes);
        self.achados.extend(outro.achados);
    }

    /// O texto pronto para o console e para o painel do IDE.
    pub fn texto(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("Ações declaradas: {}\n", self.acoes.len()));
        if self.acoes.is_empty() {
            out.push_str("  (nenhuma ação — os botões não fazem nada ainda)\n");
        }
        for acao in &self.acoes {
            out.push_str(&format!("  {}\n", acao.linha()));
        }
        out.push_str(&format!(
            "Achados: {} ({} bloqueiam, {} avisam)\n",
            self.achados.len(),
            self.bloqueios().len(),
            self.avisos().len()
        ));
        for achado in &self.achados {
            out.push_str(&format!(
                "  [{}] {} · {} · {}: {}\n",
                achado.gravidade.rotulo(),
                achado.tela,
                achado.componente,
                achado.codigo,
                achado.descricao
            ));
        }
        if self.pode_gerar() {
            out.push_str("Nada bloqueia: dá para gerar e navegar.\n");
        } else {
            out.push_str("Corrija os bloqueios antes de gerar o app.\n");
        }
        out
    }
}

/// Nome legível do componente, quando o autor não deu nome.
fn rotulo_do_componente(node: &ComponentNode) -> String {
    match node.name.as_deref().filter(|n| !n.trim().is_empty()) {
        Some(nome) => nome.to_string(),
        None => format!("(sem nome #{})", node.id.0),
    }
}

fn chave_do_tipo(tipo: &ComponentType) -> String {
    match tipo {
        ComponentType::Custom(nome) => nome.clone(),
        outra => format!("{outra:?}"),
    }
}

/// Componente que mostra letra — os outros só pintam forma.
fn mostra_letra(tipo: &ComponentType) -> bool {
    matches!(
        tipo,
        ComponentType::Text
            | ComponentType::Button
            | ComponentType::TextInput
            | ComponentType::Memo
            | ComponentType::CheckBox
            | ComponentType::RadioButton
            | ComponentType::ComboBox
            | ComponentType::ListView
            | ComponentType::GroupBox
    )
}

/// `Text` não pinta fundo: a letra dele vai sobre o que o pai pintou.
fn pinta_fundo(tipo: &ComponentType) -> bool {
    !matches!(tipo, ComponentType::Text)
}

/// Canais lineares do sRGB, como a fórmula WCAG pede.
fn canal_linear(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.03928 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn luminancia(cor: [f32; 4]) -> f32 {
    0.2126 * canal_linear(cor[0]) + 0.7152 * canal_linear(cor[1]) + 0.0722 * canal_linear(cor[2])
}

/// Razão de contraste WCAG 2.1: 1 é invisível, 21 é preto no branco.
pub fn contraste(tinta: [f32; 4], fundo: [f32; 4]) -> f32 {
    let a = luminancia(tinta);
    let b = luminancia(fundo);
    let (maior, menor) = if a >= b { (a, b) } else { (b, a) };
    (maior + 0.05) / (menor + 0.05)
}

fn canais(cor: Color, opacity: f32) -> [f32; 4] {
    [
        cor.r.clamp(0.0, 1.0),
        cor.g.clamp(0.0, 1.0),
        cor.b.clamp(0.0, 1.0),
        cor.a.clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0),
    ]
}

/// `over` por cima de `base`, como a cena faz com os quads.
fn sobre(base: [f32; 4], over: [f32; 4]) -> [f32; 4] {
    let alpha = over[3];
    if alpha <= 0.0 {
        return base;
    }
    let mut out = base;
    for canal in 0..3 {
        out[canal] = over[canal] * alpha + base[canal] * (1.0 - alpha);
    }
    out[3] = (base[3] + alpha).clamp(0.0, 1.0);
    out
}

/// Contraste mínimo: letra grande (≥24px) tem folga, o resto precisa de 4.5.
/// É público porque a passada que roda o app mede a mesma coisa na tela pintada.
pub fn minimo_legivel(tamanho: f32) -> f32 {
    if tamanho >= 24.0 { 3.0 } else { 4.5 }
}

/// Audita um documento solto — é o que o IDE pode mostrar enquanto edita a tela.
pub fn auditar(doc: &DesignDocument) -> Relatorio {
    auditar_com_projeto(doc, None)
}

/// Audita a tela sabendo o projeto: quais telas existem e quais fontes foram declaradas.
pub fn auditar_com_projeto(doc: &DesignDocument, projeto: Option<&AppProject>) -> Relatorio {
    let mut rel = Relatorio::default();
    let resolver = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
    let papel = papel_inicial(&resolver);
    let falas = nomes_acessiveis(&doc.root);
    varrer(doc, &doc.root, &resolver, projeto, papel, &falas, &mut rel);

    // Os destinos e as ligações passam pelos mesmos juízos que o manifesto usa.
    let fluxos = nav_flows(doc);
    let ligacoes = data_binds(doc);
    if let Some(projeto) = projeto {
        for fluxo in projeto.dangling_navs(&fluxos) {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "tela-fora-do-projeto",
                tela: doc.name.clone(),
                componente: fluxo.component.clone(),
                descricao: format!(
                    "a ação [{}] leva para \"{}\", que não é uma tela do projeto",
                    fluxo.event, fluxo.target.screen
                ),
            });
        }
        for ligacao in projeto.dangling_binds(&ligacoes) {
            let existe = projeto.fonte(&ligacao.bind.fonte).is_some();
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: if existe {
                    "coluna-inexistente"
                } else {
                    "fonte-inexistente"
                },
                tela: doc.name.clone(),
                componente: ligacao.component.clone(),
                descricao: if existe {
                    format!(
                        "ligado à fonte \"{}\", que não tem a coluna \"{}\"",
                        ligacao.bind.fonte, ligacao.bind.campo
                    )
                } else {
                    format!(
                        "ligado à fonte \"{}\", que não está no projeto",
                        ligacao.bind.fonte
                    )
                },
            });
        }
    } else {
        for fluxo in &fluxos {
            if fluxo.target.mode != NavMode::Back && !fluxo.target.screen.is_empty() {
                rel.achados.push(Achado {
                    gravidade: Gravidade::Bloqueiro,
                    codigo: "navegacao-sem-projeto",
                    tela: doc.name.clone(),
                    componente: fluxo.component.clone(),
                    descricao: format!(
                        "a ação [{}] pede a tela \"{}\": um arquivo .aether só tem esta tela — \
                         junte as telas num .aetherproj para navegar",
                        fluxo.event, fluxo.target.screen
                    ),
                });
            }
        }
        for ligacao in &ligacoes {
            rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "ligacao-sem-projeto",
                tela: doc.name.clone(),
                componente: ligacao.component.clone(),
                descricao: format!(
                    "ligado a \"{}\".\"{}\": sem .aetherproj não há fonte aberta para preencher",
                    ligacao.bind.fonte, ligacao.bind.campo
                ),
            });
        }
    }
    rel
}

/// O fundo que a janela começa com: o papel do tema, não o de um componente.
fn papel_inicial(resolver: &StyleResolver) -> [f32; 4] {
    let raiz = resolver.default_style(&ComponentType::Container);
    canais(raiz.background, raiz.opacity)
}

fn varrer(
    doc: &DesignDocument,
    node: &ComponentNode,
    resolver: &StyleResolver,
    projeto: Option<&AppProject>,
    fundo_do_pai: [f32; 4],
    falas: &HashMap<ComponentId, String>,
    rel: &mut Relatorio,
) {
    let nome = rotulo_do_componente(node);
    let resolution = resolver.resolve_node(node);
    let estilo = &resolution.state.base;
    for token in &resolution.unknown {
        rel.achados.push(Achado {
            gravidade: Gravidade::Aviso,
            codigo: "classe-inconhecida",
            tela: doc.name.clone(),
            componente: nome.clone(),
            descricao: format!(
                "\"{token}\" não é classe nem nome de estilo: nada mudou na aparência do componente"
            ),
        });
    }

    let fundo = if pinta_fundo(&node.component_type) {
        sobre(fundo_do_pai, canais(estilo.background, estilo.opacity))
    } else {
        fundo_do_pai
    };
    if mostra_letra(&node.component_type) {
        let tinta = canais(estilo.foreground, estilo.opacity);
        let razao = contraste(tinta, fundo);
        let minimo = minimo_legivel(estilo.font_size);
        if razao < 1.5 {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "letra-invisivel",
                tela: doc.name.clone(),
                componente: nome.clone(),
                descricao: format!(
                    "a letra sai com contraste {razao:.2}:1 sobre o fundo pintado — ninguém lê isso"
                ),
            });
        } else if razao < minimo {
            rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "contraste-baixo",
                tela: doc.name.clone(),
                componente: nome.clone(),
                descricao: format!(
                    "a letra sai com contraste {razao:.2}:1 sobre o fundo pintado; \
                     o mínimo legível é {minimo:.1}:1"
                ),
            });
        }
    }

    if let Some(ligacao) = &node.data_bind
        && !aceita_ligacao(&node.component_type)
    {
        rel.achados.push(Achado {
            gravidade: Gravidade::Bloqueiro,
            codigo: "ligacao-no-componente-errado",
            tela: doc.name.clone(),
            componente: nome.clone(),
            descricao: format!(
                "{} não mostra campo de fonte: a ligação \"{}\".\"{}\" ficaria muda",
                chave_do_tipo(&node.component_type),
                ligacao.fonte,
                ligacao.campo
            ),
        });
    }

    auditar_eventos(doc, node, &nome, projeto, rel);

    // Um controle que o Tab visita precisa de um nome que não seja o do código. A precedência é
    // a de `acessibilidade`: se o que sobra é o nome interno, quem não vê a tela ouve "Cliente_campo".
    if node.visible
        && focavel_por_tab(&node.component_type)
        && !tem_fala_propriia(&node.component_type)
        && node.accessible_name.is_none()
        && falas.get(&node.id).map(String::as_str) == node.name.as_deref()
    {
        let interno = node.name.as_deref().unwrap_or("");
        rel.achados.push(Achado {
            gravidade: Gravidade::Aviso,
            codigo: "sem-nome-para-o-leitor",
            tela: doc.name.clone(),
            componente: nome.clone(),
            descricao: format!(
                "o leitor de tela fala \"{interno}\", o nome interno do componente: escreva um Nome \
                 para o leitor, ou um texto que venha antes dele na ordem do Tab"
            ),
        });
    }

    // O histórico não deixa arrastar o par errado, mas um `.aether` escrito à mão chega aqui — e
    // o que chega é conteúdo invisível: a tira não tem onde mostrá-lo.
    for child in &node.children {
        let controle = node.component_type.is_page_control();
        let aba = child.component_type.is_tab_page();
        if controle == aba {
            continue;
        }
        let (codigo, descricao) = if controle {
            (
                "pagina-de-abas-com-peca-solta",
                format!(
                    "{} (um {}) está dentro da página de abas {}: a tira só aceita Abas, e o que \
                     está aqui nunca apareceria na tela",
                    rotulo_do_componente(child),
                    chave_do_tipo(&child.component_type),
                    rotulo_do_componente(node)
                ),
            )
        } else {
            (
                "aba-fora-da-pagina-de-abas",
                format!(
                    "{} é uma Aba dentro de {}: sem um controle de abas acima, não há tira para \
                     virá-la e o conteúdo dela fica invisível",
                    rotulo_do_componente(child),
                    chave_do_tipo(&node.component_type)
                ),
            )
        };
        rel.achados.push(Achado {
            gravidade: Gravidade::Bloqueiro,
            codigo,
            tela: doc.name.clone(),
            // Quem salta do aviso tem de cair na peça errada, não no pai dela: a tira mostra o
            // problema no filho que não deveria estar ali.
            componente: rotulo_do_componente(child),
            descricao,
        });
    }

    for (numero, nomes) in crate::tab_orders_duplicados(node) {
        rel.achados.push(Achado {
            gravidade: Gravidade::Aviso,
            codigo: "tab-order-duplicado",
            tela: doc.name.clone(),
            componente: nome.clone(),
            descricao: format!(
                "{} têm TabOrder {numero} nesta caixa: o Tab passa por eles na ordem em que \
                 foram desenhados, então escreva números diferentes se a ordem importa",
                nomes.join(", ")
            ),
        });
    }

    for child in &node.children {
        varrer(doc, child, resolver, projeto, fundo, falas, rel);
    }
}

fn handler_nome(handler: &EventHandler) -> String {
    match handler {
        EventHandler::CallFunction(nome) => nome.clone(),
        EventHandler::RustCode(codigo) => {
            let uma_linha: String = codigo.trim().chars().take(40).collect();
            format!("código solto: {uma_linha}")
        }
        EventHandler::SetProperty(alvo, campo, valor) => {
            format!("#{alvo:?}.{campo} = {}", valor_resumida(valor))
        }
    }
}

fn valor_resumida(valor: &crate::PropertyValue) -> String {
    use crate::PropertyValue as P;
    match valor {
        P::String(s) => format!("\"{s}\""),
        P::Number(n) => format!("{n}"),
        P::Boolean(b) => format!("{b}"),
        outra => format!("{outra:?}"),
    }
}

fn auditar_eventos(
    doc: &DesignDocument,
    node: &ComponentNode,
    nome: &str,
    projeto: Option<&AppProject>,
    rel: &mut Relatorio,
) {
    let tipo = chave_do_tipo(&node.component_type);
    let suportados = supported_events_for(&tipo);
    for binding in &node.events {
        let funcao = handler_nome(&binding.handler);
        if let EventHandler::CallFunction(chamada) = &binding.handler
            && chamada.trim().is_empty()
        {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "acao-sem-funcao",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "o evento [{}] não aponta função nenhuma e não tem destino nem cursor",
                    binding.event_name
                ),
            });
        }
        if let EventHandler::SetProperty(alvo, _, _) = &binding.handler
            && doc.root.find(*alvo).is_none()
        {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "propriedade-para-componente-morto",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "o evento [{}] escreve no componente #{}, que não está mais nesta tela",
                    binding.event_name, alvo.0
                ),
            });
        }
        // As duas variantes que o gerador não conecta: o desenho promete um comportamento e
        // o app não faz nada — dizer isso vale mais do que calar e deixar o autor descobrir.
        match &binding.handler {
            EventHandler::RustCode(codigo) => rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "acao-codigo-solto",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "o evento [{}] guarda código escrito, mas a geração só liga nome de função: \
                     «{}» não roda — crie a função e aponte o vínculo para ela",
                    binding.event_name,
                    codigo.trim().chars().take(40).collect::<String>()
                ),
            }),
            EventHandler::SetProperty(alvo, campo, _) if doc.root.find(*alvo).is_some() => {
                rel.achados.push(Achado {
                    gravidade: Gravidade::Aviso,
                    codigo: "acao-propriedade-fora-do-runtime",
                    tela: doc.name.clone(),
                    componente: nome.to_string(),
                    descricao: format!(
                        "o evento [{}] escreve em «{campo}» de outro componente, mas o runtime \
                         não aplica escrita de propriedade: nada acontece — faça isso na função",
                        binding.event_name
                    ),
                })
            }
            _ => {}
        }
        if !suportados.contains(&binding.event_name.as_str()) {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "evento-nao-suportado",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "{} não dispara [{}]: o gerado fica sem ligação (eventos deste tipo: {})",
                    tipo,
                    binding.event_name,
                    if suportados.is_empty() {
                        "nenhum".to_string()
                    } else {
                        suportados.join(", ")
                    }
                ),
            });
        } else if ![
            crate::EVENT_ON_SCROLL,
            crate::EVENT_ON_SWIPE_LEFT,
            crate::EVENT_ON_SWIPE_RIGHT,
        ]
        .contains(&binding.event_name.as_str())
            && !crate::is_interactive(&node.component_type)
            && !muda_pelo_aparelho(&node.component_type, &binding.event_name)
        {
            rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "componente-nao-reage",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "{tipo} não reage a interação: o [{}] nunca seria disparado na janela",
                    binding.event_name
                ),
            });
        } else if !RUNTIME_EVENTS.contains(&binding.event_name.as_str()) {
            rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "evento-fora-do-runtime",
                tela: doc.name.clone(),
                componente: nome.to_string(),
                descricao: format!(
                    "[{}] ainda não é disparado pelo runtime desktop — a função nasce, mas não roda",
                    binding.event_name
                ),
            });
        }
        let destino = binding.nav.as_ref().map(|nav| nav.rotulo());
        let cursor = binding
            .cursor
            .as_ref()
            .map(|acao| format!("{}: {}", acao.fonte, acao.op.rotulo()));
        if let Some(acao) = &binding.cursor {
            match projeto {
                Some(projeto) if projeto.fonte(&acao.fonte).is_none() => rel.achados.push(Achado {
                    gravidade: Gravidade::Bloqueiro,
                    codigo: "fonte-inexistente",
                    tela: doc.name.clone(),
                    componente: nome.to_string(),
                    descricao: format!(
                        "a ação [{}] move o cursor da fonte \"{}\", que não está no projeto",
                        binding.event_name, acao.fonte
                    ),
                }),
                None => rel.achados.push(Achado {
                    gravidade: Gravidade::Aviso,
                    codigo: "cursor-sem-projeto",
                    tela: doc.name.clone(),
                    componente: nome.to_string(),
                    descricao: format!(
                        "a ação [{}] move o cursor da fonte \"{}\": sem .aetherproj não há fonte \
                         aberta para o app preencher",
                        binding.event_name, acao.fonte
                    ),
                }),
                _ => {}
            }
        }
        rel.acoes.push(AcaoDeTela {
            tela: doc.name.clone(),
            componente: nome.to_string(),
            evento: binding.event_name.clone(),
            funcao: if funcao.trim().is_empty() {
                "(vazia)".to_string()
            } else {
                funcao
            },
            cursor,
            destino,
        });
    }
}

/// Todo evento do documento com o nome legível do componente dono.
fn eventos_do_documento(doc: &DesignDocument) -> Vec<(String, crate::EventBinding)> {
    fn walk(node: &ComponentNode, out: &mut Vec<(String, crate::EventBinding)>) {
        for binding in &node.events {
            out.push((rotulo_do_componente(node), binding.clone()));
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.root, &mut out);
    out
}

/// Audita o projeto todo: cada tela sabendo das outras e das fontes, mais o
/// caminho — o que se alcança da tela inicial e onde "voltar" não tem para onde.
pub fn auditar_projeto(projeto: &AppProject, docs: &[(String, DesignDocument)]) -> Relatorio {
    let mut rel = Relatorio::default();
    for (_, doc) in docs {
        rel.juntar(auditar_com_projeto(doc, Some(projeto)));
    }

    // A origem da fonte é código que roda: conector torto não gera app, então
    // bloqueia aqui também — a mesma mensagem que o `cargo` daria depois.
    for fonte in &projeto.sources {
        match fonte.conector() {
            Err(erro) => rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "conector-com-erro",
                tela: projeto.start.clone(),
                componente: fonte.nome.clone(),
                descricao: format!("a fonte \"{}\" tem origem quebrada: {erro}", fonte.nome),
            }),
            // Uma variável ausente não quebra o desenho nem a geração: o app abre com
            // as linhas do manifesto. Vale um aviso, porque a busca vai falhar calada.
            Ok(Some(plano)) => {
                let faltando = plano
                    .variaveis()
                    .into_iter()
                    .filter(|nome| std::env::var_os(nome).is_none())
                    .collect::<Vec<_>>();
                if !faltando.is_empty() {
                    rel.achados.push(Achado {
                        gravidade: Gravidade::Aviso,
                        codigo: "conector-sem-variavel",
                        tela: projeto.start.clone(),
                        componente: fonte.nome.clone(),
                        descricao: format!(
                            "a fonte \"{}\" pede {} — sem a variável o app fica com as linhas salvas no projeto",
                            fonte.nome,
                            faltando
                                .iter()
                                .map(|v| format!("%{v}%"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    });
                }
            }
            Ok(None) => {}
        }
        // A operação de escrita é a outra metade do conector: endereço e verbo que alguém
        // aperta. Torta, o botão não faz nada em silêncio — então bloqueia aqui.
        match fonte.operacao() {
            Err(erro) => rel.achados.push(Achado {
                gravidade: Gravidade::Bloqueiro,
                codigo: "operacao-com-erro",
                tela: projeto.start.clone(),
                componente: fonte.nome.clone(),
                descricao: format!(
                    "a fonte \"{}\" tem operação de escrita quebrada: {erro}",
                    fonte.nome
                ),
            }),
            Ok(Some(operacao)) => {
                if !matches!(
                    fonte.conector().ok().flatten(),
                    Some(crate::Conector::Http { .. })
                ) {
                    rel.achados.push(Achado {
                        gravidade: Gravidade::Bloqueiro,
                        codigo: "operacao-sem-conector",
                        tela: projeto.start.clone(),
                        componente: fonte.nome.clone(),
                        descricao: format!(
                            "a fonte \"{}\" declara {} mas a origem dela não é REST — \
                             escrita de volta só faz sentido em endereço com verbo",
                            fonte.nome,
                            operacao.escrever()
                        ),
                    });
                }
                for marcador in operacao.marcadores() {
                    if fonte.field_index(&marcador).is_none() {
                        let colunas = fonte
                            .campos
                            .iter()
                            .map(|c| c.nome.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        rel.achados.push(Achado {
                            gravidade: Gravidade::Bloqueiro,
                            codigo: "operacao-sem-coluna",
                            tela: projeto.start.clone(),
                            componente: fonte.nome.clone(),
                            descricao: format!(
                                "a operação de \"{}\" pede {{{marcador}}} e a fonte tem apenas {colunas}",
                                fonte.nome
                            ),
                        });
                    }
                }
                let faltando = operacao
                    .variaveis()
                    .into_iter()
                    .filter(|nome| std::env::var_os(nome).is_none())
                    .collect::<Vec<_>>();
                if !faltando.is_empty() {
                    rel.achados.push(Achado {
                        gravidade: Gravidade::Aviso,
                        codigo: "operacao-sem-variavel",
                        tela: projeto.start.clone(),
                        componente: fonte.nome.clone(),
                        descricao: format!(
                            "o endereço de escrita de \"{}\" pede {} — sem a variável, o aperto \
                             não tem para onde mandar",
                            fonte.nome,
                            faltando
                                .iter()
                                .map(|v| format!("%{v}%"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    });
                }
            }
            Ok(None) => {}
        }
    }

    let mut vizinhos: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut empilhadas: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (_, doc) in docs {
        for fluxo in nav_flows(doc) {
            let Some(alvo) = fluxo.target.target() else {
                continue;
            };
            vizinhos
                .entry(doc.name.clone())
                .or_default()
                .push(alvo.to_string());
            if fluxo.target.mode == NavMode::Push {
                empilhadas.insert(alvo.to_string());
            }
        }
    }

    // BFS da tela que abre o app: o que ninguém alcança é tela morta no projeto.
    let mut alcancaveis = std::collections::BTreeSet::new();
    let mut fila = vec![projeto.start.clone()];
    while let Some(tela) = fila.pop() {
        if !alcancaveis.insert(tela.clone()) {
            continue;
        }
        if let Some(saidas) = vizinhos.get(&tela) {
            fila.extend(saidas.iter().cloned());
        }
    }
    for tela in &projeto.screens {
        if !alcancaveis.contains(&tela.name) {
            rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "tela-inalcancavel",
                tela: tela.name.clone(),
                componente: "(tela)".to_string(),
                descricao: format!(
                    "nenhuma ação da tela \"{}\" chega em \"{}\": ela só existe no projeto",
                    projeto.start, tela.name
                ),
            });
        }
        if !docs.iter().any(|(nome, _)| *nome == tela.name) {
            rel.achados.push(Achado {
                gravidade: Gravidade::Aviso,
                codigo: "tela-sem-documento",
                tela: tela.name.clone(),
                componente: "(tela)".to_string(),
                descricao: format!(
                    "o manifesto lista \"{}\" (arquivo {}), mas o documento não foi carregado",
                    tela.name, tela.file
                ),
            });
        }
    }

    for (_, doc) in docs {
        if empilhadas.contains(&doc.name) {
            continue;
        }
        for (componente, binding) in eventos_do_documento(doc) {
            if binding
                .nav
                .as_ref()
                .is_some_and(|nav| nav.mode == NavMode::Back)
            {
                rel.achados.push(Achado {
                    gravidade: Gravidade::Aviso,
                    codigo: "voltar-sem-historico",
                    tela: doc.name.clone(),
                    componente,
                    descricao: format!(
                        "o [{}] pede voltar, mas nenhuma ação empilha a tela \"{}\": \
                         ali o voltar sempre cai no nada",
                        binding.event_name, doc.name
                    ),
                });
            }
        }
    }
    rel
}

/// A foto e a localização chegam a quem não se toca: é o `onChange` deles.
fn muda_pelo_aparelho(tipo: &crate::ComponentType, evento: &str) -> bool {
    use crate::ComponentType as T;
    evento == crate::EVENT_ON_CHANGE && matches!(tipo, T::Image | T::Text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ComponentId, CursorAction, CursorOp, DataBind, DataField, DataSource, DataValue,
        EventBinding, FieldType, NavTarget, ScreenRef,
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
            linhas: vec![vec![DataValue::texto("Ana"), DataValue::Inteiro(2)]],
            origem: None,
            ttl: None,
            escrita: None,
        }
    }

    fn projeto() -> AppProject {
        let mut projeto = AppProject::new("Loja");
        projeto.screens.push(ScreenRef {
            name: "Cardapio".into(),
            file: "cardapio.aether".into(),
        });
        projeto.sources.push(fonte());
        projeto
    }

    fn componente(tipo: ComponentType, nome: &str) -> ComponentNode {
        let mut node = ComponentNode::new(tipo);
        node.name = Some(nome.to_string());
        node
    }

    fn com_evento(
        mut node: ComponentNode,
        evento: &str,
        funcao: &str,
        nav: Option<NavTarget>,
        cursor: Option<CursorAction>,
    ) -> ComponentNode {
        node.events.push(EventBinding {
            source: node.id,
            event_name: evento.into(),
            handler: EventHandler::CallFunction(funcao.into()),
            nav,
            cursor,
        });
        node
    }

    /// O achado de acessibilidade por código, para não casar texto do aviso.
    fn a11y_de(doc: &DesignDocument) -> Vec<String> {
        auditar(doc)
            .achados
            .into_iter()
            .filter(|a| a.codigo == "sem-nome-para-o-leitor")
            .map(|a| a.componente)
            .collect()
    }

    /// Nomear o controle é o que faz o leitor de tela falar uma pessoa em vez de um
    /// identificador. A auditoria aponta quem ficou sem, e só quem o Tab visita.
    #[test]
    fn um_controle_focavel_sem_fala_propria_precisa_de_nome() {
        let mut doc = DesignDocument::new("Pedido");
        doc.root
            .children
            .push(componente(ComponentType::TextInput, "Cliente_campo"));
        doc.root
            .children
            .push(componente(ComponentType::Slider, "Volume"));
        doc.root
            .children
            .push(componente(ComponentType::Text, "Titulo"));
        assert_eq!(
            a11y_de(&doc),
            vec!["Cliente_campo".to_string(), "Volume".to_string()],
            "o texto tem fala própria e não precisa de nome escrito"
        );

        // O texto que vem antes no Tab empresta a fala: resolvido, não é mais achado.
        let mut rotulo = componente(ComponentType::Text, "Cliente_rotulo");
        rotulo
            .properties
            .set("text", crate::PropertyValue::String("Cliente".into()));
        doc.root.children.insert(0, rotulo);
        assert_eq!(
            a11y_de(&doc),
            vec!["Volume".to_string()],
            "o rótulo de antes nomeia o campo de edição"
        );

        // Escrito pelo autor, ou apagado da tela, sai da lista.
        let mut nomeado = componente(ComponentType::Slider, "Volume");
        nomeado.accessible_name = Some("Volume do vídeo".into());
        doc.root
            .children
            .retain(|n| n.component_type != ComponentType::Slider);
        doc.root.children.push(nomeado);
        assert!(a11y_de(&doc).is_empty(), "{:?}", a11y_de(&doc));
    }

    #[test]
    fn o_apagado_nao_e_audita_do_tab() {
        let mut doc = DesignDocument::new("Pedido");
        let mut oculto = componente(ComponentType::ComboBox, "Estado");
        oculto.visible = false;
        doc.root.children.push(oculto);
        assert!(
            a11y_de(&doc).is_empty(),
            "quem não aparece na tela não visita ninguém"
        );
    }

    /// Projeto íntegro: a ação empilha a tela, posta a fonte e o destino sabe voltar.
    fn docs_inteiros() -> Vec<(String, DesignDocument)> {
        let mut principal = DesignDocument::new("TelaPrincipal");
        principal.root.children.push(com_evento(
            componente(ComponentType::Button, "Salvar"),
            crate::EVENT_ON_CLICK,
            "confirmar_on_click",
            Some(NavTarget::to("Cardapio", NavMode::Push)),
            Some(CursorAction::novo("pedido", CursorOp::Postar)),
        ));
        principal.root.children.push(
            componente(ComponentType::Text, "Titulo")
                .com_ligacao("pedido", "cliente")
                .with_property("text", crate::PropertyValue::String("x".into())),
        );
        let mut cardapio = DesignDocument::new("Cardapio");
        cardapio.root.children.push(com_evento(
            componente(ComponentType::Button, "Voltar"),
            crate::EVENT_ON_CLICK,
            "voltar_on_click",
            Some(NavTarget::back()),
            None,
        ));
        vec![
            ("TelaPrincipal".into(), principal),
            ("Cardapio".into(), cardapio),
        ]
    }

    fn codigo<'a>(rel: &'a Relatorio, codigo: &str) -> Option<&'a Achado> {
        rel.achados.iter().find(|a| a.codigo == codigo)
    }

    #[test]
    fn projeto_integro_nao_acha_nada() {
        let docs = docs_inteiros();
        let rel = auditar_projeto(&projeto(), &docs);
        assert!(rel.esta_limpo(), "achados:\n{}", rel.texto());
        assert_eq!(rel.acoes.len(), 2);
        let salvar = &rel.acoes[0];
        assert_eq!(salvar.tela, "TelaPrincipal");
        assert_eq!(salvar.componente, "Salvar");
        assert_eq!(salvar.evento, crate::EVENT_ON_CLICK);
        assert_eq!(salvar.funcao, "confirmar_on_click");
        assert_eq!(salvar.cursor.as_deref(), Some("pedido: postar"));
        assert_eq!(salvar.destino.as_deref(), Some("Cardapio (empilhar)"));
        assert!(salvar.linha().contains("vai para Cardapio (empilhar)"));
    }

    /// A origem é código que roda no app gerado: conector torto tem que aparecer no
    /// relatório F6, não só na geração — e nota de exibição não pode assustar.
    #[test]
    fn a_origem_quebrada_bloqueia_e_a_nota_nao() {
        let docs = docs_inteiros();

        for inocente in [None, Some("planilha do chefe"), Some("csv:dados/p.csv")] {
            let mut p = projeto();
            p.sources[0].origem = inocente.map(str::to_string);
            let rel = auditar_projeto(&p, &docs);
            assert!(
                codigo(&rel, "conector-com-erro").is_none(),
                "{inocente:?}: {}",
                rel.texto()
            );
            assert!(rel.pode_gerar(), "{inocente:?}: {}", rel.texto());
        }

        for culpada in [
            "sqlite:loja.db#DROP TABLE pedidos",
            "csv:",
            "http://user:senha@acme.com/x",
            "https://acme.com/x{Authorization}",
            "https://acme.com/x?p=*P*&o=*N*",
        ] {
            let mut p = projeto();
            p.sources[0].origem = Some(culpada.into());
            let rel = auditar_projeto(&p, &docs);
            let achado = codigo(&rel, "conector-com-erro")
                .unwrap_or_else(|| panic!("{culpada} devia bloquear:\n{}", rel.texto()));
            assert_eq!(achado.gravidade, Gravidade::Bloqueiro, "{culpada}");
            assert_eq!(achado.componente, "pedido", "{culpada}");
            assert!(achado.descricao.contains("origem quebrada"), "{achado:?}");
            assert!(!rel.pode_gerar(), "{culpada} gera app?");
        }

        // Origem certa que pede uma variável desta máquina: avisa, mas não impede
        // gerar — o app abre com as linhas salvas no projeto.
        let mut p = projeto();
        p.sources[0].origem = Some(
            "https://acme.com/v1/pedidos?page=*P*{Authorization: Bearer %AETHER_TESTE_AUSENTE%}"
                .into(),
        );
        let rel = auditar_projeto(&p, &docs);
        assert!(
            codigo(&rel, "conector-com-erro").is_none(),
            "{}",
            rel.texto()
        );
        let aviso = codigo(&rel, "conector-sem-variavel").expect("avisa da variável faltando");
        assert_eq!(aviso.gravidade, Gravidade::Aviso);
        assert!(
            aviso.descricao.contains("%AETHER_TESTE_AUSENTE%"),
            "{aviso:?}"
        );
        assert!(rel.pode_gerar(), "{}", rel.texto());
    }

    /// A escrita de volta é a metade do conector que alguém aperta. Operação torta no
    /// manifesto tem de aparecer no relatório F6: a alternativa é o botão silencioso.
    #[test]
    fn a_operacao_torta_bloqueia_e_a_recta_nao_acha_nada() {
        let docs = docs_inteiros();

        let mut reto = projeto();
        reto.sources[0].origem = Some("https://acme.test/v1/pedidos".into());
        reto.sources[0].escrita = Some("PUT https://acme.test/v1/pedidos/{cliente}".into());
        let rel = auditar_projeto(&reto, &docs);
        for marca in [
            "operacao-com-erro",
            "operacao-sem-conector",
            "operacao-sem-coluna",
        ] {
            assert!(
                codigo(&rel, marca).is_none(),
                "{marca} achado em operação reta:\n{}",
                rel.texto()
            );
        }
        assert!(rel.esta_limpo(), "{}", rel.texto());

        for (escrita, marca, trecho) in [
            ("PUT", "operacao-com-erro", "escreva o verbo"),
            ("escrever agora", "operacao-com-erro", "não escreve nada"),
            (
                "PUT dados/pedidos.csv",
                "operacao-com-erro",
                "não é um endereço",
            ),
            (
                "DELETE https://acme.test/v1/pedidos",
                "operacao-com-erro",
                "não diz qual registro é",
            ),
            (
                "PUT https://acme.test/v1/pedidos/{id}",
                "operacao-sem-coluna",
                "pede {id}",
            ),
        ] {
            let mut p = projeto();
            p.sources[0].origem = Some("https://acme.test/v1/pedidos".into());
            p.sources[0].escrita = Some(escrita.into());
            let rel = auditar_projeto(&p, &docs);
            let achado = codigo(&rel, marca)
                .unwrap_or_else(|| panic!("«{escrita}» devia dar {marca}:\n{}", rel.texto()));
            assert_eq!(achado.gravidade, Gravidade::Bloqueiro, "{escrita}");
            assert_eq!(achado.componente, "pedido", "{escrita}");
            assert!(achado.descricao.contains(trecho), "{achado:?}");
            assert!(!rel.pode_gerar(), "«{escrita}» gera app?");
        }

        // Origem que não é REST não tem para onde mandar: o achado diz o verbo.
        let mut sql = projeto();
        sql.sources[0].origem = Some("sqlite:loja.db#pedidos".into());
        sql.sources[0].escrita = Some("PUT https://acme.test/v1/pedidos/{cliente}".into());
        let rel = auditar_projeto(&sql, &docs);
        let achado = codigo(&rel, "operacao-sem-conector").expect("sqlite não tem endereço PUT");
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert!(achado.descricao.contains("PUT"), "{achado:?}");
        assert!(!rel.pode_gerar());

        // Endereço certo que pede uma variável desta máquina: avisa e deixa gerar, como a
        // origem de leitura — o app abre com as linhas salvas no projeto.
        let mut sem_variavel = projeto();
        sem_variavel.sources[0].origem = Some("https://acme.test/v1/pedidos".into());
        sem_variavel.sources[0].escrita =
            Some("PUT https://acme.test/%AETHER_TESTE_AUSENTE%/pedidos/{cliente}".into());
        let rel = auditar_projeto(&sem_variavel, &docs);
        assert!(
            codigo(&rel, "operacao-com-erro").is_none(),
            "{}",
            rel.texto()
        );
        let aviso = codigo(&rel, "operacao-sem-variavel").expect("avisa da variável faltando");
        assert_eq!(aviso.gravidade, Gravidade::Aviso);
        assert!(
            aviso.descricao.contains("%AETHER_TESTE_AUSENTE%"),
            "{aviso:?}"
        );
        assert!(rel.pode_gerar(), "{}", rel.texto());
    }

    #[test]
    fn tela_fora_do_projeto_bloqueia() {
        let mut docs = docs_inteiros();
        let mut projeto = projeto();
        projeto.screens.retain(|s| s.name != "Cardapio");
        docs[0].1.root.children[0].events[0].nav = Some(NavTarget::to("Cardapio", NavMode::Push));
        let rel = auditar_projeto(&projeto, &docs);
        let achado = codigo(&rel, "tela-fora-do-projeto").expect("acha o destino morto");
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert_eq!(achado.componente, "Salvar");
        assert!(achado.descricao.contains("\"Cardapio\""));
        assert!(!rel.pode_gerar());
    }

    #[test]
    fn cursor_de_fonte_que_nao_existe_bloqueia() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].events[0].cursor =
            Some(CursorAction::novo("estorno", CursorOp::Postar));
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "fonte-inexistente").expect("acha a fonte morta");
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert!(achado.descricao.contains("estorno"));
    }

    #[test]
    fn ligacao_para_coluna_que_nao_existe_bloqueia() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[1].data_bind = Some(DataBind {
            fonte: "pedido".into(),
            campo: "total".into(),
        });
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "coluna-inexistente").expect("acha a coluna morta");
        assert_eq!(achado.componente, "Titulo");
        assert!(achado.descricao.contains("total"));
    }

    #[test]
    fn ligacao_em_componente_mudo_bloqueia() {
        let mut docs = docs_inteiros();
        let imagem = componente(ComponentType::Image, "Foto").com_ligacao("pedido", "cliente");
        docs[0].1.root.children.push(imagem);
        let rel = auditar_projeto(&projeto(), &docs);
        assert_eq!(
            codigo(&rel, "ligacao-no-componente-errado").map(|a| a.componente.as_str()),
            Some("Foto")
        );
    }

    /// A caixa que lê a fonte não é componente mudo: ligá-la é desenho legal.
    #[test]
    fn ligacao_na_caixa_de_pesquisa_nao_bloqueia() {
        let mut docs = docs_inteiros();
        let caixa =
            componente(ComponentType::ComboBox, "Fornecedor").com_ligacao("pedido", "cliente");
        docs[0].1.root.children.push(caixa);
        let rel = auditar_projeto(&projeto(), &docs);
        assert_eq!(
            codigo(&rel, "ligacao-no-componente-errado").map(|a| a.componente.as_str()),
            None,
            "o ComboBox mostra a coluna inteira, como o DBLookupComboBox"
        );
    }

    #[test]
    fn evento_que_o_tipo_nao_conhece_bloqueia() {
        let mut docs = docs_inteiros();
        let caixa = com_evento(
            componente(ComponentType::ProgressBar, "Grupo"),
            crate::EVENT_ON_CLICK,
            "grupo_on_click",
            None,
            None,
        );
        docs[0].1.root.children.push(caixa);
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "evento-nao-suportado").expect("acha o evento impossível");
        assert!(achado.descricao.contains("nenhum"), "{}", achado.descricao);
    }

    #[test]
    fn a_foto_e_o_texto_recebem_a_resposta_do_aparelho() {
        let mut docs = docs_inteiros();
        for (tipo, nome) in [
            (ComponentType::Image, "Foto"),
            (ComponentType::Text, "Onde"),
        ] {
            let quem = com_evento(
                componente(tipo, nome),
                crate::EVENT_ON_CHANGE,
                "mudou",
                None,
                None,
            );
            docs[0].1.root.children.push(quem);
        }
        let rel = auditar_projeto(&projeto(), &docs);
        assert!(codigo(&rel, "componente-nao-reage").is_none());
        assert!(codigo(&rel, "evento-nao-suportado").is_none());
    }

    #[test]
    fn letra_que_nao_reage_a_interacao_bloqueia() {
        let mut docs = docs_inteiros();
        let rotulo = com_evento(
            componente(ComponentType::Text, "Aviso"),
            crate::EVENT_ON_CLICK,
            "aviso_on_click",
            None,
            None,
        );
        docs[0].1.root.children.push(rotulo);
        let rel = auditar_projeto(&projeto(), &docs);
        assert_eq!(
            codigo(&rel, "componente-nao-reage").map(|a| a.componente.as_str()),
            Some("Aviso")
        );
    }

    /// O toque longo é disparado pela janela desde que o botão passou a medir o tempo do dedo:
    /// amarrar uma função nele não pode mais ser um aviso de "não roda".
    #[test]
    fn toque_longo_roda() {
        let mut docs = docs_inteiros();
        let botao = com_evento(
            componente(ComponentType::Button, "Segura"),
            crate::EVENT_ON_LONG_PRESS,
            "segura_on_long_press",
            None,
            None,
        );
        docs[0].1.root.children.push(botao);
        let rel = auditar_projeto(&projeto(), &docs);
        assert!(
            codigo(&rel, "evento-fora-do-runtime").is_none(),
            "a auditoria ainda acusa o gesto que o desktop dispara: {:?}",
            rel.achados.iter().map(|a| a.codigo).collect::<Vec<_>>()
        );
        assert!(rel.pode_gerar());
    }

    #[test]
    fn acao_sem_funcao_bloqueia() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].events[0].handler = EventHandler::CallFunction("  ".into());
        let rel = auditar_projeto(&projeto(), &docs);
        assert!(codigo(&rel, "acao-sem-funcao").is_some());
        assert_eq!(rel.acoes[0].funcao, "(vazia)");
    }

    #[test]
    fn codigo_solto_confessa_que_nao_roda() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].events[0].handler =
            EventHandler::RustCode("app.grava();".into());
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "acao-codigo-solto").expect("avisa o código que não roda");
        assert_eq!(achado.gravidade, Gravidade::Aviso);
        assert!(
            achado.descricao.contains("não roda"),
            "{}",
            achado.descricao
        );
        assert!(rel.pode_gerar(), "é aviso, não bloqueiro: {}", rel.texto());
        assert!(
            rel.acoes
                .iter()
                .any(|acao| acao.funcao.starts_with("código solto:")),
            "a lista de ações mostra a variante: {}",
            rel.texto()
        );
    }

    #[test]
    fn escrever_propriedade_viva_tambem_confessa() {
        let mut docs = docs_inteiros();
        let alvo = docs[0].1.root.children[1].id;
        docs[0].1.root.children[0].events[0].handler = EventHandler::SetProperty(
            alvo,
            "text".into(),
            crate::PropertyValue::String("oi".into()),
        );
        let rel = auditar_projeto(&projeto(), &docs);
        assert_eq!(
            codigo(&rel, "acao-propriedade-fora-do-runtime").map(|a| a.gravidade),
            Some(Gravidade::Aviso)
        );
        assert!(
            codigo(&rel, "propriedade-para-componente-morto").is_none(),
            "o alvo está vivo: só um dos dois fala"
        );
    }

    #[test]
    fn propriedade_para_componente_apagado_bloqueia() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].events[0].handler = EventHandler::SetProperty(
            ComponentId(424242),
            "text".into(),
            crate::PropertyValue::String("oi".into()),
        );
        let rel = auditar_projeto(&projeto(), &docs);
        assert!(codigo(&rel, "propriedade-para-componente-morto").is_some());
    }

    #[test]
    fn classe_que_nao_resolve_avisa() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].classes.push("banana-100".into());
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "classe-inconhecida").expect("acha a classe inventada");
        assert!(achado.descricao.contains("banana-100"));
    }

    #[test]
    fn letra_da_cor_do_fundo_bloqueia_com_o_numero_na_mao() {
        let mut doc = DesignDocument::new("TelaPrincipal");
        let mut caixa = componente(ComponentType::Container, "Cartao").with_classes(&["bg-white"]);
        caixa
            .children
            .push(componente(ComponentType::Text, "Rotulo").with_classes(&["text-white"]));
        doc.root.children.push(caixa);
        let rel = auditar(&doc);
        let achado = codigo(&rel, "letra-invisivel").expect("acha a letra apagada");
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert_eq!(achado.componente, "Rotulo");
        assert!(achado.descricao.contains("1.00:1"), "{}", achado.descricao);
    }

    #[test]
    fn contraste_apertado_e_aviso() {
        let mut doc = DesignDocument::new("TelaPrincipal");
        let mut caixa = componente(ComponentType::Container, "Cartao").with_classes(&["bg-white"]);
        let mut letra = componente(ComponentType::Text, "Rotulo");
        letra.classes.push("text-slate-400".into());
        caixa.children.push(letra);
        doc.root.children.push(caixa);
        let rel = auditar(&doc);
        let achado = codigo(&rel, "contraste-baixo").expect("acha o contraste apertado");
        assert_eq!(achado.gravidade, Gravidade::Aviso);
        assert!(achado.descricao.contains("4.5:1"), "{}", achado.descricao);
    }

    #[test]
    fn tela_que_ninguem_alcanc_avisa() {
        let mut projeto = projeto();
        projeto.screens.push(ScreenRef {
            name: "Estorno".into(),
            file: "estorno.aether".into(),
        });
        let mut docs = docs_inteiros();
        docs.push(("Estorno".into(), DesignDocument::new("Estorno")));
        let rel = auditar_projeto(&projeto, &docs);
        let achados: Vec<&Achado> = rel
            .achados
            .iter()
            .filter(|a| a.codigo == "tela-inalcancavel")
            .collect();
        assert_eq!(achados.len(), 1, "{}", rel.texto());
        assert_eq!(achados[0].tela, "Estorno");
    }

    #[test]
    fn voltar_em_tela_que_ninguem_empilha_avisa() {
        let mut docs = docs_inteiros();
        docs[0].1.root.children[0].events[0].nav =
            Some(NavTarget::to("Cardapio", NavMode::Replace));
        let rel = auditar_projeto(&projeto(), &docs);
        let achado = codigo(&rel, "voltar-sem-historico").expect("acha o voltar órfão");
        assert_eq!(achado.tela, "Cardapio");
        assert_eq!(achado.componente, "Voltar");
    }

    #[test]
    fn documento_solto_navega_para_lugar_nenhum() {
        let docs = docs_inteiros();
        let rel = auditar(&docs[0].1);
        assert!(codigo(&rel, "navegacao-sem-projeto").is_some());
        assert!(codigo(&rel, "cursor-sem-projeto").is_some());
        assert!(codigo(&rel, "ligacao-sem-projeto").is_some());
        assert!(!rel.pode_gerar());
    }

    #[test]
    fn razao_de_contraste_e_a_do_padrao_wcag() {
        let preto = [0.0, 0.0, 0.0, 1.0];
        let branco = [1.0, 1.0, 1.0, 1.0];
        assert!((contraste(preto, branco) - 21.0).abs() < 0.01);
        assert!((contraste(branco, branco) - 1.0).abs() < 0.01);
        assert!((contraste(preto, branco) - contraste(branco, preto)).abs() < 1e-6);
    }

    /// O exemplo de verdade não pode nascer quebrado: é o app que o `rodar.bat` abre.
    #[test]
    fn exemplo_loja_passa_na_auditoria() {
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/loja");
        let manifesto = std::fs::read_to_string(raiz.join("loja.aetherproj")).unwrap();
        let projeto = AppProject::from_ron(&manifesto).unwrap();
        let mut docs = Vec::new();
        for tela in &projeto.screens {
            let corpo = std::fs::read_to_string(raiz.join(&tela.file)).unwrap();
            docs.push((tela.name.clone(), DesignDocument::from_ron(&corpo).unwrap()));
        }
        let rel = auditar_projeto(&projeto, &docs);
        assert!(rel.pode_gerar(), "{}", rel.texto());
        assert!(
            rel.acoes.iter().any(|a| a.cursor.is_some()),
            "{}",
            rel.texto()
        );
        assert!(
            rel.acoes
                .iter()
                .any(|a| a.destino.as_deref() == Some("Cardapio (trocar)")),
            "{}",
            rel.texto()
        );
        assert!(
            rel.acoes
                .iter()
                .any(|a| a.destino.as_deref() == Some("voltar")),
            "{}",
            rel.texto()
        );
    }

    #[test]
    fn relatorio_texto_diz_o_que_faz_e_o_que_falta() {
        let docs = docs_inteiros();
        let limpo = auditar_projeto(&projeto(), &docs);
        let texto = limpo.texto();
        assert!(texto.starts_with("Ações declaradas: 2"), "{texto}");
        assert!(texto.contains("Achados: 0"), "{texto}");
        assert!(texto.contains("Nada bloqueia"), "{texto}");

        let mut quebrado = docs_inteiros();
        quebrado[0].1.root.children[0].events[0].cursor =
            Some(CursorAction::novo("fantasma", CursorOp::Ultimo));
        let rel = auditar_projeto(&projeto(), &quebrado);
        let texto = rel.texto();
        assert!(texto.contains("[bloqueia]"), "{texto}");
        assert!(texto.contains("Corrija os bloqueios"), "{texto}");
    }

    /// Os dois lados do par de abas, por código e não por texto do aviso: peça solta dentro do
    /// controle é conteúdo invisível, e folha fora do controle é aba que nenhuma tira mostra.
    #[test]
    fn o_par_de_abas_quebrado_e_um_bloqueio() {
        let codigo_de = |doc: &DesignDocument, codigo: &str| -> Vec<(String, Gravidade)> {
            auditar(doc)
                .achados
                .into_iter()
                .filter(|a| a.codigo == codigo)
                .map(|a| (a.componente, a.gravidade))
                .collect()
        };
        let mut doc = DesignDocument::new("Pedido");
        let mut controle = componente(ComponentType::PageControl, "Painel");
        controle
            .children
            .push(componente(ComponentType::Button, "Solto"));
        doc.root.children.push(controle);
        assert_eq!(
            codigo_de(&doc, "pagina-de-abas-com-peca-solta"),
            vec![("Solto".to_string(), Gravidade::Bloqueiro)],
            "o botão dentro do controle é a peça que a tira não mostra"
        );

        let mut doc = DesignDocument::new("Pedido");
        doc.root
            .children
            .push(componente(ComponentType::TabPage, "Dados"));
        assert_eq!(
            codigo_de(&doc, "aba-fora-da-pagina-de-abas"),
            vec![("Dados".to_string(), Gravidade::Bloqueiro)],
            "a folha solta no form não tem controle que a desenhe"
        );

        // O par certo não gera achado nenhum — senão a regra não distingue nada.
        let mut doc = DesignDocument::new("Pedido");
        let mut controle = componente(ComponentType::PageControl, "Painel");
        let mut aba = componente(ComponentType::TabPage, "Dados");
        aba.children
            .push(componente(ComponentType::Button, "Salvar"));
        controle.children.push(aba);
        doc.root.children.push(controle);
        assert!(
            auditar(&doc)
                .achados
                .iter()
                .all(|a| a.codigo != "pagina-de-abas-com-peca-solta"
                    && a.codigo != "aba-fora-da-pagina-de-abas"),
            "o conteúdo mora dentro da folha, não do controle"
        );
    }
}
