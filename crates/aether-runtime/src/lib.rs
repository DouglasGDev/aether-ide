//! Runtime Aether: executa telas geradas pelo Aether IDE.
//!
//! O backend desktop desenha com wgpu + glyphon e calcula layout com Taffy;
//! os backends mobile chegam nas próximas fases. O API pública (`Widget`,
//! `App`, `run`) é o contrato que o código gerado usa.

pub mod app;
pub mod data;
pub mod gpu;
pub mod interact;
pub mod layout;
pub mod scene;
pub mod state;
pub mod style;
pub mod widget;

pub use app::{App, NavAction, ScreenFn, run, run_project, run_project_data, run_styled};
pub use data::Dataset;
pub use state::ComponentState;
pub use style::StyleContext;
pub use widget::{Widget, WidgetKind};

pub mod prelude {
    pub use aether_core::{
        Anchors, BoxF, Color, DataValue, Edges, FieldType, FontWeight, ResolvedStyle, Shadow,
        StyleSheet, StyleState, Theme, ThemeMode, Variant,
    };

    pub use crate::app::{App, ScreenFn, run, run_project, run_project_data, run_styled};
    pub use crate::data::Dataset;
    pub use crate::state::ComponentState;
    pub use crate::style::StyleContext;
    pub use crate::widget::{Widget, WidgetKind};
}
