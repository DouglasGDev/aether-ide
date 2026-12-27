//! As ferramentas que o agente vê. Poucas e grandes: ler, montar, mudar, conferir e gerar.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use aether_core::{AppProject, ComponentNode, DesignDocument, NavMode, ThemeMode, temas_prontos};
use serde_json::{Map, Value, json};

use super::peca::{self, Contexto};
use super::previa::Previa;
use super::projeto::{Aberto, arquivo_livre, tela_nova};
use super::{Resposta, catalogo, codigo};

/// Além disto o recado cansa mais do que ajuda.
const MAIOR_LISTA_DE_AVISOS: usize = 12;
const MAIS_COMPONENTES: usize = 200;

/// O que atravessa as chamadas: o projeto combinado na abertura e as prévias no ar.
pub(super) struct Mesa {
    padrao: Option<PathBuf>,
    previas: HashMap<PathBuf, Previa>,
}

fn campo(tipo: &str, descricao: &str) -> Value {
    json!({ "type": tipo, "description": descricao })
}

fn projeto() -> Value {
    campo(
        "string",
        "Caminho do .aetherproj. Dispensável quando já há um projeto aberto.",
    )
}

fn evento() -> Value {
    json!({
        "type": "object",
        "description": "O que acontece num gesto. Sem funcao, ir_para nem voltar, desliga o evento.",
        "properties": {
            "evento": campo("string", "onClick, onChange… Sem ele, o principal do componente."),
            "funcao": campo("string", "Função do src/handlers.rs a chamar."),
            "ir_para": campo("string", "Tela que abre."),
            "trocar": campo("boolean", "true troca a tela em vez de empilhar (sem volta)."),
            "voltar": campo("boolean", "true volta para a tela anterior."),
        },
    })
}

/// Os campos de uma peça, os mesmos para criar e para mudar.
fn campos_da_peca() -> Map<String, Value> {
    let Value::Object(campos) = json!({
        "nome": campo("string", "Nome único na tela, sem espaços. Ex.: BotaoSalvar"),
        "x": campo("number", "Distância da esquerda de quem contém, em px."),
        "y": campo("number", "Distância do topo de quem contém, em px."),
        "largura": {
            "type": ["number", "string"],
            "description": "px ou \"50%\". O texto não a aumenta: \"auto\" são 120 px.",
        },
        "altura": {
            "type": ["number", "string"],
            "description": "px ou \"50%\". \"auto\" são 40 px.",
        },
        "texto": campo("string", "O texto que a pessoa lê no componente."),
        "classes": campo("string", "Classes de estilo, trocando as atuais. Ex.: btn-primary"),
        "propriedades": campo("object", "Outras propriedades (app_catalogo). null apaga."),
        "eventos": { "type": "array", "items": evento() },
        "ancoras": {
            "type": "array",
            "items": { "type": "string", "enum": ["esquerda", "direita", "cima", "baixo"] },
            "description": "Bordas que a peça acompanha quando a tela muda de tamanho.",
        },
        "visivel": campo("boolean", "false esconde."),
        "leitor": campo("string", "O que o leitor de tela fala."),
    }) else {
        unreachable!("o literal é um objeto");
    };
    campos
}

/// Os nomes, para recusar o que não existe sem montar os esquemas.
const NOMES: &[&str] = &[
    "app_ver",
    "app_catalogo",
    "app_criar",
    "app_tela",
    "app_adicionar",
    "app_alterar",
    "app_apagar",
    "app_codigo",
    "app_conferir",
    "app_gerar",
    "app_previa",
];

pub(super) fn existe(nome: &str) -> bool {
    NOMES.contains(&nome)
}

pub(super) fn lista() -> Vec<Value> {
    let ferramenta = |nome: &str,
                      titulo: &str,
                      descricao: &str,
                      le: bool,
                      apaga: bool,
                      props: Value,
                      obrigatorios: &[&str]| {
        json!({
            "name": nome,
            "title": titulo,
            "description": descricao,
            "inputSchema": { "type": "object", "properties": props, "required": obrigatorios },
            "annotations": {
                "title": titulo, "readOnlyHint": le, "destructiveHint": apaga,
                "openWorldHint": false,
            },
        })
    };
    let mut peca = campos_da_peca();
    peca.insert(
        "tipo".into(),
        campo(
            "string",
            "Text, Button, TextInput, Container… (app_catalogo)",
        ),
    );
    peca.insert(
        "filhos".into(),
        json!({ "type": "array", "items": { "type": "object" },
                "description": "Componentes dentro deste, no mesmo formato." }),
    );
    let mut alterar = campos_da_peca();
    alterar.insert("projeto".into(), projeto());
    alterar.insert("tela".into(), campo("string", "Nome da tela."));
    alterar.insert(
        "componente".into(),
        campo("string", "Nome atual do componente, ou #id."),
    );
    vec![
        ferramenta(
            "app_ver",
            "Ver o app",
            "Mostra o app de celular: telas, tela inicial e fontes de dados. Com \"tela\", lista \
             os componentes dela com posição, estilo e ações. Também lê a lógica dos botões.",
            true,
            false,
            json!({
                "projeto": projeto(),
                "tela": campo("string", "Nome da tela a detalhar."),
                "codigo": campo(
                    "boolean",
                    "true lista as funções do app e o que o código delas pode fazer.",
                ),
                "funcao": campo("string", "Mostra o código desta função."),
            }),
            &[],
        ),
        ferramenta(
            "app_catalogo",
            "Ver componentes disponíveis",
            "Lista os tipos de componente, propriedades, eventos, classes de estilo e temas.",
            true,
            false,
            json!({}),
            &[],
        ),
        ferramenta(
            "app_criar",
            "Criar app",
            "Cria um app de celular novo, com uma tela vazia, e passa a trabalhar nele.",
            false,
            false,
            json!({
                "pasta": campo("string", "Pasta onde o projeto nasce."),
                "nome": campo("string", "Nome do app."),
            }),
            &["pasta", "nome"],
        ),
        ferramenta(
            "app_tela",
            "Criar ou ajustar tela",
            "Cria uma tela, troca o nome dela, escolhe a inicial ou muda a aparência (tema e modo \
             claro ou escuro). Sem \"tela\", a aparência vale para o app inteiro.",
            false,
            false,
            json!({
                "projeto": projeto(),
                "acao": { "type": "string", "enum": ["criar", "renomear", "inicial", "aparencia"] },
                "tela": campo("string", "Nome da tela."),
                "novo_nome": campo("string", "Para renomear."),
                "tema": campo("string", "Um dos temas do app_catalogo."),
                "modo": { "type": "string", "enum": ["claro", "escuro"] },
            }),
            &["acao"],
        ),
        ferramenta(
            "app_adicionar",
            "Adicionar componentes",
            "Põe componentes numa tela, de uma vez, com filhos se houver. Sem x e y, cada um vai \
             para baixo do anterior.",
            false,
            false,
            json!({
                "projeto": projeto(),
                "tela": campo("string", "Nome da tela."),
                "dentro_de": campo("string", "Componente que recebe; sem ele, a própria tela."),
                "componentes": {
                    "type": "array",
                    "items": { "type": "object", "properties": peca, "required": ["tipo"] },
                },
            }),
            &["tela", "componentes"],
        ),
        ferramenta(
            "app_alterar",
            "Alterar componente",
            "Muda só os campos enviados de um componente: texto, posição, tamanho, estilo, \
             propriedades ou ações.",
            false,
            false,
            Value::Object(alterar),
            &["tela", "componente"],
        ),
        ferramenta(
            "app_apagar",
            "Apagar componente ou tela",
            "Apaga um componente com tudo dentro dele. Sem \"componente\", tira a tela do \
             projeto; o arquivo dela continua na pasta.",
            false,
            true,
            json!({
                "projeto": projeto(),
                "tela": campo("string", "Nome da tela."),
                "componente": campo("string", "Nome do componente, ou #id."),
            }),
            &["tela"],
        ),
        ferramenta(
            "app_codigo",
            "Escrever a lógica",
            "Grava uma função do src/handlers.rs, a lógica dos botões, e deixa o resto do arquivo \
             como está. Leia antes com app_ver (codigo ou funcao).",
            false,
            false,
            json!({
                "projeto": projeto(),
                "funcao": campo("string", "Nome da função. Ex.: salvar_pedido"),
                "codigo": campo(
                    "string",
                    "A função inteira (pub fn nome(app: &mut App) {…}) ou só o corpo dela.",
                ),
            }),
            &["funcao", "codigo"],
        ),
        ferramenta(
            "app_conferir",
            "Conferir o app",
            "Roda o app sem janela, aciona cada ação e aponta o que bloqueia: tela que não abre, \
             texto ilegível, componente fora do lugar.",
            true,
            false,
            json!({ "projeto": projeto() }),
            &[],
        ),
        ferramenta(
            "app_gerar",
            "Gerar o código do app",
            "Escreve o projeto Rust do app ao lado do desenho. O src/handlers.rs, onde mora a \
             lógica, é mantido e só ganha as funções que faltam.",
            false,
            false,
            json!({ "projeto": projeto() }),
            &[],
        ),
        ferramenta(
            "app_previa",
            "Abrir a prévia",
            "Abre o app desenhado num endereço desta máquina, para ver e tocar no navegador. A \
             prévia acompanha cada mudança; o código Rust não roda nela.",
            true,
            false,
            json!({ "projeto": projeto(), "tela": campo("string", "Tela a mostrar.") }),
            &[],
        ),
    ]
}

fn texto<'a>(argumentos: &'a Value, nome: &str) -> Option<&'a str> {
    argumentos
        .get(nome)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|texto| !texto.is_empty())
}

fn exigir<'a>(argumentos: &'a Value, nome: &str) -> Result<&'a str, String> {
    texto(argumentos, nome).ok_or_else(|| format!("falta \"{nome}\""))
}

/// Pelo nome, como o agente leu, ou por `#id` para a peça sem nome.
fn achar(no: &ComponentNode, pedido: &str) -> Option<aether_core::ComponentId> {
    fn varrer(
        no: &ComponentNode,
        serve: &dyn Fn(&ComponentNode) -> bool,
    ) -> Option<aether_core::ComponentId> {
        no.children.iter().find_map(|filho| {
            serve(filho)
                .then_some(filho.id)
                .or_else(|| varrer(filho, serve))
        })
    }
    if let Some(numero) = pedido.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
        return varrer(no, &|peca| peca.id.0 == numero);
    }
    varrer(no, &|peca| peca.name.as_deref() == Some(pedido)).or_else(|| {
        let baixo = pedido.to_lowercase();
        varrer(no, &|peca| {
            peca.name
                .as_deref()
                .is_some_and(|nome| nome.to_lowercase() == baixo)
        })
    })
}

fn exigir_peca(doc: &DesignDocument, pedido: &str) -> Result<aether_core::ComponentId, String> {
    achar(&doc.root, pedido).ok_or_else(|| {
        let mut nomes = HashSet::new();
        peca::nomes(&doc.root, &mut nomes);
        let mut nomes: Vec<String> = nomes.into_iter().collect();
        nomes.sort();
        nomes.truncate(40);
        format!(
            "não existe \"{pedido}\" na tela {}. Componentes: {}",
            doc.name,
            if nomes.is_empty() {
                "nenhum".to_string()
            } else {
                nomes.join(", ")
            }
        )
    })
}

/// O tamanho de um componente dentro da tela, somando as porcentagens do caminho até ele.
fn espaco_de(
    no: &ComponentNode,
    alvo: aether_core::ComponentId,
    tamanho: (f32, f32),
) -> Option<(f32, f32)> {
    if no.id == alvo {
        return Some(tamanho);
    }
    no.children
        .iter()
        .find_map(|filho| espaco_de(filho, alvo, aether_core::effective_size(filho, tamanho)))
}

fn tamanho_da_tela(doc: &DesignDocument) -> (f32, f32) {
    (doc.metadata.target_width, doc.metadata.target_height)
}

fn avisos_de_lugar(doc: &DesignDocument) -> Vec<String> {
    let mut avisos = Vec::new();
    peca::conferir_lugar(&doc.root, tamanho_da_tela(doc), &mut avisos);
    peca::conferir_texto(doc, tamanho_da_tela(doc), &mut avisos);
    avisos
}

/// O que ficou errado na tela depois da mudança, para o agente corrigir sem ter de perguntar.
fn recado(aberto: &Aberto, tela: &str) -> String {
    let doc = aberto.tela(tela);
    let relatorio = aether_core::auditoria::auditar_com_projeto(doc, Some(&aberto.projeto));
    let mut linhas: Vec<String> = relatorio
        .achados
        .iter()
        .map(|achado| {
            format!(
                "[{}] {}: {}",
                achado.gravidade.rotulo(),
                achado.componente,
                achado.descricao
            )
        })
        .chain(
            avisos_de_lugar(doc)
                .into_iter()
                .map(|aviso| format!("[aviso] {aviso}")),
        )
        .collect();
    if linhas.is_empty() {
        return String::new();
    }
    let total = linhas.len();
    linhas.truncate(MAIOR_LISTA_DE_AVISOS);
    if total > linhas.len() {
        linhas.push(format!("e mais {}", total - linhas.len()));
    }
    format!("\nPara corrigir em {tela}:\n  {}\n", linhas.join("\n  "))
}

impl Mesa {
    pub(super) fn nova(padrao: Option<PathBuf>) -> Self {
        Self {
            padrao: padrao.and_then(|caminho| std::path::absolute(caminho).ok()),
            previas: HashMap::new(),
        }
    }

    pub(super) fn executar(&mut self, nome: &str, pedido: &Value) -> Result<Resposta, String> {
        match nome {
            "app_ver" => self.ver(pedido),
            "app_catalogo" => Ok(catalogo::texto().into()),
            "app_criar" => self.criar(pedido),
            "app_tela" => self.tela(pedido),
            "app_adicionar" => self.adicionar(pedido),
            "app_alterar" => self.alterar(pedido),
            "app_apagar" => self.apagar(pedido),
            "app_codigo" => self.codigo(pedido),
            "app_conferir" => self.conferir(pedido),
            "app_gerar" => self.gerar(pedido),
            "app_previa" => self.previa(pedido),
            _ => Err(format!("ferramenta desconhecida: {nome}")),
        }
    }

    fn abrir(&self, pedido: &Value) -> Result<Aberto, String> {
        let caminho = match texto(pedido, "projeto") {
            Some(caminho) => std::path::absolute(caminho).map_err(|erro| erro.to_string())?,
            None => self.padrao.clone().ok_or(
                "nenhum projeto aberto: diga \"projeto\" (um .aetherproj) ou crie um com app_criar",
            )?,
        };
        Aberto::ler(&caminho)
    }

    fn ver(&self, pedido: &Value) -> Result<Resposta, String> {
        use std::fmt::Write as _;
        let aberto = self.abrir(pedido)?;
        if let Some(funcao) = texto(pedido, "funcao") {
            return Ok(codigo::ler(&aberto, funcao)?.into());
        }
        if pedido.get("codigo").and_then(Value::as_bool) == Some(true) {
            return Ok(codigo::listar(&aberto)?.into());
        }
        let mut out = String::new();
        if let Some(tela) = texto(pedido, "tela") {
            let tela = aberto.nome_da_tela(tela)?;
            let doc = aberto.tela(&tela);
            let (largura, altura) = tamanho_da_tela(doc);
            let _ = writeln!(out, "Tela {tela} — {largura}x{altura}");
            if doc.root.children.is_empty() {
                out.push_str("  (vazia)\n");
            }
            for filho in &doc.root.children {
                peca::descrever(filho, 1, &mut out);
            }
            out.push_str(&recado(&aberto, &tela));
            return Ok(out.into());
        }
        let projeto = &aberto.projeto;
        let _ = writeln!(out, "App {} — {}", projeto.name, aberto.caminho.display());
        for (nome, doc) in &aberto.telas {
            let inicial = if projeto.is_start(nome) {
                " (inicial)"
            } else {
                ""
            };
            let mut nomes = HashSet::new();
            peca::nomes(&doc.root, &mut nomes);
            let _ = writeln!(out, "  {nome}{inicial} · {} componentes", nomes.len());
        }
        for fonte in &projeto.sources {
            let colunas: Vec<&str> = fonte.campos.iter().map(|c| c.nome.as_str()).collect();
            let _ = writeln!(out, "  dados {} ({})", fonte.nome, colunas.join(", "));
        }
        let codigo = crate::app_dir_of(&projeto.name, aberto.pasta()).join("src/handlers.rs");
        if codigo.is_file() {
            let _ = writeln!(out, "  código: {}", codigo.display());
        } else {
            out.push_str("  código ainda não gerado (app_gerar)\n");
        }
        let telas: Vec<Value> = projeto
            .screens
            .iter()
            .map(|tela| json!({ "nome": tela.name, "arquivo": tela.file }))
            .collect();
        Ok(Resposta {
            texto: out,
            dados: Some(json!({
                "projeto": aberto.caminho, "nome": projeto.name, "inicial": projeto.start,
                "telas": telas,
            })),
        })
    }

    fn criar(&mut self, pedido: &Value) -> Result<Resposta, String> {
        let nome = exigir(pedido, "nome")?;
        let pasta = std::path::absolute(exigir(pedido, "pasta")?).map_err(|e| e.to_string())?;
        let projeto = AppProject::new(nome);
        let base = aether_codegen::snake_case(nome);
        let caminho = pasta.join(format!("{base}.aetherproj"));
        let tela = pasta.join(&projeto.screens[0].file);
        for arquivo in [&caminho, &tela] {
            if arquivo.exists() {
                return Err(format!(
                    "{} já existe; escolha outra pasta ou abra o projeto que está lá",
                    arquivo.display()
                ));
            }
        }
        std::fs::create_dir_all(&pasta).map_err(|erro| erro.to_string())?;
        let inicial = projeto.start.clone();
        let aberto = Aberto {
            caminho: caminho.clone(),
            telas: vec![(inicial.clone(), tela_nova(&inicial))],
            projeto,
            versoes: Vec::new(),
        };
        aberto.gravar_tela(&inicial)?;
        aberto.gravar_manifesto()?;
        self.padrao = Some(caminho.clone());
        Ok(Resposta {
            texto: format!(
                "App {nome} criado em {}, com a tela {inicial} vazia.",
                caminho.display()
            ),
            dados: Some(json!({ "projeto": caminho, "nome": nome })),
        })
    }

    fn tela(&self, pedido: &Value) -> Result<Resposta, String> {
        let mut aberto = self.abrir(pedido)?;
        match exigir(pedido, "acao")? {
            "criar" => {
                let nova = aberto.projeto.add_screen(exigir(pedido, "tela")?);
                // O projeto só conhece os próprios arquivos; o de uma tela removida continua
                // na pasta e não pode ser gravado por cima.
                let arquivo = arquivo_livre(aberto.pasta(), &nova.file)?;
                if let Some(ultima) = aberto.projeto.screens.last_mut() {
                    ultima.file = arquivo;
                }
                let mut doc = tela_nova(&nova.name);
                // A tela nova veste o que a inicial já veste.
                let modelo = aberto.tela(&aberto.projeto.start);
                doc.theme = modelo.theme.clone();
                doc.styles = modelo.styles.clone();
                doc.mode = modelo.mode;
                aberto.telas.push((nova.name.clone(), doc));
                aberto.gravar_tela(&nova.name)?;
                aberto.gravar_manifesto()?;
                Ok(format!("Tela {} criada, vazia.", nova.name).into())
            }
            "renomear" => {
                let antiga = aberto.nome_da_tela(exigir(pedido, "tela")?)?;
                let nova = aberto
                    .projeto
                    .rename_screen(&antiga, exigir(pedido, "novo_nome")?)
                    .map_err(|erro| erro.to_string())?;
                if nova == antiga {
                    return Ok(format!("{antiga} já é o nome da tela.").into());
                }
                let casa = aberto.projeto.index_of(&nova).ok_or("a tela sumiu")?;
                let arquivo = aberto.projeto.screens[casa].file.clone();
                aberto.projeto.screens[casa].file = arquivo_livre(aberto.pasta(), &arquivo)?;
                aberto.telas[casa].0.clone_from(&nova);
                aberto.telas[casa].1.name.clone_from(&nova);
                let mut mudadas = vec![nova.clone()];
                for (nome, doc) in &mut aberto.telas {
                    if seguir_nome(&mut doc.root, &antiga, &nova) && *nome != nova {
                        mudadas.push(nome.clone());
                    }
                }
                for tela in &mudadas {
                    aberto.gravar_tela(tela)?;
                }
                aberto.gravar_manifesto()?;
                Ok(format!("{antiga} agora é {nova}, e os botões que levam a ela também.").into())
            }
            "inicial" => {
                let tela = aberto.nome_da_tela(exigir(pedido, "tela")?)?;
                aberto
                    .projeto
                    .set_start(&tela)
                    .map_err(|erro| erro.to_string())?;
                aberto.gravar_manifesto()?;
                Ok(format!("O app abre em {tela}.").into())
            }
            "aparencia" => aparencia(&mut aberto, pedido),
            outra => Err(format!(
                "ação desconhecida \"{outra}\": criar, renomear, inicial ou aparencia"
            )),
        }
    }

    fn adicionar(&self, pedido: &Value) -> Result<Resposta, String> {
        let mut aberto = self.abrir(pedido)?;
        let tela = aberto.nome_da_tela(exigir(pedido, "tela")?)?;
        let componentes = pedido
            .get("componentes")
            .and_then(Value::as_array)
            .filter(|lista| !lista.is_empty())
            .ok_or("\"componentes\" é uma lista com pelo menos um item")?;
        if componentes.len() > MAIS_COMPONENTES {
            return Err(format!("no máximo {MAIS_COMPONENTES} componentes por vez"));
        }
        let telas: Vec<String> = aberto
            .projeto
            .screens
            .iter()
            .map(|t| t.name.clone())
            .collect();
        let doc = aberto.tela_mut(&tela);
        let tamanho = tamanho_da_tela(doc);
        let destino = match texto(pedido, "dentro_de") {
            Some(nome) => exigir_peca(doc, nome)?,
            None => doc.root.id,
        };
        let espaco = espaco_de(&doc.root, destino, tamanho).unwrap_or(tamanho);
        let mut usados = HashSet::new();
        peca::nomes(&doc.root, &mut usados);
        let mut contexto = Contexto {
            telas: &telas,
            usados: &mut usados,
        };
        let pai = doc.root.find_mut(destino).ok_or("o destino sumiu")?;
        let mut linhas = String::new();
        for componente in componentes {
            let novo = peca::criar(componente, pai, espaco, &mut contexto)?;
            peca::descrever(&novo, 1, &mut linhas);
            pai.children.push(novo);
        }
        aberto.gravar_tela(&tela)?;
        Ok(format!("Em {tela}:\n{linhas}{}", recado(&aberto, &tela)).into())
    }

    fn alterar(&self, pedido: &Value) -> Result<Resposta, String> {
        let mut aberto = self.abrir(pedido)?;
        let tela = aberto.nome_da_tela(exigir(pedido, "tela")?)?;
        let alvo = exigir(pedido, "componente")?;
        let mut campos = pedido.as_object().cloned().unwrap_or_default();
        for chave in ["projeto", "tela", "componente"] {
            campos.remove(chave);
        }
        if campos.is_empty() {
            return Err("diga o que mudar: texto, x, y, largura, classes, eventos…".into());
        }
        if campos.contains_key("tipo") || campos.contains_key("filhos") {
            return Err("tipo e filhos não mudam: apague e adicione de novo".into());
        }
        let telas: Vec<String> = aberto
            .projeto
            .screens
            .iter()
            .map(|t| t.name.clone())
            .collect();
        let doc = aberto.tela_mut(&tela);
        let id = exigir_peca(doc, alvo)?;
        let mut usados = HashSet::new();
        peca::nomes(&doc.root, &mut usados);
        let no = doc.root.find_mut(id).ok_or("o componente sumiu")?;
        peca::mudar(
            no,
            &campos,
            &mut Contexto {
                telas: &telas,
                usados: &mut usados,
            },
        )?;
        let mut linha = String::new();
        peca::descrever(no, 1, &mut linha);
        aberto.gravar_tela(&tela)?;
        Ok(format!("Em {tela}:\n{linha}{}", recado(&aberto, &tela)).into())
    }

    fn apagar(&self, pedido: &Value) -> Result<Resposta, String> {
        fn tirar(no: &mut ComponentNode, id: aether_core::ComponentId) -> bool {
            let antes = no.children.len();
            no.children.retain(|filho| filho.id != id);
            no.children.len() != antes || no.children.iter_mut().any(|filho| tirar(filho, id))
        }
        let mut aberto = self.abrir(pedido)?;
        let tela = aberto.nome_da_tela(exigir(pedido, "tela")?)?;
        // Um "componente" vazio ou de outro tipo não pode virar "apague a tela".
        if let Some(componente) = pedido.get("componente").filter(|c| !c.is_null()) {
            let componente = componente
                .as_str()
                .map(str::trim)
                .filter(|nome| !nome.is_empty())
                .ok_or("\"componente\" é o nome do componente a apagar")?;
            let doc = aberto.tela_mut(&tela);
            let id = exigir_peca(doc, componente)?;
            tirar(&mut doc.root, id);
            aberto.gravar_tela(&tela)?;
            return Ok(format!("{componente} apagado de {tela}.{}", recado(&aberto, &tela)).into());
        }
        let arquivo = aberto
            .projeto
            .file_of(&tela)
            .unwrap_or_default()
            .to_string();
        aberto
            .projeto
            .remove_screen(&tela)
            .map_err(|erro| erro.to_string())?;
        aberto.gravar_manifesto()?;
        let mut perdidos = Vec::new();
        for (nome, doc) in &aberto.telas {
            if *nome != tela
                && aether_core::nav_flows(doc)
                    .iter()
                    .any(|fluxo| fluxo.target.mode != NavMode::Back && fluxo.target.screen == tela)
            {
                perdidos.push(nome.clone());
            }
        }
        let aviso = if perdidos.is_empty() {
            String::new()
        } else {
            format!(
                " Ainda há botões que levam a ela em: {}.",
                perdidos.join(", ")
            )
        };
        Ok(format!("{tela} saiu do projeto; {arquivo} continua na pasta.{aviso}").into())
    }

    fn codigo(&self, pedido: &Value) -> Result<Resposta, String> {
        let aberto = self.abrir(pedido)?;
        let funcao = exigir(pedido, "funcao")?;
        // Sem aparar: o recuo da primeira linha é parte do código.
        let codigo = pedido
            .get("codigo")
            .and_then(Value::as_str)
            .filter(|codigo| !codigo.trim().is_empty())
            .ok_or("falta \"codigo\"")?;
        Ok(codigo::escrever(&aberto, funcao, codigo)?.into())
    }

    fn conferir(&self, pedido: &Value) -> Result<Resposta, String> {
        let aberto = self.abrir(pedido)?;
        let relatorio = aether_runtime::conferir(&aberto.projeto, &aberto.telas);
        let mut out = relatorio.texto();
        for (nome, doc) in &aberto.telas {
            for aviso in avisos_de_lugar(doc) {
                out.push_str(&format!("  [aviso] {nome}: {aviso}\n"));
            }
        }
        Ok(Resposta {
            texto: out,
            dados: Some(json!({
                "pode_gerar": relatorio.pode_gerar(),
                "bloqueios": relatorio.bloqueios().len(),
                "avisos": relatorio.avisos().len(),
            })),
        })
    }

    fn gerar(&self, pedido: &Value) -> Result<Resposta, String> {
        let aberto = self.abrir(pedido)?;
        let relatorio = aether_core::auditoria::auditar_projeto(&aberto.projeto, &aberto.telas);
        if !relatorio.pode_gerar() {
            return Err(format!("nada foi gerado.\n{}", relatorio.texto()));
        }
        let (mensagem, pasta) = crate::gerar_app(&aberto.caminho)?;
        let ide = std::env::current_exe().unwrap_or_else(|_| "aether-ide".into());
        Ok(Resposta {
            texto: format!(
                "{mensagem}\nLógica: {}\nCompilar: cargo check, nessa pasta. Rodar no computador: \
                 cargo run. APK: \"{}\" --apk \"{}\"",
                pasta.join("src").join("handlers.rs").display(),
                ide.display(),
                aberto.caminho.display(),
            ),
            dados: Some(json!({ "pasta": pasta })),
        })
    }

    fn previa(&mut self, pedido: &Value) -> Result<Resposta, String> {
        let aberto = self.abrir(pedido)?;
        let tela = match texto(pedido, "tela") {
            Some(tela) => Some(aberto.nome_da_tela(tela)?),
            None => None,
        };
        let caminho = aberto.caminho.clone();
        if !self.previas.contains_key(&caminho) {
            self.previas.insert(caminho.clone(), Previa::abrir(aberto)?);
        }
        let previa = &self.previas[&caminho];
        if let Some(tela) = tela {
            previa.mostrar(&tela);
        }
        Ok(Resposta {
            texto: format!("Prévia em {}", previa.endereco),
            dados: Some(json!({ "endereco": previa.endereco, "projeto": caminho })),
        })
    }
}

/// Os botões que levavam ao nome antigo passam a levar ao novo.
fn seguir_nome(no: &mut ComponentNode, antiga: &str, nova: &str) -> bool {
    let mut mudou = false;
    for evento in &mut no.events {
        if let Some(nav) = &mut evento.nav
            && nav.screen == antiga
        {
            nav.screen = nova.to_string();
            mudou = true;
        }
    }
    for filho in &mut no.children {
        mudou |= seguir_nome(filho, antiga, nova);
    }
    mudou
}

fn aparencia(aberto: &mut Aberto, pedido: &Value) -> Result<Resposta, String> {
    let tema = match texto(pedido, "tema") {
        Some(nome) => Some(
            temas_prontos()
                .iter()
                .find(|tema| tema.nome.to_lowercase() == nome.to_lowercase())
                .ok_or_else(|| {
                    let nomes: Vec<&str> = temas_prontos().iter().map(|t| t.nome).collect();
                    format!("não existe o tema \"{nome}\". Temas: {}", nomes.join(", "))
                })?,
        ),
        None => None,
    };
    let modo = match texto(pedido, "modo") {
        Some("claro") => Some(ThemeMode::Light),
        Some("escuro") => Some(ThemeMode::Dark),
        Some(outro) => return Err(format!("modo desconhecido \"{outro}\": claro ou escuro")),
        None => tema.map(|tema| tema.modo),
    };
    if tema.is_none() && modo.is_none() {
        return Err("diga o \"tema\" ou o \"modo\"".into());
    }
    let telas = match texto(pedido, "tela") {
        Some(tela) => vec![aberto.nome_da_tela(tela)?],
        None => aberto
            .projeto
            .screens
            .iter()
            .map(|t| t.name.clone())
            .collect(),
    };
    for tela in &telas {
        let doc = aberto.tela_mut(tela);
        if let Some(tema) = tema {
            doc.theme.aplicar(tema);
        }
        if let Some(modo) = modo {
            doc.mode = modo;
        }
        aberto.gravar_tela(tela)?;
    }
    let avisos: String = telas.iter().map(|tela| recado(aberto, tela)).collect();
    Ok(format!("Aparência aplicada em {}.{avisos}", telas.join(", ")).into())
}
