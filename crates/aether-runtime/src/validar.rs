//! Validação do app desenhado rodando ele: cada ação declarada é clicada pela sonda
//! e conferida contra o que a janela de propriedades promete — a tela que abre, o
//! registro da fonte que muda e a letra que sobra legível nos estados do mouse.
//!
//! A leitura estática ( [`aether_core::auditoria`] ) diz o que o desenho declara;
//! aqui é onde se vê se o app obedece.

use std::path::Path;

use aether_core::auditoria::{
    Achado, Gravidade, Relatorio, auditar, auditar_projeto, minimo_legivel,
};
use aether_core::{AppProject, ComponentNode, CursorOp, DesignDocument};

use crate::action::AcaoDeclarada;
use crate::app::NavAction;
use crate::data::Dataset;
use crate::design::{acoes_do_no, fontes_do_projeto};
use crate::probe::Probe;

/// Abre um arquivo do disco e confere rodando: `.aetherproj` valida o projeto inteiro,
/// `.aether` sozinho fica na leitura estática, porque não há manifesto que diga quais
/// telas existem nem que fontes o app tem.
pub fn arquivo(caminho: &Path) -> Result<Relatorio, String> {
    let manifesto = caminho
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("aetherproj"));
    if !manifesto {
        return Ok(auditar(&documento(caminho)?));
    }
    let projeto: AppProject = AppProject::from_ron(&texto(caminho)?).map_err(|e| e.to_string())?;
    let pasta = caminho.parent().unwrap_or(Path::new("."));
    let mut docs = Vec::new();
    for tela in &projeto.screens {
        let caminho = pasta.join(&tela.file);
        if !caminho.exists() {
            // Sem o arquivo não há o que rodar; o auditor conta isso como tela sem documento.
            continue;
        }
        docs.push((tela.name.clone(), documento(&caminho)?));
    }
    Ok(conferir(&projeto, &docs))
}

/// Um `.aether` do disco como documento.
pub fn documento(caminho: &Path) -> Result<DesignDocument, String> {
    DesignDocument::from_ron(&texto(caminho)?).map_err(|e| format!("RON inválido: {e}"))
}

/// A porta do terminal: confere cada arquivo, imprime o relatório e diz se algo bloqueou.
/// É a mesma saída do `aether-valida` e do `aether-ide --validar`, para que o portão de CI
/// e o que o designer vê no botão não dividam caminhos.
pub fn conferir_todos(arquivos: &[String]) -> bool {
    let mut bloqueada = false;
    for caminho in arquivos {
        match arquivo(Path::new(caminho)) {
            Ok(relatorio) => {
                println!("── {caminho}");
                println!("{}", relatorio.texto());
                bloqueada |= !relatorio.pode_gerar();
            }
            Err(erro) => {
                eprintln!("── {caminho}\n   não deu para abrir: {erro}");
                bloqueada = true;
            }
        }
    }
    bloqueada
}

fn texto(caminho: &Path) -> Result<String, String> {
    std::fs::read_to_string(caminho).map_err(|e| format!("{}: {e}", caminho.display()))
}

/// Uma ação declarada com o endereço dela: tela, componente e evento.
#[derive(Debug, Clone)]
pub struct Plano {
    pub tela: String,
    pub componente: String,
    pub evento: &'static str,
    pub acao: AcaoDeclarada,
}

/// Todas as ações declaradas do projeto, na ordem em que aparecem na árvore.
pub fn planos(docs: &[(String, DesignDocument)]) -> Vec<Plano> {
    let mut out = Vec::new();
    for (tela, doc) in docs {
        coletar(tela, &doc.root, &mut out);
    }
    out
}

fn coletar(tela: &str, node: &ComponentNode, out: &mut Vec<Plano>) {
    let nome = node
        .name
        .clone()
        .unwrap_or_else(|| format!("{:?}", node.component_type));
    for (evento, acao) in acoes_do_no(node) {
        out.push(Plano {
            tela: tela.to_string(),
            componente: nome.clone(),
            evento,
            acao,
        });
    }
    for filho in &node.children {
        coletar(tela, filho, out);
    }
}

/// Roda o projeto e emenda no relatório do auditor o que só a execução mostra.
pub fn conferir(projeto: &AppProject, docs: &[(String, DesignDocument)]) -> Relatorio {
    let mut rel = auditar_projeto(projeto, docs);
    if !rel.pode_gerar() {
        return rel;
    }
    let todas = planos(docs);
    let abertas = fontes_do_projeto(projeto);
    let pares: Vec<(&str, DesignDocument)> = docs
        .iter()
        .map(|(nome, doc)| (nome.as_str(), doc.clone()))
        .collect();
    let fontes: Vec<(&str, Dataset)> = abertas
        .iter()
        .map(|(nome, dataset)| (nome.as_str(), dataset.clone()))
        .collect();

    for plano in &todas {
        // "Voltar" só tem história se alguém empilhou a tela antes; começa da origem.
        let origem = match &plano.acao.nav {
            Some(NavAction::Back) => todas.iter().find(|antes| {
                matches!(&antes.acao.nav, Some(NavAction::Push(tela)) if *tela == plano.tela)
            }),
            _ => None,
        };
        let mut probe = match origem {
            Some(antes) => {
                let mut sonda = Probe::desenho(&antes.tela, &pares, fontes.clone());
                sonda.disparar(&antes.componente, antes.evento);
                sonda
            }
            None => Probe::desenho(&plano.tela, &pares, fontes.clone()),
        };
        let antes_tela = probe.tela_atual().to_string();
        let antes_cursor = plano
            .acao
            .cursor
            .as_ref()
            .and_then(|(fonte, _)| probe.registro(fonte));
        probe.disparar(&plano.componente, plano.evento);
        confere_acao(&mut rel, plano, origem, &antes_tela, antes_cursor, &probe);
    }

    let já_vistos: Vec<(String, String)> = rel
        .achados
        .iter()
        .map(|achado| (achado.tela.clone(), achado.componente.clone()))
        .collect();
    for (tela, _) in &pares {
        confere_letras(&mut rel, tela, &pares, &fontes, &já_vistos);
    }
    rel
}

fn confere_acao(
    rel: &mut Relatorio,
    plano: &Plano,
    origem: Option<&Plano>,
    antes_tela: &str,
    antes_cursor: Option<(usize, usize)>,
    probe: &Probe,
) {
    let atual = probe.tela_atual();
    match &plano.acao.nav {
        Some(NavAction::Goto(destino)) | Some(NavAction::Push(destino)) if atual != destino => {
            let o_que_aconteceu = if atual == antes_tela {
                format!("nada mudou na tela \"{atual}\"")
            } else {
                format!("clicar abre \"{atual}\"")
            };
            rel.achados.push(bloqueio(
                plano,
                "acao-nao-leva-a-tela",
                format!("{o_que_aconteceu}, não a tela \"{destino}\" que a ação declara"),
            ));
        }
        Some(NavAction::Back) => {
            if let Some(antes) = origem
                && atual != antes.tela
            {
                rel.achados.push(bloqueio(
                    plano,
                    "acao-nao-volta",
                    format!(
                        "voltar devia trazer a tela \"{}\", ficou em \"{atual}\"",
                        antes.tela
                    ),
                ));
            }
        }
        _ => {}
    }

    if let Some((fonte, op)) = &plano.acao.cursor
        && let Some(esperado) = depois_esperado(*op, antes_cursor)
    {
        let obtido = probe.registro(fonte);
        if obtido != Some(esperado) {
            let (pos, total) = esperado;
            rel.achados.push(bloqueio(
                plano,
                "acao-nao-move-a-fonte",
                format!(
                    "a fonte \"{fonte}\" devia parar no registro {pos} de {total}; ficou em {:?}",
                    obtido.map_or("lugar nenhum".to_string(), |(p, t)| format!("{p} de {t}"))
                ),
            ));
        }
    }

    if plano.acao.nav.is_none()
        && plano.acao.cursor.is_none()
        && !plano.acao.funcao.is_empty()
        && probe.mensagem().map(str::to_string) != Some(format!("executou {}", plano.acao.funcao))
    {
        rel.achados.push(bloqueio(
            plano,
            "acao-nao-rodou",
            format!(
                "o clique não chegou em \"{}\": o componente está desabilitado ou o runtime \
                 não dispara \"{}\" nele",
                plano.componente, plano.evento
            ),
        ));
    }
}

/// O registro que a operação devia deixar na fonte. `None` = nada observável.
fn depois_esperado(op: CursorOp, antes: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let (pos, total) = antes?;
    match op {
        CursorOp::Primeiro if total > 0 => Some((1, total)),
        CursorOp::Ultimo if total > 0 => Some((total, total)),
        CursorOp::Proximo if total > 0 => Some((pos.min(total - 1) + 1, total)),
        CursorOp::Anterior if total > 0 => Some((pos.max(2) - 1, total)),
        CursorOp::Acrescentar => Some((total + 1, total + 1)),
        _ => None,
    }
}

fn bloqueio(plano: &Plano, codigo: &'static str, descricao: String) -> Achado {
    Achado {
        gravidade: Gravidade::Bloqueiro,
        codigo,
        tela: plano.tela.clone(),
        componente: plano.componente.clone(),
        descricao,
    }
}

/// A letra nos estados que só o mouse cria — passar, apertar, apagado. O auditor vê
/// o estado parado, então o que aparece aqui é o que nenhuma leitura estática pega.
fn confere_letras(
    rel: &mut Relatorio,
    tela: &str,
    pares: &[(&str, DesignDocument)],
    fontes: &[(&str, Dataset)],
    já_vistos: &[(String, String)],
) {
    let nomes = Probe::desenho(tela, pares, fontes.to_vec()).letras();
    for (nome, tamanho) in nomes {
        if já_vistos.iter().any(|(t, c)| t == tela && *c == nome) {
            continue;
        }
        for estado in ["na tela", "com o mouse em cima", "pressionado"] {
            let mut probe = Probe::desenho(tela, pares, fontes.to_vec());
            match estado {
                "com o mouse em cima" => {
                    probe.passear(&nome);
                }
                "pressionado" => {
                    probe.pressionar(&nome);
                }
                _ => {}
            }
            let Some(razao) = probe.contraste(&nome) else {
                continue;
            };
            let corpo = probe.tamanho_da_letra(&nome).unwrap_or(tamanho);
            let minimo = minimo_legivel(corpo);
            if razao < minimo {
                let estado = if probe.desabilitado(&nome) {
                    "desabilitado"
                } else {
                    estado
                };
                rel.achados.push(Achado {
                    gravidade: Gravidade::Aviso,
                    codigo: "letra-ilegivel-no-estado",
                    tela: tela.to_string(),
                    componente: nome.clone(),
                    descricao: format!(
                        "{estado} a letra sai com contraste {razao:.2}:1; o mínimo para {corpo:.0}px \
                         é {minimo:.1}:1"
                    ),
                });
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{
        ComponentType, DataField, DataValue, EventHandler, FieldType, NavMode, NavTarget,
        PropertyValue, ScreenRef,
    };

    fn fonte() -> aether_core::DataSource {
        aether_core::DataSource {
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

    fn projeto() -> AppProject {
        let mut projeto = AppProject::new("Loja");
        projeto.start = "Pedido".into();
        projeto.screens.clear();
        for nome in ["Pedido", "Cardapio"] {
            projeto.screens.push(ScreenRef {
                name: nome.into(),
                file: format!("{}.aether", nome.to_lowercase()),
            });
        }
        projeto.sources.push(fonte());
        projeto
    }

    fn no(tipo: ComponentType, nome: &str) -> ComponentNode {
        let mut node = ComponentNode::new(tipo).with_name(nome);
        node.layout = aether_core::LayoutConstraints {
            x: 20.0,
            y: 20.0,
            width: aether_core::Dimension::Px(160.0),
            height: aether_core::Dimension::Px(44.0),
            ..aether_core::LayoutConstraints::default()
        };
        node
    }

    /// Cada componente no seu canto — sobreposto, o clique cai no de cima.
    fn em(mut node: ComponentNode, x: f32, y: f32) -> ComponentNode {
        node.layout.x = x;
        node.layout.y = y;
        node
    }

    fn com_acao(
        mut node: ComponentNode,
        funcao: &str,
        nav: Option<NavTarget>,
        cursor: Option<aether_core::CursorAction>,
    ) -> ComponentNode {
        node.events.push(aether_core::EventBinding {
            source: node.id,
            event_name: aether_core::EVENT_ON_CLICK.into(),
            handler: EventHandler::CallFunction(funcao.into()),
            nav,
            cursor,
        });
        node
    }

    fn tela(nome: &str, filhos: Vec<ComponentNode>) -> (String, DesignDocument) {
        let mut doc = DesignDocument::new(nome);
        doc.root = ComponentNode::new(ComponentType::Container).with_name("Tela");
        doc.root.children = filhos;
        (nome.to_string(), doc)
    }

    fn docs_bons() -> Vec<(String, DesignDocument)> {
        let ir = com_acao(
            em(no(ComponentType::Button, "Ir"), 20.0, 20.0),
            "abrir_cardapio_on_click",
            Some(NavTarget::to("Cardapio", NavMode::Push)),
            None,
        );
        let proximo = com_acao(
            em(no(ComponentType::Button, "Prox"), 20.0, 90.0),
            "proximo_on_click",
            None,
            Some(aether_core::CursorAction::novo("pedido", CursorOp::Proximo)),
        );
        let cliente = em(no(ComponentType::Text, "Cliente"), 20.0, 160.0)
            .com_ligacao("pedido", "cliente")
            .with_property("text", PropertyValue::String("—".into()));
        let voltar = com_acao(
            em(no(ComponentType::Button, "Volta"), 20.0, 20.0),
            "voltar_on_click",
            Some(NavTarget::back()),
            None,
        );
        vec![
            tela("Pedido", vec![ir, proximo, cliente]),
            tela("Cardapio", vec![voltar]),
        ]
    }

    fn achado<'a>(rel: &'a Relatorio, codigo: &str) -> Option<&'a Achado> {
        rel.achados.iter().find(|a| a.codigo == codigo)
    }

    #[test]
    fn o_projeto_bom_roda_e_a_validacao_nao_tem_o_que_dizer() {
        let docs = docs_bons();
        let rel = conferir(&projeto(), &docs);
        assert!(rel.esta_limpo(), "achados:\n{}", rel.texto());
        assert_eq!(rel.acoes.len(), 3, "as três ações entram no inventário");
    }

    #[test]
    fn cada_acao_vem_com_tela_componente_e_destino() {
        let docs = docs_bons();
        let todas = planos(&docs);
        assert_eq!(todas.len(), 3);
        assert_eq!(todas[0].tela, "Pedido");
        assert_eq!(todas[0].componente, "Ir");
        assert_eq!(todas[0].evento, aether_core::EVENT_ON_CLICK);
        assert_eq!(
            todas[0].acao.destino().as_deref(),
            Some("Cardapio (empilhar)")
        );
        assert_eq!(
            todas[1].acao.cursor.as_ref().map(|c| c.0.as_str()),
            Some("pedido")
        );
        assert_eq!(todas[2].acao.destino().as_deref(), Some("voltar"));
    }

    /// A caixa suspensa não é componente mudo: a sonda abre a lista e escolhe a linha,
    /// que é o gesto do autor no app — um clique só abre a suspensa.
    #[test]
    fn a_escolha_na_caixa_rodar_a_acao() {
        let mut docs = docs_bons();
        let mut caixa = em(no(ComponentType::ComboBox, "Fornecedor"), 20.0, 230.0)
            .com_ligacao("pedido", "cliente");
        caixa.events.push(aether_core::EventBinding {
            source: caixa.id,
            event_name: aether_core::EVENT_ON_CHANGE.into(),
            handler: EventHandler::CallFunction("fornecedor_on_change".into()),
            nav: None,
            cursor: None,
        });
        docs[0].1.root.children.push(caixa);
        let rel = conferir(&projeto(), &docs);
        assert!(
            rel.acoes
                .iter()
                .any(|plano| plano.componente == "Fornecedor"),
            "a ação da caixa entra no inventário"
        );
        assert!(
            achado(&rel, "acao-nao-rodou").is_none(),
            "escolher a linha dispara o onChange: {}",
            rel.texto()
        );
    }

    #[test]
    fn os_gestos_sao_feitos_como_gestos_e_nao_como_clique() {
        let mut docs = docs_bons();
        let gesto = |alvo: u64, nome: &str| aether_core::EventBinding {
            source: aether_core::ComponentId(alvo),
            event_name: nome.into(),
            handler: EventHandler::CallFunction("vazia".into()),
            nav: Some(NavTarget::to("Cardapio", NavMode::Push)),
            cursor: None,
        };
        // Na tela inteira e num botão: nenhum dos dois responde a um clique.
        let raiz = docs[0].1.root.id.0;
        docs[0]
            .1
            .root
            .events
            .push(gesto(raiz, aether_core::EVENT_ON_SWIPE_LEFT));
        let mut botao = em(no(ComponentType::Button, "Segure"), 20.0, 230.0);
        let id = botao.id.0;
        botao
            .events
            .push(gesto(id, aether_core::EVENT_ON_LONG_PRESS));
        docs[0].1.root.children.push(botao);
        let rel = conferir(&projeto(), &docs);
        assert_eq!(
            rel.acoes
                .iter()
                .filter(|plano| plano.evento != aether_core::EVENT_ON_CLICK)
                .count(),
            2
        );
        assert!(
            achado(&rel, "acao-nao-leva-a-tela").is_none(),
            "{}",
            rel.texto()
        );
    }

    #[test]
    fn o_botao_desabilitado_nao_responde() {
        let mut docs = docs_bons();
        let mut morto = com_acao(
            em(no(ComponentType::Button, "Morto"), 20.0, 230.0),
            "impossivel_on_click",
            None,
            None,
        );
        morto
            .properties
            .set("enabled", PropertyValue::Boolean(false));
        docs[0].1.root.children.push(morto);
        let rel = conferir(&projeto(), &docs);
        let achado = achado(&rel, "acao-nao-rodou").expect("acha a ação morta");
        assert_eq!(achado.tela, "Pedido");
        assert_eq!(achado.componente, "Morto");
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert!(!rel.pode_gerar());
    }

    #[test]
    fn a_letra_que_some_ao_apertar_o_botao_e_achada() {
        let mut docs = docs_bons();
        let mut sumindo = em(no(ComponentType::Button, "Sumido"), 20.0, 230.0)
            .with_property("text", PropertyValue::String("Salvar".into()))
            .with_property(
                "background",
                PropertyValue::Color(aether_core::Color::rgb(1.0, 1.0, 1.0)),
            );
        // A cor vem de classe, não de propriedade inline: inline vale para todo estado.
        sumindo
            .classes
            .extend(["text-slate-800".to_string(), "pressed:text-white".into()]);
        let sumindo = com_acao(sumindo, "sumir_on_click", None, None);
        docs[0].1.root.children.push(sumindo);
        let rel = conferir(&projeto(), &docs);
        let achado = achado(&rel, "letra-ilegivel-no-estado").expect("acha a letra que some");
        assert_eq!(achado.componente, "Sumido");
        assert!(
            achado.descricao.contains("pressionado"),
            "descrição: {}",
            achado.descricao
        );
        assert_eq!(achado.gravidade, Gravidade::Aviso);
    }

    /// A tela está no manifesto mas o arquivo dela não foi carregado: o auditor não
    /// tem como saber, a sonda sabe — nada abre e o app fica mudo.
    #[test]
    fn a_tela_do_manifesto_sem_arquivo_bloqueia() {
        let docs = vec![tela(
            "Pedido",
            vec![com_acao(
                em(no(ComponentType::Button, "Ir"), 20.0, 20.0),
                "abrir_cardapio_on_click",
                Some(NavTarget::to("Cardapio", NavMode::Replace)),
                None,
            )],
        )];
        let rel = conferir(&projeto(), &docs);
        let achado = achado(&rel, "acao-nao-leva-a-tela").expect("acha a tela que não abriu");
        assert_eq!(achado.componente, "Ir");
        assert!(
            achado.descricao.contains("Cardapio"),
            "descrição: {}",
            achado.descricao
        );
        assert_eq!(achado.gravidade, Gravidade::Bloqueiro);
        assert!(!rel.pode_gerar());
    }
    /// O auditor já contou essa letra; a sonda não repete o mesmo problema com outro código.
    #[test]
    fn o_contraste_ja_apontado_nao_e_repetido() {
        let mut docs = docs_bons();
        let fraco = em(
            no(ComponentType::Text, "Fraco")
                .with_property("text", PropertyValue::String("nota".into()))
                .with_property(
                    "foreground",
                    PropertyValue::Color(aether_core::Color::rgb(0.72, 0.72, 0.74)),
                ),
            20.0,
            230.0,
        );
        docs[0].1.root.children.push(fraco);
        let rel = conferir(&projeto(), &docs);
        assert!(
            achado(&rel, "contraste-baixo").is_some(),
            "o auditor tem de ver: {}",
            rel.texto()
        );
        let repetidos: Vec<&Achado> = rel
            .achados
            .iter()
            .filter(|a| a.codigo == "letra-ilegivel-no-estado")
            .collect();
        assert!(repetidos.is_empty(), "a sonda repetiu: {repetidos:?}");
    }
    #[test]
    fn a_conta_do_cursor_bate_com_o_que_a_tela_mostra() {
        assert_eq!(
            depois_esperado(CursorOp::Proximo, Some((1, 3))),
            Some((2, 3))
        );
        assert_eq!(
            depois_esperado(CursorOp::Proximo, Some((3, 3))),
            Some((3, 3)),
            "na última linha o próximo não passa da última"
        );
        assert_eq!(
            depois_esperado(CursorOp::Anterior, Some((1, 3))),
            Some((1, 3))
        );
        assert_eq!(
            depois_esperado(CursorOp::Primeiro, Some((3, 3))),
            Some((1, 3))
        );
        assert_eq!(
            depois_esperado(CursorOp::Ultimo, Some((1, 3))),
            Some((3, 3))
        );
        assert_eq!(
            depois_esperado(CursorOp::Acrescentar, Some((1, 3))),
            Some((4, 4))
        );
        assert_eq!(depois_esperado(CursorOp::Postar, Some((1, 3))), None);
        assert_eq!(depois_esperado(CursorOp::Proximo, None), None);
        assert_eq!(
            depois_esperado(CursorOp::Proximo, Some((0, 0))),
            None,
            "fonte sem registro não tem página a virar"
        );
    }

    #[test]
    fn uma_linha_soa_nao_e_falsa_alarma() {
        let docs = vec![tela(
            "Pedido",
            vec![com_acao(
                em(no(ComponentType::Button, "Prox"), 20.0, 20.0),
                "proximo_on_click",
                None,
                Some(aether_core::CursorAction::novo("pedido", CursorOp::Proximo)),
            )],
        )];
        let mut projeto = projeto();
        projeto.sources[0].linhas.truncate(1);
        let rel = conferir(&projeto, &docs);
        assert!(
            achado(&rel, "acao-nao-move-a-fonte").is_none(),
            "o cursor já estava no fim: {}",
            rel.texto()
        );
    }

    /// Projeto de verdade no disco: é o caminho do `aether-valida`, não o da memória.
    fn no_disco(nome: &str, docs: &[(String, DesignDocument)]) -> std::path::PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("aether-valida-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).expect("cria a pasta do projeto");
        let mut projeto = projeto();
        projeto.screens.clear();
        for (tela, doc) in docs {
            let arquivo = format!("{}.aether", tela.to_lowercase());
            projeto.screens.push(ScreenRef {
                name: tela.clone(),
                file: arquivo.clone(),
            });
            let ron = doc.to_ron().expect("serializa a tela");
            std::fs::write(pasta.join(&arquivo), ron).expect("escreve a tela");
        }
        let manifesto = pasta.join(format!("{nome}.aetherproj"));
        let ron = projeto.to_ron().expect("serializa o manifesto");
        std::fs::write(&manifesto, ron).expect("escreve o manifesto");
        manifesto
    }

    fn limpa(nome: &str) {
        let pasta =
            std::env::temp_dir().join(format!("aether-valida-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(pasta);
    }

    #[test]
    fn o_arquivo_bom_do_disco_roda_sem_apontar_nada() {
        let caminho = no_disco("bom", &docs_bons());
        let rel = arquivo(&caminho).expect("abre o projeto do disco");
        assert!(rel.esta_limpo(), "achados:\n{}", rel.texto());
        assert_eq!(
            rel.acoes.len(),
            3,
            "as três ações do disco entram: {}",
            rel.texto()
        );
        limpa("bom");
    }

    /// A tela está no manifesto mas o arquivo dela não chegou ao disco: a leitura estática
    /// não vê o buraco, a sonda vê — clicar não abre nada e o app fica mudo.
    #[test]
    fn o_arquivo_de_tela_ausente_bloqueia_na_sonda() {
        let docs = docs_bons();
        let manifesto = no_disco("ruim", &docs);
        let sumida = manifesto.parent().unwrap().join("cardapio.aether");
        std::fs::remove_file(&sumida).expect("some a tela do disco");
        let rel = arquivo(&manifesto).expect("abre o projeto do disco");
        assert!(!rel.pode_gerar(), "esperava bloqueio:\n{}", rel.texto());
        assert!(
            achado(&rel, "acao-nao-leva-a-tela").is_some(),
            "a sonda não rodou: {}",
            rel.texto()
        );
        limpa("ruim");
    }

    /// Uma tela solta não tem manifesto: o validador fica na leitura estática e não passa
    /// a sonda — sem projeto não há fontes nem telas para conferir.
    #[test]
    fn a_tela_solta_fica_na_leitura_estatica() {
        let docs = docs_bons();
        let manifesto = no_disco("solta", &docs[..1]);
        let tela = manifesto.parent().unwrap().join("pedido.aether");
        let rel = arquivo(&tela).expect("abre a tela solta");
        assert!(
            rel.acoes.iter().any(|a| a.componente == "Ir"),
            "o inventário veio: {}",
            rel.texto()
        );
        assert!(
            achado(&rel, "acao-nao-rodou").is_none(),
            "a sonda não roda em tela solta: {}",
            rel.texto()
        );
        limpa("solta");
    }

    #[test]
    fn o_arquivo_que_nao_existe_diz_onde_falhou() {
        let erro = arquivo(Path::new("nao-ha-essa-tela.aetherproj")).unwrap_err();
        assert!(
            erro.contains("nao-ha-essa-tela.aetherproj"),
            "o erro cita o caminho: {erro}"
        );
    }
}
