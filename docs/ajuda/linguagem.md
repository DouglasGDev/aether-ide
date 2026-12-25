# A linguagem: o Rust que você vai usar

O código dos eventos é Rust. Para fazer um app de tela você usa uma parte pequena da linguagem, que é a mostrada aqui.

## Variáveis

`let` cria uma variável. Ela só pode ser mudada se for `let mut`. Toda linha termina com `;`.

```rust
let nome = "Maria";
let mut total = 0;
total += 10;
app.message(&format!("{nome}: {total}"));
```

## Texto

Há dois tipos: `&str`, o texto escrito entre aspas, e `String`, o texto que você monta ou guarda. Para ler um campo, peça uma `String`; para entregar uma `String` a quem pede texto, ponha `&` na frente. `format!` monta texto com variáveis.

```rust
let nome = app.text("Nome").unwrap_or_default().to_string();
let frase = format!("Bem-vindo, {}!", nome.trim().to_uppercase());
app.set_text("Titulo", &frase);
```

## Números

O que vem de um campo é texto. `parse` tenta virar número e `unwrap_or` diz o que usar quando não dá.

```rust
let texto = app.text("Preco").unwrap_or_default().to_string();
let preco: f64 = texto.replace(',', ".").trim().parse().unwrap_or(0.0);
let quantidade: u32 = 3;
let total = preco * f64::from(quantidade);
app.message(&format!("Total: R$ {total:.2}"));
```

## Se, senão

As chaves são obrigatórias e não há `then`. Para comparar use `==`, para "e" use `&&`, para "ou" use `||`.

```rust
let idade: u32 = app.text("Idade").unwrap_or_default().parse().unwrap_or(0);
if idade >= 18 && app.checked("Aceito").unwrap_or_default() {
    app.message("Pode continuar.");
} else {
    app.message("Falta a idade ou o aceite.");
}
```

## Escolher entre vários casos

`match` escolhe um caminho conforme o valor. O `_` vale para todos os outros.

```rust
let opcao = app.selected("Forma").unwrap_or_default();
let nome = match opcao {
    0 => "Dinheiro",
    1 => "Cartão",
    _ => "Outra",
};
app.message(nome);
```

## Repetir

```rust
let mut soma = 0;
for numero in 1..=10 {
    soma += numero;
}
app.message(&format!("Soma: {soma}"));
```

## O que é Option e unwrap_or_default

Perguntar por um componente pode não achar nada, se o nome estiver errado. Por isso a resposta vem num `Option`, que é "tem valor" ou "não tem". `unwrap_or_default()` pega o valor, ou o vazio (texto vazio, zero, falso) quando não há.

## Funções suas

Você pode criar funções no `handlers.rs` para não repetir código. Elas não precisam receber o `app`.

```rust
pub fn somar_on_click(app: &mut App) {
    let n = ler_numero(app, "Valor1") + ler_numero(app, "Valor2");
    app.message(&format!("{n}"));
}

fn ler_numero(app: &App, campo: &str) -> f64 {
    app.text(campo).unwrap_or_default().trim().parse().unwrap_or(0.0)
}
```

## Lembrar um valor entre cliques

A função acaba e as variáveis dela somem. Para lembrar, guarde num componente, numa fonte de dados ou numa variável do programa.

```rust
use std::sync::atomic::{AtomicU32, Ordering};
static CLIQUES: AtomicU32 = AtomicU32::new(0);
let vezes = CLIQUES.fetch_add(1, Ordering::Relaxed) + 1;
app.message(&format!("Clique número {vezes}"));
```

## Para aprender mais

O livro oficial da linguagem, de graça, está em `doc.rust-lang.org/book`, e há tradução em português.
