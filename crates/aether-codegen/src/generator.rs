use aether_core::{
    AlignItems, AppProject, ComponentId, ComponentNode, ComponentType, DesignDocument, Dimension,
    EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT, Edges, EventBinding, EventHandler, FlexDirection,
    JustifyContent, NavMode, PropertyValue, RUNTIME_EVENTS, supported_events_for,
};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone)]
pub struct CodegenConfig {
    /// Nome do crate gerado (snake_case).
    pub project_name: String,
    /// Caminho (a partir do projeto gerado) até o crate aether-runtime.
    pub runtime_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    pub path: String,
    pub content: String,
}

pub fn generate(
    doc: &DesignDocument,
    config: &CodegenConfig,
) -> Result<Vec<GeneratedFile>, String> {
    generate_com(doc, config, &HashSet::new())
}

/// Como [`generate`], sabendo quais funções o autor já escreveu no `handlers.rs`: elas
/// continuam ligadas pelo nome mesmo sem vínculo no desenho.
pub fn generate_com(
    doc: &DesignDocument,
    config: &CodegenConfig,
    escritas: &HashSet<String>,
) -> Result<Vec<GeneratedFile>, String> {
    doc.validate().map_err(|error| error.to_string())?;
    let stubs = handler_stubs(doc);
    let ui = build_ui_source(doc, escritas);
    let files = vec![
        GeneratedFile {
            path: "Cargo.toml".into(),
            content: cargo_toml(config, false, &[], cor_do_icone(doc), None),
        },
        GeneratedFile {
            path: "src/main.rs".into(),
            content: main_rs(&doc.name),
        },
        GeneratedFile {
            path: "src/android.rs".into(),
            content: android_rs(MODULOS_DE_UMA_TELA, &chamada_de_uma_tela(&doc.name)),
        },
        GeneratedFile {
            path: "src/ui.rs".into(),
            content: ui,
        },
        GeneratedFile {
            path: "src/theme.rs".into(),
            content: theme_source(doc),
        },
        GeneratedFile {
            path: "src/handlers.rs".into(),
            content: handlers_rs(&stubs, &origens_por_funcao(&crate::acoes::acoes(doc))),
        },
    ];
    Ok(files)
}

/// Fonte de `ui.rs` para o preview "Ver código" do IDE.
pub fn ui_source(doc: &DesignDocument) -> String {
    build_ui_source(doc, &HashSet::new())
}

/// O `ui.rs` com as funções que o autor já escreveu — ver [`generate_com`].
pub fn ui_source_com(doc: &DesignDocument, escritas: &HashSet<String>) -> String {
    build_ui_source(doc, escritas)
}

fn build_ui_source(doc: &DesignDocument, escritas: &HashSet<String>) -> String {
    let mut out = String::new();
    out.push_str("// Gerado pelo Aether IDE a partir do design — não edite este arquivo.\n");
    out.push_str("// A lógica do app vive em src/handlers.rs.\n");
    out.push_str("#![allow(dead_code)]\n\n");
    out.push_str("use aether_runtime::prelude::*;\n\n");
    out.push_str(&format!(
        "/// Tela {} — {} × {} px.\n",
        doc.name, doc.metadata.target_width as i64, doc.metadata.target_height as i64
    ));
    out.push_str("pub fn build() -> Widget {\n");
    out.push_str(&build_body(doc, &prefix_map(doc), escritas));
    out.push_str("}\n");
    out
}

/// Corpo de `fn build()`: a árvore de widgets com retângulos, estilo e eventos.
fn build_body(
    doc: &DesignDocument,
    prefixes: &std::collections::BTreeMap<u64, String>,
    escritas: &HashSet<String>,
) -> String {
    let mut out = String::new();
    write_widget(&doc.root, 1, doc, (prefixes, escritas), false, &mut out);
    out
}

fn write_widget(
    node: &ComponentNode,
    depth: usize,
    doc: &DesignDocument,
    nomes: (&std::collections::BTreeMap<u64, String>, &HashSet<String>),
    item: bool,
    out: &mut String,
) {
    let indent = "    ".repeat(depth);
    let inner = "    ".repeat(depth + 1);
    out.push_str(&format!(
        "{}Widget::{}({})\n",
        indent,
        constructor(&node.component_type),
        rust_string(&display_name(node))
    ));
    let (x, y, w, h) = rect_of(node, doc);
    out.push_str(&format!(
        "{inner}.rect({}, {}, {}, {})\n",
        float(x),
        float(y),
        float(w),
        float(h)
    ));
    write_layout(node, &inner, out, item);
    if node.anchors.is_some() {
        let a = node.anchors;
        out.push_str(&format!(
            "{inner}.anchors(Anchors {{ left: {}, top: {}, right: {}, bottom: {} }})\n",
            a.left, a.top, a.right, a.bottom
        ));
    }
    if !node.classes.is_empty() {
        let list = node
            .classes
            .iter()
            .map(|class| rust_string(class))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("{inner}.classes(&[{list}])\n"));
    }
    if let Some(nome) = &node.accessible_name {
        out.push_str(&format!("{inner}.accessible_name({})\n", rust_string(nome)));
    }
    if let Some(ordem) = node.layout.tab_order {
        out.push_str(&format!("{inner}.tab_order({ordem})\n"));
    }
    write_properties(node, &inner, out);
    if !node.visible {
        out.push_str(&format!("{inner}.enabled(false)\n"));
    }
    if let Some(bind) = &node.data_bind {
        out.push_str(&format!(
            "{inner}.bind({}, {})\n",
            rust_string(&bind.fonte),
            rust_string(&bind.campo)
        ));
    }
    write_events(node, nomes, &inner, out);
    if !node.children.is_empty() {
        out.push_str(&format!("{inner}.children(vec![\n"));
        for child in &node.children {
            write_widget(child, depth + 2, doc, nomes, node.layout.flex, out);
            out.truncate(out.len() - 1);
            out.push_str(",\n");
        }
        out.push_str(&format!("{inner}])\n"));
    }
}

pub(crate) fn display_name(node: &ComponentNode) -> String {
    node.name
        .clone()
        .unwrap_or_else(|| format!("{:?}", node.component_type))
}

fn rect_of(node: &ComponentNode, doc: &DesignDocument) -> (f32, f32, f32, f32) {
    let target_w = doc.metadata.target_width;
    let target_h = doc.metadata.target_height;
    if node.id == doc.root.id {
        return (0.0, 0.0, target_w, target_h);
    }
    let width = match node.layout.width {
        Dimension::Px(v) => v,
        Dimension::Percent(p) => target_w * p / 100.0,
        Dimension::Auto => 120.0,
    };
    let height = match node.layout.height {
        Dimension::Px(v) => v,
        Dimension::Percent(p) => target_h * p / 100.0,
        Dimension::Auto => 40.0,
    };
    (node.layout.x, node.layout.y, width, height)
}

fn dimensao(valor: Dimension) -> String {
    match valor {
        Dimension::Px(numero) => format!("Dimension::Px({})", float(numero)),
        Dimension::Percent(percentual) => format!("Dimension::Percent({})", float(percentual)),
        Dimension::Auto => "Dimension::Auto".to_string(),
    }
}

fn bordas(valor: Edges) -> String {
    format!(
        "Edges {{ top: {}, right: {}, bottom: {}, left: {} }}",
        float(valor.top),
        float(valor.right),
        float(valor.bottom),
        float(valor.left)
    )
}

/// Emite `.layout(...)` com o que o flex precisa ler. Sem flex no nó e sem flex no
/// pai nada é escrito: um documento desenhado antes desta fase continua gerando o
/// mesmo `ui.rs` de antes, e o app gerado não ganha ruído por recurso que não pediu.
///
/// `item` diz se o pai é container flex: só nesse caso `width`, `height`, `margin` e
/// limites têm dono no runtime — fora dele quem posiciona é o `.rect` acima.
fn write_layout(node: &ComponentNode, inner: &str, out: &mut String, item: bool) {
    let d = &node.layout;
    let mut campos: Vec<String> = Vec::new();
    if item {
        if d.width != Dimension::Auto {
            campos.push(format!("width: {}", dimensao(d.width)));
        }
        if d.height != Dimension::Auto {
            campos.push(format!("height: {}", dimensao(d.height)));
        }
        if d.min_width != Dimension::Auto {
            campos.push(format!("min_width: {}", dimensao(d.min_width)));
        }
        if d.min_height != Dimension::Auto {
            campos.push(format!("min_height: {}", dimensao(d.min_height)));
        }
        if d.max_width != Dimension::Auto {
            campos.push(format!("max_width: {}", dimensao(d.max_width)));
        }
        if d.max_height != Dimension::Auto {
            campos.push(format!("max_height: {}", dimensao(d.max_height)));
        }
        if d.margin != Edges::zero() {
            campos.push(format!("margin: {}", bordas(d.margin)));
        }
        if d.flex_grow != 0.0 {
            campos.push(format!("flex_grow: {}", float(d.flex_grow)));
        }
    }
    if d.flex {
        campos.push("flex: true".to_string());
        if d.flex_direction != FlexDirection::default() {
            campos.push(format!(
                "flex_direction: FlexDirection::{:?}",
                d.flex_direction
            ));
        }
        if d.justify_content != JustifyContent::default() {
            campos.push(format!(
                "justify_content: JustifyContent::{:?}",
                d.justify_content
            ));
        }
        if d.align_items != AlignItems::default() {
            campos.push(format!("align_items: AlignItems::{:?}", d.align_items));
        }
        if d.padding != Edges::zero() {
            campos.push(format!("padding: {}", bordas(d.padding)));
        }
        if d.gap != 0.0 {
            campos.push(format!("gap: {}", float(d.gap)));
        }
    }
    if campos.is_empty() {
        return;
    }
    let separador = format!("\n{inner}    ");
    let corpo = campos.join(&separador);
    out.push_str(&format!(
        "{inner}.layout(LayoutConstraints {{\n{inner}    {corpo},\n\
         {inner}    ..LayoutConstraints::default()\n{inner}}})\n"
    ));
}

fn write_properties(node: &ComponentNode, inner: &str, out: &mut String) {
    let text_like = matches!(
        node.component_type,
        ComponentType::Text | ComponentType::Memo | ComponentType::TextInput
    );
    if let Some(PropertyValue::String(s)) = node.properties.get("text") {
        if text_like {
            out.push_str(&format!(
                "{inner}.text_value({})\n",
                rust_string(s.trim_end_matches('\n'))
            ));
        } else {
            out.push_str(&format!("{inner}.label({})\n", rust_string(s)));
        }
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("label") {
        out.push_str(&format!("{inner}.label({})\n", rust_string(s)));
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("placeholder") {
        out.push_str(&format!("{inner}.placeholder({})\n", rust_string(s)));
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("caption") {
        out.push_str(&format!("{inner}.caption({})\n", rust_string(s)));
    }
    if let Some(PropertyValue::String(s)) = node.properties.get("items") {
        let parts: Vec<String> = s
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| rust_string(line.trim()))
            .collect();
        out.push_str(&format!("{inner}.items(&[{}])\n", parts.join(", ")));
    }
    if let Some(PropertyValue::Boolean(b)) = node.properties.get("checked") {
        out.push_str(&format!("{inner}.checked({b})\n"));
    }
    if let Some(PropertyValue::Boolean(b)) = node.properties.get("enabled") {
        out.push_str(&format!("{inner}.enabled({b})\n"));
    }
    if let Some(PropertyValue::Number(n)) = node.properties.get("font_size") {
        out.push_str(&format!("{inner}.font_size({})\n", float(*n as f32)));
    }
    if let Some(color) = color(node, "foreground") {
        out.push_str(&format!("{inner}.color({color})\n"));
    }
    if let Some(color) = color(node, "background") {
        out.push_str(&format!("{inner}.background({color})\n"));
    }
    let min = number(node, "min");
    let max = number(node, "max");
    if let (Some(min), Some(max)) = (min, max) {
        out.push_str(&format!("{inner}.range({min}, {max})\n"));
    }
    if let Some(position) = number(node, "position") {
        out.push_str(&format!("{inner}.value({position})\n"));
    }
    // `Widget::selected` recebe casa de lista, não grandeza: o número do desenho sai daqui como
    // inteiro, porque `selected(0.0)` é código que não compila. Casa negativa ou quebrada de um
    // arquivo escrito à mão é a primeira.
    if let Some(selected) = casa(node, "selected") {
        out.push_str(&format!("{inner}.selected({selected})\n"));
    }
}

fn casa(node: &ComponentNode, chave: &str) -> Option<usize> {
    node.properties.get(chave).and_then(|value| match value {
        PropertyValue::Number(n) => Some(n.max(0.0) as usize),
        _ => None,
    })
}

fn number(node: &ComponentNode, key: &str) -> Option<String> {
    node.properties.get(key).and_then(|value| match value {
        PropertyValue::Number(n) => Some(float(*n as f32)),
        _ => None,
    })
}

/// Cor do design como expressão Rust, preservando o alpha quando há.
fn color(node: &ComponentNode, key: &str) -> Option<String> {
    node.properties.get(key).and_then(|value| match value {
        PropertyValue::Color(color) => Some(color_expr(color)),
        _ => None,
    })
}

fn color_expr(color: &aether_core::Color) -> String {
    if color.a >= 0.999 {
        format!(
            "Color::rgb({}, {}, {})",
            float(color.r),
            float(color.g),
            float(color.b)
        )
    } else {
        format!(
            "Color::rgba({}, {}, {}, {})",
            float(color.r),
            float(color.g),
            float(color.b),
            float(color.a)
        )
    }
}

/// O vínculo que o autor declarou e a geração executa. Como no Delphi, evento que ninguém
/// atribuiu não chama nada — e não ganha função no `handlers.rs`.
pub(crate) fn vinculo_que_roda<'a>(
    node: &'a ComponentNode,
    event: &str,
) -> Option<&'a EventBinding> {
    node.events.iter().find(|binding| {
        binding.event_name == event
            && (!matches!(binding.handler, EventHandler::SetProperty(..))
                || binding.nav.is_some()
                || binding.cursor.is_some())
    })
}

fn write_events(
    node: &ComponentNode,
    (prefixes, escritas): (&std::collections::BTreeMap<u64, String>, &HashSet<String>),
    inner: &str,
    out: &mut String,
) {
    let prefix = prefixes
        .get(&node.id.0)
        .cloned()
        .unwrap_or_else(|| "widget".into());
    for event in supported_events_for(&type_key(&node.component_type)) {
        if !RUNTIME_EVENTS.contains(event) {
            continue;
        }
        let bound = vinculo_que_roda(node, event);
        let handler = crate::acoes::nome_do_evento(node, event, &prefix).0;
        // Sem vínculo, só a função já escrita com o nome do componente continua ligada.
        if bound.is_none() && !escritas.contains(&handler) {
            continue;
        }
        let method = event_method(event);
        let goto = bound
            .and_then(|binding| binding.nav.as_ref())
            .map(|target| match target.mode {
                NavMode::Back => "app.back();".to_string(),
                NavMode::Replace => format!("app.goto({});", rust_string(&target.screen)),
                NavMode::Push => format!("app.push({});", rust_string(&target.screen)),
            });
        let cursor = bound
            .and_then(|binding| binding.cursor.as_ref())
            .map(|acao| {
                let op = match acao.op {
                    aether_core::CursorOp::Primeiro => "primeiro()",
                    aether_core::CursorOp::Anterior => "anterior()",
                    aether_core::CursorOp::Proximo => "proximo()",
                    aether_core::CursorOp::Ultimo => "ultimo()",
                    aether_core::CursorOp::Acrescentar => "acrescentar()",
                    aether_core::CursorOp::Postar => "postar()",
                    aether_core::CursorOp::Reverter => "reverter()",
                };
                format!(
                    "if let Some(fonte) = app.fonte_mut({}) {{ fonte.{op}; }}",
                    rust_string(&acao.fonte)
                )
            });
        match (goto, cursor) {
            (None, None) => {
                out.push_str(&format!("{inner}.{method}(crate::handlers::{handler})\n"))
            }
            (goto, cursor) => {
                let mut corpo = format!("{inner}    crate::handlers::{handler}(app);\n");
                if let Some(cursor) = cursor {
                    corpo.push_str(&format!("{inner}    {cursor}\n"));
                }
                if let Some(goto) = goto {
                    corpo.push_str(&format!("{inner}    {goto}\n"));
                }
                out.push_str(&format!("{inner}.{method}(|app| {{\n{corpo}{inner}}})\n"));
            }
        }
    }
}

/// Prefixo snake_case único por componente, em ordem de árvore.
fn prefix_map(doc: &DesignDocument) -> std::collections::BTreeMap<u64, String> {
    prefix_map_with(doc, &mut HashSet::new())
}

/// A mesma mapa dividindo os nomes já usados — é assim que duas telas com um
/// botão "Entrar" saem com `entrar_on_click` e `entrar_on_click_2` distintos.
pub(crate) fn prefix_map_with(
    doc: &DesignDocument,
    used: &mut HashSet<String>,
) -> std::collections::BTreeMap<u64, String> {
    let mut map = std::collections::BTreeMap::new();
    fn walk(
        node: &ComponentNode,
        used: &mut HashSet<String>,
        map: &mut std::collections::BTreeMap<u64, String>,
    ) {
        let prefix = unique_snake(&display_name(node), used);
        map.insert(node.id.0, prefix);
        for child in &node.children {
            walk(child, used, map);
        }
    }
    walk(&doc.root, used, &mut map);
    map
}

/// Lista de (prefixo do componente, [nomes de handler]) em ordem de árvore.
pub fn handler_stubs(doc: &DesignDocument) -> Vec<(String, Vec<String>)> {
    let prefixes = prefix_map(doc);
    let mut stubs = Vec::new();
    collect_stubs(&doc.root, &prefixes, &mut stubs);
    stubs
}

/// Fonte inicial de `handlers.rs` para o editor de código do IDE.
pub fn handlers_source(doc: &DesignDocument) -> String {
    handlers_rs(
        &handler_stubs(doc),
        &origens_por_funcao(&crate::acoes::acoes(doc)),
    )
}

/// Nome da função que atende `event` no componente: o nome vinculado via
/// `CallFunction` ou o nome automático derivado do prefixo do componente.
pub fn handler_for_event(doc: &DesignDocument, id: ComponentId, event: &str) -> Option<String> {
    if !RUNTIME_EVENTS.contains(&event) {
        return None;
    }
    let node = doc.root.find(id)?;
    if !supported_events_for(&type_key(&node.component_type)).contains(&event) {
        return None;
    }
    if let Some(binding) = node
        .events
        .iter()
        .find(|b| b.event_name == event && matches!(b.handler, EventHandler::CallFunction(_)))
        && let EventHandler::CallFunction(function) = &binding.handler
    {
        return Some(function.clone());
    }
    let prefix = prefix_map(doc)
        .get(&id.0)
        .cloned()
        .unwrap_or_else(|| "widget".into());
    Some(crate::acoes::nome_do_evento(node, event, &prefix).0)
}

/// Evento padrão do componente (o primeiro disparado pelo runtime) e o nome
/// do seu handler — é o que o duplo clique no canvas abre, como no Delphi.
/// Deslizar nunca é o padrão: é um gesto que o autor escolhe de propósito.
pub fn default_event_handler(doc: &DesignDocument, id: ComponentId) -> Option<(String, String)> {
    let node = doc.root.find(id)?;
    let event = supported_events_for(&type_key(&node.component_type))
        .iter()
        .find(|e| {
            RUNTIME_EVENTS.contains(e) && ![EVENT_ON_SWIPE_LEFT, EVENT_ON_SWIPE_RIGHT].contains(e)
        })?;
    let name = handler_for_event(doc, id, event)?;
    Some((event.to_string(), name))
}

fn collect_stubs(
    node: &ComponentNode,
    prefixes: &std::collections::BTreeMap<u64, String>,
    stubs: &mut Vec<(String, Vec<String>)>,
) {
    let prefix = prefixes
        .get(&node.id.0)
        .cloned()
        .unwrap_or_else(|| "widget".into());
    let mut names = Vec::new();
    for event in supported_events_for(&type_key(&node.component_type)) {
        if !RUNTIME_EVENTS.contains(event) || vinculo_que_roda(node, event).is_none() {
            continue;
        }
        names.push(crate::acoes::nome_do_evento(node, event, &prefix).0);
    }
    if !names.is_empty() {
        stubs.push((prefix, names));
    }
    for child in &node.children {
        collect_stubs(child, prefixes, stubs);
    }
}

pub(crate) fn unique_snake(raw: &str, used: &mut HashSet<String>) -> String {
    let mut base = snake_case(raw);
    if base.is_empty() {
        base = "widget".into();
    }
    let mut candidate = base.clone();
    let mut index = 2;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}_{index}");
        index += 1;
    }
    candidate
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "try",
];

pub fn snake_case(raw: &str) -> String {
    let mut out = String::new();
    for ch in deaccent(raw).chars() {
        if ch.is_uppercase() {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let mut out = out.trim_matches('_').to_string();
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out = format!("n_{out}");
    }
    if RUST_KEYWORDS.contains(&out.as_str()) {
        out = format!("{out}_");
    }
    out
}

fn deaccent(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            other => other,
        })
        .collect()
}

pub(crate) fn handler_name(prefix: &str, event: &str) -> String {
    format!("{prefix}_{}", snake_case(event))
}

fn event_method(event: &str) -> &'static str {
    match event {
        "onClick" => "on_click",
        "onLongPress" => "on_long_press",
        "onChange" => "on_change",
        "onSubmit" => "on_submit",
        "onFocus" => "on_focus",
        "onBlur" => "on_blur",
        "onScroll" => "on_scroll",
        "onSwipeLeft" => "on_swipe_left",
        "onSwipeRight" => "on_swipe_right",
        _ => "on_click",
    }
}

pub(crate) fn type_key(kind: &ComponentType) -> String {
    match kind {
        ComponentType::Custom(name) => name.clone(),
        other => format!("{other:?}"),
    }
}

fn constructor(kind: &ComponentType) -> &'static str {
    match kind {
        ComponentType::Container | ComponentType::Custom(_) => "container",
        ComponentType::GroupBox => "group_box",
        ComponentType::ScrollView => "scroll_view",
        ComponentType::Text => "text",
        ComponentType::Memo => "memo",
        ComponentType::Image => "image",
        ComponentType::ListView => "list_view",
        ComponentType::Button => "button",
        ComponentType::TextInput => "text_input",
        ComponentType::CheckBox => "check_box",
        ComponentType::RadioButton => "radio_button",
        ComponentType::ComboBox => "combo_box",
        ComponentType::ProgressBar => "progress_bar",
        ComponentType::Slider => "slider",
        ComponentType::Switch => "switch",
        ComponentType::PageControl => "page_control",
        ComponentType::TabPage => "tab_page",
    }
}

/// Número como literal Rust legível: inteiros ganham `.0`, frações usam no
/// máximo quatro casas — precisão muito além da de um canal de cor de 8 bits.
fn float(value: f32) -> String {
    if value.fract() == 0.0 || !value.is_finite() {
        return format!("{value:.1}");
    }
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0');
    if text.ends_with('.') {
        format!("{text}0")
    } else {
        text.to_string()
    }
}

fn rust_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Uma linha de `[dependencies]` por biblioteca do projeto. Nome, versão e recursos já vêm
/// validados por [`aether_core::Biblioteca::validar`].
fn linhas_das_bibliotecas(bibliotecas: &[aether_core::Biblioteca]) -> String {
    bibliotecas
        .iter()
        .map(|lib| {
            if lib.recursos.is_empty() {
                format!("{} = \"{}\"\n", lib.nome, lib.versao)
            } else {
                let recursos = lib
                    .recursos
                    .iter()
                    .map(|r| format!("\"{r}\""))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "{} = {{ version = \"{}\", features = [{recursos}] }}\n",
                    lib.nome, lib.versao
                )
            }
        })
        .collect()
}

fn cargo_toml(
    config: &CodegenConfig,
    com_conector: bool,
    bibliotecas: &[aether_core::Biblioteca],
    cor: [u8; 3],
    nome_do_projeto: Option<&str>,
) -> String {
    let [r, g, b] = cor;
    // O nome como o autor escreveu, com acento e espaço: é o que vai embaixo do ícone.
    let rotulo = nome_do_projeto.map_or_else(String::new, |nome| {
        let limpo: String = nome.chars().filter(|c| !c.is_control()).collect();
        format!(
            "rotulo = \"{}\"\n",
            limpo.replace('\\', "\\\\").replace('"', "\\\"")
        )
    });
    let proprias = linhas_das_bibliotecas(bibliotecas);
    let dados = if com_conector {
        format!(
            "aether-data = {{ path = \"{}\" }}\n",
            caminho_do_dados(config)
        )
    } else {
        String::new()
    };
    format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\naether-runtime = {{ path = \"{}\" }}\n{dados}{proprias}\n# A entrada do APK. O `cargo run` do computador não compila exemplos.\n[[example]]\nname = \"aether_app\"\npath = \"src/android.rs\"\ncrate-type = [\"cdylib\"]\n\n# A cor do ícone no Android, quando o projeto não tem icone.png.\n[package.metadata.aether]\ncor = \"#{r:02x}{g:02x}{b:02x}\"\n{rotulo}\n# O handlers.rs é do autor e nasce incompleto: função ainda não usada não é defeito.\n[lints.rust]\ndead_code = \"allow\"\nunused_imports = \"allow\"\nunused_variables = \"allow\"\n\n# Tabela vazia declara raiz de workspace: sem isso o `cargo run` do projeto\n# gerado é absorvido pelo workspace em que a pasta foi salva.\n[workspace]\n",
        config.project_name, config.runtime_path
    )
}

/// A cor do ícone quando o tema não tem uma principal.
const COR_DO_ICONE: [u8; 3] = [37, 99, 235];

/// A cor principal do tema, no modo em que a tela abre: o fundo do ícone do app.
pub fn cor_do_icone(doc: &DesignDocument) -> [u8; 3] {
    doc.theme
        .color("primary", doc.mode)
        .map_or(COR_DO_ICONE, |c| {
            [c.r, c.g, c.b].map(|canal| (canal.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
}

/// O crate de dados mora ao lado do runtime: reaproveitar o caminho dispensa mais
/// um campo no config e continua certo quando o workspace muda de pasta.
fn caminho_do_dados(config: &CodegenConfig) -> String {
    config.runtime_path.replace("aether-runtime", "aether-data")
}

const MODULOS_DE_UMA_TELA: &str = "mod handlers;\nmod theme;\nmod ui;\n";

fn chamada_de_uma_tela(title: &str) -> String {
    format!(
        "    aether_runtime::run_styled({}, ui::build(), &theme::context());",
        rust_string(title)
    )
}

fn main_rs(title: &str) -> String {
    format!(
        "{MODULOS_DE_UMA_TELA}\nfn main() {{\n{}\n}}\n",
        chamada_de_uma_tela(title)
    )
}

/// A entrada do APK. Repete os módulos do `main.rs` na raiz desta biblioteca, porque o
/// código gerado e o do autor se chamam por `crate::…`.
fn android_rs(mods: &str, chamada: &str) -> String {
    format!(
        "// Gerado pelo Aether IDE — não edite este arquivo.\n\
         //! A entrada do APK: o Android carrega esta biblioteca e chama `android_main`.\n\
         #![cfg(target_os = \"android\")]\n\n\
         {mods}\n\
         #[unsafe(no_mangle)]\n\
         fn android_main(atividade: aether_runtime::android::AndroidApp) {{\n    \
         aether_runtime::android::preparar(atividade);\n{chamada}\n}}\n"
    )
}

/// Fonte de `src/theme.rs`: os tokens, a biblioteca de classes e o modo do
/// documento. Gerado a partir do design — o autor edita pelo editor de Tema.
pub fn theme_source(doc: &DesignDocument) -> String {
    let mut out = String::new();
    out.push_str(
        "// Gerado pelo Aether IDE a partir do tema do design — não edite este arquivo.\n",
    );
    out.push_str("// Os tokens do documento têm prioridade sobre a escala padrão do runtime.\n");
    out.push_str("#![allow(dead_code)]\n\n");
    out.push_str("use aether_runtime::prelude::*;\n\n");
    out.push_str(&theme_fn(doc));
    out
}

/// `fn context()` com os tokens, as classes nomeadas e o modo do documento.
fn theme_fn(doc: &DesignDocument) -> String {
    let mut out = String::new();
    out.push_str("/// Tokens de design, classes nomeadas e modo do documento.\n");
    out.push_str("pub fn context() -> StyleContext {\n");
    let mexe = !doc.theme.colors.is_empty()
        || !doc.theme.dark_colors.is_empty()
        || !doc.theme.radii.is_empty()
        || !doc.theme.font_sizes.is_empty()
        || !doc.theme.shadows.is_empty();
    out.push_str(if mexe {
        "    let mut theme = Theme::default();\n"
    } else {
        "    let theme = Theme::default();\n"
    });
    for (name, color) in &doc.theme.colors {
        out.push_str(&format!(
            "    theme.set_color({}, {});\n",
            rust_string(name),
            color_expr(color)
        ));
    }
    for (name, color) in &doc.theme.dark_colors {
        out.push_str(&format!(
            "    theme.set_dark_color({}, {});\n",
            rust_string(name),
            color_expr(color)
        ));
    }
    for (name, value) in &doc.theme.radii {
        out.push_str(&format!(
            "    theme.set_radius({}, {});\n",
            rust_string(name),
            float(*value)
        ));
    }
    for (name, value) in &doc.theme.font_sizes {
        out.push_str(&format!(
            "    theme.set_font_size({}, {});\n",
            rust_string(name),
            float(*value)
        ));
    }
    for (name, shadow) in &doc.theme.shadows {
        out.push_str(&format!(
            "    theme.set_shadow({}, Shadow {{ offset_x: {}, offset_y: {}, blur: {}, color: {} }});\n",
            rust_string(name),
            float(shadow.offset_x),
            float(shadow.offset_y),
            float(shadow.blur),
            color_expr(&shadow.color)
        ));
    }
    if doc.styles.is_empty() {
        out.push_str("    let styles = StyleSheet::default();\n");
    } else {
        out.push_str("    let mut styles = StyleSheet::default();\n");
        for (name, tokens) in &doc.styles.classes {
            let list = tokens
                .iter()
                .map(|token| rust_string(token))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "    styles.define({}, &[{list}]);\n",
                rust_string(name)
            ));
        }
    }
    let mode = match doc.mode {
        aether_core::ThemeMode::Dark => "ThemeMode::Dark",
        aether_core::ThemeMode::Light => "ThemeMode::Light",
    };
    out.push_str(&format!(
        "    StyleContext::new(theme, styles, {mode})\n}}\n"
    ));
    out
}

/// Uma tela do projeto para a geração: nome do manifesto + documento da tela.
pub type ProjectScreen<'a> = (&'a str, &'a DesignDocument);

/// (módulo Rust, prefixos de handler) de cada tela, únicos dentro do projeto —
/// é isso que impede duas telas com botão "Entrar" de escrever a mesma função
/// em `handlers.rs`.
pub(crate) fn project_names(
    screens: &[ProjectScreen<'_>],
) -> Vec<(String, std::collections::BTreeMap<u64, String>)> {
    let mut usados: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (nome, doc) in screens {
        let modulo = unique_snake(nome, &mut usados);
        let prefixes = prefix_map_with(doc, &mut usados);
        out.push((modulo, prefixes));
    }
    out
}

/// Stubs de handler do projeto inteiro, com os nomes que os módulos gerados usam.
pub fn project_handler_stubs(screens: &[ProjectScreen<'_>]) -> Vec<(String, Vec<String>)> {
    let mut stubs = Vec::new();
    for ((_, doc), (_, prefixes)) in screens.iter().zip(project_names(screens)) {
        collect_stubs(&doc.root, &prefixes, &mut stubs);
    }
    stubs
}

/// Nome do módulo Rust que uma tela do projeto ganha.
pub fn screen_module(name: &str) -> String {
    unique_snake(name, &mut HashSet::new())
}

/// Projeto inteiro: um app só com todas as telas do manifesto e o registro que
/// o `app.goto`/`app.push`/`app.back` consulta. O caminho de tela única
/// ([`generate`]) continua byte por byte como era.
pub fn generate_project(
    project: &AppProject,
    screens: &[ProjectScreen<'_>],
    config: &CodegenConfig,
) -> Result<Vec<GeneratedFile>, String> {
    generate_project_com(project, screens, config, &HashSet::new())
}

/// Como [`generate_project`], com as funções já escritas — ver [`generate_com`].
pub fn generate_project_com(
    project: &AppProject,
    screens: &[ProjectScreen<'_>],
    config: &CodegenConfig,
    escritas: &HashSet<String>,
) -> Result<Vec<GeneratedFile>, String> {
    project.validate().map_err(|error| error.to_string())?;
    if screens.is_empty() {
        return Err("o projeto não tem telas para gerar".into());
    }
    let modulos = project_names(screens);
    let vivas = vivas_de(&project.sources)?;
    let mut files: Vec<GeneratedFile> = Vec::new();
    let mut stubs: Vec<(String, Vec<String>)> = Vec::new();
    let mut registro: Vec<(&str, &str)> = Vec::new();
    for ((nome, doc), (modulo, prefixes)) in screens.iter().zip(modulos.iter()) {
        doc.validate().map_err(|error| error.to_string())?;
        collect_stubs(&doc.root, prefixes, &mut stubs);
        registro.push((nome, modulo.as_str()));
        let mut corpo = String::new();
        corpo.push_str("// Gerado pelo Aether IDE a partir do design — não edite este arquivo.\n");
        corpo.push_str("// A lógica do app vive em src/handlers.rs.\n");
        corpo.push_str("#![allow(dead_code)]\n\n");
        corpo.push_str("use aether_runtime::prelude::*;\n\n");
        corpo.push_str(&format!(
            "/// Tela {nome} — {} × {} px.\n",
            doc.metadata.target_width as i64, doc.metadata.target_height as i64
        ));
        corpo.push_str(
            "pub fn screen() -> (Widget, StyleContext) {\n    (build(), context())\n}\n\n",
        );
        corpo.push_str("fn build() -> Widget {\n");
        corpo.push_str(&build_body(doc, prefixes, escritas));
        corpo.push_str("}\n\n");
        corpo.push_str(&theme_fn(doc));
        files.push(GeneratedFile {
            path: format!("src/screens/{modulo}.rs"),
            content: corpo,
        });
    }
    let lista = registro
        .iter()
        .map(|(_, modulo)| format!("pub mod {modulo};\n"))
        .collect::<String>();
    let registros = registro
        .iter()
        .map(|(nome, modulo)| {
            format!(
                "        ({}, screens::{modulo}::screen),\n",
                rust_string(nome)
            )
        })
        .collect::<String>();
    files.push(GeneratedFile {
        path: "src/screens/mod.rs".into(),
        content: format!(
            "// Gerado pelo Aether IDE a partir do projeto — não edite este arquivo.\n{lista}"
        ),
    });
    let entrada = entrada_do_projeto(
        &project.name,
        &project.start,
        &registros,
        &project.sources,
        &vivas,
    );
    files.push(GeneratedFile {
        path: "src/main.rs".into(),
        content: main_rs_project(&entrada),
    });
    files.push(GeneratedFile {
        path: "src/android.rs".into(),
        content: android_rs(&entrada.0, &entrada.1),
    });
    if !project.sources.is_empty() {
        files.push(GeneratedFile {
            path: "src/data.rs".into(),
            content: data_rs(&project.sources, &vivas)?,
        });
    }
    files.push(GeneratedFile {
        path: "Cargo.toml".into(),
        content: cargo_toml(
            config,
            tem_conector(&project.sources)?,
            &project.bibliotecas,
            screens
                .iter()
                .find(|(nome, _)| *nome == project.start)
                .or(screens.first())
                .map_or(COR_DO_ICONE, |(_, doc)| cor_do_icone(doc)),
            Some(&project.name),
        ),
    });
    files.push(GeneratedFile {
        path: "src/handlers.rs".into(),
        content: handlers_rs(
            &stubs,
            &origens_por_funcao(&crate::acoes::acoes_do_projeto(screens)),
        ),
    });
    Ok(files)
}

/// As fontes que o app recarrega sozinho: nome, origem já rebasada para a pasta do
/// app e o prazo em segundos. Nota de exibição não tem conector — não há o que
/// recarregar — e `ttl: 0` é parada, fica de fora.
fn vivas_de(sources: &[aether_core::DataSource]) -> Result<Vec<(&str, String, u32)>, String> {
    let mut out = Vec::new();
    for fonte in sources {
        let Some(prazo) = fonte.prazo() else {
            continue;
        };
        let Some(plano) = conector_de(fonte)? else {
            continue;
        };
        out.push((fonte.nome.as_str(), plano.para_o_app().escrever(), prazo));
    }
    Ok(out)
}

/// O `main.rs` do app: com fontes declaradas ele pede o registro de dados ao runtime;
/// sem fontes sai exatamente como antes.
fn entrada_do_projeto(
    nome: &str,
    start: &str,
    registros: &str,
    sources: &[aether_core::DataSource],
    vivas: &[(&str, String, u32)],
) -> (String, String) {
    let mods = if sources.is_empty() {
        "mod handlers;\nmod screens;\n".to_string()
    } else {
        "mod data;\nmod handlers;\nmod screens;\n".to_string()
    };
    let chamada = if sources.is_empty() {
        format!(
            "    aether_runtime::run_project({}, {}, &[\n{registros}    ]);",
            rust_string(nome),
            rust_string(start)
        )
    } else if vivas.is_empty() {
        format!(
            "    aether_runtime::run_project_data({}, {}, &[\n{registros}    ], data::fontes());",
            rust_string(nome),
            rust_string(start)
        )
    } else {
        format!(
            "    aether_runtime::run_project_vivo({}, {}, &[\n{registros}    ], data::fontes(), data::vivas(), data::recarregar);",
            rust_string(nome),
            rust_string(start)
        )
    };
    (mods, chamada)
}

fn main_rs_project((mods, chamada): &(String, String)) -> String {
    format!(
        "// Gerado pelo Aether IDE a partir do projeto — não edite este arquivo.\n{mods}\nfn main() {{\n{chamada}\n}}\n"
    )
}

/// O conector declarado pela fonte, com o erro já em português da geração.
/// Origem inválida interrompe: gerar um app que ignora o conector do autor seria
/// pior que recusar com o mesmo texto que o relatório F6 mostra.
fn conector_de(fonte: &aether_core::DataSource) -> Result<Option<aether_core::Conector>, String> {
    fonte
        .conector()
        .map_err(|e| format!("o conector da fonte \"{}\": {e}", fonte.nome))
}

/// A linha `aether-data` só entra no Cargo.toml quando há conector — projeto sem
/// origem externa não deve compilar SQLite nem abrir HTTPS.
fn tem_conector(sources: &[aether_core::DataSource]) -> Result<bool, String> {
    for fonte in sources {
        if conector_de(fonte)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// O `src/data.rs` do app: as fontes do manifesto abertas como `Dataset`. Quando há
/// fonte viva (`conector_de` + `prazo`), sai também o relógio que o runtime usa para
/// recarregar a origem sozinha.
fn data_rs(
    sources: &[aether_core::DataSource],
    vivas: &[(&str, String, u32)],
) -> Result<String, String> {
    let planos: Vec<Option<aether_core::Conector>> =
        sources.iter().map(conector_de).collect::<Result<_, _>>()?;
    let vivo = planos.iter().any(|p| p.is_some());
    let escritas = blocos_de_escrita(sources, &planos)?;
    let mut out = String::new();
    out.push_str("// Gerado pelo Aether IDE a partir do projeto — não edite este arquivo.\n");
    out.push_str(if vivo {
        "// Os dados vivem no manifesto e no conector: ao abrir, o app busca a origem\n// externa e cai nas linhas gravadas quando ela não está.\n"
    } else {
        "// Os dados vivem no manifesto: quem edita as linhas é o painel Dados do IDE.\n"
    });
    out.push_str("#![allow(dead_code)]\n\n");
    out.push_str("use aether_runtime::prelude::*;\n");
    if vivo {
        out.push_str(
            r#"
/// Fonte com conector externo: busca as linhas de verdade e, se a origem não
/// abre — notebook offline, servidor fora do ar, arquivo movido — fica com as
/// linhas que o manifesto guardou. O app abre sempre.
fn aberta(origem: &str, reserva: Dataset) -> Dataset {
    match aether_data::fonte(reserva.nome(), origem, &aether_data::base_do_app()) {
        Ok(dados) => Dataset::desde(&dados),
        Err(erro) => {
            eprintln!(
                "conector {}: {erro} — usando as linhas do manifesto",
                reserva.nome()
            );
            reserva
        }
    }
}
"#,
        );
    }
    out.push('\n');
    out.push_str(
        "/// As fontes do projeto, por nome — é assim que a tela ligada acha o registro.\n",
    );
    out.push_str("pub fn fontes() -> Vec<(&'static str, Dataset)> {\n    vec![\n");
    for (fonte, plano) in sources.iter().zip(planos) {
        out.push_str(&format!(
            "        (\n            {},\n",
            rust_string(&fonte.nome)
        ));
        match plano {
            Some(plano) => {
                // O app roda com a própria pasta como referência; o caminho do
                // manifesto é relativo à pasta do projeto.
                let origem = plano.para_o_app().escrever();
                out.push_str(&format!(
                    "            aberta(\n                {},\n",
                    rust_string(&origem)
                ));
                out.push_str(&dataset_expr(fonte, 16));
                out.push_str(",\n            ),\n        ),\n");
            }
            None => {
                out.push_str(&dataset_expr(fonte, 12));
                out.push_str("\n        ),\n");
            }
        }
    }
    out.push_str("    ]\n}\n");
    if !vivas.is_empty() {
        out.push_str(
            r#"
/// As fontes que recarregam sozinhas: nome, origem para o app e o prazo em segundos
/// do manifesto. `ttl: 0` é parada e fica de fora — o número continua gravado.
pub fn vivas() -> Vec<(&'static str, &'static str, u32)> {
    vec![
"#,
        );
        for (nome, origem, ttl) in vivas {
            out.push_str(&format!(
                "        ({}, {}, {ttl}),\n",
                rust_string(nome),
                rust_string(origem)
            ));
        }
        out.push_str("    ]\n}\n");
        out.push_str(
            r#"
/// Abre a origem de uma fonte viva. Erro é erro: o runtime deixa as linhas que já
/// estavam na tela como estavam e tenta de novo no próximo prazo.
pub fn recarregar(nome: &str, origem: &str) -> Result<Dataset, String> {
    Ok(Dataset::desde(&aether_data::fonte(
        nome,
        origem,
        &aether_data::base_do_app(),
    )?))
}
"#,
        );
    }
    out.push_str(&escritas);
    Ok(out)
}

/// Os blocos `enviar_<fonte>` do `src/data.rs`: uma função por fonte que declara operação de
/// escrita. Fonte sem `escrita` não escreve linha nenhuma — o app de leitura fica exatamente
/// como era.
///
/// Uma função por fonte, e não uma por tela, é o que mantém o handler do autor curto: ele chama
/// `crate::data::enviar_clientes(app)` e decide o que fazer com o texto que volta.
fn blocos_de_escrita(
    sources: &[aether_core::DataSource],
    planos: &[Option<aether_core::Conector>],
) -> Result<String, String> {
    let mut out = String::new();
    for (fonte, plano) in sources.iter().zip(planos) {
        let alguma = fonte
            .operacao()
            .map_err(|e| format!("a operação de escrita da fonte \"{}\": {e}", fonte.nome))?;
        let Some(operacao) = alguma else {
            continue;
        };
        // A operação só chega aqui se a validação do core deixou passar — ela já recusa origem
        // que não é REST, `{campo}` sem coluna e texto torto. O que sobra é pulo, não recusa:
        // fonte sem conector é o projeto de leitura de sempre.
        let Some(plano) = plano else {
            continue;
        };
        if !matches!(plano, aether_core::Conector::Http { .. }) {
            continue;
        }
        let raiz = aether_core::snake_ident(&fonte.nome);
        let raiz = if raiz.is_empty() { "fonte" } else { &raiz[..] };
        out.push_str(&format!(
            "\n/// Manda o registro atual de {} pela operação declarada no manifesto: {}.\n\
             /// O `%VAR%` do endereço é lido do ambiente na hora do aperto, nunca aqui, e o erro\n\
             /// vem com o endereço como ele foi escrito — pronto para `app.message`.\n///\n\
             /// No handler do autor:\n/// ```ignore\n\
             /// if let Ok(resumo) = crate::data::enviar_{raiz}(app) {{ app.message(&resumo); }}\n\
             /// ```\n",
            rust_string(&fonte.nome),
            operacao.escrever()
        ));
        out.push_str(&format!(
            "pub fn enviar_{raiz}(app: &App) -> Result<String, String> {{\n"
        ));
        out.push_str(&format!(
            "    let Some(fonte) = app.fonte({}) else {{\n        return Err({}.to_string());\n    }};\n",
            rust_string(&fonte.nome),
            rust_string(&format!("a tela não tem a fonte \"{}\"", fonte.nome))
        ));
        out.push_str("    aether_data::enviar_por(\n");
        out.push_str(&format!(
            "        {},\n        {},\n        &fonte.no_cursor(),\n    )\n",
            rust_string(&plano.para_o_app().escrever()),
            rust_string(&operacao.escrever())
        ));
        out.push_str("    .map(|envio| envio.resumo())\n}\n");
    }
    Ok(out)
}

/// A expressão `Dataset::novo(..).coluna(..).linha(..)` recuada para caber no
/// `vec![..]` gerado — ou dentro da chamada `aberta(..)`, quatro espaços além.
fn dataset_expr(fonte: &aether_core::DataSource, recuo: usize) -> String {
    use aether_core::DataValue as V;
    let pulo = " ".repeat(recuo);
    let mut saida = format!("{pulo}Dataset::novo({})", rust_string(&fonte.nome));
    for campo in &fonte.campos {
        saida.push_str(&format!(
            "\n{}    .coluna({}, FieldType::{:?})",
            pulo,
            rust_string(&campo.nome),
            campo.tipo
        ));
    }
    for linha in &fonte.linhas {
        let valores: Vec<String> = linha
            .iter()
            .map(|valor| match valor {
                V::Texto(t) => format!("DataValue::texto({})", rust_string(t)),
                V::Inteiro(i) => format!("DataValue::Inteiro({i})"),
                V::Decimal(d) => format!("DataValue::decimal({d:?})"),
                V::Data(t) => format!("DataValue::data({})", rust_string(t)),
                V::Logico(b) => format!("DataValue::logico({b})"),
                V::Vazio => "DataValue::Vazio".to_string(),
            })
            .collect();
        saida.push_str(&format!(
            "\n{}    .linha(vec![{}])",
            pulo,
            valores.join(", ")
        ));
    }
    saida
}

fn handlers_rs(stubs: &[(String, Vec<String>)], origens: &BTreeMap<String, Vec<String>>) -> String {
    let mut out = String::new();
    out.push_str("//! Handlers da tela — este arquivo é seu.\n");
    out.push_str("//! O Aether IDE acrescenta novos stubs no final, mas nunca reescreve\n");
    out.push_str("//! o código que existe acima.\n");
    out.push_str("\nuse aether_runtime::prelude::*;\n");
    let mut escritas: HashSet<&str> = HashSet::new();
    for (_, names) in stubs {
        for name in names {
            if escritas.insert(name.as_str()) {
                out.push_str(&stub_fn(name, quem_chama(origens, name)));
            }
        }
    }
    out
}

/// Quem chama cada função, dito nas palavras do desenho: `Pedido · Salvar [onClick]`.
/// Vem do índice de ações, então o cabeçalho e o `ui.rs` não podem discordar — é o mesmo
/// mapa que decide o nome da chamada.
fn origens_por_funcao(acoes: &[crate::acoes::Acao]) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for acao in acoes {
        let linha = acao.origem();
        let entry = out.entry(acao.funcao.clone()).or_default();
        if !entry.contains(&linha) {
            entry.push(linha);
        }
    }
    out
}

/// O cabeçalho de um nome: quem no desenho o chama, ou nada quando ninguém declarou.
fn quem_chama<'a>(origens: &'a BTreeMap<String, Vec<String>>, nome: &str) -> &'a [String] {
    origens.get(nome).map(Vec::as_slice).unwrap_or(&[])
}

/// Stub do IDE, com a linha de quem chama em cima. É a resposta de "como cheguei aqui"
/// dentro do próprio arquivo — `acoes::funcao_nova` escreve a mesma forma.
fn stub_fn(name: &str, quem: &[String]) -> String {
    let mut out = String::from("\n");
    for origem in quem {
        out.push_str(&format!("/// chamado por: {origem}\n"));
    }
    out.push_str(&crate::acoes::stub_fn_de(name));
    out
}

/// Mescla o `handlers.rs` existente com os stubs exigidos pelo design atual:
/// mantém o conteúdo do usuário intacto e acrescenta apenas o que falta.
pub fn merge_handlers(existing: &str, doc: &DesignDocument) -> String {
    let mut out = existing.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let origens = origens_por_funcao(&crate::acoes::acoes(doc));
    for (_, names) in handler_stubs(doc) {
        for name in names {
            let marker = format!("fn {name}(");
            if !out.contains(&marker) {
                out.push_str(&stub_fn(&name, quem_chama(&origens, &name)));
            }
        }
    }
    out
}

/// `handlers.rs` de um app multi-tela que ainda não existe: os stubs do projeto.
pub fn project_handlers_source(screens: &[ProjectScreen<'_>]) -> String {
    handlers_rs(
        &project_handler_stubs(screens),
        &origens_por_funcao(&crate::acoes::acoes_do_projeto(screens)),
    )
}

/// Como [`merge_handlers`], mas para o `handlers.rs` de um app multi-tela: a
/// numeração vem do conjunto do projeto, então o stub bate com o código gerado.
pub fn merge_handlers_project(existing: &str, screens: &[ProjectScreen<'_>]) -> String {
    let mut out = existing.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let origens = origens_por_funcao(&crate::acoes::acoes_do_projeto(screens));
    let mut vistas: HashSet<String> = HashSet::new();
    for (_, names) in project_handler_stubs(screens) {
        for name in names {
            if !vistas.insert(name.clone()) {
                continue;
            }
            let marker = format!("fn {name}(");
            if !out.contains(&marker) {
                out.push_str(&stub_fn(&name, quem_chama(&origens, &name)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{ComponentNode, DesignDocument, EventBinding, PropertyValue};

    #[test]
    fn merge_handlers_project_keeps_user_code_and_uses_project_names() {
        let mut project = AppProject::new("loja");
        project.add_screen("Cadastro");
        let mut primeira = DesignDocument::new("TelaPrincipal");
        primeira.root.children.push(clicavel("Entrar"));
        let mut segunda = DesignDocument::new("Cadastro");
        segunda.root.children.push(clicavel("Entrar"));
        let telas = [("TelaPrincipal", &primeira), ("Cadastro", &segunda)];
        let existing =
            "pub fn entrar_on_click(app: &mut App) {\n    app.message(\"meu código\");\n}\n";
        let merged = merge_handlers_project(existing, &telas);
        assert!(merged.contains("meu código"), "o código do usuário fica");
        assert!(merged.contains("pub fn entrar_2_on_click(app: &mut App)"));
        assert_eq!(
            merged
                .matches("pub fn entrar_on_click(app: &mut App)")
                .count(),
            1
        );
    }

    #[test]
    fn project_handlers_source_uses_the_project_wide_names() {
        let mut project = AppProject::new("loja");
        project.add_screen("Cadastro");
        let mut primeira = DesignDocument::new("TelaPrincipal");
        primeira.root.children.push(clicavel("Entrar"));
        let mut segunda = DesignDocument::new("Cadastro");
        segunda.root.children.push(clicavel("Entrar"));
        let telas = [("TelaPrincipal", &primeira), ("Cadastro", &segunda)];
        let fonte = project_handlers_source(&telas);
        assert!(fonte.contains("pub fn entrar_on_click(app: &mut App)"));
        assert!(fonte.contains("pub fn entrar_2_on_click(app: &mut App)"));
    }

    #[test]
    fn navigation_target_becomes_generated_screen_switch() {
        let mut doc = DesignDocument::new("TelaPrincipal");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        button.events.push(EventBinding {
            source: button.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("entrar_on_click".into()),
            nav: Some(aether_core::NavTarget::to("Cadastro", NavMode::Push)),
            cursor: None,
        });
        doc.root.children.push(button);
        let ui = ui_source(&doc);
        assert!(
            ui.contains(".on_click(|app| {"),
            "o clique precisa virar callback: {ui}"
        );
        assert!(ui.contains("crate::handlers::entrar_on_click(app);"));
        assert!(ui.contains("app.push(\"Cadastro\");"));
    }

    #[test]
    fn shared_handler_name_gets_a_single_stub() {
        let mut doc = DesignDocument::new("Tela");
        for nome in ["Um", "Dois"] {
            let mut button = ComponentNode::new(ComponentType::Button).with_name(nome);
            button.events.push(EventBinding {
                source: button.id,
                event_name: "onClick".into(),
                handler: EventHandler::CallFunction("salvar".into()),
                nav: None,
                cursor: None,
            });
            doc.root.children.push(button);
        }
        let handlers = handlers_source(&doc);
        assert_eq!(
            handlers.matches("pub fn salvar(app: &mut App)").count(),
            1,
            "botões na mesma função geram uma função só: {handlers}"
        );
    }

    #[test]
    fn o_stub_gerado_diz_quem_o_chama() {
        let mut doc = DesignDocument::new("Tela");
        for nome in ["Um", "Dois"] {
            let mut button = ComponentNode::new(ComponentType::Button).with_name(nome);
            button.events.push(EventBinding {
                source: button.id,
                event_name: "onClick".into(),
                handler: EventHandler::CallFunction("salvar".into()),
                nav: None,
                cursor: None,
            });
            doc.root.children.push(button);
        }
        let handlers = handlers_source(&doc);
        assert!(
            handlers.contains(
                "/// chamado por: Tela · Um [onClick]\n/// chamado por: Tela · Dois [onClick]\npub fn salvar(app: &mut App) {"
            ),
            "o arquivo responde \"como cheguei aqui\": {handlers}"
        );
        let mergeado = merge_handlers("pub fn outra(app: &mut App) {}\n", &doc);
        assert!(
            mergeado
                .contains("/// chamado por: Tela · Um [onClick]\n/// chamado por: Tela · Dois [onClick]\npub fn salvar(app: &mut App) {"),
            "o merge acrescenta o mesmo cabeçalho: {mergeado}"
        );
    }

    #[test]
    fn generate_project_wires_every_screen_into_one_app() {
        let mut project = AppProject::new("loja");
        project.add_screen("Cadastro");
        let mut primeira = DesignDocument::new("TelaPrincipal");
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        botao.events.push(EventBinding {
            source: botao.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("entrar_on_click".into()),
            nav: Some(aether_core::NavTarget::to("Cadastro", NavMode::Push)),
            cursor: None,
        });
        primeira.root.children.push(botao);
        let mut segunda = DesignDocument::new("Cadastro");
        segunda.root.children.push(clicavel("Entrar"));
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &primeira), ("Cadastro", &segunda)],
            &CodegenConfig {
                project_name: "loja".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert!(paths.contains(&"src/screens/tela_principal.rs"));
        assert!(paths.contains(&"src/screens/cadastro.rs"));
        assert!(paths.contains(&"src/screens/mod.rs"));
        assert!(!paths.contains(&"src/theme.rs"), "o tema vive na tela");
        let main = content(&files, "src/main.rs");
        assert!(main.contains("aether_runtime::run_project("));
        assert!(main.contains("\"loja\""));
        assert!(main.contains("(\"Cadastro\", screens::cadastro::screen),"));
        assert!(content(&files, "src/screens/mod.rs").contains("pub mod cadastro;"));
        // duas telas com botão "Entrar" não podem colidir no handlers.rs
        let handlers = content(&files, "src/handlers.rs");
        assert!(handlers.contains("pub fn entrar_on_click(app: &mut App)"));
        assert!(handlers.contains("pub fn entrar_2_on_click(app: &mut App)"));
        assert!(
            content(&files, "src/screens/cadastro.rs").contains("entrar_2_on_click"),
            "a segunda tela usa o próprio nome"
        );
        let primeira_rs = content(&files, "src/screens/tela_principal.rs");
        assert!(primeira_rs.contains("pub fn screen() -> (Widget, StyleContext)"));
        assert!(primeira_rs.contains("app.push(\"Cadastro\");"));
    }

    /// A fonte do manifesto chega no app como registro aberto e a ligação da tela
    /// como `.bind(fonte, campo)` — o par `TClientDataSet` + `TDataSource`.
    #[test]
    fn projeto_com_fonte_gera_o_registro_e_a_ligacao() {
        use aether_core::{DataBind, DataSource, FieldType};
        let mut project = AppProject::new("loja");
        let mut fonte = DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_field("itens", FieldType::Inteiro)
            .with_field("total", FieldType::Decimal)
            .with_field("pago", FieldType::Logico)
            .with_field("emitido", FieldType::Data)
            .with_origem("dados/pedidos.csv");
        fonte.push_bruto(&["Ana", "2", "10,50", "sim", "2026-12-21"]);
        fonte.push_bruto(&["Bruno", "", "15", "", ""]);
        project.sources.push(fonte);
        let mut tela = DesignDocument::new("TelaPrincipal");
        let mut rotulo = ComponentNode::new(ComponentType::Text).with_name("Cliente");
        rotulo.data_bind = Some(DataBind {
            fonte: "pedido".into(),
            campo: "cliente".into(),
        });
        tela.root.children.push(rotulo);
        let mut caixa = ComponentNode::new(ComponentType::ComboBox).with_name("Fornecedor");
        caixa.data_bind = Some(DataBind {
            fonte: "pedido".into(),
            campo: "cliente".into(),
        });
        tela.root.children.push(caixa);
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &tela)],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        let data = content(&files, "src/data.rs");
        assert!(data.contains("pub fn fontes() -> Vec<(&'static str, Dataset)>"));
        assert!(data.contains("Dataset::novo(\"pedido\")"));
        assert!(data.contains(".coluna(\"total\", FieldType::Decimal)"));
        assert!(
            data.contains(
                ".linha(vec![DataValue::texto(\"Ana\"), DataValue::Inteiro(2), DataValue::decimal(10.5), DataValue::logico(true), DataValue::data(\"2026-12-21\")])"
            ),
            "o texto do CSV entra pelo tipo da coluna: {data}"
        );
        assert!(
            data.contains(
                ".linha(vec![DataValue::texto(\"Bruno\"), DataValue::Vazio, DataValue::decimal(15.0), DataValue::Vazio, DataValue::Vazio])"
            ),
            "célula vazia é Vazio, nunca zero: {data}"
        );
        let main = content(&files, "src/main.rs");
        assert!(main.contains("mod data;\nmod handlers;\nmod screens;\n"));
        assert!(main.contains("aether_runtime::run_project_data("));
        assert!(main.contains("data::fontes());"));
        assert!(
            content(&files, "src/screens/tela_principal.rs")
                .contains(".bind(\"pedido\", \"cliente\")")
        );
        let tela_gerada = content(&files, "src/screens/tela_principal.rs");
        assert!(
            tela_gerada.contains("Widget::combo_box(\"Fornecedor\")"),
            "a caixa vira combo_box: {tela_gerada}"
        );
        assert_eq!(
            tela_gerada
                .matches(".bind(\"pedido\", \"cliente\")")
                .count(),
            2,
            "o ComboBox leva a ligação dele também, não só o Texto"
        );
    }

    /// A fonte com conector busca no arquivo ao abrir o app e guarda o manifesto
    /// como reserva — é o que o `aether-data` acrescenta ao gerado.
    #[test]
    fn o_conector_gera_busca_na_abertura_e_a_dependencia() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("sqlite:loja.db#clientes"),
        );
        let tela = DesignDocument::new("TelaPrincipal");
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &tela)],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-ide/crates/aether-runtime".into(),
            },
        )
        .unwrap();
        let data = content(&files, "src/data.rs");
        assert!(
            data.contains("fn aberta(origem: &str, reserva: Dataset) -> Dataset"),
            "{data}"
        );
        assert!(
            data.contains(
                "aether_data::fonte(reserva.nome(), origem, &aether_data::base_do_app())"
            ),
            "{data}"
        );
        assert!(data.contains("\"sqlite:../loja.db#clientes\""), "{data}");
        assert!(
            data.contains("usando as linhas do manifesto"),
            "a reserva do manifesto não pode sumir: {data}"
        );
        assert!(
            data.contains("use aether_runtime::prelude::*;"),
            "Dataset vem do runtime: {data}"
        );
        let cargo = content(&files, "Cargo.toml");
        assert!(
            cargo.contains("aether-data = { path = \"../aether-ide/crates/aether-data\" }"),
            "{cargo}"
        );
        assert!(
            cargo.contains("aether-runtime = { path = \"../aether-ide/crates/aether-runtime\" }"),
            "{cargo}"
        );
    }

    /// O recuo gerado tem que ser código válido: o snapshot abaixo é o que o
    /// `rustfmt` aceitaria, não só um `contains` solto.
    #[test]
    fn a_busca_sai_recuada_como_rust_valido() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("csv:dados/clientes.csv"),
        );
        let mut fonte_com_linha = DataSource::new("reserva")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:dados/reserva.csv");
        fonte_com_linha.push_bruto(&["3"]);
        project.sources.push(fonte_com_linha);
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        // Snapshot do arquivo inteiro: o recuo errado é Rust inválido, e um
        // `contains` solto não pega isso.
        assert_eq!(
            content(&files, "src/data.rs"),
            r#"// Gerado pelo Aether IDE a partir do projeto — não edite este arquivo.
// Os dados vivem no manifesto e no conector: ao abrir, o app busca a origem
// externa e cai nas linhas gravadas quando ela não está.
#![allow(dead_code)]

use aether_runtime::prelude::*;

/// Fonte com conector externo: busca as linhas de verdade e, se a origem não
/// abre — notebook offline, servidor fora do ar, arquivo movido — fica com as
/// linhas que o manifesto guardou. O app abre sempre.
fn aberta(origem: &str, reserva: Dataset) -> Dataset {
    match aether_data::fonte(reserva.nome(), origem, &aether_data::base_do_app()) {
        Ok(dados) => Dataset::desde(&dados),
        Err(erro) => {
            eprintln!(
                "conector {}: {erro} — usando as linhas do manifesto",
                reserva.nome()
            );
            reserva
        }
    }
}

/// As fontes do projeto, por nome — é assim que a tela ligada acha o registro.
pub fn fontes() -> Vec<(&'static str, Dataset)> {
    vec![
        (
            "clientes",
            aberta(
                "csv:../dados/clientes.csv",
                Dataset::novo("clientes")
                    .coluna("id", FieldType::Inteiro),
            ),
        ),
        (
            "reserva",
            aberta(
                "csv:../dados/reserva.csv",
                Dataset::novo("reserva")
                    .coluna("id", FieldType::Inteiro)
                    .linha(vec![DataValue::Inteiro(3)]),
            ),
        ),
    ]
}
"#
        );
    }

    /// Fonte com conector e prazo: o app gerado leva o relógio (`vivas()`) e a função
    /// que reabre a origem (`recarregar`), e o `main` pede `run_project_vivo`. É o que
    /// faz a tela acompanhar a origem com a janela parada.
    #[test]
    fn a_fonte_com_prazo_gera_o_relogio_e_a_recarga() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("csv:dados/clientes.csv")
                .with_ttl(30),
        );
        // Conector sem prazo abre na abertura, mas não entra no relógio.
        project.sources.push(
            DataSource::new("parada")
                .with_field("id", FieldType::Inteiro)
                .with_origem("csv:dados/parada.csv"),
        );
        let files = gerar(&project);
        let data = content(&files, "src/data.rs");
        assert!(
            data.contains(
                "pub fn vivas() -> Vec<(&'static str, &'static str, u32)> {\n    vec![\n        (\"clientes\", \"csv:../dados/clientes.csv\", 30),\n    ]\n}"
            ),
            "o relógio leva a origem rebasada e só as fontes vivas: {data}"
        );
        assert!(
            data.contains("pub fn recarregar(nome: &str, origem: &str) -> Result<Dataset, String>"),
            "{data}"
        );
        assert!(
            data.contains("aether_data::fonte("),
            "a recarga abre o conector de verdade, não a reserva: {data}"
        );
        let main = content(&files, "src/main.rs");
        assert!(main.contains("aether_runtime::run_project_vivo("), "{main}");
        assert!(main.contains("data::fontes(),"), "{main}");
        assert!(main.contains("data::vivas(),"), "{main}");
        assert!(
            main.contains("data::recarregar"),
            "o runtime recebe a função que reabre a origem: {main}"
        );
    }

    /// `ttl: 0` é parada: o manifesto guarda o número e o app não recarrega — nem o
    /// relógio nem a entrada viva do runtime.
    #[test]
    fn o_prazo_zero_deixa_a_fonte_fora_do_relogio() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("csv:dados/clientes.csv")
                .with_ttl(0),
        );
        let files = gerar(&project);
        let data = content(&files, "src/data.rs");
        assert!(
            data.contains("aberta("),
            "o conector continua abrindo na abertura: {data}"
        );
        assert!(!data.contains("pub fn vivas()"), "{data}");
        assert!(!data.contains("pub fn recarregar"), "{data}");
        let main = content(&files, "src/main.rs");
        assert!(main.contains("aether_runtime::run_project_data("), "{main}");
        assert!(!main.contains("run_project_vivo"), "{main}");
    }

    /// O app com fonte viva compila contra o runtime de verdade: `run_project_vivo`,
    /// `data::vivas()` e `data::recarregar` têm que bater de tipos — não basta
    /// aparecerem no texto gerado.
    #[test]
    fn o_app_com_fonte_viva_compila_com_o_relogio() {
        use aether_core::{DataSource, FieldType};
        use std::process::Command;
        let mut project = AppProject::new("loja");
        let mut fonte = DataSource::new("clientes")
            .with_field("cliente", FieldType::Texto)
            .with_origem("csv:dados/clientes.csv")
            .with_ttl(30);
        fonte.push_bruto(&["Ana"]);
        project.sources.push(fonte);
        let out_dir = std::env::temp_dir().join("aether-codegen-vivo");
        let _ = std::fs::remove_dir_all(&out_dir);
        let files = gerar_com_runtime(&project);
        assert!(
            content(&files, "src/main.rs").contains("aether_runtime::run_project_vivo("),
            "o app com fonte viva tem que pedir o relógio ao runtime"
        );
        for file in &files {
            let path = out_dir.join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &file.content).unwrap();
        }
        let status = Command::new("cargo")
            .args(["check", "--offline", "--quiet"])
            .current_dir(&out_dir)
            .env(
                "CARGO_TARGET_DIR",
                std::env::temp_dir().join("aether-codegen-vivo-target"),
            )
            .status()
            .expect("cargo disponível");
        assert!(status.success(), "o app com fonte viva não compila");
    }

    /// A fonte que declara operação de escrita ganha `enviar_<nome>` no `src/data.rs` do app,
    /// falando com `aether_data::enviar_por` — e o texto gerado não leva segredo nenhum.
    #[test]
    fn a_operacao_de_escrita_vira_um_enviar_no_app() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_field("cliente", FieldType::Texto)
            .with_origem("https://api.loja.test/pedidos{Authorization: Bearer %LOJA_TOKEN%}")
            .with_escrita("put https://api.loja.test/pedidos/{id}");
        fonte.push_bruto(&["7", "Ana"]);
        project.sources.push(fonte);

        let data = content(&gerar_com_runtime(&project), "src/data.rs");

        assert!(
            data.contains("pub fn enviar_clientes(app: &App) -> Result<String, String> {"),
            "{data}"
        );
        assert!(data.contains("aether_data::enviar_por("), "{data}");
        assert!(
            data.contains("&fonte.no_cursor()"),
            "o registro mandado é o do cursor, como no Post do Delphi: {data}"
        );
        assert!(
            data.contains("\"PUT https://api.loja.test/pedidos/{id}\""),
            "a forma canônica vai para o código: {data}"
        );
        assert!(
            data.contains("https://api.loja.test/pedidos{Authorization: Bearer %LOJA_TOKEN%}"),
            "a origem do app é a mesma declarada, com o %VAR% escrito: {data}"
        );
        assert!(
            !data.contains("Bearer ey") && !data.to_lowercase().contains("token ="),
            "o valor do segredo nunca entra no código: {data}"
        );
        let cargo = content(&gerar_com_runtime(&project), "Cargo.toml");
        assert!(
            cargo.contains("aether-data"),
            "fonte com operação precisa do crate de dados: {cargo}"
        );
    }

    /// Prova do ruído zero: sem `escrita` declarada, o `src/data.rs` do app é o mesmo arquivo
    /// de antes — a fase acrescenta o envio no fim e não reescreve nada.
    #[test]
    fn a_fonte_sem_operacao_nao_ganha_envio() {
        use aether_core::{DataSource, FieldType};
        let base = || {
            let mut fonte = DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("https://api.loja.test/pedidos{Authorization: Bearer %LOJA_TOKEN%}");
            fonte.push_bruto(&["7"]);
            fonte
        };
        let mut sem_operacao = AppProject::new("loja");
        sem_operacao.sources.push(base());
        let antes = content(&gerar_com_runtime(&sem_operacao), "src/data.rs");
        assert!(!antes.contains("enviar_"), "{antes}");
        assert!(!antes.contains("no_cursor"), "{antes}");

        let mut com_operacao = AppProject::new("loja");
        let mut fonte = base();
        fonte.escrita = Some("PATCH https://api.loja.test/pedidos/{id}".into());
        com_operacao.sources.push(fonte);
        let depois = content(&gerar_com_runtime(&com_operacao), "src/data.rs");
        assert!(depois.contains("pub fn enviar_clientes"), "{depois}");
        assert!(
            depois.len() > antes.len() && depois.contains(&antes),
            "o envio é acrescentado ao arquivo de sempre, nada é reescrito"
        );
    }

    /// Operação sem lugar não vira app: a validação do core — dona da regra — corta a geração
    /// com o nome do que o autor escreveu, em vez de gerar um `enviar_` que sempre erraria.
    #[test]
    fn a_operacao_fora_do_lugar_recusa_a_geracao() {
        use aether_core::{DataSource, FieldType};
        let casos = [
            (
                "csv:dados/clientes.csv",
                "PUT https://api.loja.test/pedidos/{id}",
                "não tem onde escrever",
            ),
            (
                "planilha do chefe",
                "PUT https://api.loja.test/pedidos/{id}",
                "não tem onde escrever",
            ),
            (
                "https://api.loja.test/pedidos",
                "PUT api.loja.test/pedidos/{id}",
                "não é um endereço",
            ),
            (
                "https://api.loja.test/pedidos",
                "PATCH https://api.loja.test/pedidos/{cliente}",
                "pede {cliente}",
            ),
        ];
        for (origem, escrita, recusa) in casos {
            let mut project = AppProject::new("loja");
            let mut fonte = DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem(origem)
                .with_escrita(escrita);
            fonte.push_bruto(&["7"]);
            project.sources.push(fonte);
            let erro = generate_project(
                &project,
                &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
                &CodegenConfig {
                    project_name: "loja_app".into(),
                    runtime_path: "../aether-runtime".into(),
                },
            )
            .expect_err(&format!("{origem} + {escrita} deveria recusar"));
            assert!(erro.contains(recusa), "{erro}");
        }
    }

    /// O `enviar_<fonte>` gerado compila contra o runtime e o aether-data de verdade, e é
    /// chamável do `handlers.rs` do autor — bater no texto não basta.
    #[test]
    fn o_app_com_escrita_compila_com_o_envio() {
        use aether_core::{DataSource, FieldType};
        use std::process::Command;
        let mut project = AppProject::new("loja");
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_field("cliente", FieldType::Texto)
            .with_origem("https://api.loja.test/pedidos{Authorization: Bearer %LOJA_TOKEN%}")
            .with_escrita("PUT https://api.loja.test/pedidos/{id}");
        fonte.push_bruto(&["7", "Ana"]);
        project.sources.push(fonte);
        let out_dir = std::env::temp_dir().join("aether-codegen-escrita");
        let _ = std::fs::remove_dir_all(&out_dir);
        let files = gerar_com_runtime(&project);
        for file in &files {
            let path = out_dir.join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &file.content).unwrap();
        }
        // O handler é o que o autor escreve: chamar `data::enviar_clientes` com `&mut App` tem
        // que ser emprestável, senão a função gerada é enfeite.
        let caminho = out_dir.join("src/handlers.rs");
        let mut texto = std::fs::read_to_string(&caminho).unwrap();
        texto.push_str(
            "\npub fn on_salvar(app: &mut App) {\n    match crate::data::enviar_clientes(app) {\n        \
             Ok(resumo) => app.message(&resumo),\n        Err(erro) => app.message(&erro),\n    \
             }\n}\n",
        );
        std::fs::write(&caminho, texto).unwrap();
        let status = Command::new("cargo")
            .args(["check", "--offline", "--quiet"])
            .current_dir(&out_dir)
            .env(
                "CARGO_TARGET_DIR",
                std::env::temp_dir().join("aether-codegen-escrita-target"),
            )
            .status()
            .expect("cargo disponível");
        assert!(status.success(), "o app com escrita não compila");
    }

    /// Origem que não é conector é nota de exibição: o app continua só com o
    /// manifesto e não ganha dependência de SQLite nem de HTTPS.
    #[test]
    fn a_nota_de_exibicao_nao_pede_aether_data() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("planilha do chefe"),
        );
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        let data = content(&files, "src/data.rs");
        assert!(!data.contains("aberta("), "{data}");
        assert!(!data.contains("aether_data"), "{data}");
        assert!(
            !content(&files, "Cargo.toml").contains("aether-data"),
            "sem conector, sem dependência"
        );
        // O caminho pelado que a Fase 21 gravava é conector, e sai canonizado.
        project.sources[0].origem = Some("dados/clientes.csv".into());
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        assert!(
            content(&files, "src/data.rs").contains("\"csv:../dados/clientes.csv\""),
            "a origem pelada vira csv: no gerado"
        );
    }

    /// Conector que escreve no banco alheio não gera app: a mensagem é a mesma que
    /// o relatório F6 dá.
    #[test]
    fn o_conector_que_escreve_recusa_a_geracao() {
        use aether_core::{DataSource, FieldType};
        let mut project = AppProject::new("loja");
        project.sources.push(
            DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("sqlite:loja.db#DELETE FROM clientes"),
        );
        let erro = generate_project(
            &project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap_err();
        assert!(erro.contains("clientes"), "{erro}");
        assert!(erro.contains("não é leitura"), "{erro}");
    }

    /// Sem fonte declarada o app sai byte a byte como antes da Fase 20.
    #[test]
    fn projeto_sem_fonte_nao_ganha_codigo_de_dados() {
        let project = AppProject::new("loja");
        let tela = DesignDocument::new("TelaPrincipal");
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &tela)],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        assert!(
            !files.iter().any(|file| file.path == "src/data.rs"),
            "projeto sem fonte não tem src/data.rs"
        );
        let main = content(&files, "src/main.rs");
        assert!(main.contains("mod handlers;\nmod screens;\n"));
        assert!(main.contains("aether_runtime::run_project("));
        assert!(!main.contains("run_project_data"));
    }

    /// O botão de cursor declarado no designer vira chamada no registro — os
    /// `First/Next/Prior/Last/Post` do `TDataSource`, sem escrever handler.
    #[test]
    fn acao_de_cursor_vira_chamada_na_acao() {
        use aether_core::{CursorAction, CursorOp};
        let mut doc = DesignDocument::new("Pedido");
        let mut proximo = ComponentNode::new(ComponentType::Button).with_name("Proximo");
        proximo.events.push(EventBinding {
            source: proximo.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("proximo_on_click".into()),
            nav: None,
            cursor: Some(CursorAction::novo("pedido", CursorOp::Proximo)),
        });
        let mut salvar = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        salvar.events.push(EventBinding {
            source: salvar.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("salvar_on_click".into()),
            nav: Some(aether_core::NavTarget::to("Cardapio", NavMode::Replace)),
            cursor: Some(CursorAction::novo("pedido", CursorOp::Postar)),
        });
        doc.root.children.push(proximo);
        doc.root.children.push(salvar);
        let ui = ui_source(&doc);
        assert!(
            ui.contains("if let Some(fonte) = app.fonte_mut(\"pedido\") { fonte.proximo(); }"),
            "{ui}"
        );
        assert!(ui.contains("fonte.postar();"));
        assert!(ui.contains("app.goto(\"Cardapio\");"));
        // o cursor anda antes de trocar de tela: postar é parte da ação de sair
        let posto = ui.find("fonte.postar();").unwrap();
        let goto = ui.find("app.goto(\"Cardapio\");").unwrap();
        assert!(posto < goto, "{ui}");
    }

    #[test]
    fn generated_multi_screen_project_passes_cargo_check() {
        use aether_core::{DataBind, DataSource, FieldType};
        use std::path::PathBuf;
        use std::process::Command;
        let mut project = AppProject::new("loja");
        project.add_screen("Cadastro");
        let mut fonte = DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_field("total", FieldType::Decimal);
        fonte.push_bruto(&["Ana", "90"]);
        fonte.push_bruto(&["Bruno", "15"]);
        project.sources.push(fonte);
        let mut primeira = DesignDocument::new("TelaPrincipal");
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        botao.events.push(EventBinding {
            source: botao.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("entrar_on_click".into()),
            nav: Some(aether_core::NavTarget::to("Cadastro", NavMode::Push)),
            cursor: None,
        });
        primeira.root.children.push(botao);
        let mut segunda = DesignDocument::new("Cadastro");
        let mut voltar = ComponentNode::new(ComponentType::Button).with_name("Voltar");
        voltar.events.push(EventBinding {
            source: voltar.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("voltar_on_click".into()),
            nav: Some(aether_core::NavTarget::back()),
            cursor: Some(aether_core::CursorAction::novo(
                "pedido",
                aether_core::CursorOp::Anterior,
            )),
        });
        segunda.root.children.push(voltar);
        let mut cliente = ComponentNode::new(ComponentType::Text).with_name("Cliente");
        cliente.data_bind = Some(DataBind {
            fonte: "pedido".into(),
            campo: "cliente".into(),
        });
        segunda.root.children.push(cliente);
        segunda.styles.define("cartao", &["card", "p-4"]);
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest
            .parent()
            .unwrap()
            .join("aether-runtime")
            .display()
            .to_string()
            .replace('\\', "/");
        let out_dir = std::env::temp_dir().join("aether-codegen-projeto");
        let _ = std::fs::remove_dir_all(&out_dir);
        let files = generate_project(
            &project,
            &[("TelaPrincipal", &primeira), ("Cadastro", &segunda)],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: runtime,
            },
        )
        .unwrap();
        assert!(
            content(&files, "src/main.rs").contains("aether_runtime::run_project_data("),
            "o app com fonte tem que abrir o registro no runtime"
        );
        for file in &files {
            let path = out_dir.join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &file.content).unwrap();
        }
        let status = Command::new("cargo")
            .args(["check", "--offline", "--quiet"])
            .current_dir(&out_dir)
            .env(
                "CARGO_TARGET_DIR",
                std::env::temp_dir().join("aether-codegen-projeto-target"),
            )
            .status()
            .expect("cargo disponível");
        assert!(status.success(), "o app multi-tela gerado não compila");
    }

    /// Gera o projeto com uma tela só, para ler o texto dos arquivos gerados.
    fn gerar(project: &AppProject) -> Vec<GeneratedFile> {
        generate_project(
            project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap()
    }

    /// Igual, mas apontando para o runtime e o `aether-data` do workspace — é o que o
    /// `cargo check` do app gerado precisa para compilar de verdade.
    fn gerar_com_runtime(project: &AppProject) -> Vec<GeneratedFile> {
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest
            .parent()
            .unwrap()
            .join("aether-runtime")
            .display()
            .to_string()
            .replace('\\', "/");
        generate_project(
            project,
            &[("TelaPrincipal", &DesignDocument::new("TelaPrincipal"))],
            &CodegenConfig {
                project_name: "loja_app".into(),
                runtime_path: runtime,
            },
        )
        .unwrap()
    }

    fn content(files: &[GeneratedFile], path: &str) -> String {
        files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("faltou o arquivo gerado: {path}"))
            .content
            .clone()
    }

    fn sample_doc() -> DesignDocument {
        let mut doc = DesignDocument::new("Tela Principal");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Botão_1");
        button.layout.x = 20.0;
        button.layout.y = 40.0;
        button.layout.width = Dimension::Px(120.0);
        button.layout.height = Dimension::Px(44.0);
        button
            .properties
            .set("label", PropertyValue::String("Entrar".into()));
        let mut edit = ComponentNode::new(ComponentType::TextInput).with_name("Campo_2");
        edit.layout.x = 20.0;
        edit.layout.y = 100.0;
        edit.layout.width = Dimension::Percent(50.0);
        edit.layout.height = Dimension::Px(44.0);
        edit.properties
            .set("text", PropertyValue::String("oi".into()));
        doc.root.children.push(button);
        doc.root.children.push(edit);
        programar_tudo(&mut doc);
        doc
    }

    /// Como se o autor tivesse criado a função de cada evento ainda sem vínculo.
    fn programar_tudo(doc: &mut DesignDocument) {
        fn atribuir(node: &mut ComponentNode, nomes: &[crate::acoes::EventoNominado]) {
            for nome in nomes.iter().filter(|nome| nome.id == node.id) {
                if !node.events.iter().any(|b| b.event_name == nome.evento) {
                    node.events.push(EventBinding::new(
                        node.id,
                        &nome.evento,
                        EventHandler::CallFunction(nome.funcao.clone()),
                    ));
                }
            }
            for child in &mut node.children {
                atribuir(child, nomes);
            }
        }
        let nomes = crate::acoes::eventos_nominados(doc);
        atribuir(&mut doc.root, &nomes);
    }

    /// Botão com o clique atribuído sem nome batizado: a geração usa o nome derivado.
    fn clicavel(nome: &str) -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::Button).with_name(nome);
        node.events.push(EventBinding::new(
            node.id,
            "onClick",
            EventHandler::RustCode(String::new()),
        ));
        node
    }

    #[test]
    fn evento_sem_atribuicao_nao_gera_funcao_nem_ligacao() {
        let mut doc = DesignDocument::new("Tela");
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Salvar"));
        assert!(!ui_source(&doc).contains("crate::handlers"));
        assert!(!handlers_source(&doc).contains("pub fn"));
        let escritas = std::iter::once("salvar_on_click".to_string()).collect();
        assert!(
            ui_source_com(&doc, &escritas).contains(".on_click(crate::handlers::salvar_on_click)")
        );
    }

    #[test]
    fn ui_source_is_deterministic_and_wires_handlers() {
        let doc = sample_doc();
        let first = ui_source(&doc);
        let second = ui_source(&doc);
        assert_eq!(first, second);
        assert!(first.contains("Widget::button(\"Botão_1\")"));
        assert!(first.contains(".rect(20.0, 40.0, 120.0, 44.0)"));
        assert!(first.contains(".label(\"Entrar\")"));
        assert!(first.contains(".on_click(crate::handlers::botao_1_on_click)"));
        assert!(first.contains(".on_long_press(crate::handlers::botao_1_on_long_press)"));
        assert!(first.contains("Widget::text_input(\"Campo_2\")"));
        // Percent(50) do target 360 => 180.0
        assert!(first.contains(".rect(20.0, 100.0, 180.0, 44.0)"));
        assert!(first.contains(".text_value(\"oi\")"));
        assert!(first.contains(".on_change(crate::handlers::campo_2_on_change)"));
    }

    /// A página de abas tem de chegar ao app gerada como árvore: o controle com as abas dentro,
    /// a legenda de cada aba e a casa da página da frente. Um `.selected(0.0)` aqui é o projeto
    /// gerado não compilando, e uma aba solta é a tira sem nada para virar.
    #[test]
    fn a_pagina_de_abas_vira_arvore_no_codigo_gerado() {
        let mut doc = DesignDocument::new("Tela");
        let mut pagina = ComponentNode::new(ComponentType::PageControl).with_name("Painel");
        pagina
            .properties
            .set("selected", PropertyValue::Number(1.0));
        for (nome, legenda) in [("Aba1", "Cartão"), ("Aba2", "Notas")] {
            let mut aba = ComponentNode::new(ComponentType::TabPage).with_name(nome);
            aba.properties
                .set("caption", PropertyValue::String(legenda.into()));
            let mut dentro = ComponentNode::new(ComponentType::Button).with_name("Ok");
            dentro
                .properties
                .set("label", PropertyValue::String("Ok".into()));
            aba = aba.with_child(dentro);
            pagina.children.push(aba);
        }
        doc.root.children.push(pagina);
        let ui = ui_source(&doc);
        assert!(ui.contains("Widget::page_control(\"Painel\")"), "{ui}");
        assert_eq!(ui.matches("Widget::tab_page").count(), 2);
        assert!(ui.contains("Widget::tab_page(\"Aba1\")"));
        assert!(ui.contains(".caption(\"Cartão\")"));
        assert!(ui.contains(".caption(\"Notas\")"));
        assert!(
            ui.contains(".selected(1)"),
            "casa de aba tem de ser inteira"
        );
        assert!(!ui.contains("selected(1.0)"));
        // A aba dentro do controle, não ao lado dele: é a árvore que o runtime recebe.
        assert!(ui.find("Widget::page_control").unwrap() < ui.find("Widget::tab_page").unwrap());
    }

    #[test]
    fn ancora_vai_para_o_codigo_e_preset_nao() {
        let mut doc = DesignDocument::new("Tela");
        let mut fixo = ComponentNode::new(ComponentType::Button).with_name("Fixo");
        fixo.layout.width = Dimension::Px(120.0);
        fixo.layout.height = Dimension::Px(44.0);
        let mut rodape = ComponentNode::new(ComponentType::Text).with_name("Rodape");
        rodape.layout.x = 12.0;
        rodape.layout.y = 600.0;
        rodape.layout.width = Dimension::Px(200.0);
        rodape.layout.height = Dimension::Px(20.0);
        rodape.anchors.bottom = true;
        rodape.anchors.left = true;
        doc.root.children.push(fixo);
        doc.root.children.push(rodape);
        let ui = ui_source(&doc);
        assert_eq!(ui.matches(".anchors(Anchors {").count(), 1);
        assert!(
            ui.contains(".anchors(Anchors { left: true, top: false, right: false, bottom: true })")
        );
    }

    /// O flex só existe no app gerado se chegar no `ui.rs`: o runtime lê o layout do
    /// widget, e o widget vem deste arquivo.
    #[test]
    fn o_flex_do_desenho_vai_para_o_codigo_gerado() {
        let mut doc = DesignDocument::new("Tela");
        doc.root.layout.flex = true;
        doc.root.layout.flex_direction = FlexDirection::Column;
        doc.root.layout.gap = 8.0;
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Botão");
        botao.layout.width = Dimension::Percent(100.0);
        botao.layout.height = Dimension::Px(44.0);
        doc.root.children.push(botao);
        let ui = ui_source(&doc);
        assert!(ui.contains("flex: true"), "{ui}");
        assert!(ui.contains("flex_direction: FlexDirection::Column"), "{ui}");
        assert!(ui.contains("gap: 8.0"), "{ui}");
        // O botão é item de flex: o percentual vai inteiro, não o 360 já resolvido.
        assert!(ui.contains("width: Dimension::Percent(100.0)"), "{ui}");
        assert!(ui.contains("height: Dimension::Px(44.0)"), "{ui}");
        assert!(ui.contains("..LayoutConstraints::default()"), "{ui}");
    }

    /// Documento desenhado antes desta fase não tem flex em nenhum nó: o `ui.rs` dele
    /// não pode ganhar uma linha por causa dela, senão todo app gerado muda de forma.
    #[test]
    fn documento_sem_flex_nao_gera_ruido_de_layout() {
        let ui = ui_source(&sample_doc());
        assert!(!ui.contains(".layout("), "{ui}");
        assert!(!ui.contains("LayoutConstraints"), "{ui}");
        assert!(!ui.contains(".accessible_name("), "{ui}");
        assert!(!ui.contains(".tab_order("), "{ui}");
    }

    /// Propriedade de container só se escreve quando o container é flex; propriedade de
    /// item só se escreve quando o item está dentro de um. Fora disso quem posiciona é
    /// o `.rect`, e o runtime ignora o `layout`.
    #[test]
    fn so_escreve_o_layout_que_tem_dono_no_runtime() {
        let mut doc = DesignDocument::new("Tela");
        doc.root.layout.flex = true;
        let mut painel = ComponentNode::new(ComponentType::Container).with_name("Painel");
        painel.layout.width = Dimension::Px(200.0);
        painel.layout.height = Dimension::Px(80.0);
        let mut dentro = ComponentNode::new(ComponentType::Button).with_name("Dentro");
        dentro.layout.width = Dimension::Px(60.0);
        dentro.layout.height = Dimension::Px(30.0);
        painel.children.push(dentro);
        doc.root.children.push(painel);
        let ui = ui_source(&doc);
        assert!(ui.contains("flex: true"), "{ui}");
        // O painel é item do root flex, então leva a dimensão.
        assert!(ui.contains("width: Dimension::Px(200.0)"), "{ui}");
        // Row é o padrão do design: repeti-lo no código gerado seria ruído.
        assert!(!ui.contains("flex_direction"), "{ui}");
        // O painel não ligou flex: o botão dentro dele não tem dono para a dimensão.
        assert!(!ui.contains("width: Dimension::Px(60.0)"), "{ui}");
    }

    #[test]
    fn numeros_do_codigo_gerado_sao_legiveis() {
        assert_eq!(float(24.0), "24.0");
        assert_eq!(float(0.5), "0.5");
        assert_eq!(float(0.42400002), "0.424");
        assert_eq!(float(0.2187451), "0.2187");
        assert_eq!(float(1.00004), "1.0");
        assert_eq!(float(-3.75), "-3.75");
    }

    #[test]
    fn snake_case_handles_accents_digits_and_keywords() {
        assert_eq!(snake_case("Botão_1"), "botao_1");
        assert_eq!(snake_case("Tela Principal"), "tela_principal");
        assert_eq!(snake_case("2Fase"), "n_2_fase");
        assert_eq!(snake_case("match"), "match_");
        assert_eq!(snake_case("Ção Ã"), "cao_a");
    }

    #[test]
    fn duplicate_component_names_get_unique_handler_prefixes() {
        let mut doc = DesignDocument::new("Tela");
        let a = ComponentNode::new(ComponentType::Button).with_name("Botão");
        let b = ComponentNode::new(ComponentType::Button).with_name("Botão");
        doc.root.children.push(a);
        doc.root.children.push(b);
        programar_tudo(&mut doc);
        let stubs = handler_stubs(&doc);
        let names: Vec<&str> = stubs
            .iter()
            .flat_map(|(_, n)| n.iter().map(String::as_str))
            .collect();
        assert!(names.contains(&"botao_on_click"));
        assert!(names.contains(&"botao_2_on_click"));
    }

    #[test]
    fn scroll_view_vincula_on_scroll() {
        let mut doc = DesignDocument::new("Tela");
        let mut view = ComponentNode::new(ComponentType::ScrollView).with_name("Painel");
        view.layout.width = Dimension::Px(200.0);
        view.layout.height = Dimension::Px(120.0);
        doc.root.children.push(view);
        programar_tudo(&mut doc);
        let ui = ui_source(&doc);
        assert!(ui.contains(".on_scroll(crate::handlers::painel_on_scroll)"));
        let stubs = handler_stubs(&doc);
        let names: Vec<&str> = stubs
            .iter()
            .flat_map(|(_, list)| list.iter().map(String::as_str))
            .collect();
        assert!(names.contains(&"painel_on_scroll"));
    }

    #[test]
    fn bound_handler_names_get_stubs_and_wiring() {
        use aether_core::EventBinding;
        let mut doc = DesignDocument::new("Tela");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Contador");
        button.events.push(EventBinding {
            source: button.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("aumentar".into()),
            nav: None,
            cursor: None,
        });
        doc.root.children.push(button);
        let ui = ui_source(&doc);
        assert!(ui.contains(".on_click(crate::handlers::aumentar)"));
        let stubs = handler_stubs(&doc);
        let names: Vec<&str> = stubs
            .iter()
            .flat_map(|(_, n)| n.iter().map(String::as_str))
            .collect();
        assert!(names.contains(&"aumentar"));
        assert!(!names.contains(&"contador_on_click"));
    }

    #[test]
    fn a_entrada_do_apk_repete_os_modulos_na_raiz() {
        let config = CodegenConfig {
            project_name: "tela_principal".into(),
            runtime_path: "../aether-ide/crates/aether-runtime".into(),
        };
        let files = generate(&sample_doc(), &config).unwrap();
        let android = content(&files, "src/android.rs");
        // O código gerado chama `crate::handlers`: os módulos têm de estar na raiz.
        for linha in ["mod handlers;", "mod theme;", "mod ui;"] {
            assert!(android.contains(linha), "{android}");
        }
        assert!(android.contains("fn android_main("));
        assert!(android.contains("aether_runtime::run_styled("));
        let cargo = content(&files, "Cargo.toml");
        assert!(cargo.contains("name = \"aether_app\"\npath = \"src/android.rs\""));
    }

    #[test]
    fn generated_files_cover_the_project_skeleton() {
        let doc = sample_doc();
        let config = CodegenConfig {
            project_name: "tela_principal".into(),
            runtime_path: "../aether-ide/crates/aether-runtime".into(),
        };
        let files = generate(&doc, &config).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "Cargo.toml",
                "src/main.rs",
                "src/android.rs",
                "src/ui.rs",
                "src/theme.rs",
                "src/handlers.rs"
            ]
        );
        let cargo = &files[0].content;
        assert!(cargo.contains("name = \"tela_principal\""));
        assert!(
            cargo.trim().ends_with("[workspace]"),
            "sem raiz de workspace própria o `cargo run` falha dentro de outro workspace"
        );
        assert!(
            cargo.contains("aether-runtime = { path = \"../aether-ide/crates/aether-runtime\" }")
        );
        let main = content(&files, "src/main.rs");
        assert!(main.contains(
            "aether_runtime::run_styled(\"Tela Principal\", ui::build(), &theme::context());"
        ));
        let theme = content(&files, "src/theme.rs");
        assert!(theme.contains("pub fn context() -> StyleContext"));
        let handlers = content(&files, "src/handlers.rs");
        assert!(handlers.contains("pub fn botao_1_on_click(app: &mut App) {"));
        assert!(handlers.contains("pub fn campo_2_on_change(app: &mut App) {"));
    }

    #[test]
    fn tema_do_documento_vai_para_o_theme_rs() {
        use aether_core::{Color, Shadow, ThemeMode};
        let mut doc = sample_doc();
        doc.mode = ThemeMode::Dark;
        doc.theme
            .set_color("primary", Color::rgba(0.25, 0.5, 0.75, 0.5));
        doc.theme.set_radius("pill", 999.0);
        doc.theme.set_font_size("xl", 24.0);
        doc.theme.set_shadow(
            "glow",
            Shadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 12.0,
                color: Color::rgb(0.0, 0.0, 0.0),
            },
        );
        doc.styles
            .define("botao-laranja", &["bg-orange-500", "rounded-lg"]);
        let src = theme_source(&doc);
        assert!(src.contains("theme.set_color(\"primary\", Color::rgba(0.25, 0.5, 0.75, 0.5));"));
        assert!(src.contains("theme.set_radius(\"pill\", 999.0);"));
        assert!(src.contains("theme.set_font_size(\"xl\", 24.0);"));
        assert!(src.contains("theme.set_shadow(\"glow\", Shadow { offset_x: 0.0, offset_y: 4.0, blur: 12.0, color: Color::rgb(0.0, 0.0, 0.0) });"));
        assert!(
            src.contains("styles.define(\"botao-laranja\", &[\"bg-orange-500\", \"rounded-lg\"]);")
        );
        assert!(src.contains("StyleContext::new(theme, styles, ThemeMode::Dark)"));
    }

    #[test]
    fn classes_vao_para_o_ui_rs_e_o_theme_rs_compila_so() {
        let mut doc = DesignDocument::new("Tela");
        let button = ComponentNode::new(ComponentType::Button)
            .with_name("Botao")
            .with_classes(&["btn-primary", "rounded-lg"]);
        doc.root.children.push(button);
        let ui = ui_source(&doc);
        assert!(ui.contains(".classes(&[\"btn-primary\", \"rounded-lg\"])"));
        // sem tema nem biblioteca o theme.rs continua gerando um contexto válido
        let theme = theme_source(&doc);
        assert!(theme.contains("let styles = StyleSheet::default();"));
        assert!(!theme.contains("theme.set_color"));
    }

    /// Prova de contrato do projeto gerado: `cargo check` no app escrito em
    /// disco, com o runtime do workspace. Compila dependências pesadas, por isso
    /// roda sob `cargo test -p aether-codegen -- --ignored`.
    #[test]
    #[ignore = "compila o runtime inteiro num projeto temporário"]
    fn generated_project_passes_cargo_check() {
        use std::path::PathBuf;
        use std::process::Command;
        let mut doc = sample_doc();
        let mut styled = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        styled.classes = vec!["btn-primary".into(), "shadow-md".into()];
        styled.anchors.left = true;
        styled.anchors.right = true;
        styled.anchors.bottom = true;
        doc.root.children.push(styled);
        doc.theme
            .set_color("primary", aether_core::Color::rgb(0.2, 0.4, 0.9));
        doc.styles.define("cartao", &["card", "p-4"]);
        doc.mode = aether_core::ThemeMode::Dark;
        doc.theme.derive_dark_colors();
        doc.theme
            .set_dark_color("surface", aether_core::Color::rgb(0.11, 0.15, 0.25));
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest
            .parent()
            .unwrap()
            .join("aether-runtime")
            .display()
            .to_string()
            .replace('\\', "/");
        let out_dir = std::env::temp_dir().join("aether-codegen-check");
        let _ = std::fs::remove_dir_all(&out_dir);
        let config = CodegenConfig {
            project_name: "app_gerado".into(),
            runtime_path: runtime,
        };
        let files = generate(&doc, &config).unwrap();
        for file in &files {
            let path = out_dir.join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &file.content).unwrap();
        }
        let ui = std::fs::read_to_string(out_dir.join("src").join("ui.rs")).unwrap();
        assert!(
            ui.contains(".anchors(Anchors { left: true, top: false, right: true, bottom: true })"),
            "o projeto gerado perdeu a âncora"
        );
        let status = Command::new("cargo")
            .args(["check", "--offline", "--quiet"])
            .current_dir(&out_dir)
            .env(
                "CARGO_TARGET_DIR",
                std::env::temp_dir().join("aether-codegen-check-target"),
            )
            .status()
            .expect("cargo disponível");
        assert!(status.success(), "projeto gerado não compila");
    }

    #[test]
    fn merge_handlers_preserves_user_code_and_avoids_duplicates() {
        let doc = sample_doc();
        let initial = handlers_rs(&handler_stubs(&doc), &BTreeMap::new());
        // O stub nasce com o corpo vazio e conta como não escrito.
        let vazio = "pub fn botao_1_on_click(app: &mut App) {\n    \n}";
        assert!(initial.contains(vazio), "{initial}");
        assert!(
            crate::acoes::funcoes_do_arquivo(&initial)
                .iter()
                .all(|f| f.stub)
        );
        let user_edited = initial.replace(
            vazio,
            "pub fn botao_1_on_click(app: &mut App) {\n    app.message(\"olá, usuário!\");\n}",
        );
        let merged = merge_handlers(&user_edited, &doc);
        assert_eq!(merged, user_edited);
        let mut grown = sample_doc();
        let check = ComponentNode::new(ComponentType::CheckBox).with_name("Aceite_9");
        grown.root.children.push(check);
        programar_tudo(&mut grown);
        let merged = merge_handlers(&user_edited, &grown);
        assert!(merged.contains("olá, usuário!"));
        assert!(merged.contains("pub fn aceite_9_on_change(app: &mut App) {"));
        let twice = merge_handlers(&merged, &grown);
        assert_eq!(twice, merged);
    }

    #[test]
    fn handler_lookup_matches_the_names_ui_source_wires() {
        use aether_core::EventBinding;
        let doc = sample_doc();
        let button = doc.root.children[0].clone();
        assert_eq!(
            handler_for_event(&doc, button.id, "onClick").as_deref(),
            Some("botao_1_on_click")
        );
        assert_eq!(
            handler_for_event(&doc, button.id, "onLongPress").as_deref(),
            Some("botao_1_on_long_press")
        );
        assert_eq!(
            default_event_handler(&doc, button.id)
                .as_ref()
                .map(|(e, n)| (e.as_str(), n.as_str())),
            Some(("onClick", "botao_1_on_click"))
        );
        let edit = doc.root.children[1].clone();
        assert_eq!(default_event_handler(&doc, edit.id).unwrap().0, "onChange");
        let mut bound = DesignDocument::new("Tela");
        let mut switch = ComponentNode::new(ComponentType::Switch).with_name("Alertas");
        switch.events.push(EventBinding {
            source: switch.id,
            event_name: "onChange".into(),
            handler: EventHandler::CallFunction("avisar".into()),
            nav: None,
            cursor: None,
        });
        bound.root.children.push(switch);
        let switch_id = bound.root.children[0].id;
        assert_eq!(
            handler_for_event(&bound, switch_id, "onChange").as_deref(),
            Some("avisar")
        );
        let mut plain = DesignDocument::new("Tela");
        plain
            .root
            .children
            .push(ComponentNode::new(ComponentType::GroupBox).with_name("Grupo"));
        let group_id = plain.root.children[0].id;
        // O quadro só tem gestos de lado, e o duplo clique não escolhe nenhum por ele.
        assert_eq!(default_event_handler(&plain, group_id), None);
        assert_eq!(
            handler_for_event(&plain, group_id, "onSwipeLeft").as_deref(),
            Some("grupo_on_swipe_left")
        );
        assert!(handlers_source(&doc).contains("pub fn botao_1_on_click(app: &mut App) {"));
    }

    /// O nome que o autor escreveu no inspetor é o que o leitor fala — e só ele ganha a
    /// linha: um app sem nome escrito gera o mesmo `ui.rs` de antes.
    #[test]
    fn o_nome_acessivel_vai_para_o_widget_so_quem_tem() {
        let mut doc = DesignDocument::new("Tela");
        let mut ok = ComponentNode::new(ComponentType::Button).with_name("Ok");
        ok.accessible_name = Some("Confirmar o pedido".into());
        let mut sem = ComponentNode::new(ComponentType::Button).with_name("Cancelar");
        sem.layout.width = Dimension::Px(80.0);
        sem.layout.height = Dimension::Px(30.0);
        ok.layout.width = Dimension::Px(80.0);
        ok.layout.height = Dimension::Px(30.0);
        doc.root.children.push(ok);
        doc.root.children.push(sem);
        let ui = ui_source(&doc);
        assert!(
            ui.contains(r#".accessible_name("Confirmar o pedido")"#),
            "{ui}"
        );
        assert_eq!(ui.matches(".accessible_name(").count(), 1, "{ui}");
    }

    /// A casa escrita no `TabOrder` do inspeto vai para o widget gerado — e só ela: um
    /// documento sem números não ganha linha.
    #[test]
    fn o_tab_order_vai_para_o_widget_so_quem_tem() {
        let mut doc = DesignDocument::new("Tela");
        let mut ok = ComponentNode::new(ComponentType::Button).with_name("Ok");
        ok.layout.tab_order = Some(0);
        doc.root.children.push(ok);
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Cancelar"));
        let ui = ui_source(&doc);
        assert!(ui.contains(".tab_order(0)"), "{ui}");
        assert_eq!(ui.matches(".tab_order(").count(), 1, "{ui}");
    }
}
