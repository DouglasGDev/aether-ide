//! A porta de entrada no Android: o sistema entrega a atividade e o app abre nela.

use std::sync::Mutex;

use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use winit::event_loop::EventLoopBuilder;
use winit::platform::android::EventLoopBuilderExtAndroid;
pub use winit::platform::android::activity::AndroidApp;

use crate::aparelho::{Pedido, Resposta};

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

/// Onde termina, em pixels da janela, a área que o sistema diz estar livre. `None`
/// enquanto ele não informou.
pub(crate) fn base_da_area_util() -> Option<i32> {
    let area = atividade()?.content_rect();
    (area.bottom > area.top).then_some(area.bottom)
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

/// Fala com a `AetherActivity`. O que o Java criar vive só durante a chamada.
fn na_atividade<T>(
    chamada: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let atividade = atividade()?;
    // Os dois ponteiros são da atividade viva, entregues pelo próprio sistema.
    let maquina = unsafe { JavaVM::from_raw(atividade.vm_as_ptr().cast()) }.ok()?;
    let mut env = maquina.attach_current_thread().ok()?;
    let objeto = unsafe { JObject::from_raw(atividade.activity_as_ptr().cast()) };
    let resposta = env.with_local_frame(16, |env| chamada(env, &objeto));
    // Exceção pendente derrubaria a próxima chamada.
    if resposta.is_err() {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    resposta.ok()
}

fn com_texto(metodo: &str, texto: &str) -> Option<()> {
    na_atividade(|env, atividade| {
        let texto = env.new_string(texto)?;
        env.call_method(
            atividade,
            metodo,
            "(Ljava/lang/String;)V",
            &[JValue::Object(&texto)],
        )?;
        Ok(())
    })
}

fn abriu(metodo: &str, texto: &str) -> Option<bool> {
    na_atividade(|env, atividade| {
        let texto = env.new_string(texto)?;
        env.call_method(
            atividade,
            metodo,
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&texto)],
        )?
        .z()
    })
}

pub(crate) fn atender(pedido: &Pedido) -> Result<bool, String> {
    let falhou = || "Este app não conseguiu falar com o aparelho.".to_string();
    match pedido {
        Pedido::Foto(destino) => com_texto("tirarFoto", destino).map(|()| true),
        Pedido::Galeria(destino) => com_texto("escolherFoto", destino).map(|()| true),
        Pedido::Localizacao(destino) => com_texto("localizar", destino).map(|()| true),
        Pedido::Vibrar(milissegundos) => na_atividade(|env, atividade| {
            let tempo = i32::try_from(*milissegundos).unwrap_or(i32::MAX);
            env.call_method(atividade, "vibrar", "(I)V", &[JValue::Int(tempo)])?;
            Ok(false)
        }),
        Pedido::Compartilhar(texto) => match abriu("compartilhar", texto) {
            Some(false) => return Err("Não há app para compartilhar.".into()),
            abriu => abriu.map(|_| false),
        },
        Pedido::AbrirLink(endereco) => match abriu("abrirLink", endereco) {
            Some(false) => return Err(format!("Nenhum app abre {endereco}")),
            abriu => abriu.map(|_| false),
        },
    }
    .ok_or_else(falhou)
}

pub(crate) fn proxima_resposta() -> Option<Resposta> {
    let linha = na_atividade(|env, atividade| {
        let objeto = env
            .call_method(atividade, "proximaResposta", "()Ljava/lang/String;", &[])?
            .l()?;
        if objeto.is_null() {
            return Ok(None);
        }
        let texto = JString::from(objeto);
        let linha: String = env.get_string(&texto)?.into();
        Ok(Some(linha))
    })??;
    crate::aparelho::ler(&linha)
}
