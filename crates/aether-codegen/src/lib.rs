//! Gerador de código Rust a partir do design (Fase 2).
//!
//! Contrato Delphi-like: `ui.rs`, `main.rs` e `Cargo.toml` são regerados a
//! cada execução; `handlers.rs` pertence ao usuário — o gerador apenas
//! acrescenta stubs ausentes no final e nunca reescreve o arquivo.

pub mod generator;

pub use generator::{
    CodegenConfig, GeneratedFile, generate, handler_stubs, merge_handlers, snake_case, ui_source,
};
