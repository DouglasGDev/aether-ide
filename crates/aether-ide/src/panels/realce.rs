//! Realce de sintaxe Rust para a tela de código.
//!
//! Um varredor pequeno em vez de uma dependência: o editor só precisa separar palavra
//! reservada, tipo, chamada, texto, número e comentário — e tem de cobrir o texto inteiro,
//! byte a byte, porque é o mesmo `LayoutJob` que o cursor percorre.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

/// O papel de um trecho do código.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Papel {
    Texto,
    Reservada,
    Tipo,
    Chamada,
    Macro,
    Literal,
    Numero,
    Comentario,
    Atributo,
}

impl Papel {
    /// Todas as cores passam de 4,5:1 sobre o fundo do editor.
    pub(crate) fn cor(self) -> Color32 {
        match self {
            Self::Texto => Color32::from_rgb(32, 42, 50),
            Self::Reservada => Color32::from_rgb(132, 36, 128),
            Self::Tipo => Color32::from_rgb(10, 90, 126),
            Self::Chamada => Color32::from_rgb(24, 70, 160),
            Self::Macro => Color32::from_rgb(158, 48, 58),
            Self::Literal => Color32::from_rgb(34, 105, 40),
            Self::Numero => Color32::from_rgb(143, 75, 0),
            Self::Comentario => Color32::from_rgb(92, 104, 116),
            Self::Atributo => Color32::from_rgb(112, 88, 20),
        }
    }
}

const RESERVADAS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];

const PRIMITIVOS: &[&str] = &[
    "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16",
    "u32", "u64", "u128", "usize",
];

fn inicia_nome(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn continua_nome(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte onde termina um texto entre aspas que começa em `de` (a aspa de abertura).
fn fim_de_texto(fonte: &str, de: usize) -> usize {
    let mut escapado = false;
    for (i, c) in fonte[de + 1..].char_indices() {
        if escapado {
            escapado = false;
        } else if c == '\\' {
            escapado = true;
        } else if c == '"' {
            return de + 1 + i + 1;
        }
    }
    fonte.len()
}

/// `r"…"` e `r#"…"#`: devolve o fim quando há mesmo um texto cru em `de`.
fn fim_de_texto_cru(fonte: &str, de: usize) -> Option<usize> {
    let resto = fonte[de..].strip_prefix('r')?;
    let cercas = resto.len() - resto.trim_start_matches('#').len();
    let corpo = resto[cercas..].strip_prefix('"')?;
    let fecho = format!("\"{}", "#".repeat(cercas));
    let inicio_do_corpo = fonte.len() - corpo.len();
    Some(
        corpo
            .find(&fecho)
            .map_or(fonte.len(), |i| inicio_do_corpo + i + fecho.len()),
    )
}

/// Fim de um literal de caractere (`'a'`, `'\n'`). `None` é tempo de vida (`'a`).
fn fim_de_char(fonte: &str, de: usize) -> Option<usize> {
    let mut letras = fonte[de + 1..].char_indices();
    let (_, primeira) = letras.next()?;
    if primeira == '\\' {
        letras.next()?;
        let (i, _) = letras.find(|(_, c)| *c == '\'')?;
        return Some(de + 1 + i + 1);
    }
    let (i, segunda) = letras.next()?;
    (segunda == '\'').then_some(de + 1 + i + 1)
}

fn fim_de_comentario_de_bloco(fonte: &str, de: usize) -> usize {
    let bytes = fonte.as_bytes();
    let mut fundo = 0usize;
    let mut i = de;
    while i + 1 < bytes.len() {
        match (bytes[i], bytes[i + 1]) {
            (b'/', b'*') => {
                fundo += 1;
                i += 2;
            }
            (b'*', b'/') => {
                fundo -= 1;
                i += 2;
                if fundo == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    fonte.len()
}

/// Os trechos `(início, fim, papel)` que cobrem `fonte` de ponta a ponta, sem buraco.
pub(crate) fn trechos(fonte: &str) -> Vec<(usize, usize, Papel)> {
    let mut out: Vec<(usize, usize, Papel)> = Vec::new();
    let mut i = 0;
    let mut anterior_fn = false;
    while i < fonte.len() {
        let resto = &fonte[i..];
        let c = resto.chars().next().unwrap_or(' ');
        let (fim, papel) = if resto.starts_with("//") {
            (
                resto.find('\n').map_or(fonte.len(), |p| i + p),
                Papel::Comentario,
            )
        } else if resto.starts_with("/*") {
            (fim_de_comentario_de_bloco(fonte, i), Papel::Comentario)
        } else if c == '"' {
            (fim_de_texto(fonte, i), Papel::Literal)
        } else if let Some(fim) = fim_de_texto_cru(fonte, i) {
            (fim, Papel::Literal)
        } else if c == '\'' {
            match fim_de_char(fonte, i) {
                Some(fim) => (fim, Papel::Literal),
                None => (i + 1, Papel::Tipo),
            }
        } else if resto.starts_with("#[") || resto.starts_with("#![") {
            (
                resto.find(']').map_or(fonte.len(), |p| i + p + 1),
                Papel::Atributo,
            )
        } else if c.is_ascii_digit() {
            let tamanho = resto
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
                .unwrap_or(resto.len());
            // `0..10` são dois números e um intervalo, não um número só.
            let tamanho = resto[..tamanho].find("..").unwrap_or(tamanho);
            (i + tamanho, Papel::Numero)
        } else if inicia_nome(c) {
            let tamanho = resto
                .find(|c: char| !continua_nome(c))
                .unwrap_or(resto.len());
            let nome = &resto[..tamanho];
            let depois = &resto[tamanho..];
            let papel = if RESERVADAS.contains(&nome) {
                Papel::Reservada
            } else if depois.starts_with('!') && !depois.starts_with("!=") {
                Papel::Macro
            } else if PRIMITIVOS.contains(&nome) || c.is_uppercase() {
                Papel::Tipo
            } else if anterior_fn || depois.starts_with('(') {
                Papel::Chamada
            } else {
                Papel::Texto
            };
            anterior_fn = nome == "fn";
            (i + tamanho, papel)
        } else {
            (i + c.len_utf8(), Papel::Texto)
        };
        match out.last_mut() {
            Some(ultimo) if ultimo.2 == papel && ultimo.1 == i => ultimo.1 = fim,
            _ => out.push((i, fim, papel)),
        }
        i = fim;
    }
    out
}

/// O texto pintado: uma seção por trecho e **sem quebra de linha**, para o número da
/// margem valer para a linha do arquivo.
pub(crate) fn realce(fonte: &str, letra: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (de, ate, papel) in trechos(fonte) {
        job.append(
            &fonte[de..ate],
            0.0,
            TextFormat::simple(letra.clone(), papel.cor()),
        );
    }
    job
}

#[cfg(test)]
mod testes {
    use super::*;

    fn papel_de(fonte: &str, pedaco: &str) -> Papel {
        let onde = fonte.find(pedaco).expect("pedaço no texto");
        trechos(fonte)
            .into_iter()
            .find(|(de, ate, _)| *de <= onde && onde < *ate)
            .expect("trecho")
            .2
    }

    #[test]
    fn o_realce_cobre_o_texto_inteiro_mesmo_quando_ele_esta_pela_metade() {
        for fonte in [
            "",
            "pub fn a(app: &mut App) {\n    app.message(\"olá\");\n}\n",
            "\"aspas sem fecho",
            "/* bloco sem fecho\nfn x",
            "r#\"cru sem fecho",
            "'",
            "'\\",
            "let ç = 'ã'; // fim",
            "for i in 0..10 {}",
            "#[derive(",
        ] {
            let mut volta = String::new();
            let mut esperado = 0;
            for (de, ate, _) in trechos(fonte) {
                assert_eq!(de, esperado, "buraco em {fonte:?}");
                volta.push_str(&fonte[de..ate]);
                esperado = ate;
            }
            assert_eq!(volta, fonte);
        }
    }

    #[test]
    fn cada_papel_e_reconhecido() {
        let fonte = "/// doc\npub fn salvar(app: &mut App) {\n    let x = 42;\n    app.message(\"fn falso\");\n    println!(\"{x}\");\n}\n";
        assert_eq!(papel_de(fonte, "/// doc"), Papel::Comentario);
        assert_eq!(papel_de(fonte, "pub"), Papel::Reservada);
        assert_eq!(papel_de(fonte, "salvar"), Papel::Chamada);
        assert_eq!(papel_de(fonte, "App"), Papel::Tipo);
        assert_eq!(papel_de(fonte, "42"), Papel::Numero);
        assert_eq!(papel_de(fonte, "fn falso"), Papel::Literal);
        assert_eq!(papel_de(fonte, "println"), Papel::Macro);
    }

    #[test]
    fn tempo_de_vida_nao_engole_o_resto_da_linha() {
        let fonte = "fn a<'a>(x: &'a str) -> &'a str { x }";
        assert_eq!(papel_de(fonte, "str"), Papel::Tipo);
        assert_eq!(papel_de(fonte, "{ x }"), Papel::Texto);
    }

    #[test]
    fn a_margem_nao_conta_linha_quebrada() {
        let job = realce("let a = 1;", FontId::monospace(13.0));
        assert!(job.wrap.max_width.is_infinite());
        assert_eq!(job.text, "let a = 1;");
    }
}
