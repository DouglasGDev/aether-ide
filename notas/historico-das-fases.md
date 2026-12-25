# RPA — IDE Visual Mobile em Rust Puro

**Projeto:** Aether IDE (nome provisório)
**Objetivo:** IDE visual para desenvolvimento mobile nativo, Rust puro, sem WebView.
**Data:** 2026-12-18
**Status:** Documento de design-alvo; não é um inventário de funcionalidades entregues.

> Documento histórico, mantido como registro. O estado atual está em [docs/plano.md](../docs/plano.md).

## Estado da implementação

A etapa desktop está implementada: designer com egui/eframe, codegen do projeto Rust e runtime
native com Taffy + wgpu + glyphon. O estado atual e o que foi entregue em cada fase ficam no
README e no AGENTS.md; este documento é o plano-alvo, não um inventário de funcionalidades.
Mobile (Android e iOS) continua planejado. Os exemplos de APIs abaixo são esboços: não são
contratos compiláveis do workspace. Os prazos originais são estimativas não validadas, não compromissos.

A pesquisa original abaixo precisa ser revalidada em documentação oficial antes de escolher o runtime mobile. Não confundir renderização nativa própria com controles Android/UIKit, nem maturidade de uma biblioteca com maturidade de sua integração mobile.

---

## 1. Análise das Bases Técnicas Disponíveis (Rust, Dez/2026)

### 1.1. Frameworks de UI Completos

| Framework | Maturidade | Mobile Nativo | Renderer | DSL Própria | Designer Visual | Licença |
|-----------|-----------|---------------|----------|-------------|-----------------|---------|
| **Slint** | Alta — produção, usado em embedded e automotive | Android/iOS funcionais (1.15+ com safe-area e teclado virtual) | Skia/GL/Software | `.slint` (markup declarativo) | Sim — Slint Live Designer (experimental) | GPL v3 / comercial |
| **egui** | Alta — muito maduro para desktop/tools | Mobile não validado neste projeto; egui é usado somente na IDE desktop | wgpu (GPU) | Nenhuma (Rust puro, immediate mode) | Não | MIT/Apache-2.0 |
| **Dioxus** | Média-Alta — fullstack, mobile em desenvolvimento ativo | Android/iOS via `dioxus-native` (renderer nativo em beta, 2026) | dioxus-native (GPU, custom) | RSX (macros Rust) | Não | MIT/Apache-2.0 |
| **Vizia** | Média — 0.4 lançado, desktop-focused | **Desktop apenas** (sem target mobile) | Skia | Nenhuma (Rust declarativo puro) | Não | MIT |
| **Makepad** | Framework independente; não é a base do Zed (que usa GPUI) | Android/iOS/Web/Desktop | GPU próprio (SDF shaders) | Rust com macros | Não (mas tem live-reload) | MIT |
| **Iced** | Média-Alta — Elm-inspired | Android experimental (comunidade) | wgpu/native | Nenhuma (Rust) | Não | MIT |
| **Xilem** | Baixa-Média — sucessor espiritual do Druid, ativo | Experimental | GPU próprio | Nenhuma | Não | MIT/Apache-2.0 |
| **GPUI** | Média — extraído do Zed, open-source recente | Desktop apenas por agora | Metal/Vulkan/software | Macros Rust | Não | GPL v3 |
| **Rune** | Baixa — novo (2026), GPU-rendered | Desktop/Web, mobile não documentado | GPU nativo | Nenhuma | Não | — |

### 1.2. Motores de Layout

| Motor | O que faz | Maturidade | Usado por |
|-------|-----------|-----------|-----------|
| **Taffy** | Flexbox + Grid + Block + Float (CSS layout sem DOM) | Alta — produção | Dioxus, Bevy, Lapce, Vizia |
| **Yoga** (via bindings) | Flexbox (Facebook) | Alta — produção (C++) | React Native |
| **Stretch** | Flexbox (Rust, predecessor do Taffy) | Descontinuado → Taffy | — |

### 1.3. Sistemas de Reatividade / Signals

| Crate | Modelo | Maturidade |
|-------|--------|-----------|
| **reactive_graph** (Leptos) | Fine-grained signals + effects | Alta |
| **floem_reactive** (Floem) | Signals próprios | Média |
| **Slint properties** | Two-way binding via `.slint` | Alta |
| **Dioxus signals** | Fine-grained, integrado | Alta |
| **ouroboros / custom** | Self-referential structs | Baixa (precisa construir) |

### 1.4. Renderers de Baixo Nível

| Crate | O que faz |
|-------|-----------|
| **wgpu** | Abstração GPU cross-platform (Vulkan/Metal/DX12/WebGPU) |
| **vello** | Renderer 2D GPU (Rust puro, pela equipe Raph Levien) |
| **cosmic-text** | Renderização de texto com shaping (fontdue + rustybuzz) |
| **fontdue** | Rasterização de fontes pura Rust |
| **resvg** | Renderização SVG pura Rust |
| **tiny-skia** | Rasterização 2D CPU (fallback) |

### 1.5. Windowing e Input

| Crate | O que faz |
|-------|-----------|
| **winit** | Criação de janelas + input (keyboard/mouse/touch) — padrão da indústria |
| **raw-window-handle** | Trait para integrar com qualquer renderer |
| **android-activity** | Integração com Activity lifecycle (Android) |
| **objc2 / UIKit bindings** | Integração com iOS |

### 1.6. Codegen e Serialização

| Crate | O que faz |
|-------|-----------|
| **proc-macro2 / syn / quote** | Geração de código Rust via proc-macros |
| **prettyplease** | Formatação de código Rust gerado |
| **serde / serde_json** | Serialização do modelo de design |
| **ron** | Formato legível para arquivos de design |
| **toml** | Alternativa legível |

---

## 2. Veredito Técnico — O Que Usar

### 2.1. Para a IDE (desktop — onde o desenvolvedor trabalha)

**Recomendação: egui para a IDE desktop.**

Justificativa:
- egui é a melhor opção em Rust para construir ferramentas/IDEs desktop — immediate mode permite canvas de design com drag-and-drop sem fight contra um retained mode.
- A IDE **não precisa rodar em mobile** — ela roda no desktop do desenvolvedor.
- egui tem ecosystem maduro: `egui_dock` (painéis docking), `egui_commonmark` (help), `egui_extras` (tabelas).
- Alternativa: Vizia (mais bonito, retained mode), mas egui é mais prático para um editor.

### 2.2. Para o Runtime Mobile (onde o app gerado roda)

**Recomendação: Arquitetura híbrida — Taffy para layout + wgpu/vello para renderização + winit para windowing.**

Justificativa:
- Slint é a opção mais madura para mobile nativo, mas impõe a DSL `.slint` — o codegen geraria `.slint` + Rust, o que adiciona complexidade e dependência de uma DSL de terceiros.
- Dioxus com `dioxus-native` é promissor mas o renderer nativo ainda está em beta ativo — arriscado como base de codegen.
- Construir sobre **Taffy + wgpu + winit** dá controle total, zero dependência de DSL externa, e cada peça é madura individualmente.
- O custo é construir o renderer de widgets — mas para um conjunto inicial (Button, Text, TextInput, Image, ScrollView, Container) é factível.

### 2.3. Alternativa Pragmática (Menos Trabalho, Mais Dependência)

**Se quiser reduzir escopo inicial: usar Slint como runtime.**

- O codegen gera arquivos `.slint` + código Rust que instancia a UI Slint.
- Vantagem: renderer mobile pronto, widgets nativos, accessibility.
- Desvantagem: dependência da DSL Slint, licença GPL/comercial, menos controle sobre o rendering.

**Minha recomendação para o seu caso:** caminho próprio (Taffy + wgpu). Você quer controle total e "Rust puro" — Slint impõe uma DSL que não é Rust.

---

## 3. Arquitetura de Alto Nível

```
┌─────────────────────────────────────────────────────────┐
│                    AETHER IDE (Desktop)                   │
│                     egui + egui_dock                      │
├──────────┬──────────────┬───────────────┬───────────────┤
│ Toolbox  │  Form Design │   Object      │  Code         │
│ Panel    │  Canvas      │   Inspector   │  Editor       │
│          │  (drag-drop) │   (props)     │  (Rust)       │
├──────────┴──────────────┴───────────────┴───────────────┤
│                    Core Engine                             │
│  ┌──────────┐ ┌──────────┐ ┌───────────┐ ┌───────────┐ │
│  │ Design   │ │ Property │ │  Event    │ │  Code     │ │
│  │ Model    │ │ System   │ │  System   │ │  Generator│ │
│  │ (IR)     │ │          │ │           │ │           │ │
│  └──────────┘ └──────────┘ └───────────┘ └───────────┘ │
├─────────────────────────────────────────────────────────┤
│              Serialization Layer (RON/JSON)               │
│                    .aether files                          │
└─────────────────────────────────────────────────────────┘
         │                                    │
         │  (design file)                     │  (generated code)
         ▼                                    ▼
┌─────────────────────────────────────────────────────────┐
│              AETHER RUNTIME (Mobile/Desktop)              │
│  ┌──────────┐ ┌──────────┐ ┌───────────┐ ┌───────────┐ │
│  │ Layout   │ │ Render   │ │  Event    │ │  Widget   │ │
│  │ Engine   │ │ Engine   │ │  Bus      │ │  Library  │ │
│  │ (Taffy)  │ │ (wgpu/   │ │           │ │           │ │
│  │          │ │  vello)  │ │           │ │           │ │
│  └──────────┘ └──────────┘ └───────────┘ └───────────┘ │
├─────────────────────────────────────────────────────────┤
│           Platform Layer (winit + android/iOS)            │
└─────────────────────────────────────────────────────────┘
```

### 3.1. Módulos e Responsabilidades

#### A) Design Model (IR — Intermediate Representation)

O coração do sistema. Representa a árvore de UI de forma serializável.

```rust
// Crate: aether-core
pub struct DesignDocument {
    pub version: u32,
    pub root: ComponentNode,
    pub styles: StyleLibrary,
    pub event_bindings: Vec<EventBinding>,
    pub resources: ResourceManifest,
}

pub struct ComponentNode {
    pub id: ComponentId,
    pub component_type: ComponentType,  // Button, Text, Container, etc.
    pub properties: PropertyMap,
    pub layout: LayoutConstraints,
    pub children: Vec<ComponentNode>,
    pub style_ref: Option<StyleId>,
    pub events: Vec<EventBinding>,
    pub visibility: Visibility,
}

pub enum ComponentType {
    // Primitivos
    Container,
    Text,
    Button,
    TextInput,
    Image,
    ScrollView,
    ListView,
    Switch,
    Slider,
    ProgressBar,
    // Compostos (definidos pelo usuário ou built-in)
    Custom(String),
}

pub struct PropertyMap {
    entries: HashMap<String, PropertyValue>,
}

pub enum PropertyValue {
    String(String),
    Number(f64),
    Boolean(bool),
    Color(Color),
    Dimension(Dimension),
    Enum(String, String),
    Expression(String),  // Rust expression para bindings
}
```

**O que é maduro:** serde + ron para serialização. Tudo pronto.
**O que precisa construir:** O modelo em si (straightforward, sem mistério).

#### B) Form Designer (Canvas de Design)

Responsável por:
- Renderizar a árvore de componentes no canvas da IDE
- Drag-and-drop (palette → canvas, rearranjar no canvas)
- Seleção, resize, move com handles
- Grid/snap guides
- Preview em diferentes resoluções (phone, tablet)

**Base:** egui com `Painter` custom para renderizar os componentes.
**O que precisa construir:**
- Hit-testing para seleção
- Drag-and-drop system (egui tem suporte básico, precisa customizar)
- Property bindings visuais
- Undo/redo (padrão Command)

#### C) Object Inspector

- Lista propriedades do componente selecionado
- Editores por tipo (text, number, color picker, enum dropdown, expression)
- Two-way binding com o Design Model
- Suporte a expressões Rust como valor de propriedade

**Base:** egui com `Grid` e `CollapsingHeader`.
**O que precisa construir:** Editores customizados por tipo de propriedade.

#### D) Event System

```rust
pub struct EventBinding {
    pub source: ComponentId,
    pub event_name: String,        // "onClick", "onChange", "onSubmit"
    pub handler: EventHandler,
    /// Fase 19: o destino mora no vínculo, não no handler — assim o mesmo clique
    /// roda o Rust do usuário *e* troca de tela.
    pub nav: Option<NavTarget>,
}

/// Para onde a ação vai; `screen` fica vazia quando `mode == Back`.
pub struct NavTarget {
    pub screen: String,
    pub mode: NavMode,             // Replace | Push | Back
}

pub enum EventHandler {
    RustCode(String),              // Código Rust inline
    SetProperty(ComponentId, String, PropertyValue),
    CallFunction(String),          // Chama função definida pelo usuário
}
```

**O que é maduro:** O modelo de eventos é straightforward e, desde a Fase 19, ligado ao
codegen (`.on_click(crate::handlers::x)` e, com `nav`, o callback que chama o handler e faz
`app.goto`/`app.push`/`app.back`) e ao runtime (`App::{goto,push,back}` com a pilha de telas
de `run_project`).
**O que precisa construir:** navegação condicional — abrir a tela só quando o handler do
usuário autorizar.

#### E) Code Generator

Transforma o Design Model em código Rust compilável.

```rust
// Input: DesignDocument
// Output: arquivos .rs

// Para cada tela (DesignDocument):
// 1. Gera struct com campos para cada componente com ID
// 2. Gera função build_ui() que monta a árvore
// 3. Gera stubs de event handlers
// 4. Gera Cargo.toml com dependências do runtime

pub fn generate_screen(doc: &DesignDocument) -> GeneratedCode {
    let struct_def = generate_component_struct(&doc.root);
    let build_fn = generate_build_function(&doc.root);
    let event_handlers = generate_event_stubs(&doc.event_bindings);
    let cargo_toml = generate_cargo_toml(&doc.resources);

    GeneratedCode {
        screen_rs: format!("{struct_def}\n{build_fn}\n{event_handlers}"),
        cargo_toml,
    }
}
```

**O que é maduro:** `proc-macro2` + `quote` + `prettyplease` para gerar código Rust formatado.
**O que precisa construir:** As regras de mapeamento ComponentType → código runtime.

#### F) Runtime Library (aether-runtime)

Crate que o app gerado importa. Fornece:

```rust
// aether-runtime
pub trait Widget: Send + Sync {
    fn layout(&self, constraints: LayoutConstraints, tree: &mut TaffyTree) -> NodeId;
    fn render(&self, ctx: &mut RenderContext, bounds: Rect);
    fn handle_event(&mut self, event: &UiEvent) -> EventResponse;
    fn properties(&self) -> &PropertyMap;
    fn set_property(&mut self, name: &str, value: PropertyValue);
}

pub struct App {
    window: Window,
    renderer: Renderer,
    layout_engine: LayoutEngine,  // Taffy wrapper
    event_bus: EventBus,
    root_widget: Box<dyn Widget>,
}

impl App {
    pub fn run(root: impl Widget + 'static) { ... }
}
```

**O que é maduro:**
- Taffy para layout (produção)
- wgpu para rendering GPU (produção)
- winit para windowing + input (produção)
- cosmic-text para texto (produção)
- android-activity para lifecycle Android (produção)

**O que precisa construir:**
- Widget library (Button, Text, TextInput, etc.) — **este é o trabalho maior**
- Render pipeline (batching, text shaping, image loading)
- Event propagation (bubble/capture como DOM)
- Platform abstraction (touch gestures, keyboard, safe areas)

---

## 4. Separação de Crates

```
aether/
├── crates/
│   ├── aether-core/          # Design Model, Property System, IR
│   ├── aether-designer/      # Form Designer (egui-based)
│   ├── aether-inspector/     # Object Inspector
│   ├── aether-codegen/       # Code Generator
│   ├── aether-runtime/       # Runtime library (importada pelo app gerado)
│   │   ├── src/
│   │   │   ├── layout/       # Taffy wrapper
│   │   │   ├── render/       # wgpu/vello renderer
│   │   │   ├── widgets/      # Widget implementations
│   │   │   ├── events/       # Event bus + propagation
│   │   │   └── platform/     # Android/iOS/Desktop abstraction
│   ├── aether-widgets/       # Widget library (compartilhada designer/runtime)
│   └── aether-ide/           # IDE binary (compõe tudo)
├── templates/
│   └── app-template/         # Template Cargo para apps gerados
└── examples/
```

---

## 5. Plano de Implementação Incremental

### Fase 1 — Design Model + Designer Mínimo (2-3 semanas)

**Objetivo:** Abrir a IDE, ver um canvas, arrastar um botão, mudar uma propriedade.

1. **aether-core:** Implementar `DesignDocument`, `ComponentNode`, `PropertyMap`, serialização RON.
2. **aether-designer:** Canvas egui com renderização de componentes (retângulos coloridos + texto).
3. **Drag-and-drop básico:** Palette → Canvas (criar componente), seleção com clique.
4. **aether-inspector:** Lista de propriedades do componente selecionado, edição de texto/número/bool.
5. **Undo/redo:** Command pattern básico.

**Entregável:** IDE desktop que permite montar uma tela simples, salvar como `.aether`.

**Nível de risco:** Baixo. Tudo usa crates maduros (egui, serde, ron).

### Fase 2 — Codegen Básico (1-2 semanas)

**Objetivo:** Gerar código Rust a partir do design que compila e mostra a tela.

1. **aether-codegen:** Mapear `ComponentType` → chamadas ao runtime.
2. Gerar `struct ScreenName { ... }` com campos para componentes nomeados.
3. Gerar `fn build() -> impl Widget` que monta a árvore.
4. Gerar `Cargo.toml` com dependência ao `aether-runtime`.
5. Template de app mínimo que carrega a tela gerada.

**Entregável:** `cargo build` no projeto gerado compila e mostra a tela no desktop.

**Nível de risco:** Baixo. Geração de código é problema resolvido (quote + prettyplease).

### Fase 3 — Runtime Desktop (2-3 semanas)

**Objetivo:** O app gerado renderiza com widgets reais (não retângulos de debug).

1. **aether-runtime/layout:** Wrapper Taffy — converter `LayoutConstraints` em nodes Taffy, rodar layout.
2. **aether-runtime/render:** Renderer wgpu — draw calls para retângulos, texto (cosmic-text), bordas.
3. **aether-runtime/widgets:** Implementar `Container`, `Text`, `Button` (visual + hit-test).
4. **aether-runtime/events:** Click propagation, hover, focus.
5. **TextInput:** Input de texto com cursor, seleção, keyboard input.

**Entregável:** App gerado mostra tela funcional no desktop com interação básica.

**Nível de risco:** Médio. wgpu + cosmic-text são maduros, mas integrar os dois e fazer batching eficiente dá trabalho.

### Fase 4 — Mobile (Android) (3-4 semanas)

**Objetivo:** O mesmo app gerado roda em Android.

1. **aether-runtime/platform/android:** Integração `android-activity` + `winit` Android backend.
2. Touch input → event system (tap, swipe, long-press).
3. Keyboard virtual (IME integration via winit/Android).
4. Safe area / status bar / navigation bar insets.
5. Build pipeline: `cargo apk` ou `cargo-ndk` + Gradle wrapper.
6. Testar no emulador e dispositivo físico.

**Entregável:** APK instalável que renderiza a tela gerada pelo designer.

**Nível de risco:** Médio-Alto. O toolchain Android em Rust funciona mas tem arestas (NDK version, Gradle config, signing).

### Fase 5 — Mobile (iOS) (2-3 semanas após Android)

**Objetivo:** Mesmo app roda em iOS.

1. **aether-runtime/platform/ios:** Integração via `winit` iOS backend + UIKit lifecycle.
2. Touch gestures (iOS-specific: swipe back, pull-to-refresh).
3. Safe area (notch, home indicator).
4. Build pipeline: Xcode project template + `cargo build --target aarch64-apple-ios`.

**Entregável:** IPA instalável no simulador e dispositivo.

**Nível de risco:** Médio. Requer macOS para build. winit iOS funciona mas é menos testado que Android.

### Fase 6 — Widgets Avançados + Polish (contínuo)

- ListView com virtualização (lazy rendering)
- ScrollView com momentum/inertia
- Image loading (async, cache, resize)
- Switch, Slider, ProgressBar, CheckBox
- Navigation (stack, tabs, drawer)
- Animações (property animation com easing)
- Themes / Design tokens
- Accessibility (TalkBack/VoiceOver via platform APIs)

### Fase 20 — Fontes de dados e conectores (estilo Delphi `TDataSource`)

**Objetivo:** uma tela declara de onde vêm seus dados e o componente sabe em qual campo ele escreve.

1. **aether-core/`data.rs`:** `DataSource { nome, kind, columns, ligacao }` com `Column { nome, tipo }`
   (Texto | Inteiro | Decimal | Data | Booleano). O documento guarda só o **esquema + a descrição da
   conexão**, nunca senha; segredo fica em variável de ambiente referenciada por nome.
2. **aether-data (novo crate, embaixo do runtime):** `Dataset` tipado com cursor vivo
   (`first/prev/next/last`, `edit/post/apply`), filtro e ordenação, e notificação que pede repaint —
   o mesmo papel do `TDataSource` no Delphi.
3. **Conectores por feature:** `sqlite` (`rusqlite`, bundled — zero servidor, casa com app desktop),
   `csv`/`json` (arquivo local, `serde`), `http` (REST, `reqwest` + `tokio` atrás de feature para o
   runtime nativo continuar leve). A origem "tabela do manifesto" permite dados fixos no próprio design.
4. **Ligação componente↔campo:** propriedade `dataField` nos componentes de dados (Text, TextInput,
   CheckBox, ComboBox, ListView); o inspetor mostra a aba **Dados** com as colunas da fonte escolhida.
5. **Codegen:** `src/data.rs` gerado com a declaração das fontes e um `connect()`; `ui.rs` ganha
   `.bind("pedido.cliente")`. O contrato de `handlers.rs` segue intacto — o Rust do usuário chama
   `crate::data::pedidos().edit()` e decide quando postar.
6. **IDE:** painel **Dados** (esquema, primeiras linhas, "usar em…" liga a seleção ao campo) e o
   manifesto `.aetherproj` grava as fontes junto com a lista de telas.

**Entregável:** app multi-tela gerado com linhas de uma fonte real, cursor navegável por botão
declarado no design e edição gravada ao clicar em Salvar. Conectores externos (SQLite/REST) ficam na
Fase 22 — antes deles vem a Fase 21, que prova que o desenho roda; a Fase 20 entrega a base que eles
alimentam — o mesmo `Dataset` com cursor vivo.

**O que a Fase 20 entregou:**

1. `aether-core/data.rs`: `FieldType` (Texto | Inteiro | Decimal | Data | Logico), `DataValue` com
   `Vazio` como NULL, `DataField`, `DataSource { nome, campos, linhas, origem }` e `DataBind
   { fonte, campo }`. As linhas moram no manifesto `.aetherproj` — CSV é a porta de entrada, com
   `from_csv`/`para_csv` em parser puro (nenhuma dependência nova) e cabeçalho torto sanitizado em
   identificador válido.
2. `CursorOp` (Primeiro | Anterior | Próximo | Último | Acrescentar | Postar | Reverter) e
   `CursorAction { fonte, op }` dentro do `EventBinding`: o botão do `DBNavigator` virou uma
   declaração no evento, sem linha nenhuma de handler. Campo `cursor:` é opcional, então vínculo
   velho de `.aether` continua lendo.
3. `aether-runtime`: `Dataset` com cursor + `edit/post/apply` e `App::aplicar_ligacoes()` — cada
   `Widget::bind` puxa o valor do registro atual e escreve de volta; mudar o cursor pede repaint.
4. Codegen: `src/data.rs` com `pub fn fontes() -> Vec<(&'static str, Dataset)>`, `run_project_data`
   tomando as fontes, `.bind(...)` nos componentes ligados e, no evento, primeiro a função Rust,
   depois o movimento de cursor, depois a navegação. Projeto sem fonte gera **byte idêntico** ao
   antes (teste dedicado).
5. Inspetor: seção **Dados** na aba Propriedades (fonte + coluna, só para os componentes que aceitam
   ligação) e botão de cursor no menu de contexto de cada evento da aba Eventos.
6. IDE: menu **Projeto → Fontes de dados…** abre o painel com lista de fontes, esquema, registros
   editáveis, importar/exportar CSV, contagem de ligações por coluna, lista de ligações quebradas e
   desfazer de um nível que também religa as telas. Renomear ou apagar uma fonte propaga para todas
   as telas do projeto em vez de deixar vínculo pendurado.
7. `examples/loja`: duas fontes (`pedido`, `cardapio`) com CSVs em `examples/loja/dados/`, campos
   ligados, `Confirmar` postando o registro e botões `<<`/`>>`/`Próximo item` movendo o cursor — o
   `rodar.bat test` gera o app e compila o resultado, então o exemplo publicado é teste, não vitrine.

**Nível de risco:** Médio. O cursor e a repaint são nossos; os conectores são crates maduras. REST
em runtime nativo é o item com mais arestas (bloqueio de thread) e pode entrar depois do SQLite.

---

### Fase 21 — Validação do app: clicar cada ação sem abrir janela

**Objetivo:** o desenho é uma promessa — cada ação diz a tela que abre, o registro que mexe e a letra
que sobra legível. Validar é conferir a promessa rodando o app, não lendo o texto dele.

1. **`aether-core/auditoria.rs` (1.036 linhas):** leitura estática do documento e do projeto.
   `Relatorio { acoes, achados }` com `Achado { gravidade, codigo, tela, componente, descricao }` e
   `Gravidade::{Bloqueiro, Aviso}` — `pode_gerar()` é o portão. Dezenove códigos, entre eles
   `tela-fora-do-projeto`, `tela-inalcancavel`, `tela-sem-documento`, `voltar-sem-historico`,
   `evento-nao-suportado`, `componente-nao-reage`, `fonte-inexistente`, `ligacao-no-componente-errado`,
   `contraste-baixo` e `letra-invisivel`. A conta de contraste mora aqui (`minimo_legivel`: 3:1 para
   24px ou mais, 4,5:1 abaixo) e o resto do workspace consulta — não há segunda régua.
2. **`aether-runtime/design.rs` (476 linhas):** a ponte desenho→runtime. `widget_do_componente` refaz a
   árvore exatamente como o codegen monta (mesma ordem de precedência de propriedades, mesmos
   `RUNTIME_EVENTS`, mesmo `Auto` de 120×40), `router_dos_desenhos` registra uma tela por documento e
   `acoes_do_no` devolve o que cada componente declarou. Um `.aether` vira app sem gerar código.
3. **`aether-runtime/probe.rs` (837 linhas):** a sonda. Roda o mesmo `interact.rs` e o mesmo
   `action::atender_evento` do backend wgpu — hit-test, foco de Tab, hover, pressed — em memória, sem
   janela, sem GPU e sem tocar no mouse do usuário. `tela_atual`, `registro(fonte)`, `contraste`,
   `tamanho_da_letra`, `desabilitado`.
4. **`aether-runtime/validar.rs` (703 linhas):** o que só a execução mostra. Clica cada ação declarada
   e aponta `acao-nao-leva-a-tela`, `acao-nao-volta`, `acao-nao-move-a-fonte` (com a conta do cursor
   conferida registro por registro) e `acao-nao-rodou` — o botão desabilitado que finge responder.
   Depois mede a letra nos estados que a estática não alcança (`na tela`, `com o mouse em cima`,
   `pressionado`, `desabilitado`) e emite `letra-ilegivel-no-estado` sem repetir o achado que o
   auditor já contou.
5. **Dois defeitos reais que a validação achou:** o `interact::fire` só despachava quem tinha handler
   compilado (ação declarada ficava muda) e `hit_test`/Tab entregavam o clique a componente com
   `enabled = false`. Agora `pode_interagir` manda nos dois caminhos — o comportamento do controle
   desabilitado no Delphi.
6. **Superfícies:** `aether-valida <arquivo.aetherproj|arquivo.aether> [...]` (binário no runtime),
   `aether-ide --validar <arquivo>` e, no IDE, **Executar › Validar o app (F6)** e
   **Projeto › Validação do app…**. A janela lista bloqueios e avisos com botão *ir*, que troca de tela
   e seleciona o componente apontado, mais o inventário do que cada ação faz. Os três passam por
   `validar::conferir_todos`, então o portão de CI e o botão nunca dividem caminho.
7. **`rodar.bat`:** modo novo `validar` e uma passada a mais no `test` — cada `examples\*.aether` e
   cada `examples\*\*.aetherproj` é clicado pela sonda; bloqueio fecha o portão. `examples/loja` foi
   corrigido pelo relatório: `Sobre · Sair` pedia `voltar` para uma tela que ninguém empilhou, agora
   troca para `Cardapio`, que é o que o rótulo dele promete.

**Entregável:** gerar e navegar só acontece com o app conferido — o mesmo relatório aparece no
terminal, no portão e na janela do IDE. Suites: core 119, runtime 70, codegen 21, IDE 48, designer 9,
inspector 3, widgets 6. Conectores SQLite/REST passam a ser a Fase 22.

**Nível de risco:** Baixo. Nada de SO: a sonda é código do próprio runtime rodando em memória. O risco
é o falso positivo — por isso cada achado tem código estável, gravidade, e teste próprio que morre
quando a regra é removida.

---

### Fase 22 — Conectores externos: a origem vira código que roda

**Objetivo:** `origem` era uma nota — escrever `dados/pedidos.csv` no manifesto não abria nada. Na Fase 22
a mesma string é um plano de leitura que o IDE executa em "buscar linhas" e o app gerado executa ao abrir,
com o SQLite e o REST do author de RPA móvel funcionando no desktop sem uma linha de Rust escrita.

1. **`aether-core/connector.rs` (560 linhas):** `Conector::{Csv, Sqlite, Http}` e a gramática de três
   fontes — `csv:<caminho>`, `sqlite:<arquivo>#<tabela|SELECT>`, `http(s)://…[#caminho.pontado]`.
   `Conector::analisar` devolve `Ok(None)` para nota de exibição (o texto que projetos antigos gravaram
   continua inofensivo) e **erro** para prefixo de conector torto — silêncio aqui faria o autor jurar que
   o conector está ligado. `escrever()` é a forma canônica que o campo mostra, `arquivo()` alimenta o
   aviso de arquivo sumido, `para_o_app()` reescreve o caminho para a pasta do app gerado.
   `DataSource::{conector, com_conector, origem_e_nota}` são a porta de entrada para todo o resto.
2. **Leitura, nunca escrita:** o SQLite aceita nome de tabela ou um único `SELECT` e recusa os doze verbos
   de escrita, o `;` escondido depois da consulta, o arquivo que não parece banco e a URL no lugar do
   arquivo. Na URL `@` é recusado com a frase que aponta para a variável de ambiente — segredo não mora
   no manifesto. `%VAR%`/`${VAR}` são expandidos na abertura e variável ausente é erro, não caminho vazio.
3. **`crates/aether-data` (749 linhas):** `fonte(nome, origem, base)` devolve um `DataSource` pronto —
   o mesmo tipo que o painel Dados e o codegen já conhecem. `rusqlite` (bundled) abre com
   `READ_ONLY + URI` e um probe em `sqlite_master` separa "isto não é um banco" de "a consulta está
   errada"; `ureq` com 5 s de conexão, 20 s de leitura e três redirecionamentos. JSON aceito: array de
   objetos (duas passadas, porque a linha de baixo pode ter campo que a de cima não tem),
   `{columns, rows}` / `{colunas, linhas}` e o caminho pontado depois de `#`. Tetos de 5.000 linhas e
   8 MiB para nenhuma busca congelar o IDE. Caminho relativo é procurado na pasta do projeto, no CWD e
   na pasta do executável, e o erro diz os três.
4. **Direção de dependência escolhida de propósito:** `aether-data` depende só de `aether-core`, e
   **`aether-runtime` não depende dele** — o C do libsqlite3 não entra no crate de GPU. O recuo para as
   linhas do manifesto mora no código gerado (`fn aberta(origem, reserva)`), então projeto sem conector
   gera saída byte por byte idêntica à de antes e não compila SQLite nem abre HTTPS.
5. **Codegen:** `aether-data` entra no `Cargo.toml` do app só quando há conector; `src/data.rs` ganha o
   helper `aberta`, que busca a origem, cai no manifesto com uma linha no stderr dizendo por quê, e
   recebe o caminho já rebasado (`csv:../dados/pedidos.csv`) porque roda com a pasta do app como
   referência. Conector inválido interrompe a geração com o mesmo texto do relatório.
6. **IDE:** o painel **Fontes de dados** tem o bloco **CONECTOR EXTERNO** — campo de origem, *ligar*
   (confere e grava a forma canônica) e *buscar linhas* (traz esquema e tipos do mundo real para o
   desenho, com o gesto anterior no desfazer). O feedback do core aparece na mesma cor do resto do painel,
   e a origem ligada mostra `SQLite · sqlite:dados/loja.db#fornecedores` ou, se o arquivo não está no
   disco, o caminho em âmbar antes de o autor clicar em qualquer coisa.
7. **Validação:** `conector-com-erro` (Bloqueiro) entrou em `auditar_projeto`, então `aether-valida`,
   `--validar`, **Executar › Validar o app (F6)** e o portão do `rodar.bat test` recusam a mesma string
   que o codegen recusaria — uma regra, quatro superfícies.
8. **`examples/loja`:** terceira fonte `fornecedores` com `sqlite:dados/loja.db#fornecedores`, banco de
   8 KiB versionado, quatro colunas e três linhas; o `ativo` é `TEXT` com `'true'`/`'false'` e chega como
   `Logico` no desenho — é a inferência trabalhando, não um castelo de tipos. Os CSVs foram canonizados
   para `csv:`. O app gerado foi compilado e aberto: com os arquivos no lugar o stderr ficou mudo (as três
   fontes vieram de fora); com `dados/loja.db` escondido, o app abriu do mesmo jeito dizendo
   `conector fornecedores: não encontrei "../dados/loja.db" — procurei em … — usando as linhas do manifesto`.

**Entregável:** a fonte do designer não é mais só um borrão no manifesto — CSV, SQLite e REST alimentam a
mesma `DataSource`, o app gerado abre a origem sozinho e continua abrindo quando ela falta. Suites:
core 129, data 13, codegen 25, IDE 53, runtime 70, designer 9, inspector 3, widgets 6.

**Nível de risco:** Médio. As deps são maduras (`rusqlite` bundled, `ureq`), o risco está no falso
otimismo do caminho relativo — por isso o rebase do app é uma função do core com teste, o erro lista onde
procurou, e o exemplo publicado é aberto de verdade no portão em vez de só gerado.

**Fica para a Fase 23:** cabeçalhos de autenticação no REST (hoje o token passa por `%VAR%` na query
string), paginação, recarregar sozinho com TTL, e o `ListView`/`ComboBox` mostrando a linha do conector
em vez das do manifesto.

### Fase 23 — REST autenticado, páginas e o `ListView` lendo a fonte

**Objetivo:** na Fase 22 o REST buscava uma URL pública e a lista do app mostrava as linhas salvas no
projeto. Token na query string não é autenticação e coluna de fonte não é lista de desenho: a Fase 23
fecha os dois buracos — o cabeçalho sai do ambiente e nunca entra no arquivo, a origem anda sozinha até a
API dizer chegado, e o `ListView` ligado passa a ser o registro da fonte, clicável como um DBGrid.

1. **Cabeçalho na origem:** `Conector::Http` ganhou `cabecalhos: Vec<Cabecalho>` e a origem aceita um bloco
   final — `https://api/x?page=*P*{Authorization: Bearer %TOKEN%; Accept: application/json}` — lido por
   `separa_cabecalhes` depois do `#caminho`, com teto de `LIMITE_CABECALHOS = 16`. O parser não pode
   confundir chave de variável com chave de bloco, então `sem_variaveis()` mascara cada `${…}` pelo próprio
   comprimento: a indexação sobrevive, o conteúdo não. Origem terminando em `${TOKEN}` voltou a ser nota
   legítima em vez de "AETHER_TESTE_TOKEN não é um cabeçalho".
2. **O que um valor de cabeçalho não pode ter:** CR/LF (injeta cabeçalho novo na requisição), `;` (fecha o
   bloco no meio) e `{}` que não sejam `${}`. Na URL, chave sem par de variável é erro de sintaxe — o bloco
   tem um lugar só, no fim.
3. **Marcadores de página:** `*P*` é o número da página, desde 1; `*N*` é o deslocamento, somando as linhas
   já vindas. Os dois moram na URL **ou** dentro do valor de um cabeçalho (API que pagina por header existe),
   são mutuamente exclusivos e aparecem uma vez só — conferidos por `confere_marcas`. `*` solto continua
   legal no cabeçalho, porque `Accept: */*` é o jeito normal de aceitar JSON hoje em dia.
4. **O segredo não toca o disco:** `analisar`, `escrever`, o `.aetherproj` e o código gerado guardam o
   marcador. A expansão `%VAR%`/`${VAR}` acontece em `Conector::expandido()`, na hora de abrir,
   e o valor expandido é revalidado — `@` na URL e quebra de linha no cabeçalho continuam barrados mesmo
   vindos do ambiente. O teste do IDE grava a origem autenticada e exige que nem o `dados.origem` nem o
   âmbar do painel contenham o token, só o `%TOKEN%`.
5. **Variável ausente deixou de ser bloqueio:** `auditar_projeto` emite `conector-sem-variavel` como Aviso,
   porque a fonte com o marcador torto é erro de desenho e a variável do dia de execução não é — o app abre
   com as linhas do projeto e `pode_gerar()` continua verdadeiro.
6. **`crates/aether-data`:** `http()` monta o `Agent` com os cabeçalhos e anda as páginas, com tetos de
   `LIMITE_PAGINAS = 50` (mais os 5.000 linhas e 8 MiB de sempre); `pagina()` manda cada cabeçalho com
   `Request::set`; a coluna que só aparece na página dois entra na união; a página que devolve o mesmo
   conteúdo de antes encerra a busca em vez de virar laço infinito; e a primeira página vazia responde com o
   texto que diz o que conferir (`item`, `caminho`, `filtro`), não com uma lista muda.
7. **`ListView` lendo a fonte:** `aceita_ligacao` abriu o `ListView` — ali o campo não é uma célula, é a
   coluna inteira. `app.rs` ganhou `LINHA_DA_LISTA = 22.0` (a mesma altura do preview do IDE),
   `ligacao_da_lista`, `linhas_da_lista` e `escolher_linha`; a pintura em `scene.rs` desenha um registro por
   linha, marca `dataset.cursor()` em vez de um índice paralelo e corta as linhas pela caixa —
   `RectF::intersection` (novo em `layout.rs`) e `area_das_linhas`, a mesma conta que a roda usa, então não
   existe buraco entre rolar até o fim e pintar além dele. O clique na linha move o cursor da fonte e dispara
   `onChange` **só quando o registro mudou**; a roda anda dentro da caixa até `linhas*22 − altura`. Sem fonte
   aberta, a lista é a dos `items` escritos no desenho — o recuo de sempre.
8. **Prancheta com linha de verdade:** quando o autor liga um `ListView` a uma coluna e ainda não escreveu
   itens, o inspetor põe no documento até `LINHAS_DA_PRANCHETA = 40` linhas da fonte. Item escrito à mão não
   é apagado. É preview: o app continua lendo a fonte inteira ao abrir.
9. **Sonda e exemplo:** `probe.linhas("Pedidos")` devolve o que foi para a cena e
   `probe.clicar_linha("Pedidos", 1)` faz o clique da linha, com a rolagem no caminho. `examples/loja`
   ganhou o `Pedidos` ligado a `pedido.cliente` com um handler escrito à mão — `2 de 3 · Bruno` na barra da
   tela — e o teste do exemplo passou de três para quatro ligações, que é o jeito do repositório avisar que o
   exemplo publicado mudou.

**Entregável:** o conector REST entra em API privada sem escrever senha em arquivo e sem copiar página na
mão, e a lista do app é a fonte — clicar a linha troca o registro de toda a tela. Suites verdes:
core 133, data 20, codegen 25, IDE 54, runtime 78, designer 9, inspector 4, widgets 6.

**Nível de risco:** Médio. A sintaxe é nova, mas o parser é puro e testado, o cabeçalho só existe em `Http`,
e o segredo tem três portas de saída vigiadas (análise, gravação, auditoria). O risco vivo é o de sempre em
paginação: uma API que nunca devolve vazio — por isso o teto de páginas existe e é testado, junto com o caso
da página repetida.

**Fica para a Fase 27:** TTL e recarregar sozinho, escrita de volta no conector, lista virtualizada para
dezenas de milhares de linhas e a validação na janela nativa. O `ComboBox` lendo a fonte saiu na Fase 25 e o
painel **Fontes de dados** foi redesenhado na Fase 26.

---

### Fase 24 — A interface que para de repetir informação

O pedido do autor: "tá muito poluído, separa bonitinho em componentes, acha uma padronização". A resposta não
foi gosto, foi regra: **uma peça diz cada coisa, e a explicação só aparece quando pedem.** Ela mora em
[`docs/design-system.md`](../docs/design-system.md), com a tabela do que não se desenha mais.

1. **`crates/aether-widgets/src/panel.rs`** é o vocabulário: `panel_header`, `chip`, `info`, `section`,
   `group`, `card`, `row`, `key_value`, `empty_state`, `tool_group`, `footer`, `plural`, `compacta` e os quatro
   `Tone`. Peça nova nasce ali, com teste de madeira junto — as medidas que a convenção promete são
   afirmadas em `egui::Context` headless (selo de 14 px, seção de uma linha, campo que não estoura a linha,
   pílula legível sobre o próprio fundo a 4,5:1), não em captura de tela.
2. **`crates/aether-ide/src/panels/`** é uma superfície por arquivo (chrome, code, data, dialogs, navigation,
   screens, structure, styles, theme, validation), cada um um `impl AetherIde` que só cuida da própria janela.
   O `update()` do `main.rs` virou tabela do que desenhar, em ordem: menu → barra → estado → colunas →
   prancheta → janelas. `main.rs` caiu de 4.642 para 3.599 linhas.
3. **O que saiu da tela:** títulos inventados, contagem em texto corrido, legenda permanente embaixo de
   controle, separador fingindo grupo, `ui.horizontal` com dois `label` de formulário, frase de "nada aqui"
   embaixo do conteúdo, comando da barra repetido no rodapé, altura fixa de painel e cor escrita na hora. A
   paleta ficou duplicada uma vez (`ui::section` era meia cópia de `panel::section`) e foi apagada.
4. **Inspetor e paleta** passaram a falar o vocabulário: o `ObjectInspector` trocou os `label` fortes por
   `section`/`row`/`key_value`/`chip`, e a paleta do designer agrupa por família, recolhe por busca e explica
   no selo em vez de explicar no rodapé.

**Entregável:** o autor acha o controle num relance e lê a explicação depois que pedir. Suites verdes:
core 133, data 20, codegen 25, IDE 54, runtime 78, designer 9, inspector 4, widgets 6.

**Nível de risco:** Baixo — refatoração de desenho sem mudança de comportamento, medida pelos 338 testes que
já existiam e pelos quatro gates.

---

### Fase 25 — O `ComboBox` lendo a fonte (o `DBLookupComboBox` do Delphi)

A caixa de pesquisa do Delphi não guarda a lista dela: ela mostra a coluna de uma fonte e o valor escolhido é
o registro marcado. Era o item adiado da Fase 23, e é o que faltava para o `examples/loja` ter duas fontes
vivas na mesma tela.

1. **`aceita_ligacao` abriu o `ComboBox`** (`aether-core/src/data.rs`). O comentário da função agora diz o que
   vale para os dois: em lista e caixa, o campo não é uma célula — é a coluna inteira, e a linha marcada é o
   cursor da fonte. O inspetor mostrou a seção **DADOS** na caixa sem mais nada, porque ele só pergunta a essa
   função. O auditoria acompanhou: `ligacao-no-componente-errado` deixou de chamar a caixa de muda
   (`ligacao_na_caixa_de_pesquisa_nao_bloqueia`).
2. **Os dois resolvedores viraram um só par** (`aether-runtime/src/app.rs`): `linhas_da_lista` →
   `opcoes_da_caixa` e `escolher_linha` → `escolher_opcao`. Linha ligada = `dataset.textos(&campo)`; linha
   solta = os `items` escritos no desenho. Escolher move o cursor e devolve se o registro mudou — o que segura
   o `onChange` repetido em clique no mesmo registro.
3. **A escolha é o cursor, em qualquer caminho.** `Ligacao` ganhou `cursor`, e `aplicar_ligacoes` trata
   `ComboBox | ListView`: quando o cursor anda por um botão `>>`, por outro componente ou por um handler, a
   caixa passa a mostrar o registro novo sem ninguém sincronizar. `state.selected` deixou de ser fonte de
   verdade para componente ligado.
4. **A suspensa lê o que a fonte tem** (`interact.rs`, `scene.rs`): o retângulo do popup, as linhas pintadas e
   a legenda da caixa fechada saem de `opcoes_da_caixa`, não de `widget.props.items`. O clique na linha da
   suspensa segue o mesmo caminho do clique na grade — `escolher_opcao` + `onChange` só quando o registro
   trocou — e o índice fora da lista não estoura mais (`opcoes` vazia não faz `len() - 1`).
5. **Prancheta:** `aplicar_previa_lista` virou `aplicar_previa_caixa` e vale para os dois tipos, então a caixa
   já nasce mostrando `Acme / Beta / Gama` em vez de um retângulo vazio. Item escrito à mão continua intocado.
6. **Código gerado:** nenhuma linha nova — `write_widget` já emitia `.bind(fonte, campo)` para quem tem
   ligação, e `combo_box` já existia no mapa de tipos. O teste do codegen agora exige `.bind("pedido",
   "cliente")` **duas vezes** na tela gerada, uma por componente ligado.
7. **A sonda e a validação:** `probe.escolher_caixa("Fornecedor", 2)` faz o gesto inteiro (abrir, clicar a
   linha) e `probe.agir` ensinou a validação a bater numa caixa como o autor bate — **um clique só abre a
   suspensa**, e foi exatamente isso que `acao-nao-rodou` apontou no exemplo antes do conserto. O `--validar`
   do `loja.aetherproj` sai limpo com a ação da caixa no inventário.
8. **O exemplo:** a tela `Pedido` ganhou `Fornecedor` (ComboBox ligado a `fornecedores.nome`), o rótulo
   `Prazo:` e `Prazo` (Text ligado a `fornecedores.prazo`). Escolher o fornecedor move o cursor da fonte
   vinda do SQLite e o prazo troca na mesma tela, enquanto os botões `<<`/`>>` seguem mexendo o cursor de
   `pedido` — duas fontes vivas, nenhum handler de sincronização. O teste do exemplo passou de quatro para
   seis ligações.

**Entregável:** a caixa de seleção do app é a coluna da fonte, e escolher nela é escolher registro — o efeito
`DBLookupComboBox` que a Fase 23 já tinha para a grade. Suites verdes: core 134, data 20, codegen 25,
IDE 56, runtime 81, designer 10, inspector 4, widgets 6.

**Nível de risco:** Baixo-Médio. O mecanismo já estava provado na lista; o novo é o caminho da suspensa e o
`aplicar_ligacoes` escrevendo seleção. O risco vivo é a divergência entre `state.selected` e o cursor quando a
fonte fecha no meio do uso — por isso a caixa desenhe e escolha pelo mesmo resolvedor, e o recuo sem fonte
aberta continua sendo os `items` do desenho.

### Fase 26 — Painel Fontes de dados: lista + inspetor que se lêem

O pedido foi «fonte de dados tem que rever, tá estranho»: o painel era uma pilha de grupos onde tudo estava
sempre aberto — o campo de nome da fonte nova, o de renomear, o de coluna nova, a origem solta e uma grade
cujas colunas tinham a largura do próprio texto. Ao medir a janela no headless apareceram dois defeitos que o
olho acusava como «estranho» sem nomear: a janela crescia sozinha a cada quadro e havia espaço reservado vazio.

1. **A superfície virou master/detail** (`show_data_window`, `panels/data.rs`): 216 px de lista à esquerda, vão
   com régua, e o inspetor da fonte escolhida ocupando o resto. Cada fonte se lê na própria linha
   (`panel::item`): nome à esquerda e o estado real na ponta — `sem coluna`, `sem registro`, `sem ligação` ou
   `3 ligações`. O cabeçalho leva as pílulas: *N fontes*, *N ligações*, *X quebradas* (`Tone::Bad`) e
   *não salvo* (`Tone::Warn`). Nada de frase corrida contando o que a pílula conta.
2. **Um gesto de escolha só** (`escolher_fonte`, `panels/data.rs:49`): bater na linha põe `data_selected` e leva
   junto o buffer de renomear, o campo de origem (`data_origem` + `data_origem_de`), a resposta da busca
   (`data_feed`) e fecha os editores abertos (`fechar_edicoes_de_fonte`). Antes cada campo vivia solto e a
   troca deixava o editor da fonte anterior em cima da nova — ligar um conector escrevia na fonte errada.
   Bater de novo na mesma fonte não descarta o que o autor está digitando.
3. **Editor abre quando o autor pede**: `data_creating`, `data_renaming`, `data_adding_col`, `data_col_sel`.
   **+ fonte** abre o campo de nome com Enter/Esc; o botão **renomear** do cabeçalho do inspetor faz o mesmo
   para a fonte escolhida; **colunas** mostra `+ coluna` e um **remover** que só habilita com coluna marcada.
   `open_project_file` chama `fechar_edicoes_de_fonte` e limpa origem e resposta — projeto novo não herda a
   edição do projeto que já era.
4. **A grade no prumo** (`panel::cell` / `panel::cell_editor`, `LINE_H = 22`): cabeçalho com o nome de cada
   coluna, `#` na primeira célula, uma linha por registro na altura combinada e a largura dividida entre as
   colunas em vez de pedida ao texto — antes uma coluna comprida empurrava as vizinhas para fora da janela.
   Clicar a linha abre a linha digitável exatamente na coluna das outras; **gravar** aplica o texto pelo tipo
   de cada campo (`aplicar_linha`), com o registro de volta no desfazer.
5. **A gramática do conector não mora mais em legenda permanente**: a sintaxe
   (`csv:… · sqlite:arquivo.db#tabela · https://api/x#data.itens`, `?page=*P*`, `{Authorization: Bearer %TOKEN%}`)
   está no selo de hover da seção **origem**, e os invariantes da Fase 23 seguem — o token se escreve `%VAR%`
   e o IDE expande só na hora de abrir. **ligar** / **buscar linhas** valem para a fonte escolhida; o chip
   **origem não abre** explica o motivo no hover em vez de pintar a frase na janela.
6. **Peças novas no vocabulário** (`aether-widgets/src/panel.rs`): `LINE_H`, `line_row`, `item` (com
   `pinta_cortado`, o corte em `…` no que coube), `cell`, `cell_editor` e o par `rail` / `rail_line` — cada uma
   com teste de madeira no próprio crate (15 testes).
7. **O crescimento infinito da janela** tinha causa no egui: `widgets/separator.rs:96-111` aloca
   `at_least(vec2(spacing, available_space.y))` para um separador vertical, então `ui.separator()` dentro de
   `ui.horizontal_top` numa `Window` pede sempre um pouco mais que o quadro anterior — a prova medida são
   **90 px por quadro** no painel com os editores abertos, até a janela sair da tela. `panel::rail` reserva o
   vão com 1 px de altura e devolve o centro x; `panel::rail_line` pinta a régua depois que a linha horizontal
   fechou, quando a altura dela é conhecida. O outro defeito era `ScrollArea::auto_shrink([false, false])`, que
   reservava os 300/220 px mesmo com a lista no começo — `[false, true]` encolhe para o conteúdo e mantém o teto.
8. **As porteiras novas:** `o_painel_nao_cresce_nem_vaza_da_janela` roda seis quadros do painel headless com os
   editores abertos e uma resposta de erro no ar, mede as caixas pintadas em `FullOutput.shapes` (a sombra fica
   fora da conta pelo `blur_width`) e exige que a moldura não mude entre os quadros, caiba no tamanho declarado
   e que nada pinte fora dela. `trocar_de_fonte_leva_o_inspetor_junto` cobre o estado: a origem segue a fonte,
   a resposta da busca anterior não fica pendurada na nova, nenhum editor sobrevive à troca. Os dois dentes foram
   provados por mutação: trocar `panel::rail` de volta por `ui.separator()` faz o teste de geometria cair no
   quadro 2 (`930×683.7` contra `930×773.7`), e comentar o `data_feed = None` de `escolher_fonte` faz o teste de
   estado cair na frase que nomeia o defeito.
9. **Documentado como proibição**: a tabela «Não se faz» de [`docs/design-system.md`](../docs/design-system.md) ganhou
   o separador em linha horizontal, o `auto_shrink([false, false])`, a lista feita de `selectable_label` e a
   célula de largura própria; a anatomia de painel lista + inspetor e as seis peças novas entraram nas tabelas,
   com o parágrafo de como se mede geometria no que foi pintado.

**Entregável:** o painel de fontes se lê em uma linha por fonte, o inspetor acompanha a escolha num gesto só, os
editores só aparecem quando pedidos, e a janela para de crescer sozinha. Suites verdes: core 134, data 20,
codegen 25, IDE 58, runtime 81, designer 10, inspector 4, widgets 15.

**Nível de risco:** Baixo. Nenhum comportamento do documento, do codegen ou do runtime mudou — a fase é a
superfície do IDE e o vocabulário do `panel.rs`. O risco vivo é a geometria estar provada em headless: a
conferência na janela nativa com o projeto real aberto continua pendente de a tela estar livre.

**Achado na janela nativa (logo depois do merge):** o `Aceito` do `examples/tela_demo.aether` — um CheckBox com
`label: "Aceito os termos"` — saiu **sem letra na prancheta**, enquanto o app gerado mostra a frase. A causa é a
mesma família do resto da fase: duas superfícies lendo contratos diferentes. O codegen
(`generator.rs:173-185`) e o runtime (`design.rs:146-155`) aceitam `text` **e** `label` — os dois escrevem no
mesmo `props.text`, `label` por cima — e a prancheta lia uma chave por tipo (`text` no CheckBox, `label` no
Button), então o que o autor escreveu na outra chave ficava mudo só no desenho. `canvas.rs` passou a ter
`legenda(node)` com a precedência do app, usado em Texto, Botão, Caixa de seleção, Botão de opção, Campo e Memo
(o `caption` do GroupBox é campo próprio e ficou como estava), e
`a_prancheta_pinta_a_legenda_de_qualquer_das_duas_chaves` pinta os seis tipos headless e exige a letra no que
foi desenhado — com o `label` cobrindo o `text` no Radio e o `label` do campo vencendo o placeholder. A mutação
que reimplanta o comportamento velho devolve exatamente o sintoma relatado: `["", "Entrar já", "Cartão"]` sem
o "Aceito os termos". O `Switch` continua sem desenho próprio na prancheta porque o app também não pinta
legenda nele — prévia e app combinam nos dois lados.

**Fica para a Fase 27:** TTL e recarregar sozinho, escrita de volta no conector, lista virtualizada na grade e
no quadro de ligações, caixa com busca digitada (filtro da coluna), acessibilidade e empacotamento mobile.

### Fase 27 — Fonte viva: a grade que rola e a coluna achada digitando

O que a Fase 26 deixou na lista — «lista virtualizada na grade e no quadro de ligações, caixa com busca digitada
(filtro da coluna)» — era o resto do contrato de fonte de dados: o conector REST paginado da Fase 23 traz
registros demais para a surface pintá-los todos, e o `DataField` de uma tabela importada não cabe num suspenso
que se rola.

1. **A grade lê o projeto, não uma cópia** (`panels/data.rs`): `FonteResumo.grade` e o `GRADE_LIMITE = 40`
   morreram — o corte visível sai do `show_rows` e as células vêm de `project.fonte(nome).linhas[visiveis]`,
   fatiadas e convertidas por `texto_exibicao` só para o trecho pintado. Um projeto com 5.000 registros pinta
   ~10 linhas por quadro em vez de 5.000, e o último registro chega a ser visto: a sonda mede a roda e obtém
   `r1 → r473 → r1266 → r2279 → r3442 → r4706 → r4991`.
2. **O cabeçalho fica fora da área rolável** e a régua desconta `ui.spacing().scroll.allocated_width()` quando
   há barra — com a barra dentro da caixa, a última coluna terminava embaixo do cursor.
3. **Defeito real achado no caminho**: as duas áreas do painel não tinham `id_salt`, então as duas
   `ScrollArea` dividiam o mesmo estado (`make_persistent_id(Id::new("scroll_area"))`) e a roda sobre a grade
   mexia na **lista de fontes**. `id_salt("grade_fontes", nome)` e `id_salt("fontes_lista")` separam as duas;
   o salto leva o nome da fonte, então trocar de fonte devolve a grade ao começo. Com o salto, o primeiro quadro
   de um `Context` novo voltou a não pintar nada — a régua de geometria passou a começar no primeiro quadro em
   que há janela pintada e exige que ela apareça antes do quadro 3.
4. **O quadro de ligações quebradas também é lista** (200 itens): caixa de 120 px com `show_rows`, cinco linhas
   à vista, o resto rolando; o dente mede `(janela, borda, pintadas)` por quadro pintado e exige
   `0 < pintadas <= 12`, janela do mesmo tamanho em todos os quadros e a barra dentro da moldura.
5. **A coluna se escolhe digitando** (`draw_data_bind`, `inspector.rs:828`): o `ComboBox` do `Campo` virou um
   `TextEdit` cujo texto é filtro desubstring case-insensitive sobre as colunas da fonte, com a lista de
   sugestões numa suspensa, Enter escolhendo quando sobra um acerto e o buffer voltando ao valor ligado quando o
   cursor sai — texto torto que não virou escolha não deixa rastro no desenho.
6. **A suspensa que nunca existia**: `popup_below_widget` do egui devolve `None` para quem não chamou
   `open_popup` — nada no repositório chamava, então **o autocomplete de classes da aba Estilo estava escrito no
   código e nunca apareceu na janela**, e é função que o README anuncia. As duas superfícies agora abrem e
   fecham a suspensa explicitamente, e mais duas regras valem para as duas: o escolha pega em
   `is_pointer_button_down_on()` e não em `clicked()`, porque no quadro do aperto o egui já devolveu o foco do
   campo (`context.rs:1352-1355`) e a lista não estaria desenhada na soltura; e a lista se recalcula enquanto a
   suspensa está aberta (`response.has_focus() || aberta`), senão ela fecha no próprio aperto que deveria
   escolhê-la. O `PopupCloseBehavior` é `IgnoreClicks` com fechamento próprio — o `else if aberta` não toca na
   suspensa de nenhum outro widget.
7. **As porteiras:** `a_grade_pinta_a_tela_e_chega_no_ultimo_registro`, `as_ligacoes_quebradas_se_recortam_na_caixa`
   (IDE), `a_busca_de_coluna_filtra_e_escolhe` e `o_autocompletar_de_classe_surge_na_tela_e_escolhe` (inspector).
   Os dentes foram provados por mutação: voltar o corte para 40 linhas reproduz o registro inalcançável, tirar
   `show_rows` devolve «200 de 200 achados», tirar o `.filter(...)` do filtro pinta `endereco` sob a busca `tel`,
   comentar `open_popup` faz a lista sumir da janela e trocar `is_pointer_button_down_on()` por `clicked()` liga
   a coluna errada (`id` no lugar de `telefone`).
8. **Limite conhecido, registrado**: num projeto patológico (200 ligações quebradas **e** muitas colunas) o
   painel ainda passa da caixa de 560 px pedida. O conserto estrutural é uma coluna de inspetor rolável com
   altura limitada; a tentativa com `ui.available_height()` realimentou o layout e esticou a janela de
   `579.1` para `607.7` px, então foi revertida — as porteiras ficaram em estabilidade e contenção, não em altura
   absoluta.

**Entregável:** a grade aguenta o registro que o conector traz, o autor acha a coluna digitando três letras, e o
autocomplete de classes passa a existir na tela. Suites verdes: core 134, data 20, codegen 25, IDE 60,
runtime 81, designer 11, inspector 6, widgets 15.

**Nível de risco:** Baixo. Documento, codegen e runtime não mudaram; o que mudou é a surface do IDE e do
inspetor. Risco vivo: a suspensa tem geometria provada em headless — a conferência na janela nativa continua
pendente de a tela estar livre.

**Fica para a Fase 28:** TTL e recarregar sozinho, escrita de volta no conector, coluna de inspetor com altura
limitada, acessibilidade e empacotamento mobile.

### Fase 28 — Fonte viva: o prazo, a gravação de volta e a coluna que cabe na caixa

Os três itens que a Fase 27 deixou na lista fecham o contrato de fonte de dados: o conector passa a ter prazo,
o painel avisa quando o prazo vence sem amassar o que o autor escreveu, e o aperto no botão escreve de volta no
CSV que é a origem.

1. **O prazo mora no manifesto** (`aether-core/src/data.rs`): `DataSource.ttl: Option<u32>` com
   `#[serde(default, skip_serializing_if = "Option::is_none")]` — manifesto antigo carrega sem a chave e a chave
   ausente não volta sozinha quando o projeto é gravado. `TTL_MAXIMO = 86_400` s, e `validate` **recusa** prazo
   fora da cota em vez de clampar: `ttl: 300000` quando se quis 300 é erro de digitação, não prazo curto. Zero é
   «parada», não prazo mínimo.
2. **A busca passou por segundo plano** (`panels/data.rs`): `buscar_linhas` só dispara. `disparar_busca` abre a
   thread do conector, guarda `fonte_em_voo` e o `fonte_rx`, e `poll_fontes` — ao lado de `poll_run` no
   `update()` — colhe o retorno e chama `aplicar_busca`. O quadro do aperto não lê disco: as linhas velhas
   continuam velhas até a thread entregar. `Receiver` não é `Clone`, então o `poll_fontes` tira o canal, esvazia
   e o devolve quando está vazio.
3. **A janela acorda sozinha:** thread não acorda egui, então `proxima_recarga()` devolve o tempo até a próxima
   leitura e `ctx.request_repaint_after(atras)` mantém o tique vivo — 250 ms enquanto há busca no ar, e nada
   quando a janela está fechada ou a recarga se calou.
4. **O chip diz a idade** (`estado_da_fonte`): `lendo…`, `parada` (sem prazo), `há 12 s · vale 30 s`,
   `obsoleta` quando `elapsed() >= ttl`, e `recarga calada` quando a recarga automática se calou. O prazo se
   edita com `DragValue` (`range(0..=TTL_MAXIMO)`, `speed(1.0)`, `suffix(" s")`) — **desvio do plano**, que pedia
   `TextEdit::singleline(&mut self.data_ttl).desired_width(38.0)`: número com cota não aceita dígito a mais, e a
   cota vai no hover. A linha só aparece com origem guardada — fonte sem conector é nota de exibição, e linha de
   controle que não faz nada polui.
5. **A estampa preserva a edição do autor:** `estampa_da_fonte` é o RON de `(campos, linhas)` da fonte, semeada
   ao abrir o projeto, importar CSV, renomear e desfazer. A recarga automática só aplica quando a estampa do
   conector bate com a da grade; quando não bate, `fonte_recusada` guarda a fonte, o chip vira `recarga calada`
   e a mensagem diz que o aperto no botão é que passa por cima. Sem o silêncio a recarga viraria tempestade: uma
   fonte recusada ou com a origem morta releria a cada 250 ms para sempre — por isso a tentativa fracassada também
   marca o relógio (`fonte_lida_em`), e a nova busca só depois de um prazo inteiro.
6. **A recarga automática não gasta o desfazer:** o caminho `auto` não chama `touch_fontes`, então o `Ctrl+Z`
   continua desfazendo o gesto do autor e não a leitura que chegou sozinha.
7. **Gravar na origem** (`gravar_na_origem`): só no aperto, por cima e sem cópia — os exemplos do projeto são
   versionados, e a mensagem diz o caminho e quantas linhas foram. O alvo é `Conector::analisar(origem)` resolvido
   em `project_folder().join(caminho)`; a escrita é `<alvo>.aether-tmp` + `rename`, para o arquivo nunca ficar
   pela metade se a queda acontecer no meio (rename falhou → o temporário sai junto). Três recusas com nome
   próprio: `sqlite: é somente leitura — nada no Aether muda o banco`, `https: é GET — o Aether nunca escreve na
   API` e o cabeçalho do arquivo que não confere com as colunas da fonte — reescrevê-lo calaria quem lê o CSV por
   fora do Aether. Depois de gravar a estampa é remarcada: o arquivo passou a ser a grade, e a recarga seguinte
   leria o que ela mesma acabou de escrever.
8. **A coluna do painel cabe na caixa** — o limite que a Fase 27 registrou como pendência. A coluna de detalhe
   vive num `ScrollArea::vertical().id_salt("fonte_inspetor").auto_shrink([false, true]).max_height(TETO_DA_COLUNA)`
   com **constante**: derivar o teto do espaço disponível é a escada que cresceu `579,1 → 607,7` px, porque o teto
   do `ScrollArea` só encolhe o que já foi pedido (`scroll_area.rs:933-939`). O cabeçalho da coluna fica fora da
   área. E a medição achou um defeito além do plano: **a largura** também estourava — dezoito colunas a 56 px
   pedem 1150 px e um `egui::Window` não recorta o próprio conteúdo, então a janela ia a `1529×1001`. A grade
   ganhou um rolo `horizontal` só dela, com o cabeçalho **dentro** (cabeçalho e linhas andam juntos, para a
   coluna certa continuar embaixo do nome). O inspetor lateral (`chrome.rs`) ganhou
   `id_salt("inspector_scroll")` + `auto_shrink([false, true])`: era um `Id::new("scroll_area")` sem salto dentro
   de `SidePanel::right("inspector")` — a mesma armadilha da Fase 27, latente.
9. **A régua passou a medir o que aparece:** `caixa_do_painel` interseca a caixa da forma com o `clip_rect` dela.
   Sem isso a medição contava como vazamento o conteúdo que rola por baixo da borda — e, com o teto novo, os dois
   dentes de contenção teriam reprovação falsa.
10. **As porteiras** (todas headless, sem injeção de input nem captura de tela): `manifesto_antigo_carrega_sem_ttl`,
    `o_prazo_da_fonte_vive_e_volta_do_manifesto` e `o_prazo_recusa_o_que_nao_e_prazo` (core);
    `buscar_linhas_nao_le_no_quadro_do_aperto`, `poll_fontes_aplica_as_linhas_da_fonte_certa` e
    `renomear_fonte_descarta_a_busca_no_ar` (IDE); `o_painel_mostra_a_idade_da_busca`,
    `auto_recarga_nao_amassa_edicao_do_autor`, `a_recarga_auto_preserva_o_ultimo_gesto`,
    `gravar_na_origem_escreve_o_csv_e_limpa_o_temporario`, `gravar_recusa_sqlite_e_https`,
    `gravar_recusa_o_cabecalho_que_nao_e_da_fonte` e `o_painel_nao_passa_da_caixa_com_muitas_colunas` (painel).
    As mutações provaram uma a uma: chamar `aether_data::fonte` no quadro do aperto devolve linhas velhas como
    novas; aplicar por índice de `sources` amassa a fonte errada; inverter `elapsed() >= ttl` tira o `obsoleta`;
    tirar a comparação da estampa sobrescreve a linha editada; `copy` no lugar de `rename` deixa o
    `.aether-tmp` sobrar na pasta; trocar os braços das recusas faz o sqlite prometer o que o REST não faz;
    inverter a guarda do cabeçalho apaga a recusa; `max_height(f32::INFINITY)` devolve a janela crescendo um tique
    por quadro (`713,7 → 803,7`); e o rolo `vertical` no lugar do `horizontal` devolve a janela a `1529` px de
    largura. A mutação da idade, a primeira rodada, pegou um estouro de aritmética em `idade - prazo` antes da
    sentença — por isso a segunda rodada (`idade >= u64::MAX`) é a que prova o defeito.
11. **O exemplo publicado carrega o prazo:** `examples/loja/loja.aetherproj` ganhou `ttl: Some(30)` em
    `fornecedores` (origem `sqlite:dados/loja.db#fornecedores`, que o `aether-data` lê de verdade), e
    `o_exemplo_loja_busca_as_linhas_do_banco` agora exige o `Some(30)` — o manifesto do exemplo é o caso real que
    a sonda e o `rodar.bat test` leem.

**Entregável:** a fonte viva tem prazo e recarga automática que respeita a edição do autor, o aperto no botão
grav a grade no CSV da origem com as três recusas de contrato, e o painel para de estourar a caixa que ele mesmo
pede. Suites verdes: core 137, data 20, codegen 25, IDE 70, runtime 81, designer 11, inspector 6, widgets 15.

**Nível de risco:** Médio. A escrita de volta toca arquivo do autor — por isso só no aperto, sem cópia, com
escrita temporária + `rename` e guarda de cabeçalho; o `%VAR%` do REST continua sem tocar o manifesto nem o
código gerado. Risco vivo: a geometria da coluna está provada em headless com a régua que mede o que aparece — a
conferência na janela nativa continua pendente de a tela estar livre.

**Fica para a Fase 29:** TTL no app gerado (o runtime reabrindo o conector sozinho), acessibilidade,
empacotamento mobile, a página inicial no GitHub e a escrita de volta em SQLite/REST.

---

### Fase 29 — A página inicial no GitHub Pages

**O que era.** O repositório tinha README e plano, mas nenhuma vitrine: quem chegava por um link
via só a tabela de fases e os comandos. O pedido era "cria uma pagina inicial no github pra
publciar o app, a ideia dele".

**O que foi feito.**

1. `docs/index.html`: página única, html estático com CSS embutido — sem build, sem framework,
   sem fonte externa. A paleta vem dos tokens do IDE (`ACCENT`, `SELECTED`, `TEXT`, `MUTED`,
   `BORDER` de `aether-widgets/src/ui.rs`) e o tema escuro nasce de `prefers-color-scheme`,
   igual ao modo escuro que o runtime já traz.
2. Seções na ordem da leitura: a ideia, as telas (as três capturas reais do repositório), o que
   já funciona em seis grupos, o fluxo de oito passos, a arquitetura por crate, como rodar
   (`cargo` e `rodar.bat`), as fases e o rodapé com os links dos documentos.
3. `docs/.nojekyll`, para o Pages não passar Jekyll por cima do html e dos assets.
4. Pages servido de `main` em `/docs`: cada push na main republica a vitrine junto com o código
   que ela descreve, sem passo extra de publicação.
5. Contrato de teste no `aether-ide` — `a_pagina_inicial_promete_o_que_o_repositorio_tem` confere
   imagem por imagem, âncora por âncora e pílula por grupo contra o repositório.
6. Verificação antes de publicar: contraste medido nos dois temas (todos os pares ≥ 4,5:1),
   layout medido em 1280 px e num iframe de 420 px sem overflow horizontal, e capturas headless
   do topo, do meio e da página inteira.

**Onde o plano desviou.** Nada de gerador de site: a página é um arquivo versionado junto com o
código, porque a vitrine tem de subir na mesma fase que ela descreve. A contagem das pílulas
nasceu no teste e não à mão — a primeira versão contava o bloco inteiro do split e a última fatia
levava o resto do documento (19 itens onde a lista tinha 6).

**Entregável.** `docs/index.html`, `docs/.nojekyll`, o teste do contrato e a página publicada em
`https://douglasgdev.github.io/aether-ide/`.

**Nível de risco: Baixo.** Nada no runtime ou no codegen muda; o pior defeito possível é a vitrine
mentir, e o teste fecha isso.

**Fica para a Fase 30.** TTL no app gerado, acessibilidade, empacotamento mobile, escrita de volta
em SQLite/REST e a conferência na janela nativa.

---

### Fase 30 — TTL no app gerado: a fonte recarrega sozinha

**O que era.** A Fase 28 deu prazo (`ttl`) ao conector, mas o prazo só valia dentro do IDE: o painel
**Fontes de dados** relia a origem sozinho e a grade acompanhava. O app gerado abria o conector uma
vez, na abertura, e parava ali — com a janela quieta, `fornecedores` ficava com as linhas de quando
o app nasceu para sempre. Era o `TDataSource.Refresh` do Delphi faltando do lado do runtime.

**O que foi feito.**

1. `Dataset::receber(&Dataset)` no runtime troca as linhas pela leitura do conector e devolve
   `Result<usize, Recusa>`. O cursor acompanha o **registro**, não o índice: a linha de antes segue
   marcada quando o conector traz a mesma linha reordenada, e quando ela sumiu o cursor fica no
   vizinho. Duas recusas com nome próprio — `Esquema` (as colunas diferem; só o autor conserta,
   redesenhando a tela ou a origem) e `EmEdicao` (há um registro em edição; a recarga se cala nesta
   volta e tenta no prazo seguinte, quando o aperto em postar ou reverter já passou).
2. `crates/aether-runtime/src/vivo.rs`, novo: `Vivas` guarda um `Plano` por fonte viva (nome, origem
   para o app, prazo, quando foi lida, a leitura em voo e a recarga que se calou). `regar()` dispara
   as vencidas — **uma por vez**, porque uma fila só serviria para engolir o que o prazo já
   substituiu — cada uma numa thread que chama o `Leitor` injetado e devolve pelo canal. `coletar()`
   colhe o retorno, deposita na fonte aberta e devolve as frases para a barra de status. `proxima()`
   diz quanto o relógio pode dormir sem mentir.
3. O winit não tem timer e a janela parada não recebe evento nenhum, então `vigiar()` é um thread que
   dorme o prazo que falta (ou `TICK_SEGURO` de 5 s quando nenhuma fonte tem prazo) e acorda o laço.
   O `Despertar` é o proxy do winit embrulhado numa closure: `Window::request_redraw()` a partir de
   outra thread não é seguro no Windows — o `maybe_queue_on_main` do winit roda a closure na thread
   quem chama — logo o despertar é `EventLoopProxy::send_event(TiqueFonte)` e o
   `ApplicationHandler<TiqueFonte>` chama `Runner::tiquar`, que rega, colhe, escreve a mensagem,
   reaplica as ligações e pede o redraw. As duas impls de handler (a do laço comum e a dos tiques)
   delegam para as mesmas funções livres: `resumed` e `window_event` são itens **obrigatórios** da
   trait, não têm default.
4. O runtime continua sem depender de `aether-data`: `Leitor` é `fn(&str, &str) -> Result<Dataset,
   String>`, e quem sabe qual conector abrir é o projeto. O codegen emite `data::recarregar` chamando
   `aether_data::fonte(nome, origem, &base_do_app())` — erro é erro, sem reserva — e `pub fn vivas()`
   com `(nome, origem rebasada, prazo)` de cada fonte viva. O `%VAR%` continua sem tocar o manifesto:
   a expansão é do conector, na abertura.
5. O `main.rs` gerado tem três formas: `run_project` (sem fonte), `run_project_data` (fonte sem
   prazo) e `run_project_vivo` (fonte viva). `ttl: 0` é parada e fica fora do relógio — o número
   continua gravado no manifesto.
6. As regras da Fase 28 valem dentro do app: erro não apaga nada (as linhas boas ficam, a tentativa
   marca o relógio e uma origem fora do ar não vira leitura a cada tique), esquema que muda cala a
   fonte com o motivo na barra de status, registro em edição se cala só nesta volta.

**Onde o plano desviou.** O plano dizia só "o runtime reabrindo o conector sozinho"; o que apareceu
no meio do caminho foi o despertador. A primeira ideia era pedir o redraw da janela direto na thread
da leitura, e o código do winit no Windows desmentiu isso (a closure roda em quem chama, não no laço)
— daí o `EventLoop` tipado, o proxy e o `vigiar`. A segunda foi a política de recusa: o painel da
Fase 28 calava a voz com a estampa, e aqui ficou dividido — esquema que muda **cala de vez** (a tela
foi desenhada com aquelas colunas; nenhuma recarga seguinte conserta), registro em edição se cala
**uma volta só** (o aperto em postar passa e o prazo seguinte entra). Terceira: `Vivas::calada` virou
pública porque a pergunta «por que ela parou de recarregar» tem de ter dono, e é a barra de status.

**Entregável.** `crates/aether-runtime/src/vivo.rs`, `Dataset::receber`/`Recusa` no runtime,
`run_project_vivo` no runtime e no codegen, `data::vivas()`/`data::recarregar` no app gerado, e
`examples/loja/loja_app` regerado com `run_project_vivo` (o `fornecedores` de `ttl: 30` é a fonte
viva do exemplo).

**Nível de risco: Médio.** O laço de eventos ganha uma segunda impl de handler e um thread novo; o
pior defeito possível é a janela parar de pintar ou o relógio girar em falso. Os dois têm teste:
`o_relogio_dorme_o_prazo_e_acorda_quando_vence` prova que 200 ms com prazo de 1 s não acordam nada e
que um segundo e meio acordam, e `a_leitura_que_volta_acorda_o_laco` prova que a thread da leitura
toca o despertador. As mutações provaram uma a uma — tirar o filtro de prazo do `vivas_de` coloca a
fonte parada no relógio e quebra os dois testes do codegen, trocar o `run_project_vivo` por
`run_project_data` deixa `vivas()` código morto e o app sem recarregar, não marcar `calada` na
recusa de esquema faz a fonte martelar o conector, e dormir zero no `vigiar` gira em falso. A
conferência na janela nativa continua pendente de a tela estar livre.

**Fica para a Fase 31.** Acessibilidade, empacotamento mobile, escrita de volta em SQLite/REST e a
conferência na janela nativa.

### Fase 31 — Lista virtualizada no app: só a fatia que cabe na caixa

**O que era.** O `ListView` do app gerado desenhava a coluna inteira. `build_scene` chamava
`dataset.textos(campo)` — um `Vec<String>` com o catálogo todo — e varria as linhas uma a uma: o
`break` na borda de baixo parava a pintura, mas o `continue` das linhas de cima varria o catálogo
inteiro a cada quadro. Com 5.000 registros e a janela parada, cada quadro pagava 5.000 `String` e uma
varredura de 5.000 passos para desenhar dez linhas. A roda do mouse e o clique faziam a mesma conta só
para saber até onde rolar e até onde escolher. No IDE a grade já era virtualizada desde a Fase 27
(`ScrollArea::show_rows`); no app, não — e era a pendência que o README deixava em aberto.

**O que foi feito.**

1. `Dataset::textos_na_faixa(campo, de, ate)` recorta a coluna num intervalo de registros e
   `Dataset::total_da_coluna(campo)` dá a contagem sem materializar texto. Coluna que não existe devolve
   zero nas duas contas — é o que a pintura já mostrava vazio, e é assim que a caixa não ganha fundo
   para rolar quando a ligação aponta para nada. `textos()` virou a fatia do catálogo inteiro, para a
   suspensa do `ComboBox` continuar com uma só implementação.
2. A pintura da lista sai da rolagem em vez de varrer do zero: `primeira = floor(rolagem /
   LINHA_DA_LISTA)`, a fatia pede `ceil(altura_da_caixa / LINHA) + 2` registros e o laço continua
   parando na borda de baixo, com o mesmo recorte por shader de antes. A geometria não mudou — o que
   mudou é de onde ela começa.
3. O índice pintado é o **da fonte**, não o da fatia. É ele que marca o cursor (`linha == marcada`) e o
   que fica na chave do texto (`Clientes:row2500`) no atlas de glifos: renumerar a fatia faria o atlas
   thrashar a cada quadro de rolagem e a faixa do registro atual cairia em outra linha.
4. `contagem_da_caixa` e `opcao_da_caixa` no runtime: a roda e o hit-test do clique pedem a contagem, a
   caixa fechada lê uma linha. `opcoes_da_caixa` (a coluna inteira) ficou só para a suspensa do
   `ComboBox`, que é a única que ainda pinta todas as opções.
5. Oito testes novos provam o recorte: `a_fatia_recorta_a_coluna_sem_renumerar` e
   `a_contagem_da_coluna_ve_a_coluna_que_nao_existe` (data), `uma_lista_grande_pinta_so_a_fatia_que_cabe_na_caixa`,
   `rolar_ate_o_meio_da_fonte_pinta_a_fatia_do_meio` e `a_coluna_que_nao_existe_deixa_a_lista_vazia`
   (scene), `a_roda_e_o_clique_alcancam_um_registro_grande` (interact),
   `a_contagem_e_a_opcao_da_caixa_leram_a_fatia_de_um_registro` (app) e
   `a_sonda_de_catalogo_grande_alcanca_o_ultimo_registro` (probe, com 5.000 registros de ponta a ponta
   pela sonda que o `rodar.bat validar` roda).

**Onde o plano desviou.** O plano dizia só "lista virtualizada no app"; o que o código exigiu foi que o
índice continuasse absoluto — a fatia recorta, não renumera. E a prova de mutação mentiu duas vezes no
meio do caminho, e as duas vale registrar: (a) a primeira versão do teste de contagem aceitava
`cabem + 2` e não pegava o `break` faltando, porque a fatia já limitava o pedido — fechar em `cabem + 1`
pegou; (b) o harness de mutação restaurava o arquivo com `mv` e devolvia o mtime velho, então o cargo
reusava o binário mutado e a rodada seguinte repetia a falha da anterior — desde então o harness confere
se a mutação entrou (`grep` do substituto) e dá `touch` no arquivo depois de restaurar. A nona mutação
(`opcao_da_caixa` sem a fatia) nem chegou a entrar: o padrão não casava porque a chamada está quebrada
em três linhas.

**Entregável.** Runtime: `Dataset::textos_na_faixa`/`total_da_coluna`, `contagem_da_caixa`/`opcao_da_caixa`,
o braço do `ListView` em `scene.rs` e a roda e o clique em `interact.rs`. Nenhuma mudança de codegen nem
de manifesto — o app gerado continua o mesmo desenho, só que agora escala. Suites verdes: core 137, data
20, codegen 28 (+1 ignorado), IDE 71, runtime 102, designer 11, inspector 6, widgets 15; a sonda passa
nos dois exemplos e os dois `examples/*_app` compilam.

**Nível de risco: Baixo-Médio.** A geometria da linha não mudou (mesma `area_das_linhas`, mesmo `break`,
mesmo recorte), então o pior defeito é uma linha a mais ou a menos na fatia — e as mutações provaram uma
a uma: sem virtualizar (`textos_na_faixa(campo, 0, total)`) três testes caem, a fatia sempre do topo
caem quatro, a faixa pelo índice da fatia e a chave pela fatia caem uma cada, tirar o corte da borda
caem duas, a contagem sem conferir a coluna cai duas, a fatia com um registro a mais cai uma, a roda
medindo os itens do desenho cai três e a caixa fechada sem fatia cai duas. A conferência na janela
nativa continua pendente de a tela estar livre.

**Fica para a Fase 32.** A suspensa do `ComboBox` ainda pinta a coluna inteira e não tem teto nem
rolagem — `popup_rect` devolve `POPUP_ROW * items.len()`, então 5.000 opções fariam 140.000 px de
suspensa e a roda não alcança (ela só rola `ScrollView` e `ListView`). Depois dela: acessibilidade,
empacotamento mobile, escrita de volta em SQLite/REST e a conferência na janela nativa.

### Fase 32 — A suspensa do `ComboBox` com teto e rolagem

**O que era.** A suspensa pintava a coluna inteira. `popup_rect` devolvia `POPUP_ROW * items.len()` e o
laço de pintura varria todas as opções com recorte `None`: uma caixa ligada a uma fonte de 5.000
registros fazia uma suspensa de 140.000 px, 5.000 textos por quadro no atlas de glifos e nenhuma chance
de alcance — `interact::wheel` só punha scroll em `ScrollView` e `ListView`, então a roda sobre a
suspensa não rolava nada. O clique também não sabia rolar: a linha saía de
`(point.y - popup.y) / POPUP_ROW`, que com offset constante é sempre a primeira fatia. A Fase 31 tinha
deixado `opcoes_da_caixa` viva só por causa deste braço; ele era a última materialização por quadro.

**O que foi feito.**

1. `POPUP_TETO_LINHAS = 10` e `popup_rect(caixa, total)`: a caixa tem teto de dez linhas e o resto é
   rolado. `linhas_da_suspensa(total)` e `fundo_da_suspensa(total, altura)` são a mesma conta da
   pintura, da roda e do clique — coluna que cabe inteira não rola.
2. `Interaction::combo_scroll`, zerado quando a caixa abre. Um valor só, porque só existe uma suspensa
   por vez; uma recarga de fonte que encolhe a coluna não quebra nada porque todos os usos travam em
   `fundo_da_suspensa`.
3. A roda ganhou prioridade: com a suspensa aberta e o cursor sobre ela, a roda rola as opções e
   dispara `onScroll` na caixa, em vez de rolar o `ScrollView` que está por baixo.
4. A pintura sai da rolagem (`primeira = floor(rolagem / POPUP_ROW)`) e pede a fatia com
   `textos_na_faixa`. O índice pintado é o **da coluna**: é ele que marca a escolhida, que fica na
   chave do glifo (`Cliente:popup100`) e que cai na faixa. Linhas e faixa ganharam recorte `Some(popup)`
   — é o teto que corta a linha pela metade que sobra dele.
5. O clique soma a rolagem: `row = ((point.y - popup.y + rolagem) / POPUP_ROW).min(total - 1)`. Sem o
   offset, rolar até o fim e clicar na primeira linha visível escolheria o registro zero.
6. A sonda acompanhou: `contagem_da_caixa` em vez de materializar a coluna, `rodar_no_ponto` e
   `ponto_da_suspensa` (a suspensa não é o retângulo do componente, então a roda não alcançava),
   `ponto_da_opcao` com a rolagem e `agir` escolhendo uma linha **que a suspensa pinta**.

Sete testes novos provam o gesto: `a_suspensa_tem_teto_e_a_roda_rola_o_que_passa_dele` e
`a_suspensa_pequena_nao_rola_e_fora_dela_a_roda_passa_direto` (interact),
`a_suspensa_pinta_so_o_teto_de_linhas`, `rolar_a_suspensa_pinta_a_fatia_do_meio` e
`a_suspensa_pequena_ignora_a_rolagem_que_nao_tem_fundo` (scene), e
`a_suspensa_de_fonte_grande_tem_teto_rolagem_e_escolha` e
`a_acao_da_sonda_numa_caixa_grande_escolhe_o_que_esta_pintado` (probe, com 5.000 registros de ponta a
ponta pela mesma sonda que o `rodar.bat validar` roda).

**Onde o plano desviou.** Três coisas que o plano não previa. (a) O `break` na borda de baixo que o
`ListView` precisa é **morto** aqui: a fatia é limitada pelo teto e a altura da suspensa é exatamente
`linhas_da_suspensa(total) * POPUP_ROW`, então nenhuma linha pode começar na borda ou abaixo dela — o
código foi embora em vez de ficar de guarda, e o teste de pintura asserta `rect.y < popup.bottom()`
para que um futuro descasamento de `cabem` ainda morda. (b) O harness de mutação mentiu de novo, das
duas maneiras novas: o `perl s///` com `/` dentro de `\Q...\E` fecha o padrão no meio, e um padrão
multilinha passa no `grep -F` de conferência porque o `grep` lê a quebra de linha como dois padrões —
a mutação entra como "aplicada" sem ter aplicado. As quatro que não entraram (fatia do topo, clique sem
rolagem, pintura sem trava e ponto da sonda sem rolagem) foram refeitas na mão com Edit e cada uma
morreu no teste que nomeia. (c) O clippy (`field_reassign_with_default`) recusou
`Interaction::default()` mais atribuição de campo nos três testes de scene; eles usam o inicializador
com struct update. E a mutação da chave pela fatia só é observável com a suspensa rolada: sem rolagem o
índice da fatia coincide com o da coluna, então a prova nomeia `rolar_a_suspensa_pinta_a_fatia_do_meio`
sozinha.

**Entregável.** Só runtime: `interact.rs` (teto, rolagem, roda com prioridade, clique com offset),
`scene.rs` (fatia, chave absoluta, recorte) e `probe.rs` (sonda). Nenhuma mudança de codegen nem de
manifesto — o app gerado continua o mesmo desenho. Suites verdes: core 137, data 20, codegen 28 (+1
ignorado), IDE 71, runtime 109, designer 11, inspector 6, widgets 15; a sonda passa nos dois exemplos
(inclusive as ações `onChange` do `Fornecedor` e do `Pedidos` da tela Pedido) e os dois `examples/*_app`
compilam.

**Nível de risco: Baixo-Médio.** A geometria da caixa fechada não mudou; o que mudou é a altura da
suspensa, que agora tem teto, e o gesto da roda, que antes não fazia nada sobre ela. Dez mutações
provaram-se uma a uma: sem teto caem quatro testes, a fatia sempre do topo cai dois, a chave pela fatia
cai um, o clique sem rolagem cai dois, a pintura sem a trava do fundo cai um, a roda ignorando a suspensa
cai dois, abrir sem zerar a rolagem cai um, sem recorte cai um, o `agir` fora do teto cai um e o ponto da
sonda sem rolagem cai um. A conferência na janela nativa continua pendente de a tela estar livre.

**Fica para a Fase 33.** A suspensa continua caindo abaixo da caixa sem conferir a janela: numa caixa
perto do rodapé de uma janela curta, o teto de 280 px transborda e as linhas de baixo ficam pintadas mas
invisíveis. O conserto precisa da viewport (`rects[0]`) dentro de `popup_rect` e de virar para cima
quando não há espaço embaixo — o comportamento do Delphi e do Windows. Depois dela: acessibilidade,
empacotamento mobile, escrita de volta em SQLite/REST, layout responsivo por flex e a conferência na
janela nativa.

### Fase 33 — A suspensa dentro da janela

**O que era.** A Fase 32 deu teto e rolagem, mas `popup_rect(caixa, total)` desenhava sempre abaixo do
componente sem olhar a janela: altura fixa `POPUP_ROW * linhas_da_suspensa(total)` partindo de
`caixa.bottom()`. Numa caixa perto do rodapé de uma tela curta o teto de 280 px transbordava — as linhas
de baixo eram pintadas no atlas de glifos e ficavam invisíveis, e o clique nelas escolheria um registro
que ninguém vê. O `rects[0]` (a área da tela) já estava em `pointer_down` e em `wheel`, mas não chegava
a `popup_rect`, e a pintura contava linhas inteiras em vez de cobrir a janela visível.

**O que foi feito.**

1. `popup_rect(caixa, total, janela)`: a suspensa é conferida contra a área da tela, não contra a caixa.
   Abaixo tem preferência — é o Delphi — e acima só quando a lista inteira não cabe embaixo:
   `abre_embaixo = embaixo >= desejada || embaixo >= em_cima`. Sem espaço dos dois lados a caixa é
   cortada no lado que tem mais (`altura = desejada.min(embaixo.max(em_cima))`) e nunca sai da janela.
   O `.max(POPUP_ROW)` que a Fase 32 punha no pé foi embora: ele garantia 28 px de caixa mesmo quando a
   janela não tem nem isso, e é justamente o caso em que a suspensa vazaria.
2. `fatia_da_suspensa(total, rolagem, altura) -> (primeira, quantas)`: a pintura pede a fatia que cobre
   a **janela visível** `rolagem..rolagem+altura`, não as linhas inteiras. Com a altura cortada pela
   janela (60 px, por exemplo) e a rolagem fora do passo da linha, pintar só as inteiras deixaria uma
   faixa em branco no pé da caixa; a linha cortada é pintada e o recorte `Some(popup)` é que a aparata.
   O `ceil` no último índice é o que garante isso, e `linhas_na_altura` é a conta inversa em linhas
   inteiras — serve para conferir a fatia, não para limitá-la.
3. A cena pede a fatia a essa função. O índice pintado continua o **da coluna**: é ele que marca a
   escolhida e que fica na chave do glifo (`Cliente:popup2`), do contrário a rolagem trocaria a chave de
   cada linha a cada passo.
4. A sonda acompanhou a geometria nova: `popup_da` devolve a suspensa conferida contra a janela,
   `ponto_da_opcao` recorta o ponto na banda visível da linha (`de = topo.max(popup.y)`,
   `ate = (topo + POPUP_ROW).min(popup.bottom())`) e devolve `None` quando a linha não é pintada —
   clicar numa linha que não está desenhada fecharia a caixa sem escolher nada. E `agir` tira o teto de
   `fatia_da_suspensa(total, 0, popup.height).1`, não de `linhas_da_suspensa(total)`: numa janela de uma
   linha só o teto mandaria clicar fora da caixa.

Oito testes novos provam o gesto: `a_suspensa_perto_do_rodape_abre_para_cima`,
`a_suspensa_cabida_na_janela_rola_dentro_do_que_cabou` e `a_fatia_da_suspensa_cobre_a_janela_visivel`
(interact), `a_suspensa_perto_do_rodape_abre_para_cima_e_cabe_na_janela` e
`a_suspensa_cortada_pela_janela_pinta_a_linha_de_baixo` (scene), e
`a_sonda_no_rodape_abre_para_cima_e_escolhe_o_que_esta_pintado`,
`a_sonda_numa_janela_de_uma_linha_clica_o_que_foi_pintado` e
`a_sonda_clica_a_parte_visivel_da_linha_cortada` (probe). Os três testes de combo do `interact`
ganharam uma `Tela` em `rects[0]`: a invariant nova é "a suspensa nunca sai da janela" e, sem viewport,
eles não diziam nada.

**Onde o plano desviou.** Quatro coisas. (a) O harness de mutação destruiu a árvore: duas execuções
compartilhando o mesmo `/tmp/mut33.bak` se intercalaram e deixou `scene.rs` com o conteúdo do `probe.rs` e o
`interact.rs` com o do `scene.rs`. O trabalho não estava commitado, então a recuperação foi à mão —
`scene.rs` voltou de um backup solto em `/tmp` e o `interact.rs` foi refeito do HEAD com as edições da
fase. A lição ficou no harness novo: **commitar o verde antes de mutar** e restaurar com
`git checkout --`, conferindo com `git diff --quiet` depois de cada mutação e com uma armadilha de
saída. As dez mutações rodaram limpas. (b) O mesmo harness lia o `error: test failed, to rerun pass` do
cargo como erro de compilação e a primeira passada informou as dez como "ERRO DE COMPILACAO" sem listar
nenhum teste morto; a detecção é agora `^error\[E|^error: could not compile`. (c) A mutação do `agir`
pelo teto não compila como troca direta — `.1` sobre um `usize` é `E0610` — então ela substitui a
expressão tuplo. (d) Na janela de uma linha só a escolha cai na linha que já está no cursor, e
`escolher_opcao` não dispara `onChange`; aquele teste asserta que a caixa fechou e que o cursor andou,
não a mensagem.

**Entregável.** Só runtime: `interact.rs` (`popup_rect` com a janela, `fatia_da_suspensa`,
`linhas_na_altura`), `scene.rs` (pintura pela fatia) e `probe.rs` (sonda). Nenhuma mudança de codegen nem
de manifesto — o app gerado continua o mesmo desenho. Suites verdes: core 137, data 20, codegen 28 (+1
ignorado), IDE 71, runtime 117, designer 11, inspector 6, widgets 15; a sonda passa nos dois exemplos
(`loja.aetherproj` com 0 achados nas 10 ações, inclusive as `onChange` do `Fornecedor` e do `Pedidos`) e
os dois `examples/*_app` regenerados compilam.

**Nível de risco: Médio.** A altura da suspensa agora depende da janela: uma caixa no meio da tela pode
mudar de tamanho em relação à Fase 32 quando a lista inteira não cabe abaixo — é o comportamento do
Windows e do Delphi, mas é mudança visível. Dez mutações provaram-se uma a uma, cada uma morta por
teste nomeado: abrir sempre para baixo cai cinco, ignorar a janela cai seis, a fatia só de linhas
inteiras cai três, o clique sem rolagem cai cinco, a roda ignorando a suspensa cai cinco, abrir sem
zerar a rolagem cai um, a altura sem o corte da janela cai três, a cena só de linhas inteiras cai um, o
`agir` pelo teto cai um e o ponto da sonda sem recorte cai um. A conferência na janela nativa continua
pendente de a tela estar livre.

### Fase 34 — Escrita de volta na tabela SQLite

**O que era.** "Gravar na origem" existia só para CSV: o aperto no botão passava a grade por cima do
arquivo com escrita temporária + `rename`. SQLite e REST recusavam com nome próprio, e a recusa do
SQLite era honesta — nada no `DataSource`, no `DataField` ou no `Conector` diz qual coluna é a chave de
uma linha. Sem chave não há reconciliação: gravar sem ela produziria **cópia**, não edição, porque cada
linha da fonte viraria um `INSERT` por cima do que já está na tabela.

**O que foi feito.**

1. `aether_data::gravar(origem, fonte, base)` e `aether_data::ensaiar(origem, fonte, base)`, devolvendo
   `Gravacao { tabela, atualizadas, inseridas, removidas }`. A identidade da linha vem de
   `PRAGMA table_info("<tabela>")`: exatamente uma coluna com `pk > 0`. Zero chave e chave composta são
   recusadas com nome próprio — a recusa é o resultado certo, não limite do formato.
2. Só tabela inteira recebe escrita. `sqlite:arquivo.db#SELECT * FROM pedidos WHERE id > 1` é um
   recorte, e reconciliar o recorte contra o mundo apagaria tudo que o `WHERE` esconde; a recusa sai
   antes de abrir o banco, por `consulta.contains(char::is_whitespace)`.
3. Chave canônica dos dois lados. `chave_de(valor, tipo)` desenha a chave pelo `FieldType` do campo da
   fonte e `chave_celula(bruto, campo)` passa a célula do banco por `DataValue::analisar` antes — assim
   `1`, `"1"` e `true` caem na mesma chave mesmo quando a tabela guarda `TEXT` e a fonte infere
   `Inteiro`. `afinidade(tipo_db)` liga o valor pelo tipo da coluna (`INT` → `Integer`,
   `REAL`/`FLOA`/`DOUB` → `Real`, o resto → `Text`) e `ligar_bruto` leva o valor **cru** do banco no
   `WHERE`, para o `UPDATE`/`DELETE` casar de verdade em vez de procurar pelo valor que a fonte chutou.
4. Ensaio e gravação separados. `ensaiar` abre `SQLITE_OPEN_READ_ONLY` e devolve as contagens sem
   escrever; `gravar` abre `READ_WRITE` e aplica `UPDATE`, `INSERT` e `DELETE` numa única transação, com
   `tx.commit()` no fim e `rollback` no erro. Os três comandos saem de `PRAGMA`/`sqlite_master` com o
   nome da coluna entre aspas duplas (`identificador`), nunca com texto de autor.
5. Só se escreve quem mudou. A linha cuja chave já existe na tabela é comparada coluna a coluna
   (`ligar(&linha[campo], tipo) != ligar_bruto(celula(db, coluna), tipo)`) e a igual é pulada — contar
   como atualizada o que já estava igual enche o resumo de escrita que não aconteceu. A chave sai do
   `SET`: o `WHERE` já crava em qual linha a escrita cai.
6. Todo valor é parâmetro ligado, nunca texto interpolado. `o_valor_com_aspas_e_ponto_e_vira_dado_e_nao_sql`
   grava `O'Brien'; DROP TABLE fornecedores; --` e lê de volta a string inteira com a tabela viva.
7. O CSV ficou byte a byte como estava: o caminho antigo saiu do `match` e virou `gravar_csv`, com a
   mesma comparação de cabeçalho, a mesma escrita temporário + `rename` e o mesmo `fonte_estampa`. O
   REST continua recusando com `"https: é GET — o Aether nunca escreve na API"`.
8. No IDE o botão **Gravar na origem** ganhou cinco braços — CSV ligado; tabela SQLite nua ligado com a
   dica da reconciliação; SQLite com `SELECT` desligado; REST desligado; origem ilegível desligado — e
   `gravar_na_origem` virou despachante (`gravar_csv` / `ensaiar_gravacao` / a recusa do `Http`). A
   confirmação de remoção reusa a moldura do `confirm_new`: `confirm_gravar` guarda
   `(fonte, origem, plano)`, `draw_confirm_gravar` mostra o que o ensaio contou e avisa que remover não
   tem desfazer, e o atalho de teclado fica barrado enquanto a moldura está aberta.

Onze testes novos provam o gesto. No `aether-data`:
`a_escrita_atualiza_insere_e_remove_pela_chave`,
`o_ensaio_conta_o_que_a_escrita_faria_sem_tocar_no_banco`,
`a_escrita_recusa_o_que_nao_e_tabela_inteira`,
`a_escrita_recusa_tabela_sem_chave_e_com_chave_composta`,
`a_escrita_recusa_coluna_e_chave_que_a_fonte_nao_tem`,
`a_linha_sem_chave_recusa_em_vez_de_apagar_a_tabela`,
`o_valor_com_aspas_e_ponto_e_vira_dado_e_nao_sql` e
`a_chave_casa_com_o_valor_guardado_de_outro_jeito`. No IDE:
`gravar_recusa_o_que_nao_e_tabela_inteira` (no lugar de `gravar_recusa_sqlite_e_https`),
`gravar_na_tabela_que_ja_esta_igual_diz_que_nada_mudou` e
`gravar_na_tabela_com_remocao_pede_confirmacao_e_grava` — este último asserta que a moldura abriu, que
`data_feed` ficou `None`, que a tabela continua com duas linhas e só depois do `gravar_confirmada()`
fica com uma. O `rusqlite` entrou como `dev-dependency` do `aether-ide` com as mesmas `features` do
`aether-data`, para o cargo unificar e não compilar o SQLite duas vezes.

**Onde o plano desviou.** Três coisas. (a) O REST **não** ganhou escrita e vai continuar recusando: um
IDE que adivinha `POST`/`PUT`/`PATCH` de uma API alheia quebra o mundo externo do autor, e a semântica
de escrita tem de ser declarada no manifesto, não inferida de um `GET`. (b) Commitar o verde antes de
mutar não bastou — as duas melhorias que saíram das mutações (a asserção discriminante e um erro de
digitação no comentário de `gravar`) foram feitas **depois** do commit, e o `git checkout --` de
restauração levou as duas embora; tiveram de ser refeitas à mão. A regra ficou: o que nasce da mutação
entra em commit antes da mutação seguinte. (c) A asserção `erro.contains("chave primária")` passava com
as duas recusas trocadas de lugar, porque a mensagem da chave composta também diz "chave primária"
("…o Aether só grava em tabela com uma chave primária"); a mutação `chave >= 0` só morde no teste que a
nomeia depois de ela pedir `não tem chave primária`. O clippy pediu duas trocas miúdas no caminho novo:
`needless_lifetimes` em `celula` e `needless_borrows_for_generic_args` no parâmetro do `DELETE`.

**Entregável.** `aether-data` (`gravar`, `ensaiar`, `Gravacao`, `reconciliar` e os helpers de chave,
afinidade e ligação) e `aether-ide` (despachante do botão, `confirm_gravar`, `draw_confirm_gravar` e a
dica por braço). Nenhum `codegen` nem manifesto mudou: o app gerado continua só de leitura, e a escrita
é aperto no IDE, sobre a tabela. Nenhuma escrita tocou `examples/loja/dados/loja.db` nem endpoint
real — todos os fixtures morrem em diretório temporário. Suites verdes: core 137, data 28, codegen 28
(+1 ignorado), IDE 73, runtime 117, designer 11, inspector 6, widgets 15; a sonda passa nos dois
exemplos (`loja.aetherproj` com 0 achados nas 10 ações) e os dois `examples/*_app` foram regenerados.

**Nível de risco: Alto.** É a primeira fase que escreve no mundo externo do autor. O que segura o risco:
a identidade só com chave primária única, tabela inteira ou nada, ensaio em `READ_ONLY` antes de
qualquer escrita, confirmação quando há remoção, uma transação só com `rollback`, todo valor ligado
como parâmetro e a recusa nomeada do que não é tabela. Quatro mutações provaram-se uma a uma, cada uma
morta por teste nomeado: escrever quem já estava igual cai três (`a_chave_casa_com_o_valor_guardado_de_outro_jeito`
e as duas do IDE de gravação), soltar a recusa de consulta cai duas (`a_escrita_recusa_o_que_nao_e_tabela_inteira`
e `gravar_recusa_o_que_nao_e_tabela_inteira`), toda coluna virar chave cai quatro
(`a_escrita_recusa_tabela_sem_chave_e_com_chave_composta`, `a_escrita_atualiza_insere_e_remove_pela_chave`,
`o_ensaio_conta_o_que_a_escrita_faria_sem_tocar_no_banco` e
`a_escrita_recusa_coluna_e_chave_que_a_fonte_nao_tem`) e apagar quem a fonte também tem cai quatro
(`o_ensaio_conta_o_que_a_escrita_faria_sem_tocar_no_banco`, `a_chave_casa_com_o_valor_guardado_de_outro_jeito`,
`a_escrita_atualiza_insere_e_remove_pela_chave` e `o_valor_com_aspas_e_ponto_e_vira_dado_e_nao_sql`).
Fica para a Fase 36: acessibilidade (leitor de tela e ordem de Tab anunciada), empacotamento mobile
(Android/iOS), layout responsivo por flex, `onLongPress` no desktop, escrita de volta em REST com a
operação declarada no manifesto e a conferência na janela nativa das fases 30 a 34.

### Fase 35 — Outros bancos de dados pelo conector ODBC

**O que era.** "Banco de dados" no Aether significava SQLite e nada mais: `sqlite:arquivo.db#tabela`
era o único conector de banco, e a pergunta do autor ("preciso de compatibilidade com outros bancos,
não só SQLite") não tinha resposta. Delphi respondia isso com ADO/ODBC — o componente falava com o
banco pelo driver instalado na máquina, e quem falava o SQL era o driver.

**O que foi feito.**

1. `odbc:<conexão>#<tabela|SELECT>` entrou na gramática do `aether_core::Conector`, entre o `sqlite:`
   e o REST. A `<conexão>` é o nome de um DSN **ou** a string de conexão inteira
   (`Driver={SQL Server};Server=localhost;Database=loja;Trusted_Connection=yes`), e o separador é o
   primeiro `#` — o mesmo do `sqlite:`.
2. A senha não entra no manifesto. `senha_literal` procura `PWD=`/`Password=` na string de conexão e
   recusa **valor literal** com nome próprio; `%VAR%` e `${VAR}` passam, porque a expansão acontece na
   abertura (`expandido()`), nunca na análise. O erro aponta a chave e o marcador e **não repete o
   valor vazado** — o manifesto é clonado e versionado.
3. O identificador do ODBC aceita o ponto, o do SQLite não. `dbo.pedidos` é como o SQL Server se
   escreve na vida real e `pedidos.csv` é o nome que o driver de arquivo dá à tabela; `eh_selecao`
   virou `eh_selecao(consulta, identificador)` e cada conector leva o seu predicado. Sem espaço e sem
   `;` um token só pode ser referência de tabela, então o ponto não abre porta para escrita.
4. Leitura sempre. A mesma `eh_selecao` do SQLite barra `DROP`/`UPDATE`/`INSERT`/`DELETE`/`PRAGMA`/
   `attach` e qualquer `;` no meio; o reader só executa o que passou.
5. `odbc-api` 30.1 entrou como dependência **de alvo** (`[target.'cfg(windows)'.dependencies]`) com
   `--no-default-features --features odbc_version_3_80`: quatro pacotes (`odbc-sys`, `widestring`,
   `atoi`, `odbc-api`), sem `prompt` (que puxaria `winit` só para caixa de mensagem) e sem `derive`.
   Fora do Windows não há gerenciador de ODBC que abra a conexão, e forçar o unixODBC em quem só quer
   ler um CSV seria custo sem ganho — o `odbc()` de fora do Windows recusa com nome próprio.
6. O reader (`aether_data::odbc`) é `Environment` único do processo (`odbc_api::environment()`, um
   `OnceLock`), `connect_with_connection_string`, `execute(&sql, (), None)` — `()` é o marcador de
   "sem parâmetros" do odbc-api e devolve `Some(cursor)` — `column_names()`, `TextRowSet::for_cursor`
   com lote de 500 e teto de 4096 bytes por célula, `bind_buffer` e `fetch_with_truncation_check(true)`.
   A checagem de corte é o que separa "lido" de "lido menos o que não coube": célula acima do teto
   para a leitura com erro nomeado em vez de chegar cortada.
7. `Dbq=` é arquivo do banco, então entrou no caminho que já existia: `arquivo()` devolve o valor do
   `Dbq` (o aviso "sumiu do disco" e o `conector_aviso` do IDE alcançam o `.mdb`), e `para_o_app()`
   sobe o `Dbq` um nível igual ao do `sqlite:` — `dbq_subido` reescreve só o par `Dbq=` e deixa o
   resto da string como está. DSN e servidor não têm arquivo e não se mexem.
8. No IDE o braço novo é recusa com nome: o botão **gravar na origem** fica desligado com a dica
   "O conector odbc só lê o banco de fora: a escrita de volta ainda não foi entregue", e
   `gravar_na_origem` responde o mesmo se a origem mudar depois. A legenda do campo de origem passou a
   listar as quatro gramáticas e a falar de segredo em geral ("Segredo fica escrito como `%VAR%`"),
   em vez de só do token do REST. A recusa da escrita continua nomeando o que aceita:
   "só sqlite: recebe escrita por tabela".

   *Estado daquele momento*: a frase acima e a dica desligada duraram até a **Fase 42**, que entrega a
   escrita no ODBC pela chave primária que o catálogo do driver devolve. O que a 35 deixou de pé — o
   leitor nunca executar o SQL escrito na origem, e segredo só como `%VAR%` — continua valendo.

**Onde o plano desviou.** Duas coisas, ambas contra o meu plano inicial. (a) Eu ia escrever o
conector para "qualquer plataforma"; o `odbc-sys` não acha cabeçalho para linkar fora do Windows, então
a dependência virou de alvo e o `odbc()` ganhou um irmão `#[cfg(not(windows))]` que recusa com nome. A
gramática continua no `aether-core`, que é puro texto e vale em qualquer plataforma. (b) Eu ia provar o
reader com um teste de leitura de verdade no gate normal — e não dá: o gerenciador de ODBC só mostra
driver da mesma largura do processo, o IDE é 64 bits e nesta máquina o processo de 64 bits vê **um**
driver (SQL Server), sem servidor atrás. O processo de 32 bits vê dezessete (texto, Access, dBase,
Excel, Paradox, Oracle, SQL Server). O teste de leitura de verdade por isso só compila em
`target_pointer_width = "32"`; rodei `cargo test -p aether-data --target i686-pc-windows-msvc` para
prová-lo, e leu um CSV de verdade pelo driver texto (`campos=["id","nome"]`,
`linhas=[[Inteiro(1), Texto("Ana")], [Inteiro(2), Texto("Beto")]]`, célula vazia virando
`DataValue::Vazio`). **Nenhum banco vivo foi tocado**: o fixture é um CSV em diretório temporário e o
DSN fantasma não existe. Instalei o alvo `i686-pc-windows-msvc` só para isso; ele continua instalado.

**Entregável.** `aether-core` (variante `Odbc`, `fn odbc`, `senha_literal`, `dbq_de`, `dbq_subido`,
`identificador`/`eh_identificador_odbc` e `eh_selecao` parametrizada), `aether-data` (`odbc()` nas duas
larguras, o braço em `fonte()`, o teto de célula e o recuo da recusa de escrita) e `aether-ide` (braço
de recusa no botão e na legenda). O `codegen` não mudou: `para_o_app().escrever()` já cobria qualquer
variante, e o app gerado continua só de leitura.

Suites verdes: core 141, data 29, codegen 28 (+1 ignorado), IDE 74, runtime 117, designer 11,
inspector 6, widgets 15 — 421 passes. A sonda passa nos dois exemplos (`loja.aetherproj` com 0 achados
nas 10 ações). Sete mutações provaram-se uma a uma, cada uma morta por teste nomeado: `senha_literal`
nunca disparar cai `a_senha_do_odbc_fica_fora_do_manifesto`, tratar marcador como segredo cai o mesmo
teste, `arquivo()` sem o `Dbq` cai `o_odbc_guarda_a_conexao_do_driver_inteira`, `para_o_app` sem subir
o `Dbq` cai o mesmo, o identificador sem ponto cai `o_odbc_le_pelo_driver_e_recusa_escrita`,
`at(coluna, linha)` trocado cai `o_odbc_le_o_arquivo_que_o_driver_texto_traz` e
`fetch_with_truncation_check(false)` cai o mesmo.

**Nível de risco: Médio.** É leitura pura contra um driver de terceiros, e o que segura o risco é a
gramática já recusar escrita antes de o driver ser alcançado, a senha só como marcador, o teto de
célula com erro em vez de corte silencioso e a dependência de alvo. O risco que sobra é do lado do
autor: driver de 32 bits não é visto pelo IDE de 64 bits, e a mensagem do gerenciador ("Nome da fonte
de dados não encontrado") não explica isso — fica registrado aqui e no README. Fica para a Fase 36:
acessibilidade, empacotamento mobile, layout responsivo por flex, `onLongPress` no desktop, escrita de
volta em REST com a operação declarada no manifesto, escrita de volta no ODBC pela chave primária que o
próprio catálogo do driver devolve (`primary_keys()`), e a conferência na janela nativa das fases 30 a 35.

### Fase 36 — O driver de 32 bits deixa de ser invisível

**O que era.** A Fase 35 entregou a leitura por ODBC e deixou o risco escrito: "driver de 32 bits
não é visto pelo IDE de 64 bits, e a mensagem do gerenciador ('Nome da fonte de dados não
encontrado') não explica isso". Lido de perto, o risco tinha duas pontas — e a segunda era um
defeito meu.

**O defeito que apareceu lendo o meu próprio código.** `fonte()` chama `expandido()` **antes** de
chamar `odbc()`, então a string de conexão que chega ao reader já tem a senha de verdade dentro: um
`PWD=%SENHA_LOJA%` vira `PWD=segredo`. E a recusa da Fase 35 dizia `format!("não conectei em
«{conexao}»: {e}")` — ecoava a conexão inteira. O painel do IDE e a barra de status mostram esse
texto. Ou seja: a gramática que recusava `PWD=` literal para o manifesto, para o segredo não vazar,
era a mesma que vazava o segredo **expandido** na recusa. O invariante da Fase 23 estava quebrado no
caminho novo.

**O que foi feito.**

1. `nome_dizivel` decide o que da conexão pode ser dito em voz alta. Com `Driver=` presente, diz o
   nome do driver (nome de driver não é segredo). Sem `Driver=` mas com parâmetro (`=` ou `;`), não
   diz nada da conexão — o DSN mora junto do `PWD=` e não há como separar os dois com segurança.
   Sem parâmetro nenhum, a conexão é o nome de um DSN e pode ser dito. Quando nada é dizível, a
   recusa cai no nome da fonte, que o autor já sabia.
2. `driver_pedido` lê a chave `Driver=` case-insensitive (como o gerenciador lê) e aceita o valor
   entre chaves ou não; `Driver=` vazio é ruído do autor, não pedido.
3. O diagnóstico nomeia a largura. `largura()` é `cfg!(target_pointer_width)`, e a recusa passa a
   dizer "este processo é de 64 bits e vê N drivers: …" — a lista que o próprio gerenciador mostra
   para o processo, lida de `SQLDrivers`.
4. O registro diz o que está escondido. `drivers_da_outra_largura()` lê
   `HKLM\SOFTWARE\Wow6432Node\ODBC\ODBCINST.INI\ODBC Drivers`: o nó `Wow6432Node` é excluído do
   redirecionamento do WOW64, então o mesmo caminho é a lista da outra largura tanto para quem é de
   64 bits quanto para quem é de 32. `winreg` 0.5 entrou como dependência **de alvo**, junto do
   `odbc-api`. Best-effort nas duas listas: sem gerenciador ou sem registro não há diagnóstico, e a
   recusa vale mais que a falha ao diagnosticar.
5. `veredicto` dá nome ao caso do autor: driver visível; driver **instalado na outra largura**
   ("está instalado, mas na largura de 32 bits — driver de outra largura é invisível para um
   processo de 64 bits; precisa de um driver de 64 bits, e o painel da outra largura é o
   `SysWOW64\odbcad32.exe`"); driver que não está instalado em nenhuma das duas; ou conexão sem
   `Driver=` em que o que se pede é um DSN.
6. `enumera` corta a lista com teto de seis e conta o que sobrou — dezessete drivers não cabem num
   aviso, e um aviso que ninguém lê não resolve nada.
7. `veredicto` e `diagnostico` recebem a largura **por parâmetro**, não por `cfg`: a derivação de
   "a outra largura" é lógica sobre o parâmetro, então o lado de 32 bits se prova passando
   "32 bits" sem instalar nada.
8. No IDE, a legenda do campo de origem passou a dizer a regra antes de o autor errar: "No ODBC o
   driver tem que ser da mesma largura do processo do IDE: um driver de 32 bits é invisível para um
   IDE de 64 bits." A frase não fixa a largura — vale igual se o IDE um dia for de 32 bits.

**O que a recusa virou.** Medido nesta máquina, com um DSN que não existe:

```text
não conectei em «DSN_AETHER_QUE_NAO_EXISTE»: ODBC emitted an error calling 'SQLDriverConnect':
State: IM002, Native error: 0, Message: [Microsoft][ODBC Driver Manager] Nome da fonte de dados
não encontrado e nenhum driver padrão especificado — sem `Driver=` na conexão o que se pede é um
DSN, e um DSN só abre com driver da mesma largura deste processo (64 bits) — este processo é de
64 bits e vê 1 driver: SQL Server; na largura de 32 bits há 17 drivers instalados: Driver da
Microsoft para arquivos texto (*.txt; *.csv), Driver do Microsoft Access (*.mdb), Driver do
Microsoft dBase (*.dbf), Driver do Microsoft Excel(*.xls), Driver do Microsoft Paradox (*.db ),
Microsoft Access Driver (*.mdb) … e mais 11
```

Antes, a mesma falha dizia só "não conectei em «DSN_AETHER_QUE_NAO_EXISTE»: … Nome da fonte de
dados não encontrado". O Access não sumiu: está instalado, em 32 bits, e este processo é de 64. Os
nomes vêm do registro como estão — nesta máquina metade da lista está em português ("Driver do
Microsoft Access"), porque é assim que o componente foi instalado.

**Onde o plano desviou.** Duas. (a) Eu ia só melhorar a mensagem; lendo `fonte()` para isso,
encontrei o vazamento da senha expandida, e a fase virou conserto de defeito antes de ser melhoria
— o commit é `fix:`, não `feat:`. (b) `driver_pedido` corta o valor no próximo `;`. Uma string de
conexão com `;` **dentro** das chaves (`Driver={a;b}`) quebraria o pedido; não existe driver que se
escreva assim, e a varredura com pilha de chaves que evitaria o caso custava mais do que ele vale.

**Entregável.** `aether-data` (`largura`, `driver_pedido`, `nome_dizivel`, `drivers_visiveis`,
`drivers_da_outra_largura`, `enumera`, `veredicto`, `diagnostico`, a recusa da conexão reescrita e
`winreg` de alvo) e `aether-ide` (a legenda da origem). O `aether-core` não mudou: a gramática já
estava certa — o que estava errado era o que ela autorizava a dizer depois da expansão.

Suites verdes: core 141, data 36, codegen 28 (+1 ignorado), IDE 74, runtime 117, designer 11,
inspector 6, widgets 15 — 428 passes. Sete mutações provaram-se uma a uma, cada uma morta por teste
nomeado: a chave `Driver=` case-sensitive cai `o_driver_pedido_soi_so_o_driver`; `nome_dizivel`
ecoando a conexão cai `o_dizivel_da_conexao_deixa_a_senha_fora` **e** a recusa real
`a_recusa_do_odbc_nao_ecoa_a_senha_expandida`; `veredicto` sem a outra largura cai três de uma vez;
`diagnostico` derivando a outra largura errado cai `a_frase_do_diagnostico_diz_as_duas_larguras`;
`enumera` sem cortar cai `a_lista_longa_corta_com_contagem`; o registro lendo a largura deste
processo cai `o_diagnostico_usa_as_listas_de_verdade`; e a recusa ecoando a conexão expandida cai
`a_recusa_do_odbc_nao_ecoa_a_senha_expandida`. A primeira tentativa da mutação da chave `Driver=`
não contou como prova: ela quebrou a sintaxe (`error: unexpected token: ==`) e erro de compilação
não é teste vermelho — refeita como igualdade case-sensitive (`.eq`), morreu.

**Nível de risco: Baixo.** É texto de recusa e leitura de registro em modo somente leitura; nada
escreve no mundo externo e nada abre conexão que não fosse abrir. O que segura o risco é a regra
dura do `nome_dizivel` (com parâmetro, só o driver é dizível), o best-effort das duas listas e a
largura entrando por parâmetro. O risco que sobra é do autor, e agora ele tem nome: se o driver que
ele precisa só existe em 32 bits, o IDE de 64 bits nunca o verá — a recusa diz isso, e o caminho de
fora (um helper de 32 bits que o IDE chamaria) continua sem estar entregue. Fica para a Fase 37:
acessibilidade, empacotamento mobile, layout responsivo por flex, `onLongPress` no desktop, escrita
de volta em REST com a operação declarada no manifesto, escrita de volta no ODBC pela chave primária
que o próprio catálogo do driver devolve (`primary_keys()`), e a conferência na janela nativa das
fases 30 a 36.

### Fase 37 — Layout responsivo por flex

**O que era.** O backlog das fases 34 a 36 empurrava "layout responsivo por flex" para a frente.
Antes de escrever código, fui procurar o que já existia — e o que achei não foi uma funcionalidade
faltando, foi um contrato pendurado. `LayoutConstraints` serializa **quatorze** campos em todo
`.aether` gravado, e dez deles são a metade de distribuição (`min_width`, `min_height`, `max_width`,
`max_height`, `margin`, `padding`, `flex_direction`, `justify_content`, `align_items`, `gap`). Um
`git grep` no HEAD acha **dois leitores** dessa metade, e os dois são teste: `commands.rs:780`
escreve `gap` só para exercitar o round-trip do RON, e `tests.rs:177` confere que o default é zero.
Nenhum runtime, nenhum codegen, nenhum canvas e nenhum inspetor lia. Os `.padding` que aparecem em
`scene.rs` e `canvas.rs` são o `ResolvedStyle` da cascata de estilo — outro campo, com outro dono.

**A regra que a fase não pode quebrar.** Flex é opt-in. Ligá-lo em silêncio reescreveria a tela de
quem já a desenhou com coordenadas absolutas, e o README promete que o canvas é um preview de
design. Então `flex` cai em `false` com `#[serde(default)]`, o codegen só escreve `.layout(...)`
quando tem flex no nó ou no pai, e `apply_anchors` só pula o filho de container flex.

**O que foi feito.**

1. `aether-core`: `flex: bool` e `flex_grow: f32` entram em `LayoutConstraints`, ambos com
   `#[serde(default)]`. `flex_grow` existe porque `Percent` + `Stretch` + `justify_content` não
   preenchem a sobra do eixo principal — é o caso "logo fixo, título ocupa o resto" do Delphi.
2. `aether-runtime`: `Widget` ganha o campo `layout: LayoutConstraints` e o construtor
   `.layout(...)`, e o prelude passa a exportar `AlignItems`, `Dimension`, `FlexDirection`,
   `JustifyContent` e `LayoutConstraints` para o `ui.rs` gerado poder nomeá-los.
3. `layout.rs` é o coração. Sete traduções (`tamanho`, `limite`, `borda`, `preenchimento`, `direcao`,
   `justificacao`, `alinhamento`) levam o `Dimension`/`Edges`/enum do desenho para o vocabulário do
   Taffy, e `build` passa a ter três caminhos: o root mede **a janela**; o filho de container flex
   mede o pai pelas suas `Dimension`, com `min`/`max`, `margin` e `flex_grow`; o filho de container
   comum continua `Position::Absolute` cravado no `(x, y)` relativo ao pai. `padding`, direção,
   justificação, alinhamento e `gap` só entram no estilo com `flex` ligado.
4. `layout(root, area)` recebe a janela inteira e o root passa a medir `area` em vez do desenho — é
   isso que faz um `Percent(50)` valer metade da janela e não metade do documento. `gpu.rs` passa
   `client_rect()` e a sonda passa a sua `area`.
5. `apply_anchors` pula o filho cujo pai tem `flex`: âncora e flex são dois donos do mesmo
   retângulo, e quem é filho de container flex já saiu do Taffy resolvido.
6. `aether-codegen`: `write_widget` propaga `item` (o pai é container flex?) e `write_layout` emite
   `.layout(LayoutConstraints { …, ..LayoutConstraints::default() })` só com o que tem dono no
   runtime — `width`, `height`, `min_*`, `max_*`, `margin` e `flex_grow` quando o nó é item, e
   `flex`, direção, justificação, alinhamento, `padding` e `gap` quando o nó é container. Documento
   sem flex gera o mesmo `ui.rs` de antes.
7. No IDE, o inspetor ganha o bloco **Flex** em Geometria — caixa "ligado", combo **Sentido** e
   campo **Espaço** — com a dica no formato das âncoras ("Vale para o app em execução"). O canvas
   pinta um selo `flex` no canto do container que pediu, para o autor não ligar a chave e não ver
   nada acontecer.

**O erro que um teste achou, não a leitura.** `o_filho_em_percentual_medida_a_janela_e_nao_o_desenho`
estourou com `width: 18000.0` esperando `180.0`: o `Dimension::Percent` do desenho guarda 0 a 100
(`Percent(50.0)` é metade) e o `from_percent` do Taffy guarda fração, de 0 a 1. Sem a divisão por
100, um `Percent(50)` virava 5000% da janela. A correção está em `tamanho` e em `limite`, com o
descompasso escrito no comentário — porque a próxima pessoa a ler aqueles dois sítios vai achá-lo
errado de novo.

**Provas de mutação.** Nove mutações, uma a uma, cada uma com o backup fora do repositório e o
checksum conferido na restauração:

- tirar o pulo de âncora do filho de container flex → cai `a_ancora_nao_mexe_no_filho_de_container_flex`;
- tratar todo filho como item de flex → cai **seis**, incluindo as três que provam o caminho
  absoluto (`child_inside_container_uses_screen_coordinates`, `nested_child_offset_is_relative_to_parent`,
  `ancora_filha_segue_o_container_ancorado`) e `sem_flex_ligado_direcao_e_gap_nao_mexem_na_tela`;
- tirar a divisão por 100 → cai `o_filho_em_percentual_medida_a_janela_e_nao_o_desenho`;
- root medindo o desenho em vez da janela → cai `o_filho_em_percentual_medida_a_janela_e_nao_o_desenho`,
  `o_filho_com_largura_auto_esticna_no_container_em_coluna` e `o_documento_com_flex_reflui_com_a_janela`;
- codegen escrevendo `.layout` para quem não tem flex → cai `documento_sem_flex_nao_gera_ruido_de_layout`
  e `so_escreve_o_layout_que_tem_dono_no_runtime`;
- codegen não propagando o flex do pai para o filho → cai os dois testes de flex do codegen;
- `#[serde(default)]` fora de `flex` → cai **quatro**, entre eles `exemplo_loja_carrega_com_dados_e_cursores`
  e `exemplo_loja_passa_na_auditoria`, que carregam o `.aether` de verdade do repositório: o
  backward compat não protege uma string sintética, protege um artefato do repo;
- filho absoluto virando `Position::Relative` → cai `ancora_propaga_o_novo_tamanho_da_janela`;
- aparar o inset do filho absoluto na largura da janela → cai **só** `a_janela_menor_que_o_desenho_nao_move_quem_nao_pediu_flex`,
  o canto que os testes de âncora não cobriam (eles só usam janela igual e maior).

**A mutação que sobreviveu, e por quê.** Tirar a guarda `if widget.layout.flex` que envolve `padding`,
direção, justificação, alinhamento e `gap` **não derrubou nenhum teste**. Medido, não suposto: com o
Taffy 0.17 um container cujos filhos são todos `Position::Absolute` ignora as propriedades de flex —
direção, justificação e alinhamento não têm a quem se aplicar, `gap` não tem par, e o `padding` não
entra no contêiner de bloco dos filhos absolutos. A guarda hoje é intenção e proteção para o dia em
que isso mudar; `o_padding_de_um_container_sem_flex_nao_move_os_filhos` pina a metade observável
(um documento com `padding` declarado não move os filhos) e nada além disso.

**Onde a fase para de verdade.** O canvas do IDE **não** roda o flex: continua preview de design com
coordenadas absolutas, e a única mudança nele é o selo. Duas razões medidas. `Widget` não carrega
`ComponentId`, então devolver os rect do Taffy aos nós do documento exigiria ou colocar um id no
`Widget` — o que atravessa codegen, sonda, `gpu.rs` e `scene.rs` — ou duplicar a tradução
`Dimension`→Taffy no designer, criando uma segunda fonte da verdade para a mesma regra. As duas
custam mais do que vale antes da conferência na janela nativa. Fica registrado como pendência. O que
também não está no inspetor: `justify_content`, `align_items`, `min_*`, `max_*`, `margin` e
`flex_grow` — só se escrevem no `.aether`. O precedente é o próprio inspetor, que já mostra
`Largura`/`Altura` como campo só-leitura quando a dimensão não é `Px`.

**Suites.** core 142, data 36, codegen 31 (+1 ignorado), IDE 74, runtime 130, designer 11,
inspector 6, widgets 15 — **445 passes**, 0 falhas. Antes da fase eram 428; o ganho é core +1,
codegen +3 e runtime +13 (`layout` foi de 5 para 17 e `design` de 5 para 6). Os 117 testes que já
existiam no runtime continuaram verdes logo depois do refactor de `layout.rs`, **antes** de qualquer
teste novo existir — que é a prova de que o caminho absoluto não se mexeu.

**Nível de risco: Baixo.** Nada escreve no mundo externo e nada muda a tela de quem não pediu:
`flex` default `false` com `#[serde(default)]`, codegen sem flex sem ruído, `apply_anchors` pulando
só o filho de container flex. O risco que sobra é do autor e tem nome: quem ligar flex num container
perde as coordenadas absolutas dos filhos ali dentro — o `(x, y)` continua gravado no desenho, mas o
app em execução passa a ignorá-lo.

Fica para a Fase 38: acessibilidade (leitor de tela e ordem de Tab anunciada), empacotamento mobile
(Android/iOS), `onLongPress` no desktop, escrita de volta em REST com a operação declarada no
manifesto, escrita de volta no ODBC pela chave primária que o próprio catálogo do driver devolve
(`primary_keys()`), o flex no canvas do IDE e a conferência na janela nativa das fases 30 a 37.

### Fase 38 — O flex e a âncora resolvidos na prancheta do IDE

**O que era.** A Fase 37 parou no canvas e registrou por quê: `Widget` não carregava
`ComponentId`, então devolver os rect do Taffy aos nós do documento exigia colocar um id no
`Widget` (atravessando codegen, sonda, `gpu.rs` e `scene.rs`) ou duplicar a tradução
`Dimension`→Taffy no designer. Ficou como pendência e o autor continuou vendo no canvas as
coordenadas gravadas no arquivo: ligava `flex` no inspetor, nada se mexia na prancheta, e a tela
responsiva só aparecia depois de gerar e abrir o app.

**O que foi feito.**

1. `layout.rs` ganha **uma porta para a conta da janela**: `resolve_na_janela(root, area)` devolve
   `(Vec<RectF>, Vec<pais>)` e é o caminho do `gpu`, da sonda e da prancheta. Duas passadas de
   Taffy, porque âncora e flex pedem bases diferentes — as âncoras partem dos rects do documento
   (`area_do_desenho`: o retângulo do próprio root) e esticam até a janela; o flex precisa medir a
   janela para distribuir. Entre elas, a segunda passada recebe `base` com a caixa que a âncora
   esticou, para o container colado nas laterais distribuir os itens pela largura nova. Quem tem um
   antepassado direto de container flex fica com o rect do Taffy: `do_taffy[i] =
   flat[pai].layout.flex || do_taffy[pai]`, descendo pela árvore porque os absolutos dentro de um
   flex acompanham a caixa nova. Janela igual ao desenho é o caminho de uma passada só.
2. `Widget` ganha `id: ComponentId` com o construtor `.id(...)`, preenchido em `widget_do_componente`
   a partir do nó do documento. Widget de `ui.rs` gerado leva `SEM_ID = 0` — o contador do design
   começa em 1, então nunca colide.
3. `design.rs` exporta `retangulos_do_documento(doc, area) -> HashMap<ComponentId, RectF>`: é a
   ponte que o IDE chama, keyed por id porque nome de componente se repete de propósito no desenho
   (`Ok`, `Ok_copia`, `Ok_copia2`) — um mapa por nome entregaria a um rótulo o retângulo do irmão.
4. `aether-designer` **continua sem depender de `aether-runtime`**. O `draw` recebe
   `&dyn Fn(Vec2) -> HashMap<ComponentId, BoxF>`; quem liga a conta ao runtime é o IDE, em
   `chrome.rs`. Assim o designer não herda wgpu e a regra de layout não se duplica.
5. No canvas: uma **alça no canto inferior direito do form**, que só aparece quando o documento
   reage a janela (`reage_a_janela`: `flex` ou âncora em qualquer nó). Arrastar põe `previa` com a
   forma nova — px de tela divididos pelo zoom, snap de 8 px, clamp entre 120 e 2560 — e
   `Esc` volta ao arquivo. Em prévia, `Resolvido.tudo` faz cada nó ser pintado pelo rect do layout
   em vez do `(x, y)`; fora de prévia, só os filhos de container flex.
6. Em prévia a prancheta **para de escrever no desenho**: mover, esticar a alça do componente e
   soltar peça da paleta ficam bloqueados, porque ali o rect é consequência do layout e não
   intenção do autor — e o que se arrastaria seria um número que o arquivo não guarda. O hit-test, a
   seleção e o duplo clique que abre o handler batem onde o layout pintou. O chip da barra superior
   mostra a moldura em prévia com a dica do `Esc`. O documento não se mexe: `target_width` e
   `target_height` continuam os gravados.

**A âncora tinha parado de andar, e não foi a prancheta que descobriu — foi o teste.** Quando a
Fase 37 fez o root medir a janela, o `gpu` passou a chamar `layout(&root, client_rect)` e depois
`apply_anchors(&design, &pais, &flat, area)` com **esse mesmo** retângulo como base. A conta de
borda compara `design_pai` com `atual_pai`; sendo os dois a janela, o delta é zero e a função vira
identidade. Resultado: no app gerado, o flex acompanhava o redimensionamento e a barra com
left+right ficava quieta. `a_janela_estica_quem_tem_ancora_pela_conta_do_app` pina a conta inteira
pela porta do app, e a mutação de usar a área da janela como base do desenho cai nela.

**Um defeito que veio do primeiro commit do runtime.** O inset do node absoluto era
`widget.x - origem.0`, com `origem` sendo o canto do pai. Como o filho já nasce dentro do bloco de
posição do pai no Taffy, a subtração cancelava o deslocamento do container: o neto saía exatamente
no número gravado, como se ele fosse raiz. O canvas grava **local ao pai** — `insert_at` faz
`(pointer - parent.rect.min) / scale` e o arrasto limita contra `parent.size()` —, então as duas
telas divergiam pelo canto do container. `git log -S` mostra a subtração no `8750d57`, o commit que
nasceu o layout; o que a Fase 37 fez foi herdar o teste que assinava o valor errado — ele se chamava
`nested_child_offset_is_relative_to_parent` e afirmava `(100, 150)` para uma peça desenhada a
`(100, 150)` dentro de uma caixa em `(40, 40)`, ou seja, o nome prometia a relação ao pai e a
asserção registrava o resultado de anulá-la. Agora o teste se chama `neto_herda_o_canto_do_container`
e pede `(140, 190)`; o de âncora filha trabalha em coordenada local.

**Provas de mutação.** Uma a uma, cada uma com o teste que a matou nomeado — e o nome é sempre o do
teste que falhou na corrida, não o que pareceu cobertura:

- base das âncoras vindo da janela em vez do desenho (o caminho exato da Fase 37:
  `layout(root, area)` antes de `apply_anchors`) → caem `a_janela_estica_quem_tem_ancora_pela_conta_do_app`
  **e** `o_flex_de_um_container_aninhado_resolve_contra_a_janela`;
- segunda passada sem a caixa que a âncora esticou (`medir(root, area, None)`) → cai
  `o_flex_de_um_container_aninhado_resolve_contra_a_janela`;
- overlay `do_taffy` sem a herança (`flat[pai].layout.flex` sozinho, o antepassado ignorado) →
  **sobreviveu** a primeira tentativa: `absoluto_dentro_de_item_de_flex_acompanha_a_caixa_nova` roda
  com `area == desenho`, sai pelo retorno antecipado e nunca vê as duas passadas compositoram. O
  teste que a mata é `o_neto_absoluto_acompanha_a_caixa_que_o_flex_empurrou`, escrito depois de medir
  a sobrevivência — com a janela mais alta que o desenho é justamente onde a herança se paga;
- filho absoluto virando `Position::Relative` → caem `a_janela_estica_quem_tem_ancora_pela_conta_do_app`
  e `ancora_propaga_o_novo_tamanho_da_janela`;
- ponte keyed por nome em vez de id → cai `a_ponte_do_ide_devolve_o_rect_da_janela_keyed_por_id`
  (o documento tem dois rótulos `Marca` de propósito);
- retrato da janela caindo para a área do desenho em `retangulos_do_documento` → cai o mesmo teste,
  que é o único do repo passando janela maior que o desenho;
- `Resolvido.tudo = false` no canvas → cai `na_previa_o_aperta_bate_onde_o_layout_pintou`;
- portão de custo sempre aberto (pedir a conta em todo quadro) → caem
  `a_alca_nao_existe_onde_a_tela_e_toda_absoluta` **e** `arrastar_a_alca_do_canto_poe_a_prancheta_na_janela_nova`,
  que exige zero pedidos antes do arrasto;
- deixar de bloquear o arrasto em prévia → cai `na_previa_arrastar_um_componente_nao_reescreve_o_arquivo`;
- deixar de bloquear a paleta em prévia → cai `na_previa_a_paleta_nao_insere_no_arquivo`;
- alça sempre visível (sem `reage_a_janela`) → cai `a_alca_nao_existe_onde_a_tela_e_toda_absoluta`;
- `Esc` sem limpar `previa` → cai `arrastar_a_alca_do_canto_poe_a_prancheta_na_janela_nova`;
- arrasto da alça em px de tela sem dividir pelo zoom → cai `a_alca_arrasta_em_px_de_tela_e_grava_em_px_de_design`;
- alça que não solta no `button_released` → cai `na_previa_o_aperta_bate_onde_o_layout_pintou`;
- medir a tela **depois** de tratar o input (ordem dentro do `draw`) → cai
  `arrastar_a_alca_do_canto_poe_a_prancheta_na_janela_nova`, que é o borrachudo: a moldura precisa
  ser a forma nova no mesmo quadro em que os rect são pedidos.

Sobreviveu de propósito uma: o clamp `PREVIA_MAX` de 2560 px não tem teste. É cinto de segurança
contra uma moldura absurda arrastada para fora da tela, não uma regra de que alguém vá depender;
pinná-lo seria um teste do número, não do comportamento.

**O custo, medido.** A prancheta pintando a conta do app custa zero onde não há conta a fazer:
`precisa_de_conta` é `previa || tem_flex`, e um documento todo absoluto e sem âncora não dispara
nenhuma chamada da closure — provado por `a_alca_nao_existe_onde_a_tela_e_toda_absoluta`, que também
confere que a alça não aparece. O `doc.clone` que alimenta a closure só acontece quando
`precisa_de_conta`, porque o `draw` mexe no documento e a conta precisa de um retrato congelado dele.

**As suítes.** core 142, data 36, codegen 31 (+1 ignorado), IDE 74, runtime **137**, designer **20**,
inspector 6, widgets 15 — **461 passes**, 0 falhas. Antes da fase: 445. O ganho é runtime +7 —
`neto_herda_o_canto_do_container` (renomeado, com a asserção corrigida),
`a_janela_estica_quem_tem_ancora_pela_conta_do_app`,
`a_janela_do_tamanho_do_desenho_deixa_a_tela_no_desenho`,
`o_flex_de_um_container_aninhado_resolve_contra_a_janela`,
`absoluto_dentro_de_item_de_flex_acompanha_a_caixa_nova`,
`o_filho_flex_vence_a_propria_ancora_na_conta_do_app`, mais a ponte em `design.rs`
(`a_ponte_do_ide_devolve_o_rect_da_janela_keyed_por_id`) — e designer +9. Os seis testes novos do
canvas rodam a prancheta **em processo**, com
`egui::RawInput` e um relógio próprio: nenhum deles injeta tecla ou clique no sistema operacional e
nenhum abre janela — o que a regra da máquina proíbe é tocar o desktop do usuário, não o egui
dentro de `cargo test`. O relógio importa: o contador de clique do egui só olha o tempo
(`max_double_click_delay` 0,3 s, `triple` em 0,6 s) e não a distância, então dois apertos a 1/60 s
de diferença viram triplo clique e o duplo nunca dispara — os testes de dupla avançam o relógio 1 s.

**Nível de risco: Baixo, com um nome.** Nada escreve no mundo externo. Mas a correção do inset muda
o que um app **já gerado** desenha: quem tinha peça dentro de um container deslocado e compensou o
salto à mão (desenhando o filho na coordenada absoluta que o runtime devolvia) vai ver a peça descer
e andar para a direita pelo canto do container. Nenhum `.aether` do repositório paga esse preço — os
quatro documentos de exemplo têm `children` só no root, que está em `(0, 0)`, e por isso mesmo o
defeito sobreviveu desde o primeiro commit sem aparecer.

Fica para a Fase 39: acessibilidade (leitor de tela e ordem de Tab anunciada), empacotamento mobile
(Android/iOS), `onLongPress` no desktop, escrita de volta em REST com a operação declarada no
manifesto, escrita de volta no ODBC pela chave primária que o próprio catálogo do driver devolve
(`primary_keys()`), o helper de 32 bits para o IDE de 64 bits alcançar drivers de 32 bits, os campos
de distribuição que só se escrevem no `.aether` (`justify_content`, `align_items`, `min_*`, `max_*`,
`margin`, `flex_grow`) e a conferência na janela nativa das fases 30 a 38.

### Fase 39 — A tela se ouve: AccessKit no app, na prancheta e no inspetor

**O que era.** As fases anteriores desenharam, ligaram dados e rotearam telas sem nunca responder
a uma pergunta: o que ouve quem não vê a tela? Não havia nome acessível em lugar nenhum — o
`ComponentNode` não guardava um `AccessibleName`, o runtime não publicava árvore de
acessibilidade, a prancheta numerava o Tab por conta própria e o inspetor não dava ao autor nem um
campo onde escrever o nome. Uma janela egui tem leitor de tela de graça; um app Aether desenhado no
Aether não tinha nada.

**O que foi feito.**

1. `aether-core/src/acessibilidade.rs` nasce como **dono único** de três contas que três telas
   precisam concordar: o papel de cada componente (`papel_acessivel`), quem o Tab visita
   (`focavel_por_tab`) e a ordem do Tab sobre a árvore (`ordem_de_tab`, pré-ordem pulando o
   invisível), mais a **precedência do nome** — o que o autor escreve, a legenda do controle, o
   rótulo que vem antes na ordem do Tab, a dica, o nome do componente — exposta como
   `NomeA11y`/`nome_acessivel` para que inspetor e runtime refacam a mesma precedência sobre
   materials diferentes, um documento e um widget vivo. `tem_fala_propriia` e `empresta_o_rotulo`
   separam quem se chama pelo próprio texto de quem recebe o nome de fora; um `TextInput` chamado
   pelo nome do componente seria pior que mudo.
2. A tradução para a plataforma também mora no core: `papel_da_plataforma(AccessibleRole) ->
   accesskit::Role`. Uma linha, mas com dono — runtime e designer chamam a mesma função, então o
   botão da janela do app e o da prancheta do IDE têm o mesmo papel na árvore nativa. Por isso
   `accesskit` virou dependência de workspace e o core o usa; o designer **não** depende do runtime.
3. `aether-runtime/src/a11y.rs` monta a árvore do app. `itens(root, app)` percorre o `flatten` do
   layout e devolve por widget o papel, o nome, o valor vivo (o texto digitado, o número do slider,
   a linha marcada da caixa/lista), `marcado` para checkbox/rádio/switch, a casa no Tab e o total —
   quem está apagado **continua na árvore** com a fala de desabilitado, mas sai da contagem, porque
   o Tab não o visita. `arvore(...)` devolve o `TreeUpdate`: raiz `Window` com o título, um nó por
   widget com bounds do Taffy, `position_in_set`/`size_of_set`, `Toggled`, `Role::Label` levando o
   texto no **valor** como o AccessKit pede, e uma casa `Status` com `Live::Polite` para a mensagem
   que o handler escreve — sem isso, "pedido gravado" existe só no pixel.
4. `gpu.rs` é a ponte. `accesskit_winit::Adapter::with_direct_handlers` criado com a janela ainda
   **invisível** (`with_visible(false)` → adapter → `set_visible(true)`), `process_event` em todo
   `WindowEvent`, e a árvore publicada por `update_if_active` no fim de cada quadro desenhado — sem
   leitor de tela conectado a closure nem roda, então o custo é zero, não pequeno. Os handlers
   diretos (não o proxy do event loop) porque o laço do runner é genérico sobre um handler que não
   pode implementar `From<accesskit_winit::Event>`. `do_action` é no-op de propósito: quem move o
   foco é o teclado do próprio app, e a ativação pede a árvore na hora por um `AtomicBool` que o
   `falar_evento` lê, para o leitor não começar com uma janela sem filhos.
5. `probe.rs` ganhou `focado()`, `anuncio()`, `ordem_de_tab()`, `arvore()` e `tab(reverso)`: a sonda
   passa a responder, **em processo e sem janela**, o que o leitor diria de cada casa. Os eventos são
   chamadas de função dentro de `cargo test`, não injeção no sistema operacional.
6. `design.rs` leva `accessible_name` do documento para o widget (`w.accessible_name = ...`) e
   codegen escreve `.accessible_name("...")` **só** quando o autor escreveu — a mesma regra de
   ruído zero do `.layout(...)` de flex: `.aether` antigo gera o `ui.rs` idêntico de antes.
7. No inspetor, a aba Propriedades ganha a seção **acessibilidade**: **Nome para o leitor**
   editável (vazio = `None`, aparado), e duas linhas de leitura — "O leitor fala" com o nome e o
   papel, e "Ordem do Tab" com a casa e o total. Para isso `StyleHints` passou a carregar a raiz do
   documento: o rascunho isolado não sabe quem vem antes dele no Tab nem quantos têm casa, então
   `nome_na_tela`/`casa_na_tela` fazem a conta sobre a tela com o nó do rascunho no lugar do gravado.
8. Na prancheta, os badges do Tab passaram a vir de `ordem_de_tab` (antes havia uma cópia local da
   regra de foco) e o selo ganhou hover com a frase inteira — `Tab 2 de 4 — Salvar, botão`. A
   janela do IDE publica a mesma árvore que o app: um grupo `Prancheta — <tela>` com um nó por
   componente, papel, bounds, casa no Tab e o apagado marcado como desabilitado.
9. `aether_core::auditoria` ganhou o aviso `sem-nome-para-o-leitor`: componente que o Tab visita,
   não tem fala própria, não tem nome escrito e acaba falando o identificador do desenho. Rodado no
   `examples/loja`, o aviso achou dois de primeira (`Pedido · Quantidade` e `Pedido · Pedidos`) — os
   nomes foram escritos no desenho e a validação voltou a zerar, que é o caminho que a Fase 21
   estabeleceu para contraste: a ferramenta usa o próprio relatório para consertar o exemplo.

**Um defeito que a fase achou, não procurou.** O canvas numerava o Tab iterando os nós colocados com
uma cópia local do conjunto focável e **sem filtrar `node.visible`**: um componente escondido
continuava com círculo, e todas as casas depois dele subiam um. O app nunca focaria aquele número.
Não havia teste porque a asserção era a lista de tipos, não a ordem pintada. Agora o número é a
posição em `ordem_de_tab`, o invisível cai da conta e as duas pontas — prancheta e teclado —
leem o mesmo vetor.

**Provas de mutação.** Nove, cada uma com o teste que a matou nomeado na corrida:

- `empresta_o_rotulo` sem `TextInput` → caem `o_documento_empresta_o_rotulo_que_vem_antes_no_tab`,
  `o_rascunho_do_inspetor_responde_a_fala_e_a_casa_no_tab` **e** o aviso some de
  `um_controle_focavel_sem_fala_propria_precisa_de_nome` (o campo passa a não ter nome emprestado);
- `collect_ordem` ignorando o invisível → cai `a_ordem_do_tab_e_a_pintura_sem_quem_nao_recebe_foco`;
- auditoria sem o filtro de visibilidade → cai `o_apagado_nao_e_audita_do_tab`;
- auditoria sem a guarda de fala própria → caem `projeto_integro_nao_acha_nada` **e**
  `relatorio_texto_diz_o_que_faz_e_o_que_falta`, que é como se descobriu que um botão sem legenda no
  documento de teste fala o nome interno;
- `passo` contando quem não recebe Tab → caem **seis**, em três arquivos:
  `a_ordem_anunciada_e_a_mesma_do_tab_e_o_apagado_fora_da_contagem`,
  `o_anuncio_junta_nome_papel_casa_e_estado_vivo`,
  `a_arvore_da_plataforma_tem_uma_casa_por_widget_e_o_foco`,
  `a_ordem_do_app_e_a_ordem_que_a_prancheta_numero`,
  `o_apagado_continua_na_arvore_com_a_fala_de_esta_desabilitado` e
  `o_tab_percorre_a_tela_anunciando_cada_controle`;
- `casas_de_tab` voltando a contar os filhos diretos do root em vez da árvore → cai
  `as_casas_do_tab_na_prancheta_sao_as_do_teclado_do_app`, exatamente o caso do neto dentro de
  container e do invisível;
- codegen sem escrever `.accessible_name` → cai `o_nome_acessivel_vai_para_o_widget_so_quem_tem`;
- `widget_do_componente` descartando o nome do documento → caem
  `o_nome_acessivel_do_documento_chega_na_fala` e `o_widget_do_documento_carrega_o_nome_acessivel`;
- `nome_do_widget` ignorando o nome escrito → caem `o_campo_sem_nome_em_si_rouba_o_rotulo_de_antes`
  e `o_nome_acessivel_do_documento_chega_na_fala`.

**Sobreviveu de propósito uma, e tem nome.** A publicação da árvore no `gpu.rs` não tem teste:
`Adapter::update_if_active` só trabalha com um leitor de tela conectado, e conectar um seria tocar o
desktop do usuário — que é justamente o que a regra da máquina proíbe. O que se testa é a carga
dela: todo o `TreeUpdate` vem de `a11y::arvore`, e são seis testes em `a11y.rs` mais quatro na sonda
que pinam a árvore nó a nó. A ponte em si é conferida na janela nativa.

**As suítes.** core **152**, data 36, codegen **32** (+1 ignorado), IDE 74, runtime **150**,
designer **20**, inspector **8**, widgets 15 — **487 passes**, 0 falhas (eram 461). O salto é
runtime +13 (seis em `a11y.rs`, quatro na sonda, três na ponte de design), core +10, inspector +2,
codegen +1. `aether-valida` em `examples/loja` fecha com **0 achados**, agora incluindo o novo
código de aviso no inventário.

**Nível de risco: baixo, com uma contrapartida.** Nada escreve no mundo externo e nada muda a tela
de quem não pediu: `accessible_name` é `#[serde(default, skip_serializing_if)]`, então `.aether` e
`.aetherproj` antigos abrem, re-savam sem o campo — `documento_antigo_abre_sem_nome_acessivel` pina
isso — e geram o mesmo código de antes. A contrapartida é que a janela do app agora carrega um
adapter de acessibilidade: criado antes de a janela aparecer, e a árvore publicada por quadro só
quando um leitor pede. Fica pendente a conferência na janela nativa com o NVDA/讲述人 ligado, que
depende da tela estar livre.

**Fica para a Fase 40:** empacotamento mobile (Android/iOS), `onLongPress` no desktop, escrita de
volta em REST com a operação declarada no manifesto, escrita de volta no ODBC pela chave primária
que o catálogo do driver devolve (`primary_keys()`), o helper de 32 bits para o IDE de 64 bits
alcançar drivers de 32 bits, os campos de distribuição que só se escrevem no `.aether`
(`justify_content`, `align_items`, `min_*`, `max_*`, `margin`, `flex_grow`) no inspetor, um
`TabOrder` autoral como o do Delphi — hoje a ordem é a de pintura, e a conferência na janela nativa
das fases 30 a 39.

### Fase 40 — O autor escreve a distribuição e a ordem do Tab sem abrir o `.aether`

**O que era.** A Fase 39 deixou duas dívidas nomeadas. A primeira: o flex existia no documento e no
runtime, mas metade dos campos só se escrevia à mão no RON — `justify_content`, `align_items`,
`min_*`, `max_*`, `margin` e `flex_grow` não tinham campo no inspetor, então o autor ligava o flex e
não conseguia dizer *como* distribuir. A segunda: a ordem do Tab era a ordem de pintura. Quem
quisesse o botão de confirmar antes do campo de nome tinha de arrastar o componente na paleta ou
editar o arquivo — e no Delphi, berço deste IDE, `TabOrder` é propriedade, não consequência.

**O que foi feito.**

1. O inspetor ganha a distribuição inteira do container: **Distribui** (`justify_content`) e
   **Alinha** (`align_items`) como escolhas, **Espaço** (`gap`) em px, os quatro limites
   **Largura/Altura mínima/máxima** com seletor de modo (`auto` / px / `%`), **Margem** com os
   quatro lados escritos um por um (`c`/`b`/`d`/`e`) e **Cresce** (`flex_grow`, "da sobra do eixo").
   Tudo dentro de `draw_flex`/`draw_distribuicao`, e **só em quem aceita filhos** —
   `a_distribuicao_e_dos_filhos_de_quem_distribui` pina que um botão não tem o que distribuir.
2. Tirar um limite do `auto` não fecha a caixa: `semente` entra com a medida que o componente já
   tem (`Dimension::Px(v) => v`) e, quando a largura foi desenhada em `%` ou automática, com um piso
   que não esmaga (`160×32`, `×4`/`×6` para os tetos). É o motivo de `o_modo_do_limite_pega_a_medida_que_o_componente_tem`
   existir — trocar a semente por um número fixo derruba esse teste.
3. `tab_order: Option<i32>` nasce em `LayoutConstraints`, não em `ComponentNode`. O motivo é
   mecânico: `design.rs` faz `w.layout = node.layout.clone()`, então um campo no layout é **um campo,
   uma cópia** até o `Widget`; e como a prancheta, o teclado e o leitor de tela leem o mesmo vetor,
   não há segunda conta a refazer. `UpdateComponentCommand` fotografa o nó inteiro, então o undo do
   número vem de graça. O campo é `#[serde(default, skip_serializing_if = "Option::is_none")]` —
   `o_tab_order_nao_suja_o_documento_de_quem_nao_escreveu` exige RON byte-idêntico.
4. A regra mora num lugar só: `aether_core::ordem_por_tab_order(&[Option<i32>]) -> Vec<usize>`, com
   chave `(número escrito, não_escreveu, índice_de_pintura)`. O número é absoluto entre irmãos e só
   entre irmãos; quem não escreveu fica na casa em que foi desenhado; empate é decidido pela pintura.
   `filhos_na_ordem_do_tab` é a única leitura de filhos em `collect_ordem` **e** em `recolher`, que é
   de onde saem a casa no Tab e o rótulo emprestado — `o_rotulo_empresta_a_fala_na_ordem_escrita` é a
   prova de que inverter a ordem inverte a fala.
5. A auditoria ganhou `tab-order-duplicado`: dois componentes com o mesmo número na mesma caixa são
   ambiguidade do autor, não erro, então é aviso com os nomes e a frase diz que o Tab passa por eles
   na ordem de pintura.
6. No runtime, o conflito era de índice: **tudo** na cena, nos retângulos e em `inter.focused` é a
   ordem de pintura que `layout::flatten` produz. Renumerar o `flatten` quebraria o hit-test. Então
   `percurso_do_tab(root)` coleta cada componente com a **rota de casas** que ele ocupa dentro das
   caixas por onde passa e ordena por essa rota, devolvendo índices de pintura na ordem do autor.
   `interact::tab_focus` agora recebe `root` e percorre esses índices filtrando por
   `pode_interagir`, e `probe`/`gpu` passaram a chamar a mesma porta.
7. A árvore da plataforma continua filha da ordem de pintura — é o que o Win32/MSAA faz — e só
   `position_in_set`/`size_of_set` carregam a casa autoral. Para isso `a11y::itens` percorre na ordem
   escrita (para o `passo` e para o rótulo emprestado) e **depois** ordena a saída por
   `item.indice`, mantendo os nós vizinhos onde o AccessKit espera.
8. Codegen escreve `.tab_order(n)` **só** em quem numerou, ao lado da mesma regra de ruído zero de
   `.layout(...)` e `.accessible_name(...)`. No inspetor, a linha **TabOrder** fica abaixo da
   "Ordem do Tab" de leitura: **numerar** grava a casa de pintura (não move nada sozinho), o
   `DragValue` escreve 0–64, **auto** apaga a autoria e devolve a peça para onde foi desenhada.
9. `examples/loja/pedido.aether` passou a usar o campo: o `ListView` Pedidos levou `tab_order: 3` e
   foi para antes dos botões, que é o que um dedo faria. A validação do exemplo fecha com **0
   achados**, inclusive com o novo código de aviso no inventário.

**Um defeito que a fase achou, não procurou.** Os testes de interação do inspetor pintavam num
`screen_rect` de 1280×900. Quando a nova linha entrou, o painel passou a caber justo, e o egui
**constrangeu o `Area` para cima entre quadros**: o retângulo lido no paint N já não era o do paint
N+1, e um teste de distribuição passou a reclamar que "no centro" não tinha sido pintado. Não era o
controle — era a janela de teste. A altura do viewport de teste subiu para 1600 px, com a razão
escrita ao lado, e a asserção voltou a ler o quadro que pintou.

**Provas de mutação.** Oito, cada uma com o teste que a matou nomeado na corrida:

- chave de empate trocada em `ordem_por_tab_order` → cai `o_tab_order_autoral_muda_a_casa_entre_irmaos`;
- `percurso_do_tab` sem ordenar pelas rotas → cai `o_tab_order_do_design_manda_no_teclado`;
- `a11y::itens` voltando a iterar o `flatten` plano → cai `o_tab_order_do_documento_manda_no_teclado_e_na_fala`;
- codegen sem emitir `.tab_order` → cai `o_tab_order_vai_para_o_widget_so_quem_tem`;
- `numerar` gravando um número fixo em vez da casa de pintura → caem
  `o_inspetor_numerar_nao_move_nada_sozinho` **e** `escrever_o_tab_order_no_inspetor_move_o_teclado`;
- `semente` devolvendo piso em vez da medida do componente → cai
  `o_modo_do_limite_pega_a_medida_que_o_componente_tem`;
- `recolher` voltando a descer pelos filhos na ordem de pintura → cai
  `o_rotulo_empresta_a_fala_na_ordem_escrita`;
- `tab_orders_duplicados` esvaziado → cai `a_auditoria_ava_o_tab_order_repetido_na_caixa`.

**As suítes.** core **159**, data 36, codegen **33** (+1 ignorado), IDE 74, runtime **152**,
designer **21**, inspector **14**, widgets 15 — **504 passes**, 0 falhas (eram 487). O salto é
inspector +6 (quatro da distribuição, dois do TabOrder), core +7 (a regra, o rótulo emprestado, o
documento limpo e a auditoria), runtime +2, designer +1 (a prancheta numerando pelo campo), codegen +1.

**Nível de risco: baixo.** Um campo novo que não existia antes, ausente por padrão, com as três
garantias pinadas em teste: o `.aether` de quem não escreve nada é byte-idêntico, o `ui.rs` de quem
não escreve nada não ganha linha, e o Tab de quem não escreve nada anda pela ordem de pintura de
antes. A árvore AccessKit não muda de forma — muda de número. `cargo clippy` exigiu a vida de
`filhos_na_ordem_do_tab` elidida, que é o preço de escrever o retorno como `Vec<&'a ComponentNode>`.

**Fica para a Fase 41:** empacotamento mobile (Android/iOS), `onLongPress` no desktop, escrita de
volta em REST com a operação declarada no manifesto, escrita de volta no ODBC pela chave primária
que o catálogo do driver devolve (`primary_keys()`), o helper de 32 bits para o IDE de 64 bits
alcançar drivers de 32 bits, o **Padding** do layout — que hoje só se lê no resumo de estilo e só se escreve no
`.aether` —, a
`Switch` que falta na paleta de peças e a conferência na janela nativa com NVDA/讲述人 das fases
30 a 40, que depende da tela estar livre.

### Fase 41 — Escrita de volta em REST com a operação declarada no manifesto

**O que era.** Desde a Fase 22 a origem REST só lia: o conector abria `GET`, a fonte mostrava as linhas
e quem gravava de volta eram os duas fases de escrita — a 28 (CSV reescrito por cima) e a 34 (SQLite
reconciliado pela chave primária). Numa API não há tabela nem `UPDATE`: há um caminho e um verbo, e o
Aether não os adivinhava. O aperto na grade de REST devolvia um não sem saida, e o app gerado não tinha
para onde mandar uma linha.

**O que foi feito.**

1. `DataSource` ganha `escrita: Option<String>` no manifesto, com o texto exatamente como o campo mostra
   — `PUT https://api.acme.test/pedidos/{id}` — e `#[serde(default, skip_serializing_if =
   "Option::is_none")]`: um `.aetherproj` de antes reabre, re-sava e fica byte-idêntico
   (`a_fonte_sem_operacao_nao_escreve_a_chave`).
2. `aether-core/src/escrita.rs` é o **dono único da gramática e da conta do caminho**: `Verbo`
   (`POST`/`PUT`/`PATCH`/`DELETE` — sem `GET`, ler é o que a origem já faz), `Operacao { verbo, url }`,
   `analisar`, `escrever` (a forma canônica que volta para o manifesto e para o código), `marcadores`,
   `variaveis`, `url_resolvida`, `endereco`, `manda_corpo`, `pede_registro` e o `codifica` de peça de
   caminho. Cada recusa nomeia o que o autor escreveu: «GET» *"não escreve nada"*, `ftp://…` *"não é um
   endereço"*, `//` solto, `user:senha@` no acesso, `*P*`/`*N*` *"é da leitura"*, o `#` *"é do leitor"*,
   `{1id}` *"não é nome de coluna"*, e `PUT` na coleção *"não diz qual registro é"* — POST é o único verbo
   que não pede registro porque cria.
3. A ordem é segurança, não escolha: `endereco` expande o `%VAR%` do ambiente **antes** de qualquer célula
   entrar no endereço. Valor digitado com cara de variável é texto: `%PATH%` na linha vira `%25PATH%25` no
   caminho, senão quem escreve numa célula faz a API falar com o ambiente de quem clica
   (`celula_com_cara_de_variavel_nao_e_lida_como_variavel`).
4. A recusa mora na validação do projeto, onde o autor ainda vê o que escreveu: `DataSource::validate`
   lê `operacao()`, exige origem HTTP (*"não tem onde escrever"*) e exige coluna para cada `{campo}`
   (*"pede {cliente}, e a fonte não tem essa coluna"*). `aether_core::auditoria` ganhou
   `operacao-com-erro`, `operacao-sem-conector` e `operacao-sem-coluna` como bloqueiros e
   `operacao-sem-variavel` como aviso — o último nomeia o `%VAR%` que falta no ambiente **sem** imprimir
   valor nenhum.
5. `aether-data` é o dono do transporte: `prever`, `enviar` e a porta do código gerado `enviar_por`, com
   `Previa` (verbo, endereço como o autor escreveu, corpo compacto, **nomes** dos cabeçalhos) e `Envio`
   (verbo, código, corpo JSON aparado em 64 KiB) e `resumo()` para a barra. O corpo é a linha nos tipos
   dela, **sem as células vazias** — `null` apagaria coluna na API e `""` num inteiro daria erro de
   validação; `DELETE` é o verbo que não tem o que mandar; `Content-Type` só vai junto de corpo; o acesso
   vem da origem já expandida, herdado e não duplicado; a escrita não sai da casa da origem, senão o token
   dela iria para um servidor que o autor não escolheu; 5 s de conexão, 20 s de leitura, e a recusa da API
   volta com código e eco (`422` com "campo obrigatório" aparece na tela), sempre no endereço como foi
   escrito — o aperto pode falhar na frente de outra pessoa.
6. No painel **Fontes de dados**, a seção *operação de escrita* só existe em fonte com origem REST: campo
   monoespaçado com a dica `PATCH https://api/acme/pedidos/{id}`, Enter ou **declarar** grava a forma
   canônica no manifesto e **só leitura** apaga a chave (o CSV volta a ter o gravar por cima). A linha de
   estado mostra a pílula da operação, "linha entra em `id`" com as colunas que alimentam o caminho e
   "faltam no ambiente: …" na cor de aviso **antes** do aperto.
7. O aperto é linha por linha, como o `Post` do `TDataSource`: **mandar** na barra da linha (só aparece
   com operação declarada e a linha aberta) roda `prever` e abre o diálogo *Mandar para a API?* — verbo e
   endereço, corpo aparado em 320 caracteres, cabeçalhos por nome e a frase de que o `%VAR%` é lido do
   ambiente só na hora de mandar. A grade inteira continua recusada, agora com saida: *"a origem REST
   recebe a linha pelo botão «mandar» … — esta grade não vira uma fila de POSTs"*.
8. A linha que sai é a do cursor e a gravada, não o texto em edição: `DataSource::registro(linha)` no core
   e `Dataset::no_cursor()`/`registro(i)` no runtime nomeiam as células pelas colunas da fonte (fora da
   faixa é lista vazia, não pânico), e fechar a edição da fonte descarta o pedido pendente.
9. O app gerado: `src/data.rs` ganha `pub fn enviar_<fonte>(app: &App) -> Result<String, String>` para cada
   fonte que declara operação, chamando `aether_data::enviar_por(origem_do_app, "PUT …/{id}",
   &fonte.no_cursor())` e devolvendo `envio.resumo()`. O handler do autor é
   `crate::data::enviar_clientes(app)` — o `crate::` é obrigatório em edition 2024 para módulo irmão — e o
   runtime continua sem conhecer o crate de dados. Fonte sem `escrita` não ganha função nenhuma: o app de
   leitura sai exatamente como saía.

**Um defeito de teste, não de produto.** O servidor falso do IDE respondia assim que aceitava a conexão;
com `PUT` e corpo, o ` ureq` ainda estava escrevendo e o socket caía — um dos testes de aperto ficava
vermelho uma vez a cada três. O servidor passou a drenar o cabeçalho e o `Content-Length` anunciado (com
timeout de leitura de 5 s) antes de responder, e a flacidez sumiu: cinco corridas, cinco verdes.

**Provas de mutação.** Sete, cada uma com o teste que a matou nomeado na corrida:

- `endereco` mandando a linha antes do ambiente → cai `a_previsao_mostra_o_endereco_como_o_autor_escreveu`;
- célula vazia virando `null` no corpo → cai `a_preve_mostra_o_pedido_sem_tocar_na_rede`;
- guarda de mesma casa desligada → cai `a_escrita_nao_sai_da_casa_da_origem`;
- `DELETE` passando a mandar corpo → cai `apagar_manda_s_o_endereco`;
- prévia devolvendo o endereço expandido → cai `a_recusa_da_api_vem_com_codigo_e_motivo` (e os do IDE que
  exigem o `%VAR%` escrito na tela);
- código gerado apontando para a linha 0 em vez do cursor → cai `a_operacao_de_escrita_vira_um_enviar_no_app`;
- validação deixando `{campo}` sem coluna passar → cai `a_operacao_fora_do_lugar_recusa_a_geracao`.

**Armadilhas de ferramenta.** `cargo fmt` normaliza para LF o workspace inteiro em CRLF — os arquivos
tocados voltaram a CRLF depois do formatador, e a checagem é por contagem de `\r\n` igual à de `\n`.
`{id}` dentro de string de asserção precisa `{{id}}`. Uma origem com marcador de leitura (`…#itens`) não
pode ser interpolada no texto da operação — a regra do `#` recusa, e os testes de escrita usam endereço
limpo por isso. `let Some(Conector::Http { .. }) = plano else` não é padrão válido em let-else com `=`;
desdobra em `let Some(plano)` e `matches!` na linha de baixo.

**As suítes.** core **179** (+20: 12 da gramática em `escrita.rs`, 7 do manifesto/validação/registro, 1 da
auditoria), data **44** (+8), codegen **37** (+4, um deles o `cargo check --offline` do app gerado),
IDE **82** (+8), runtime **153** (+1), designer 21, inspector 14, widgets 15 — **545 passes**, 0 falhas
(eram 504). Os oito testes novos do painel e os oito do transporte sobem um servidor TCP local: nenhum
deles toca `examples/loja/dados/loja.db` nem endereço real. `aether-valida` fecha os dois exemplos com
**0 achados**.

**Nível de risco: baixo para quem não declara, e o aperto é todo ele confirmado.** Quem não escreve
`escrita` não ganha botão, não ganha função gerada e o manifesto continua byte-idêntico. O que muda de
comportamento é o diálogo: uma linha, com prévia antes de abrir a conexão, e o segredo nunca escrito em
lugar que a tela mostre. Conferência na janela nativa das fases 30 a 41 continua pendente de a tela estar
livre — a seção, o botão e o diálogo são código de pintura.

**Fica para a Fase 42:** empacotamento mobile (Android/iOS), `onLongPress` no desktop, escrita de volta no
ODBC pela chave primária que o catálogo do driver devolve (`primary_keys()`), o helper de 32 bits para o
IDE de 64 bits alcançar drivers de 32 bits, o **Padding** do layout — que hoje só se lê no resumo de estilo
e só se escreve no `.aether` —, a `Switch` que falta na paleta de peças, o `DELETE` guiado pelo inspetor
para o autor apagar a linha da API sem abrir a origem, e a conferência nativa com NVDA/讲述人.

### Fase 42 — Escrita de volta no ODBC pela chave primária do catálogo

**O que era.** A Fase 34 reconciliava a grade com uma tabela SQLite pela chave que o
`PRAGMA table_info` declarava. A Fase 35 abriu o ODBC e o deixou só ler: o botão
"gravar na origem" respondia *"odbc: é leitura — a escrita de volta num banco de fora ainda
não foi entregue"*, e a dica desligada dizia o mesmo. O motivo da recusa era verdadeiro em
34 e emprestado de 35: no SQLite o arquivo manda no esquema, num banco de fora quem sabe é
o driver.

**O que foi feito.**

1. A escrita de tabela saiu de `lib.rs` e virou `crates/aether-data/src/tabela.rs` (~1470
   linhas): o mesmo `esquema_de` → `chaves_da_fonte` → `planejar` → `sql_do` que a Fase 34
   deixou, agora com um `Dialeto::{Sqlite, Odbc}` que muda só como se escreve um nome — aspas
   no SQLite, nome nu no ODBC, porque colchete é entendido por Jet e SQL Server mas não pelo
   resto, e o `Conector` já restringiu o nome a letra, dígito, `_` e ponto. O
   despacho de `reconciliar` aceita `sqlite:arquivo.db#tabela` e `odbc:DSN#tabela` e recusa o
   resto com o nome na frase: *"tabela inteira recebe escrita por tabela — «{origem}» não é
   sqlite:arquivo.db#tabela nem odbc:DSN#tabela"*.
2. O esquema vem do catálogo, não de dicionário copiado pelo Aether: `esquema_odbc` chama
   `SQLColumns`, guarda nome + tipo declarado + `ordinal_position`, ordena pela posição, e
   depois chama `SQLPrimaryKeys` para marcar `chave = key_seq` na coluna que o driver
   apontar. Cada recusa nomeia a tabela e avisa que nada foi gravado — *"o driver não
   devolveu o catálogo das colunas de «{tabela}»: {e} — sem o tipo declarado de cada coluna
   o Aether não escreve"*, *"o catálogo do driver não conhece nenhuma coluna de
   «{tabela}»"*, e *"o catálogo diz que «{coluna}» é chave de «{tabela}» e ela não está entre
   as colunas que o driver devolveu"*. Driver que não responde catálogo é recusa, não chute
   de tipo por fora.
3. Nome de catálogo é texto que pode chegar torto. `nome_do_catalogo<const N>` devolve erro
   quando o UTF-8 não fecha — *"o catálogo do driver devolveu um nome de coluna torto em
   «{tabela}» — nada foi gravado"* — em vez de trocar por vazio em silêncio, e `tabela_bate`
   compara sem caixa (`DBO.Pedidos` e `dbo.pedidos` são a mesma tabela) porque o `Conector`
   guarda o texto do autor. `dividir_tabela` reparte `dbo.pedidos` em dono e tabela, e o
   filtro vazio é enviado como `%` — é assim que o SQL Server devolve a tabela.
4. As mesmas regras de chave dos dois lados, com a chave normalizada: uma coluna só,
   presente na fonte, sem repetição na grade — e `chave_celula` desfaz o que o banco escreve
   por fora da grade: o `-1`/`0` que o Access usa para SIM, o `" 00:00:00"` de meia-noite e o
   espaço que o `CHAR(10)` almofada. Sem isso toda linha existente seria também uma inserção
   e um delete, e o ensaio prometeria escrita que não existe.
5. Valor nunca é texto de SQL: `para_odbc` liga cada `Ligadura` a um parâmetro tipado
   (`IntoParameter`) e o nulo leva a afinidade da coluna — `None::<i64>`, `None::<f64>` ou
   `None::<String>` — para o driver não receber nulo sem tipo. A chave fica fora do `SET` e
   fora dos valores do `UPDATE`, e uma grade que só tem a coluna de chave não tem `UPDATE`
   nenhum a enviar.
6. Ou tudo ou nada, com estorno pedido a dedo: ODBC não tem `transaction()`, então
   `set_autocommit(false)` → aplicar → `commit`, e qualquer erro no meio faz `rollback` com a
   frase *"{erro} — nada foi gravado"*; se o estorno também falhar, a mensagem manda conferir a
   tabela. O ensaio percorre a mesma reconciliação e devolve a contagem sem tocar em nada —
   no SQLite ele continua abrindo o arquivo `READ_ONLY`. Fora do Windows o braço recusa com o
   mesmo nome que o leitor dá, depois de cortar a consulta torta.
7. O que está escrito na origem continua sendo sempre leitura: um `SELECT … WHERE` na origem
   é recusado antes de qualquer conexão — *"a origem «{consulta}» é uma consulta — o Aether só
   grava em tabela inteira"* — a gramática da Fase 35 segue cortando `DROP`/`UPDATE`/`INSERT`,
   e quem escreve é o reconciliador com o SQL que ele mesmo monta. Segredo continua `%VAR%`,
   aberto só na hora de conectar (Fases 36 e 41).
8. No IDE, `gravar_na_origem` despacha `Sqlite | Odbc => ensaiar_gravacao`, o botão acende em
   origem de tabela inteira com a dica nova, e `gravar_sqlite` virou `gravar_tabela` junto com
   a recusa antiga. O ligado/desligado do botão e o despacho consultam a mesma coisa
   (`consulta.contains(char::is_whitespace)`): não existe origem em que o botão acenda para o
   gravar recusar embaixo.

**O que esta máquina não provou.** A escrita feliz de caminho no ODBC não rodou contra banco
vivo aqui. O gerenciador de 64 bits só tem `SQL Server` e não há servidor a apontar; os
drivers de arquivo de 32 bits respondem `HYC00` a `SQLColumns` — é exatamente o que o teste
do catálogo verifica, recusa com nome e o CSV byte por byte igual — e o driver do Access não
cria um `.mdb` neste ambiente. Está provado o plano, as recusas, e que a escrita alcança o
gerenciador nomeando a conexão: o DSN fantasma volta com *"não conectei em
«DSN_AETHER_QUE_NAO_EXISTE»"* e sem abrir confirmação. A primeira escrita real deve acontecer
num DSN que o autor possa restaurar.

**Provas de mutação.** Dezessete, cada uma com o teste que a matou nomeado na corrida:

- chave entrando no `SET` → cai `o_dialeto_muda_o_nome_e_nao_a_reconciliacao`;
- chave entrando nos valores do `UPDATE` → cai `o_plano_muda_insere_e_remove_pela_chave`;
- escrever linha que não mudou → cai `o_plano_muda_insere_e_remove_pela_chave`;
- comparar o texto cru da chave no `DELETE` e no mapa das linhas do banco (duas mutações) →
  caem `a_chave_almofadada_do_char_nao_vira_linha_nova`;
- `-1` do Access deixando de ser lido como SIM e data com meia-noite virando outro dia (duas)
  → caem `o_formato_do_banco_nao_vira_escrita`;
- nulo perdendo a afinidade da coluna nos três braços → cai `a_ligadura_leva_o_tipo_do_vazio`;
- chave composta deixando de ser recusa → cai `a_chave_unicas_do_catalogo_manda`;
- chave repetida na fonte deixando de ser recusa → cai
  `linha_sem_chave_e_chave_repetida_recusam_antes_de_ler`;
- despacho aceitando conector que não é tabela → cai `a_origem_que_nao_e_tabela_recusa_por_nome`;
- consulta no ODBC passando pelo caminho de tabela → cai
  `a_consulta_no_odbc_recusa_antes_de_falar_com_o_driver`;
- `tem_set` virando verdade constante → cai `a_grade_so_com_a_chave_nao_tem_update`;
- filtro do catálogo passando a exigir a caixa do autor e nome indecodável virando vazio
  (duas) → caem `o_nome_que_o_driver_devolve_manda_no_filtro`;
- `dbo.pedidos` trocando as partes de papel → cai `o_nome_da_tabela_se_divide_como_o_catalogo_ped`;
- ensaio escrevendo no banco → cai `tests::o_ensaio_conta_o_que_a_escrita_faria_sem_tocar_no_banco`.

Depois da última mutação o arquivo voltou ao hash da linha de base e a suíte inteira ficou
verde — a corrida não aceita contagem de testes como substituto: o que vale é o teste nomeado
morrer.

**Armadilhas de ferramenta.** A árvore `.rs` deste repositório está em LF e os `.md`/`.html`
em CRLF (medido: `tabela.rs` com 0 `\r\n` e 1469 `\n`) — a âncora de mutação montada com
`\r\n` batia zero vezes até trocar para `\n`. Um padrão de 4 espaços é substring do mesmo
padrão com 8, e a âncora do `ensaio` casou duas vezes até ganhar quebra de linha na frente.
`odbc_api::parameter::VarCharArray<N>` é `VarChar<[u8; N]>` com `new(&[u8])` e `const NULL`,
então dá para fabricar a linha do catálogo num teste sem driver nenhum — é assim que
`o_nome_que_o_driver_devolve_manda_no_filtro` existe. `.or(Ok(String::new()))` num
`Result<_, Utf8Error>` não infere (E0283); precisa de `.or(Ok::<String,
std::str::Utf8Error>(String::new()))`. E o veredicto de um mutante não pode ser "apareceu a
palavra error": `error: test failed, to rerun pass` vem junto com teste vermelho — a checagem
passou a ser a existência da linha `test result:`.

**As suítes.** aether-data **58** (+14, todos em `tabela::testes`; no i686 o crate fecha em
**60**, onde acendem os dois testes gated por 32 bits — um deles o catálogo pedido ao
Microsoft Text Driver real). core 179, codegen 37 (+1 ignorado), designer 21, IDE 82,
inspector 14, runtime 153, widgets 15 — **559 passes**, 0 falhas (eram 545). Nenhum teste
escreveu em `examples/loja/dados/loja.db` nem chamou endereço real; o caminho ODBC desta
máquina para em DSN fantasma ou em driver de arquivo.

**Nível de risco: médio, e o risco é o de sempre escrever num banco que não é um arquivo
meu.** O que baixa: só tabela inteira, chave única declarada pelo driver, tipo declarado pelo
driver, valor como parâmetro, transação com estorno, ensaio antes de tudo e confirmação
quando há remoção — e o texto da origem continua incapaz de escrever. O que sobe: o caminho
feliz não foi andado aqui, e um driver que devolve `SQLPrimaryKeys` numa ordem diferente do
`SQLColumns` só aparece no primeiro banco de verdade.

**Fica para a Fase 43:** empacotamento mobile (Android/iOS), `onLongPress` no desktop, o
helper de 32 bits para o IDE de 64 bits alcançar drivers de 32 bits — que hoje só escrevem no
binário de 32 bits —, o **Padding** do layout no inspetor, a `Switch` que falta na paleta de
peças, o `DELETE` guiado pelo inspetor para o autor apagar a linha da API sem abrir a origem,
e a conferência nativa com NVDA/讲述人, que continua devendo desde as fases 30 a 42.

### Fase 43 — O buscador de ações: um dono só para cada nome

A fase não saiu da lista acima: saiu de quem usa o app.

**O que era.** *"as ações não consigo identificar como chegou naquilo... tem que ter um buscador
e um criador de funções... tá bem torto na parte de código"*. No repositório a reclamação tinha
endereço. A conta do nome estava escrita à mão em três lugares do gerador que não se falavam —
`write_events` decidia a chamada no `ui.rs`, `handler_for_event` recalculava para o editor abrir
a função certa, `collect_stubs` decidia o que ia para `handlers.rs` — e o inspetor tinha uma
**quarta** conta própria (`handler_name` chamado direto na aba Eventos), que mostrava ao autor um
nome que o gerador podia não escrever. Juntado com as outras tortas: renomear o botão "Salvar" no
inspetor soltava em silêncio um corpo escrito atrás de `salvar_on_click`; um vínculo `RustCode`
do modelo antigo ocupava uma linha de ação que nunca rodaria e ninguém dizia isso; as funções
entravam no `handlers.rs` sem dizer quem as chama; e para saber "o que este botão faz" era
preciso abrir o código e caçar texto. Não havia índice, busca nem criador.

**O que foi feito.**

1. `crates/aether-codegen/src/acoes.rs` (~930 linhas) é o **dono do nome**:
   `nome_do_evento(node, evento, prefix) -> (funcao, batizada, codigo_solto)`. `write_events`,
   `handler_for_event` e `collect_stubs` agora chamam só essa função — a conta foi tirada dos três
   lugares e as três variantes do vínculo (`CallFunction` batiza, `RustCode` devolve o nome
   derivado **mais** o texto solto, `SetProperty`/sem vínculo derivam) moram numa `match` só.
   O mesmo módulo anda a árvore com o **mesmo** mapa da geração: `acoes(doc)` usa
   `prefix_map_with`, então duas telas com botão "Entrar" continuam saindo como
   `entrar_on_click` e `entrar_on_click_2` no índice e no `ui.rs` (`duas_telas_com_o_mesmo_botao_tem_funcoes_diferentes_no_indice`), e
   `acoes_do_projeto` faz o cruzamento multi-tela com `project_names`. Evento fora de
   `RUNTIME_EVENTS` não entra; vínculo sem nada atrás — `!batizada && codigo_solto.is_none() &&
   nav.is_none() && cursor.is_none()` — também não, porque é o `SetProperty` que a geração
   descarta (`botao_sem_vinculo_nao_e_acao_declarada`).
2. `Acao::origem()` é `Pedido · Salvar [onClick]` e `Acao::resumo()` é a ordem em que roda —
   `→ salvar_pedido · fonte itens: próximo · vai para Cardapio (trocar)`. As duas frases são a
   moeda do resto do app: o índice, a busca, o cabeçalho do stub e a auditoria falam com elas.
   `Acao::defeito(no_arquivo, corpo_escrito)` confessa a torta em três tons: código solto →
   *"nada roda: o vínculo é código solto e a geração só chama nome de função"*; batizada sem
   função no arquivo → *"a função batizada não existe no handlers.rs"*; derivada **só quando há
   corpo escrito** → *"nome derivado do componente: renomear ou colar deixa esta função órfã"*.
   Perder um stub vazio ao renomear não custa nada ao autor; perder um corpo escrito custa — é
   por isso que a derivada muda de veredito conforme o arquivo.
3. A outra metade do cruzamento lê o arquivo: `funcoes_do_arquivo(fonte)` devolve nome, linha e
   se o corpo ainda é placeholder, com `saldo_de_chaves` contando chaves **fora** de string e de
   comentário — `"{ }"` dentro de um `app.message` não fecha função nenhuma
   (`le_funcao_com_chave_dentro_de_texto_sem_fechar_antes_da_hora`,
   `comentario_e_aspa_simples_nao_confundem_a_conta`) — e `corpo_e_placeholder` chama de stub o corpo que só tem
   linha em branco, `//`, `app.message(…)` e `}` (`corpo_escrito_deixa_de_ser_stub`). Dali sai o
   `Indice`, com `sem_funcao`, `orfas`, `stubs` e `nao_rodam`, mais `estado`, `defeito`,
   `linha_de`, `quem_chama` e `contagem()` — os três números do cabeçalho: ações, batizadas, tortas.
4. **Escrever só quando o autor manda.** `congelar_nomes(doc, fonte)` devolve os amarres que
   valem a pena: um nome derivado cujo corpo já foi escrito vira `CallFunction(nome)` — o corpo
   ganha nome antes de o nome derivado desaparecer (`congelar_vira_callfunction_so_a_funcao_com_corpo`).
   `codigo_solto_nao_e_congelado_em_silencio` garante que um texto solto nunca é tratado como
   função por engano. `renomear_no_arquivo` recusa antes de tocar em qualquer coisa —
   *"a função precisa de um nome"*, *"nome de função Rust é «{alvo}» — «{para}» tem acento,
   espaço ou maiúscula"*, *"não há função «{de}» no handlers.rs"*, *"já existe uma função
   «{alvo}» no handlers.rs"*, *"«{de}» aparece {n} vezes no arquivo — renomeie uma por uma"* —
   e troca só a declaração, nunca o corpo. `sugestao(componente, evento, tomadas)`
   usa o mesmo `unique_snake` da geração, então o nome sugerido nunca colide com um tomado
   (`sugestao_de_nome_evita_tomadas_e_sai_identificador_valido`).
5. `handlers.rs` passou a responder *"como cheguei aqui"* sozinho: `generate`, `handlers_source`,
   `generate_project` e os dois `merge_handlers` recebem `origens_por_funcao(&acoes(…))` e escrevem
   `/// chamado por: Tela · Um [onClick]` em cima de cada stub novo — e o
   `o_stub_gerado_diz_quem_o_chama` exige a mesma linha depois do merge, que é onde o corpo do
   autor é preservado. A origem vem do índice, então o cabeçalho não pode discordar da chamada.
6. A janela **"Ações do app"** (`crates/aether-ide/src/panels/acoes.rs`, ~1371 linhas), aberta pelo
   menu Projeto, pela barra de atalhos do designer e por um botão da aba Eventos do inspetor. Em cima: os três chips
   (`N ações`, `N batizadas`, e `N ações tortas` só quando há torta, com a dica *"nada roda, ou o
   corpo escrito está fora do caminho"*). Uma busca só — `bate` atravessa `origem()`, `resumo()`
   e o defeito de uma vez — mais o recorte `todas / tortas / batizadas / derivadas`. O corpo
   agrupa por tela, e cada linha diz `!`/`●`/`○` na cor do tom, a origem, o resumo monoespaçado
   (ACENTO quando é batizada) e a chip `torta` cujo hover é a frase do defeito. À direita, a
   ação disponível depende do estado da linha: `virar função` (código solto, levando o corpo no
   formulário *"Criar com o código"*), `criar {função}` (batizada ausente no arquivo,
   *"Criar e amarrar"*), `gerar stub`, `renomear`/`batizar`, `no código`, `ir à tela`,
   `no desenho` — o último porque *o componente é quem segura o vínculo*. Embaixo, o lado do
   arquivo: `Funções do handlers.rs` com `linha:nome`, quem chama, as chips `stub` e `órfã`, e o
   mesmo renomeador (`Renomear e repontar`). A leitura do arquivo é throttled por quadro
   (`acoes_refresh = quadro + 24`) para não abrir o disco a cada `on_page`, e `Reler o índice`
   força na hora.
7. **Renomear nunca solta um corpo.** `acoes_renomear` troca a declaração no arquivo e
   `reponte_funcao` reescreve todo `CallFunction` antigo em **todas** as telas do projeto
   (`renomeia_vinculos`), tudo dentro do histórico — desfazer desfaz os dois lados. No inspetor,
   `aplica_inspetor` detecta `atual.name != node.name` e chama
   `fixar_nomes_no_rascunho(&mut node)` **antes** de `congelar_acoes()`. Isso é o bug real que o
   `renomear_no_inspetor_fixa_o_nome_antes_de_trocar_a_etiqueta` pegou no primeiro
   `cargo test`: congelar escrevia no documento e o rascunho pré-congelamento era reaplicado por
   cima, deixando `SetProperty(ComponentId(22), "text", String("x"))` no lugar do
   `CallFunction` recém-batizado. Botão vazio não ganha vínculo inventado
   (`renomear_um_botao_vazio_nao_inventa_vinculo`), tela guardada amarra no histórico dela e não
   no disco (`tela_guardada_amarra_no_historico_dela_e_a_de_disco_nao`).
8. A quarta conta foi desligada sem dar ao inspetor um segundo dono: `eventos_nominados(doc)`
   devolve `EventoNominado { id, evento, funcao, batizada, mudo }` para **todo** evento do
   runtime do componente, inclusive o que ninguém amarrou — o nome derivado existe antes de
   existir vínculo (`o_inspetor_recebe_nome_ate_de_evento_sem_vinculo`) — e `mudo` marca o
   `SetProperty` que não viaja nem mexe em cursor. O IDE faz a ponte com
   `panels::acoes::nomes_para_inspetor` (`aether-inspector` continua sem depender de
   `aether-codegen`), e `origem_do_handler` pinta o nome na cor da origem: batizada em ACENTO
   (*"nome batizado por você: renomear o componente não mexe nele"*), derivada em MUTED (*"nome
   derivado do componente e do evento: renomear ou colar muda este nome"*), código solto em
   `panel::BAD` (*"código solto do modelo antigo não roda: vire função na janela Ações do app"*)
   e, no vínculo mudo, a honesta **"nenhuma função"** (*"este vínculo só ajusta o desenho —
   nenhum código roda nele"*). A lista de eventos disponíveis mostra o nome que o `ui.rs` vai
   escrever, o aviso de evento derivado aparece no hover, e `Buscar ações deste componente` abre a
   janela com a busca já escrita. `indice_e_inspetor_nao_discordam_do_ui_rs` fecha a conta: cada
   linha do índice está no inspetor com o mesmo nome e aparece como `crate::handlers::{funcao}`
   no `ui_source` gerado.
9. A auditoria ganhou as duas confissões que faltavam — `acao-codigo-solto`
   (*"«{código}» não roda — crie a função e aponte o vínculo para ela"*) e
   `acao-propriedade-fora-do-runtime` (*"o runtime não aplica escrita de propriedade: nada
   acontece — faça isso na função"*), ambas `Gravidade::Aviso` para continuar gerando
   (`codigo_solto_confessa_que_nao_roda`, `escrever_propriedade_viva_tambem_confessa`) — e o
   rótulo de destino saiu de `auditoria.rs` e virou dono único em `NavTarget`: `rotulo()`
   (`Cardapio (trocar)`), `resumo()` (`vai para Cardapio (trocar)`) e `modo_rotulo()` para o
   seletor do inspetor. Auditoria, índice de ações e painel de navegação copiam daqui; a
   duplicata PT-BR que existia em `rotulo_do_nav` morreu.

**O que doeu.** O teste acusou vermelho várias vezes antes de a fase fechar e, fora o item 7 —
que era produto errado —, todas as outras eram expectativa errada sobre o que o gerador escreve.
São essas as que valiam o tempo de brigar com o assert. O primeiro
`app.message("…")` no fixture não é corpo escrito: `corpo_e_placeholder` o conta como
placeholder, então `defeito()` devolve `None` e `congelar_nomes` pula a linha; o fixture virou
`app.pede_confirmacao();`. O `ui.rs` escreve `.on_click(crate::handlers::nome)` **sem parênteses**
quando o vínculo não tem destino nem cursor e só escreve a closure com `(app);` quando tem — as
duas formas contêm `crate::handlers::nome`, e é nessa âncora que o índice jura concordar com a
geração. Dentro do closure `ui.push_id` do inspetor, `draft` segura `&mut self.draft`, então
qualquer método `&self` é E0502: o `nomes` da linha é um `Vec` filtrado e clonado, não um
`self.nomes_com_este_id()`. No egui headless o primeiro `ctx.run` não pinta nada — os testes novos
esquentam com `let _ = pintar(...)` antes de assertar texto, e a linha da janela é pintada como
`"→ salvar_pedido"`, não `"salvar_pedido"`. E o Container raiz "Raiz" **também** tem uma
linha de `onClick`: procurar por `evento == "onClick"` acha a raiz antes do botão, então as
buscas vão por par `(id, evento)`. Clippy pediu `std::slice::from_ref` no lugar de dois
`.clone()` virando slice, e `if ui.button(…).clicked() && let Some(form) = …` em vez de dois `if`.

**As suítes.** aether-codegen **58** (+21: 20 em `acoes::testes` e
`o_stub_gerado_diz_quem_o_chama`), core **181** (+2), IDE **93** (+11, `panels::acoes::testes`),
inspector **15** (+1), data 58, designer 21, runtime 153, widgets 15 — **594 passes**, 0 falhas
(eram 559), mais o contrato `--ignored` de 2 desenhos que continuam passando pela sonda e os
dois apps gerados compilando. Quatro mutantes cortados por teste nomeado: trocar `!f.stub` por
`true` em `estado`, inverter a guarda `corpo_escrito` em `defeito`, sumir com o filtro de
`nav.is_none() && cursor.is_none()` em `congelar` e ler `self.nomes` sem filtrar por id.
Nenhum teste teclou no sistema operacional, abriu janela do autor ou escreveu em
`examples/loja/dados/loja.db` — o md5 do banco é o mesmo da Fase 42.

**Nível de risco: baixo, e o risco é mexer na autoridade de um nome.** Nada de novo toca disco
fora do `handlers.rs` que o IDE já escrevia com permissão, nada conecta em banco nem endpoint. O
que baixa: o nome é uma conta só, lida por gerador, índice, inspetor e stub; o renomeador recusa
antes de tocar e reponta dentro do histórico; o freeze acontece no rascunho antes da transação.
O que sobe: `congelar_nomes` escreve `CallFunction` num documento que o autor não pediu para
mudar — por isso só faz isso em nome com corpo escrito, e por isso o `desfazer` precisa continuar
cobrindo o passo; e `funcoes_do_arquivo` é parser de raiz balanceada, não o rustc — um corpo com
`#[cfg]`, `macro_rules!` ou `impl` na frente do `fn` ainda é lido como função do arquivo, o que é
conservador na direção certa (marca como existente, não inventa órfã).

**Fica para a Fase 44:** empacotamento mobile (Android/iOS), `onLongPress` no desktop — que hoje
não entra no índice porque não entra no `ui.rs`, e é assim que deve continuar até virar runtime —,
o helper de 32 bits para o IDE de 64 bits alcançar drivers de 32 bits, o **Padding** do layout no
inspetor, a `Switch` que falta na paleta de peças, o `DELETE` guiado pelo inspetor, buscar dentro
do corpo das funções (o índice de hoje busca nome e origem, não o texto do `handlers.rs`), e a
conferência nativa com NVDA/讲述人, que continua devendo desde as fases 30 a 43.

### Fase 44 — O índice lê o corpo: achar a função pelo que ela faz

A fase 43 terminou confessando esta linha: *"buscar dentro do corpo das funções (o índice de hoje
busca nome e origem, não o texto do `handlers.rs`)"*. Ela saiu daqui.

**O que era.** Depois do buscador, a janela respondia "que função este evento chama" e "quem chama
esta função". continuava sem responder as duas perguntas que vêm depois: **"o que esta função
faz?"** e **"onde no projeto se mexe no campo `cliente`?"**. contava "não foi escrito" mas não dizia o que foi. A segunda porque a busca única da
janela olhava `origem()`, `resumo()` e o defeito: corpo não entrava, então caçar `pedido` exigia
abrir o código. No `handlers.rs` de verdade do app da loja há **29 funções e 2 têm corpo escrito**
— `pedidos_on_change` e `fornecedor_on_change`, lendo `app.fonte("pedido")`,
`fonte.texto("cliente")`, `fonte.posicao()` — e nenhuma dessas palavras era achável pela janela.

**O que foi feito.**

1. `Funcao` deixou de ser um par `(nome, linha)` e virou `(nome, linha, fim, stub, prosa)`.
   `funcoes_do_arquivo` agora tem **duas passadas**: a primeira colhe, de cada `pub fn`, a faixa de
   linhas `linha..=fim` e o texto cru do corpo; a segunda interpreta, porque "quem é função irmã"
   só pode ser respondido depois de conhecer todos os nomes do arquivo. `fim` é o que permite dizer
   a linha de um achado sem reler o arquivo.
2. `Prosa` é o corpo lido em cinco contas mais a mensagem: `fontes` (`app.fonte("pedido")`,
   `app.fonte_mut`), `le` (`fonte.texto("cliente")`, `app.text`, `app.value`, `app.checked`,
   `app.selected`, `app.state`), `escreve` (`set_text`, `set_value`, `set_checked`), `vai`
   (`app.goto("Confirmar")`, `app.push(…)`, e `app.back()` vira a palavra `voltar`) e `chama`
   (irmã chamada no corpo). `Prosa::rotulos()` fala nas **mesmas palavras do `Acao::resumo`** —
   `vai para «Confirmar»`, `vai para voltar` — para o autor não ter que aprender um vocabulário
   entre o desenho e o arquivo: é a frase do desenho aplicada ao texto do código.
3. Ler uma linha é um lexer pequeno e honesto: `sem_comentario` corta `//` de cauda e `/* … */`
   de bloco, mas não corta `http://` nem `\"` porque persegue as aspas; `argumento_texto` só
   devolve **literal** — `app.goto(destino)` com variável não inventa destino, fica de fora;
   `chamada_de_irma` reconhece `nome(app` e `crate::handlers::nome(app`, só aceita nomes
   declarados no arquivo e descarta a própria função, que não é informação. `app.message(&format!(…))`
   do `fornecedor_on_change` é contado como mensagem pela presença de `.message(`, não por literal.
4. `busca_no_corpo(fonte, alvo) -> Vec<Achado { funcao, linha, trecho }>` varre linha a linha,
   considera só o que cai dentro de uma faixa de corpo, ignora linha de declaração e linha que é
   só comentário, e compara por `normaliza` — minúsculo sem agudo e sem cedilha, que é o que faz
   quem digita `confirmacao` achar `"Confirmação do pedido"`. O `trecho` é a linha tal qual escrita
   no arquivo, aparada nos espaços: a janela mostra o código, não uma paráfrase.
5. `Indice::prosa_de(funcao)` é a ponte que a janela usa; o índice continua a única conta — o
   inspetor e o gerador não precisaram mudar uma linha.
6. A janela ganhou corpo sem ganhar campo. `bate` e `bate_nome` passaram a receber os achados,
   então a **busca única** agora atravessa tela, botão, evento, função, destino, defeito e corpo;
   o hint diz *"o que o corpo faz"*; o cabeçalho mostra a ficha `N linhas no corpo` quando a busca
   bateu lá; e a linha da função mostra o eco `:3  app.set_text("cliente", f.texto("no…` em
   monoespaçado com o hover listando todas as ocorrências — as fichas de prosa aparecem na linha
   só quando a busca veio do corpo, e o hover do nome sempre responde "o corpo: …". Um tecla
   recomputa os achados (`acoes_corpo_busca`); nos outros quadros vale o throttle de 24 do índice.

**O que doeu.** Dois asserts meus nasceram errados contra a verdade do arquivo: `cliente` está na
linha **3** do fixture, não na 4, e `fim` de `avisar` é **9**, não 10 — a faixa é
`linha..=fim` com `linha` na declaração. O `normaliza` saiu primeiro como `DE.find(ch)` indexando
`PARA.as_bytes()[i]`, que em string com acento é índice de byte (2× errado) e silenciosamente
devolveria `a` para `é`; virou posição de `char`. A primeira versão de `sem_comentario` só sabia
`//`, e o fixture com `/* app.goto("Rodape") */` provou que comentário de bloco conta igual — o
teste acusou antes de qualquer tela. E `busca_no_corpo` sobre a linha de declaração daria falso
"o corpo fala `pub`", o que é exatamente o tipo de ruído que fez a busca anterior ser evitada.

**As suítes.** aether-codegen **66** (+8 em `acoes::testes`: `prosa_diz_o_que_o_corpo_faz_em_vozes_do_autor`,
`stub_so_mostra_mensagem_e_nao_faz_nada`, `comentario_e_url_na_finge_prosa`,
`chamar_irma_aparece_e_a_propria_fica_de_fora`, `busca_no_corpo_da_a_linha_e_o_trecho_do_arquivo`,
`busca_no_corpo_nao_ped_acento_e_nao_le_fora_do_corpo`, `indice_empresta_a_prosa_de_cada_funcao` e
`prosa_no_handlers_rs_de_verdade_da_loja`, que lê o `handlers.rs` gerado do app da loja e jura as
29 funções, os 2 corpos escritos, o `cliente` na linha 99 e o `fornecedor_on_change` em
`110..=120` — passou de primeira, sem fixture),
IDE **94** (+1, `a_busca_puxa_a_linha_pelo_que_o_corpo_faz`), core 181, inspector 15, data 58,
designer 21, runtime 153, widgets 15 — **603 passes**, 0 falhas (eram 594), com `cargo fmt --check`
e `clippy -D warnings` verdes nos quatro gates. Quatro mutantes cortados por teste nomeado:
sumir com o `|| achados.iter().any(…)` do `bate` (morre no teste da janela), ler `/* … */` como
código (morre em `comentario_e_url_na_finge_prosa`), contar a linha de declaração como corpo
(morre em `busca_no_corpo_nao_ped_acento_e_nao_le_fora_do_corpo`) e deixar a função entrar na
própria lista de irmãs (morre em `chamar_irma_aparece_e_a_propria_fica_de_fora`). Nenhum teste
teclou no sistema operacional, abriu janela do autor ou escreveu em `examples/loja/dados/loja.db`
— o md5 continua `95105d97144513834a161f2ab34aed93`.

**O que isto não é.** `Prosa` não é análise de fluxo: `let f = app.fonte("pedido")` e
`app.set_text("cliente", f.texto("nome"))` viram duas fichas separadas, sem afirmar que uma vem da
outra, e o que o índice não conhece — `impl`, `macro_rules!`, laço, `?`, API nova do runtime — fica
silencioso. Conservador na direção certa: ele nunca diz que uma função faz algo que o texto não diz.

**Nível de risco: baixo, e o risco é o texto virar verdade.** Nada toca disco, nada conecta em
banco nem endpoint — `busca_no_corpo` é leitura de `String`. O que baixa: a busca única passa a
achar o que só existe no código, que é o caminho de volta para quem não lembra o nome. O que sobe:
as fichas dependem dos **nomes de método do runtime** (`fonte`, `set_text`, `goto`, `push`, `back`)
— renomear a API do `App` emudece a prosa sem quebrar teste nenhum do runtime, e o `fim` herdado
do parser de raiz balanceada continua sendo parser, não o rustc.

**Fica para a Fase 45:** empacotamento mobile (Android/iOS), `onLongPress` no desktop, o helper de
32 bits para o IDE de 64 bits alcançar drivers de 32 bits, o **Padding** do layout no inspetor, a
`Switch` que falta na paleta de peças, o `DELETE` guiado pelo inspetor, a conferência nativa com
NVDA/讲述人 que vem desde as fases 30 a 43, e três filhas diretas desta fase: clicar no eco e cair
na **linha** achada (o `jump_fn` de hoje só sabe saltar para a declaração), enxergar `fn` privado
e função dentro de `impl` (o parser só vê `pub fn` no topo), e dar código próprio na auditoria para
"a função batizada no desenho não lê nada no arquivo".

### Fase 45 — O eco é clicável e o índice lê o que foi escrito à mão

A Fase 44 deixou três confissões em aberto, e as três caíram nesta. A busca já dizia `:99
app.set_text("cliente", …)`, mas não levava ninguém até a linha 99; o `handlers.rs` já tinha
ajuda escrita à mão, e o índice era cego a ela; e renomear um nome trocava só a declaração — se
três corpos chamavam aquela função, o projeto parava de compilar pela janela de índice.

**O que era.** O salto do IDE sabia procurar `fn {nome}(` e nada além: a linha achada pela busca
era dita na tela mas era inatingível. `nome_da_declaracao` aceitava apenas `pub fn` no topo, então
o `fn prepara(app: &mut App)` que o autor escreve para não repetir cinco linhas — e o
`impl App { fn … }` — não existiam para o índice: não apareciam na lista, não eram buscáveis, e
`chama` nunca os nombrava. No arquivo gerado da loja o prejuízo era zero (29 funções, todas
`pub fn` livres), e é exatamente aí que o buraco morava: ele só aparecia no código que o IDE não
escreveu. `renomear_no_arquivo` comparava contagens de `fn nome(` no texto cru e trocava a
declaração; chamada nenhuma era repontada.

**O que foi feito.**

1. `nome_da_declaracao` devolve `(nome, publica)` e aceita `pub fn`, `pub(crate) fn` e o `fn`
   pelado. A visibilidade é um dado do autor, não uma peneira do índice: o que foi escrito à mão
   passa a existir para a busca.
2. `funcoes_do_arquivo` pré-calcula a profundidade de chaves antes de cada linha
   (`profundidades`) e marca `metodo` — indentação não diz nada, o saldo de chaves diz. `Funcao`
   ganha `publica`, `metodo`, `alcanca()` (o que o `ui.rs` gerado pode chamar) e `papel()`
   (`ajuda` / `método` / nada).
3. `cruzar` separa os dois mundos: `orfas`, `stubs` e `congelar_nomes` só olham handlers, porque
   "órfã" acusa o desenho de prometer algo que ninguém chama, e o desenho nunca chama uma ajuda.
   `Indice` ganha `ajudas` e `quem_chama_no_arquivo(nome)`, que responde "posso mexer nisto?" pelo
   que os corpos dizem.
4. A busca de corpo da Fase 44 herda os nomes novos: o mesmo `cliente` que achava o handler agora
   acha a ajuda que escreve nele, com a linha da ajuda no arquivo.
5. `renomear_no_arquivo` reponta a **declaração e as chamadas** no mesmo passo. `mascara_de_codigo`
   troca por `\u{1}` tudo que não é código — dentro de texto entre aspas, de caractere, e depois de
   `//` — e `troca_token` procura na máscara e corta na linha original, então
   `app.message("use prepara(app) antes")` e `// prepara(app) era o nome antigo` saem ilesos e
   `crate::handlers::prepara(app)` sai renomeada. A recusa de nome ambíguo passou a contar
   declarações verdadeiras em vez de contar subcadenas. `chamadas_no_arquivo` devolve as linhas e o
   IDE diz quantas chamadas foram junto com quantos vínculos.
6. No IDE: `jump_linha` + `abre_linha`, e a pintura do código resolve o alvo em
   `linha_alvo(texto, nome, linha)` — a linha dita vence o nome procurado. O eco da busca deixou de
   ser etiqueta e virou botão sem moldura; clicar nele abre `handlers.rs` focado e desce até a
   linha onde a palavra foi escrita. As linhas de função ganharam o chip `ajuda`/`método` com o
   hover de quem chama, o cabeçalho conta as ajudas, e `stub`/`órfã` só aparecem em handler.

**O que doeu.** A primeira prova de mutação do renomear **sobreviveu**: arrancar a máscara de
texto não mudou resultado nenhum, porque meu fixture citava `"prepara"` sem parêntese — a agulha
`prepara(` nunca bate na aspa. Refiz o fixture com `"use prepara(app) antes"` e com
`// prepara(app) era o nome antigo`, e aí a mutação morreu na asserção da string. Erro meu de
aritmética de novo: `linha_de("ajuda")` é 5, não 6, na fixture de cinco linhas. Um `Edit` ancorado
no meio de uma literal longa duplicou o fim do teste e só apareceu quando reli o arquivo — âncora
tem que cobrir o bloco inteiro. Clippy barrou um `format!` sem argumento no texto de hover. E o
`chamadas_no_arquivo` nasceu com um `let _ = nova;` para descartar a linha trocada, que sumiu quando
a função passou a pedir a contagem direto de `troca_token`.

**As suítes.** `aether-codegen` **69** (+3), `aether-ide` **98** (+4), `aether-core` 181,
`aether-inspector` 15, `aether-data` 58, `aether-designer` 21, `aether-runtime` 153,
`aether-widgets` 15 = **610 passes**, eram 603. Quatro mutações mortas, uma por função nova:
`orfas` voltando a contar ajuda quebra `ajuda_nao_fica_orfa_nem_conta_como_stub`; tirar a máscara
de texto/comentário quebra `renomear_troca_a_declaracao_e_as_chamadas_do_arquivo`; fixar
`metodo = false` quebra `o_indice_ve_a_ajuda_privada_e_o_metodo_de_impl`; inverter a prioridade de
`linha_alvo` quebra `a_linha_dita_manda_sobre_o_nome`. `bater_no_eco_abre_o_codigo_na_linha_achada`
pinta a janela, acha o retângulo do eco `:6` e aperta o mouse em cima — é a prova de que o eco é
botão, não cor. `examples/loja/dados/loja.db` continua `95105d97144513834a161f2ab34aed93`: nada foi
gravado em banco nem endpoint, e nada escreve no projeto gerado fora do buffer do autor.

**O que isto não é.** Não é análise de fluxo nem type-check: o saldo de chaves ignora texto,
caractere e comentário de linha, mas não persegue `/* … */` de várias linhas — bloco comentado com
chave desbalanceada pode deslocar a profundidade e trocar o rótulo de uma ajuda por handler. É
classificação de declaração, não de alcance: `fn` aninhado dentro de outro `fn` continua
pertencendo ao corpo de cima, e `pub use`/`macro_rules!` continuam invisíveis. Repontar chamadas é
nome + `(` fora de texto e comentário: um `prepara` usado como valor (`let f = prepara;`) não muda
e o `handlers.rs` é do autor para conferir antes de salvar.

**Nível de risco: médio-baixo.** O que sobe: renomear passou a tocar em mais linhas do arquivo do
autor — um token chamado em lugar que o parser não entendeu como código é uma edição indesejada, e
a máscara é a única barreira; por isso a operação recusa antes de tocar quando há mais de uma
declaração com o mesmo nome. O que baixa: o índice não chama mais ajuda de "órfã", e o clique no
eco encurta o caminho entre "a busca achou" e "estou olhando a linha". A conferência na janela
nativa continua devendo desde a Fase 30 — nenhuma tecla ou clique é injetado nesta máquina, e as
provas de UI desta fase são as do `egui::Context` headless.

**Fica para a Fase 46:** o `Padding` do layout no inspetor, a `Switch` na paleta, `onLongPress` no
desktop, o helper de 32 bits do ODBC, o `DELETE` guiado, o empacotamento mobile, a conferência
NVDA/讲述人, e três filhas desta: escrever o bloco de comentário no `saldo_de_chaves` para a
profundidade não errar em arquivo comentado, ofeecer "criar ajuda" quando a busca acha a palavra só
em comentário, e levar o clique do eco para as linhas da primeira aba (ações), que hoje só saltam
para a declaração.

### Fase 46 — A paleta diz o que existe, o padding tem campo e o dedo que fica é outro gesto

**O que era.** Três buracos do mesmo tipo: a janela prometia menos do que o motor faz. A paleta
tinha 13 peças para 15 componentes reais — `Switch` e `ScrollView` eram pintados pelo runtime
(`design.rs` constrói os dois), disparados pela interação, vestidos pelo estilo e gerados pelo
codegen, mas ninguém chegava neles arrastando: só quem escrevia o `.aether` na mão os conhecia. O
`Padding` do container aparecia no inspetor uma vez, no bloco "resolvido", como quatro números de
leitura — o campo que o Taffy já respeitava não tinha onde ser escrito. E `onLongPress` morava no
core como evento suportado do botão, ganhava o rótulo "Pressão longa" na aba de eventos, e estava
fora de `RUNTIME_EVENTS`, que é a lista única de onde codegen, auditoria e inspetor tiram a
mesma resposta: sem stub no `handlers.rs`, sem ligação no `ui.rs`, e com um aviso da auditoria
dizendo — corretamente — que a função nasce mas não roda.

**O que foi feito.**

1. `aether-widgets/src/definitions.rs` ganha **Interruptor** (Entrada, 160×28, `label` +
   `checked=false`) e **Caixa de rolagem** (Layout, 260×180, aceita filhos). As duas entradas vão
   para o **fim** da lista de propósito: os testes do canvas pegam `all_widget_defs()[0]`, `[1]` e
   `[2]` por posição, e inserir no meio reescreveria dez índices alheios sem ganho nenhum.
2. Teste de contrato `cada_peca_do_modelo_tem_lugar_na_paleta`: para cada um dos 15 componentes do
   modelo, exatamente um `WidgetDef` — nem ausente, nem duplicado — com nome e categoria. É o que
   impede a paleta de mentir de novo; `Custom` fica fora porque é nome livre do autor.
3. `aether-inspector`: linha **Padding** dentro do bloco Flex, quatro `DragValue` de 0 a 200 com a
   mesma notação `c/b/d/e` da Margem, e um hover que distingue os dois — "não confunda com a Margem
   de cima, que é o espaço do componente dentro do pai dele".
4. `aether-core`: `EVENT_ON_LONG_PRESS` entra em `RUNTIME_EVENTS`, e o doc-comment da lista é
   corrigido — ele dizia que os demais "ganham stub no `handlers.rs`", quando quem não está na lista
   não ganha stub nem ligação.
5. `aether-runtime`: `Widget::on_long_press`; `Interaction.pressed_at: Option<Instant>` marcado no
   `pointer_down`; `PRESSAO_LONGA = 0.5` (o meio segundo do Android e do Windows); a soltura do
   botão escolhe **um** evento — abaixo do limite `onClick`, no ou acima só `onLongPress`; e
   `Interaction::envelhecer_pressao(segundos)` para o teste envelhecer a marca em vez de dormir.
6. `aether-runtime/src/probe.rs`: `segurar(segundos)` e `pressionar_longo(widget)`, o gesto
   completo da sonda — `passear`, `pressionar`, passar do limite, `soltar`.
7. `aether-codegen`: `"onLongPress" => "on_long_press"` em `event_method`. Antes disso a função
   caía no `_ => "on_click"`, que é o tipo de engano que gera um app que compila fazendo outra
   coisa. Stub, ligação no `ui.rs`, nome do handler e o vínculo declarativo da prévia vieram de
   carona, porque todos leem a mesma `RUNTIME_EVENTS`.
8. `aether-core/src/auditoria.rs`: `toque_longo_ainda_so_avisa` vira **`toque_longo_roda`** e
   asserção o contrário — amarrar função no gesto não pode mais ser aviso de "não roda".

**O que doeu.**

- **Uma mutação sobreviveu e a causa foi medida.** O teste do padding escolhia o campo filtrando o
  texto pintado `c0.0` pela linha do rótulo "Padding". Trocar `top` por `bottom` morreu na hora,
  mas jogar o filtro de linha fora não derrubou nada: com a fixture da Fase 37 a caixa selecionada
  não tem pai flex, então **não existe Margem na tela** — o único `c0.0` já era o do padding, e o
  filtro era enfeite. A fixture nova, `caixa_no_meio`, é uma caixa flex dentro de outra caixa flex
  com `margin.top = 3.0` semeado: os dois campos da letra `c` pintam números diferentes, o teste
  exige que ambos estejam lá e que o clique não tenha mexido na margem. Filtro que não discrimina
  dois candidatos não prova escolha nenhuma.
- **Inverter três testes que guardavam a ausência** (`!first.contains("on_long_press")`,
  `handler_for_event(...,"onLongPress") == None`, o `expect` da auditoria) sem provar seria escrever
  o contrário por fé. Tiram o ramo `"onLongPress"` do `event_method` e cai o teste do `ui.rs`; tiram
  o evento de `RUNTIME_EVENTS` e caem quatro de uma vez.
- **Edit com âncora curta**: inserir um teste antes de `o_cursor_do_desenho_move_a_fonte_e_a_tela_acompanha`
  comeu a linha `let doc = tela_de(` — a mesma lição da Fase 45 sobre âncora cobrir o bloco inteiro,
  e a inspeção com `sed -n` achou o estrago antes do compilador reclamar. Sobrou também um
  `ui.labelled_by` solto de uma substituição mal-fechada, limpo em duas edições.

**As suítes.** core 181, data 58, designer 21, widgets 17 (+2), codegen 69 (mesma contagem, com
quatro asserções invertidas para o que passou a ser verdade), IDE 98,
inspector 16 (+1), runtime 155 (+2) — **615 passes**, 0 falhas. Sete mutações provadas uma a uma,
com backup fora do repositório e checksum conferido na restauração: lados trocados no padding,
padding ligado ao `margin`, gate do `if !flex` fora, limiar que nunca é atingido, `segurar` que não
envelhece nada, `event_method` sem o ramo novo, e o evento fora de `RUNTIME_EVENTS`. Os quatro
gates verdes (`fmt --check`, `check`, `test`, `clippy -D warnings`); o projeto gerado passa o
`cargo check` do teste ignorado, com `.on_long_press(crate::handlers::x_on_long_press)` ligado ao
stub que o `handlers.rs` ganhou; `aether-valida` verde em `examples/tela_demo.aether` e
`examples/loja/loja.aetherproj`; e o banco do exemplo intocado — `examples/loja/dados/loja.db` com
o mesmo `95105d97144513834a161f2ab34aed93` de antes da fase.

**O que isto não é.** A pressão longa é medida **na soltura**: a janela não tem timer, então o
handler roda quando o dedo sai, não no instante em que o meio segundo vira. Só o botão tem o gesto,
porque é o `supported_events_for` que decide — a lista nova não inventa evento para texto ou
caixa. O canvas do IDE continua sem rodar flex: quem editar o padding vê o efeito no app em
execução, não na prancheta. E o `Padding` do inspetor é o do **layout** (`node.layout.padding`); o
da cascata de estilo (`style.padding`, que a pintura respeita) continua sem campo próprio, no bloco
"resolvido".

**Nível de risco: médio-baixo.** O que sobe: `RUNTIME_EVENTS` é uma lista lida por codegen,
auditoria e inspetor ao mesmo tempo, então adicionar um evento fez **todo botão de todo projeto**
ganhar um stub `X_on_long_press` no `handlers.rs` — quem abrir um exemplo salvo vê o arquivo
crescer; e o clique que antes era sempre `onClick` agora depende de quanto tempo o mouse ficou
premido, o que é comportamento novo em tela que já existia. O que baixa: nada toca o mundo externo,
a paleta e o inspetor passaram a expor o que já estava implementado, e a escolha entre os dois
eventos é excludente por construção. A conferência na janela nativa continua devendo das Fases 30 a
46 — nenhum teclado ou clique é injetado nesta máquina e a tela não é capturada; as provas de UI
desta fase são as de `egui::Context` headless e as da sonda.

**Fica para a Fase 47:** o helper de 32 bits do ODBC, o `DELETE` guiado, o empacotamento mobile, a
conferência NVDA/讲述人, as três filhas da Fase 45 (comentário de bloco no `saldo_de_chaves`,
"criar ajuda" quando a busca acha a palavra só em comentário, clique do eco também na aba de ações),
e três novas desta: disparar a pressão longa com o dedo ainda em cima — o que pede um timer no
loop da janela; um selo visual do padding no canvas, como o selo `flex`; e o campo do `style.padding`
na aba de estilo, que hoje só se escreve por classe.

### Fase 47 — Várias telas dentro de um form: a página de abas do Delphi

**O que era.** O autor tinha N formulários e um roteador para saltar entre eles. O Delphi resolve o
outro caso — várias telas *dentro* de um form — com `TPageControl` + `TTabSheet`, e o Aether não
tinha nada: `ComponentType` parava em 15 peças, a tira de abas não existia no modelo, na pintura, na
prancheta nem no código gerado. Sem ela, um cadastro com «Dados / Itens / Anexo» vira três forms e
três botões, e o botão voltar do usuário sai da tela inteira em vez de voltar uma aba.

**O que foi feito.**

1. `aether-core/src/model.rs`: `PageControl` (o `TPageControl`) e `TabPage` (o `TTabSheet`) entram
   no modelo — 17 componentes, 17 lugares na paleta — com a regra do par numa linha,
   `aceita_como_filho(child) = self.is_page_control() == child.is_tab_page()`. As duas metades se
   definem juntas: fora do controle a folha não tem tira para virar, dentro do controle uma peça
   solta nunca apareceria na tela.
2. `aether-core/src/layout.rs` é o dono único da geometria: `ABA_ALTURA = 28.0`,
   `larguras_das_abas(&[rótulos], largura)` (5·8 + 24 por aba, cortadas na largura do controle) e
   `caixa_da_pagina(largura, altura, borda, escala) -> (dy, w, h)`. Runtime, sonda e prancheta tiram
   a tira daqui — três pinturas diferentes, uma conta.
3. `aether-widgets`: a paleta ganha **Página de abas** (Layout, 260×180) e **Aba** (Layout, com
   `caption`), e `create_node()` faz o controle nascer com `selected = 0` e **duas** folhas dentro,
   cada uma com a legenda e o rect que `caixa_da_pagina` dá — a tira tem o que mostrar no primeiro
   clique, e as outras o autor acrescenta soltando «Aba».
4. `aether-runtime`: `Widget::page_control` / `Widget::tab_page`, os dois `WidgetKind`, a tira
   desenhada em `scene.rs` e a **máscara**: `na_tela(widgets, app)` devolve um bool por índice e é
   lida pelo `hit_test`, pelo Tab, pela cena (o `walk` nem empurra quad, texto nem glifo) e pela
   árvore da plataforma. O que mora atrás de outra aba não é pintado, não recebe clique, não conta
   no Tab e sai da leitura como `Hidden`.
5. Teclado e fala em `aether-core/src/acessibilidade.rs`: o controle é **um** ponto de parada
   (`focavel_por_tab(PageControl)` verdadeiro, `TabPage` falso) com papel `TabList`, a folha é `Tab`;
   a legenda da tira vem de `caption`, com `text` e `label` atrás. No `gpu.rs`, Enter não é mais só
   `submit`: `interact::enter` vê o controle de abas e chama `virar_pagina_ao_lado`, que gira com
   wrap e dispara `onChange` — virar a página é ação do app, não detalhe de pintura. Na árvore
   AccessKit a folha da frente leva `Selected = true` e as outras `Selected = false`, porque
   `Selected` é valor nas duas direções.
6. `aether-codegen`: `WidgetKind::PageControl => "page_control"`, `TabPage => "tab_page"`,
   `.caption(...)` em cada folha e `.selected(casa)` com a casa **inteira** — o teste recusa
   `selected(1.0)` porque o runtime pede `usize`.
7. A porta do histórico: `AddComponentCommand` e `MoveComponentCommand` **recusam** o par errado em
   vez de consertar em silêncio, e o `to_ron()` depois da recusa é byte-idêntico ao antes — o arrasto
   não tem caminho de lado.
8. `aether-core/src/auditoria.rs`: `pagina-de-abas-com-peca-solta` e `aba-fora-da-pagina-de-abas`,
   os dois **Bloqueiro**, os dois apontando para o **filho** que está errado — quem salta do aviso
   tem de cair na peça errada, não no pai dela. É a rede para o `.aether` escrito à mão, que não
   passa por `commands.rs`.
9. `aether-widgets/src/ui.rs`: as duas peças recebem glifo próprio na paleta (`Icon::Tabs`,
   `Icon::TabSheet`) — o contrato `cada_componente_tem_o_seu_glifo` recusa duas peças com o mesmo
   desenho, e sem isso elas cairiam no `_ => Icon::Container` compartilhado.
10. A prancheta (`aether-designer/src/canvas.rs`): desenha a tira com a geometria do core e o zoom do
   canvas, o clique na casa grava `selected` **pelo histórico** (um aperto, um passo de desfazer;
   apertar a folha aberta não empurra nada), o arrasto solta peça que não é aba dentro da folha
   aberta — onde ela aparece — e aba solta sobre o conteúdo sobe até o controle, e a folha obedece o
   rect que o app devolve: `precisa_conta` agora inclui `tem_pagina_de_abas`, senão a prancheta
   desenharia a página no tamanho velho depois de o autor esticar o controle.

**O que doeu.**

- **O aperto que não existia.** O teste do clique na tira falhou acusando o código de produção, que
  estava certo: o `clicked()` do egui só nasce quando pressão e soltura caem **em quadros
  diferentes** — no mesmo quadro a área vê só a soltura. Era a mesma razão que já obrigava o helper
  `dupla` do harness a espalhar os eventos; a lição é que o gesto sintético precisa de um quadro por
  estado, e o `clicar` do harness agora existe para ninguém descobrir isso de novo.
- **O aviso apontava para o pai.** A regra nova escrevia `componente: rotulo_do_componente(node)`, e
  o teste que pedia o nome do botão («Solto») recebeu «Painel». Não era asserção errada: saltar do
  aviso para o controle não mostra nada, porque o controle não tem o problema — quem tem é o filho
  que não deveria estar ali.
- **`is_selected` é tri-estado, `is_hidden` é bandeira.** accesskit 0.17 dá `Option<bool>` para um e
  `bool` para o outro; `assert!(!node.is_selected())` não compila. A assimetria virou comentário no
  teste, porque é o tipo de detalhe que se esquece e se readivinha.
- **Oito argumentos num `walk`.** A máscara entrou como parâmetro novo da travessia de `scene.rs` e
  `clippy -D warnings` barrou a função. Em vez de `#[allow]`, os quatro leitores fixos (`rects`,
  `app`, `inter`, `na_tela`) viraram `Caminhada<'a>` — a assinatura caiu de oito para cinco e o
  `clip`, que muda a cada nó, ficou solto.
- **Um `mutable` e um argumento morto**: o `controle` do teste novo nunca era mutado, e
  `virar_pagina_ao_lado(reverse = true)` não tinha tecla nesta fase — o parâmetro ficou porque o
  Ctrl+Tab da lista de pendências é ele, e a Fase 48 passou `true` de verdade.
- **A colisão não era de texto, era de contrato.** Enquanto a fase abria, a `main` recebeu outra
  linha de trabalho (ícones por componente e os painéis de código da IDE). O rebase passou limpo —
  nenhum conflito — e mesmo assim o workspace quebrou: `component_icon` tem um `_ => Icon::Container`
  no fim, e os dois tipos novos caíram nele, violando o teste contrato que a outra linha escrevera.
  Nenhum dos dois lados tocou a mesma linha; o que conflitou foi a **premissa** de um (`cada peça da
  paleta tem glifo único`) com a novidade do outro. A lição é que adicionar componente ao modelo tem
  um pedágio espalhado — paleta, auditoria, inspetor, codegen, glifo — e a rede que cobra isso é o
  `cargo test --workspace` depois do merge, não o `git status` limpo.

**As suítes.** Na fase: core 186 (+5), data 58, designer 26 (+5), widgets 18 (+1), codegen 70 (+1),
IDE 98, inspector 16, runtime 161 (+6) — **633 passes**, 0 falhas (eram 615). Depois do rebase sobre a
main que trouxe os painéis de código e os glifos: core 186, data 58, designer 26, widgets 19,
codegen 73, IDE 112, inspector 18, runtime 161 — **653 passes**, 0 falhas, com os quatro gates
verdes nessa árvore. Os quatro gates verdes.
Mutação provada uma a uma: tirar o gate de casa repetida do clique cai
`clicar_na_tira_da_prancheta_grava_a_pagina_aberta`; desligar o bloco inteiro cai o mesmo teste pelo
outro lado; soltar o `aceita_como_filho` no destino do arrasto cai
`soltar_sobre_a_pagina_de_abas_escolhe_a_caixa_certa` («o controle continua aceitando só as duas
folhas»); trocar o redirecionamento para a folha aberta cai a mesma teste pelo botão que ia para trás
da caixa. No runtime, quebrar a cláusula da aba ativa em `na_tela` derrubou cinco dos seis testes
novos — hit-test, Tab, cena, árvore e sonda —, que é o que se espera de uma máscara lida por quatro
superfícies. `aether-valida` fecha com 0 achados nos dois exemplos e
`examples/loja/dados/loja.db` continua `95105d97144513834a161f2ab34aed93`; nenhuma tecla foi
injetada no sistema operacional e a tela não foi capturada — os gestos novos são `egui::RawInput` e
sonda em processo.

**O que isto não é.** Na época: não havia tecla para **voltar** a aba (`virar_pagina_ao_lado`
aceitava `reverse` e ninguém passava `true`), e a tira não reordenava as folhas por arrasto na
prancheta — as duas coisas chegaram na Fase 48. Continua sem aba com ícone, nem
`TabWidth` fixa, nem abas que caibam em várias linhas quando o controle é estreito — a largura
excedente é cortada, como no Delphi antigo. E a prancheta pinta a tira para o autor saber onde
clicar; o desenho da folha continua sendo o retângulo que o app devolve, não uma segunda janela.

**Nível de risco: médio.** O que sobe: `enter()` substituiu `submit()` no caminho da tecla Enter em
todo widget, então a tecla passou a ter um ramo novo antes do antigo — um `TextInput` focado ainda
sai pelo `submit`, pinado pelo teste de submissão; `na_tela` é chamada no caminho de pintura e no de
hit, e um índice errado ali esconde conteúdo que o autor jura ter desenhado; e a paleta passou de 15
para 17 peças, número que o contrato `cada_peca_do_modelo_tem_lugar_na_paleta` e o README agora
carregam. O que baixa: nenhum `.aether` antigo ganha folha nem aba sozinha — os tipos novos são
ausentes por padrão, o `selected` só existe em quem tem `PageControl`, e o código gerado de um
documento sem abas sai byte-idêntico. A conferência na janela nativa continua devendo das Fases 30 a
47 — a tira desenhada, o clique na aba e o NVDA/讲述人 lendo «conjunto de abas / aba» são os três
itens novos dessa dívida.

**Fica para a Fase 48:** Ctrl+Tab e Shift+Ctrl+Tab virando aba para trás e a reordenação das folhas
por arrasto na tira — **os dois saíram na Fase 48**; o ícone e a largura fixa de aba desceram para a
49, e o que já estava carregado: o helper ODBC de
32 bits, o `DELETE` guiado, o empacotamento mobile, o comentário de bloco no `saldo_de_chaves`,
«criar ajuda» quando a palavra só aparece em comentário, o clique do eco também na aba de ações,
disparar a pressão longa com o dedo ainda em cima, o selo visual do padding no canvas e o campo do
`style.padding` na aba de estilo.

### Fase 48 — A tira se percorre e se reordena: Ctrl+Tab no app, a folha arrastada na prancheta

A Fase 47 deixou a página de abas com duas mãos faltando: sem tecla para voltar a folha, e sem como
trocar a ordem delas desenhando. As duas saem aqui, cada uma no lado onde o Delphi as tem — o
Ctrl+Tab é do app, o arrasto da tira é do autor.

1. `aether-runtime/src/interact.rs`: **um lugar só decide a tecla**, `tecla_tab(inter, root, app,
   ctrl, shift)`, porque ela tem dois donos. Com Ctrl e o controle de abas focado é da tira
   (`virar_pagina_ao_lado` com o `reverse`); em qualquer outro caso é do foco (`tab_focus`). A
   decisão única existe para a janela e a sonda não divergirem — duas bocas decidindo por conta
   própria é como um `Ctrl+Tab` engole um `Tab` normal.
2. `gpu.rs` chama `tecla_tab` com o `self.ctrl` que a janela já media, e `probe.rs` ganha
   `ctrl_tab(reverso)` com o `tab(reverso)` passando a chamar a mesma função por dentro: o caminho
   testado é o caminho executado.
3. A fixture do teste novo tem **três** folhas. Com duas, virar para trás e para a frente dão o
   mesmo número, e a mutação «`shift` perdido» sobreviveu verde — filtro que não discrimina dois
   candidatos não prova escolha nenhuma.
4. `aether-designer/src/canvas.rs`: `AbaArrastada { casa, folha }` mora **fora** do `Gesture` — este
   escreve retângulo no arquivo e nada tem com a sequência das folhas. O `drag_started` da tira é
   decidido antes do da geometria e o bloqueia (`self.aba_arrastada.is_none()`), então um aperto faz
   uma coisa só.
5. A casa **pegada** vem do `press_origin`, não do ponteiro do quadro: o egui só entrega
   `drag_started` depois que a mão andou, e contar a posição atual acusaria a folha errada — ou
   nenhuma. A casa de **destino** é a da soltura; soltar fora da tira não tem destino, não reordena
   e não empurra histórico.
6. A ordem nova sai por `CompositeCommand("Reordenar aba")` com `MoveComponentCommand(folha,
   Some(casa), destino)` e, se a folha arrastada era a aberta, `ChangePropertyCommand(casa,
   "selected", destino)` atrás: a frente é contada por casa, então ela acompanha a folha. Um arrasto
   é **um** `Ctrl+Z`, que devolve a ordem e a página aberta juntas.
7. `caixas_da_tira(rotulos, rect, escala)` e `rótulos_do_controle(node)` são o dono único das caixas
   da tira — a contagem do aperta, a do arrasto e a pintura percorrem o mesmo mapa, no zoom da
   prancheta. O feedback do arrasto é pintado em `draw`, não em `draw_widget`: aquele vê o estado do
   autor, este é puro e compartilhado com a prévia e os testes de pintura.

**O que doeu.**

- **A mutação que não doeu é o teste que não prova.** `virar_pagina_ao_lado(..., shift)` trocado por
  `false` deixou a suíte verde com duas folhas; a terceira folha (e o `Some(2)` esperado no wrap para
  trás) é o que deu dente ao pino.
- **`drag_started` chega tarde.** O primeiro rascunho contava a casa pelo ponteiro atual: três testes
  vermelhos de uma vez, e dois sintomas da mesma causa — a ordem não mudava *e* o arrasto empurrava
  um passo de geometria no histórico, porque sem o estado da tira a geometria agarrava o controle no
  mesmo aperto. Uma linha (`press_origin` + o guard no bloco de geometria) fechou os dois.
- **Zoom que re-centra.** O teste em `zoom 2.0` falhava mudo porque a moldura não fica onde o zoom 1
  a pôs: com 720 px de form o `form.min.x` cai de 420 para 240, e os pontos do rascunho caíam fora do
  controle. Escolher ponto que cai em casa *diferente* nas duas contas é o que faz o teste pegar a
  escala, não o acaso.
- **Clippy é gate, não enfeite.** O `tecla_tab` tinha um `if` dentro de `if let`; `cargo test` verde,
  `cargo clippy --all-targets -- -D warnings` vermelho (`collapsible_if`). Deixou de ser let-chain
  aninhada na hora.

**As suítes.** runtime 163 (+2), designer 35 (+9) — **664 passes**, 0 falhas (eram 653), os quatro
gates verdes. Dez mutações sobre as linhas novas, nove pegas: o `selected` companheiro, o destino
trocado pela origem, a escala em cada um dos dois lados do arrasto, o guard da geometria, a seleção
ao pegar a folha, o `cancel_gesture`, o gate `de != para` e a escrita em prévia. A que sobreviveu é
trocar `drag_stopped()` por `button_released(Primary)` — não faz diferença porque quem guarda o gesto
é o `take()` do estado, e está escrito como fato, não como defeito. `aether-valida` fecha com 0
achados nos dois exemplos, `examples/loja/dados/loja.db` continua
`95105d97144513834a161f2ab34aed93`, nenhuma tecla foi injetada no sistema operacional e a tela não foi
capturada — os gestos novos são `egui::RawInput` em processo.

**O que isto não é.** Arrastar aba é gesto do autor na prancheta: o app em execução não reordena
folhas, como no Delphi sem código. Não há ícone de aba, `TabWidth` fixa nem tira em várias linhas, não
há menu de contexto na tira, e o feedback do arrasto é a caixa de destino traçada com a folha pega
esmaecida — não um fantasma seguindo o apontador. O `Ctrl+Tab` funciona no app e na sonda; a
conferência na janela nativa continua devendo das Fases 30 a 48.

**Nível de risco: baixo-médio.** Sobe porque `tecla_tab` é ramo novo no caminho do Tab de todo app —
o `Tab` puro continua saindo por `tab_focus`, pinado pelo teste de fora-da-tira —, e a prancheta
ganhou um estado de arrasto que decide antes da geometria. Desce porque o formato do arquivo não
muda: a ordem é a dos filhos, já serializada, o `selected` já existia, e um documento sem abas gera o
mesmo `ui.rs` byte a byte. O caminho novo do runtime não toca a máscara `na_tela`.

**Fica para a Fase 49:** o ícone e a largura fixa de aba (`TabWidth`), a tira em várias linhas quando
o controle é estreito, o menu de contexto na tira (renomear, remover, mover), e o carrego antigo — o
helper ODBC de 32 bits, o `DELETE` guiado, o empacotamento mobile, o comentário de bloco no
`saldo_de_chaves`, «criar ajuda» quando a palavra só aparece em comentário, o clique do eco também na
aba de ações, disparar a pressão longa com o dedo ainda em cima, o selo visual do padding no canvas, o
campo do `style.padding` na aba de estilo, e a conferência na janela nativa das Fases 30 a 48.

## 6. Matriz de Risco e Realismo

| Componente | Maturidade das deps | Esforço para construir | Risco |
|-----------|---------------------|----------------------|-------|
| Design Model (IR) | serde/ron prontos | Baixo — modelagem de dados | Baixo |
| Form Designer (egui) | egui maduro | Médio — drag-drop, hit-test | Baixo |
| Object Inspector | egui maduro | Baixo — formulários | Baixo |
| Code Generator | quote/prettyplease prontos | Médio — mapeamento IR→Rust | Baixo |
| Layout Engine | Taffy pronto | Baixo — wrapper | Baixo |
| Renderer 2D | wgpu/vello prontos | **Alto** — batching, text, images | **Médio** |
| Widget Library | Nada pronto | **Alto** — cada widget do zero | **Alto** |
| Event System | winit pronto (input raw) | Médio — propagation, gestures | Médio |
| Android runtime | winit + android-activity prontos | Médio — integration + build | Médio |
| iOS runtime | winit iOS menos testado | Médio-Alto | **Médio-Alto** |
| Text rendering | cosmic-text pronto | Médio — shaping, IME, RTL | Médio |

### O que NÃO existe e precisa ser construído do zero:

1. **Widget library completa** — não existe crate Rust com widgets UI prontos para mobile nativo (fora dos frameworks completos como Slint/Dioxus). Cada widget (Button, TextInput, ListView, etc.) precisa ser implementado com layout + render + interação.

2. **Design-to-code pipeline** — não existe ferramenta em Rust que faça visual design → código Rust. O codegen é 100% custom.

3. **Form Designer integrado** — nenhum framework Rust tem um designer visual de UI embutível (o Slint Live Designer é externo e limitado ao `.slint`).

### O que é maduro e pode ser usado diretamente:

- **Taffy** — layout production-ready
- **wgpu** — rendering GPU production-ready
- **winit** — windowing + input production-ready
- **cosmic-text** — text shaping/rendering production-ready
- **egui** — IDE/tools UI production-ready
- **serde + ron** — serialização production-ready
- **quote + prettyplease** — codegen production-ready
- **android-activity** — Android lifecycle production-ready

---

## 7. Decisões de Arquitetura

### 7.1. Por que egui para a IDE e não para o runtime?

egui é immediate mode — cada frame redesenha tudo. Isso é ótimo para uma IDE (canvas interativo, inspetor que muda o tempo todo) mas péssimo para um app mobile (bateria, performance). O runtime precisa ser retained mode com renderização incremental.

### 7.2. Por que Taffy e não layout próprio?

Taffy implementa Flexbox + Grid conforme spec CSS. Reinventar isso seria meses de trabalho para um resultado inferior. Taffy é usado pelo Dioxus, Bevy e Vizia — é o standard de facto.

### 7.3. Por que wgpu e não vello?

wgpu é mais maduro e tem backend Android/iOS mais testado. Vello é promissor (2D nativo GPU) mas mais novo. Estratégia: começar com wgpu (retângulos + texto + imagens), migrar peças para vello quando estiver estável.

### 7.4. Formato de arquivo de design

**RON** (Rust Object Notation) — legível, versionável em git, nativo Rust, sem dependências pesadas. Alternativa: JSON (mais ferramentas externas) ou binário (mais rápido, menos debugável).

### 7.5. Como o codegen funciona na prática

```
design.aether (RON)
    │
    ▼
aether-codegen (parse + transform)
    │
    ├── screen_main.rs      (struct + build + handlers)
    ├── screen_login.rs
    ├── app.rs              (navigation, entry point)
    ├── widgets/            (widgets customizados se houver)
    └── Cargo.toml          (dependências: aether-runtime)
```

O desenvolvedor editará handlers em Rust puro, em arquivos separados dos arquivos gerados. O codegen deverá substituir apenas arquivos sob sua responsabilidade e jamais sobrescrever a lógica do usuário. Esse contrato ainda precisa ser implementado e testado.

### 7.6. Como o runtime funciona no mobile

```rust
// main.rs (gerado)
use aether_runtime::prelude::*;

fn main() {
    aether_runtime::run(app::build());
}

// screen_main.rs (gerado + código do usuário)
use aether_runtime::prelude::*;

pub struct MainScreen {
    // Campos para componentes nomeados
    pub btn_login: ButtonState,
    pub txt_username: TextInputState,
}

impl Screen for MainScreen {
    fn build(ctx: &mut BuildContext) -> ComponentNode {
        container()
            .flex_direction(FlexDirection::Column)
            .padding(16.0)
            .children([
                text("Bem-vindo").font_size(24.0).build(),
                text_input(&ctx.state.txt_username)
                    .placeholder("Usuário")
                    .build(),
                button(&ctx.state.btn_login)
                    .label("Entrar")
                    .on_click(ctx.handler(Self::on_login_click))
                    .build(),
            ])
            .build()
    }
}

// --- USER CODE ---
impl MainScreen {
    fn on_login_click(&mut self, ctx: &mut EventContext) {
        let username = self.txt_username.text();
        // Lógica de negócio aqui
    }
}
```

---

## 8. Ordem de Execução Recomendada

```
Semana 1-3:   Fase 1 — Design Model + Designer mínimo
Semana 4-5:   Fase 2 — Codegen básico
Semana 6-8:   Fase 3 — Runtime desktop funcional
Semana 9-12:  Fase 4 — Android
Semana 13-15: Fase 5 — iOS
Semana 16+:   Fase 6 — Widgets avançados, polish, features
```

**Marco de validação mais importante:** Ao final da Fase 3, você tem uma IDE que desenha uma tela, gera código Rust, e esse código roda no desktop mostrando widgets reais. Se isso funciona, a arquitetura é válida e mobile é questão de portar o runtime.

---

## 9. Dependências Cargo (estimativa)

```toml
# aether-ide (desktop)
[dependencies]
egui = "0.30"
eframe = "0.30"
egui_dock = "0.14"
serde = { version = "1", features = ["derive"] }
ron = "0.9"

# aether-core
[dependencies]
serde = { version = "1", features = ["derive"] }
ron = "0.9"

# aether-codegen
[dependencies]
proc-macro2 = "1"
quote = "1"
prettyplease = "0.2"

# aether-runtime
[dependencies]
taffy = "0.7"
wgpu = "23"
winit = "0.30"
cosmic-text = "0.13"
image = "0.25"

# aether-runtime (Android)
[target.'cfg(target_os = "android")'.dependencies]
android-activity = "0.6"

# aether-runtime (iOS)
[target.'cfg(target_os = "ios")'.dependencies]
objc2 = "0.5"
objc2-ui-kit = "0.2"
```

---

## 10. O Que Este Documento NÃO Resolve

- **Design system / theme engine** — como definir cores, fontes, espaçamentos globais
- **State management avançado** — como o app gerado gerencia estado complexo (MVVM, signals, etc.)
- **Hot reload** — recarregar o design sem recompilar o app
- **Componentes customizados** — como o usuário cria e registra widgets próprios
- **Data binding** — conectar dados (API, banco) aos componentes visuais — desenhado na Fase 20 (§5)
- **Debugging/inspecting** o app gerado em runtime
- **Testes automatizados** do app gerado

Esses são problemas da Fase 6+ e devem ser projetados quando a base (Fases 1-3) estiver validada.

---

## 11. Resumo Executivo

| Pergunta | Resposta |
|----------|----------|
| É possível fazer em Rust puro? | **Sim.** Todas as peças individuais existem e são maduras. |
| O que já existe pronto? | Layout (Taffy), rendering (wgpu), windowing (winit), texto (cosmic-text), IDE UI (egui), serialização (serde/ron), codegen (quote/prettyplease). |
| O que precisa construir do zero? | Widget library para mobile, Form Designer, Codegen pipeline. |
| Qual o maior risco? | Widget library — cada widget é um mini-projeto (layout + render + interação). |
| Quanto tempo até um MVP funcional? | ~8 semanas para desktop, ~12 semanas para Android. |
| Qual a alternativa mais rápida? | Usar Slint como runtime (codegen gera `.slint`), mas perde o "Rust puro" e adiciona dependência de DSL externa. |
| Qual a primeira coisa a implementar? | Design Model + Designer mínimo (canvas egui com drag-drop de componentes). |
