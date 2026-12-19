# Aether IDE

IDE visual estilo Delphi para desenvolvimento mobile em Rust, sem WebView.

## Implementado

- Workspace desktop nativo com egui/eframe, menus de arquivo/edição e toolbar com ícones vetoriais.
- Biblioteca e estrutura em painéis independentes; inspector organizado por identidade, geometria, conteúdo, estado e aparência.
- Prancheta com réguas, zoom, indicação de tamanho e estado vazio orientativo.
- Form Designer com catálogo Delphi: Container, Caixa de grupo, Texto, Memo, Imagem, Lista, Botão, Campo de texto, Caixa de seleção, Botão de opção, Caixa de combinação, Barra de progresso e Controle deslizante.
- Arrastar componentes da palette para a tela ou para containers.
- Selecionar pelo canvas ou pela árvore; mover e redimensionar pelo canto inferior direito.
- Object Inspector para nome, posição, tamanho e propriedades tipadas.
- Undo/redo de criação, remoção, movimentação, tamanho e propriedades.
- Salvar e reabrir projetos `.aether` em RON.
- Geração de projeto Rust a partir do design (`Ctrl+G` ou Arquivo → Gerar projeto Rust…): `Cargo.toml`, `src/main.rs` e `src/ui.rs` são regerados; `src/handlers.rs` pertence ao usuário e recebe apenas os stubs ausentes.
- Janela "Ver código" (`F12` ou botão na barra) com abas: `handlers.rs` editável (botão "Salvar handlers.rs") e `ui.rs` somente leitura. O buffer do editor tem prioridade sobre o disco na geração.
- Duplo clique em um componente no canvas vincula e abre o handler padrão do evento na janela de código, como no Delphi; duplo clique na linha de um evento no inspector faz o mesmo para aquele evento.
- Runtime desktop (`aether-runtime`): o projeto gerado abre a tela com eframe/egui e executa os handlers ligados aos eventos.

O canvas é um **preview de design**, com coordenadas absolutas e snap de 8 unidades. A execução real dos handlers acontece no projeto gerado, não no designer. A tela de referência é 360 × 640 e pode ser visualizada com zoom.

## Executar

```sh
cargo run --locked -p aether-ide
```

Use uma instalação Rust atual com `rustfmt` e `clippy` e o linker da plataforma. No Windows, instale as ferramentas de compilação C++ do Visual Studio. O lockfile é versionado para reproduzir as dependências do binário.

Arraste um componente para o canvas, selecione-o e edite o inspector. Duplo clique em um componente abre o código dele em `handlers.rs`, já posicionado na função. Enter ou saída do campo confirma a edição. Delete remove o componente selecionado; Ctrl+Z desfaz; Ctrl+Y ou Ctrl+Shift+Z refaz; Ctrl+S abre o salvamento; Ctrl+G gera o projeto Rust ao lado do arquivo salvo (`<nome>_app`); F12 abre e fecha a janela de código da tela. Atalhos de edição não interceptam campos de texto. Os diálogos de arquivo permitem informar um caminho; sobrescrita exige confirmação.

## Gerar e rodar o app

Com o projeto salvo (por exemplo, `tela.aether`), `Ctrl+G` escreve `tela_app/` ao lado: `Cargo.toml`, `src/main.rs`, `src/ui.rs` e `src/handlers.rs`. Depois:

```sh
cd tela_app
cargo run
```

`src/ui.rs` é regerado a cada execução e não deve ser editado; a lógica vive em `src/handlers.rs`, que o IDE apenas completa com os stubs que faltam. Dá para editar o `handlers.rs` direto na janela "Ver código" sem sair do designer: as alterações pendentes aparecem marcadas como "alterado", "Salvar handlers.rs" grava no disco, e na geração o que está aberto no editor vence o que está no arquivo.

## Validar

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Mudanças visuais também precisam ser testadas no binário nativo. Testes automatizados não substituem interação real com a janela.

## Próximas etapas

O runtime atual é o backend desktop (eframe/egui); o renderer próprio em wgpu e os backends Android/iOS chegam nas próximas fases. `onLongPress` e `onScroll` ainda não são disparados pelo runtime. Layout responsivo, lista virtualizada, acessibilidade e empacotamento mobile continuam pendentes. Renderização nativa própria não significa usar widgets UIKit/Android; essa escolha precisa ser validada antes da fase mobile. iOS exigirá macOS e Xcode.

## Arquitetura

| Crate | Responsabilidade |
|-------|------------------|
| `aether-core` | Documento, propriedades, geometria, comandos e serialização |
| `aether-designer` | Canvas, palette, seleção e preview |
| `aether-inspector` | Editor de propriedades |
| `aether-widgets` | Catálogo, defaults tipados e tema/ícones compartilhados do designer |
| `aether-ide` | Janela, arquivos e integração dos painéis |
| `aether-codegen` | Geração de `ui.rs`, `main.rs`, `Cargo.toml` e mesclagem de `handlers.rs` |
| `aether-runtime` | Execução desktop das telas geradas (eframe/egui; wgpu na Fase 3) |

## Processo

Leia [AGENTS.md](AGENTS.md): implementar em branch, validar, commitar, fazer push, integrar à main e publicar a main; nunca finalizar uma entrega apenas na branch.

O [plano original](docs/RPA-IDE-Visual-Mobile-Rust.md) contém propostas futuras, não funcionalidades já disponíveis nem prazos garantidos.
