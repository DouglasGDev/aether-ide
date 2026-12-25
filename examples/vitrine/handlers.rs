//! Handlers da tela — este arquivo é seu.
//! O Aether IDE acrescenta novos stubs no final, mas nunca reescreve
//! o código que existe acima.
//!
//! Projeto de teste: mude um valor ou um texto, aperte Rodar (F5) e clique no
//! botão para ver a diferença.

use aether_runtime::prelude::*;

/// chamado por: Inicio · RegistrarVenda [onClick]
pub fn registrar_venda_on_click(app: &mut App) {
    // Quanto cada toque soma, em reais.
    const VENDA: u32 = 150;

    let total = so_numeros(app.text("TotalVendas")) + VENDA;
    app.set_text("TotalVendas", &format!("R$ {}", com_ponto(total)));

    // A barra de progresso vai até 100.
    let meta = (app.value("Meta").unwrap_or(0.0) + 2.0).min(100.0);
    app.set_value("Meta", meta);
    app.set_text("RotuloMeta", &format!("{meta:.0}% da meta do mês"));

    app.message("Venda registrada!");
}

/// chamado por: Inicio · RegistrarVenda [onLongPress]
pub fn registrar_venda_on_long_press(app: &mut App) {
    // Segurar o botão só mostra o total, sem somar venda.
    let total = app.text("TotalVendas").unwrap_or("R$ 0").to_string();
    app.message(&format!("Total do mês: {total}"));
}

/// chamado por: Ajustes · Salvar [onClick]
pub fn salvar_on_click(app: &mut App) {
    // Lê o que foi digitado. O aviso aparece no rodapé, já na tela anterior.
    let loja = app.text("NomeDaLoja").unwrap_or("").trim().to_string();
    if loja.is_empty() {
        app.message("Ajustes salvos.");
    } else {
        app.message(&format!("Ajustes salvos, {loja}!"));
    }
}

/// chamado por: Aparelho · TirarFoto [onClick]
pub fn tirar_foto_on_click(app: &mut App) {
    // Abre a câmera. A foto aparece no componente "Foto".
    app.tirar_foto("Foto");
}

/// chamado por: Aparelho · DaGaleria [onClick]
pub fn escolher_foto_on_click(app: &mut App) {
    app.escolher_foto("Foto");
}

/// chamado por: Aparelho · Foto [onChange]
pub fn foto_on_change(app: &mut App) {
    app.vibrar(60);
    app.message("Foto pronta.");
}

/// chamado por: Aparelho · OndeEstou [onClick]
pub fn onde_estou_on_click(app: &mut App) {
    // O Android pergunta se pode. A resposta vai para o texto "Onde".
    app.message("Procurando a localização…");
    app.pedir_localizacao("Onde");
}

/// chamado por: Aparelho · Onde [onChange]
pub fn onde_on_change(app: &mut App) {
    app.message("Localização recebida.");
}

/// chamado por: Aparelho · Vibrar [onClick]
pub fn vibrar_on_click(app: &mut App) {
    app.vibrar(200);
}

/// chamado por: Aparelho · Compartilhar [onClick]
pub fn compartilhar_on_click(app: &mut App) {
    app.compartilhar("Fiz este app no Aether.");
}

/// chamado por: Aparelho · AbrirSite [onClick]
pub fn abrir_site_on_click(app: &mut App) {
    app.abrir_link("https://douglasgdev.github.io/aether-ide/");
}

/// "R$ 12.480" vira 12480.
fn so_numeros(texto: Option<&str>) -> u32 {
    let digitos: String = texto
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digitos.parse().unwrap_or(0)
}

/// 12630 vira "12.630".
fn com_ponto(valor: u32) -> String {
    if valor < 1000 {
        valor.to_string()
    } else {
        format!("{}.{:03}", com_ponto(valor / 1000), valor % 1000)
    }
}
