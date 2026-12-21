# AGENTS.md — Regras de Workflow para Agentes

## Regras Obrigatórias

### Branches
- **Nunca trabalhe direto na `main`.** Crie uma branch por tarefa/feature.
- Nome da branch: `fase/N-breve-descricao` (ex: `fase/1-design-model`, `fase/2-codegen-basico`).
- Uma branch por fase do plano. Múltiplos commits dentro da mesma branch são OK.

### Workflow
1. Crie a branch a partir de `main`.
2. Implemente a tarefa na branch.
3. **Teste tudo** antes de fazer merge:
   - `cargo fmt --all -- --check` — formatação correta
   - `cargo check --locked --workspace` — compila sem erros
   - `cargo test --locked --workspace` — todos os testes passam
   - `cargo clippy --locked --workspace --all-targets -- -D warnings` — warnings falham o gate
   - Se a feature tem UI: rode `cargo run --locked -p aether-ide` e teste os fluxos na janela nativa, incluindo casos de erro. Compilação e testes unitários não provam que a interação funciona.
4. Se tudo passou: `commit` → `push` da branch → `merge` para `main` via PR ou fast-forward.
5. Se algo falhou: **corrija antes de fazer merge.** Nunca mande código quebrado para `main`.

### Commits
- Mensagens em português, concisas e descritivas.
- Formato: `tipo: descrição` (ex: `feat: design model com serialização RON`, `fix: corrige layout do container`).
- Tipos: `feat`, `fix`, `refactor`, `docs`, `test`, `chore`.
- Commits atômicos — uma mudança lógica por commit.

### Push
- Push a branch de trabalho após cada conjunto de commits coerente.
- Push da `main` após merge.
- Sempre push antes de reportar tarefa como concluída.

### Merge para main
- Só depois de testado e validado.
- Prefira fast-forward merge quando possível (branch limpa, sem conflitos).
- Se houver conflitos, resolva na branch, não na main.

### Testes
- Cada crate deve ter testes unitários para lógica de negócio.
- Testes de integração quando houver interação entre crates.
- Execute todos os gates do workflow antes de TODO merge.

### Documentação
- Atualize o README se a mudança afetar a estrutura do projeto.
- Comente código apenas quando o PORQUÊ não for óbvio.
- O plano completo está em `docs/RPA-IDE-Visual-Mobile-Rust.md`.

## Estrutura do Projeto

```
aether-ide/
├── crates/
│   ├── aether-core/        # Design Model, Property System, IR, Events, Layout types
│   ├── aether-designer/    # Form Designer (canvas egui, drag-drop, selection)
│   ├── aether-inspector/   # Object Inspector (property editor)
│   ├── aether-codegen/     # Code Generator (IR → Rust source)
│   ├── aether-runtime/     # Runtime library (layout, render, events, platform)
│   ├── aether-widgets/     # Widget definitions (shared designer/runtime)
│   └── aether-ide/         # IDE binary (compõe tudo)
├── templates/              # Templates para apps gerados
├── examples/               # Exemplos de design
├── docs/                   # Documentação e plano
├── AGENTS.md               # Este arquivo
└── Cargo.toml              # Workspace root
```

## Fases do Plano

| Fase | Branch | Descrição | Status |
|------|--------|-----------|--------|
| 1 | `fase/1-design-model` | Design Model + Designer mínimo | implementado e validado — quatro componentes, inspector, undo/redo e arquivos |
| 2 | `fase/2-codegen` | Code Generator | implementado e validado — geração de `Cargo.toml`/`main.rs`/`ui.rs`, mesclagem preservando `handlers.rs` do usuário, Ctrl+G e janela Ver código (F12) no IDE, runtime desktop eframe com render nativo da tela gerada; wgpu próprio segue na Fase 3 |
| 3 | `fase/3-runtime-desktop` | Runtime desktop (Taffy + wgpu) | implementado e validado — layout Taffy com coordenadas de tela, renderer wgpu 30 + glyphon com quads instanciados num único draw (SDF com bordas/radius e recorte por shader), ScrollView com wheel e clip, ComboBox dropdown, grupos de RadioButton, TextInput com caret por clique, seleção por arrasto com realce e clipboard Ctrl+A/C/X/V, navegação por Tab, barra de status; janela nativa verificada com app de exemplo (clique, checkbox, slider drag, digitação e Enter→on_submit) |
| 4 | `fase/4-android` | Runtime Android | pendente |
| 5 | `fase/5-ios` | Runtime iOS | pendente |
| 6 | `fase/6-componentes-delphi` | Widgets avançados (catálogo Delphi) + polish | implementado; gates verdes; validação nativa completa (previews, caption/txt do GroupBox/Memo, toggle+undo, cancel-drag) |
| 7 | `fase/7-codigo-vinculado` | Código da tela ligado ao design (estilo Delphi) | implementado e validado — gates verdes; nativo: drag coloca Texto_2, duplo clique vincula onClick e abre a aba handlers com foco, digitar marca "alterado", fechar/reabrir preserva o buffer, "Salvar handlers.rs" grava no disco, Ctrl+G regera com o edit do usuário preservado e o app gerado compila |
| 8 | `fase/8-customizacao-delphi` | Customização estilo Delphi | implementado e validado — gates verdes (fmt, check, 92 testes, clippy); nativo: abas Propriedades/Eventos, duplo clique vincula onClick (VÍNCULOS mostra `entrar_on_click` + Remover, ui.rs/handlers.rs refletem o vínculo), Remover desvincula e volta a "Salvo", Ctrl+clique no canvas e na árvore seleciona vários (todos com contorno, alça/badge só no primário), toolbar/menu Alinhar habilita com 2+, "Meio-H" centraliza (Entrar x 24→110) com mensagem "Alinhado: Centro horizontal" e undo em um passo, Ferramentas→Opções (grid/snap/slider/ordem de tabulação/Restaurar padrões) persiste em `%APPDATA%\AetherIDE\options.ron`, badges 1/2/3 só nos focáveis (Text sem badge) na ordem do documento, e TELA (nome/largura/altura) redimensiona a prancheta com "Tamanho da tela alterado" |
| 9 | `fase/9-estilo-token-classes` | Estilo: tokens de design + classes utilitárias | implementado; gates verdes — cascata nativa em Rust puro (default-do-tipo → classe nomeada → utilitário → propriedade inline, inline vence), escala embutida estilo Tailwind (`bg-blue-600`, `p-4`, `rounded-lg`, `shadow-md`, `hover:`/`pressed:`/`focus:`/`disabled:`/`dark:`, valores arbitrários `bg-[#3366cc]` e α `bg-blue-600/25`) com o documento guardando só as sobreposições; runtime desenha o estilo resolvido com sombra suave e modo escuro, prancheta espelha o runtime, inspetor tem aba Estilo com autocomplete e amostra RESOLVIDO/ESTADOS, codegen gera `src/theme.rs` (+ `.classes([...])` em `ui.rs`) com o contrato de `handlers.rs` intacto, IDE ganhou Ferramentas→Tema… (cores claro/escuro, raios, fontes, sombras, "Derivar modo escuro", apagar sobreposições com confirmação) e Biblioteca de estilos… (nome → utilitários, amostra resolvida, "usar" aplica à seleção em undo único) mais presets "Da galeria"; validação na janela nativa pendente |
| 10 | `fase/10-rodar-bat` | Lançador de teste e projeto gerado autônomo | implementado e validado — gates verdes; `rodar.bat test` rodou os quatro gates + o contrato do codegen; `rodar.bat ide` abriu a janela "Aether IDE" com o exemplo; `rodar.bat app` abriu "TelaDemo" no runtime nativo; IDE aceita `<arquivo>.aether` na linha de comando e `--gerar` sem janela; `Cargo.toml` gerado ganhou `[workspace]` (sem isso o app dentro do repositório não compilava); presets embutidos deixaram de fixar `hover:bg-blue-700`/`pressed:bg-blue-800`/`bg-white` e passaram a seguir o token semântico — trocar `primary` agora leva hover/pressed junto (teste `presets_seguem_o_token_semantico_sobreposto`); `examples/tela_demo.aether` passou a mostrar a Fase 9 inteira e tem teste próprio (`exemplo_do_repositorio_resolve_e_chega_no_codigo_gerado`), que já pegou um token morto no exemplo |
| 11 | `fase/11-estilo-undo` | Undo das edições de tema e de classes | implementado; gates verdes — `UpdateStyleDocCommand`/`StyleSnapshot` em `aether-core`, gesto coalesced por chave no IDE (slider é um passo só), flush ao fechar o editor, salvar, gerar, abrir documento e antes de desfazer/refazer; validação na janela nativa pendente |
| 12 | `fase/12-evento-scroll` | `onScroll` disparado pelo runtime | implementado; gates verdes — `RUNTIME_EVENTS` ganhou `EVENT_ON_SCROLL` (inspetor marca o evento como vivo e o codegen emite `.on_scroll(crate::handlers::<nome>_on_scroll)` + stub no `handlers.rs`), `interact::wheel` passou a devolver `(movido, [Fired])` e `gpu::on_wheel` despacha via `dispatch`; `Widget::on_scroll` novo; testes: roda dispara só quando há handler vinculado, para de disparar ao encostar o fim do conteúdo, e o `ScrollView` chega no `ui.rs`; `onLongPress` continua adiado para a fase mobile |
| 13 | `fase/13-ancoras` | Ancoras estilo Delphi (a tela acompanha o redimensionamento) | implementado; gates verdes — `Anchors`/`BoxF` em `aether-core` com `Anchors::apply` puro (esq+cima preserva o canto, dir/baixo deslocam, esq+dir e cima+baixo esticam), campo `ComponentNode.anchors` serializado so quando existe, `layout::apply_anchors` no runtime pre-order (o root vira a area util da janela e os filhos seguem o pai ja resolvido), `Widget::anchors` + `.anchors(Anchors { .. })` no `ui.rs` gerado com `Anchors`/`BoxF` no prelude, inspetor tem a linha ÂNCORAS com quatro caixas no bloco de geometria; `examples/tela_demo.aether` ancora Titulo (esq+cima+dir) e Rodape (esq+dir+baixo) para mostrar ao arrastar a borda da janela; validacao na janela nativa pendente |
| 14 | `fase/14-clipboard` | Copiar, colar e duplicar a seleção (estilo Delphi) | implementado; gates verdes — `CompositeCommand` em `aether-core` junta N comandos num passo só de undo/redo e `ComponentNode::renew()` troca os ids do subtree e remonta `EventBinding.source` e o alvo de `EventHandler::SetProperty` (testes `renew_troca_ids_e_remonta_referencias_internas`, `composite_desfaz_tudo_em_um_passo`); no IDE a área de transferência é interna — guarda `(pai, nó)` em ordem de documento sem duplicar quem já está dentro de um selecionado —, Ctrl+C/V/D e o menu Editar expõem Copiar/Colar/Duplicar, colar desloca 16 px, gera nomes únicos no documento inteiro (`Ok_copia`, `Ok_copia2`, inclusive nos descendentes nomeados), re-seleciona o que foi colado e desfaz tudo com um Ctrl+Z; abrir/novo documento limpa a área; 4 testes novos no IDE (23) e 77 no core; validação na janela nativa pendente |
| 15 | `fase/15-lancador-cobertura` | `rodar.bat test` cobre a cadeia inteira | implementado; `:gates_only` ganhou o aviso+salto da regeração quando o IDE está aberto (regerar precisa regravar `target\debug\aether-ide.exe`) e `:apps_compilam`, que roda `cargo check` em cada `examples\*_app` — assim qualquer quebra do contrato codegen/runtime aparece antes do merge; `rodar.bat test` saiu verde (rc=0) com os quatro gates, o contrato do codegen e `examples\tela_demo_app compila.`; o laço em `examples\*.aether` mantém a cobertura automática para fases novas |
| 16 | `fase/16-nudge-zorder` | Setas do teclado e ordem de pintura no designer | implementado; gates verdes — `NudgeOp::{Move,Resize}` + `nudge_selection` (seta = passo do grid, Ctrl+seta = 1 px, Shift+seta estica só quem tem `Dimension::Px`, `BatchCommand` = um passo de undo por tecla), `order_selection` usando `MoveComponentCommand` dentro do mesmo pai em `CompositeCommand` (trazer para a frente = último filho, enviar para trás = primeiro, grupo invertido para manter a pilha relativa e percorrido em ordem de documento para não depender da ordem dos cliques), `select_all` pegando os filhos diretos da raiz, itens no menu Editar e as quatro teclas; 4 testes novos no IDE (27) cobrem +8/1 px, altura mínima 8 px, `Dimension::Auto` intocado, undo de cada passo e a pilha [Um,Dois,Tres]→[Dois,Tres,Um]; validação na janela nativa pendente |
| 17 | `fase/17-rodar-no-ide` | Rodar o app gerado sem sair do IDE (F5) | implementado; gates verdes — `run_command` abre `cargo run` no `<nome>_app` com `CREATE_NEW_CONSOLE` (o console mostra build e stdout enquanto o IDE continua respondendo), `run_project` primeiro regera e para se a geração falhar ou o projeto não existir, `stop_project` usa `taskkill /T /F` para derrubar a árvore (o `cargo run` deixa filho no Windows) e `poll_run` roda a cada frame para liberar o menu quando o usuário fecha o app; menu **Executar** (Rodar F5 / Parar Ctrl+F5 / Gerar Ctrl+G) com estado visível; 2 testes novos no IDE (29) cobrem o comando, o caminho inválido e o processo já encerrado; validação na janela nativa pendente |
| 18 | `fase/18-projeto-multi-tela` | Projeto com várias telas (estilo Delphi: `.dpr` + forms) | implementado; gates verdes — `AppProject`/`ScreenRef` em `aether-core/src/project.rs` com `to_ron`/`from_ron` + `validate` (nome de tela vira identificador Rust, `screen_ident` camel-caseia "meu pedido"→`MeuPedido`, palavra-chave reservada recusada, arquivos únicos, `start` obrigatório, a última tela nunca sai) e `add_screen`/`clone_screen`/`rename_screen`/`remove_screen`/`set_start`/`move_screen`/`next_name`; no IDE o `doc`/`history`/`saved_document`/`file_path` continuam sendo a tela ativa e as demais vivem em `stored: HashMap<String, ScreenState>` (documento + undo + handlers próprios por tela), `adopt_screen` carrega do bolso → disco → documento novo sob demanda, `sync_screen_name` faz o campo TELA renomear a tela do projeto, abas de tela com ★ e ponto de sujo e menu de contexto (Editar/Renomear…/Duplicar/Definir como inicial/Remover do projeto…), menu **Projeto** com Nova/Duplicar/Renomear/Remover/Subir-Descer tela e a lista de telas iniciais, `save_project` grava cada tela + o manifesto `.aetherproj` (remover tela mantém o `.aether` no disco, como "Remove from Project" do Delphi), `open_any` aceita `.aether` (projeto de uma tela, sem manifesto — `examples/*`, `--gerar` e `rodar.bat` intocados) ou `.aetherproj`, `--gerar` num manifesto sai com `Cli::Exit(2)` e mensagem em PT porque o app com todas as telas junto é a Fase 19; 8 testes novos no core (85) e 8 no IDE (38) cobrem undo por tela, herdar o viewport, renomear arrastando estado e arquivo, salvar/reabrir o projeto e o guarda do `--gerar`; validação na janela nativa pendente |
| 19 | `fase/19-navegacao-entre-telas` | Navegação entre telas + app multi-tela gerado | implementado; gates verdes — `EventBinding.nav: Option<NavTarget>` (`NavMode::{Replace,Push,Back}`) substitui o variante morta `EventHandler::NavigateTo`, então a mesma ação roda o Rust do usuário *e* navega; `nav_flows` + `AppProject::dangling_navs` no core, botão **ir…** na aba Eventos do inspetor (`ObjectInspector.screens` alimentado pelo IDE), mapa **Projeto → Navegação do app…** com ⚠ nos destinos fora do projeto e "Criar <tela>"; no runtime `App::{goto,push,back}` → `NavAction`, `Runner` com `screens`/`current`/`stack`/`states` (a tela volta com o estado digitado) e a nova entrada `run_project(title, start, &[("Nome", screen)])`; no codegen `generate_project` escreve `src/screens/<tela>.rs` + `mod.rs` + `main.rs` de registro, `project_names` divide o `HashSet` entre telas ("Entrar" em duas telas vira `entrar_on_click`/`entrar_2_on_click`), `merge_handlers_project` preservando o `handlers.rs` do usuário, e `build_body`/`theme_fn` separados para reaproveitar o corpo sem mudar o `generate` de tela única byte por byte; no IDE `app_dir()` coloca o app do manifesto em `<projeto>_app`, `project_docs` junta tela ativa + bolso + disco, `shared_project` faz o `handlers.rs` ser do app (trocar de aba não descarta o buffer), `--gerar loja.aetherproj` gera o app inteiro sem janela; `examples/loja` (Cardapio→Pedido→Sobre) entra na cobertura do `rodar.bat test`, que ganhou o modo `projeto` e `app <nome>`; suites verdes: core 88, runtime 29, codegen 18 (+ o `cargo check` do app multi-tela real, ignorado por padrão) e IDE 43; validação na janela nativa pendente |
| 20 | `fase/20-fontes-de-dados` | Fontes de dados, conectores e ligação componente↔campo (estilo `TDataSource`) | implementado; gates verdes — `aether-core/src/data.rs` com `FieldType` (Texto/Inteiro/Decimal/Data/Logico) + `rotulo`/`inferir`, `DataValue` tratando `Vazio` como NULL (`texto_exibicao`/`numero`/`booleano`/`analisar`), `DataField`, `DataSource { nome, campos, linhas, origem }` com `from_csv`/`para_csv` em parser puro (cabeçalho torto vira `snake_ident` com sufixo numérico), `DataBind { fonte, campo }`, `CursorOp` (Primeiro/Anterior/Proximo/Ultimo/Acrescentar/Postar/Reverter) + `CursorAction`, `aceita_ligacao`, `BindFlow`/`data_binds` e `AppProject::{fonte,fonte_mut,next_source_name,dangling_binds,fonte_em_uso,validate_sources}`; `EventBinding.cursor` é `Option` com `skip_serializing_if`, então `.aether`/`.aetherproj` velhos seguem lendo e o `generate()` de tela única sem fonte sai byte por byte igual (teste dedicado); no runtime o `Dataset` tem cursor vivo (`primeiro/anterior/proximo/ultimo/ir_para/editar/alterar_*/postar/reverter/acrescentar/ordenar_por`) com `antes` guardado para o desfazer, `App::{fonte,fonte_mut,tem_fontes,fontes_mudaram,aplicar_ligacoes}` pedindo repaint quando o registro muda, `Widget::bind` e a entrada `run_project_data(title, start, telas, fontes)`; no codegen `data_rs` gera `pub fn fontes() -> Vec<(&'static str, Dataset)>`, `ui.rs` ganha `.bind(...)` e `write_events` fecha o closure na ordem handler → cursor → navegação, deixando o `crate::handlers::nome` puro quando nada foi declarado; no IDE o menu **Projeto → Fontes de dados…** abre o painel com a lista (N colunas · M linhas · K ligações), o esquema, a grade de registros (40 mostrados, linha editável), importar/exportar CSV, as ligações quebradas em destaque e *Desfazer o último gesto* restaurando fontes **e** religando as telas, com renomear/apagar fonte ou remover coluna propagando para tela ativa + bolso + disco em vez de deixar vínculo pendurado; no inspetor a seção **DADOS** (fonte → coluna, só para componente que aceita) e o botão de cursor no menu de contexto de cada evento; `examples/loja` carrega `dados/pedidos.csv` + `dados/cardapio.csv`, as duas fontes no manifesto, `Nome`→`pedido.cliente`, `Quantidade`→`pedido.itens`, `Confirmar` postando o registro e os botões `<<`/`>>`/`Próximo item` movendo o cursor — demonstração inteira declarada no design, sem handler escrito à mão; suites verdes: core 100, runtime 38, codegen 21 (+ o app multi-tela com fonte compilando no teste ignorado), IDE 45, designer 9, inspector 3, widgets 6; conectores SQLite/REST ficam para a Fase 21; validação na janela nativa pendente |

## Checklist Antes do Merge

- [ ] `cargo fmt --all -- --check` passou
- [ ] `cargo check --locked --workspace` passou
- [ ] `cargo test --locked --workspace` passou
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings` passou
- [ ] Feature com UI testada na janela nativa, inclusive casos de erro
- [ ] Commits com mensagens claras
- [ ] Push da branch feito
- [ ] Merge para `main` realizado
- [ ] Push da `main` feito
