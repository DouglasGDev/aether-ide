# Dados

Uma **fonte de dados** é uma tabela do app, como o `TDataSet` do Delphi: tem colunas, linhas e um cursor que aponta o registro atual.

## Criar

Abra **Projeto → Fontes de dados…**. Dá para digitar os registros, importar um CSV ou ligar a um banco ou a um serviço da internet.

## Ligar na tela sem código

Selecione um campo, texto, caixa ou lista e, no inspetor, escolha a fonte e a coluna. O componente passa a mostrar o registro atual. Na aba **Eventos**, **dados…** faz um botão ir ao próximo, ao anterior, gravar ou apagar.

## No código

Ler o registro atual:

```rust
let nome = app.fonte("cliente").map(|f| f.texto("nome")).unwrap_or_default();
app.message(&nome);
```

Andar e gravar um registro novo:

```rust
if let Some(clientes) = app.fonte_mut("cliente") {
    clientes.proximo();
    clientes.acrescentar();
    clientes.alterar_texto("nome", "Maria");
    clientes.postar();
}
```

Percorrer todas as linhas:

```rust
let mut nomes = Vec::new();
if let Some(clientes) = app.fonte("cliente") {
    for linha in 0..clientes.total() {
        for (coluna, valor) in clientes.registro(linha) {
            if coluna == "nome" {
                nomes.push(valor.texto_exibicao());
            }
        }
    }
}
app.message(&nomes.join(", "));
```
