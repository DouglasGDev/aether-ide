# Guia do Aether

[Voltar ao começo](../README.pt-BR.md)

**IDE visual feita em Rust: desenhe a tela, escreva só a lógica e rode nativo — sem WebView.**

Página do projeto: <https://douglasgdev.github.io/aether-ide/> — a mesma ideia, as telas reais e como rodar.

![A IDE do Aether: paleta e estrutura à esquerda, a tela no centro e a aba Eventos à direita, com um botão ligado à função saudar_on_click](assets/ide-designer.png)

Você desenha a interface arrastando componentes (Texto, Botão, Campo de texto, Lista, Slider, Switch…) numa prancheta com coordenadas absolutas, ajusta tudo no painel de propriedades e dá duplo clique para cair direto na função do evento — a tela de código abre no centro da própria IDE. O Aether gera o projeto Rust: `ui.rs` é do gerador, `main.rs` é do gerador, **`handlers.rs` é seu** — o IDE nunca sobrescreve sua lógica, apenas acrescenta a função de cada evento que você atribuir.

## Com a cara que você quiser

Oito temas com um clique, estilos prontos no inspetor e texto que quebra linha sozinho. O que aparece na prancheta é o que o app mostra. As três telas abaixo são o exemplo [`examples/vitrine`](../examples/vitrine), o mesmo que a IDE abre como projeto de teste.

<p>
<img src="assets/vitrine-inicio.jpg" width="240" alt="Tela inicial no tema escuro, com cartões de vendas e meta e dois botões">
<img src="assets/vitrine-painel.jpg" width="240" alt="Painel com duas abas e barras de progresso por produto">
<img src="assets/vitrine-ajustes.jpg" width="240" alt="Ajustes com interruptor, caixa de seleção, controle deslizante e campo de texto">
</p>

![A janela de temas com oito cartões: Padrão, Oceano, Esmeralda, Violeta, Pôr do sol, Grafite, Meia-noite e Neon](assets/ide-temas.jpg)

## No celular, enquanto você desenha

Clique em **Celular** na IDE, leia o QR code com a câmera e a tela aparece no aparelho. O que você muda no editor chega na hora, sem compilar e sem instalar nada: funciona pelo navegador, em Android e iPhone, na mesma rede do computador.

- Navegação, toques, listas e digitação funcionam no celular.
- O código de `handlers.rs` só roda no app compilado (`F5`).
- Não é um APK. Para o app instalável, veja a seção abaixo.

Passo a passo e o que fazer se não conectar: [docs/ajuda/celular.md](ajuda/celular.md).

## APK para Android

**Executar → Gerar APK (Android)** cria o arquivo de instalação, com o seu código Rust dentro, e **Instalar no celular (USB)** manda direto para o aparelho. Precisa do Android Studio com o NDK e, uma vez, de `rustup target add aarch64-linux-android`.

É a primeira versão, já aberta num Galaxy F41 com Android 12: o app leva um ícone próprio (**Projeto → Ícone do app…**, ou a inicial do nome na cor do tema), o APK leva a chave de teste (não serve para a Play Store), roda só em 64 bits e ainda não inclui fontes de banco ou internet. O iPhone exige um Mac e continua no plano. Detalhes: [docs/ajuda/android.md](ajuda/android.md).

## Do zero ao app rodando

Você precisa de um Rust atual ([rustup.rs](https://rustup.rs)) e, no Windows, das ferramentas de compilação C++ do Visual Studio.

```sh
cargo run --locked -p aether-ide
```

**1. Solte um botão.** Arraste **Botão** da paleta para a tela. Na aba **Propriedades**, escreva `Saudar` em **Nome** e em **Rótulo** — é do nome que sai o nome da função.

**2. Crie o evento.** Na aba **Eventos**, em **Clique**, aperte **Criar** (ou dê duplo clique no botão da prancheta).

![Botão Saudar selecionado na prancheta e a aba Eventos com os botões Criar](assets/ide-eventos.png)

**3. Escreva a função.** A IDE abre o `handlers.rs` em `saudar_on_click`, vazia e com o cursor dentro:

```rust
pub fn saudar_on_click(app: &mut App) {
    app.message("Olá, Aether!");
}
```

Não precisa decorar a API: no painel **Inserir no código**, **Mostrar mensagem** escreve a chamada no cursor e você só digita o texto.

![Tela de código com a lista de funções, o painel Inserir no código e a função saudar_on_click](assets/ide-codigo.png)

**4. Aperte Rodar** (`F5`). Num projeto novo a IDE pergunta onde salvar e segue sozinha. A **Saída** mostra o `cargo` compilando — a primeira vez leva alguns minutos — e o app abre numa janela própria. Clique em **Saudar**: a mensagem aparece na barra de baixo do app.

![A IDE com a Saída marcando "app aberto" logo abaixo do código](assets/ide-rodando.png)

<img src="assets/app-loja.png" width="362" alt="O app gerado rodando em janela nativa, com o botão Saudar">

**Errou?** O erro do compilador aparece no topo da Saída com arquivo e linha, e o editor já abre nela:

![Saída com o erro de compilação clicável e o editor posicionado na linha do handlers.rs](assets/ide-erro.png)

As capturas são da janela nativa, com o projeto [`examples/loja`](../examples/loja) e um botão a mais.

## O app gerado

![O runtime desktop nativo renderizando uma tela gerada](assets/runtime-desktop.png)

O app gerado roda em um runtime próprio: layout com [Taffy](https://github.com/DioxusLabs/taffy), render com [wgpu](https://github.com/gfx-rs/wgpu) (quads SDF instanciados num único draw call) e texto com [glyphon](https://github.com/grovesNL/glyphon)/cosmic-text. Nada de Electron, nada de WebView, nada de bridge JavaScript — é um binário nativo desenhando na GPU.

A aparência segue a mesma ideia: **tokens de design e classes utilitárias no estilo do Tailwind, implementados em Rust puro** e resolvidos pelo runtime. Você escreve `bg-primary rounded-lg p-4 shadow-md hover:bg-blue-700` no inspetor; o IDE pré-visualiza e o `theme.rs` gerado carrega os tokens do projeto — sem folha de estilo, sem parser de CSS.

![Interações do runtime: scroll com recorte, dropdown, radio, seleção e clipboard](assets/runtime-scroll-interaction.png)

## Por que isso existe

Rust tem ótimas ferramentas para o backend e um vácuo no desenvolvimento visual de UI de aplicação: montar tela à mão em código é lento para protótipo, e as alternativas visuais ou amarram você a um ecossistema pesado (Electron, Qt) ou a um framework específico demais. O Aether quer ser o caminho do meio: **o designer é a fonte da verdade da tela, o código é a fonte da verdade do comportamento**, e o resto é gerado e regerado sem medo.

A tela é um documento (`.aether`, RON) versionável; a geração é determinística; o runtime é o mesmo contrato em todas as plataformas. Desktop primeiro; o Android está na primeira versão e o iOS é a fase seguinte.

## Fluxo de trabalho

1. **Arraste** componentes da biblioteca para a prancheta (snap de 8 px, réguas, zoom).
2. **Configure** identidade, geometria, conteúdo, estado e aparência no inspector; marque **Âncoras** (esq/cima/dir/baixo) para que o componente acompanhe o redimensionamento da janela — `esq+dir` estica, `baixo` gruda no rodapé, nada marcado deixa o componente parado. Na aba **Eventos**, cada evento mostra a função que chama, e dali você escolhe uma que já existe, cria, digita outro nome ou desliga com *(nenhuma)*. Só evento atribuído gera função — e uma função já escrita com o nome do componente continua ligada. **Ctrl+clique** seleciona vários componentes e a barra/-menu **Alinhar** distribui ou alinha irmãos em um único passo de undo/redo. **Ctrl+C**/**Ctrl+V**/**Ctrl+D** copiam, colam e duplicam a seleção (multi-seleção incluída): a cópia ganha ids e nomes novos (`Ok`, `Ok_copia`, `Ok_copia2`), cai 16 px abaixo do original e vem como **um** passo de undo. **Mexa pelo teclado**: as setas movem a seleção no passo do grid, `Shift+setas` esticam, `Ctrl+setas` anda 1 px, `Ctrl+A` seleciona o topo da tela e `Ctrl+Shift+F`/`Ctrl+Shift+B` trazem para a frente ou enviam para trás — a ordem dos filhos do pai é a ordem de pintura. Desfaz/refaz com `Ctrl+Z`/`Ctrl+Y`. As **Opções do IDE** (grid, snap, ordem de tabulação) persistem entre sessões.
3. **Estilize sem CSS**: a aba **Estilo** do inspetor aceita classes utilitárias com autocomplete (`bg-primary`, `rounded-lg`, `p-4`, `shadow-md`, `hover:bg-blue-700`, `dark:text-white`, `bg-[#3366cc]`), **Ferramentas → Tema…** edita os tokens do projeto (cores por modo, raios, fontes, sombras) e **Ferramentas → Biblioteca de estilos…** agrupa utilitários em classes nomeadas que você aplica à seleção. A cascata é `padrão do tipo → classe → utilitário → propriedade inline`. Trocar um token arrastando um slider é **um** passo de `Ctrl+Z` — o IDE fecha o gesto quando você para de mexer.
4. **Várias telas num app**: o botão **+** na aba de telas, ou **Projeto → Nova tela**, cria uma tela nova limpa herdando o tamanho da prancheta. Cada tela tem nome próprio e arquivo `.aether` próprio; trocar de aba guarda o documento e o `Ctrl+Z` de cada uma. Botão direito na aba renomeia, duplica, define a **tela inicial** (★) ou remove do projeto — remover não apaga o arquivo do disco. **Ctrl+S** grava todas as telas e o manifesto `projeto.aetherproj`. Com manifesto, o `handlers.rs` passa a ser **um arquivo do app**, não da aba: trocar de tela não perde o código em edição.
5. **Diga para onde a ação vai**: na aba **Eventos**, o botão **ir para…** de cada evento escolhe o destino — **Abrir X** troca a tela no lugar, **Empilhar X** põe a tela sobre a atual e **← Voltar** desfaz o último passo (a pilha de telas). O vínculo mora no evento, então o mesmo clique roda o seu Rust *e* navega. **Projeto → Navegação do app…** abre o mapa: cada tela, cada ação com destino e um ⚠ nos destinos que ainda não são tela do projeto — com botão para criar a tela que falta na hora.
6. **Duplo clique** num componente (ou no nome do evento) abre a **tela de código** no centro da janela, já dentro da função. São três abas: `handlers.rs` (seu), `ui.rs` e `theme.rs` (gerados, só leitura), com números de linha e realce. À esquerda, a lista de funções com busca (as ainda vazias ficam recolhidas) e **Inserir no código**, que escreve no cursor as linhas do componente escolhido: ler ou mudar o texto, marcar, ler o valor, o item escolhido, mostrar mensagem, abrir outra tela. O Enter mantém o recuo, o Tab vale quatro espaços, `F12` vai e volta, e se outro editor mexer no `handlers.rs` enquanto você tem alterações a IDE pergunta qual versão fica.
7. **`Ctrl+G`** gera o projeto Rust ao lado do arquivo salvo (`<nome>_app/`): `Cargo.toml`, `src/main.rs`, `src/ui.rs`, `src/theme.rs` e `src/handlers.rs`. Num projeto multi-tela, o app sai em `<projeto>_app/` com **um módulo por tela** (`src/screens/cardapio.rs`, `src/screens/pedido.rs`, …) e o `main.rs` registra todas elas — `handlers.rs` continua sendo seu.
8. **`F5`** (ou **Rodar**) gera, compila e abre o app no runtime nativo (`Ctrl+F5` para, `Ctrl+G` só regera). O `cargo` fala na **Saída**, dentro da IDE: os erros ficam no topo, cada `arquivo:linha` é clicável e, quando a falha é no `handlers.rs`, o editor já abre nela. Os apps compilam num `target/apps` comum (a menos que você defina `CARGO_TARGET_DIR`), então o runtime não recompila a cada projeto. Por conta própria, `cargo run` no projeto gerado faz o mesmo caminho.

```sh
# IDE, já no projeto de teste
cargo run --locked -p aether-ide

# IDE já com um documento aberto
cargo run --locked -p aether-ide -- examples/tela_demo.aether

# abrir um projeto multi-tela pelo manifesto
cargo run --locked -p aether-ide -- examples/loja/loja.aetherproj

# só regerar o projeto Rust de um documento (sem abrir janela)
cargo run --locked -q -p aether-ide -- --gerar examples/tela_demo.aether

# regerar o app inteiro a partir do manifesto (um módulo por tela)
cargo run --locked -q -p aether-ide -- --gerar examples/loja/loja.aetherproj

# projeto gerado
cd examples/tela_demo_app && cargo run
```

No Windows, `rodar.bat` faz a volta completa — compila o workspace, regera **todos** os
`examples/*_app` (o laço varre cada `examples\*.aether` **e** cada `examples\*\*.aetherproj`, então uma
fase nova entra na cobertura sem editar o arquivo) e abre o que você pedir:

| Comando | O que roda |
|---------|------------|
| `rodar.bat` | build → gera os exemplos → abre o IDE no projeto de teste (`workspace/`) |
| `rodar.bat projeto` | build → gera os exemplos → abre o IDE com o manifesto multi-tela (`examples\loja\loja.aetherproj`) |
| `rodar.bat app` | abre o app gerado no runtime nativo (wgpu) |
| `rodar.bat app loja` | abre um app por nome — `examples\loja_app` ou `examples\loja\loja_app` |
| `rodar.bat test` | os quatro gates + o contrato do codegen + cada `examples\*_app` compilando no runtime + a sonda clicando as ações de cada desenho |
| `rodar.bat validar` | só a sonda: clica cada ação de cada `examples\*.aether` e `examples\*\*.aetherproj` e falha se algo bloqueia |
| `rodar.bat tudo` | gates → gera exemplos → IDE |

Use uma instalação Rust atual com `rustfmt` e `clippy` e o linker da plataforma. No Windows, instale as ferramentas de compilação C++ do Visual Studio. O lockfile é versionado para reproduzir as dependências do binário.

O manifesto do projeto é um arquivo RON simples (`name`, `start`, `screens[{name, file}]`) — abrir um `.aetherproj` pelo botão **Abrir** traz a tela inicial e as demais sob demanda.

Um projeto de exemplo está em [`examples/tela_demo.aether`](../examples/tela_demo.aether) — abra pelo botão **Abrir**.

## Trabalhar com um assistente

`aether-ide --mcp` abre a IDE sem janela, falando [MCP](https://modelcontextprotocol.io) pela entrada e pela saída. Qualquer assistente que fale MCP com um programa local passa a desenhar no mesmo projeto que você tem aberto:

| Ferramenta | O que faz |
|---|---|
| `app_ver`, `app_catalogo` | mostra o app, uma tela, o código das funções e os componentes que existem |
| `app_criar`, `app_tela` | cria o app; cria, renomeia ou remove telas |
| `app_adicionar`, `app_alterar`, `app_apagar` | mexe nas peças de uma tela |
| `app_codigo` | escreve uma função do `handlers.rs` e deixa o resto do arquivo como está |
| `app_conferir` | a auditoria da IDE: o que impede de gerar e o que merece atenção |
| `app_gerar` | escreve o projeto Rust ao lado, sem tocar no seu `handlers.rs` |
| `app_previa` | abre a prévia ao vivo no computador e devolve o endereço |

A janela da IDE acompanha: quando o arquivo de uma tela muda por fora, ela relê. Se você tem alterações não salvas naquela tela, a IDE pergunta qual versão fica.

Cada vez que a janela abre, a IDE anota em `%APPDATA%\AetherIDE\instalada.json` onde está e como falar com ela. Um programa como o assistente [Aether](https://github.com/DouglasGDev/aether) lê esse arquivo e se conecta sozinho.

### Dentro de outro programa

No Windows, `aether-ide --encaixada <janela> <projeto.aetherproj>` abre a IDE como parte da janela de outro programa. É assim que o Aether a mostra no lugar do editor de texto dele. Encaixada, a IDE:

- grava sozinha quando a mão para, e também ao fechar;
- vai para a tela, a peça ou a função em que o assistente acabou de mexer, a não ser que você esteja mexendo naquele instante;
- mostra um painel lateral de cada vez quando falta largura.

A conversa é por linhas em JSON. Na entrada, ordens: `{"abrir":{"projeto":"…","arquivo":null}}`, `{"mostrar":{"projeto":"…","tela":"…"}}` e `{"recortar":{"furos":[[x,y,largura,altura]]}}`. Na saída, `{"janela":123}` diz qual janela posicionar, e `{"estado":{…}}`, a cada mudança, o que está na tela. Fechar a entrada é pedir para gravar e sair.

## Pacote para Windows

```powershell
powershell -ExecutionPolicy Bypass -File .\empacotar.ps1
```

Monta `dist\aether-ide-<versão>-windows-x64.zip` com a IDE, os três crates de que o app gerado precisa, o `Cargo.lock`, os exemplos, a ajuda e as licenças. A IDE procura tudo isso ao lado do executável, e o script recusa o pacote se o binário ainda citar um caminho da máquina que compilou. Quem recebe o `.zip` ainda precisa do Rust instalado; o [LEIA-ME](../distribuicao/LEIA-ME.txt) que vai junto explica.

## O que já funciona

| Área | Estado |
|------|--------|
| Design Model (documento RON, propriedades tipadas, undo/redo) | ✅ |
| Designer visual (canvas, palette, inspector, árvore, snap, zoom) | ✅ |
| Customização (abas Propriedades/Eventos, multi-seleção Ctrl+clique, alinhar/distribuir, copiar/colar/duplicar, setas movendo/esticando, ordem de pintura, Opções persistidas, ordem de tabulação) | ✅ |
| Estilo: tokens de design + classes utilitárias nativas (cascata, variantes de estado, modo escuro, sombra); temas prontos e estilos de um clique | ✅ |
| Codegen (`ui.rs`/`main.rs`/`theme.rs`/`Cargo.toml` + mesclagem de `handlers.rs`); projeto: um módulo por tela + registro | ✅ |
| Projeto multi-tela (`projeto.aetherproj` + um `.aether` por tela, abas, tela inicial, salvar/abrir tudo) | ✅ |
| Navegação declarada no evento (`trocar` / `empilhar` / `voltar`), mapa de navegação no IDE e `app.goto`/`app.push`/`app.back` no runtime | ✅ |
| Executar sem sair do IDE (`F5` gera, compila e abre o app, `Ctrl+F5` para), com a **Saída** dentro da IDE: build, contagem de erros, erros clicáveis e salto para a linha que não compilou | ✅ |
| Tela de código no centro (`F12`): `handlers.rs` com números de linha, realce, lista de funções e **Inserir no código**; `ui.rs` e `theme.rs` somente leitura | ✅ |
| Aba **Eventos**: escolher, criar e desligar a função de cada evento; só o evento atribuído gera função, e o corpo nasce vazio | ✅ |
| Fechar com alterações pergunta antes; rodar ou gerar um projeto nunca salvo pede primeiro onde salvar | ✅ |
| Runtime desktop Taffy + wgpu: quads SDF instanciados, texto glyphon | ✅ |
| Interações nativas: clique, hover, slider drag, checkbox/switch, dropdown do ComboBox, grupos de RadioButton, scroll com recorte (**com `onScroll` disparado**), **toque longo no botão (`onLongPress` aos 0,5 s, no lugar do clique; com o dedo, dispara ainda em cima)**, **deslizar para o lado (`onSwipeLeft`/`onSwipeRight`, e troca de aba)**, rolagem com impulso no toque, Tab/Shift+Tab, caret por clique, seleção por arrasto, Ctrl+A/C/X/V | ✅ |
| Ver no celular por QR code, atualizando enquanto você edita (desenho e navegação, sem o código de `handlers.rs`) | ✅ |
| Porta para assistentes (`--mcp`): criar o app, desenhar, conferir, gerar e abrir a prévia; a janela relê o que mudou por fora | ✅ |
| APK Android: gerar e instalar pela IDE, ícone do app, toque, botão Voltar e teclado | 🧪 primeira versão: abre num aparelho real |
| Runtime iOS | 🚧 planejado |
| Âncoras no runtime (esq/cima/dir/baixo; a tela acompanha o redimensionamento da janela) | ✅ |
| Layout responsivo por flex: o container liga `flex` no inspetor e passa a distribuir os filhos — sentido, `gap`, percentual da janela, `min`/`max`, margem e `flex_grow` — e o app gerado recebe `.layout(...)` só quando pediu; documento sem flex continua gerando o mesmo `ui.rs` de antes | ✅ |
| Prévia de janela na prancheta: a alça no canto inferior direito da tela só aparece quando o documento reage à janela, e arrastá-la resolve âncora e flex pela mesma conta do app — `Esc` volta ao tamanho gravado no arquivo | ✅ |
| Campos de distribuição no inspetor: `justify_content`, `align_items`, `min_*`/`max_*`, `margin`, **`padding` pelas quatro bordas** e `flex_grow` se escrevem na aba **Propriedades** com a prancheta acompanhando — o autor monta a distribuição sem abrir o `.aether` | ✅ |
| Fontes de dados (esquema + registros no manifesto, CSV entra e sai, painel **Fontes de dados**, ligação componente↔campo, cursor no botão) | ✅ |
| Validação do app desenhado: a sonda clica cada ação e confere tela, registro da fonte e letra nos estados do mouse — `F6` no IDE, `--validar` na linha de comando e porteira do `rodar.bat test` | ✅ |
| Conectores externos (SQLite, ODBC, REST) alimentando a mesma fonte — `csv:` · `sqlite:arquivo.db#tabela` · `odbc:DSN_LOJA#pedidos` · `https://api/x#data.itens`, com `%VAR%` do ambiente e recuo para as linhas do manifesto | ✅ |
| Compatibilidade com outros bancos pelo ODBC do Windows — Access, SQL Server, Oracle, dBase, Paradox…: DSN ou string de conexão inteira, senha só como `%VAR%`, o que está escrito na origem é sempre leitura (`DROP`/`UPDATE`/`INSERT` recusados na gramática — quem escreve é a reconciliação) e `Dbq=` subindo um nível no app gerado | ✅ |
| A recusa do ODBC diz a largura: quando o driver não abre, a mensagem nomeia o que este processo vê (do gerenciador) e o que está instalado na outra largura (do registro `Wow6432Node`), em vez do mudo "Nome da fonte de dados não encontrado" — e nunca ecoa a conexão, que já chega com a senha expandida | ✅ |
| REST autenticado e paginado — `{Authorization: Bearer %TOKEN%; Accept: application/json}` no fim da origem e `?page=*P*` (ou `*N*`) andando sozinho; o token fica no ambiente, nunca no `.aetherproj` nem no código gerado | ✅ |
| `ListView` do app lendo a fonte: uma linha por registro, a linha marcada é o cursor, clicar troca o registro de toda a tela e a roda rola dentro da caixa | ✅ |
| Interface organizada num vocabulário de peças — uma superfície por arquivo, contagem em pílula, explicação só no hover ([`docs/design-system.md`](design-system.md)) | ✅ |
| `ComboBox` lendo a fonte: a suspensa é a coluna da fonte e escolher nela move o registro de toda a tela | ✅ |
| Painel **Fontes de dados** em lista + inspetor: a fonte se lê na linha (colunas, registros, ligações), editor abre só quando o autor pede, a grade tem cabeçalho de coluna e linha digitável no prumo | ✅ |
| Grade de registros virtualizada — só o recorte visível é desenhado, então uma fonte com centenas de linhas continua alcançável na roda; o cabeçalho fica fora da área rolável e cada caixa roda sozinha | ✅ |
| Busca de coluna digitada no **Campo** ligado ao `ComboBox`: três letras bastam, Enter escolhe quando sobra um acerto e o campo volta ao valor ligado quando o cursor sai — igual ao autocomplete da aba **Estilo**, que agora aparece na tela | ✅ |
| Fonte viva no painel: prazo (`ttl`) no manifesto, recarga automática quando o prazo vence, chip com a idade da leitura e a estampa que preserva a edição do autor — a recarga que não bate cala a voz em vez de amassar a grade | ✅ |
| Gravar na origem (CSV): o aperto no botão passa a grade por cima do arquivo que é a origem, com escrita temporária + `rename` para o arquivo nunca ficar pela metade, e o cabeçalho que não confere barra a escrita | ✅ |
| Fonte viva no app gerado: o prazo do manifesto vale dentro do app — o runtime reabre o conector numa thread quando vence, o cursor segue o registro (não o índice) e a linha que chegou acorda o laço para pintar na hora, com a janela parada; origem fora do ar deixa as linhas como estavam, esquema que muda cala a fonte com o motivo na barra de status, registro em edição se cala uma volta só e `ttl: 0` é parada | ✅ |
| Lista virtualizada no app: o `ListView` ligado a uma fonte pinta só a fatia que cabe na caixa — 5.000 registros custam o mesmo quadro de dez, o índice da fonte é o que marca o cursor e o que fica na chave do glifo, e a roda e o clique medem a contagem sem materializar a coluna | ✅ |
| Suspensa do `ComboBox` com teto e rolagem: a caixa ligada à fonte mostra dez linhas e a roda rola o que passa do teto — 5.000 registros não fazem 140.000 px de suspensa, o clique devolve o índice da coluna e a sonda só escolhe o que está pintado | ✅ |
| Suspensa do `ComboBox` dentro da janela: perto do rodapé ela vira para cima, se corta no lado que tem mais espaço e nunca sai da tela — a fatia pintada cobre a janela visível inteira, sem faixa em branco no pé da caixa durante a rolagem | ✅ |
| Gravar na tabela SQLite: reconciliação pela chave primária — atualiza o que já está lá, insere o que a fonte trouxe e remove o que a fonte não tem, numa transação só com todo valor ligado como parâmetro; o ensaio em `READ_ONLY` conta antes de escrever e a remoção pede confirmação, sem chave primária única ou com `SELECT` na origem o Aether recusa com nome próprio | ✅ |
| Gravar na tabela pelo ODBC: o mesmo reconciliar no banco de fora — `SQLColumns` diz o tipo declarado de cada coluna e `SQLPrimaryKeys` diz qual delas é a chave, `UPDATE`/`INSERT`/`DELETE` saem numa transação só com todo valor ligado como parâmetro, e o `-1` que o Access escreve para SIM não vira edição linha por linha; driver que não devolve catálogo é recusado com nome em vez de adivinhar tipo, e chave composta é recusa dos dois lados | ✅ |
| Acessibilidade: o app fala por AccessKit — nome do controle, papel, casa na ordem do Tab, valor digitado, linha marcada e estado (marcado/desmarcado, desabilitado) — e a janela só monta a árvore quando há leitor de tela ouvindo | ✅ |
| Acessibilidade no IDE: a prancheta publica a mesma árvore dos mesmos componentes, o número do Tab vem da conta do documento, o selo diz quem é ao hover e o inspetor tem **Nome para o leitor** com a fala e a casa do Tab ao lado | ✅ |
| Auditoria de acessibilidade: controle que o Tab visita e só tem o nome interno para falar vira aviso (`sem-nome-para-o-leitor`) na validação do app e do projeto, e dois componentes com o mesmo número na mesma caixa viram `tab-order-duplicado` | ✅ |
| Ordem do Tab escrita no inspetor: **numerar** põe a casa em que o componente foi desenhado (não move nada sozinho), o campo troca o número e **auto** apaga a autoria — a prancheta, o Tab/Shift+Tab do app, a casa anunciada ao leitor e o `.tab_order(n)` do código gerado obedecem ao mesmo número, e um `.aether` de antes continua byte-idêntico | ✅ |
| Operação de escrita no manifesto — `PUT https://api.acme.test/pedidos/{id}` ao lado da origem REST: o verbo, o endereço e a coluna que entra no caminho são do autor, e o que não confere (origem que não é REST, `{campo}` sem coluna, URL torta, marcador de página) é recusado na validação do projeto, onde ele ainda vê o que escreveu | ✅ |
| Escrita de volta no REST, linha por aperto: o botão **mandar** da linha abre a prévia do pedido — verbo, endereço com a linha dentro, corpo sem as células vazias e os nomes dos cabeçalhos — e só então abre a conexão; o `%VAR%` do acesso é lido do ambiente na hora de mandar, nunca escrito na tela, e a grade inteira não vira fila de POSTs | ✅ |
| Buscador de ações — janela **Ações do app**: que função cada evento chama, em que linha do `handlers.rs` ela está, o que está torto nela, e como criar, batizar, renomear ou virar código solto em função sem perder o corpo; uma busca atravessa tela, botão, evento, função, destino e defeito — e desce ao corpo: `cliente` acha `fonte.texto("cliente")` na linha dita do arquivo, **clicar naquele achado abre o `handlers.rs` na linha**, e a linha diz `lê a fonte «pedido»`, `escreve em «cliente»`, `vai para «Confirmar»`; o `handlers.rs` diz `/// chamado por: Tela · Salvar [onClick]` em cima de cada stub novo | ✅ |
| Paleta espelhando o modelo: as 17 peças que o `ComponentType` entende têm lugar na paleta — entrou a `Switch` (Interruptor) e o `ScrollView` (Caixa de rolagem), cada um nascendo editável — e um teste recusa peça do modelo sem lugar na paleta | ✅ |
| Várias telas dentro de uma tela: a paleta solta **Página de abas** já com duas folhas, o autor clica na tira da prancheta para abrir outra (o clique grava `selected` pelo desfazer), Enter no app vira a aba e dispara `onChange`, e o que está atrás não se pinta, não se clica, não conta no Tab e é lido `Hidden` pelo leitor de tela — o par folha/controle é recusado no histórico, bloqueado na auditoria e resolvido no arrasto da prancheta. No app, **Ctrl+Tab** gira a tira (e com **Shift** devolve, com volta nas beiradas) sem sair do controle e disparando `onChange`; na prancheta, **arrastar a folha da tira** reordena as folhas do arquivo num único passo de desfazer, levando a página aberta junto | ✅ |
| Recursos do celular no APK, pedidos pelo seu código: tirar foto e escolher da galeria (a foto aparece no componente Imagem), localização com a permissão pedida na hora, vibrar, compartilhar e abrir link — o APK só declara a permissão da função que o código chama | ✅ |
| Empacotamento para iPhone, o helper de 32 bits para drivers ODBC de 32 bits, o `DELETE` guiado pelo inspetor, notificações e sensores do aparelho | 🚧 pendente |

Quem não vê a tela precisa ouvi-la, e é o desenho que decide o que se ouve: `aether-core/src/acessibilidade.rs` é o único dono do papel de cada componente, da precedência do nome (o que o autor escreve → a legenda do controle → o rótulo que vem antes na ordem do Tab → a dica → o nome do componente) e das casas do Tab. O runtime traduz isso na árvore AccessKit da janela, o IDE publica a mesma conta na prancheta e o inspetor mostra a frase que o leitor vai dizer antes de o autor gravar. Um `.aether` antigo abre sem o campo e continua falando o que está escrito na tela.

A ordem do Tab (`layout.tab_order`) mora no layout, não no componente, porque é por ali que o desenho chega ao `Widget` do runtime — um campo, uma cópia, e a prancheta, o teclado e o leitor de tela passam pela mesma conta (`ordem_por_tab_order`, em `aether-core/src/acessibilidade.rs`). O número é absoluto entre irmãos e só entre irmãos: quem não escreve nada fica na casa em que foi desenhado, então um `.aether` de antes abre, gera e fala exatamente como antes. O runtime não renumera o percurso — tudo na cena, nos retângulos e no foco é indexado pela ordem de pintura — então `percurso_do_tab` coleta cada componente com a sua rota de casas dentro da caixa e ordena por essa rota, e a árvore AccessKit continua publicando os filhos em ordem de pintura, como o Win32, movendo só a casa anunciada (`position_in_set`). Quando dois levam o mesmo número na mesma caixa a auditoria avisa em vez de adivinhar.
O canvas do IDE mostra o desenho em coordenadas absolutas (snap de 8 px) **até você pedir uma janela**: arraste a alça no canto inferior direito da tela e a prancheta passa a pintar cada componente pelo rect que o layout do app devolve — âncora esticando, flex distribuindo — com `Esc` devolvendo o tamanho gravado no arquivo. A alça só existe onde há conta a fazer (algum nó com `flex` ou âncora), o documento não se mexe e, em prévia, a prancheta não escreve: mover, esticar e soltar peça da paleta ficam bloqueados porque o rect ali é consequência do layout, não intenção do autor. A conta é a mesma do app gerado e da sonda — `resolve_na_janela`, no runtime, é o único dono da regra, e o IDE chega nela por uma closure, então o designer continua sem depender do runtime. O ar de dentro do container também se escreve ali: o campo **Padding** do flex mexe em `layout.padding` lado por lado e é o mesmo valor que o Taffy usa na geração. No toque, o `Interaction` guarda o instante em que o dedo encostou e decide no soltar: menos de meio segundo é `onClick`, meia segunda ou mais é `onLongPress` — nunca os dois — e a sonda envelhece a marca em vez de dormir para testar isso.

O nome de uma função tem um dono só: `aether-codegen/src/acoes.rs`, com `nome_do_evento(node, evento, prefix)` respondendo o que o `ui.rs` vai chamar. Gerador, índice, inspetor e o cabeçalho do stub leem todos dali — antes eram quatro contas separadas, e era assim que um botão renomeado no inspetor soltava em silêncio o corpo que o autor escreveu. O mesmo módulo lê agora **o que o corpo faz**: `funcoes_do_arquivo` devolve a faixa de linhas de cada função e `Prosa` conta as fontes que ela lê, os campos que escreve, para onde vai e quem chama — `busca_no_corpo(fonte, alvo)` é o que faz a busca achar a função pelo texto do arquivo, sem acento e sem lembrar o nome. O parser vê o que o IDE não escreveu: `fn` privado e método de `impl` entram como **ajuda** — são buscáveis e têm quem os chama no arquivo, mas nunca são chamados de órfãos, porque órfã é a acusação de que o desenho prometeu algo. Renomear troca a declaração **e as chamadas** do arquivo, com texto entre aspas e comentário protegidos pela máscara. A janela **Ações do app** cruza o desenho com o `handlers.rs` e mostra as duas metades da mesma verdade: cada ação com o nome, o destino, a tortura (`código solto não roda`, `a função batizada não existe no handlers.rs`, `nome derivado: renomear deixa esta função órfã` — esta só quando há corpo escrito atrás) e o botão que conserta, e cada função do arquivo com a linha, quem a chama e se ainda é stub. Renomear troca a declaração e reponta os vínculos de todas as telas num passo do histórico; batizar um nome derivado congela o corpo antes de a etiqueta mexer. O inspetor recebe do IDE só os nomes das funções do `handlers.rs`, para você escolher na aba **Eventos**, e manda quem quer a verdade completa para o buscador.

A API não tem chave primária nem `UPDATE`: tem um caminho e um verbo, e só o autor sabe qual é. Por isso a origem REST continua sendo `GET` por padrão e a escrita só existe quando o manifesto escreve a operação. A peça tem três donos que não se conhecem: `aether-core/src/escrita.rs` é o único dono da gramática e da conta do caminho (`{campo}` preenchido pela linha, codificado como peça de URL), `aether-data` é o dono do transporte (`prever`/`enviar`, com o acesso lido da origem), e o runtime só empresta a linha nomeada (`no_cursor`), então o app gerado continua sem depender do crate de dados para ler. A ordem é segurança, não escolha: o `%VAR%` do ambiente é expandido **antes** de qualquer célula entrar no endereço — quem digita `%PATH%` numa célula recebe `%25PATH%25` no caminho, não o ambiente de quem clica — e o cabeçalho de acesso só acompanha uma escrita que fique na mesma casa da origem. A prévia mostra o endereço como o autor o escreveu, com `%VAR%` por expandir, porque escrever o token na tela seria escrevê-lo no histórico do IDE.

## Arquitetura

| Crate | Responsabilidade |
|-------|------------------|
| `aether-core` | Documento, propriedades, geometria, âncoras, cascata de estilo (tokens + utilitários), comandos, serialização, fontes de dados, gramática dos conectores, gramática da operação de escrita e auditoria estática do desenho |
| `aether-designer` | Canvas, palette, seleção e preview |
| `aether-inspector` | Editores de propriedade, estilo (classes) e eventos |
| `aether-widgets` | Catálogo, defaults tipados, tema/ícones compartilhados e o vocabulário de UI (`panel.rs`) que toda superfície do IDE usa |
| `aether-ide` | Janela, arquivos, editor de Tema, biblioteca de estilos e o relatório de validação do app — `src/panels/` tem uma superfície por arquivo |
| `aether-data` | Abre os conectores declarados na fonte: CSV, SQLite, ODBC do Windows e REST/JSON virando a mesma `DataSource` do manifesto — e escreve de volta: reconciliação por tabela (`tabela.rs`) no SQLite e pelo catálogo do driver no ODBC, e a linha mandada pela operação declarada no manifesto |
| `aether-codegen` | Geração de `ui.rs`, `main.rs`, `theme.rs`, `data.rs`, `Cargo.toml` e mesclagem de `handlers.rs` — e `acoes.rs`, o dono do nome de cada handler e do índice que cruza desenho com arquivo |
| `aether-runtime` | Execução desktop nativa das telas geradas (Taffy + wgpu + glyphon), a ponte desenho→runtime, a sonda sem janela e o validador de ações |
| `aether-espelho` | O espelho no celular: servidor local, QR code e a tela desenhada no navegador |
| `aether-apk` | Monta, assina e instala o APK do Android, com o ícone do app |

## Qualidade

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Mudanças visuais também precisam ser testadas no binário nativo. Testes automatizados não substituem interação real com a janela.

## Plano

O [plano](plano.md) mostra o que já funciona e o que ainda falta. As regras de trabalho estão em
[AGENTS.md](../AGENTS.md).

Contribuições e ideias são bem-vindas: veja [CONTRIBUTING.md](../CONTRIBUTING.md).
