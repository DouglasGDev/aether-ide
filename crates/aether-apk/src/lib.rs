//! Monta o APK do app gerado: o cargo compila a biblioteca nativa, o `aapt2` empacota o
//! manifesto, e o `zipalign` e o `apksigner` fecham o pacote. Sem Gradle e sem Java no app.
//!
//! O APK sai assinado com a chave de teste do Android, a mesma que o Android Studio usa:
//! serve para instalar no seu aparelho, não para publicar em loja.

mod ferramentas;
mod icone;
mod montagem;

pub use ferramentas::Ferramentas;
pub use icone::{ARQUIVO as ARQUIVO_DO_ICONE, Icone};
pub use montagem::{App, instalar, montar};

/// O alvo do Rust: os celulares de 64 bits.
pub const ALVO: &str = "aarch64-linux-android";
/// O nome do `[[example]]` que o gerador escreve; vira `lib<nome>.so` dentro do APK.
pub const BIBLIOTECA: &str = "aether_app";
