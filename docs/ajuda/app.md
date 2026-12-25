# O que o app sabe fazer

Tudo passa pelo `app`. Os nomes entre aspas são os nomes dos componentes.

## Ler e escrever nos componentes

- `app.text("Nome")`: o texto de um campo, memo, botão ou rótulo.
- `app.set_text("Nome", "novo")`: muda o texto.
- `app.checked("Aceito")`: se a caixa, a chave ou o rádio está marcado.
- `app.set_checked("Aceito", true)`: marca ou desmarca.
- `app.value("Volume")`: o valor de um controle deslizante ou barra de progresso.
- `app.set_value("Volume", 50.0)`: muda o valor.
- `app.selected("Lista")`: a posição escolhida numa lista, caixa de seleção ou página de abas. A primeira é 0.
- `app.set_selected("Lista", 0)`: escolhe um item ou vira a aba.

```rust
let marcado = app.checked("Aceito").unwrap_or_default();
app.set_value("Barra", if marcado { 100.0 } else { 0.0 });
app.set_selected("Abas", 1);
```

## Telas

- `app.push("Pedido")`: abre uma tela guardando a atual.
- `app.back()`: volta para a anterior.
- `app.goto("Inicio")`: troca de tela sem guardar a atual.

## Avisos

- `app.message("Salvo!")`: mostra um aviso na barra de baixo do app.

## Dados

- `app.fonte("cliente")`: lê uma fonte de dados.
- `app.fonte_mut("cliente")`: move o cursor e grava.

O tópico **Dados** mostra como usar.
