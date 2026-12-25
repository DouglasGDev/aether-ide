# Primeiros passos

O Aether funciona como o Delphi: você desenha a tela, dá ações aos componentes e aperta F5 para rodar. O programa gerado é um app nativo escrito em Rust.

## Antes de tudo

Instale o Rust em `rustup.rs`. A IDE usa o `cargo` dele para compilar o seu app. A primeira compilação demora alguns minutos; as seguintes são rápidas.

## Seu primeiro app

- Clique em **Novo** e depois em **Salvar** para escolher a pasta do projeto.
- Arraste um **Campo de texto** e um **Botão** da paleta, à esquerda, para a tela.
- No inspetor, à direita, dê o nome `Nome` ao campo. É por esse nome que o código o encontra.
- Dê um duplo clique no botão. O código abre com o cursor dentro da função do clique.
- Escreva as duas linhas abaixo e aperte **F5**.

```rust
let nome = app.text("Nome").unwrap_or_default().to_string();
app.message(&format!("Olá, {nome}!"));
```

## No celular, enquanto desenha

Clique em **Celular** e aponte a câmera para o QR code. A tela aparece no aparelho e muda junto com o editor. Veja a página **Ver no celular**.

## O que é de quem

- `handlers.rs` é seu: é onde ficam as funções dos eventos. A IDE só acrescenta funções novas no fim, nunca reescreve as suas.
- Os outros arquivos da pasta do app são gerados de novo a cada F5. Não edite, porque a mudança se perde.
