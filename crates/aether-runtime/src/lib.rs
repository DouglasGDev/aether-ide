//! Runtime Aether: executa telas geradas pelo Aether IDE.
//!
//! O backend desktop desenha com wgpu + glyphon e calcula layout com Taffy;
//! os backends mobile chegam nas próximas fases. O API pública (`Widget`,
//! `App`, `run`) é o contrato que o código gerado usa.

pub mod a11y;
pub mod action;
#[cfg(target_os = "android")]
pub mod android;
pub mod aparelho;
pub mod app;
pub mod data;
pub mod design;
pub mod gpu;
mod imagem;
pub mod interact;
pub mod layout;
pub mod probe;
pub mod router;
pub mod scene;
pub mod state;
pub mod style;
pub mod toque;
pub mod validar;
pub mod vivo;
pub mod widget;

pub use a11y::{Item, anuncio, arvore, itens, nome_do_widget};
pub use action::{AcaoDeclarada, atender_evento};
pub use app::{
    App, NavAction, ScreenFn, run, run_project, run_project_data, run_project_vivo, run_styled,
};
pub use data::Dataset;
pub use design::{
    fontes_do_projeto, retangulos_do_documento, router_dos_desenhos, tela_do_documento,
    widget_do_componente,
};
pub use probe::Probe;
pub use router::{Router, TelaFn};
pub use state::ComponentState;
pub use style::StyleContext;
pub use validar::{Plano, conferir, planos};
pub use vivo::{Despertar, Leitor, TICK_SEGURO, Vivas, vigiar};
pub use widget::{Widget, WidgetKind};

pub mod prelude {
    pub use aether_core::{
        AlignItems, Anchors, BoxF, Color, DataValue, Dimension, Edges, FieldType, FlexDirection,
        FontWeight, JustifyContent, LayoutConstraints, ResolvedStyle, Shadow, StyleSheet,
        StyleState, Theme, ThemeMode, Variant,
    };

    pub use crate::action::AcaoDeclarada;
    pub use crate::app::{
        App, NavAction, ScreenFn, run, run_project, run_project_data, run_project_vivo, run_styled,
    };
    pub use crate::data::Dataset;
    pub use crate::probe::{Probe, contraste};
    pub use crate::router::Router;
    pub use crate::state::ComponentState;
    pub use crate::style::StyleContext;
    pub use crate::widget::{Widget, WidgetKind};
}
