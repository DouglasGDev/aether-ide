//! Um componente entre o JSON do agente e o desenho: criar, mudar e descrever em uma linha.

use std::collections::HashSet;

use aether_core::{
    Color, ComponentNode, ComponentType, DesignDocument, Dimension, EventBinding, EventHandler,
    NavMode, NavTarget, PropertyValue, StyleResolver, parse_class_list, supported_events_for,
};
use aether_widgets::all_widget_defs;
use serde_json::{Map, Value};

/// O que a peça precisa saber de fora dela.
pub(super) struct Contexto<'a> {
    pub(super) telas: &'a [String],
    /// Os nomes já usados na tela: cada componente tem o seu.
    pub(super) usados: &'a mut HashSet<String>,
}

const CAMPOS: &[&str] = &[
    "tipo",
    "nome",
    "x",
    "y",
    "largura",
    "altura",
    "texto",
    "classes",
    "propriedades",
    "eventos",
    "ancoras",
    "visivel",
    "leitor",
    "filhos",
];

/// As propriedades que o app lê. Uma fora daqui seria guardada e nunca faria nada.
const PROPRIEDADES: &[&str] = &[
    "background",
    "caption",
    "checked",
    "enabled",
    "font_size",
    "foreground",
    "items",
    "label",
    "max",
    "min",
    "placeholder",
    "position",
    "selected",
    "text",
];

/// "Botão", "button" e "Button" são a mesma peça.
fn achatar(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            'á' | 'à' | 'ã' | 'â' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'õ' | 'ô' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            outra => outra,
        })
        .collect()
}

pub(super) fn chave(tipo: &ComponentType) -> String {
    match tipo {
        ComponentType::Custom(nome) => nome.clone(),
        outro => format!("{outro:?}"),
    }
}

/// A propriedade onde mora o texto que a pessoa lê.
pub(super) fn campo_do_texto(tipo: &ComponentType) -> Option<&'static str> {
    match tipo {
        ComponentType::Text
        | ComponentType::Memo
        | ComponentType::TextInput
        | ComponentType::CheckBox
        | ComponentType::RadioButton => Some("text"),
        ComponentType::Button | ComponentType::Switch => Some("label"),
        ComponentType::GroupBox | ComponentType::TabPage => Some("caption"),
        _ => None,
    }
}

/// Cria a peça e os filhos dela dentro de `espaco`, o tamanho de quem a recebe. Sem posição,
/// ela vai para baixo do que já está lá.
pub(super) fn criar(
    pedido: &Value,
    pai: &ComponentNode,
    espaco: (f32, f32),
    contexto: &mut Contexto<'_>,
) -> Result<ComponentNode, String> {
    let campos = pedido
        .as_object()
        .ok_or("cada componente é um objeto com \"tipo\"")?;
    let tipo = campos
        .get("tipo")
        .and_then(Value::as_str)
        .ok_or("falta o \"tipo\" do componente")?;
    let alvo = achatar(tipo);
    let defs = all_widget_defs();
    let def = defs
        .iter()
        .find(|def| {
            achatar(&chave(&def.component_type)) == alvo || achatar(def.display_name) == alvo
        })
        .ok_or_else(|| {
            let nomes: Vec<String> = defs.iter().map(|d| chave(&d.component_type)).collect();
            format!("não existe o tipo \"{tipo}\". Tipos: {}", nomes.join(", "))
        })?;
    if !pai.component_type.accepts_children() {
        return Err(format!(
            "{} não recebe filhos; use Container, GroupBox, ScrollView ou TabPage",
            rotulo(pai)
        ));
    }
    if !pai.component_type.aceita_como_filho(&def.component_type) {
        return Err("TabPage só cabe em PageControl, e PageControl só recebe TabPage".into());
    }

    let mut no = def.create_node();
    no.name = None;
    let filhos = campos.get("filhos").and_then(Value::as_array);
    if filhos.is_some() {
        no.children.clear();
    }
    let margem = if espaco.0 >= 300.0 { 24.0 } else { 8.0 };
    if !pai.layout.flex && !no.component_type.is_tab_page() {
        no.layout.x = margem;
        no.layout.y = embaixo(pai, espaco).map_or(margem, |fim| fim + 12.0);
        let sobra = espaco.0 - 2.0 * margem;
        if let Dimension::Px(largura) = no.layout.width
            && sobra > 0.0
            && largura > sobra
        {
            no.layout.width = Dimension::Px(sobra);
        }
    }
    if no.component_type.is_tab_page() {
        let (y, largura, altura) = aether_core::caixa_da_pagina(espaco.0, espaco.1, 1.0, 1.0);
        (no.layout.x, no.layout.y) = (1.0, y);
        no.layout.width = Dimension::Px(largura);
        no.layout.height = Dimension::Px(altura);
    }
    if !campos.contains_key("nome") {
        no.name = Some(nome_livre(&chave(&no.component_type), contexto.usados));
    }
    for filho in &mut no.children {
        filho.name = Some(nome_livre(&chave(&filho.component_type), contexto.usados));
    }
    mudar(&mut no, campos, contexto)?;
    if let Some(filhos) = filhos {
        let dentro = aether_core::effective_size(&no, espaco);
        for filho in filhos {
            let novo = criar(filho, &no, dentro, contexto)
                .map_err(|erro| format!("em {}: {erro}", rotulo(&no)))?;
            no.children.push(novo);
        }
    }
    Ok(no)
}

/// Aplica só o que veio no pedido; o resto da peça fica como estava.
pub(super) fn mudar(
    no: &mut ComponentNode,
    campos: &Map<String, Value>,
    contexto: &mut Contexto<'_>,
) -> Result<(), String> {
    if let Some(estranho) = campos.keys().find(|c| !CAMPOS.contains(&c.as_str())) {
        return Err(format!(
            "campo desconhecido \"{estranho}\". Campos: {}",
            CAMPOS.join(", ")
        ));
    }
    if let Some(nome) = campos.get("nome") {
        let nome = nome.as_str().ok_or("\"nome\" é um texto")?.trim();
        if !aether_core::valid_ident(nome) {
            return Err(format!(
                "nome inválido \"{nome}\": use letras, números e _, começando por letra"
            ));
        }
        if no.name.as_deref() != Some(nome) {
            if contexto.usados.contains(nome) {
                return Err(format!("já existe um componente chamado {nome} nesta tela"));
            }
            if let Some(antigo) = no.name.replace(nome.to_string()) {
                contexto.usados.remove(&antigo);
            }
            contexto.usados.insert(nome.to_string());
        }
    }
    if let Some(x) = numero(campos, "x")? {
        no.layout.x = x;
    }
    if let Some(y) = numero(campos, "y")? {
        no.layout.y = y;
    }
    if let Some(valor) = campos.get("largura") {
        no.layout.width = medida(valor, "largura")?;
    }
    if let Some(valor) = campos.get("altura") {
        no.layout.height = medida(valor, "altura")?;
    }
    if let Some(texto) = campos.get("texto") {
        let texto = texto.as_str().ok_or("\"texto\" é um texto")?;
        let propriedade = campo_do_texto(&no.component_type).ok_or_else(|| {
            format!(
                "{} não mostra um texto próprio; veja as propriedades dele no app_catalogo",
                chave(&no.component_type)
            )
        })?;
        no.properties
            .set(propriedade, PropertyValue::String(texto.into()));
    }
    if let Some(classes) = campos.get("classes") {
        no.classes = match classes {
            Value::String(texto) => parse_class_list(texto),
            Value::Array(lista) => lista
                .iter()
                .filter_map(Value::as_str)
                .flat_map(parse_class_list)
                .collect(),
            _ => return Err("\"classes\" é um texto como \"btn-primary w-full\"".into()),
        };
    }
    if let Some(propriedades) = campos.get("propriedades") {
        let propriedades = propriedades
            .as_object()
            .ok_or("\"propriedades\" é um objeto")?;
        for (nome, valor) in propriedades {
            if !PROPRIEDADES.contains(&nome.as_str()) && no.properties.get(nome).is_none() {
                return Err(format!(
                    "propriedade desconhecida \"{nome}\". Existem: {}",
                    PROPRIEDADES.join(", ")
                ));
            }
            if valor.is_null() {
                no.properties.remove(nome);
                continue;
            }
            let valor = propriedade(nome, valor)?;
            // Trocar o tipo de uma propriedade que já existe faria o componente ignorá-la.
            if let Some(antes) = no.properties.get(nome)
                && std::mem::discriminant(antes) != std::mem::discriminant(&valor)
            {
                return Err(format!(
                    "a propriedade \"{nome}\" é de outro tipo: {antes:?}"
                ));
            }
            no.properties.set(nome, valor);
        }
    }
    if let Some(ancoras) = campos.get("ancoras") {
        let lados = ancoras.as_array().ok_or("\"ancoras\" é uma lista")?;
        let mut novas = aether_core::Anchors::default();
        for lado in lados {
            match lado.as_str().map(achatar).as_deref() {
                Some("esquerda") => novas.left = true,
                Some("direita") => novas.right = true,
                Some("cima" | "topo") => novas.top = true,
                Some("baixo") => novas.bottom = true,
                _ => return Err("âncoras: esquerda, direita, cima, baixo".into()),
            }
        }
        no.anchors = novas;
    }
    if let Some(visivel) = campos.get("visivel") {
        no.visible = visivel.as_bool().ok_or("\"visivel\" é true ou false")?;
    }
    if let Some(leitor) = campos.get("leitor") {
        no.accessible_name = leitor
            .as_str()
            .filter(|texto| !texto.trim().is_empty())
            .map(str::to_string);
    }
    if let Some(eventos) = campos.get("eventos") {
        for evento in eventos.as_array().ok_or("\"eventos\" é uma lista")? {
            ligar(no, evento, contexto.telas)?;
        }
    }
    Ok(())
}

/// Um evento por nome: o pedido novo toma o lugar do que havia, e sem ação nenhuma desliga.
fn ligar(no: &mut ComponentNode, pedido: &Value, telas: &[String]) -> Result<(), String> {
    let aceitos = supported_events_for(&chave(&no.component_type));
    let nome = match pedido.get("evento").and_then(Value::as_str) {
        Some(nome) => *aceitos
            .iter()
            .find(|aceito| achatar(aceito) == achatar(nome))
            .ok_or_else(|| {
                format!(
                    "{} não tem o evento \"{nome}\". Eventos: {}",
                    chave(&no.component_type),
                    aceitos.join(", ")
                )
            })?,
        // Deslizar nunca é o principal: é um gesto que se escolhe de propósito.
        None => aceitos
            .first()
            .filter(|evento| !evento.starts_with("onSwipe"))
            .ok_or_else(|| format!("{} não tem eventos", chave(&no.component_type)))?,
    };
    let funcao = pedido
        .get("funcao")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !funcao.is_empty() && !aether_core::valid_ident(funcao) {
        return Err(format!(
            "\"{funcao}\" não serve como nome de função: use letras, números e _"
        ));
    }
    let voltar = pedido.get("voltar").and_then(Value::as_bool) == Some(true);
    let nav = match pedido.get("ir_para").and_then(Value::as_str) {
        _ if voltar => Some(NavTarget::back()),
        None => None,
        Some(tela) => {
            let tela = telas
                .iter()
                .find(|existente| existente.eq_ignore_ascii_case(tela))
                .ok_or_else(|| {
                    format!("não existe a tela \"{tela}\". Telas: {}", telas.join(", "))
                })?;
            let trocar = pedido.get("trocar").and_then(Value::as_bool) == Some(true);
            let modo = if trocar {
                NavMode::Replace
            } else {
                NavMode::Push
            };
            Some(NavTarget::to(tela, modo))
        }
    };
    no.events.retain(|ligado| ligado.event_name != nome);
    if funcao.is_empty() && nav.is_none() {
        return Ok(());
    }
    // Só navegar também tem função no app: a IDE a chama pelo nome do componente.
    let funcao = if funcao.is_empty() {
        aether_codegen::sugestao(&rotulo(no), nome, &[])
    } else {
        funcao.to_string()
    };
    let mut ligacao = EventBinding::new(no.id, nome, EventHandler::CallFunction(funcao));
    ligacao.nav = nav;
    no.events.push(ligacao);
    Ok(())
}

fn numero(campos: &Map<String, Value>, nome: &str) -> Result<Option<f32>, String> {
    match campos.get(nome) {
        None => Ok(None),
        Some(valor) => valor
            .as_f64()
            .map(|numero| Some(numero as f32))
            .ok_or_else(|| format!("\"{nome}\" é um número")),
    }
}

fn medida(valor: &Value, nome: &str) -> Result<Dimension, String> {
    let erro = || format!("\"{nome}\" é um número de pixels, \"50%\" ou \"auto\"");
    let medida = match valor {
        Value::Number(numero) => Dimension::Px(numero.as_f64().ok_or_else(erro)? as f32),
        Value::String(texto) if texto.trim().eq_ignore_ascii_case("auto") => Dimension::Auto,
        Value::String(texto) => match texto.trim().strip_suffix('%') {
            Some(parte) => Dimension::Percent(parte.trim().parse().map_err(|_| erro())?),
            None => {
                let puro = texto.trim().trim_end_matches("px").trim();
                Dimension::Px(puro.parse().map_err(|_| erro())?)
            }
        },
        _ => return Err(erro()),
    };
    match medida {
        Dimension::Px(valor) | Dimension::Percent(valor) if !valor.is_finite() || valor <= 0.0 => {
            Err(format!("\"{nome}\" precisa ser maior que zero"))
        }
        boa => Ok(boa),
    }
}

fn propriedade(nome: &str, valor: &Value) -> Result<PropertyValue, String> {
    Ok(match valor {
        Value::String(texto) if matches!(nome, "background" | "foreground") => {
            let cor = Color::from_hex(texto)
                .ok_or_else(|| format!("\"{nome}\" é uma cor como #2563eb"))?;
            PropertyValue::Color(cor)
        }
        Value::String(texto) => PropertyValue::String(texto.clone()),
        Value::Number(numero) => PropertyValue::Number(numero.as_f64().unwrap_or_default()),
        Value::Bool(logico) => PropertyValue::Boolean(*logico),
        // As listas do desenho são linhas de um texto.
        Value::Array(itens) if itens.iter().all(Value::is_string) => {
            let linhas: Vec<&str> = itens.iter().filter_map(Value::as_str).collect();
            PropertyValue::String(linhas.join("\n"))
        }
        _ => return Err(format!("não sei guardar o valor de \"{nome}\"")),
    })
}

/// `Botao`, `Botao2`, `Botao3`, …
pub(super) fn nome_livre(base: &str, usados: &mut HashSet<String>) -> String {
    let nome = (1..)
        .map(|n| format!("{base}{n}"))
        .find(|nome| !usados.contains(nome))
        .expect("sempre há um número livre");
    usados.insert(nome.clone());
    nome
}

pub(super) fn nomes(no: &ComponentNode, out: &mut HashSet<String>) {
    for filho in &no.children {
        out.extend(filho.name.clone());
        nomes(filho, out);
    }
}

/// Onde termina o último filho, na vertical.
fn embaixo(pai: &ComponentNode, espaco: (f32, f32)) -> Option<f32> {
    pai.children
        .iter()
        .map(|filho| filho.layout.y + aether_core::effective_size(filho, espaco).1)
        .reduce(f32::max)
}

/// O nome para chamar a peça de volta: o dela, ou `#id`.
pub(super) fn rotulo(no: &ComponentNode) -> String {
    match no.name.as_deref().filter(|nome| !nome.trim().is_empty()) {
        Some(nome) => nome.to_string(),
        None => format!("#{}", no.id.0),
    }
}

/// O texto que uma pessoa leria na peça, para os recados.
fn valor(valor: &PropertyValue) -> String {
    match valor {
        PropertyValue::String(texto) => format!("{:?}", encurtar(texto, 120)),
        PropertyValue::Number(numero) => numero.to_string(),
        PropertyValue::Boolean(logico) => logico.to_string(),
        PropertyValue::Color(cor) => cor.to_hex(),
        PropertyValue::Dimension(medida) => tamanho(medida),
        PropertyValue::Enum(_, nome) | PropertyValue::Expression(nome) => nome.clone(),
    }
}

fn encurtar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        return texto.to_string();
    }
    texto.chars().take(maximo).chain(['…']).collect()
}

fn tamanho(medida: &Dimension) -> String {
    match medida {
        Dimension::Px(valor) => valor.to_string(),
        Dimension::Percent(valor) => format!("{valor}%"),
        Dimension::Auto => "auto".into(),
    }
}

/// A peça em uma linha e os filhos recuados: é o que o agente lê no lugar do arquivo.
pub(super) fn descrever(no: &ComponentNode, nivel: usize, out: &mut String) {
    use std::fmt::Write as _;
    let recuo = "  ".repeat(nivel);
    let _ = write!(
        out,
        "{recuo}{} ({}) x={} y={} {}x{}",
        rotulo(no),
        chave(&no.component_type),
        no.layout.x,
        no.layout.y,
        tamanho(&no.layout.width),
        tamanho(&no.layout.height),
    );
    if !no.classes.is_empty() {
        let _ = write!(out, " classes=\"{}\"", no.classes.join(" "));
    }
    let mut propriedades: Vec<_> = no.properties.iter().collect();
    propriedades.sort_by(|a, b| a.0.cmp(b.0));
    for (nome, conteudo) in propriedades {
        let _ = write!(out, " {nome}={}", valor(conteudo));
    }
    if let Some(ligacao) = &no.data_bind {
        let _ = write!(out, " dados={}.{}", ligacao.fonte, ligacao.campo);
    }
    if !no.visible {
        out.push_str(" invisível");
    }
    for evento in &no.events {
        let _ = write!(out, " {}→", evento.event_name);
        match &evento.handler {
            EventHandler::CallFunction(funcao) if !funcao.is_empty() => {
                let _ = write!(out, "{funcao}()");
            }
            EventHandler::CallFunction(_) => {}
            EventHandler::RustCode(_) => out.push_str("código"),
            EventHandler::SetProperty(alvo, nome, _) => {
                let _ = write!(out, "muda #{}.{nome}", alvo.0);
            }
        }
        if let Some(nav) = &evento.nav {
            let _ = write!(out, "[{}]", nav.resumo());
        }
    }
    out.push('\n');
    for filho in &no.children {
        descrever(filho, nivel + 1, out);
    }
}

/// O que o olho pegaria e a auditoria não mede: peça fora da caixa e irmãs sobrepostas.
/// O que o app usa quando a medida é "auto".
const LARGURA_AUTO: f32 = 120.0;
const ALTURA_AUTO: f32 = 40.0;

/// O texto que não cabe na própria caixa sai cortado, e só quem olha a tela percebe. A conta é
/// pela letra média: serve para avisar, não para desenhar.
pub(super) fn conferir_texto(doc: &DesignDocument, tela: (f32, f32), out: &mut Vec<String>) {
    let estilos = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
    fn varrer(
        no: &ComponentNode,
        espaco: (f32, f32),
        estilos: &StyleResolver<'_>,
        out: &mut Vec<String>,
    ) {
        for filho in no.children.iter().filter(|filho| filho.visible) {
            let (l, a) = aether_core::effective_size(filho, espaco);
            let largura = if l > 0.0 { l } else { LARGURA_AUTO };
            let altura = if a > 0.0 { a } else { ALTURA_AUTO };
            let folga = match filho.component_type {
                ComponentType::Text => Some(0.0),
                ComponentType::Button => Some(16.0),
                _ => None,
            };
            let texto =
                ["text", "label"]
                    .iter()
                    .find_map(|nome| match filho.properties.get(nome) {
                        Some(PropertyValue::String(texto)) => Some(texto.as_str()),
                        _ => None,
                    });
            if let (Some(folga), Some(texto)) = (folga, texto) {
                let letra = estilos.resolve_node(filho).state.base.font_size;
                let maior = texto.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
                let pede = maior * letra * 0.46 + folga;
                let cabem = (altura / (letra * 1.2)).floor().max(1.0);
                if pede > largura * cabem * 1.05 {
                    out.push(format!(
                        "o texto de {} não cabe em {largura}x{altura}: dê largura {:.0} ou mais, \
                         ou altura para mais linhas",
                        rotulo(filho),
                        (pede / 10.0).ceil() * 10.0
                    ));
                }
            }
            varrer(filho, (largura, altura), estilos, out);
        }
    }
    varrer(&doc.root, tela, &estilos, out);
}

pub(super) fn conferir_lugar(no: &ComponentNode, espaco: (f32, f32), out: &mut Vec<String>) {
    let rola = matches!(
        no.component_type,
        ComponentType::ScrollView | ComponentType::ListView
    );
    let caixas: Vec<_> = no
        .children
        .iter()
        .filter(|filho| filho.visible && !filho.component_type.is_tab_page())
        .map(|filho| {
            let (l, a) = aether_core::effective_size(filho, espaco);
            (filho, filho.layout.x, filho.layout.y, l, a)
        })
        .collect();
    if !no.layout.flex {
        for (casa, (filho, x, y, l, a)) in caixas.iter().enumerate() {
            let vaza =
                *x < 0.0 || *y < 0.0 || x + l > espaco.0 + 0.5 || (!rola && y + a > espaco.1 + 0.5);
            if vaza && espaco.0 > 0.0 && espaco.1 > 0.0 {
                out.push(format!(
                    "{} sai da caixa de {}x{} onde está",
                    rotulo(filho),
                    espaco.0,
                    espaco.1
                ));
            }
            for (outro, ox, oy, ol, oa) in &caixas[casa + 1..] {
                // Um painel atrás de outras peças é desenho; duas peças soltas, não.
                let painel = [filho, outro]
                    .iter()
                    .any(|peca| peca.component_type.accepts_children());
                let cobre =
                    x + 1.0 < ox + ol && ox + 1.0 < x + l && y + 1.0 < oy + oa && oy + 1.0 < y + a;
                if cobre && !painel {
                    out.push(format!(
                        "{} e {} se sobrepõem",
                        rotulo(filho),
                        rotulo(outro)
                    ));
                }
            }
        }
    }
    for (filho, _, _, l, a) in caixas {
        conferir_lugar(filho, (l, a), out);
    }
    for aba in no
        .children
        .iter()
        .filter(|f| f.component_type.is_tab_page())
    {
        conferir_lugar(aba, aether_core::effective_size(aba, espaco), out);
    }
}
