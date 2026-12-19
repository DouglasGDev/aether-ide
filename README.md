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

O canvas é um **preview de design**, com coordenadas absolutas e snap de 8 unidades. Botões e inputs são representações visuais; não executam handlers. A tela de referência é 360 × 640 e pode ser visualizada com zoom.

## Executar

```sh
cargo run --locked -p aether-ide
```

Use uma instalação Rust atual com `rustfmt` e `clippy` e o linker da plataforma. No Windows, instale as ferramentas de compilação C++ do Visual Studio. O lockfile é versionado para reproduzir as dependências do binário.

Arraste um componente para o canvas, selecione-o e edite o inspector. Enter ou saída do campo confirma a edição. Delete remove o componente selecionado; Ctrl+Z desfaz; Ctrl+Y ou Ctrl+Shift+Z refaz; Ctrl+S abre o salvamento. Atalhos de edição não interceptam campos de texto. Os diálogos de arquivo permitem informar um caminho; sobrescrita exige confirmação.

## Validar

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Mudanças visuais também precisam ser testadas no binário nativo. Testes automatizados não substituem interação real com a janela.

## Próximas etapas

Codegen e runtime ainda são placeholders: não produzem nem executam aplicativos. Eventos Rust, layout responsivo, lista virtualizada, acessibilidade e empacotamento Android/iOS ainda não foram implementados. Renderização nativa própria não significa usar widgets UIKit/Android; essa escolha precisa ser validada antes da fase mobile. iOS exigirá macOS e Xcode.

## Arquitetura

| Crate | Responsabilidade |
|-------|------------------|
| `aether-core` | Documento, propriedades, geometria, comandos e serialização |
| `aether-designer` | Canvas, palette, seleção e preview |
| `aether-inspector` | Editor de propriedades |
| `aether-widgets` | Catálogo, defaults tipados e tema/ícones compartilhados do designer |
| `aether-ide` | Janela, arquivos e integração dos painéis |
| `aether-codegen` | Reservado para geração de código |
| `aether-runtime` | Reservado para execução das telas geradas |

## Processo

Leia [AGENTS.md](AGENTS.md): implementar em branch, validar, commitar, fazer push, integrar à main e publicar a main; nunca finalizar uma entrega apenas na branch.

O [plano original](docs/RPA-IDE-Visual-Mobile-Rust.md) contém propostas futuras, não funcionalidades já disponíveis nem prazos garantidos.
