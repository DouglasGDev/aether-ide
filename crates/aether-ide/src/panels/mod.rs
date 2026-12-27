//! As janelas do IDE, uma por arquivo.
//!
//! Cada módulo é um `impl AetherIde` que só cuida da própria superfície: o
//! estado mora na struct raiz e o desenho usa o vocabulário de
//! [`aether_widgets::panel`]. Assim o `main.rs` fica com o documento e a
//! mecânica do projeto — e quem procura a janela de dados acha um arquivo só dela.
pub(crate) mod acoes;
pub(crate) mod ajuda;
pub(crate) mod bibliotecas;
pub(crate) mod celular;
pub(crate) mod chrome;
pub(crate) mod code;
pub(crate) mod componentes;
pub(crate) mod data;
pub(crate) mod dialogs;
pub(crate) mod disco;
pub(crate) mod icone;
pub(crate) mod navigation;
pub(crate) mod realce;
pub(crate) mod saida;
pub(crate) mod screens;
pub(crate) mod structure;
pub(crate) mod styles;
pub(crate) mod theme;
pub(crate) mod validation;
