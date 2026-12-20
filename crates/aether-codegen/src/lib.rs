//! Gerador de código Rust a partir do design (Fase 2).
//!
//! Contrato Delphi-like: `ui.rs`, `main.rs`, `theme.rs` e `Cargo.toml` são
//! regerados a cada execução; `handlers.rs` pertence ao usuário — o gerador apenas
//! acrescenta stubs ausentes no final e nunca reescreve o arquivo.

pub mod generator;

pub use generator::{
    CodegenConfig, GeneratedFile, default_event_handler, generate, handler_for_event,
    handler_stubs, handlers_source, merge_handlers, snake_case, theme_source, ui_source,
};
