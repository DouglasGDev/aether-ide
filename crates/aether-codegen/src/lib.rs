//! Gerador de código Rust a partir do design (Fase 2).
//!
//! Contrato Delphi-like: `ui.rs`, `main.rs`, `theme.rs` e `Cargo.toml` são
//! regerados a cada execução; `handlers.rs` pertence ao usuário — o gerador apenas
//! acrescenta stubs ausentes no final e nunca reescreve o arquivo.

pub mod acoes;
pub mod generator;

pub use acoes::{
    Acao, Achado, EventoNominado, Funcao, Indice, Prosa, busca_no_corpo, chamadas_no_arquivo,
    congelar_nomes, congelar_nomes_do_projeto, eventos_nominados, funcao_nova, funcoes_do_arquivo,
    funcoes_escritas, indice, indice_do_projeto, nome_no_projeto, renomear_no_arquivo, sugestao,
};
pub use generator::{
    CodegenConfig, GeneratedFile, ProjectScreen, cor_do_icone, default_event_handler, generate,
    generate_com, generate_project, generate_project_com, handler_for_event, handler_stubs,
    handlers_source, merge_handlers, merge_handlers_project, project_handler_stubs,
    project_handlers_source, screen_module, snake_case, theme_source, ui_source, ui_source_com,
};
