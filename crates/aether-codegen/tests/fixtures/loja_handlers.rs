//! Handlers da tela — este arquivo é seu.
//! O Aether IDE acrescenta novos stubs no final, mas nunca reescreve
//! o código que existe acima.

use aether_runtime::prelude::*;

pub fn container_on_click(app: &mut App) {
    app.message("container_on_click");
}

pub fn titulo_on_click(app: &mut App) {
    app.message("titulo_on_click");
}

pub fn aviso_on_click(app: &mut App) {
    app.message("aviso_on_click");
}

pub fn pedir_on_click(app: &mut App) {
    app.message("pedir_on_click");
}

pub fn sobre_on_click(app: &mut App) {
    app.message("sobre_on_click");
}

pub fn container_2_on_click(app: &mut App) {
    app.message("container_2_on_click");
}

pub fn titulo_2_on_click(app: &mut App) {
    app.message("titulo_2_on_click");
}

pub fn nome_on_change(app: &mut App) {
    app.message("nome_on_change");
}

pub fn nome_on_submit(app: &mut App) {
    app.message("nome_on_submit");
}

pub fn nome_on_focus(app: &mut App) {
    app.message("nome_on_focus");
}

pub fn nome_on_blur(app: &mut App) {
    app.message("nome_on_blur");
}

pub fn quantidade_on_change(app: &mut App) {
    app.message("quantidade_on_change");
}

pub fn confirmar_on_click(app: &mut App) {
    app.message("confirmar_on_click");
}

pub fn voltar_on_click(app: &mut App) {
    app.message("voltar_on_click");
}

pub fn container_3_on_click(app: &mut App) {
    app.message("container_3_on_click");
}

pub fn titulo_3_on_click(app: &mut App) {
    app.message("titulo_3_on_click");
}

pub fn historia_on_click(app: &mut App) {
    app.message("historia_on_click");
}

pub fn sair_on_click(app: &mut App) {
    app.message("sair_on_click");
}

pub fn destaque_on_click(app: &mut App) {
    app.message("destaque_on_click");
}

pub fn item_seguinte_on_click(app: &mut App) {
    app.message("item_seguinte_on_click");
}

pub fn anterior_on_click(app: &mut App) {
    app.message("anterior_on_click");
}

pub fn proximo_on_click(app: &mut App) {
    app.message("proximo_on_click");
}

pub fn pedidos_on_change(app: &mut App) {
    let aviso = match app.fonte("pedido") {
        Some(fonte) => {
            let (registro, total) = fonte.posicao();
            format!("{registro} de {total} · {}", fonte.texto("cliente"))
        }
        None => return,
    };
    app.message(&aviso);
}

pub fn pedidos_on_scroll(app: &mut App) {
    app.message("pedidos_on_scroll");
}

pub fn fornecedor_on_change(app: &mut App) {
    let Some(fonte) = app.fonte("fornecedores") else {
        return;
    };
    let (registro, total) = fonte.posicao();
    app.message(&format!(
        "{registro} de {total} · {} entrega em {} dias",
        fonte.texto("nome"),
        fonte.texto("prazo")
    ));
}

pub fn fornecedor_on_click(app: &mut App) {
    app.message("fornecedor_on_click");
}

pub fn rotulo_prazo_on_click(app: &mut App) {
    app.message("rotulo_prazo_on_click");
}

pub fn prazo_on_click(app: &mut App) {
    app.message("prazo_on_click");
}

pub fn item_anterior_on_click(app: &mut App) {
    app.message("item_anterior_on_click");
}
