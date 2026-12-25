//! A porta de entrada no Android: o sistema entrega a atividade e o app abre nela.

use std::sync::Mutex;

use winit::event_loop::EventLoopBuilder;
use winit::platform::android::EventLoopBuilderExtAndroid;
pub use winit::platform::android::activity::AndroidApp;

static ATIVIDADE: Mutex<Option<AndroidApp>> = Mutex::new(None);

/// Chamado pelo `android_main` gerado antes de abrir o app.
pub fn preparar(atividade: AndroidApp) {
    *ATIVIDADE.lock().unwrap_or_else(|e| e.into_inner()) = Some(atividade);
}

fn atividade() -> Option<AndroidApp> {
    ATIVIDADE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn no_laco<T>(construtor: &mut EventLoopBuilder<T>) {
    if let Some(atividade) = atividade() {
        construtor.with_android_app(atividade);
    }
}

/// Mostra ou esconde o teclado da tela.
pub(crate) fn teclado(mostrar: bool) {
    if let Some(atividade) = atividade() {
        if mostrar {
            // `false`: o pedido explícito. O implícito o sistema costuma ignorar.
            atividade.show_soft_input(false);
        } else {
            atividade.hide_soft_input(false);
        }
    }
}
