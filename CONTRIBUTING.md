# Como contribuir · Contributing

Obrigado por ajudar. Issues e pull requests podem ser em português ou inglês. O código, os comentários e a interface são em português.

Thanks for helping. Issues and pull requests are welcome in English or Portuguese. Code, comments and interface are in Portuguese.

## Rodar · Run

```sh
cargo run --locked -p aether-ide
```

A IDE abre num projeto de teste, em `workspace/`. Para recomeçar do zero, apague essa pasta.

The IDE opens a test project in `workspace/`. Delete that folder to start over.

## Antes do pull request · Before a pull request

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

No Windows, `rodar.bat test` também compila cada exemplo. Se a mudança mexe na interface, teste na janela: teste automático não prova que o clique funciona.

On Windows, `rodar.bat test` also builds every example. If you change the interface, try it in the real window: a passing test does not prove that a click works.

## Combinados · Conventions

- Uma branch por assunto, criada a partir da `main`. · One branch per subject, from `main`.
- Commits no formato `tipo: descrição` (`feat`, `fix`, `refactor`, `docs`, `test`, `chore`). · Same format in your commits.
- O `handlers.rs` é de quem usa a IDE: o gerador nunca reescreve o que já está lá. · The generator never rewrites code already in `handlers.rs`.

## Onde fica cada coisa · Where things live

| Crate | |
|---|---|
| `aether-core` | documento, estilo, dados · document, style, data |
| `aether-designer` | prancheta e paleta · canvas and palette |
| `aether-inspector` | propriedades e eventos · properties and events |
| `aether-widgets` | componentes e peças da interface · components and UI parts |
| `aether-ide` | a janela da IDE · the IDE window |
| `aether-codegen` | gera o projeto Rust · Rust code generation |
| `aether-runtime` | desenha e roda o app gerado · runs the generated app |
| `aether-data` | CSV, SQLite, ODBC, REST |
| `aether-espelho` | ver no celular · phone preview |
| `aether-apk` | APK do Android · Android APK |

## Licença · License

Salvo aviso em contrário, toda contribuição enviada entra sob **MIT OR Apache-2.0**, sem condições adicionais.

Unless you state otherwise, any contribution you submit is licensed under **MIT OR Apache-2.0**, without additional terms.
