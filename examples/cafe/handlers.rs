//! Handlers da tela — este arquivo é seu.
//! O Aether IDE acrescenta novos stubs no final, mas nunca reescreve
//! o código que existe acima.
//!
//! Aurora Café: o app de demonstração, feito para ser copiado e mudado.
//! A loja e os preços são de exemplo.

use std::sync::Mutex;

use aether_runtime::prelude::*;

/// O nome que aparece nas mensagens compartilhadas.
const LOJA: &str = "Aurora Café";

/// O cardápio, na mesma ordem das listas desenhadas na tela. Preços em centavos.
/// Ao mudar um item, mude também a lista na tela (propriedade **items**).
const CAFES: [(&str, u32); 6] = [
    ("Espresso", 700),
    ("Coado da casa", 850),
    ("Cappuccino", 1100),
    ("Latte de baunilha", 1350),
    ("Mocha", 1400),
    ("Cold brew", 1200),
];
const COMIDAS: [(&str, u32); 5] = [
    ("Pão de queijo", 600),
    ("Croissant", 1050),
    ("Bolo de laranja", 900),
    ("Tostex de queijo", 1500),
    ("Cookie", 750),
];

/// O que foi pedido até agora.
static PEDIDO: Mutex<Vec<(&str, u32)>> = Mutex::new(Vec::new());

fn reais(centavos: u32) -> String {
    format!("R$ {},{:02}", centavos / 100, centavos % 100)
}

fn total(pedido: &[(&str, u32)]) -> u32 {
    pedido.iter().map(|(_, preco)| preco).sum()
}

/// As últimas linhas do pedido; a caixa da tela mostra até cinco.
fn comanda(pedido: &[(&str, u32)]) -> String {
    if pedido.is_empty() {
        return "Nada ainda. Escolha nas outras abas.".into();
    }
    let escondidos = pedido.len().saturating_sub(5);
    let mut linhas = Vec::new();
    if escondidos > 0 {
        linhas.push(format!("… mais {escondidos} antes"));
    }
    for (nome, preco) in &pedido[escondidos..] {
        linhas.push(format!("• {nome} · {}", reais(*preco)));
    }
    linhas.join("\n")
}

fn mostrar(app: &mut App, pedido: &[(&str, u32)]) {
    app.set_text("ItensDoPedido", &comanda(pedido));
    app.set_text("Total", &format!("Total: {}", reais(total(pedido))));
}

fn adicionar(app: &mut App, lista: &str, cardapio: &[(&'static str, u32)]) {
    let escolhido = app.selected(lista).unwrap_or(0);
    let Some(&item) = cardapio.get(escolhido) else {
        return;
    };
    let mut pedido = PEDIDO.lock().expect("pedido");
    pedido.push(item);
    mostrar(app, &pedido);
    app.vibrar(30);
    app.message(&format!("{} no pedido.", item.0));
}

/// chamado por: Cardapio · AdicionarCafe [onClick]
pub fn adicionar_cafe_on_click(app: &mut App) {
    adicionar(app, "Cafes", &CAFES);
}

/// chamado por: Cardapio · AdicionarComida [onClick]
pub fn adicionar_comida_on_click(app: &mut App) {
    adicionar(app, "Comidas", &COMIDAS);
}

/// chamado por: Cardapio · Finalizar [onClick]
pub fn finalizar_on_click(app: &mut App) {
    let mut pedido = PEDIDO.lock().expect("pedido");
    if pedido.is_empty() {
        app.message("Escolha algo no cardápio primeiro.");
        return;
    }
    let nome = app.text("NomeCliente").unwrap_or("").trim().to_string();
    let onde = if app.checked("ParaViagem") == Some(true) {
        "para viagem"
    } else {
        "para tomar aqui"
    };
    let quem = if nome.is_empty() {
        String::new()
    } else {
        format!(", {nome}")
    };
    let valor = reais(total(&pedido));
    pedido.clear();
    mostrar(app, &pedido);
    app.vibrar(80);
    app.message(&format!("Pedido de {valor} enviado, {onde}{quem}!"));
}

/// chamado por: Cardapio · EnviarPedido [onClick]
pub fn enviar_pedido_on_click(app: &mut App) {
    let pedido = PEDIDO.lock().expect("pedido");
    if pedido.is_empty() {
        app.message("Ainda não há o que compartilhar.");
        return;
    }
    let linhas: Vec<String> = pedido
        .iter()
        .map(|(nome, preco)| format!("{nome}: {}", reais(*preco)))
        .collect();
    app.compartilhar(&format!(
        "Meu pedido no {LOJA}\n{}\nTotal: {}",
        linhas.join("\n"),
        reais(total(&pedido))
    ));
}

/// chamado por: Cardapio · Limpar [onClick]
pub fn limpar_on_click(app: &mut App) {
    let mut pedido = PEDIDO.lock().expect("pedido");
    pedido.clear();
    mostrar(app, &pedido);
}

/// chamado por: Inicio · Carimbar [onClick]
pub fn carimbar_on_click(app: &mut App) {
    let atual = app.value("Progresso").unwrap_or(0.0) as u32;
    let carimbos = if atual >= 10 { 1 } else { atual + 1 };
    app.set_value("Progresso", f64::from(carimbos));
    let texto = if carimbos == 10 {
        app.vibrar(200);
        "Café grátis! Mostre no balcão.".to_string()
    } else {
        app.vibrar(40);
        format!("{carimbos} de 10 cafés para ganhar um")
    };
    app.set_text("Carimbos", &texto);
}

/// chamado por: Loja · Fotografar [onClick]
pub fn fotografar_on_click(app: &mut App) {
    app.tirar_foto("FotoDaVisita");
}

/// chamado por: Loja · DaGaleria [onClick]
pub fn da_galeria_on_click(app: &mut App) {
    app.escolher_foto("FotoDaVisita");
}

/// chamado por: Loja · FotoDaVisita [onChange]
pub fn foto_da_visita_on_change(app: &mut App) {
    app.vibrar(60);
    app.message("Que visita bonita!");
}

/// chamado por: Loja · OndeEstou [onClick]
pub fn onde_estou_on_click(app: &mut App) {
    app.message("Procurando a localização…");
    app.pedir_localizacao("Distancia");
}

/// chamado por: Loja · Distancia [onChange]
pub fn distancia_on_change(app: &mut App) {
    // O app recebeu as coordenadas; a demonstração não as mostra na tela.
    app.set_text("Distancia", "Localização recebida!");
}

/// chamado por: Loja · Indicar [onClick]
pub fn indicar_on_click(app: &mut App) {
    app.compartilhar(&format!(
        "Conhece o {LOJA}? Praça da Torra, 12 (loja de exemplo)."
    ));
}

/// chamado por: Sobre · Conhecer [onClick]
pub fn conhecer_on_click(app: &mut App) {
    app.abrir_link("https://douglasgdev.github.io/aether-ide/");
}

// As trocas de tela são ligadas no desenho; aqui não há o que fazer a mais.

/// chamado por: Inicio · PedirAgora [onClick]
pub fn pedir_agora_on_click(_app: &mut App) {}

/// chamado por: Inicio · VerCardapio [onClick]
pub fn ver_cardapio_on_click(_app: &mut App) {}

/// chamado por: Inicio · IrLoja [onClick]
pub fn ir_loja_on_click(_app: &mut App) {}

/// chamado por: Inicio · IrSobre [onClick]
pub fn ir_sobre_on_click(_app: &mut App) {}

/// chamado por: Inicio · (tela) [onSwipeLeft]
pub fn abrir_cardapio_ao_deslizar(_app: &mut App) {}

/// chamado por: Cardapio · Voltar [onClick]
pub fn voltar_on_click(_app: &mut App) {}

/// chamado por: Loja · (tela) [onSwipeRight]
pub fn voltar_ao_deslizar(_app: &mut App) {}
