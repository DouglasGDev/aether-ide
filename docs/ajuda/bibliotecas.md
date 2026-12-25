# Bibliotecas

Bibliotecas são pacotes prontos, do site `crates.io`, que o seu código pode usar: datas, números aleatórios, internet e milhares de outros.

## Instalar

- Abra **Projeto → Bibliotecas…**.
- Digite o nome, ou clique numa das sugestões, e aperte **Adicionar**. Sem versão, a IDE busca a mais nova (precisa de internet).
- Aperte **F5**. A biblioteca é baixada e compilada junto com o app.

A lista fica salva no projeto (`.aetherproj`). Para tirar, use **Remover** na mesma janela.

Alguns pacotes só ligam partes quando se pede. O campo **recursos** é para isso: a página do pacote no crates.io diz quais existem.

## Usar no código

Escreva o nome antes do que vai usar, ou ponha um `use` no topo do `handlers.rs`. Hífen no nome vira sublinhado: `serde-json` se escreve `serde_json`.

Data de hoje, com `chrono`:

```rust
let hoje = chrono::Local::now().format("%d/%m/%Y").to_string();
app.message(&hoje);
```

Um dado de seis lados, com `rand`:

```rust
let dado = rand::random_range(1..=6);
app.message(&format!("Saiu {dado}"));
```

Ler um JSON, com `serde_json`:

```rust
let json: serde_json::Value = serde_json::from_str(r#"{"nome": "Ana"}"#).unwrap_or_default();
app.message(json["nome"].as_str().unwrap_or("sem nome"));
```

Buscar uma página, com `ureq`. A tela fica parada enquanto a resposta não chega:

```rust
let resposta = ureq::get("https://exemplo.com")
    .call()
    .and_then(|mut r| r.body_mut().read_to_string());
match resposta {
    Ok(texto) => app.message(&format!("{} letras", texto.len())),
    Err(erro) => app.message(&format!("Falhou: {erro}")),
}
```

## Cuidado

Uma biblioteca roda código no seu computador quando é compilada. Instale só as conhecidas.
