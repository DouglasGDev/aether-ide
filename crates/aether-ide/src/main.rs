use aether_core::{
    AddComponentCommand, AlignOp, AppProject, BatchCommand, Color, Command, CommandHistory,
    ComponentId, ComponentNode, ComponentType, CompositeCommand, DataBind, DataField, DataSource,
    DataValue, DesignDocument, Dimension, EventBinding, EventHandler, FieldType,
    MoveComponentCommand, RemoveComponentCommand, ResolvedStyle, ScreenRef, Shadow, StyleResolver,
    StyleSheet, StyleSnapshot, Theme, ThemeMode, UpdateComponentCommand, UpdateStyleDocCommand,
    apply_align, effective_size,
};
use aether_designer::{CanvasOptions, DesignerCanvas, Palette, Selection};
use aether_inspector::ObjectInspector;
use aether_widgets::panel::{self as panel, Tone};
use aether_widgets::ui::{self as design, ACCENT, BORDER, CANVAS, Icon, MUTED, SURFACE, TEXT};
use eframe::egui;
use eframe::egui::RichText;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod agente;
mod encaixe;
mod pacote;
mod panels;
mod teste;

use panels::acoes::{CriandoAcao, FiltroAcao};
use panels::saida::Fase;

#[derive(Clone, Copy)]
enum FileAction {
    Open,
    Save,
}

struct FileDialog {
    action: FileAction,
    path: String,
    overwrite: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CodeTab {
    Ui,
    Handlers,
    Theme,
}

/// Abas do editor de Tema — cada uma cuida de um grupo de tokens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThemeTab {
    Colors,
    Radii,
    Fonts,
    Shadows,
}

/// Uma linha da biblioteca de estilos: a definição e a amostra já resolvida.
struct StyleRow {
    name: String,
    utilities: Vec<String>,
    preview: ResolvedStyle,
}

/// Preferências do IDE persistidas entre sessões (Tools → Options do Delphi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct IdeOptions {
    show_grid: bool,
    snap: bool,
    snap_px: f32,
    show_tab_order: bool,
    /// O espelho no celular liga junto com a IDE.
    espelho: bool,
    espelho_porta: u16,
    /// A chave do endereço: guardada, o celular reconecta sem ler o QR de novo.
    espelho_chave: String,
}

impl Default for IdeOptions {
    fn default() -> Self {
        Self {
            show_grid: true,
            snap: true,
            snap_px: 8.0,
            show_tab_order: false,
            espelho: false,
            espelho_porta: 47800,
            espelho_chave: String::new(),
        }
    }
}

fn options_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("AetherIDE").join("options.ron")
}

fn load_options_from(path: &Path) -> IdeOptions {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| ron::from_str::<IdeOptions>(&text).ok())
        .unwrap_or_default()
}

fn save_options_to(path: &Path, options: &IdeOptions) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = ron::ser::to_string_pretty(options, ron::ser::PrettyConfig::default())
        .map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

fn load_options() -> IdeOptions {
    load_options_from(&options_path())
}

fn save_options(options: &IdeOptions) -> std::io::Result<()> {
    save_options_to(&options_path(), options)
}

/// Entrada do contexto de layout: (nó, pai, tamanho resolvido do pai).
type LayoutEntry = (ComponentNode, Option<ComponentId>, (f32, f32));

/// O que fica de lado quando você troca de tela: cada form tem documento, undo,
/// caminho e `handlers.rs` próprios — como as units do Delphi.
struct ScreenState {
    doc: DesignDocument,
    saved: String,
    history: CommandHistory,
    file_path: String,
    handlers: Option<String>,
    handlers_dirty: bool,
}

/// Uma ação com destino de navegação, com a tela de onde ela sai.
#[derive(Clone)]
struct NavRow {
    screen: String,
    flow: aether_core::NavFlow,
    /// `true` quando o destino não é nenhuma tela do projeto.
    solto: bool,
}

/// Uma ligação componente↔campo, com a tela de onde ela sai.
#[derive(Clone)]
struct BindRow {
    screen: String,
    flow: aether_core::BindFlow,
    /// `true` quando a fonte ou a coluna não existem mais no projeto.
    quebrado: bool,
}

/// O estado do projeto antes de um gesto no painel Dados: as fontes e, tela por
/// tela, as ligações que a mudança de esquema reescreveu.
struct FontesUndo {
    sources: Vec<DataSource>,
    binds: Vec<(String, ComponentId, Option<DataBind>)>,
}

/// O que o painel Dados mostra da fonte escolhida, copiado para não prender o
/// projeto enquanto os botões mexem nele. As linhas do registro ficam no projeto: a
/// grade recorta só as visíveis, então nada é copiado duas vezes.
#[derive(Clone)]
struct FonteResumo {
    colunas: Vec<(String, String)>,
    linhas: usize,
}

/// O que a thread de recarga devolve: a fonte lida, de qual origem, se foi o prazo
/// que disparou e o resultado. `nome` e `origem` viajam com o retorno porque a fonte
/// pode ter sido renomeada, apagada ou religada enquanto a rede trabalhava.
struct RetornoBusca {
    nome: String,
    origem: String,
    auto: bool,
    resultado: Result<DataSource, String>,
}

/// A linha que o aperto mandaria para a API, com a prévia do pedido. `operacao` é o texto do
/// manifesto, não a operação lida: entre olhar a prévia e apertar "Mandar" o autor pode ter
/// mudado o campo, e o que sai é o que estiver declarado na hora.
#[derive(Clone)]
struct Escrita {
    fonte: String,
    linha: usize,
    origem: String,
    operacao: String,
    previa: aether_data::Previa,
}

/// O que fazer com as ligações quando o painel Dados mexe no esquema.
#[derive(Clone, Debug)]
enum Religar {
    /// A fonte mudou de nome: as ligações acompanham.
    Fonte { de: String, para: String },
    /// A fonte saiu do projeto: quem apontava para ela fica sem ligação.
    SoltarFonte { de: String },
    /// Uma coluna deixou de existir.
    SoltarColuna { fonte: String, campo: String },
}

fn religar_arvore(
    node: &mut ComponentNode,
    op: &Religar,
    tocados: &mut usize,
    antes: &mut Vec<(ComponentId, Option<DataBind>)>,
) {
    let novo: Option<Option<DataBind>> = node.data_bind.as_ref().and_then(|bind| match op {
        Religar::Fonte { de, para } => (bind.fonte == *de).then(|| {
            Some(DataBind {
                fonte: para.clone(),
                campo: bind.campo.clone(),
            })
        }),
        Religar::SoltarFonte { de } => (bind.fonte == *de).then_some(None),
        Religar::SoltarColuna { fonte, campo } => {
            (bind.fonte == *fonte && bind.campo == *campo).then_some(None)
        }
    });
    if let Some(trocado) = novo {
        antes.push((node.id, node.data_bind.clone()));
        node.data_bind = trocado;
        *tocados += 1;
    }
    for child in &mut node.children {
        religar_arvore(child, op, tocados, antes);
    }
}

/// O que o usuário pede clicando numa aba de tela.
enum ScreenAction {
    Select(String),
    New,
    Duplicate(String),
    Rename(String),
    Delete(String),
    SetStart(String),
}

struct AetherIde {
    doc: DesignDocument,
    saved_document: String,
    canvas: DesignerCanvas,
    paleta: Palette,
    bibliotecas: panels::bibliotecas::JanelaBibliotecas,
    icone: panels::icone::JanelaIcone,
    meus: panels::componentes::MeusComponentes,
    ajuda: panels::ajuda::Ajuda,
    selection: Selection,
    history: CommandHistory,
    inspector: ObjectInspector,
    file_path: String,
    /// O projeto dono da tela ativa: lista de telas, ordem e tela inicial.
    project: AppProject,
    /// Caminho do `.aetherproj`; vazio enquanto o projeto nunca foi salvo como tal.
    project_path: String,
    /// Nome da tela do projeto que está nos campos ativos.
    screen_active: String,
    /// Telas abertas que não estão na frente, por nome.
    stored: HashMap<String, ScreenState>,
    /// Editando o nome de uma tela: (nome atual, texto do campo).
    renaming: Option<(String, String)>,
    confirm_delete_screen: Option<String>,
    /// Janela "Navegação do app": o mapa de telas e de destinos.
    nav_window: bool,
    /// Última varredura de navegação, validade medida em quadros.
    nav_snapshot: Vec<NavRow>,
    nav_refresh: u64,
    /// Janela "Fontes de dados": o painel do projeto para esquema e linhas.
    data_window: bool,
    /// Janela "Validação do app": o relatório da última vez que o app foi rodado pela sonda.
    validar_window: bool,
    /// O último relatório — ações inventariadas e achados, com a gravidade de cada um.
    relatorio: aether_core::auditoria::Relatorio,
    data_selected: Option<String>,
    data_new: String,
    /// O editor de nome da fonte só aparece quando o autor pede: criar ou renomear.
    data_creating: bool,
    data_renaming: bool,
    data_rename: String,
    /// Coluna escolhida na lista do inspetor de dados — é nela que "remover" age.
    data_col_sel: Option<usize>,
    data_adding_col: bool,
    /// O texto do campo de origem, com a fonte a que ele pertence — trocar de fonte
    /// sem trocar o buffer escreveria conector na fonte errada.
    data_origem: String,
    data_origem_de: String,
    /// O rascunho do campo de operação de escrita — o texto como vai para o manifesto
    /// (`PUT https://api/pedidos/{id}`), porque a origem é um texto e a escrita também é.
    data_operacao: String,
    data_operacao_de: String,
    /// Último resultado de ligar/buscar: (deu certo, o que dizer ao autor).
    data_feed: Option<(bool, String)>,
    data_csv: String,
    data_col_nome: String,
    data_col_tipo: FieldType,
    /// Linha em edição no painel: (fonte, índice) e o texto cru de cada coluna.
    data_edit: Option<(String, usize)>,
    data_edit_row: Vec<String>,
    /// Instantâneo das fontes antes do último gesto no painel — um nível só,
    /// porque a fonte é do projeto e o `Command` do histórico é de uma tela.
    data_undo: Option<FontesUndo>,
    /// As ligações do projeto, com o aviso das que perderam fonte ou coluna.
    data_snapshot: Vec<BindRow>,
    data_refresh: u64,
    /// O painel mexeu nas fontes: o inspetor ainda tem a lista velha.
    fontes_dirty: bool,
    /// A leitura de conector que está no ar, como `(fonte, origem)`. `None` é painel
    /// ocioso — uma busca por vez, sem fila: o prazo dispara de novo no tique seguinte.
    fonte_em_voo: Option<(String, String)>,
    /// O que a thread de recarga devolveu. A janela nunca espera a rede: `try_recv`
    /// por quadro, no mesmo lugar de `poll_run`.
    fonte_rx: Option<std::sync::mpsc::Receiver<RetornoBusca>>,
    /// Esquema e linhas como o conector devolveu. Enquanto o projeto tiver exatamente
    /// isto, a recarga automática pode passar por cima; se o autor mexeu, ela se cala.
    fonte_estampa: HashMap<String, String>,
    /// Quando cada fonte foi lida, para a idade que o painel mostra. A idade é medida
    /// em `Instant`, nunca em `quadro`: o contador só anda quando há repaint.
    fonte_lida_em: HashMap<String, std::time::Instant>,
    /// Fontes cuja recarga automática se calou: a grade tem edições do autor e só o
    /// aperto no botão as passa por cima. Sem isto o prazo venceria a cada tique.
    fonte_recusada: HashSet<String>,
    /// Recarregar sozinho quando o prazo vence. Opcional do painel, não da barra.
    auto_busca: bool,
    jamais_salvo: bool,
    file_dialog: Option<FileDialog>,
    confirm_new: bool,
    /// O pedido de confirmação antes de gravar numa tabela: `(fonte, origem, o que o
    /// ensaio contou)`. A parte que apaga é a única que não volta, então o aperto no
    /// botão não deve descobrir isso depois.
    confirm_gravar: Option<(String, String, aether_data::Gravacao)>,
    /// A linha que o aperto mandaria para a API, já com a prévia do endereço e do corpo.
    /// O REST escreve uma linha por vez, e o `{campo}` preenchido é visto antes da rede.
    confirm_escrita: Option<Escrita>,
    code_window: bool,
    code_tab: CodeTab,
    handlers_buffer: Option<String>,
    handlers_dirty: bool,
    jump_fn: Option<String>,
    /// A linha exata do `handlers.rs` pedida por um clique no eco da busca. Manda em `jump_fn`:
    /// quem sabe a linha não precisa procurar o nome.
    jump_linha: Option<usize>,
    /// Onde o cursor do editor de código estava por último, em caracteres.
    cursor_codigo: Option<usize>,
    /// Cursor que o editor deve assumir no próximo quadro (depois de inserir um trecho).
    cursor_pendente: Option<usize>,
    message: String,
    options: IdeOptions,
    celular: panels::celular::Celular,
    disco: panels::disco::Disco,
    /// Presente quando a janela mora dentro da de outro programa.
    encaixe: Option<encaixe::Encaixe>,
    options_window: bool,
    theme_window: bool,
    theme_tab: ThemeTab,
    theme_reset_confirm: bool,
    styles_window: bool,
    style_gesture: Option<StyleGesture>,
    clipboard: Vec<(ComponentId, ComponentNode)>,
    /// A janela "Ações do app": o índice que cruza o desenho com o `handlers.rs`, com
    /// busca, criador de função e renomeador. O recorte e a busca são do autor.
    acoes_window: bool,
    acoes_busca: String,
    acoes_filtro: FiltroAcao,
    /// O texto do formulário aberto — o nome no criador, o nome novo no renomeador.
    acoes_nome: String,
    acoes_indice: aether_codegen::Indice,
    acoes_refresh: u64,
    /// As linhas do `handlers.rs` onde a busca atual é dita dentro de um corpo, e a
    /// busca que as produziu — é o que faz a busca achar a função pelo que ela faz.
    acoes_corpo: Vec<aether_codegen::Achado>,
    acoes_corpo_busca: String,
    acoes_criando: Option<CriandoAcao>,
    acoes_renomeando: Option<String>,
    /// O `cargo run` do app gerado, enquanto a janela do console estiver viva.
    run_child: Option<std::process::Child>,
    /// O que o `cargo run` disse, no painel de baixo.
    saida: panels::saida::Saida,
    /// A versão do `handlers.rs` em disco que o buffer conhece.
    handlers_disco: Option<(PathBuf, Option<std::time::SystemTime>)>,
    /// O gesto que espera o projeto ganhar um lugar no disco.
    depois_de_salvar: Option<Depois>,
    confirm_sair: bool,
    /// O autor já respondeu sobre as alterações: o próximo pedido de fechar passa.
    sair_liberado: bool,
    /// O contexto da janela, para as threads de saída acordarem o laço.
    ctx: egui::Context,
    quadro: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Depois {
    Rodar,
    Gerar,
    Apk { instalar: bool },
    Sair,
}

/// Camada do documento que um editor de estilo está tocando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StyleLayer {
    Theme,
    Styles,
    Mode,
}

/// Edição em andamento nas janelas de Tema/Estilos. O slider dispara `changed()`
/// a cada quadro do arrasto; o IDE guarda o instantâneo do início e empilha um
/// único undo quando o autor para de mexer, fecha o editor ou salva.
struct StyleGesture {
    chave: String,
    descricao: String,
    antes: StyleSnapshot,
    quadro: u64,
}

impl Default for AetherIde {
    fn default() -> Self {
        let doc = DesignDocument::new("TelaPrincipal");
        Self {
            saved_document: doc.to_ron().unwrap(),
            doc,
            canvas: DesignerCanvas::new(),
            paleta: Palette::default(),
            bibliotecas: Default::default(),
            icone: Default::default(),
            meus: Default::default(),
            ajuda: Default::default(),
            selection: Selection::new(),
            history: CommandHistory::new(),
            inspector: ObjectInspector::default(),
            file_path: "tela.aether".into(),
            project: AppProject::new("AetherApp"),
            project_path: String::new(),
            screen_active: "TelaPrincipal".into(),
            stored: HashMap::new(),
            renaming: None,
            confirm_delete_screen: None,
            nav_window: false,
            nav_snapshot: Vec::new(),
            nav_refresh: 0,
            data_window: false,
            validar_window: false,
            relatorio: Default::default(),
            data_selected: None,
            data_new: String::new(),
            data_creating: false,
            data_renaming: false,
            data_rename: String::new(),
            data_col_sel: None,
            data_adding_col: false,
            data_origem: String::new(),
            data_origem_de: String::new(),
            data_operacao: String::new(),
            data_operacao_de: String::new(),
            data_feed: None,
            data_csv: String::new(),
            data_col_nome: String::new(),
            data_col_tipo: FieldType::Texto,
            data_edit: None,
            data_edit_row: Vec::new(),
            data_undo: None,
            data_snapshot: Vec::new(),
            data_refresh: 0,
            fontes_dirty: false,
            fonte_em_voo: None,
            fonte_rx: None,
            fonte_estampa: HashMap::new(),
            fonte_lida_em: HashMap::new(),
            fonte_recusada: HashSet::new(),
            disco: Default::default(),
            encaixe: None,
            auto_busca: true,
            jamais_salvo: true,
            file_dialog: None,
            confirm_new: false,
            confirm_gravar: None,
            confirm_escrita: None,
            code_window: false,
            code_tab: CodeTab::Handlers,
            handlers_buffer: None,
            handlers_dirty: false,
            jump_fn: None,
            jump_linha: None,
            cursor_codigo: None,
            cursor_pendente: None,
            message: "Designer de telas · layout absoluto · preview de design".into(),
            options: load_options(),
            celular: Default::default(),
            options_window: false,
            theme_window: false,
            theme_tab: ThemeTab::Colors,
            theme_reset_confirm: false,
            styles_window: false,
            style_gesture: None,
            clipboard: Vec::new(),
            acoes_window: false,
            acoes_busca: String::new(),
            acoes_filtro: FiltroAcao::Todas,
            acoes_nome: String::new(),
            acoes_indice: aether_codegen::Indice::default(),
            acoes_refresh: 0,
            acoes_corpo: Vec::new(),
            acoes_corpo_busca: String::new(),
            acoes_criando: None,
            acoes_renomeando: None,
            run_child: None,
            saida: Default::default(),
            handlers_disco: None,
            depois_de_salvar: None,
            confirm_sair: false,
            sair_liberado: false,
            ctx: egui::Context::default(),
            quadro: 0,
        }
    }
}

/// Nome de cópia livre: `_copia`, `_copia2`, … — o Delphi batiza igual ao duplicar.
/// O que as setas do teclado fazem com a seleção: deslocar ou esticar.
#[derive(Clone, Copy, PartialEq, Debug)]
enum NudgeOp {
    Move { dx: f32, dy: f32 },
    Resize { dw: f32, dh: f32 },
}

fn free_name(base: &str, usados: &mut HashSet<String>) -> String {
    let raiz = if base.is_empty() { "Componente" } else { base };
    let mut candidato = format!("{raiz}_copia");
    let mut n = 2;
    while usados.contains(&candidato) {
        candidato = format!("{raiz}_copia{n}");
        n += 1;
    }
    usados.insert(candidato.clone());
    candidato
}

/// Renomeia os descendentes nomeados da cópia: no Delphi o nome é identificador
/// do componente e precisa ser único no documento inteiro.
fn rename_branch(node: &mut ComponentNode, usados: &mut HashSet<String>) {
    for child in &mut node.children {
        if let Some(base) = child.name.clone() {
            child.name = Some(free_name(&base, usados));
        }
        rename_branch(child, usados);
    }
}

impl AetherIde {
    fn flush_inspector(&mut self) {
        if let Some(node) = self.inspector.flush() {
            self.aplica_inspetor(node);
        }
    }

    /// Aplica o rascunho do inspetor. Mudar a etiqueta de um componente muda também o nome
    /// derivado que a geração escreve — por isso o corpo já escrito se fixa antes do passo.
    pub(crate) fn aplica_inspetor(&mut self, mut node: ComponentNode) {
        let trocou_nome = self
            .doc
            .root
            .find(node.id)
            .is_some_and(|atual| atual.name != node.name);
        if trocou_nome {
            self.fixar_nomes_no_rascunho(&mut node);
            self.congelar_acoes();
        }
        self.history
            .execute(Box::new(UpdateComponentCommand::new(node)), &mut self.doc);
    }

    fn canvas_options(&self) -> CanvasOptions {
        CanvasOptions {
            show_grid: self.options.show_grid,
            snap: self.options.snap,
            snap_px: self.options.snap_px,
            show_tab_order: self.options.show_tab_order,
        }
    }

    /// Mapa id → (nó, pai, tamanho resolvido do pai) percorrendo a árvore uma
    /// única vez; a raiz usa o alvo da tela como pai.
    fn layout_context(&self) -> HashMap<ComponentId, LayoutEntry> {
        let mut map = HashMap::new();
        let root_size = (
            self.doc.metadata.target_width,
            self.doc.metadata.target_height,
        );
        fn walk(
            node: &ComponentNode,
            parent: Option<ComponentId>,
            parent_size: (f32, f32),
            map: &mut HashMap<ComponentId, LayoutEntry>,
        ) {
            map.insert(node.id, (node.clone(), parent, parent_size));
            for child in &node.children {
                let size = effective_size(child, parent_size);
                walk(child, Some(node.id), size, map);
            }
        }
        let root = self.doc.root.clone();
        walk(&root, None, root_size, &mut map);
        map
    }

    /// Alinha/distribui a seleção múltipla (Delphi Position → Align) em um
    /// único passo de undo/redo. Exige dois ou mais irmãos do mesmo pai.
    /// Nomes já usados no documento — o colar precisa de nomes únicos.
    fn used_names(&self) -> HashSet<String> {
        fn walk(node: &ComponentNode, fora: &mut HashSet<String>) {
            if let Some(nome) = &node.name {
                fora.insert(nome.clone());
            }
            for child in &node.children {
                walk(child, fora);
            }
        }
        let mut fora = HashSet::new();
        walk(&self.doc.root, &mut fora);
        fora
    }

    /// Seleção em ordem de documento, sem duplicar quem já está dentro de outro
    /// selecionado. Cada entrada guarda o pai de origem, como no Delphi.
    fn selection_snapshot(&self) -> Vec<(ComponentId, ComponentNode)> {
        let raiz = self.doc.root.id;
        let marcados: Vec<ComponentId> = self
            .selection
            .ids()
            .iter()
            .copied()
            .filter(|id| *id != raiz)
            .collect();
        let mut fora = Vec::new();
        fn colher(
            node: &ComponentNode,
            pai: ComponentId,
            marcados: &[ComponentId],
            fora: &mut Vec<(ComponentId, ComponentNode)>,
        ) {
            for child in &node.children {
                if marcados.contains(&child.id) {
                    fora.push((pai, child.clone()));
                } else {
                    colher(child, child.id, marcados, fora);
                }
            }
        }
        if !marcados.is_empty() {
            colher(&self.doc.root, self.doc.root.id, &marcados, &mut fora);
        }
        fora
    }
    /// Copia a seleção para a área de transferência interna do IDE (Ctrl+C).
    fn copy_selection(&mut self) {
        self.flush_inspector();
        let pego = self.selection_snapshot();
        let total = pego.len();
        if total == 0 {
            self.message =
                "Selecione componentes para copiar — Ctrl+clique pega mais de um.".into();
            return;
        }
        self.clipboard = pego;
        self.message = format!("Copiado: {total} componente(s) — Ctrl+V cola.");
    }

    /// Insere cópias com id e nome novos, deslocadas 16 px, num passo único de undo.
    fn paste_entries(&mut self, entradas: &[(ComponentId, ComponentNode)]) -> usize {
        let mut usados = self.used_names();
        let mut partes: Vec<Box<dyn Command>> = Vec::new();
        let mut novos: Vec<ComponentId> = Vec::new();
        for (pai, original) in entradas {
            let mut node = original.clone();
            node.renew();
            node.layout.x += 16.0;
            node.layout.y += 16.0;
            let base = node.name.clone().unwrap_or_default();
            node.name = Some(free_name(&base, &mut usados));
            rename_branch(&mut node, &mut usados);
            novos.push(node.id);
            partes.push(Box::new(AddComponentCommand::new(
                Some(*pai),
                node,
                usize::MAX,
            )));
        }
        if partes.is_empty() {
            return 0;
        }
        self.history.execute(
            Box::new(CompositeCommand::new("Colar componentes", partes)),
            &mut self.doc,
        );
        self.selection.deselect();
        let mut colados = 0;
        for id in novos {
            if self.doc.root.find(id).is_some() {
                self.selection.toggle(id);
                colados += 1;
            }
        }
        colados
    }

    fn paste_clipboard(&mut self) {
        self.flush_inspector();
        if self.clipboard.is_empty() {
            self.message = "Nada para colar — Ctrl+C copia a seleção primeiro.".into();
            return;
        }
        let entradas = self.clipboard.clone();
        let total = self.paste_entries(&entradas);
        self.message = if total == 0 {
            "O pai original não existe mais — nada foi colado.".into()
        } else {
            format!("Colado: {total} componente(s) — Ctrl+Z desfaz.")
        };
    }

    /// Ctrl+D: duplica a seleção sem tocar na área de transferência.
    fn duplicate_selection(&mut self) {
        self.flush_inspector();
        let pego = self.selection_snapshot();
        if pego.is_empty() {
            self.message = "Selecione componentes para duplicar.".into();
            return;
        }
        let total = self.paste_entries(&pego);
        self.message = format!("Duplicado: {total} componente(s) — Ctrl+Z desfaz.");
    }

    /// Desloca (seta) ou estica (Shift+seta) a selecao no passo do grid;
    /// Ctrl+seta anda 1 px. Cada tecla e um passo de undo, como no Delphi.
    fn nudge_selection(&mut self, op: NudgeOp, passo: f32) {
        self.flush_inspector();
        let contexto = self.layout_context();
        let raiz = self.doc.root.id;
        let mut updates: Vec<ComponentNode> = Vec::new();
        for id in self.selection.ids() {
            if *id == raiz {
                continue;
            }
            let Some((node, _, _)) = contexto.get(id) else {
                continue;
            };
            let mut node = node.clone();
            match op {
                NudgeOp::Move { dx, dy } => {
                    node.layout.x += dx * passo;
                    node.layout.y += dy * passo;
                }
                NudgeOp::Resize { dw, dh } => {
                    if let Dimension::Px(largura) = node.layout.width {
                        node.layout.width = Dimension::Px((largura + dw * passo).max(8.0));
                    }
                    if let Dimension::Px(altura) = node.layout.height {
                        node.layout.height = Dimension::Px((altura + dh * passo).max(8.0));
                    }
                }
            }
            updates.push(node);
        }
        if updates.is_empty() {
            self.message = "Selecione componentes para mexer com as setas.".into();
            return;
        }
        self.history
            .execute(Box::new(BatchCommand::new(updates)), &mut self.doc);
        self.message = match op {
            NudgeOp::Move { dx, dy: _ } if dx != 0.0 => {
                format!("Movido {:+.0} px no eixo X — Ctrl+Z desfaz.", dx * passo)
            }
            NudgeOp::Move { dy, .. } => {
                format!("Movido {:+.0} px no eixo Y — Ctrl+Z desfaz.", dy * passo)
            }
            NudgeOp::Resize { dw, dh: _ } if dw != 0.0 => {
                format!("Largura ajustada em {} px.", dw * passo)
            }
            NudgeOp::Resize { dh, .. } => format!("Altura ajustada em {} px.", dh * passo),
        };
    }

    /// Ordem de pintura do canvas: o ultimo filho do pai fica por cima.
    fn order_selection(&mut self, frente: bool) {
        self.flush_inspector();
        let contexto = self.layout_context();
        let raiz = self.doc.root.id;
        // Em ordem de documento: o resultado nao depende da ordem dos cliques.
        let mut ids: Vec<ComponentId> = Vec::new();
        fn colher(
            node: &ComponentNode,
            selection: &Selection,
            contexto: &HashMap<ComponentId, LayoutEntry>,
            ids: &mut Vec<ComponentId>,
        ) {
            for child in &node.children {
                if selection.is_selected(child.id)
                    && contexto
                        .get(&child.id)
                        .and_then(|(_, pai, _)| *pai)
                        .is_some()
                {
                    ids.push(child.id);
                }
                colher(child, selection, contexto, ids);
            }
        }
        colher(&self.doc.root, &self.selection, &contexto, &mut ids);
        ids.retain(|id| *id != raiz);
        if ids.is_empty() {
            self.message = "Selecione componentes para mudar a ordem.".into();
            return;
        }
        // Enviadas para tras na ordem inversa: a pilha relativa do grupo permanece.
        if !frente {
            ids.reverse();
        }
        let partes: Vec<Box<dyn Command>> = ids
            .iter()
            .filter_map(|id| {
                let pai = contexto.get(id)?.1?;
                let index = if frente { usize::MAX } else { 0 };
                Some(Box::new(MoveComponentCommand::new(*id, Some(pai), index)) as Box<dyn Command>)
            })
            .collect();
        let total = partes.len();
        let descricao = if frente {
            "Trazer para a frente"
        } else {
            "Enviar para tras"
        };
        self.history.execute(
            Box::new(CompositeCommand::new(descricao, partes)),
            &mut self.doc,
        );
        self.message = format!(
            "{} — {} componente(s); a ordem segue o canvas.",
            descricao, total
        );
    }

    /// Ctrl+A seleciona os componentes do topo da tela — os filhos diretos da raiz,
    /// como no Delphi, onde "Select All" pega os objetos do formulario.
    fn select_all(&mut self) {
        let ids: Vec<ComponentId> = self
            .doc
            .root
            .children
            .iter()
            .map(|child| child.id)
            .collect();
        if ids.is_empty() {
            self.message = "A tela ainda nao tem componentes.".into();
            return;
        }
        self.selection.deselect();
        for id in &ids {
            self.selection.toggle(*id);
        }
        self.message = format!("Selecionado: {} componente(s) do topo.", ids.len());
    }

    fn align_selection(&mut self, op: AlignOp) {
        self.flush_inspector();
        let ids = self.selection.ids().to_vec();
        if ids.len() < 2 {
            return;
        }
        let context = self.layout_context();
        let parent_id = match ids.iter().find_map(|id| context.get(id)?.1) {
            Some(parent) => parent,
            None => return,
        };
        if ids
            .iter()
            .any(|id| context.get(id).and_then(|(_, parent, _)| *parent) != Some(parent_id))
        {
            self.message = "Selecione componentes do mesmo pai para alinhar.".into();
            return;
        }
        let parent_size = context
            .get(&parent_id)
            .map(|(_, _, size)| *size)
            .unwrap_or((
                self.doc.metadata.target_width,
                self.doc.metadata.target_height,
            ));
        let mut updates: Vec<ComponentNode> = ids
            .iter()
            .filter_map(|id| context.get(id).map(|(node, _, _)| node.clone()))
            .collect();
        if updates.len() < 2 {
            return;
        }
        apply_align(&mut updates, parent_size, op);
        self.message = format!("Alinhado: {}", op.label());
        self.history
            .execute(Box::new(BatchCommand::new(updates)), &mut self.doc);
    }

    fn is_dirty(&self) -> bool {
        self.doc
            .to_ron()
            .is_ok_and(|ron| ron != self.saved_document)
    }

    fn new_document(&mut self) {
        if self.run_child.is_some() {
            self.stop_project();
        }
        let ctx = self.ctx.clone();
        let encaixe = self.encaixe.take();
        *self = Self::default();
        self.ctx = ctx;
        self.encaixe = encaixe;
    }

    /// O projeto ainda não tem lugar no disco: gerar agora escreveria na pasta de onde
    /// o IDE foi aberto, que o autor nem sabe qual é.
    fn sem_lugar(&self) -> bool {
        self.jamais_salvo && self.project_path.is_empty() && self.file_path == "tela.aether"
    }

    /// Há algo que se perderia ao fechar? Telas, abertas ou guardadas, e o código.
    fn pendente(&self) -> bool {
        self.is_dirty()
            || self.handlers_dirty
            || self
                .stored
                .iter()
                .any(|(nome, tela)| tela.handlers_dirty || self.screen_is_dirty(nome))
    }

    /// Guarda o gesto e pede o lugar do projeto.
    fn salvar_antes(&mut self, depois: Depois) {
        self.depois_de_salvar = Some(depois);
        self.request_file(FileAction::Save);
        self.message = "Escolha onde salvar o projeto — em seguida o IDE continua.".into();
    }

    fn request_new(&mut self) {
        self.flush_inspector();
        if self.is_dirty() {
            self.confirm_new = true;
        } else {
            self.new_document();
        }
    }

    fn request_file(&mut self, action: FileAction) {
        let path = if self.sem_lugar() {
            caminho_sugerido()
        } else {
            self.file_path.clone()
        };
        self.file_dialog = Some(FileDialog {
            action,
            path,
            overwrite: false,
        });
    }

    fn show_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut open = true;
        let mut agir = false;
        let title = match dialog.action {
            FileAction::Open => "Abrir projeto",
            FileAction::Save => "Salvar projeto",
        };
        egui::Window::new(title)
            .id(egui::Id::new("file_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                panel::section(
                    ui,
                    "arquivo",
                    Some("use .aetherproj para o projeto inteiro, .aether para uma tela"),
                );
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::TextEdit::singleline(&mut dialog.path).desired_width(440.0))
                        .changed()
                    {
                        dialog.overwrite = false;
                    }
                    if ui.button("Procurar…").clicked()
                        && let Some(escolhido) = procurar(dialog.action, &dialog.path)
                    {
                        dialog.path = escolhido;
                        // A janela do sistema já perguntou antes de substituir.
                        dialog.overwrite = true;
                        agir = true;
                    }
                });
                if matches!(dialog.action, FileAction::Open) && self.pendente() {
                    ui.colored_label(
                        egui::Color32::DARK_RED,
                        "Abrir substituirá as alterações não salvas.",
                    );
                }
                if dialog.overwrite {
                    ui.colored_label(
                        egui::Color32::DARK_RED,
                        "O arquivo já existe. Confirme para substituí-lo.",
                    );
                }
                ui.horizontal(|ui| {
                    let label = if dialog.overwrite {
                        "Confirmar substituição"
                    } else {
                        title
                    };
                    if ui.button(label).clicked() {
                        agir = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                });
            });
        if agir && keep {
            keep = !self.concluir_dialogo(&mut dialog);
        }
        if keep && open {
            self.file_dialog = Some(dialog);
        } else if !agir {
            // Cancelado: o gesto que esperava o arquivo morre junto.
            self.depois_de_salvar = None;
        }
    }

    /// Abre ou grava no caminho do diálogo. `true` quando o diálogo pode fechar.
    fn concluir_dialogo(&mut self, dialog: &mut FileDialog) -> bool {
        if dialog.path.trim().is_empty() {
            self.message = "Informe um caminho de arquivo.".into();
            return false;
        }
        match dialog.action {
            FileAction::Open => self.open_any(&dialog.path),
            FileAction::Save => {
                if Path::new(&dialog.path).exists() && !dialog.overwrite {
                    dialog.overwrite = true;
                    return false;
                }
                if let Some(pasta) = Path::new(&dialog.path).parent()
                    && !pasta.as_os_str().is_empty()
                    && let Err(error) = std::fs::create_dir_all(pasta)
                {
                    self.message = format!("Não foi possível criar a pasta: {error}");
                    return false;
                }
                match self.salvar_como(&dialog.path) {
                    Ok(gravadas) => {
                        self.message = if self.project_path.is_empty() {
                            format!("Tela salva: {}", self.file_path)
                        } else {
                            format!(
                                "{} em {} + manifesto",
                                panel::plural(gravadas, "tela salva", "telas salvas"),
                                self.project_folder().display()
                            )
                        };
                        match self.depois_de_salvar.take() {
                            Some(Depois::Rodar) => self.run_project(),
                            Some(Depois::Gerar) => self.generate_project(),
                            Some(Depois::Apk { instalar }) => self.gerar_apk(instalar),
                            Some(Depois::Sair) => self.fechar_janela(),
                            None => {}
                        }
                        true
                    }
                    Err(error) => {
                        self.message = format!("Não foi possível salvar: {error}");
                        false
                    }
                }
            }
        }
    }

    fn fechar_janela(&mut self) {
        self.sair_liberado = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// "Salvar projeto como…": grava no caminho novo. De um projeto já salvo, o código
    /// e o ícone vão junto para o nome novo.
    fn salvar_como(&mut self, path: &str) -> Result<usize, String> {
        let antes =
            (!self.project_path.is_empty()).then(|| (self.app_dir(), self.project_folder()));
        self.set_save_target(path);
        self.adotar_alvo();
        let gravadas = self.save_project()?;
        if let Some((app, pasta)) = antes {
            levar_para_o_nome_novo((&app, &pasta), (&self.app_dir(), &self.project_folder()))
                .map_err(|error| format!("o código não foi copiado: {error}"))?;
        }
        Ok(gravadas)
    }

    /// Para onde o "Salvar projeto…" aponta: um `.aetherproj` adota o manifesto e
    /// dá nome ao projeto; um `.aether` é só o arquivo da tela ativa.
    fn set_save_target(&mut self, path: &str) {
        let alvo = Path::new(path);
        let manifesto = alvo
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("aetherproj"));
        if manifesto {
            if let Some(stem) = alvo.file_stem() {
                self.project.name = stem.to_string_lossy().to_string();
            }
            self.project_path = path.to_string();
            return;
        }
        if let Some(file) = alvo.file_name() {
            let nome = file.to_string_lossy().to_string();
            if let Some(i) = self.project.index_of(&self.screen_active) {
                self.project.screens[i].file = nome;
            }
            self.file_path = path.to_string();
        }
    }

    /// Dispatch do "Abrir" e do argumento da linha de comando: `.aetherproj` é o
    /// projeto com várias telas; `.aether` continua sendo um documento sozinho.
    fn open_any(&mut self, path: &str) -> bool {
        if Path::new(path)
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("aetherproj"))
        {
            self.open_project_file(path)
        } else {
            self.open_document(path)
        }
    }

    /// Carrega um `.aether` e zera o estado de edição. Retorna `false` quando o
    /// arquivo não pôde ser lido (a mensagem fica na barra de status).
    fn open_document(&mut self, path: &str) -> bool {
        match load_document(Path::new(path)) {
            Ok(doc) => {
                self.begin_single_project(path, doc);
                true
            }
            Err(error) => {
                self.message = format!("Não foi possível abrir: {error}");
                false
            }
        }
    }

    /// Projeto de uma tela só, sem manifesto — o comportamento de sempre. Salvar
    /// apontando para um `.aetherproj` é o que transforma o documento em projeto.
    fn begin_single_project(&mut self, path: &str, mut doc: DesignDocument) {
        let raiz = Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if !aether_core::valid_screen_name(&doc.name) {
            doc.name = AppProject::new(&raiz).start.clone();
        }
        let nome = doc.name.clone();
        let file = Path::new(path)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{nome}.aether"));
        let mut project = AppProject::new(&nome);
        project.name = raiz;
        project.start = nome.clone();
        project.screens = vec![ScreenRef {
            name: nome.clone(),
            file,
        }];
        self.esquecer_disco();
        self.project = project;
        self.semear_estampas();
        self.project_path = String::new();
        self.screen_active = nome;
        self.stored.clear();
        self.renaming = None;
        self.confirm_delete_screen = None;
        self.saved_document = doc.to_ron().unwrap_or_default();
        self.doc = doc;
        self.selection.deselect();
        self.history = CommandHistory::new();
        self.inspector = ObjectInspector::default();
        self.fontes_dirty = true;
        self.canvas.cancel_gesture();
        self.clear_handlers_buffer();
        self.jump_fn = None;
        self.jump_linha = None;
        self.style_gesture = None;
        self.clipboard.clear();
        self.file_path = path.to_string();
        self.jamais_salvo = false;
        self.message = format!("Projeto aberto: {}", self.file_path);
    }

    /// Abre um `.aetherproj`: o manifesto manda nas telas; a inicial vem para o
    /// editor e as demais entram quando você clica na aba.
    fn open_project_file(&mut self, path: &str) -> bool {
        let texto = match std::fs::read_to_string(path) {
            Ok(texto) => texto,
            Err(error) => {
                self.message = format!("Não foi possível abrir o projeto: {error}");
                return false;
            }
        };
        let project = match AppProject::from_ron(&texto) {
            Ok(project) => project,
            Err(error) => {
                self.message = format!("Projeto inválido: {error}");
                return false;
            }
        };
        let inicial = project.start.clone();
        self.esquecer_disco();
        self.project = project;
        self.semear_estampas();
        self.fontes_dirty = true;
        self.data_selected = None;
        self.data_undo = None;
        self.data_edit = None;
        self.data_edit_row.clear();
        self.fechar_edicoes_de_fonte();
        // O campo de origem pertence a uma fonte do projeto aberto: guardado daqui,
        // ele escreveria conector na fonte de um projeto que já era.
        self.data_origem.clear();
        self.data_origem_de.clear();
        self.data_operacao.clear();
        self.data_operacao_de.clear();
        self.confirm_escrita = None;
        self.data_feed = None;
        self.data_snapshot = self.bind_rows();
        self.project_path = path.to_string();
        self.stored.clear();
        self.clipboard.clear();
        self.renaming = None;
        self.confirm_delete_screen = None;
        self.jamais_salvo = false;
        self.adopt_screen(&inicial);
        self.reset_screen_editors();
        self.message = format!(
            "Projeto {} aberto — {} telas, inicial {inicial}.",
            self.project.name,
            self.project.screens.len()
        );
        true
    }

    // ---------- Projeto multi-tela (o form por unit do Delphi) ----------

    /// Pasta dos arquivos do projeto: a do manifesto, ou a do documento aberto
    /// enquanto ainda não há `.aetherproj`.
    fn project_folder(&self) -> PathBuf {
        let base = if self.project_path.is_empty() {
            &self.file_path
        } else {
            &self.project_path
        };
        Path::new(base)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf()
    }

    /// Com o manifesto, o `handlers.rs` é do app inteiro; sem ele cada documento
    /// tem o seu, e a troca de tela precisa trocar o buffer junto.
    fn shared_project(&self) -> bool {
        !self.project_path.is_empty() || self.project.screens.len() > 1
    }

    /// Pasta do app gerado: `<projeto>_app` ao lado do manifesto. Sem manifesto e
    /// com uma tela só continua sendo `<arquivo>_app` ao lado do `.aether`.
    fn app_dir(&self) -> PathBuf {
        if !self.shared_project() {
            return project_dir(&self.file_path);
        }
        app_dir_of(&self.project.name, &self.project_folder())
    }

    /// Toda tela do projeto com o documento de cada uma: a da frente é a que está
    /// em edição, as outras vêm do bolso da sessão ou do arquivo.
    fn project_docs(&self) -> Vec<(String, DesignDocument)> {
        let mut out = Vec::new();
        for tela in &self.project.screens {
            let nome = tela.name.clone();
            let doc = if nome == self.screen_active {
                self.doc.clone()
            } else if let Some(estado) = self.stored.get(&nome) {
                estado.doc.clone()
            } else {
                let caminho = self.screen_path(&nome);
                let mut doc = load_document(Path::new(&caminho))
                    .ok()
                    .unwrap_or_else(|| DesignDocument::new(&nome));
                doc.name = nome.clone();
                doc
            };
            out.push((nome, doc));
        }
        out
    }

    /// Abre o `handlers.rs` do app quando o projeto é multi-tela, o do documento
    /// quando é uma tela só.
    fn project_handlers_source(&self) -> String {
        if !self.shared_project() {
            return aether_codegen::handlers_source(&self.doc);
        }
        let docs = self.project_docs();
        let telas: Vec<aether_codegen::ProjectScreen<'_>> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        aether_codegen::project_handlers_source(&telas)
    }

    /// Mescla o buffer com os stubs que o app inteiro precisa.
    fn merge_handlers_buffer(&self, buffer: &str) -> String {
        if !self.shared_project() {
            return aether_codegen::merge_handlers(buffer, &self.doc);
        }
        let docs = self.project_docs();
        let telas: Vec<aether_codegen::ProjectScreen<'_>> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        aether_codegen::merge_handlers_project(buffer, &telas)
    }

    /// As telas que uma ação pode alcançar: todas menos a que está na frente.
    fn other_screens(&self) -> Vec<String> {
        if self.project.screens.len() < 2 {
            return Vec::new();
        }
        self.project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .filter(|nome| *nome != self.screen_active)
            .collect()
    }

    /// Um `handlers.rs` em edição não some quando você troca de aba.
    fn clear_handlers_buffer(&mut self) {
        if !self.shared_project() {
            self.handlers_buffer = None;
            self.handlers_dirty = false;
        }
    }

    fn screen_file(&self, nome: &str) -> String {
        self.project
            .file_of(nome)
            .unwrap_or("tela.aether")
            .to_string()
    }

    fn screen_path(&self, nome: &str) -> String {
        self.project_folder()
            .join(self.screen_file(nome))
            .display()
            .to_string()
    }

    /// Manda a tela ativa para o bolso, keyed pelo nome do projeto.
    fn stash_active(&mut self) {
        let nome = std::mem::take(&mut self.screen_active);
        let bolso = if self.shared_project() {
            (None, false)
        } else {
            (self.handlers_buffer.take(), self.handlers_dirty)
        };
        self.stored.insert(
            nome,
            ScreenState {
                doc: std::mem::take(&mut self.doc),
                saved: std::mem::take(&mut self.saved_document),
                history: std::mem::take(&mut self.history),
                file_path: std::mem::take(&mut self.file_path),
                handlers: bolso.0,
                handlers_dirty: bolso.1,
            },
        );
    }

    /// Traz uma tela para os campos ativos: do bolso se já foi aberta, do arquivo
    /// se ele existe, vazia se é a primeira vez. O nome do documento segue o
    /// manifesto, que é a autoridade do projeto.
    fn adopt_screen(&mut self, nome: &str) {
        self.screen_active = nome.to_string();
        if let Some(estado) = self.stored.remove(nome) {
            self.doc = estado.doc;
            self.saved_document = estado.saved;
            self.history = estado.history;
            self.file_path = estado.file_path;
            if !self.shared_project() {
                self.handlers_buffer = estado.handlers;
                self.handlers_dirty = estado.handlers_dirty;
            }
            return;
        }
        let caminho = self.screen_path(nome);
        // Sem arquivo é uma tela nova. Com um arquivo que não abre, a prancheta vazia não é o
        // desenho: gravá-la apagaria o trabalho que está no disco.
        let mut ilegivel = None;
        let mut doc = load_document(Path::new(&caminho)).unwrap_or_else(|erro| {
            ilegivel = Path::new(&caminho).exists().then_some(erro);
            DesignDocument::new(nome)
        });
        doc.name = nome.to_string();
        self.doc = doc;
        self.saved_document = self.doc.to_ron().unwrap_or_default();
        self.file_path = caminho;
        self.history = CommandHistory::new();
        self.clear_handlers_buffer();
        if let Some(erro) = ilegivel {
            self.marcar_ilegivel(nome, &erro);
        }
    }

    /// O que é por tela e não pode atravessar a troca: seleção, arrasto em curso,
    /// inspetor e o salto para a função do handler.
    fn reset_screen_editors(&mut self) {
        self.selection.deselect();
        self.canvas.cancel_gesture();
        self.inspector = ObjectInspector::default();
        self.fontes_dirty = true;
        self.jump_fn = None;
        self.jump_linha = None;
    }

    fn switch_screen(&mut self, nome: &str) {
        if !self.project.contains(nome) || self.screen_active == nome {
            return;
        }
        self.flush_inspector();
        self.flush_style_gesture();
        self.stash_active();
        self.adopt_screen(nome);
        self.reset_screen_editors();
        if !self.tela_ilegivel(nome) {
            self.message = format!(
                "Tela {nome} · {} telas no projeto",
                self.project.screens.len()
            );
        }
    }

    fn add_screen(&mut self, base: &str) -> String {
        self.flush_inspector();
        self.flush_style_gesture();
        let (lar, alt) = (
            self.doc.metadata.target_width,
            self.doc.metadata.target_height,
        );
        let tela = self.project.add_screen(base);
        let nome = tela.name.clone();
        self.desviar_do_disco(&nome);
        // O app tem uma aparência só: tema, modo e classes passam para a tela nova.
        let aparencia = (
            self.doc.theme.clone(),
            self.doc.mode,
            self.doc.styles.clone(),
        );
        self.stash_active();
        // A tela nova herda o viewport da que estava na frente: a prancheta não
        // muda de tamanho sozinha no meio do trabalho.
        let mut doc = DesignDocument::new(&nome);
        doc.metadata.target_width = lar;
        doc.metadata.target_height = alt;
        (doc.theme, doc.mode, doc.styles) = aparencia;
        self.screen_active = nome.clone();
        self.doc = doc;
        self.saved_document = self.doc.to_ron().unwrap_or_default();
        self.file_path = self.screen_path(&nome);
        self.history = CommandHistory::new();
        self.clear_handlers_buffer();
        self.reset_screen_editors();
        self.message = format!(
            "Tela {nome} criada — Ctrl+S grava em {}",
            self.screen_file(&nome)
        );
        nome
    }

    /// Duplica a tela inteira, conteúdo incluído. Os ids valem por documento,
    /// então a cópia entra limpa.
    fn duplicate_screen(&mut self, nome: &str) -> Option<String> {
        self.flush_inspector();
        self.flush_style_gesture();
        let mut doc = if self.screen_active == nome {
            self.doc.clone()
        } else {
            self.stored.get(nome)?.doc.clone()
        };
        let tela = self.project.clone_screen(nome)?;
        let novo = tela.name.clone();
        self.desviar_do_disco(&novo);
        doc.name = novo.clone();
        self.stash_active();
        self.screen_active = novo.clone();
        self.doc = doc;
        self.saved_document = self.doc.to_ron().unwrap_or_default();
        self.file_path = self.screen_path(&novo);
        self.history = CommandHistory::new();
        self.clear_handlers_buffer();
        self.reset_screen_editors();
        self.message = format!("Tela {novo} duplicada de {nome}");
        Some(novo)
    }

    /// Tira a tela do projeto. O arquivo `.aether` fica onde está — no Delphi o
    /// "Remove from project" também não apaga a unit do disco.
    fn remove_screen(&mut self, nome: &str) -> bool {
        self.flush_style_gesture();
        if let Err(error) = self.project.remove_screen(nome) {
            self.message = format!("Não foi possível remover a tela: {error}");
            return false;
        }
        let era_ativa = self.screen_active == nome;
        self.stored.remove(nome);
        self.message = if era_ativa {
            let alvo = self.project.screens[0].name.clone();
            self.screen_active = String::new();
            self.adopt_screen(&alvo);
            self.reset_screen_editors();
            format!("Tela {nome} removida — abrindo {alvo}. O arquivo ficou no disco.")
        } else {
            format!("Tela {nome} removida do projeto. O arquivo ficou no disco.")
        };
        true
    }

    fn set_start_screen(&mut self, nome: &str) {
        match self.project.set_start(nome) {
            Ok(()) => self.message = format!("Tela inicial: {nome} — o app abre por ela."),
            Err(error) => self.message = format!("Tela inicial inválida: {error}"),
        }
    }

    /// Troca o nome da tela e, junto, o arquivo — o `.aether` acompanha o form.
    fn rename_screen(&mut self, old: &str, novo: &str) -> bool {
        let definido = match self.project.rename_screen(old, novo) {
            Ok(definido) => definido,
            Err(error) => {
                self.message = format!("Não foi possível renomear: {error}");
                return false;
            }
        };
        if definido == old {
            self.message = format!("{old} já é o nome da tela.");
            return false;
        }
        self.desviar_do_disco(&definido);
        if let Some(mut estado) = self.stored.remove(old) {
            estado.doc.name = definido.clone();
            estado.file_path = self.screen_path(&definido);
            self.stored.insert(definido.clone(), estado);
        }
        if self.screen_active == old {
            self.doc.name = definido.clone();
            self.file_path = self.screen_path(&definido);
            self.screen_active = definido.clone();
        }
        self.message = format!(
            "Tela renomeada para {definido} ({}).",
            self.screen_file(&definido)
        );
        true
    }

    /// Ronda o nome digitado no inspetor: no Delphi, mexer na property Name do
    /// form renomeia a unit. Nome em conflito não apaga o trabalho — a tela fica
    /// com o nome antigo e só o título do documento acompanha a digitação.
    fn sync_screen_name(&mut self, anterior: &str) {
        let digitado = self.doc.name.clone();
        if digitado == anterior || self.screen_active != anterior {
            return;
        }
        self.rename_screen(anterior, &digitado);
    }

    /// RON da tela quando ela está na memória desta sessão; `None` para a tela que
    /// nunca foi aberta — essa já está fiel no disco.
    fn owned_ron(&self, nome: &str) -> Option<Result<String, String>> {
        if self.tela_ilegivel(nome) {
            return None;
        }
        let doc = if nome == self.screen_active {
            &self.doc
        } else {
            &self.stored.get(nome)?.doc
        };
        Some(
            doc.validate()
                .map_err(|error| error.to_string())
                .and_then(|()| doc.to_ron().map_err(|error| error.to_string())),
        )
    }

    /// Salva cada tela no seu arquivo e o manifesto quando ele existe. Um app com
    /// dez telas sai inteiro de um Ctrl+S, como no Delphi.
    fn save_project(&mut self) -> Result<usize, String> {
        self.flush_inspector();
        self.flush_style_gesture();
        self.pode_gravar()?;
        self.project.validate().map_err(|error| error.to_string())?;
        let nomes: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let mut gravadas = 0usize;
        for nome in nomes {
            let texto = match self.owned_ron(&nome) {
                Some(Ok(texto)) => texto,
                Some(Err(error)) => {
                    self.message = format!("Projeto inválido: {error}");
                    return Err(error);
                }
                None => continue,
            };
            let caminho = self.screen_path(&nome);
            agente::gravar_inteiro(Path::new(&caminho), &texto)?;
            gravadas += 1;
            if nome == self.screen_active {
                self.saved_document = texto;
            } else if let Some(estado) = self.stored.get_mut(&nome) {
                estado.saved = texto;
            }
        }
        if !self.project_path.is_empty() {
            let manifesto = self.project.to_ron().map_err(|error| error.to_string())?;
            agente::gravar_inteiro(Path::new(&self.project_path), &manifesto)?;
        }
        self.jamais_salvo = false;
        if self.handlers_dirty {
            self.gravar_handlers()?;
        }
        Ok(gravadas)
    }

    /// Ctrl+S: grava onde o projeto já mora. Sem caminho definido, ou com várias
    /// telas e nenhum manifesto, abre o diálogo para o usuário escolher a pasta.
    fn save_shortcut(&mut self) {
        if self.jamais_salvo || (self.project.screens.len() > 1 && self.project_path.is_empty()) {
            self.request_file(FileAction::Save);
            return;
        }
        match self.save_project() {
            Ok(gravadas) => {
                self.message = format!(
                    "{} em {}",
                    panel::plural(gravadas, "tela salva", "telas salvas"),
                    self.project_folder().display()
                );
            }
            Err(error) => self.message = format!("Não foi possível salvar: {error}"),
        }
    }

    /// Sujo? Vale para a tela ativa e para qualquer uma guardada no bolso.
    fn screen_is_dirty(&self, nome: &str) -> bool {
        if nome == self.screen_active {
            return self.is_dirty();
        }
        self.stored
            .get(nome)
            .is_some_and(|e| e.doc.to_ron().is_ok_and(|r| r != e.saved))
    }

    /// Traz a seleção para o componente desenhado com este nome — é onde o achado mora.
    /// `true` quando havia algo a selecionar.
    fn select_by_name(&mut self, nome: &str) -> bool {
        fn achar(node: &ComponentNode, nome: &str) -> Option<ComponentId> {
            if node.name.as_deref() == Some(nome) {
                return Some(node.id);
            }
            node.children.iter().find_map(|filho| achar(filho, nome))
        }
        let Some(id) = achar(&self.doc.root, nome) else {
            return false;
        };
        self.selection.select(id);
        true
    }

    /// O app gerado pode ser fechado pelo usuário; aqui o IDE percebe e libera o "Parar".
    fn poll_run(&mut self) {
        let antes = self.saida.fase;
        let escrevendo = self.saida.drenar();
        if antes == Fase::Compilando && self.saida.fase == Fase::Rodando {
            self.message = "App rodando — Ctrl+F5 para parar.".into();
        }
        let Some(child) = self.run_child.as_mut() else {
            return;
        };
        let status = match child.try_wait() {
            Ok(None) => return,
            Ok(Some(status)) => Some(status),
            Err(_) => None,
        };
        // Espera os canos esvaziarem: a última linha costuma ser a que explica a falha.
        if escrevendo {
            self.ctx.request_repaint();
            return;
        }
        self.run_child = None;
        let apk = self.saida.apk.is_some();
        if status.is_some_and(|s| s.success()) {
            if apk {
                self.saida.fase = Fase::Pronto;
                self.saida.visivel = true;
                self.message = "APK pronto — o caminho está na Saída.".into();
            } else {
                self.saida.fase = Fase::Encerrado;
                self.message = "App encerrado — F5 roda de novo.".into();
            }
            return;
        }
        let compilando = self.saida.fase == Fase::Compilando;
        self.saida.fase = Fase::Falhou;
        self.saida.visivel = true;
        self.message = "O app encerrou com erro — veja a Saída.".into();
        if !compilando {
            return;
        }
        self.message = if apk {
            "O APK não saiu — o motivo está na Saída.".into()
        } else {
            "O app não compilou — veja os erros na Saída.".into()
        };
        // Como no Delphi: o editor já abre na linha do primeiro erro do seu código.
        let no_codigo = self
            .saida
            .diagnosticos()
            .into_iter()
            .find(|erro| erro.arquivo.replace('\\', "/").ends_with("src/handlers.rs"));
        if let Some(erro) = no_codigo {
            self.ir_ao_erro(&erro.arquivo, erro.linha);
            self.message = format!("Não compilou, linha {}: {}", erro.linha, erro.mensagem);
        }
    }

    /// Gera o projeto, compila e abre o app no runtime nativo (F5). A saída fica no IDE.
    fn run_project(&mut self) {
        if self.sem_lugar() {
            self.salvar_antes(Depois::Rodar);
            return;
        }
        // O app aberto prende o executável: fecha antes de compilar o novo.
        if self.run_child.is_some() {
            self.stop_project();
        }
        self.generate_project();
        if self.message.starts_with("Não foi possível gerar") {
            return;
        }
        let dir = self.app_dir();
        if !dir.join("Cargo.toml").exists() {
            self.message = format!(
                "Projeto gerado não encontrado em {} — salve o documento primeiro.",
                dir.display()
            );
            return;
        }
        let mut comando = run_command(&dir);
        comando
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env("CARGO_TERM_COLOR", "never");
        // Um target só para todos os apps: o runtime compila uma vez, não uma por projeto.
        if std::env::var_os("CARGO_TARGET_DIR").is_none() {
            comando.env("CARGO_TARGET_DIR", target_dos_apps());
        }
        match comando.spawn() {
            Ok(mut child) => {
                self.saida.acompanhar(&mut child, self.ctx.clone());
                self.run_child = Some(child);
                self.message = format!("Compilando {} — Ctrl+F5 para parar.", dir.display());
            }
            Err(error) => {
                self.message = format!(
                    "Não foi possível rodar o cargo: {error}. O Rust está instalado (rustup.rs)?"
                );
            }
        }
    }

    /// Gera o projeto e monta o APK; com `instalar`, manda para o celular ligado por USB e
    /// abre. Quem trabalha é esta mesma IDE no modo `--apk`, e o que ela diz cai na Saída.
    fn gerar_apk(&mut self, instalar: bool) {
        if self.sem_lugar() {
            self.salvar_antes(Depois::Apk { instalar });
            return;
        }
        if self.run_child.is_some() {
            self.stop_project();
        }
        self.generate_project();
        if self.message.starts_with("Não foi possível gerar") {
            return;
        }
        let dir = self.app_dir();
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(erro) => {
                self.message = format!("Não achei o executável da IDE: {erro}");
                return;
            }
        };
        match comando_do_apk(&exe, &dir, instalar).spawn() {
            Ok(mut child) => {
                self.saida.acompanhar(&mut child, self.ctx.clone());
                self.saida.apk = Some(dir.join("apk"));
                self.run_child = Some(child);
                self.message = "Gerando o APK — Ctrl+F5 para parar.".into();
            }
            Err(erro) => self.message = format!("Não foi possível gerar o APK: {erro}"),
        }
    }

    /// Mata a árvore do processo: o `cargo run` deixa um filho no Windows.
    fn stop_project(&mut self) {
        let Some(child) = self.run_child.as_mut() else {
            self.message = "Nada rodando.".into();
            return;
        };
        let pid = child.id().to_string();
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid, "/T", "/F"])
                .output();
        }
        #[cfg(not(windows))]
        {
            let _ = child.kill();
        }
        let _ = child.wait();
        self.run_child = None;
        self.saida.fase = Fase::Encerrado;
        self.message = format!("Parado (pid {pid}).");
    }

    fn generate_project(&mut self) {
        if self.sem_lugar() {
            self.salvar_antes(Depois::Gerar);
            return;
        }
        self.flush_inspector();
        self.flush_style_gesture();
        // Só o que o autor digitou aqui manda no disco: um buffer apenas lido está velho
        // se outro editor mexeu no arquivo.
        let override_handlers = self
            .handlers_dirty
            .then(|| self.handlers_buffer.clone())
            .flatten();
        let dir = self.app_dir();
        let docs = self.project_docs();
        let telas: Vec<aether_codegen::ProjectScreen<'_>> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        let gerado = if self.shared_project() {
            write_project_app(&self.project, &telas, &dir, override_handlers.as_deref())
        } else if let Some((_, doc)) = docs.first() {
            write_project(doc, &dir, override_handlers.as_deref())
        } else {
            Err("o projeto não tem nenhuma tela".into())
        };
        match gerado {
            Ok((message, merged_handlers)) => {
                let soltas = self.nav_rows().iter().filter(|linha| linha.solto).count();
                let quebradas = self
                    .bind_rows()
                    .iter()
                    .filter(|linha| linha.quebrado)
                    .count();
                self.message = if soltas > 0 && quebradas > 0 {
                    format!(
                        "{message} · {soltas} ações apontam tela fora do projeto · {quebradas} ligações sem fonte"
                    )
                } else if soltas > 0 {
                    format!("{message} · {soltas} ações apontam tela fora do projeto")
                } else if quebradas > 0 {
                    format!(
                        "{message} · {quebradas} ligações apontam fonte ou coluna que não existe"
                    )
                } else {
                    message
                };
                if quebradas > 0 {
                    self.data_window = true;
                    self.data_refresh = 0;
                }
                match merged_handlers {
                    Some(handlers) => self.handlers_buffer = Some(handlers),
                    // Arquivo recém-criado: o editor relê o que acabou de nascer.
                    None => self.handlers_buffer = None,
                }
                self.handlers_dirty = false;
                self.marcar_disco();
            }
            Err(error) => self.message = format!("Não foi possível gerar o projeto: {error}"),
        }
    }

    fn toggle_code(&mut self) {
        if self.code_window {
            self.code_window = false;
            return;
        }
        self.flush_inspector();
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        self.code_window = true;
    }

    /// O buffer do editor é a fonte enquanto aberto; disco só quando limpo.
    fn load_handlers(&mut self) {
        if self.handlers_dirty {
            return;
        }
        let path = handlers_de_partida(&self.app_dir());
        self.handlers_buffer = Some(match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => self.project_handlers_source(),
        });
        self.marcar_disco();
    }

    /// Delphi-like: abre `handlers.rs` na função do evento, criando o vínculo
    /// explícito quando o componente ainda não tem handler para o evento.
    fn open_handler_for(&mut self, id: ComponentId, event: &str) {
        let Some(mut name) = aether_codegen::handler_for_event(&self.doc, id, event) else {
            self.message = "Este evento ainda não é disparado pelo runtime desktop.".into();
            return;
        };
        let atribuido = self
            .doc
            .root
            .find(id)
            .is_some_and(|node| node.events.iter().any(|b| b.event_name == event));
        // Num projeto, o `Entrar` de cada tela tem a sua função, como em cada form.
        if !atribuido && let Some(do_projeto) = self.nome_do_evento_no_projeto(id, event) {
            name = do_projeto;
        }
        self.bind_event(id, event, &name);
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        if let Some(buffer) = self.handlers_buffer.take() {
            let needle = format!("fn {name}(");
            if buffer.contains(&needle) {
                self.handlers_buffer = Some(buffer);
            } else {
                self.handlers_buffer = Some(self.merge_handlers_buffer(&buffer));
                self.handlers_dirty = true;
            }
        }
        self.jump_fn = Some(name);
        self.jump_linha = None;
        self.code_window = true;
    }

    fn nome_do_evento_no_projeto(&self, id: ComponentId, event: &str) -> Option<String> {
        if !self.shared_project() {
            return None;
        }
        let docs = self.project_docs();
        let telas: Vec<aether_codegen::ProjectScreen<'_>> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        aether_codegen::nome_no_projeto(&telas, &self.screen_active, id, event)
    }

    fn open_default_handler(&mut self, id: ComponentId) {
        if let Some((event, _)) = aether_codegen::default_event_handler(&self.doc, id) {
            self.open_handler_for(id, &event);
        } else {
            self.message = "Este componente não tem eventos no runtime desktop.".into();
        }
    }

    fn bind_event(&mut self, id: ComponentId, event: &str, name: &str) {
        let Some(node) = self.doc.root.find(id) else {
            return;
        };
        if node
            .events
            .iter()
            .any(|binding| binding.event_name == event)
        {
            return;
        }
        let mut updated = node.clone();
        updated.events.push(EventBinding {
            source: id,
            event_name: event.to_string(),
            handler: EventHandler::CallFunction(name.to_string()),
            nav: None,
            cursor: None,
        });
        self.history.execute(
            Box::new(UpdateComponentCommand::new(updated)),
            &mut self.doc,
        );
    }

    fn save_handlers(&mut self) {
        if self.sem_lugar() {
            self.request_file(FileAction::Save);
            return;
        }
        match self.gravar_handlers() {
            Ok(()) => {
                self.message = format!("handlers.rs salvo em {}", self.app_dir().display());
            }
            Err(error) => {
                self.message = format!("Não foi possível salvar handlers.rs: {error}");
            }
        }
    }

    /// Escreve o buffer no projeto do app, criando a pasta se ainda não foi gerado.
    fn gravar_handlers(&mut self) -> Result<(), String> {
        let Some(buffer) = self.handlers_buffer.clone() else {
            return Ok(());
        };
        let src = self.app_dir().join("src");
        std::fs::create_dir_all(&src).map_err(|error| error.to_string())?;
        let merged = self.merge_handlers_buffer(&buffer);
        std::fs::write(src.join("handlers.rs"), &merged).map_err(|error| error.to_string())?;
        self.handlers_buffer = Some(merged);
        self.handlers_dirty = false;
        self.marcar_disco();
        Ok(())
    }

    /// Undo/redo passam pelo mesmo candado: um gesto de tema em aberto vira passo
    /// de histórico antes de a pilha se mexer, senão a ordem ficaria trocada.
    fn undo_step(&mut self) {
        self.flush_style_gesture();
        self.history.undo(&mut self.doc);
    }

    fn redo_step(&mut self) {
        self.flush_style_gesture();
        self.history.redo(&mut self.doc);
    }
}

/// Nome de classe aceitável: sem espaços nem colchetes, para não quebrar a
/// lista de utilitários do inspetor.
fn class_name_ok(name: &str) -> bool {
    !name.trim().is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Cor do documento no formato do egui, sem mexer nos canais sRGB.
fn egui_color(color: Color) -> egui::Color32 {
    let [r, g, b, a] = color.to_rgba_bytes();
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Nome do token em coluna fixa; sobreposições do autor vêm em destaque.
fn token_name(ui: &mut egui::Ui, name: &str, overridden: bool) {
    ui.add_sized(
        [92.0, 18.0],
        egui::Label::new(
            RichText::new(name)
                .monospace()
                .size(12.0)
                .color(if overridden { TEXT } else { MUTED }),
        )
        .truncate(),
    );
}

fn reset_button(ui: &mut egui::Ui) -> egui::Response {
    ui.button("↺")
        .on_hover_text("Voltar para o valor da escala padrão")
}

/// Nome livre para um token novo do editor de Tema.
fn next_token_name(theme: &Theme) -> String {
    let mut index = 1;
    while theme.colors.contains_key(&format!("cor-{index}"))
        || theme.dark_colors.contains_key(&format!("cor-{index}"))
    {
        index += 1;
    }
    format!("cor-{index}")
}

/// Nome livre para uma classe nova da biblioteca de estilos.
fn next_class_name(sheet: &StyleSheet) -> String {
    let mut index = 1;
    while sheet.classes.contains_key(&format!("classe-{index}")) {
        index += 1;
    }
    format!("classe-{index}")
}

/// Pasta do projeto gerado: ao lado do documento salvo, `<nome>_app`.
/// O F9 do Delphi: `cargo run` no projeto gerado, em console próprio para o
/// usuário ver o build e o stdout do app enquanto o IDE continua respondendo.
fn run_command(dir: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("cargo");
    cmd.arg("run").current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// A IDE chamada de novo, sem janela, para montar o APK do app gerado em `dir`.
fn comando_do_apk(exe: &Path, dir: &Path, instalar: bool) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(if instalar { "--instalar" } else { "--apk" })
        .arg(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("CARGO_TERM_COLOR", "never");
    if std::env::var_os("CARGO_TARGET_DIR").is_none() {
        cmd.env("CARGO_TARGET_DIR", target_dos_apps());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn target_dos_apps() -> PathBuf {
    pacote::raiz().join("target").join("apps")
}

/// Onde um projeto novo nasce quando o autor só aperta "Salvar": uma pasta própria,
/// para as telas, o manifesto e o app gerado ficarem juntos.
fn caminho_sugerido() -> String {
    let casa = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let base = casa.join("Documents").join("Aether");
    let nome = (1..)
        .map(|i| {
            if i == 1 {
                "meu_app".to_string()
            } else {
                format!("meu_app_{i}")
            }
        })
        .find(|nome| !base.join(nome).exists())
        .unwrap_or_else(|| "meu_app".into());
    base.join(&nome)
        .join(format!("{nome}.aetherproj"))
        .display()
        .to_string()
}

/// A janela de arquivos do sistema.
fn procurar(acao: FileAction, atual: &str) -> Option<String> {
    let mut janela = rfd::FileDialog::new().add_filter("Projeto Aether", &["aetherproj", "aether"]);
    let atual = Path::new(atual);
    if let Some(pasta) = atual.parent().filter(|p| p.is_dir()) {
        janela = janela.set_directory(pasta);
    }
    let escolhido = match acao {
        FileAction::Open => janela.pick_file(),
        FileAction::Save => {
            if let Some(nome) = atual.file_name() {
                janela = janela.set_file_name(nome.to_string_lossy());
            }
            janela.save_file()
        }
    };
    escolhido.map(|p| p.display().to_string())
}

fn project_dir(file_path: &str) -> PathBuf {
    let path = Path::new(file_path);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "tela".into());
    let name = if stem.to_lowercase().ends_with("_app") {
        stem
    } else {
        format!("{stem}_app")
    };
    path.parent().unwrap_or(Path::new(".")).join(name)
}

fn runtime_path() -> String {
    let dir = pacote::raiz().join("crates").join("aether-runtime");
    dir.display().to_string().replace('\\', "/")
}

/// Escreve os arquivos do projeto; `handlers.rs` existente é mesclado,
/// nunca reescrito — a lógica do usuário pertence a ele. Quando o editor de
/// código do IDE tem um buffer, ele é a base da mesclagem (não o disco).
/// Retorna a mensagem e o conteúdo final de `handlers.rs` quando existia base.
fn write_project(
    doc: &DesignDocument,
    dir: &Path,
    handlers_override: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let config = aether_codegen::CodegenConfig {
        project_name: aether_codegen::snake_case(&doc.name),
        runtime_path: runtime_path(),
    };
    let base = base_dos_handlers(dir, handlers_override)?;
    let files = aether_codegen::generate_com(doc, &config, &escritas_em(&base))?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let mut handlers_merged = false;
    let mut handlers_out: Option<String> = None;
    for file in &files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let content = if file.path == "src/handlers.rs" {
            match &base {
                Some(existing) => {
                    let merged = aether_codegen::merge_handlers(existing, doc);
                    handlers_merged = merged != *existing;
                    handlers_out = Some(merged.clone());
                    merged
                }
                None => file.content.clone(),
            }
        } else {
            file.content.clone()
        };
        std::fs::write(&path, content).map_err(|error| error.to_string())?;
    }
    pacote::semear_lock(&pacote::raiz(), dir);
    Ok((
        format!(
            "{} arquivos gerados em {}{}",
            files.len(),
            dir.display(),
            if handlers_merged {
                " · handlers.rs mesclado"
            } else {
                ""
            }
        ),
        handlers_out,
    ))
}

/// De onde a mesclagem parte: o buffer do editor quando há um, senão o arquivo no disco.
fn base_dos_handlers(dir: &Path, do_editor: Option<&str>) -> Result<Option<String>, String> {
    if let Some(texto) = do_editor {
        return Ok(Some(texto.to_string()));
    }
    let path = handlers_de_partida(dir);
    if !path.exists() {
        return Ok(None);
    }
    std::fs::read_to_string(&path)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// O `handlers.rs` do app; enquanto ele não existe, o que veio ao lado do projeto — é
/// como um exemplo baixado abre já com o código dele.
fn handlers_de_partida(dir: &Path) -> PathBuf {
    let do_app = dir.join("src").join("handlers.rs");
    if do_app.exists() {
        return do_app;
    }
    dir.parent()
        .map(|pasta| pasta.join("handlers.rs"))
        .filter(|ao_lado| ao_lado.is_file())
        .unwrap_or(do_app)
}

fn escritas_em(base: &Option<String>) -> std::collections::HashSet<String> {
    base.as_deref()
        .map(aether_codegen::funcoes_escritas)
        .unwrap_or_default()
}

/// "Salvar como" com outro nome muda a pasta do app: o `handlers.rs` e o `icone.png`
/// são do projeto e vão junto. O que já existe no destino fica como está.
fn levar_para_o_nome_novo(
    (app, pasta): (&Path, &Path),
    (app_novo, pasta_nova): (&Path, &Path),
) -> std::io::Result<()> {
    let arquivos = [
        (
            handlers_de_partida(app),
            app_novo.join("src").join("handlers.rs"),
        ),
        (pasta.join("icone.png"), pasta_nova.join("icone.png")),
    ];
    for (de, para) in arquivos {
        if de.is_file() && !para.exists() {
            if let Some(destino) = para.parent() {
                std::fs::create_dir_all(destino)?;
            }
            std::fs::copy(&de, &para)?;
        }
    }
    Ok(())
}

/// Pasta do app gerado a partir do nome do projeto e da pasta onde ele mora.
/// O sufixo `_app` é o mesmo de [`project_dir`], para o `rodar.bat` achar os dois.
fn app_dir_of(nome: &str, pasta: &Path) -> PathBuf {
    let stem = aether_codegen::snake_case(nome);
    let name = if stem.to_lowercase().ends_with("_app") {
        stem
    } else {
        format!("{stem}_app")
    };
    pasta.join(name)
}

/// Escreve o app multi-tela: `Cargo.toml`, um `main.rs` com o registro de telas,
/// um módulo por form e o `handlers.rs` do usuário — mesclado, nunca reescrito.
/// Retorna a mensagem e o conteúdo final de `handlers.rs` quando existia base.
fn write_project_app(
    project: &AppProject,
    screens: &[aether_codegen::ProjectScreen<'_>],
    dir: &Path,
    handlers_override: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let config = aether_codegen::CodegenConfig {
        project_name: aether_codegen::snake_case(&project.name),
        runtime_path: runtime_path(),
    };
    let base = base_dos_handlers(dir, handlers_override)?;
    let files =
        aether_codegen::generate_project_com(project, screens, &config, &escritas_em(&base))?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let mut handlers_merged = false;
    let mut handlers_out: Option<String> = None;
    for file in &files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let content = if file.path == "src/handlers.rs" {
            match &base {
                Some(existing) => {
                    let merged = aether_codegen::merge_handlers_project(existing, screens);
                    handlers_merged = merged != *existing;
                    handlers_out = Some(merged.clone());
                    merged
                }
                None => file.content.clone(),
            }
        } else {
            file.content.clone()
        };
        std::fs::write(&path, content).map_err(|error| error.to_string())?;
    }
    pacote::semear_lock(&pacote::raiz(), dir);
    Ok((
        format!(
            "{} arquivos do app gerados em {}{}",
            files.len(),
            dir.display(),
            if handlers_merged {
                " · handlers.rs mesclado"
            } else {
                ""
            }
        ),
        handlers_out,
    ))
}

/// `aether-ide --gerar loja.aetherproj`: o app inteiro, com uma tela por módulo.
/// As telas que não estão abertas no IDE vêm do arquivo indicado pelo manifesto.
fn generate_manifesto(path: &str) -> Cli {
    match gerar_app(Path::new(path)) {
        Ok((message, _)) => {
            println!("{message}");
            Cli::Exit(0)
        }
        Err(error) => {
            eprintln!("Não foi possível gerar o app: {error}");
            Cli::Exit(1)
        }
    }
}

/// Gera o app de um `.aetherproj` do disco. Devolve a mensagem e a pasta gerada.
fn gerar_app(path: &Path) -> Result<(String, PathBuf), String> {
    let texto =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let project = AppProject::from_ron(&texto).map_err(|error| error.to_string())?;
    let pasta = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut docs = Vec::new();
    for tela in &project.screens {
        let caminho = pasta.join(&tela.file);
        let mut doc =
            load_document(&caminho).map_err(|error| format!("{}: {error}", caminho.display()))?;
        doc.name = tela.name.clone();
        docs.push((tela.name.clone(), doc));
    }
    let screens: Vec<aether_codegen::ProjectScreen<'_>> = docs
        .iter()
        .map(|(nome, doc)| (nome.as_str(), doc))
        .collect();
    let destino = app_dir_of(&project.name, pasta);
    let (message, _) = write_project_app(&project, &screens, &destino, None)?;
    Ok((message, destino))
}

impl eframe::App for AetherIde {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.desenhar_quadro(ctx);
    }
}

impl AetherIde {
    /// Um quadro, na janela do `eframe` ou na encaixada.
    fn desenhar_quadro(&mut self, ctx: &egui::Context) {
        self.quadro += 1;
        self.ctx = ctx.clone();
        self.atender_encaixe(ctx);
        self.vigiar_disco(ctx);
        self.sincronizar_celular(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.sair_liberado && self.pendente() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_sair = true;
        }
        self.poll_run();
        self.poll_fontes();
        self.regar_vencidas();
        let text_editing = ctx.wants_keyboard_input();
        let panel_frame = egui::Frame::new()
            .fill(SURFACE)
            .inner_margin(egui::Margin::symmetric(10, 4));
        // A carcaça se declara de fora para dentro: painéis de borda antes do
        // central, e o que sobra é janela por cima.
        self.draw_menu_bar(ctx, panel_frame);
        self.draw_toolbar(ctx, panel_frame);
        self.draw_status_bar(ctx);
        self.draw_output(ctx);
        self.draw_toolbox(ctx);
        self.draw_inspector(ctx);
        self.draw_central(ctx);

        self.handle_shortcuts(ctx, text_editing);
        if let Some(id) = self.selection.primary()
            && self.doc.root.find(id).is_none()
        {
            self.selection.deselect();
        }
        self.show_file_dialog(ctx);
        self.show_screen_windows(ctx);
        self.show_theme_window(ctx);
        self.show_celular_window(ctx);
        self.show_conflito_window(ctx);
        self.show_styles_window(ctx);
        self.show_nav_window(ctx);
        self.show_acoes_window(ctx);
        self.show_data_window(ctx);
        self.show_validar_window(ctx);
        self.show_bibliotecas_window(ctx);
        self.show_icone_window(ctx);
        self.show_componente_windows(ctx);
        self.show_ajuda_window(ctx);
        self.draw_confirm_new(ctx);
        self.draw_confirm_sair(ctx);
        self.draw_confirm_gravar(ctx);
        self.draw_confirm_escrita(ctx);
        self.draw_options(ctx);
        // Um quadro sem mudança no token encerrou o gesto do slider/teclado.
        let ocioso = self
            .style_gesture
            .as_ref()
            .is_some_and(|gesto| self.quadro > gesto.quadro);
        if ocioso {
            self.flush_style_gesture();
        }
        // A fonte viva acorda a janela: sem isso o egui dorme e o prazo não vence.
        if let Some(atras) = self.proxima_recarga() {
            ctx.request_repaint_after(atras);
        }
    }
}

fn load_document(path: &Path) -> Result<DesignDocument, String> {
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > 2 * 1024 * 1024 {
        return Err("Arquivo excede o limite de 2 MiB.".into());
    }
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    DesignDocument::from_ron(&text).map_err(|error| error.to_string())
}

fn main() -> eframe::Result<()> {
    let startup = match parse_cli() {
        Cli::Window(file) => file,
        Cli::Encaixada { pai, projeto } => {
            let codigo = encaixe::abrir(pai, projeto).map_or_else(
                |erro| {
                    eprintln!("aether-ide --encaixada: {erro}");
                    1
                },
                |()| 0,
            );
            std::process::exit(codigo);
        }
        Cli::Exit(code) => std::process::exit(code),
    };
    if let Some(pasta) = options_path().parent() {
        agente::anunciar(pasta);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Aether IDE")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([900.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Aether IDE",
        options,
        Box::new(move |cc| {
            design::configure(&cc.egui_ctx);
            let mut app = AetherIde::default();
            match startup {
                Some(path) => {
                    app.open_any(&path);
                }
                None => app.abrir_teste(),
            }
            if app.options.espelho {
                app.ligar_celular();
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Debug)]
enum Cli {
    /// Abrir a janela, opcionalmente já com um documento carregado.
    Window(Option<String>),
    /// A janela dentro da de outro programa (`encaixe`).
    Encaixada { pai: isize, projeto: String },
    /// Modo sem janela: imprime o resultado e sai com este código.
    Exit(i32),
}

fn parse_cli() -> Cli {
    cli_action(&std::env::args().skip(1).collect::<Vec<_>>())
}

/// `aether-ide [arquivo.aether]` abre a janela com o documento;
/// `aether-ide --gerar arquivo.aether` só regera o projeto Rust ao lado do arquivo
/// e sai — é como `rodar.bat` atualiza o app de exemplo sem depender de clique.
/// `aether-ide --validar arquivo.aetherproj` roda a sonda e imprime o relatório, saindo
/// com código diferente de zero quando algo bloqueia: a mesma porta do `aether-valida`.
/// `aether-ide --mcp [arquivo.aetherproj]` atende agentes pela entrada e saída padrão.
/// `aether-ide --encaixada <janela> <arquivo.aetherproj>` abre dentro da janela de outro programa.
fn cli_action(args: &[String]) -> Cli {
    if let [primeiro, resto @ ..] = args
        && primeiro == "--encaixada"
    {
        return match resto {
            [pai, projeto] if pai.parse::<isize>().is_ok_and(|pai| pai != 0) => Cli::Encaixada {
                pai: pai.parse().unwrap_or_default(),
                projeto: projeto.clone(),
            },
            _ => {
                eprintln!("Uso: aether-ide --encaixada <janela> <arquivo.aetherproj>");
                Cli::Exit(2)
            }
        };
    }
    let mut generate = false;
    let mut validate = false;
    let mut apk = false;
    let mut instalar = false;
    let mut mcp = false;
    let mut file: Option<String> = None;
    for arg in args {
        if arg == "--apk" {
            apk = true;
        } else if arg == "--instalar" {
            apk = true;
            instalar = true;
        } else if arg == "--gerar" {
            generate = true;
        } else if arg == "--validar" {
            validate = true;
        } else if arg == "--mcp" {
            mcp = true;
        } else if file.is_none() {
            file = Some(arg.clone());
        }
    }
    if mcp {
        return Cli::Exit(agente::servir(file.map(PathBuf::from)));
    }
    let Some(path) = file else {
        if generate || validate || apk {
            eprintln!(
                "Uso: aether-ide [--gerar|--validar|--apk|--instalar] \
                 <arquivo.aether|arquivo.aetherproj>\n     aether-ide --mcp [arquivo.aetherproj]"
            );
            return Cli::Exit(2);
        }
        return Cli::Window(None);
    };
    if validate {
        return if aether_runtime::validar::conferir_todos(std::slice::from_ref(&path)) {
            eprintln!("a validação encontrou bloqueios em {path}.");
            Cli::Exit(1)
        } else {
            println!("validação ok: as ações levam aonde o desenho manda.");
            Cli::Exit(0)
        };
    }
    if apk {
        return Cli::Exit(empacotar(Path::new(&path), instalar));
    }
    if !generate {
        return Cli::Window(Some(path));
    }
    // Um `.aetherproj` gera o app inteiro: um módulo por tela e o registro que o
    // `app.goto`, `app.push` e `app.back` consultam em tempo de execução.
    if Path::new(&path)
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("aetherproj"))
    {
        return generate_manifesto(&path);
    }
    let doc = match load_document(Path::new(&path)) {
        Ok(doc) => doc,
        Err(error) => {
            eprintln!("Não foi possível abrir {path}: {error}");
            return Cli::Exit(1);
        }
    };
    match write_project(&doc, &project_dir(&path), None) {
        Ok((message, _)) => {
            println!("{message}");
            Cli::Exit(0)
        }
        Err(error) => {
            eprintln!("Não foi possível gerar o projeto: {error}");
            Cli::Exit(1)
        }
    }
}

/// Onde o `--gerar` escreve o app: pelo nome do projeto, ou pelo nome do desenho solto.
fn pasta_gerada(caminho: &Path) -> PathBuf {
    let manifesto = std::fs::read_to_string(caminho)
        .ok()
        .and_then(|texto| AppProject::from_ron(&texto).ok());
    match manifesto {
        Some(projeto) => {
            let pasta = caminho
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            app_dir_of(&projeto.name, pasta)
        }
        None => project_dir(&caminho.to_string_lossy()),
    }
}

/// `--apk` e `--instalar`: monta o APK do app já gerado (uma pasta) ou gera antes (um
/// desenho ou manifesto). É o mesmo caminho que o menu da IDE chama, com a saída na tela.
fn empacotar(caminho: &Path, instalar: bool) -> i32 {
    use std::io::Write as _;
    // Uma linha por vez, na hora: a Saída da IDE acompanha por este cano.
    let diga = |linha: &str| {
        println!("{linha}");
        let _ = std::io::stdout().flush();
    };
    let pasta = if caminho.is_dir() {
        caminho.to_path_buf()
    } else {
        let gerar = cli_action(&["--gerar".into(), caminho.to_string_lossy().into_owned()]);
        if !matches!(gerar, Cli::Exit(0)) {
            return 1;
        }
        pasta_gerada(caminho)
    };
    let resultado = aether_apk::Ferramentas::achar().and_then(|ferramentas| {
        let app = aether_apk::App::ler(&pasta)?;
        let apk = aether_apk::montar(&app, &ferramentas, &diga)?;
        diga(&format!("APK pronto: {}", apk.display()));
        if instalar {
            aether_apk::instalar(&app, &ferramentas, &diga)?;
            diga("App aberto no celular.");
        }
        Ok(())
    });
    match resultado {
        Ok(()) => 0,
        Err(erro) => {
            diga(&format!("error: {erro}"));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{AddComponentCommand, ComponentType, NavMode, NavTarget};

    #[test]
    fn copiar_e_colar_preservam_arvore_e_unem_nomes_ids() {
        let mut app = AetherIde::default();
        let mut grupo = ComponentNode::new(ComponentType::Container).with_name("Grupo");
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        botao.events.push(EventBinding {
            source: grupo.id,
            event_name: "onClick".into(),
            handler: EventHandler::CallFunction("ok".into()),
            nav: Some(NavTarget::to("Cadastro", NavMode::Push)),
            cursor: None,
        });
        grupo.children.push(botao);
        let id_grupo = grupo.id;
        app.doc.root.children.push(grupo);
        app.selection.select(id_grupo);
        app.copy_selection();
        assert!(app.message.starts_with("Copiado: 1"));
        app.paste_clipboard();
        assert_eq!(app.doc.root.children.len(), 2);
        let colado = &app.doc.root.children[1];
        assert_ne!(colado.id, id_grupo);
        assert_eq!(colado.name.as_deref(), Some("Grupo_copia"));
        assert_eq!((colado.layout.x, colado.layout.y), (16.0, 16.0));
        assert_eq!(colado.children.len(), 1);
        assert_eq!(colado.children[0].name.as_deref(), Some("Ok_copia"));
        assert_eq!(colado.children[0].events[0].source, colado.id);
        assert!(app.selection.is_selected(colado.id));
        // Um Ctrl+Z desfaz o colado inteiro.
        assert_eq!(app.history.undo_count(), 1);
        assert!(app.history.undo(&mut app.doc));
        assert_eq!(app.doc.root.children.len(), 1);
    }

    #[test]
    fn duplicar_funciona_sem_area_de_transferencia() {
        let mut app = AetherIde::default();
        let botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id = botao.id;
        let original = botao.clone();
        app.doc.root.children.push(botao);
        app.selection.select(id);
        app.duplicate_selection();
        assert_eq!(app.doc.root.children.len(), 2);
        assert!(app.clipboard.is_empty());
        assert_eq!(app.doc.root.children[1].name.as_deref(), Some("Ok_copia"));
        app.clipboard.push((id, original));
        app.copy_selection();
        assert!(app.message.starts_with("Copiado: 1"));
        app.duplicate_selection();
        assert_eq!(app.doc.root.children.len(), 3);
        assert_eq!(app.clipboard.len(), 1);
    }

    #[test]
    fn colar_sem_copiar_e_novo_documento_limparam_o_aviso() {
        let mut app = AetherIde::default();
        app.paste_clipboard();
        assert!(app.message.starts_with("Nada para colar"));
        let botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id = botao.id;
        app.doc.root.children.push(botao);
        app.selection.select(id);
        app.copy_selection();
        assert_eq!(app.clipboard.len(), 1);
        app.new_document();
        assert!(app.clipboard.is_empty());
        // Nome repetido ganha sufixo numérico, não sobrescreve o existente.
        let mut app = AetherIde::default();
        for nome in ["Ok", "Ok_copia"] {
            app.doc
                .root
                .children
                .push(ComponentNode::new(ComponentType::Button).with_name(nome));
        }
        let usados = app.used_names();
        let mut usados = usados;
        assert_eq!(free_name("Ok", &mut usados), "Ok_copia2");
    }

    #[test]
    fn selecao_multi_copia_so_os_topos() {
        let mut app = AetherIde::default();
        let mut grupo = ComponentNode::new(ComponentType::Container).with_name("Grupo");
        let botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id_botao = botao.id;
        grupo.children.push(botao);
        let id_grupo = grupo.id;
        app.doc.root.children.push(grupo);
        app.selection.toggle(id_grupo);
        app.selection.toggle(id_botao);
        let pego = app.selection_snapshot();
        assert_eq!(
            pego.len(),
            1,
            "filho de selecionado não deve ser copiado à parte"
        );
        assert_eq!(pego[0].1.id, id_grupo);
    }
    #[test]
    fn setas_movem_e_esticam_a_selecao_em_um_passo_cada() {
        let mut app = AetherIde::default();
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        botao.layout.x = 100.0;
        botao.layout.y = 100.0;
        botao.layout.width = Dimension::Px(120.0);
        botao.layout.height = Dimension::Px(44.0);
        let id = botao.id;
        app.doc.root.children.push(botao);
        app.selection.select(id);
        app.nudge_selection(NudgeOp::Move { dx: 1.0, dy: 0.0 }, 8.0);
        let node = app.doc.root.find(id).unwrap();
        assert_eq!(node.layout.x, 108.0);
        assert_eq!(node.layout.y, 100.0);
        assert!(app.message.contains("+8"));
        // Ctrl+seta anda 1 px e cada tecla e um passo de undo.
        app.nudge_selection(NudgeOp::Move { dx: 1.0, dy: 0.0 }, 1.0);
        assert_eq!(app.doc.root.find(id).unwrap().layout.x, 109.0);
        assert_eq!(app.history.undo_count(), 2);
        app.nudge_selection(NudgeOp::Resize { dw: 0.0, dh: -1.0 }, 8.0);
        let node = app.doc.root.find(id).unwrap();
        assert_eq!(
            (node.layout.width, node.layout.height),
            (Dimension::Px(120.0), Dimension::Px(36.0))
        );
        assert_eq!(node.layout.x, 109.0);
        while app.history.undo(&mut app.doc) {}
        let node = app.doc.root.find(id).unwrap();
        assert_eq!(
            (node.layout.x, node.layout.y, node.layout.width),
            (100.0, 100.0, Dimension::Px(120.0))
        );
    }

    #[test]
    fn seta_nao_mexe_em_quem_nao_tem_tamanho_fixo() {
        let mut app = AetherIde::default();
        let mut auto = ComponentNode::new(ComponentType::Container).with_name("Caixa");
        auto.layout.width = Dimension::Px(200.0);
        let id = auto.id;
        app.doc.root.children.push(auto);
        app.selection.select(id);
        app.nudge_selection(NudgeOp::Resize { dw: 0.0, dh: 1.0 }, 8.0);
        assert_eq!(
            app.doc.root.find(id).unwrap().layout.height,
            Dimension::Auto
        );
        app.nudge_selection(NudgeOp::Move { dx: 0.0, dy: 1.0 }, 8.0);
        assert_eq!(app.doc.root.find(id).unwrap().layout.y, 8.0);
        app.selection.deselect();
        app.nudge_selection(NudgeOp::Move { dx: 1.0, dy: 0.0 }, 8.0);
        assert!(app.message.starts_with("Selecione componentes"));
        assert_eq!(app.history.undo_count(), 2);
    }

    #[test]
    fn ordem_de_pintura_segue_os_filhos_do_pai() {
        let mut app = AetherIde::default();
        let mut ids = Vec::new();
        for nome in ["Um", "Dois", "Tres"] {
            let node = ComponentNode::new(ComponentType::Button).with_name(nome);
            ids.push(node.id);
            app.doc.root.children.push(node);
        }
        let ordem = |app: &AetherIde| -> Vec<ComponentId> {
            app.doc.root.children.iter().map(|n| n.id).collect()
        };
        app.selection.select(ids[0]);
        app.order_selection(true);
        assert_eq!(ordem(&app), vec![ids[1], ids[2], ids[0]]);
        assert!(app.history.undo(&mut app.doc));
        assert_eq!(ordem(&app), ids);
        // Grupo enviado para tras mantem a pilha relativa (Dois atras de Tres).
        app.selection.deselect();
        app.selection.toggle(ids[1]);
        app.selection.toggle(ids[2]);
        app.order_selection(false);
        assert_eq!(ordem(&app), vec![ids[1], ids[2], ids[0]]);
        assert_eq!(app.history.undo_count(), 1);
        assert!(app.history.undo(&mut app.doc));
        assert_eq!(ordem(&app), ids);
    }

    #[test]
    fn selecionar_tudo_pega_so_o_topo_da_tela() {
        let mut app = AetherIde::default();
        let mut grupo = ComponentNode::new(ComponentType::Container).with_name("Grupo");
        let filho = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id_filho = filho.id;
        grupo.children.push(filho);
        let id_grupo = grupo.id;
        app.doc.root.children.push(grupo);
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text));
        app.select_all();
        assert_eq!(app.selection.count(), 2);
        assert!(app.selection.is_selected(id_grupo) && !app.selection.is_selected(id_filho));
        let vazio = AetherIde::default();
        assert_eq!(vazio.doc.root.children.len(), 0);
    }

    #[test]
    fn trocar_de_tela_guarda_documento_e_undo_de_cada_uma() {
        let mut app = AetherIde::default();
        let botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        let id = botao.id;
        app.history.execute(
            Box::new(AddComponentCommand::new(None, botao, 0)),
            &mut app.doc,
        );
        app.add_screen("Cadastro");
        assert_eq!(app.screen_active, "Cadastro");
        assert!(
            app.doc.root.children.is_empty(),
            "a tela nova começa limpa, como New Form"
        );
        assert!(!app.history.can_undo(), "o undo é por tela");
        app.switch_screen("TelaPrincipal");
        assert!(app.doc.root.find(id).is_some());
        assert!(app.history.can_undo());
        app.undo_step();
        assert!(app.doc.root.children.is_empty());
        assert!(!app.is_dirty(), "desfez até o arquivo salvo");
        assert!(!app.screen_is_dirty("Cadastro"));
        assert_eq!(app.screen_file("Cadastro"), "cadastro.aether");
    }

    #[test]
    fn nova_tela_herda_o_viewport_e_ganha_arquivo_proprio() {
        let mut app = AetherIde::default();
        app.doc.metadata.target_width = 500.0;
        app.doc.metadata.target_height = 900.0;
        assert_eq!(app.add_screen("Pedido"), "Pedido");
        assert_eq!(app.doc.metadata.target_width, 500.0);
        assert_eq!(app.doc.metadata.target_height, 900.0);
        assert!(app.file_path.ends_with("pedido.aether"));
        assert_eq!(app.project.screens.len(), 2);
        assert_eq!(app.project.start, "TelaPrincipal");
        assert!(
            app.stored.contains_key("TelaPrincipal"),
            "quem sai da frente vai para o bolso"
        );
        assert_eq!(app.add_screen("Pedido"), "Pedido2");
        assert!(app.stored.contains_key("Pedido"));
    }

    #[test]
    fn renomear_tela_muda_o_arquivo_e_puxa_a_inicial() {
        let mut app = AetherIde::default();
        assert!(app.rename_screen("TelaPrincipal", "meu pedido"));
        assert_eq!(app.doc.name, "MeuPedido");
        assert_eq!(app.screen_file("MeuPedido"), "meu_pedido.aether");
        assert!(app.file_path.ends_with("meu_pedido.aether"));
        assert_eq!(app.project.start, "MeuPedido");
        app.add_screen("Cadastro");
        assert!(app.stored.contains_key("MeuPedido"));
        // colidir com outra tela não renomeia nada
        assert!(!app.rename_screen("MeuPedido", "Cadastro"));
        assert!(app.stored.contains_key("MeuPedido"));
        assert_eq!(app.screen_file("MeuPedido"), "meu_pedido.aether");
    }

    #[test]
    fn renomear_tela_guardada_move_o_estado_junto() {
        let mut app = AetherIde::default();
        app.add_screen("Cadastro");
        let chave = ComponentNode::new(ComponentType::Switch).with_name("Alertas");
        let id = chave.id;
        app.history.execute(
            Box::new(AddComponentCommand::new(None, chave, 0)),
            &mut app.doc,
        );
        app.switch_screen("TelaPrincipal");
        assert!(app.rename_screen("Cadastro", "Pedido"));
        let estado = app
            .stored
            .get("Pedido")
            .expect("o estado acompanhou o nome");
        assert_eq!(estado.doc.name, "Pedido");
        assert!(estado.doc.root.find(id).is_some());
        assert!(estado.file_path.ends_with("pedido.aether"));
        assert!(!app.stored.contains_key("Cadastro"));
    }

    #[test]
    fn a_ultima_tela_do_projeto_nao_sai() {
        let mut app = AetherIde::default();
        assert!(!app.remove_screen("TelaPrincipal"));
        assert_eq!(app.project.screens.len(), 1);
        app.add_screen("Cadastro");
        assert!(app.remove_screen("Cadastro"));
        assert_eq!(app.screen_active, "TelaPrincipal");
        assert!(!app.stored.contains_key("Cadastro"));
        assert_eq!(app.project.screens.len(), 1);
    }

    #[test]
    fn o_projeto_salva_todas_as_telas_e_reabre_pelo_manifesto() {
        let dir = std::env::temp_dir().join(format!("aether-ide-proj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let manifesto = dir.join("loja.aetherproj").display().to_string();
        let mut app = AetherIde::default();
        app.set_save_target(&manifesto);
        let botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        let id = botao.id;
        app.history.execute(
            Box::new(AddComponentCommand::new(None, botao, 0)),
            &mut app.doc,
        );
        app.add_screen("Pedido");
        app.history.execute(
            Box::new(AddComponentCommand::new(
                None,
                ComponentNode::new(ComponentType::Switch).with_name("Alertas"),
                0,
            )),
            &mut app.doc,
        );
        assert_eq!(app.save_project().unwrap(), 2, "as duas telas da memória");
        assert!(dir.join("tela_principal.aether").exists());
        assert!(dir.join("pedido.aether").exists());
        let texto = std::fs::read_to_string(&manifesto).unwrap();
        assert!(texto.contains("name: \"loja\""));
        assert!(texto.contains("start: \"TelaPrincipal\""));
        assert!(!app.is_dirty());
        assert!(!app.screen_is_dirty("TelaPrincipal"));

        let mut aberto = AetherIde::default();
        assert!(aberto.open_project_file(&manifesto));
        assert_eq!(aberto.project.screens.len(), 2);
        assert_eq!(aberto.screen_active, aberto.project.start);
        assert!(aberto.doc.root.find(id).is_some());
        assert!(!aberto.is_dirty(), "veio igual ao arquivo");
        aberto.switch_screen("Pedido");
        assert_eq!(aberto.doc.root.children.len(), 1);
        assert_eq!(aberto.doc.root.children[0].name.as_deref(), Some("Alertas"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn abrir_aether_ensa_de_um_documento_so_e_gera_o_de_sempre() {
        let dir = std::env::temp_dir().join(format!("aether-ide-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut doc = DesignDocument::new("TelaDemo");
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Text).with_name("Titulo"));
        let caminho = dir.join("tela_demo.aether");
        std::fs::write(&caminho, doc.to_ron().unwrap()).unwrap();
        let mut app = AetherIde::default();
        assert!(app.open_any(&caminho.display().to_string()));
        assert_eq!(app.project.name, "tela_demo");
        assert_eq!(app.project.screens.len(), 1);
        assert_eq!(app.screen_file("TelaDemo"), "tela_demo.aether");
        assert!(app.project_path.is_empty());
        assert_eq!(app.add_screen("Pedido"), "Pedido");
        // vira projeto quando aponta para um manifesto
        app.set_save_target(&dir.join("loja.aetherproj").display().to_string());
        assert_eq!(app.project.name, "loja");
        assert_eq!(app.save_project().unwrap(), 2);
        assert!(dir.join("pedido.aether").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn digitar_o_nome_da_tela_renomeia_a_tela_do_projeto() {
        let mut app = AetherIde::default();
        app.doc.name = "Cadastro".into();
        app.sync_screen_name("TelaPrincipal");
        assert_eq!(app.screen_active, "Cadastro");
        assert_eq!(app.project.start, "Cadastro");
        assert!(app.screen_file("Cadastro").ends_with("cadastro.aether"));
        // em conflito, o trabalho fica: a tela mantém o nome e o título aceita o texto
        app.add_screen("Pedido");
        app.switch_screen("Cadastro");
        app.doc.name = "Pedido".into();
        app.sync_screen_name("Cadastro");
        assert_eq!(app.screen_active, "Cadastro");
        assert_eq!(app.doc.name, "Pedido");
        assert!(app.stored.contains_key("Pedido"));
    }

    #[test]
    fn gerar_manifesto_inexistente_falha_sem_abrir_janela() {
        let args = vec!["--gerar".to_string(), "loja.aetherproj".to_string()];
        assert!(
            matches!(cli_action(&args), Cli::Exit(1)),
            "manifesto ausente é erro, não janela"
        );
    }

    #[test]
    fn new_document_resets_selection_history_and_dirty_flag() {
        let mut app = AetherIde::default();
        let node = ComponentNode::new(ComponentType::Button);
        app.selection.select(node.id);
        app.history.execute(
            Box::new(AddComponentCommand::new(None, node, 0)),
            &mut app.doc,
        );
        assert!(app.is_dirty());
        app.new_document();
        assert!(!app.is_dirty());
        assert!(!app.selection.has_selection());
        assert!(!app.history.can_undo());
    }

    #[test]
    fn reopening_saved_document_preserves_edited_properties_and_geometry() {
        let mut doc = DesignDocument::default();
        let mut node = ComponentNode::new(ComponentType::Button)
            .with_property("label", aether_core::PropertyValue::String("Entrar".into()));
        node.layout.x = 32.0;
        node.layout.y = 48.0;
        doc.root.children.push(node);
        let path = std::env::temp_dir().join(format!(
            "aether-ide-roundtrip-{}.aether",
            std::process::id()
        ));
        std::fs::write(&path, doc.to_ron().unwrap()).unwrap();
        let restored = load_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(restored.to_ron().unwrap(), doc.to_ron().unwrap());
    }

    #[test]
    fn console_de_execucao_aponta_para_o_projeto_gerado() {
        let cmd = run_command(Path::new("examples/tela_demo_app"));
        assert_eq!(
            cmd.get_current_dir(),
            Some(Path::new("examples/tela_demo_app"))
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        assert_eq!(args, vec!["run".to_string()]);
    }

    #[test]
    fn rodar_e_parar_cuidam_do_estado_do_processo() {
        let mut app = AetherIde::default();
        app.stop_project();
        assert!(app.message.starts_with("Nada rodando"));
        assert!(app.run_child.is_none());
        // Caminho inválido: gera falha, nada é aberto.
        app.file_path = "Z:/sem_unidade/tela.aether".into();
        app.run_project();
        assert!(app.run_child.is_none());
        assert!(
            app.message.starts_with("Não foi possível gerar")
                || app.message.contains("Projeto gerado não encontrado"),
            "msg {}",
            app.message
        );
        // Processo que já morreu libera o "Parar" no próximo frame.
        let casca = if cfg!(windows) { "cmd" } else { "sh" };
        let filho = std::process::Command::new(casca)
            .args(if cfg!(windows) {
                ["/C", "exit 0"]
            } else {
                ["-c", "exit 0"]
            })
            .spawn()
            .expect("processo de teste");
        app.run_child = Some(filho);
        // O `cmd` leva de 100 ms a quase 1 s para subir numa máquina ocupada.
        let limite = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.run_child.is_some() && std::time::Instant::now() < limite {
            std::thread::sleep(std::time::Duration::from_millis(50));
            app.poll_run();
        }
        assert!(app.run_child.is_none());
        assert!(app.message.contains("App encerrado"), "msg {}", app.message);
    }

    #[test]
    fn o_fim_da_montagem_do_apk_e_dito_na_saida() {
        let terminar = |codigo: &str| {
            let (casca, opcao) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let mut filho = std::process::Command::new(casca)
                .args([opcao, codigo])
                .spawn()
                .expect("processo de teste");
            let mut app = AetherIde::default();
            app.saida.acompanhar(&mut filho, app.ctx.clone());
            app.saida.apk = Some("apk".into());
            app.run_child = Some(filho);
            let limite = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while app.run_child.is_some() && std::time::Instant::now() < limite {
                std::thread::sleep(std::time::Duration::from_millis(50));
                app.poll_run();
            }
            app
        };
        let pronto = terminar("exit 0");
        assert_eq!(pronto.saida.fase, Fase::Pronto);
        assert!(
            pronto.message.starts_with("APK pronto"),
            "{}",
            pronto.message
        );
        let falhou = terminar("exit 1");
        assert_eq!(falhou.saida.fase, Fase::Falhou);
        assert!(
            falhou.message.starts_with("O APK não saiu"),
            "{}",
            falhou.message
        );
    }

    #[test]
    fn o_apk_e_montado_pela_propria_ide_na_pasta_do_app() {
        let cmd = comando_do_apk(Path::new("aether-ide"), Path::new("loja_app"), false);
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["--apk", "loja_app"]);
        let cmd = comando_do_apk(Path::new("aether-ide"), Path::new("loja_app"), true);
        assert_eq!(cmd.get_args().next().unwrap(), "--instalar");
    }

    #[test]
    fn project_dir_uses_file_stem_and_is_idempotent() {
        assert_eq!(project_dir("tela.aether").file_name().unwrap(), "tela_app");
        assert_eq!(
            project_dir("C:/x/meu_jogo.aether")
                .parent()
                .unwrap()
                .file_name()
                .unwrap(),
            "x"
        );
        assert_eq!(project_dir("ja_app.aether").file_name().unwrap(), "ja_app");
    }

    #[test]
    fn gesto_de_token_e_um_passo_de_undo_so() {
        let mut app = AetherIde::default();
        for quadro in 1..=5 {
            app.quadro = quadro;
            app.style_touch(StyleLayer::Theme, "radius:lg", "Raio do tema");
            app.doc.theme.set_radius("lg", 4.0 + quadro as f32);
        }
        app.flush_style_gesture();
        assert_eq!(
            app.history.undo_count(),
            1,
            "arrastar um slider é um gesto, não cinco edições"
        );
        app.undo_step();
        assert_eq!(app.doc.theme.radii.get("lg"), None);
        app.redo_step();
        assert_eq!(app.doc.theme.radii.get("lg"), Some(&9.0));
    }

    #[test]
    fn tokens_diferentes_sao_passos_de_undo_separados() {
        let mut app = AetherIde {
            quadro: 1,
            ..Default::default()
        };
        app.style_touch(StyleLayer::Theme, "radius:lg", "Raio do tema");
        app.doc.theme.set_radius("lg", 10.0);
        app.quadro = 2;
        app.style_touch(StyleLayer::Theme, "radius:md", "Raio do tema");
        app.doc.theme.set_radius("md", 6.0);
        app.flush_style_gesture();
        assert_eq!(app.history.undo_count(), 2);
        app.undo_step();
        assert_eq!(app.doc.theme.radii.get("md"), None);
        assert_eq!(app.doc.theme.radii.get("lg"), Some(&10.0));
    }

    #[test]
    fn abrir_documento_descarta_gesto_pendente() {
        let mut app = AetherIde {
            quadro: 1,
            ..Default::default()
        };
        app.style_touch(StyleLayer::Styles, "class:cartao", "Utilitários da classe");
        app.doc.styles.define("cartao", &["card"]);
        let scratch = std::env::temp_dir().join(format!("aether-ide-gesto-{}", std::process::id()));
        std::fs::write(&scratch, DesignDocument::new("Outro").to_ron().unwrap()).unwrap();
        assert!(app.open_document(&scratch.to_string_lossy()));
        assert!(app.style_gesture.is_none());
        app.undo_step();
        assert_eq!(app.history.undo_count(), 0);
        assert!(app.doc.styles.get("cartao").is_none());
        let _ = std::fs::remove_file(scratch);
    }

    #[test]
    fn exemplo_do_repositorio_resolve_e_chega_no_codigo_gerado() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/tela_demo.aether"
        );
        let doc = load_document(Path::new(path)).expect("examples/tela_demo.aether legível");
        let resolver = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
        fn walk(node: &ComponentNode, r: &StyleResolver, mortos: &mut Vec<String>) -> usize {
            mortos.extend(r.resolve_node(node).unknown.iter().cloned());
            node.children
                .iter()
                .map(|c| walk(c, r, mortos))
                .sum::<usize>()
                + 1
        }
        let mut mortos = Vec::new();
        let nodos = walk(&doc.root, &resolver, &mut mortos);
        assert!(
            nodos >= 7,
            "exemplo deveria ter componentes suficientes, tem {nodos}"
        );
        assert!(mortos.is_empty(), "classes mortas no exemplo: {mortos:?}");
        let ui = aether_codegen::ui_source(&doc);
        let theme = aether_codegen::theme_source(&doc);
        assert!(
            ui.contains("estilo-entrar"),
            "ui.rs perdeu a classe do botão"
        );
        assert!(
            theme.contains("\"marca\""),
            "theme.rs perdeu o token custom"
        );
        assert!(
            ui.contains("left: true, top: false, right: true, bottom: true"),
            "ui.rs perdeu a âncora do rodapé"
        );
        let ron = doc.to_ron().unwrap();
        let reaberto = DesignDocument::from_ron(&ron).expect("documento com âncoras relê");
        let rodape = reaberto
            .root
            .children
            .iter()
            .find(|n| n.name.as_deref() == Some("Rodape"))
            .expect("Rodape no exemplo");
        assert!(rodape.anchors.bottom && !rodape.anchors.top);
    }

    #[test]
    fn cli_abre_janela_com_documento_ou_gera_sem_janela() {
        let dir = std::env::temp_dir().join(format!("aether-ide-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut doc = DesignDocument::new("Tela CLI");
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name("Botao_1"));
        let file = dir.join("tela.aether");
        std::fs::write(&file, doc.to_ron().unwrap()).unwrap();
        let path = file.to_string_lossy().to_string();

        assert!(matches!(cli_action(&[]), Cli::Window(None)));
        assert!(
            matches!(cli_action(std::slice::from_ref(&path)), Cli::Window(Some(p)) if p == path)
        );
        assert!(matches!(cli_action(&["--gerar".into()]), Cli::Exit(2)));

        match cli_action(&["--gerar".into(), path.clone()]) {
            Cli::Exit(0) => {
                let ui = std::fs::read_to_string(dir.join("tela_app").join("src").join("ui.rs"))
                    .expect("ui.rs do modo --gerar");
                assert!(ui.contains("pub fn build() -> Widget"));
                assert!(dir.join("tela_app").join("src").join("theme.rs").exists());
            }
            other => panic!("esperava Cli::Exit(0), veio {other:?}"),
        }

        let ausente = dir.join("inexistente.aether").to_string_lossy().to_string();
        assert!(matches!(
            cli_action(&["--gerar".into(), ausente]),
            Cli::Exit(1)
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Projeto de duas telas com navegação declarada: ir para Cadastro e voltar.
    fn two_screen_project() -> (AppProject, Vec<(String, DesignDocument)>) {
        let mut project = AppProject::new("loja");
        project.add_screen("Cadastro");
        let mut primeira = DesignDocument::new("TelaPrincipal");
        let mut entrar = ComponentNode::new(ComponentType::Button).with_name("Entrar");
        entrar.events.push(aether_core::EventBinding {
            source: entrar.id,
            event_name: "onClick".into(),
            handler: aether_core::EventHandler::CallFunction("entrar_on_click".into()),
            nav: Some(aether_core::NavTarget::to(
                "Cadastro",
                aether_core::NavMode::Push,
            )),
            cursor: None,
        });
        primeira.root.children.push(entrar);
        let mut segunda = DesignDocument::new("Cadastro");
        let mut voltar = ComponentNode::new(ComponentType::Button).with_name("Voltar");
        voltar.events.push(aether_core::EventBinding {
            source: voltar.id,
            event_name: "onClick".into(),
            handler: aether_core::EventHandler::CallFunction("voltar_on_click".into()),
            nav: Some(aether_core::NavTarget::back()),
            cursor: None,
        });
        segunda.root.children.push(voltar);
        (
            project,
            vec![
                ("TelaPrincipal".to_string(), primeira),
                ("Cadastro".to_string(), segunda),
            ],
        )
    }

    #[test]
    fn app_dir_do_manifesto_fica_ao_lado_do_projeto() {
        let mut app = AetherIde::default();
        assert_eq!(
            app.app_dir().to_string_lossy().replace('\\', "/"),
            "tela_app",
            "documento sozinho gera na pasta de sempre"
        );
        let mut projeto = AppProject::new("Loja Doce");
        projeto.add_screen("Cadastro");
        app.project = projeto;
        app.project_path = "C:/work/loja.aetherproj".into();
        let dir = app.app_dir();
        assert_eq!(dir.file_name().unwrap(), "loja_doce_app");
        assert_eq!(dir.parent().unwrap(), Path::new("C:/work"));
    }

    #[test]
    fn trocar_de_tela_num_projeto_mantem_o_handlers_em_edicao() {
        let mut app = AetherIde::default();
        let mut projeto = AppProject::new("loja");
        projeto.add_screen("Cadastro");
        app.project = projeto;
        app.project_path = "C:/work/loja.aetherproj".into();
        app.screen_active = "TelaPrincipal".into();
        app.handlers_buffer = Some("pub fn minha_ajuda() {}".into());
        app.handlers_dirty = true;
        app.stash_active();
        app.adopt_screen("Cadastro");
        assert_eq!(
            app.handlers_buffer.as_deref(),
            Some("pub fn minha_ajuda() {}"),
            "o handlers.rs é do app, não da aba"
        );
        assert!(app.handlers_dirty, "continua sujo onde estava");
        app.project = AppProject::new("solo");
        app.project_path = String::new();
        app.stash_active();
        app.adopt_screen("Outra");
        assert!(
            app.handlers_buffer.is_none(),
            "documento sozinho volta a ter handlers por tela"
        );
    }

    #[test]
    fn o_mapa_de_navegacao_marca_o_destino_fora_do_projeto() {
        let mut app = AetherIde::default();
        let mut projeto = AppProject::new("loja");
        projeto.add_screen("Cadastro");
        app.project = projeto;
        app.project_path = "C:/work/loja.aetherproj".into();
        app.screen_active = "TelaPrincipal".into();
        app.doc = DesignDocument::new("TelaPrincipal");
        for (nome, destino) in [("Entrar", "Cadastro"), ("Fantasma", "Sumiu")] {
            let mut botao = ComponentNode::new(ComponentType::Button).with_name(nome);
            botao.events.push(aether_core::EventBinding {
                source: botao.id,
                event_name: "onClick".into(),
                handler: aether_core::EventHandler::CallFunction("qualquer".into()),
                nav: Some(aether_core::NavTarget::to(
                    destino,
                    aether_core::NavMode::Replace,
                )),
                cursor: None,
            });
            app.doc.root.children.push(botao);
        }
        let linhas = app.nav_rows();
        assert_eq!(linhas.len(), 2, "as duas ações aparecem no mapa");
        assert_eq!(
            linhas.iter().filter(|linha| linha.solto).count(),
            1,
            "só o destino inexistente está solto"
        );
        assert_eq!(
            linhas
                .iter()
                .find(|linha| linha.solto)
                .unwrap()
                .flow
                .component,
            "Fantasma"
        );
        assert_eq!(app.other_screens(), vec!["Cadastro".to_string()]);
    }

    #[test]
    fn salvar_com_outro_nome_leva_o_codigo_e_o_icone() {
        let base = std::env::temp_dir().join(format!("aether-renomeia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (pasta, nova) = (base.join("cafe"), base.join("padaria"));
        let (app, app_novo) = (pasta.join("cafe_app"), nova.join("padaria_app"));
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::create_dir_all(&nova).unwrap();
        std::fs::write(app.join("src/handlers.rs"), "// meu\n").unwrap();
        std::fs::write(pasta.join("icone.png"), "png").unwrap();
        levar_para_o_nome_novo((&app, &pasta), (&app_novo, &nova)).unwrap();
        let ler = |caminho: PathBuf| std::fs::read_to_string(caminho).unwrap();
        assert_eq!(ler(app_novo.join("src/handlers.rs")), "// meu\n");
        assert_eq!(ler(nova.join("icone.png")), "png");

        std::fs::write(app_novo.join("src/handlers.rs"), "// outro\n").unwrap();
        levar_para_o_nome_novo((&app, &pasta), (&app_novo, &nova)).unwrap();
        assert_eq!(
            ler(app_novo.join("src/handlers.rs")),
            "// outro\n",
            "o que já existe no destino fica"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// O caminho inteiro de quem copia o modelo: abrir, salvar com outro nome e rodar.
    #[test]
    fn o_modelo_salvo_com_outro_nome_continua_com_o_codigo() {
        let base = std::env::temp_dir().join(format!("aether-modelo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let exemplo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cafe");
        for arquivo in std::fs::read_dir(&exemplo).unwrap().flatten() {
            if arquivo.path().is_file() {
                std::fs::copy(arquivo.path(), base.join(arquivo.file_name())).unwrap();
            }
        }
        let mut app = AetherIde::default();
        assert!(app.open_any(&base.join("cafe.aetherproj").display().to_string()));

        let novo = base.join("Padaria Sol.aetherproj");
        app.salvar_como(&novo.display().to_string()).unwrap();

        assert_eq!(app.project.name, "Padaria Sol");
        assert_eq!(app.app_dir(), base.join("padaria_sol_app"));
        app.handlers_dirty = false;
        app.load_handlers();
        let codigo = app.handlers_buffer.as_deref().unwrap_or_default();
        assert!(codigo.contains("static PEDIDO"), "o código do modelo sumiu");
        assert!(base.join("icone.png").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn o_app_novo_parte_do_codigo_que_veio_ao_lado_do_projeto() {
        let pasta = std::env::temp_dir().join(format!("aether-partida-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let app = pasta.join("loja_app");
        assert_eq!(handlers_de_partida(&app), app.join("src/handlers.rs"));
        std::fs::write(pasta.join("handlers.rs"), "// do exemplo\n").unwrap();
        assert_eq!(
            base_dos_handlers(&app, None).unwrap().as_deref(),
            Some("// do exemplo\n")
        );
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::write(app.join("src/handlers.rs"), "// do autor\n").unwrap();
        assert_eq!(
            base_dos_handlers(&app, None).unwrap().as_deref(),
            Some("// do autor\n"),
            "o código do app manda"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn write_project_app_gera_o_registro_e_preserva_o_codigo_do_usuario() {
        let (project, mut docs) = two_screen_project();
        let telas: Vec<(&str, &DesignDocument)> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        let dir = std::env::temp_dir().join(format!("aether-ide-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (message, _) = write_project_app(&project, &telas, &dir, None).unwrap();
        assert!(message.contains("arquivos do app gerados"), "{message}");
        let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
        assert!(main.contains("aether_runtime::run_project(\"loja\", \"TelaPrincipal\""));
        assert!(main.contains("(\"Cadastro\", screens::cadastro::screen),"));
        let modulos = std::fs::read_to_string(dir.join("src/screens/mod.rs")).unwrap();
        assert!(modulos.contains("pub mod cadastro;"));
        assert!(dir.join("src/screens/tela_principal.rs").exists());
        assert!(
            !dir.join("src/ui.rs").exists(),
            "o app multi-tela não tem ui.rs de uma tela só"
        );
        let handlers = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(handlers.contains("pub fn entrar_on_click(app: &mut App)"));
        assert!(handlers.contains("pub fn voltar_on_click(app: &mut App)"));
        let editado = handlers.replace(
            "pub fn entrar_on_click(app: &mut App) {",
            "pub fn minha_ajuda() {}\n\npub fn entrar_on_click(app: &mut App) {",
        );
        std::fs::write(dir.join("src/handlers.rs"), &editado).unwrap();
        docs[0].1.root.children.push(interruptor_atribuido());
        let novas: Vec<(&str, &DesignDocument)> = docs
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc))
            .collect();
        let (message, merged_out) = write_project_app(&project, &novas, &dir, None).unwrap();
        assert!(message.contains("handlers.rs mesclado"), "{message}");
        let merged = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(merged.contains("pub fn minha_ajuda() {}"));
        assert!(merged.contains("pub fn alertas_on_change(app: &mut App)"));
        assert_eq!(merged_out.as_deref(), Some(merged.as_str()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cli_do_manifesto_gera_o_app_inteiro() {
        let (project, docs) = two_screen_project();
        let dir = std::env::temp_dir().join(format!("aether-ide-appcli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("loja.aetherproj"), project.to_ron().unwrap()).unwrap();
        for (nome, doc) in &docs {
            let arquivo = project
                .screens
                .iter()
                .find(|tela| &tela.name == nome)
                .unwrap()
                .file
                .clone();
            std::fs::write(dir.join(arquivo), doc.to_ron().unwrap()).unwrap();
        }
        let manifesto = dir.join("loja.aetherproj").display().to_string();
        assert!(
            matches!(cli_action(&["--gerar".into(), manifesto]), Cli::Exit(0)),
            "o manifesto gera o app sem abrir janela"
        );
        let app = dir.join("loja_app");
        let main = std::fs::read_to_string(app.join("src/main.rs")).unwrap();
        assert!(main.contains("aether_runtime::run_project("));
        let modulos = std::fs::read_to_string(app.join("src/screens/mod.rs")).unwrap();
        assert!(modulos.contains("pub mod cadastro;"));
        let tela = std::fs::read_to_string(app.join("src/screens/tela_principal.rs")).unwrap();
        assert!(tela.contains("app.push(\"Cadastro\");"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// O botão do IDE não lê arquivo: valida o que está na frente e no bolso, inclusive
    /// o que ainda não foi salvo.
    #[test]
    fn validar_app_no_ide_roda_as_telas_abertas() {
        let (project, docs) = two_screen_project();
        let mut stored = HashMap::new();
        for (nome, doc) in &docs[1..] {
            stored.insert(nome.clone(), bolso(doc.clone(), String::new()));
        }
        let mut app = AetherIde {
            project,
            screen_active: docs[0].0.clone(),
            doc: docs[0].1.clone(),
            stored,
            ..Default::default()
        };
        app.validar_app();
        assert!(app.validar_window, "a janela do relatório abre junto");
        assert_eq!(
            app.relatorio.acoes.len(),
            2,
            "as duas ações do projeto entram: {}",
            app.relatorio.texto()
        );
        assert!(
            app.relatorio.esta_limpo(),
            "nada a apontar: {}",
            app.relatorio.texto()
        );
        assert!(app.message.starts_with("Validação:"), "{}", app.message);
    }

    /// A tela guardada no bolso do IDE, como quando se troca de aba sem salvar.
    fn bolso(doc: DesignDocument, caminho: String) -> ScreenState {
        ScreenState {
            doc,
            saved: String::new(),
            history: CommandHistory::new(),
            file_path: caminho,
            handlers: None,
            handlers_dirty: false,
        }
    }

    /// Uma tela fora do desenho é o que a sonda pega e a leitura estática deixa passar.
    #[test]
    fn validar_app_no_ide_aponta_a_acao_morta() {
        let (project, docs) = two_screen_project();
        let mut primeira = docs[0].1.clone();
        primeira.root.children.retain(|no| {
            !no.events.iter().any(|evento| {
                evento
                    .nav
                    .as_ref()
                    .is_some_and(|nav| nav.screen == "Cadastro")
            })
        });
        let mut stored = HashMap::new();
        stored.insert(
            "Cadastro".to_string(),
            bolso(docs[1].1.clone(), String::new()),
        );
        let mut app = AetherIde {
            project,
            screen_active: "TelaPrincipal".into(),
            doc: primeira,
            stored,
            ..Default::default()
        };
        app.validar_app();
        assert!(
            app.relatorio
                .achados
                .iter()
                .any(|a| a.codigo == "tela-inalcancavel"),
            "a tela que ninguém abre é apontada: {}",
            app.relatorio.texto()
        );
    }

    #[test]
    fn cli_valida_o_manifesto_sem_janela() {
        let (project, docs) = two_screen_project();
        let dir = std::env::temp_dir().join(format!("aether-ide-validacli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("loja.aetherproj"), project.to_ron().unwrap()).unwrap();
        for (nome, doc) in &docs {
            std::fs::write(
                dir.join(project.file_of(nome).unwrap()),
                doc.to_ron().unwrap(),
            )
            .unwrap();
        }
        let manifesto = dir.join("loja.aetherproj").display().to_string();
        assert!(
            matches!(
                cli_action(&["--validar".into(), manifesto.clone()]),
                Cli::Exit(0)
            ),
            "o projeto certo passa sem abrir janela"
        );
        std::fs::remove_file(dir.join(project.file_of("Cadastro").unwrap())).unwrap();
        assert!(
            matches!(cli_action(&["--validar".into(), manifesto]), Cli::Exit(1)),
            "a tela que não abre bloqueia o processo"
        );
        assert!(matches!(cli_action(&["--validar".into()]), Cli::Exit(2)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn interruptor_atribuido() -> ComponentNode {
        let mut node = ComponentNode::new(ComponentType::Switch).with_name("Alertas");
        node.events.push(EventBinding::new(
            node.id,
            "onChange",
            EventHandler::CallFunction("alertas_on_change".into()),
        ));
        node
    }

    #[test]
    fn write_project_generates_files_and_preserves_user_handlers() {
        let mut doc = DesignDocument::new("Tela Teste");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Botao_1");
        button.events.push(aether_core::EventBinding {
            source: button.id,
            event_name: "onClick".into(),
            handler: aether_core::EventHandler::CallFunction("custom_click".into()),
            nav: None,
            cursor: None,
        });
        doc.root.children.push(button);
        let dir = std::env::temp_dir().join(format!("aether-ide-gen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (message, _) = write_project(&doc, &dir, None).unwrap();
        assert!(message.contains("arquivos gerados"));
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"tela_teste\""));
        let ui = std::fs::read_to_string(dir.join("src/ui.rs")).unwrap();
        assert!(ui.contains("crate::handlers::custom_click"));
        let theme = std::fs::read_to_string(dir.join("src/theme.rs")).unwrap();
        assert!(theme.contains("pub fn context() -> StyleContext"));
        let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
        assert!(main.contains("mod theme;"));
        let handlers = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(
            !handlers.contains("container_on_click"),
            "evento sem atribuição não ganha função"
        );
        assert!(handlers.contains("pub fn custom_click(app: &mut App)"));
        assert!(!handlers.contains("pub fn botao_1_on_click("));
        let user_code = handlers.replace(
            "pub fn custom_click(app: &mut App) {",
            "pub fn minha_ajuda() {}\n\npub fn custom_click(app: &mut App) {",
        );
        std::fs::write(dir.join("src/handlers.rs"), &user_code).unwrap();
        doc.root.children.push(interruptor_atribuido());
        let (message, merged_out) = write_project(&doc, &dir, None).unwrap();
        assert!(message.contains("handlers.rs mesclado"));
        let merged = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(merged.contains("pub fn minha_ajuda() {}"));
        assert!(merged.contains("pub fn alertas_on_change(app: &mut App)"));
        assert_eq!(merged_out.as_deref(), Some(merged.as_str()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_project_prefers_editor_buffer_over_disk() {
        let mut doc = DesignDocument::new("Tela Buffer");
        doc.root.children.push(interruptor_atribuido());
        let dir = std::env::temp_dir().join(format!("aether-ide-buf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_project(&doc, &dir, None).unwrap();
        std::fs::write(
            dir.join("src/handlers.rs"),
            "// disco\npub fn do_disco(app: &mut App) {}\n",
        )
        .unwrap();
        let buffer = "// buffer\npub fn do_buffer(app: &mut App) {}\n".to_string();
        let (_, merged_out) = write_project(&doc, &dir, Some(&buffer)).unwrap();
        let on_disk = std::fs::read_to_string(dir.join("src/handlers.rs")).unwrap();
        assert!(on_disk.contains("pub fn do_buffer(app: &mut App)"));
        assert!(on_disk.contains("pub fn alertas_on_change(app: &mut App)"));
        assert!(!on_disk.contains("pub fn do_disco("));
        assert_eq!(merged_out.as_deref(), Some(on_disk.as_str()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn double_click_flow_binds_event_and_prepares_editor() {
        let scratch = std::env::temp_dir()
            .join(format!("aether-ide-jump-{}.aether", std::process::id()))
            .display()
            .to_string();
        let mut app = AetherIde {
            file_path: scratch,
            ..Default::default()
        };
        let button = ComponentNode::new(ComponentType::Button).with_name("Ok");
        let id = button.id;
        app.doc.root.children.push(button);
        app.open_default_handler(id);
        assert!(app.code_window);
        assert_eq!(app.code_tab, CodeTab::Handlers);
        assert_eq!(app.jump_fn.as_deref(), Some("ok_on_click"));
        let node = app.doc.root.find(id).unwrap();
        assert!(node.events.iter().any(|b| b.event_name == "onClick"));
        assert!(app.history.can_undo());
        let buffer = app.handlers_buffer.clone().unwrap();
        assert!(buffer.contains("pub fn ok_on_click(app: &mut App)"));
        let group = ComponentNode::new(ComponentType::GroupBox).with_name("Grupo");
        let group_id = group.id;
        app.doc.root.children.push(group);
        app.open_default_handler(group_id);
        assert_eq!(
            app.message,
            "Este componente não tem eventos no runtime desktop."
        );
    }

    #[test]
    fn options_round_trip_through_ron_file() {
        let dir = std::env::temp_dir().join(format!("aether-ide-opts-{}", std::process::id()));
        let path = dir.join("options.ron");
        let options = IdeOptions {
            show_grid: false,
            snap: false,
            snap_px: 16.0,
            show_tab_order: true,
            ..IdeOptions::default()
        };
        save_options_to(&path, &options).unwrap();
        assert_eq!(load_options_from(&path).snap_px, 16.0);
        assert!(!load_options_from(&path).show_grid);
        assert!(load_options_from(&path).show_tab_order);
        assert!(!load_options_from(&path).snap);
        std::fs::remove_dir_all(&dir).unwrap();
        let fallback = load_options_from(Path::new("/sem/retorno.ron"));
        assert_eq!(fallback, IdeOptions::default());
    }

    #[test]
    fn align_selection_aligns_siblings_in_a_single_undo_step() {
        let mut app = AetherIde::default();
        let mut first = ComponentNode::new(ComponentType::Button).with_name("primeiro");
        first.layout.x = 10.0;
        let mut second = ComponentNode::new(ComponentType::Button).with_name("segundo");
        second.layout.x = 50.0;
        second.layout.y = 40.0;
        app.doc.root.children.push(first.clone());
        app.doc.root.children.push(second.clone());
        app.selection.toggle(first.id);
        app.selection.toggle(second.id);
        let before = app.doc.to_ron().unwrap();
        app.align_selection(AlignOp::Left);
        assert_eq!(app.doc.root.find(first.id).unwrap().layout.x, 10.0);
        assert_eq!(app.doc.root.find(second.id).unwrap().layout.x, 10.0);
        assert_eq!(app.history.undo_count(), 1);
        assert!(app.history.undo(&mut app.doc));
        assert_eq!(app.doc.to_ron().unwrap(), before);
    }

    #[test]
    fn align_selection_rejects_mixing_parents_and_single_nodes() {
        let mut app = AetherIde::default();
        let mut container = ComponentNode::new(ComponentType::Container);
        let container_id = container.id;
        let mut nested = ComponentNode::new(ComponentType::Button);
        nested.layout.x = 8.0;
        container.children.push(nested.clone());
        let mut loose = ComponentNode::new(ComponentType::Button);
        loose.layout.x = 64.0;
        app.doc.root.children.push(container);
        app.doc.root.children.push(loose.clone());
        app.selection.toggle(container_id);
        app.selection.toggle(nested.id);
        app.align_selection(AlignOp::Left);
        assert_eq!(
            app.message,
            "Selecione componentes do mesmo pai para alinhar."
        );
        app.selection.toggle(nested.id);
        app.selection.deselect();
        app.selection.select(loose.id);
        app.message = String::new();
        app.align_selection(AlignOp::Left);
        assert_eq!(app.message, "");
        assert_eq!(app.doc.root.find(loose.id).unwrap().layout.x, 64.0);
        assert!(!app.history.can_undo());
    }

    #[test]
    fn token_novo_do_editor_de_tema_nao_colide() {
        let mut doc = DesignDocument::default();
        assert_eq!(next_token_name(&doc.theme), "cor-1");
        doc.theme.set_color("cor-1", Color::rgb(1.0, 0.0, 0.0));
        assert_eq!(next_token_name(&doc.theme), "cor-2");
        doc.theme.set_dark_color("cor-2", Color::rgb(0.0, 1.0, 0.0));
        assert_eq!(next_token_name(&doc.theme), "cor-3");
    }

    #[test]
    fn tema_derivado_chega_ao_theme_rs_sem_a_escala_padrao() {
        let mut doc = DesignDocument::default();
        doc.theme.derive_dark_colors();
        let source = aether_codegen::theme_source(&doc);
        assert!(
            source.contains("theme.set_dark_color(\"background\""),
            "{source}"
        );
        assert!(
            !source.contains("blue-600"),
            "escala embutida não é gravada"
        );
        assert!(!doc.theme.is_empty(), "a derivação criou sobreposições");
    }

    #[test]
    fn classe_nova_da_biblioteca_nao_colide() {
        let mut sheet = StyleSheet::default();
        assert_eq!(next_class_name(&sheet), "classe-1");
        sheet.define("classe-1", &["p-2"]);
        assert_eq!(next_class_name(&sheet), "classe-2");
        assert!(class_name_ok("btn-primary"));
        assert!(!class_name_ok("  "));
        assert!(!class_name_ok("com espaço"));
        assert!(!class_name_ok("bg-[#fff]"));
    }

    #[test]
    fn aplicar_estilo_a_selecao_e_um_undo_so() {
        let mut app = AetherIde::default();
        let mut first = ComponentNode::new(ComponentType::Button).with_name("um");
        first.classes.push("card".into());
        let second = ComponentNode::new(ComponentType::Button).with_name("dois");
        app.doc.root.children.push(first.clone());
        app.doc.root.children.push(second.clone());
        app.selection.toggle(first.id);
        app.selection.toggle(second.id);
        app.doc.styles.define("btn-primary", &["btn", "bg-primary"]);
        let before = app.doc.to_ron().unwrap();
        app.apply_class_to_selection("btn-primary");
        assert!(
            app.doc
                .root
                .find(first.id)
                .unwrap()
                .classes
                .contains(&"btn-primary".to_string()),
            "preserva a classe que o botão já tinha"
        );
        assert_eq!(app.doc.root.find(first.id).unwrap().classes.len(), 2);
        assert!(
            app.doc
                .root
                .find(second.id)
                .unwrap()
                .classes
                .contains(&"btn-primary".to_string())
        );
        assert_eq!(app.history.undo_count(), 1);
        assert!(app.history.undo(&mut app.doc));
        assert_eq!(app.doc.to_ron().unwrap(), before);
    }

    #[test]
    fn aplicar_estilo_repetido_nao_duplica_nem_gera_undo() {
        let mut app = AetherIde::default();
        let button = ComponentNode::new(ComponentType::Button).with_name("ok");
        let id = button.id;
        app.doc.root.children.push(button);
        app.selection.select(id);
        app.apply_class_to_selection("chip");
        assert_eq!(
            app.doc.root.find(id).unwrap().classes,
            vec!["chip".to_string()]
        );
        app.apply_class_to_selection("chip");
        assert_eq!(
            app.doc.root.find(id).unwrap().classes,
            vec!["chip".to_string()]
        );
        assert_eq!(app.message, "A seleção já usa `chip`.");
        assert_eq!(app.history.undo_count(), 1);
        app.selection.deselect();
        app.apply_class_to_selection("chip");
        assert_eq!(app.message, "Selecione componentes para receber o estilo.");
    }

    #[test]
    fn o_painel_de_dados_marca_a_ligacao_que_perdeu_a_coluna() {
        let mut app = AetherIde {
            project_path: String::new(),
            screen_active: "TelaPrincipal".into(),
            doc: DesignDocument::new("TelaPrincipal"),
            ..Default::default()
        };
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text).com_ligacao("pedido", "cliente"));
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text).com_ligacao("pedido", "total"));
        let mut fonte = DataSource::new("pedido").with_field("cliente", FieldType::Texto);
        fonte.push_bruto(&["Ana"]);
        app.project.sources.push(fonte);
        let linhas = app.bind_rows();
        assert_eq!(linhas.len(), 2);
        assert_eq!(
            linhas.iter().filter(|linha| linha.quebrado).count(),
            1,
            "só a coluna que não existe quebra"
        );
    }

    #[test]
    fn renomear_ou_apagar_a_fonte_religa_as_telas() {
        let mut app = AetherIde {
            project_path: String::new(),
            screen_active: "TelaPrincipal".into(),
            doc: DesignDocument::new("TelaPrincipal"),
            ..Default::default()
        };
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text).com_ligacao("pedido", "cliente"));
        let mut fonte = DataSource::new("pedido").with_field("cliente", FieldType::Texto);
        fonte.push_bruto(&["Ana"]);
        app.project.sources.push(fonte);
        app.renomear_fonte("pedido", "Meus Pedidos");
        assert!(app.project.fonte("meus_pedidos").is_some());
        assert_eq!(
            app.doc.root.children[0].data_bind,
            Some(DataBind {
                fonte: "meus_pedidos".into(),
                campo: "cliente".into(),
            }),
            "a tela acompanha o nome novo"
        );
        app.desfazer_fontes();
        assert!(
            app.project.fonte("pedido").is_some(),
            "um nível de desfazer"
        );
        assert_eq!(
            app.doc.root.children[0]
                .data_bind
                .as_ref()
                .map(|b| b.fonte.as_str()),
            Some("pedido"),
            "o desfazer religa a tela também"
        );
        app.excluir_fonte("pedido");
        assert!(app.project.sources.is_empty());
        assert_eq!(
            app.doc.root.children[0].data_bind, None,
            "fonte excluída não deixa ligação órfã"
        );
    }

    fn painel_com_fonte(dir: &str, fonte: DataSource) -> AetherIde {
        AetherIde {
            project_path: format!("{dir}/loja.aetherproj"),
            screen_active: "TelaPrincipal".into(),
            doc: DesignDocument::new("TelaPrincipal"),
            project: AppProject {
                name: "loja".into(),
                sources: vec![fonte],
                ..AppProject::new("loja")
            },
            ..Default::default()
        }
    }

    /// Espera a thread de recarga entregar. O teste não depende de relógio: colhe o que
    /// já chegou e dorme só enquanto a busca está no ar, com teto de tentativas.
    fn aguardar_busca(app: &mut AetherIde) {
        for tentativa in 0..400 {
            app.poll_fontes();
            if app.fonte_em_voo.is_none() && app.fonte_rx.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5 * tentativa.min(4)));
        }
        panic!("a busca do conector não voltou");
    }

    #[test]
    fn o_painel_liga_o_conector_e_busca_as_linhas_do_arquivo() {
        let dir = std::env::temp_dir().join(format!("aether-ide-conn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("clientes.csv"),
            "id,nome
1,douglas
2,ana
",
        )
        .unwrap();
        let mut app = painel_com_fonte(
            &dir.display().to_string(),
            DataSource::new("clientes").with_field("id", FieldType::Inteiro),
        );
        app.ligar_conector("clientes", "  csv:clientes.csv  ");
        assert_eq!(
            app.project.fonte("clientes").unwrap().origem.as_deref(),
            Some("csv:clientes.csv"),
            "o manifesto guarda a forma canônica"
        );
        assert_eq!(
            app.data_origem, "csv:clientes.csv",
            "o campo mostra a canônica"
        );
        assert!(app.data_feed.as_ref().unwrap().0);
        app.buscar_linhas("clientes");
        aguardar_busca(&mut app);
        let fonte = app.project.fonte("clientes").unwrap();
        assert_eq!(
            fonte
                .campos
                .iter()
                .map(|c| c.nome.as_str())
                .collect::<Vec<_>>(),
            vec!["id", "nome"]
        );
        assert_eq!(fonte.linhas.len(), 2);
        assert_eq!(fonte.origem.as_deref(), Some("csv:clientes.csv"));
        assert!(app.fontes_dirty, "conector ligado suja o projeto");
        assert!(app.message.contains("do conector"), "{}", app.message);
        app.desfazer_fontes();
        let volta = app.project.fonte("clientes").unwrap();
        assert_eq!(
            volta.campos.len(),
            1,
            "um nível de desfazer volta o esquema"
        );
        assert!(volta.linhas.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// O exemplo publicado é o caso real: origem no manifesto abre da pasta do
    /// projeto e abre da pasta do app gerado, depois do rebase do codegen.
    #[test]
    fn o_exemplo_loja_busca_as_linhas_do_banco() {
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/loja");
        let manifesto = std::fs::read_to_string(raiz.join("loja.aetherproj")).unwrap();
        let projeto = AppProject::from_ron(&manifesto).unwrap();
        let fornecedores = projeto.fonte("fornecedores").unwrap();
        let origem = fornecedores.origem.clone().unwrap();
        assert_eq!(origem, "sqlite:dados/loja.db#fornecedores");
        assert_eq!(
            fornecedores.ttl,
            Some(30),
            "o exemplo carrega o prazo, para o painel ter fonte viva de verdade"
        );

        let dados = aether_data::fonte("fornecedores", &origem, &raiz).unwrap();
        assert_eq!(
            dados
                .campos
                .iter()
                .map(|c| c.nome.as_str())
                .collect::<Vec<_>>(),
            vec!["id", "nome", "prazo", "ativo"]
        );
        assert_eq!(dados.linhas.len(), 3, "o banco do exemplo tem 3 linhas");
        assert_eq!(
            dados.campos[3].tipo,
            FieldType::Logico,
            "o TEXT 'true' do banco vira lógico"
        );

        let do_app = aether_data::fonte(
            "fornecedores",
            &fornecedores
                .conector()
                .unwrap()
                .unwrap()
                .para_o_app()
                .escrever(),
            &raiz.join("loja_app"),
        )
        .unwrap();
        assert_eq!(do_app.linhas.len(), 3, "o gerado não pode cair na reserva");
    }

    #[test]
    fn a_busca_que_nao_abre_deixa_o_desenho_do_mesmo_tamanho() {
        let dir = std::env::temp_dir().join(format!("aether-ide-frio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:clientes.csv");
        fonte.push_bruto(&["7"]);
        let mut app = painel_com_fonte(&dir.display().to_string(), fonte);
        app.buscar_linhas("clientes");
        aguardar_busca(&mut app);
        let (ok, texto) = app.data_feed.clone().unwrap();
        assert!(!ok, "{texto}");
        assert!(texto.contains("não encontrei"), "{texto}");
        assert!(
            texto.contains(&dir.display().to_string()),
            "diz onde procurou: {texto}"
        );
        let fonte = app.project.fonte("clientes").unwrap();
        assert_eq!(fonte.linhas.len(), 1, "busca malsucedida não apaga nada");
        assert_eq!(fonte.campos.len(), 1);
        assert!(app.data_undo.is_none(), "não houve toque nas fontes");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn buscar_linhas_nao_le_no_quadro_do_aperto() {
        let dir = std::env::temp_dir().join(format!("aether-ide-async-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clientes.csv"), "id\n1\n2\n3\n").unwrap();
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:clientes.csv");
        fonte.push_bruto(&["7"]);
        let mut app = painel_com_fonte(&dir.display().to_string(), fonte);
        app.data_selected = Some("clientes".into());
        app.buscar_linhas("clientes");
        assert_eq!(
            app.project.fonte("clientes").unwrap().linhas.len(),
            1,
            "no mesmo quadro as linhas velhas continuam velhas"
        );
        assert!(
            app.fonte_em_voo.is_some(),
            "a leitura saiu da thread da janela: o aperto não espera a rede"
        );
        aguardar_busca(&mut app);
        assert_eq!(
            app.project.fonte("clientes").unwrap().linhas.len(),
            3,
            "quando a thread entrega, as linhas novas entram"
        );
        assert!(app.fonte_em_voo.is_none(), "a busca acabou");
        assert!(app.fontes_dirty, "o gesto do autor suja o projeto");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn poll_fontes_aplica_as_linhas_da_fonte_certa() {
        let dir = std::env::temp_dir().join(format!("aether-ide-poll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("um.csv"), "id\n1\n").unwrap();
        std::fs::write(dir.join("dois.csv"), "id\n1\n2\n3\n").unwrap();
        let mut um = DataSource::new("um")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:um.csv");
        um.push_bruto(&["9"]);
        let mut dois = DataSource::new("dois")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:dois.csv");
        dois.push_bruto(&["8"]);
        let mut app = painel_com_fonte(&dir.display().to_string(), um);
        app.project.sources.push(dois);
        // A busca é da segunda fonte da lista: aplicar por índice amassaria a primeira.
        app.buscar_linhas("dois");
        aguardar_busca(&mut app);
        assert_eq!(
            app.project.fonte("um").unwrap().linhas.len(),
            1,
            "a fonte que ninguém busca fica como estava"
        );
        assert_eq!(
            app.project.fonte("dois").unwrap().linhas.len(),
            3,
            "o retorno vai pela fonte do próprio retorno"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn renomear_fonte_descarta_a_busca_no_ar() {
        let dir = std::env::temp_dir().join(format!("aether-ide-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clientes.csv"), "id\n1\n2\n").unwrap();
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_origem("csv:clientes.csv");
        fonte.push_bruto(&["7"]);
        let mut app = painel_com_fonte(&dir.display().to_string(), fonte);
        app.buscar_linhas("clientes");
        app.renomear_fonte("clientes", "cliente");
        aguardar_busca(&mut app);
        assert_eq!(
            app.project.fonte("cliente").unwrap().linhas.len(),
            1,
            "a busca que voltou depois do renomear não entra numa fonte que não é mais a dela"
        );
        assert!(
            app.fonte_em_voo.is_none(),
            "a busca foi colhida e descartada"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn o_conector_que_escreve_nao_e_ligado_e_a_nota_continua_livre() {
        let mut app = painel_com_fonte(
            "C:/tmp",
            DataSource::new("clientes").with_field("id", FieldType::Inteiro),
        );
        app.ligar_conector("clientes", "sqlite:loja.db#DROP TABLE clientes");
        assert!(
            app.project.fonte("clientes").unwrap().origem.is_none(),
            "origem recusada não entra no projeto"
        );
        let (ok, texto) = app.data_feed.clone().unwrap();
        assert!(!ok, "{texto}");
        assert!(texto.contains("não é leitura"), "{texto}");
        app.ligar_conector("clientes", "planilha do chefe");
        assert_eq!(
            app.project.fonte("clientes").unwrap().origem.as_deref(),
            Some("planilha do chefe"),
            "nota de exibição continua sendo guarda sem reclamação"
        );
        app.buscar_linhas("clientes");
        aguardar_busca(&mut app);
        assert!(
            app.data_feed
                .clone()
                .unwrap()
                .1
                .contains("não é um conector"),
            "{:?}",
            app.data_feed
        );
        app.ligar_conector("clientes", "");
        assert!(app.project.fonte("clientes").unwrap().origem.is_none());
    }

    /// O aviso da origem é a única pista de que o app gerado vai cair na reserva do
    /// manifesto — e nota de exibição ou URL viva não podem acender o âmbar.
    #[test]
    fn o_arquivo_sumido_acende_o_aviso_e_a_url_nao() {
        let dir = std::env::temp_dir().join(format!("aether-ide-sumico-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dados")).unwrap();
        let mut app = painel_com_fonte(
            &dir.display().to_string(),
            DataSource::new("clientes").with_origem("csv:dados/clientes.csv"),
        );
        assert_eq!(
            app.conector_aviso("clientes").as_deref(),
            Some("dados/clientes.csv não está no disco"),
            "sem arquivo no disco o painel avisa"
        );
        std::fs::write(dir.join("dados/clientes.csv"), "id\n1\n").unwrap();
        assert_eq!(app.conector_aviso("clientes"), None, "no disco, sem aviso");
        app.project.fonte_mut("clientes").unwrap().origem = Some("https://acme.com/x".into());
        assert_eq!(
            app.conector_aviso("clientes"),
            None,
            "REST não tem arquivo para sumir"
        );
        // Com o token definido a origem está viva; sem ele o âmbar explica, sem vazar o valor.
        app.project.fonte_mut("clientes").unwrap().origem =
            Some("https://acme.com/x{Authorization: Bearer %AETHER_TESTE_TOKEN%}".into());
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "abc123") };
        assert_eq!(
            app.conector_aviso("clientes"),
            None,
            "REST autenticado não assusta"
        );
        unsafe { std::env::remove_var("AETHER_TESTE_TOKEN") };
        let aviso = app.conector_aviso("clientes").unwrap_or_default();
        assert!(aviso.contains("não está definida"), "{aviso}");
        assert!(!aviso.contains("abc123"), "o painel não cospe o token");
        app.project.fonte_mut("clientes").unwrap().origem = Some("planilha do chefe".into());
        assert_eq!(app.conector_aviso("clientes"), None, "nota não assusta");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// O que entra no projeto é o texto com o marcador: o token nunca é gravado, e a
    /// origem paginada volta canônica do conferidor.
    #[test]
    fn a_origem_autenticada_grava_o_marcador_nao_o_token() {
        let dir = std::env::temp_dir().join(format!("aether-ide-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = painel_com_fonte(
            &dir.display().to_string(),
            DataSource::new("clientes").with_origem("csv:dados/c.csv"),
        );
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "abc123") };
        app.ligar_conector(
            "clientes",
            "  https://acme.com/v1/x?page=*P*{Authorization: Bearer %AETHER_TESTE_TOKEN%} ",
        );
        let gravada = app.project.fonte("clientes").unwrap().origem.clone();
        assert_eq!(
            gravada.as_deref(),
            Some("https://acme.com/v1/x?page=*P*{Authorization: Bearer %AETHER_TESTE_TOKEN%}"),
            "{:?}",
            app.data_feed
        );
        assert!(
            !gravada.unwrap_or_default().contains("abc123"),
            "vazou o token"
        );
        assert_eq!(
            app.data_feed.clone().unwrap().1,
            "conector REST ligado em clientes — \"buscar linhas\" traz o esquema e as linhas"
        );
        app.ligar_conector("clientes", "https://acme.com/x{Authorization}");
        assert!(
            app.data_feed
                .clone()
                .unwrap()
                .1
                .contains("não é um cabeçalho")
        );
        assert!(
            app.project
                .fonte("clientes")
                .unwrap()
                .origem
                .as_deref()
                .unwrap()
                .contains("*P*"),
            "origem recusada não troca o que já estava certo"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// O `odbc:` entra no manifesto como o autor escreveu: DSN ou string de conexão,
    /// senha só como marcador. O `Dbq=` é o arquivo do banco, então o aviso "sumiu do
    /// disco" tem que alcançá-lo — igual ao `sqlite:`.
    #[test]
    fn a_conexao_odbc_grava_o_marcador_e_avisa_do_dbq() {
        let dir = std::env::temp_dir().join(format!("aether-ide-odbc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dados")).unwrap();
        let mut app = painel_com_fonte(
            &dir.display().to_string(),
            DataSource::new("clientes").with_origem("csv:dados/c.csv"),
        );
        unsafe { std::env::set_var("AETHER_TESTE_SENHA_MDB", "segredo") };
        const CONEXAO: &str = "odbc:Driver={Microsoft Access Driver (*.mdb)};Dbq=dados/loja.mdb;PWD=%AETHER_TESTE_SENHA_MDB%#dbo.clientes";

        app.ligar_conector("clientes", CONEXAO);
        let gravada = app
            .project
            .fonte("clientes")
            .unwrap()
            .origem
            .clone()
            .unwrap();
        assert_eq!(gravada, CONEXAO, "{:?}", app.data_feed);
        assert!(!gravada.contains("segredo"), "vazou a senha");
        assert_eq!(
            app.data_feed.clone().unwrap().1,
            "conector ODBC ligado em clientes — \"buscar linhas\" traz o esquema e as linhas"
        );
        // O Dbq ainda não está no disco: o aviso tem que dizer isso, com o caminho.
        assert_eq!(
            app.conector_aviso("clientes").as_deref(),
            Some("dados/loja.mdb não está no disco")
        );

        // Senha literal não entra no manifesto que é clonado e versionado.
        app.ligar_conector("clientes", "odbc:DSN_LOJA;PWD=segredo#clientes");
        assert!(app.data_feed.clone().unwrap().1.contains("não grave senha"));
        assert_eq!(
            app.project.fonte("clientes").unwrap().origem.as_deref(),
            Some(CONEXAO),
            "origem recusada não troca o que já estava certo"
        );

        std::fs::write(dir.join("dados/loja.mdb"), b"").unwrap();
        assert_eq!(app.conector_aviso("clientes"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn imagens_da_pagina(pagina: &str) -> Vec<String> {
        pagina
            .split("src=\"")
            .skip(1)
            .map(|resto| resto[..resto.find('"').unwrap_or(resto.len())].to_string())
            .filter(|alvo| !alvo.starts_with("data:"))
            .collect()
    }

    fn ancoras_da_pagina(pagina: &str) -> Vec<String> {
        pagina
            .split("href=\"#")
            .skip(1)
            .map(|resto| resto[..resto.find('"').unwrap_or(resto.len())].to_string())
            .collect()
    }

    /// `(grupo, dito na pílula, itens na lista)` de cada grupo da página. A última
    /// fatia de `<div class="grupo">` leva o resto do documento junto, então a
    /// contagem nasce do `<ul>` do próprio grupo e não do bloco inteiro.
    fn contagens_da_pagina(pagina: &str) -> Vec<(String, usize, usize)> {
        pagina
            .split("<div class=\"grupo\">")
            .skip(1)
            .map(|bloco| {
                let cabecalho = bloco.split("</h3>").next().unwrap_or_default();
                let grupo = cabecalho
                    .split("<h3>")
                    .nth(1)
                    .and_then(|resto| resto.split('<').next())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let dito = cabecalho
                    .split("class=\"contagem\">")
                    .nth(1)
                    .and_then(|resto| resto.split('<').next())
                    .and_then(|numero| numero.parse().ok())
                    .unwrap_or(0);
                let lista = bloco
                    .split("<ul>")
                    .nth(1)
                    .and_then(|resto| resto.split("</ul>").next())
                    .unwrap_or("");
                let itens = lista.match_indices("<li>").count();
                (grupo, dito, itens)
            })
            .collect()
    }

    /// A página inicial é a vitrine publicada pelo GitHub Pages a partir de `docs/`:
    /// cada promessa que faz ali precisa existir no repositório, senão o link do
    /// rodapé ou a pílula do grupo mentem para quem chega.
    #[test]
    fn a_pagina_inicial_promete_o_que_o_repositorio_tem() {
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pagina = std::fs::read_to_string(raiz.join("docs/index.html"))
            .expect("docs/index.html — a página inicial do GitHub Pages");

        for imagem in imagens_da_pagina(&pagina) {
            assert!(
                raiz.join("docs").join(&imagem).exists(),
                "a página manda em {imagem} e o arquivo não existe no repositório"
            );
        }

        let ids: Vec<&str> = pagina
            .split("id=\"")
            .skip(1)
            .map(|resto| &resto[..resto.find('"').unwrap_or(resto.len())])
            .collect();
        for ancora in ancoras_da_pagina(&pagina) {
            assert!(
                ids.contains(&ancora.as_str()),
                "o link #{ancora} da página não leva a lugar nenhum"
            );
        }

        for (grupo, dito, reais) in contagens_da_pagina(&pagina) {
            assert_eq!(
                dito, reais,
                "o grupo {grupo} anuncia {dito} itens e a lista tem {reais}"
            );
        }
    }
}
