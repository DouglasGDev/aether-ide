//! Gerador de código Rust a partir do design (Fase 2).
//!
//! Contrato Delphi-like: `ui.rs`, `main.rs`, `theme.rs` e `Cargo.toml` são
//! regerados a cada execução; `handlers.rs` pertence ao usuário — o gerador apenas
//! acrescenta stubs ausentes no final e nunca reescreve o arquivo.

pub mod generator;

pub use generator::{
    CodegenConfig, GeneratedFile, ProjectScreen, default_event_handler, generate, generate_project,
    handler_for_event, handler_stubs, handlers_source, merge_handlers, merge_handlers_project,
    project_handler_stubs, project_handlers_source, screen_module, snake_case, theme_source,
    ui_source,
};
