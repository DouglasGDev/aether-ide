//! Runtime Aether: executa telas geradas pelo Aether IDE.
//!
//! O backend desktop desenha com wgpu + glyphon e calcula layout com Taffy;
//! os backends mobile chegam nas próximas fases. O API pública (`Widget`,
//! `App`, `run`) é o contrato que o código gerado usa.

pub mod app;
pub mod gpu;
pub mod interact;
pub mod layout;
pub mod scene;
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
