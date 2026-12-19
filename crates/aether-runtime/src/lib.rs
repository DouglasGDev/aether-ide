//! Runtime Aether: executa telas geradas pelo Aether IDE.
//!
//! A fase atual implementa o backend desktop (eframe/egui). O renderer
//! próprio em wgpu e os backends mobile chegam na Fase 3 em diante; o API
//! pública (`Widget`, `App`, `run`) é o contrato que o código gerado usa.

pub mod app;
pub mod render;
pub mod state;
pub mod widget;

pub use app::{App, run};
pub use state::ComponentState;
pub use widget::{Widget, WidgetKind};

pub mod prelude {
    pub use aether_core::Color;

    pub use crate::app::{App, run};
    pub use crate::state::ComponentState;
    pub use crate::widget::{Widget, WidgetKind};
}
