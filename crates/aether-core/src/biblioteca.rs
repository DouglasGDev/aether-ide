//! Bibliotecas do crates.io que o app usa além do runtime — o pacote de terceiros que no
//! Delphi se instalava no IDE. Aqui ela mora no `.aetherproj`, porque o `Cargo.toml` do app é
//! gerado de novo a cada F5: o que não estiver no projeto some.

use serde::{Deserialize, Serialize};

use crate::AetherError;

/// Nomes que o gerador já escreve no `Cargo.toml`: repetir a chave quebra o arquivo.
const DO_APP: &[&str] = &["aether-runtime", "aether-data"];

const MAX_TEXTO: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Biblioteca {
    pub nome: String,
    /// Requisito de versão como o Cargo lê: `1.0`, `0.8.5`, `^2`.
    pub versao: String,
    /// `features` do crate que o autor quer ligar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recursos: Vec<String>,
}

impl Biblioteca {
    pub fn new(nome: &str, versao: &str) -> Self {
        Self {
            nome: nome.trim().to_string(),
            versao: versao.trim().to_string(),
            recursos: Vec::new(),
        }
    }

    /// Como o nome se escreve no `use`: o Cargo aceita hífen, o Rust não.
    pub fn no_codigo(&self) -> String {
        self.nome.replace('-', "_")
    }

    /// O Cargo trata `serde-json` e `serde_json` como o mesmo pacote.
    pub fn mesma(&self, nome: &str) -> bool {
        chave(&self.nome) == chave(nome)
    }

    /// Tudo aqui vai parar dentro do `Cargo.toml`: aspas ou quebra de linha num manifesto
    /// escrito à mão viraria TOML que o autor nunca pediu.
    pub fn validar(&self) -> Result<(), AetherError> {
        let erro = |texto: String| Err(AetherError::InvalidDocument(texto));
        if !nome_valido(&self.nome) {
            return erro(format!(
                "nome de biblioteca inválido: «{}» — use letras, números, - e _",
                self.nome
            ));
        }
        if DO_APP.iter().any(|fixo| self.mesma(fixo)) {
            return erro(format!("«{}» já faz parte do app gerado", self.nome));
        }
        if !versao_valida(&self.versao) {
            return erro(format!(
                "versão inválida para {}: «{}» — exemplos: 1.0, 0.8.5, ^2",
                self.nome, self.versao
            ));
        }
        if let Some(ruim) = self.recursos.iter().find(|r| !recurso_valido(r)) {
            return erro(format!("recurso inválido em {}: «{ruim}»", self.nome));
        }
        Ok(())
    }
}

fn chave(nome: &str) -> String {
    nome.trim().to_ascii_lowercase().replace('_', "-")
}

fn nome_valido(nome: &str) -> bool {
    nome.len() <= MAX_TEXTO
        && nome.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn versao_valida(versao: &str) -> bool {
    !versao.is_empty()
        && versao.len() <= MAX_TEXTO
        && versao.chars().any(|c| c.is_ascii_digit() || c == '*')
        && versao
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .*^~=<>,-+".contains(c))
}

fn recurso_valido(recurso: &str) -> bool {
    !recurso.is_empty()
        && recurso.len() <= MAX_TEXTO
        && recurso
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_+./?".contains(c))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aceita_o_que_o_cargo_aceita_e_recusa_o_que_quebra_o_toml() {
        assert!(Biblioteca::new("rand", "0.9.2").validar().is_ok());
        assert!(Biblioteca::new("serde_json", "^1").validar().is_ok());
        assert!(Biblioteca::new("tokio", ">=1.2, <2").validar().is_ok());
        for (nome, versao) in [
            ("", "1"),
            ("9lives", "1"),
            ("rand\"", "1"),
            ("rand", ""),
            ("rand", "1\"\n[patch]"),
            ("aether-runtime", "1"),
            ("aether_data", "1"),
        ] {
            assert!(
                Biblioteca::new(nome, versao).validar().is_err(),
                "{nome:?} {versao:?} passou"
            );
        }
        let mut com_recurso = Biblioteca::new("chrono", "0.4");
        com_recurso.recursos = vec!["serde".into(), "std".into()];
        assert!(com_recurso.validar().is_ok());
        com_recurso.recursos.push("a\"]".into());
        assert!(com_recurso.validar().is_err());
    }

    #[test]
    fn hifen_e_sublinhado_sao_o_mesmo_pacote() {
        let lib = Biblioteca::new("serde-json", "1");
        assert!(lib.mesma("serde_json"));
        assert!(lib.mesma("SERDE-JSON"));
        assert_eq!(lib.no_codigo(), "serde_json");
    }
}
