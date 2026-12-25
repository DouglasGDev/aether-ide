//! O projeto multi-tela: o equivalente ao `.dpr` + units do Delphi.
//!
//! Cada tela continua sendo um documento `.aether` independente (formato,
//! validação e undo próprios). O `.aetherproj` guarda só o conjunto: quais telas
//! existem, em que arquivo vivem e qual delas abre o app.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::{AetherError, ComponentNode, DesignDocument, NavMode, NavTarget};

pub const PROJECT_VERSION: u32 = 1;
pub const PROJECT_EXTENSION: &str = "aetherproj";
pub const SCREEN_EXTENSION: &str = "aether";
pub(crate) const MAX_NAME: usize = 64;

/// Palavras que o codegen não pode usar como identificador de tela.
const RESERVED: &[&str] = &[
    "as", "box", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while",
];

/// Uma tela do projeto: o identificador que aparece no designer e no código
/// gerado, mais o arquivo `.aether` relativo à pasta do projeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRef {
    pub name: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppProject {
    pub version: u32,
    pub name: String,
    /// Tela que abre quando o app roda — o form principal do Delphi.
    pub start: String,
    pub screens: Vec<ScreenRef>,
    /// Fontes de dados compartilhadas pelas telas (fase 20).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<crate::DataSource>,
    /// Crates do crates.io que o app usa — ver [`crate::Biblioteca`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bibliotecas: Vec<crate::Biblioteca>,
}

/// Nome de tela precisa virar identificador Rust no código gerado.
pub fn valid_screen_name(name: &str) -> bool {
    valid_ident(name)
}

/// Nome que o codegen pode usar como identificador — fonte de dados e coluna passam
/// por aqui também, só que em minúsculas.
pub fn valid_ident(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_NAME || RESERVED.contains(&name) {
        return false;
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() || c == '_' => {}
        _ => return false,
    }
    name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Base do nome de arquivo de uma tela, sem colisão com o identificador.
fn file_stem(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_alphanumeric() || c == '_' {
            if c.is_ascii_uppercase() && !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

/// `Meu Pedido` → `meu_pedido`: o identificador minúsculo de fonte e de coluna.
pub fn snake_ident(base: &str) -> String {
    file_stem(base)
}

/// Base legítima para identificador de tela: `meu pedido` → `MeuPedido`.
fn screen_ident(base: &str) -> String {
    let mut out = String::new();
    // Espaço e pontuação viram fronteira de palavra: "meu pedido" -> MeuPedido.
    let mut borda = out.is_empty();
    for c in base.chars() {
        if c.is_alphanumeric() {
            out.push(if borda {
                c.to_uppercase().next().unwrap_or(c)
            } else {
                c
            });
            borda = false;
        } else if (c == '_' || c == '-') && !borda {
            out.push('_');
            borda = true;
        } else if !c.is_alphanumeric() {
            borda = true;
        }
    }
    let out = out.trim_matches('_').to_string();
    let out = out.chars().take(MAX_NAME).collect::<String>();
    let Some(primeiro) = out.chars().next() else {
        return "Tela".to_string();
    };
    if primeiro.is_ascii_digit() {
        return format!("Tela{out}");
    }
    if primeiro.is_lowercase() {
        let resto: String = out.chars().skip(1).collect();
        return format!("{}{resto}", primeiro.to_uppercase());
    }
    out
}

impl AppProject {
    pub fn new(name: &str) -> Self {
        let start = "TelaPrincipal".to_string();
        Self {
            version: PROJECT_VERSION,
            name: name.to_string(),
            start: start.clone(),
            screens: vec![ScreenRef {
                name: start,
                file: format!("tela_principal.{SCREEN_EXTENSION}"),
            }],
            sources: Vec::new(),
            bibliotecas: Vec::new(),
        }
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(s: &str) -> Result<Self, AetherError> {
        let project: Self = ron::from_str(s)?;
        project.validate()?;
        Ok(project)
    }

    pub fn names(&self) -> Vec<&str> {
        self.screens.iter().map(|s| s.name.as_str()).collect()
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.screens.iter().position(|s| s.name == name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.index_of(name).is_some()
    }

    pub fn file_of(&self, name: &str) -> Option<&str> {
        self.index_of(name).map(|i| self.screens[i].file.as_str())
    }

    pub fn is_start(&self, name: &str) -> bool {
        self.start == name
    }

    /// Nome livre no projeto: `Tela`, `Tela2`, `Tela3`, …
    pub fn next_name(&self, base: &str) -> String {
        let raiz = screen_ident(base);
        let mut candidato = raiz.clone();
        let mut n = 2;
        while self.contains(&candidato) {
            candidato = format!("{raiz}{n}");
            n += 1;
        }
        candidato
    }

    /// Nome de arquivo único dentro do projeto, com o sufixo que for preciso.
    fn next_file(&self, name: &str) -> String {
        let mut candidato = format!("{}.{}", file_stem(name), SCREEN_EXTENSION);
        let mut n = 2;
        while self.screens.iter().any(|s| s.file == candidato) {
            candidato = format!("{}_{}.{SCREEN_EXTENSION}", file_stem(name), n);
            n += 1;
        }
        candidato
    }

    /// Adiciona uma tela com nome e arquivo livres no projeto.
    pub fn add_screen(&mut self, base: &str) -> ScreenRef {
        let name = self.next_name(base);
        let file = self.next_file(&name);
        let screen = ScreenRef { name, file };
        self.screens.push(screen.clone());
        screen
    }

    /// Cópia vazia de conteúdo mas com o mesmo batismo do Delphi: `Pedido` →
    /// `Pedido_copia` cai no nome seguinte livre.
    pub fn clone_screen(&mut self, name: &str) -> Option<ScreenRef> {
        if !self.contains(name) {
            return None;
        }
        Some(self.add_screen(&format!("{name}_copia")))
    }

    /// Troca o nome da tela e, junto, o arquivo — no Delphi o `.dfm` acompanha a
    /// unit. Erra em vez de apelidar: quem renomeou precisa saber que bateu em
    /// outra tela. Retorna o nome definitivo.
    pub fn rename_screen(&mut self, old: &str, new: &str) -> Result<String, AetherError> {
        let index = self
            .index_of(old)
            .ok_or_else(|| AetherError::InvalidDocument("tela inexistente".into()))?;
        let novo = screen_ident(new);
        if !valid_screen_name(&novo) {
            return Err(AetherError::InvalidDocument(format!(
                "nome de tela inválido: {novo}"
            )));
        }
        if novo == old {
            return Ok(old.to_string());
        }
        if self.contains(&novo) {
            return Err(AetherError::InvalidDocument(format!(
                "já existe uma tela chamada {novo}"
            )));
        }
        let file = self.next_file(&novo);
        self.screens[index] = ScreenRef { name: novo, file };
        if self.start == old {
            self.start = self.screens[index].name.clone();
        }
        Ok(self.screens[index].name.clone())
    }

    /// Remove uma tela; a última do projeto fica onde está — um app sem tela
    /// não tem o que rodar.
    pub fn remove_screen(&mut self, name: &str) -> Result<(), AetherError> {
        let Some(index) = self.index_of(name) else {
            return Err(AetherError::InvalidDocument("tela inexistente".into()));
        };
        if self.screens.len() == 1 {
            return Err(AetherError::InvalidDocument(
                "o projeto precisa de pelo menos uma tela".into(),
            ));
        }
        self.screens.remove(index);
        if self.start == name {
            self.start = self.screens[0].name.clone();
        }
        Ok(())
    }

    pub fn set_start(&mut self, name: &str) -> Result<(), AetherError> {
        if !self.contains(name) {
            return Err(AetherError::InvalidDocument("tela inexistente".into()));
        }
        self.start = name.to_string();
        Ok(())
    }

    /// Move uma tela na lista — a ordem é a ordem do seletor de telas do IDE.
    pub fn move_screen(&mut self, name: &str, delta: isize) {
        let Some(from) = self.index_of(name) else {
            return;
        };
        let len = self.screens.len() as isize;
        let to = (from as isize + delta).clamp(0, len - 1) as usize;
        if to != from {
            self.screens.swap(from, to);
        }
    }

    pub fn validate(&self) -> Result<(), AetherError> {
        if self.version != PROJECT_VERSION {
            return Err(AetherError::InvalidDocument(
                "unsupported project version".into(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(AetherError::InvalidDocument("nome do projeto vazio".into()));
        }
        if self.screens.is_empty() {
            return Err(AetherError::InvalidDocument(
                "o projeto não tem telas".into(),
            ));
        }
        for (casa, biblioteca) in self.bibliotecas.iter().enumerate() {
            biblioteca.validar()?;
            if self.bibliotecas[..casa]
                .iter()
                .any(|outra| outra.mesma(&biblioteca.nome))
            {
                return Err(AetherError::InvalidDocument(format!(
                    "biblioteca repetida: {}",
                    biblioteca.nome
                )));
            }
        }
        let mut nomes = std::collections::HashSet::new();
        let mut arquivos = std::collections::HashSet::new();
        for screen in &self.screens {
            if !valid_screen_name(&screen.name) {
                return Err(AetherError::InvalidDocument(format!(
                    "nome de tela inválido: {}",
                    screen.name
                )));
            }
            if !nomes.insert(screen.name.as_str()) {
                return Err(AetherError::InvalidDocument(format!(
                    "tela repetida: {}",
                    screen.name
                )));
            }
            if !screen.file.ends_with(&format!(".{SCREEN_EXTENSION}")) || screen.file.is_empty() {
                return Err(AetherError::InvalidDocument(format!(
                    "arquivo de tela inválido: {}",
                    screen.file
                )));
            }
            if screen.file.contains("..") || Path::new(&screen.file).is_absolute() {
                return Err(AetherError::InvalidDocument(format!(
                    "a tela precisa viver dentro da pasta do projeto: {}",
                    screen.file
                )));
            }
            if !arquivos.insert(screen.file.as_str()) {
                return Err(AetherError::InvalidDocument(format!(
                    "duas telas no mesmo arquivo: {}",
                    screen.file
                )));
            }
        }
        if !self.contains(&self.start) {
            return Err(AetherError::InvalidDocument(format!(
                "a tela inicial não existe: {}",
                self.start
            )));
        }
        self.validate_sources()?;
        Ok(())
    }
}

impl Default for AppProject {
    fn default() -> Self {
        Self::new("AetherApp")
    }
}

/// Uma ação do app com destino: componente, evento e para onde ele vai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavFlow {
    pub component: String,
    pub event: String,
    pub target: NavTarget,
}

/// Destinos declarados num documento, em ordem de árvore.
pub fn nav_flows(doc: &DesignDocument) -> Vec<NavFlow> {
    fn walk(node: &ComponentNode, out: &mut Vec<NavFlow>) {
        for binding in &node.events {
            if let Some(target) = &binding.nav {
                out.push(NavFlow {
                    component: node.name.clone().unwrap_or_default(),
                    event: binding.event_name.clone(),
                    target: target.clone(),
                });
            }
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.root, &mut out);
    out
}

impl AppProject {
    /// Destinos que apontam para fora do projeto — o aviso que o designer
    /// mostra antes de o app nascer com um botão quebrado.
    pub fn dangling_navs<'a>(&self, flows: &'a [NavFlow]) -> Vec<&'a NavFlow> {
        flows
            .iter()
            .filter(|flow| match flow.target.mode {
                NavMode::Back => false,
                _ => !self.contains(flow.target.screen.as_str()),
            })
            .collect()
    }
}
