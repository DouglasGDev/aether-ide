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
use aether_widgets::ui::{self as design, ACCENT, BORDER, CANVAS, Icon, MUTED, SURFACE, TEXT};
use eframe::egui;
use eframe::egui::RichText;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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
struct IdeOptions {
    show_grid: bool,
    snap: bool,
    snap_px: f32,
    show_tab_order: bool,
}

impl Default for IdeOptions {
    fn default() -> Self {
        Self {
            show_grid: true,
            snap: true,
            snap_px: 8.0,
            show_tab_order: false,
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
/// projeto enquanto os botões mexem nele.
#[derive(Clone)]
struct FonteResumo {
    colunas: Vec<(String, String)>,
    linhas: usize,
    origem: String,
    grade: Vec<Vec<String>>,
}

/// Registros à vista no painel: a grade não pinta mil linhas por quadro.
const GRADE_LIMITE: usize = 40;

/// A cor de quem avisa sem impedir — o `DARK_RED` é para o que bloqueia.
const AMBER: egui::Color32 = egui::Color32::from_rgb(176, 122, 16);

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
    data_rename: String,
    /// O texto do campo de origem, com a fonte a que ele pertence — trocar de fonte
    /// sem trocar o buffer escreveria conector na fonte errada.
    data_origem: String,
    data_origem_de: String,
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
    jamais_salvo: bool,
    file_dialog: Option<FileDialog>,
    confirm_new: bool,
    code_window: bool,
    code_tab: CodeTab,
    handlers_buffer: Option<String>,
    handlers_dirty: bool,
    jump_fn: Option<String>,
    message: String,
    options: IdeOptions,
    options_window: bool,
    theme_window: bool,
    theme_tab: ThemeTab,
    theme_reset_confirm: bool,
    styles_window: bool,
    style_gesture: Option<StyleGesture>,
    clipboard: Vec<(ComponentId, ComponentNode)>,
    /// O `cargo run` do app gerado, enquanto a janela do console estiver viva.
    run_child: Option<std::process::Child>,
    quadro: u64,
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
            data_rename: String::new(),
            data_origem: String::new(),
            data_origem_de: String::new(),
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
            jamais_salvo: true,
            file_dialog: None,
            confirm_new: false,
            code_window: false,
            code_tab: CodeTab::Handlers,
            handlers_buffer: None,
            handlers_dirty: false,
            jump_fn: None,
            message: "Designer de telas · layout absoluto · preview de design".into(),
            options: load_options(),
            options_window: false,
            theme_window: false,
            theme_tab: ThemeTab::Colors,
            theme_reset_confirm: false,
            styles_window: false,
            style_gesture: None,
            clipboard: Vec::new(),
            run_child: None,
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
            self.history
                .execute(Box::new(UpdateComponentCommand::new(node)), &mut self.doc);
        }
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
        *self = Self::default();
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
        self.file_dialog = Some(FileDialog {
            action,
            path: self.file_path.clone(),
            overwrite: false,
        });
    }

    fn show_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut open = true;
        let title = match dialog.action {
            FileAction::Open => "Abrir projeto",
            FileAction::Save => "Salvar projeto",
        };
        egui::Window::new(title)
            .id(egui::Id::new("file_dialog"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Caminho do arquivo .aetherproj (projeto) ou .aether (uma tela)");
                if ui
                    .add(egui::TextEdit::singleline(&mut dialog.path).desired_width(440.0))
                    .changed()
                {
                    dialog.overwrite = false;
                }
                if matches!(dialog.action, FileAction::Open) && self.is_dirty() {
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
                        if dialog.path.trim().is_empty() {
                            self.message = "Informe um caminho de arquivo.".into();
                            return;
                        }
                        match dialog.action {
                            FileAction::Save => {
                                if Path::new(&dialog.path).exists() && !dialog.overwrite {
                                    dialog.overwrite = true;
                                    return;
                                }
                                self.set_save_target(&dialog.path);
                                match self.save_project() {
                                    Ok(gravadas) => {
                                        self.message = if self.project_path.is_empty() {
                                            format!("Tela salva: {}", self.file_path)
                                        } else {
                                            format!(
                                                "{gravadas} telas salvas em {} + manifesto",
                                                self.project_folder().display()
                                            )
                                        };
                                        keep = false;
                                    }
                                    Err(error) => {
                                        self.message = format!("Não foi possível salvar: {error}")
                                    }
                                }
                            }
                            FileAction::Open => {
                                if self.open_any(&dialog.path) {
                                    keep = false;
                                }
                            }
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                });
            });
        if keep && open {
            self.file_dialog = Some(dialog);
        }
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
        self.project = project;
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
        self.project = project;
        self.fontes_dirty = true;
        self.data_selected = None;
        self.data_undo = None;
        self.data_edit = None;
        self.data_edit_row.clear();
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

    /// As ligações do projeto inteiro, marcando as que ficaram sem fonte ou coluna.
    fn bind_rows(&self) -> Vec<BindRow> {
        let mut out = Vec::new();
        for (screen, doc) in self.project_docs() {
            for flow in aether_core::data_binds(&doc) {
                let quebrado = self
                    .project
                    .fonte(&flow.bind.fonte)
                    .is_none_or(|fonte| fonte.field_index(&flow.bind.campo).is_none());
                out.push(BindRow {
                    screen: screen.clone(),
                    flow,
                    quebrado,
                });
            }
        }
        out
    }

    /// Todo gesto no painel Dados vale um desfazer e pede o inspetor atualizado.
    fn touch_fontes(&mut self) {
        self.data_undo = Some(FontesUndo {
            sources: self.project.sources.clone(),
            binds: Vec::new(),
        });
        self.fontes_dirty = true;
        self.data_refresh = 0;
        self.data_edit = None;
        self.data_edit_row.clear();
    }

    fn desfazer_fontes(&mut self) {
        let Some(undo) = self.data_undo.take() else {
            return;
        };
        self.project.sources = undo.sources;
        for (screen, id, antes) in undo.binds {
            let raiz = if screen == self.screen_active {
                Some(&mut self.doc.root)
            } else {
                self.stored
                    .get_mut(&screen)
                    .map(|estado| &mut estado.doc.root)
            };
            if let Some(node) = raiz.and_then(|raiz| raiz.find_mut(id)) {
                node.data_bind = antes;
            }
        }
        self.fontes_dirty = true;
        self.data_refresh = 0;
        self.data_edit = None;
        self.data_edit_row.clear();
        self.message = "Último gesto no painel Dados desfeito — salve com Ctrl+S.".into();
    }

    /// Traz para o bolso a tela que ainda só existe em arquivo: sem ela o painel
    /// religaria metade das ligações do projeto.
    fn ensure_stored(&mut self, nome: &str) {
        if nome == self.screen_active || self.stored.contains_key(nome) {
            return;
        }
        let caminho = self.screen_path(nome);
        let mut doc = load_document(Path::new(&caminho))
            .ok()
            .unwrap_or_else(|| DesignDocument::new(nome));
        doc.name = nome.to_string();
        let saved = doc.to_ron().unwrap_or_default();
        self.stored.insert(
            nome.to_string(),
            ScreenState {
                doc,
                saved,
                history: CommandHistory::new(),
                file_path: caminho,
                handlers: None,
                handlers_dirty: false,
            },
        );
    }

    /// Aplica a mudança de esquema nas telas abertas e nas guardadas em arquivo,
    /// guardando o antes de cada ligação para o desfazer do painel.
    fn religar(&mut self, op: &Religar) -> usize {
        let telas: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .collect();
        for nome in telas {
            self.ensure_stored(&nome);
        }
        let mut tocados = 0;
        let ativa = self.screen_active.clone();
        let mut antes = Vec::new();
        religar_arvore(&mut self.doc.root, op, &mut tocados, &mut antes);
        if let Some(undo) = self.data_undo.as_mut() {
            undo.binds
                .extend(antes.into_iter().map(|(id, b)| (ativa.clone(), id, b)));
        }
        for nome in self.stored.keys().cloned().collect::<Vec<_>>() {
            let mut antes = Vec::new();
            if let Some(estado) = self.stored.get_mut(&nome) {
                religar_arvore(&mut estado.doc.root, op, &mut tocados, &mut antes);
            }
            if let Some(undo) = self.data_undo.as_mut() {
                undo.binds
                    .extend(antes.into_iter().map(|(id, b)| (nome.clone(), id, b)));
            }
        }
        tocados
    }

    fn nova_fonte(&mut self, base: &str) {
        let raiz = base.trim();
        let raiz = if raiz.is_empty() { "fonte" } else { raiz };
        let nome = self.project.next_source_name(raiz);
        self.touch_fontes();
        self.project
            .sources
            .push(DataSource::new(&nome).with_field("id", FieldType::Inteiro));
        self.data_selected = Some(nome.clone());
        self.data_rename = nome.clone();
        self.message = format!("Fonte {nome} criada com a coluna id.");
    }

    fn renomear_fonte(&mut self, de: &str, para: &str) {
        let para = aether_core::snake_ident(para);
        if para.is_empty() {
            self.message = "Dê um nome para a fonte.".into();
            return;
        }
        if para == de {
            return;
        }
        if self.project.fonte(&para).is_some() {
            self.message = format!("Já existe a fonte {para}.");
            return;
        }
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.nome = para.clone();
        }
        let tocados = self.religar(&Religar::Fonte {
            de: de.to_string(),
            para: para.clone(),
        });
        self.data_selected = Some(para.clone());
        self.data_rename = para.clone();
        self.message = format!("Fonte {de} virou {para} · {tocados} ligações religadas.");
    }

    fn excluir_fonte(&mut self, nome: &str) {
        self.touch_fontes();
        self.project.sources.retain(|fonte| fonte.nome != nome);
        let tocados = self.religar(&Religar::SoltarFonte {
            de: nome.to_string(),
        });
        self.data_selected = self.project.sources.first().map(|fonte| fonte.nome.clone());
        self.data_rename = self.data_selected.clone().unwrap_or_default();
        self.message = format!("Fonte {nome} excluída · {tocados} ligações desfeitas.");
    }

    /// Importa o CSV do usuário para a fonte escolhida: o cabeçalho dá as colunas e
    /// os valores dão os tipos. A cópia de trabalho fica no manifesto.
    fn importar_csv(&mut self, nome: &str, caminho: &str) {
        let texto = match std::fs::read_to_string(caminho) {
            Ok(texto) => texto,
            Err(error) => {
                self.message = format!("Não foi possível ler o CSV: {error}");
                return;
            }
        };
        let mut fonte = match DataSource::from_csv(nome, &texto) {
            Ok(fonte) => fonte,
            Err(error) => {
                self.message = format!("CSV inválido: {error}");
                return;
            }
        };
        fonte.nome = nome.to_string();
        fonte.origem = Some(format!("csv:{}", caminho.trim()));
        let (colunas, linhas) = (fonte.campos.len(), fonte.linhas.len());
        self.touch_fontes();
        if let Some(alvo) = self.project.fonte_mut(nome) {
            alvo.campos = fonte.campos;
            alvo.linhas = fonte.linhas;
            alvo.origem = fonte.origem;
        }
        self.message =
            format!("{nome}: {colunas} colunas e {linhas} linhas importadas · salve com Ctrl+S");
    }

    /// Grava a origem como conector na fonte. A validação é a do core — o mesmo
    /// texto que o relatório F6 dá — e no manifesto entra a forma canônica.
    fn ligar_conector(&mut self, nome: &str, origem: &str) {
        let texto = origem.trim().to_string();
        let plano = match aether_core::Conector::analisar(&texto) {
            Ok(plano) => plano,
            Err(error) => {
                self.data_feed = Some((false, error.to_string()));
                return;
            }
        };
        if self.project.fonte(nome).is_none() {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        }
        let (gravar, aviso) = match &plano {
            Some(plano) => (
                plano.escrever(),
                format!(
                    "conector {} ligado em {nome} — \"buscar linhas\" traz o esquema e as linhas",
                    plano.rotulo()
                ),
            ),
            None if texto.is_empty() => (
                String::new(),
                "origem limpa: a fonte volta a viver só no manifesto".to_string(),
            ),
            None => (
                texto.clone(),
                format!("\"{texto}\" não é um conector — fica como nota de exibição"),
            ),
        };
        self.touch_fontes();
        let alvo = self
            .project
            .fonte_mut(nome)
            .expect("a fonte foi conferida acima");
        alvo.origem = if gravar.is_empty() {
            None
        } else {
            Some(gravar.clone())
        };
        self.data_origem = gravar;
        self.data_feed = Some((true, aviso));
    }

    /// Por que a origem pode não abrir agora, em uma frase: o arquivo sumiu do disco
    /// ou a variável de ambiente do token não está definida. É aviso, não erro: as
    /// linhas do manifesto salvam o app, e o `para_o_app` do codegen continua
    /// apontando para o mesmo lugar.
    fn conector_aviso(&self, nome: &str) -> Option<String> {
        let plano = self.project.fonte(nome)?.conector().ok().flatten()?;
        let aberto = match plano.expandido() {
            Ok(aberto) => aberto,
            Err(erro) => return Some(erro.to_string()),
        };
        let arquivo = aberto.arquivo()?;
        (!self.project_folder().join(arquivo).is_file())
            .then(|| format!("{arquivo} não está no disco"))
    }

    /// Abre o conector agora: esquema e linhas da origem entram no desenho, com
    /// desfazer. Se a origem não abre, nada é apagado e o erro aparece por extenso.
    fn buscar_linhas(&mut self, nome: &str) {
        let Some(origem) = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.origem.clone())
        else {
            self.data_feed = Some((false, "escreva a origem antes de buscar".into()));
            return;
        };
        let base = self.project_folder();
        match aether_data::fonte(nome, &origem, &base) {
            Ok(dados) => {
                let (colunas, linhas) = (dados.campos.len(), dados.linhas.len());
                if self.project.fonte(nome).is_none() {
                    self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
                    return;
                }
                self.touch_fontes();
                let alvo = self
                    .project
                    .fonte_mut(nome)
                    .expect("a fonte foi conferida acima");
                alvo.campos = dados.campos;
                alvo.linhas = dados.linhas;
                self.data_feed = Some((
                    true,
                    format!("{colunas} colunas · {linhas} linhas de {origem}"),
                ));
                self.message = format!(
                    "{nome}: {colunas} colunas e {linhas} linhas do conector · Ctrl+S salva"
                );
            }
            Err(error) => {
                self.data_feed = Some((false, error));
                self.message = format!("{nome}: a origem não abriu — o desenho ficou como estava");
            }
        }
    }

    fn exportar_csv(&mut self, nome: &str, caminho: &str) {
        let Some(texto) = self.project.fonte(nome).map(DataSource::para_csv) else {
            self.message = "Escolha a fonte antes de exportar.".into();
            return;
        };
        self.message = match std::fs::write(caminho, texto) {
            Ok(()) => format!("{nome} exportado para {caminho}"),
            Err(error) => format!("Não foi possível escrever o CSV: {error}"),
        };
    }

    fn add_coluna(&mut self, de: &str, nome: &str, tipo: FieldType) {
        let coluna = aether_core::snake_ident(nome);
        if coluna.is_empty() {
            self.message = "A coluna precisa de um nome.".into();
            return;
        }
        if self
            .project
            .fonte(de)
            .is_some_and(|fonte| fonte.field_index(&coluna).is_some())
        {
            self.message = format!("{de} já tem a coluna {coluna}.");
            return;
        }
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.campos.push(DataField {
                nome: coluna.clone(),
                tipo,
            });
            for linha in fonte.linhas.iter_mut() {
                linha.push(DataValue::Vazio);
            }
        }
        self.data_col_nome.clear();
        self.message = format!("{de}.{coluna} adicionada.");
    }

    fn drop_coluna(&mut self, de: &str, campo: &str) {
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de)
            && let Some(indice) = fonte.field_index(campo)
        {
            fonte.campos.remove(indice);
            for linha in fonte.linhas.iter_mut() {
                if indice < linha.len() {
                    linha.remove(indice);
                }
            }
        }
        let tocados = self.religar(&Religar::SoltarColuna {
            fonte: de.to_string(),
            campo: campo.to_string(),
        });
        self.message = format!("Coluna {campo} de {de} removida · {tocados} ligações desfeitas.");
    }

    /// Registro novo em branco, como o `Append` do Delphi: o usuário digita na grade
    /// e o manifesto guarda.
    fn acrescentar_linha(&mut self, de: &str) {
        let Some(indice) = self.project.fonte(de).map(|fonte| fonte.linhas.len()) else {
            return;
        };
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.push_bruto(&[]);
        }
        self.editar_linha(de, indice);
    }

    fn editar_linha(&mut self, de: &str, indice: usize) {
        let Some(row) = self
            .project
            .fonte(de)
            .filter(|fonte| indice < fonte.linhas.len())
            .map(|fonte| {
                fonte.linhas.get(indice).map_or_else(Vec::new, |l| {
                    l.iter().map(DataValue::texto_exibicao).collect()
                })
            })
        else {
            return;
        };
        self.data_edit = Some((de.to_string(), indice));
        self.data_edit_row = row;
    }

    /// Grava o texto digitado pelo tipo de cada coluna — a mesma regra da importação.
    fn aplicar_linha(&mut self) {
        let Some((fonte, indice)) = self.data_edit.clone() else {
            return;
        };
        let Some(tipos) = self
            .project
            .fonte(&fonte)
            .map(|f| f.campos.iter().map(|c| c.tipo).collect::<Vec<_>>())
        else {
            return;
        };
        let valores = std::mem::take(&mut self.data_edit_row);
        let linha: Vec<DataValue> = tipos
            .iter()
            .enumerate()
            .map(|(i, tipo)| {
                valores
                    .get(i)
                    .map_or(DataValue::Vazio, |v| DataValue::analisar(*tipo, v))
            })
            .collect();
        let total = self
            .project
            .fonte(&fonte)
            .map_or(0, |f| f.linhas.len().max(indice + 1));
        self.touch_fontes();
        if let Some(f) = self.project.fonte_mut(&fonte)
            && let Some(alvo) = f.linhas.get_mut(indice)
        {
            *alvo = linha;
        }
        self.message = format!(
            "Linha {}/{} de {fonte} gravada no projeto.",
            indice + 1,
            total
        );
    }

    fn drop_linha(&mut self, de: &str, indice: usize) {
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de)
            && indice < fonte.linhas.len()
        {
            fonte.linhas.remove(indice);
        }
        if self
            .data_edit
            .as_ref()
            .is_some_and(|(f, i)| f == de && *i >= indice)
        {
            self.data_edit = None;
            self.data_edit_row.clear();
        }
    }

    /// As ações com destino do projeto inteiro, marcando as que apontam para fora.
    fn nav_rows(&self) -> Vec<NavRow> {
        let telas: Vec<&str> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.as_str())
            .collect();
        let mut out = Vec::new();
        for (screen, doc) in self.project_docs() {
            for flow in aether_core::nav_flows(&doc) {
                let solto = !matches!(flow.target.mode, aether_core::NavMode::Back)
                    && !telas.contains(&flow.target.screen.as_str());
                out.push(NavRow {
                    screen: screen.clone(),
                    flow,
                    solto,
                });
            }
        }
        out
    }

    /// Roda o app desenhado sem abrir janela nem gerar código: a sonda clica cada ação
    /// declarada e confere se ela foi para a tela prometida, mexeu o registro prometido
    /// e deixou a letra legível nos estados do mouse. É o `aether-valida` dentro do IDE.
    fn validar_app(&mut self) {
        self.flush_inspector();
        self.flush_style_gesture();
        let docs = self.project_docs();
        let rel = aether_runtime::validar::conferir(&self.project, &docs);
        self.message = match (rel.bloqueios().len(), rel.avisos().len()) {
            (0, 0) => format!(
                "Validação: {} ações conferidas, nada a apontar.",
                rel.acoes.len()
            ),
            (b, 0) => format!("Validação: {b} bloqueio(s) para consertar antes de gerar."),
            (0, a) => format!("Validação: {a} aviso(s), nada bloqueia."),
            (b, a) => format!("Validação: {b} bloqueio(s) e {a} aviso(s)."),
        };
        self.relatorio = rel;
        self.validar_window = true;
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
        let mut doc = load_document(Path::new(&caminho))
            .ok()
            .unwrap_or_else(|| DesignDocument::new(nome));
        doc.name = nome.to_string();
        self.doc = doc;
        self.saved_document = self.doc.to_ron().unwrap_or_default();
        self.file_path = caminho;
        self.history = CommandHistory::new();
        self.clear_handlers_buffer();
    }

    /// O que é por tela e não pode atravessar a troca: seleção, arrasto em curso,
    /// inspetor e o salto para a função do handler.
    fn reset_screen_editors(&mut self) {
        self.selection.deselect();
        self.canvas.cancel_gesture();
        self.inspector = ObjectInspector::default();
        self.fontes_dirty = true;
        self.jump_fn = None;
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
        self.message = format!(
            "Tela {nome} · {} telas no projeto",
            self.project.screens.len()
        );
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
        self.stash_active();
        // A tela nova herda o viewport da que estava na frente: a prancheta não
        // muda de tamanho sozinha no meio do trabalho.
        let mut doc = DesignDocument::new(&nome);
        doc.metadata.target_width = lar;
        doc.metadata.target_height = alt;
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
            std::fs::write(&caminho, &texto).map_err(|error| format!("{caminho}: {error}"))?;
            gravadas += 1;
            if nome == self.screen_active {
                self.saved_document = texto;
            } else if let Some(estado) = self.stored.get_mut(&nome) {
                estado.saved = texto;
            }
        }
        if !self.project_path.is_empty() {
            let manifesto = self.project.to_ron().map_err(|error| error.to_string())?;
            std::fs::write(&self.project_path, manifesto).map_err(|error| error.to_string())?;
        }
        self.jamais_salvo = false;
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
                    "{gravadas} telas salvas em {}",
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

    /// Abas de tela no topo da prancheta: trocar, criar, renomear, duplicar,
    /// remover e escolher a inicial. A estrela marca a tela que abre o app.
    fn draw_screen_tabs(&mut self, ui: &mut egui::Ui) -> Option<ScreenAction> {
        let mut pedida: Option<ScreenAction> = None;
        let telas: Vec<(String, bool)> = self
            .project
            .screens
            .iter()
            .map(|s| (s.name.clone(), self.project.is_start(&s.name)))
            .collect();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            for (nome, inicial) in telas {
                let ativa = self.screen_active == nome;
                let sucio = self.screen_is_dirty(&nome);
                let sinal = if inicial { "* " } else { "" };
                let ponto = if sucio { " ." } else { "" };
                let arquivo = self.screen_file(&nome);
                let resp = ui.add_sized(
                    [64.0_f32.max(nome.len() as f32 * 6.4 + 18.0), 22.0],
                    egui::SelectableLabel::new(
                        ativa,
                        RichText::new(format!("{sinal}{nome}{ponto}")).size(12.5),
                    ),
                );
                resp.clone().on_hover_text(format!(
                    "{nome} · {arquivo}{} · botão direito para o resto",
                    if inicial { " · tela inicial" } else { "" }
                ));
                if resp.clicked() && !ativa {
                    pedida = Some(ScreenAction::Select(nome.clone()));
                }
                let alvo = nome.clone();
                resp.context_menu(|ui| {
                    if ui.button("Editar").clicked() {
                        pedida = Some(ScreenAction::Select(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Renomear…").clicked() {
                        pedida = Some(ScreenAction::Rename(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Duplicar").clicked() {
                        pedida = Some(ScreenAction::Duplicate(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Definir como inicial").clicked() {
                        pedida = Some(ScreenAction::SetStart(alvo.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Remover do projeto…").clicked() {
                        pedida = Some(ScreenAction::Delete(alvo.clone()));
                        ui.close_menu();
                    }
                });
            }
        });
        if ui
            .button("+")
            .on_hover_text("Nova tela (form) no projeto · Ctrl+S grava o arquivo")
            .clicked()
        {
            pedida = Some(ScreenAction::New);
        }
        pedida
    }

    fn apply_screen_action(&mut self, acao: ScreenAction) {
        match acao {
            ScreenAction::Select(nome) => self.switch_screen(&nome),
            ScreenAction::New => {
                self.add_screen("Tela");
            }
            ScreenAction::Duplicate(nome) => {
                self.duplicate_screen(&nome);
            }
            ScreenAction::Rename(nome) => {
                self.renaming = Some((nome.clone(), nome));
            }
            ScreenAction::Delete(nome) => self.confirm_delete_screen = Some(nome),
            ScreenAction::SetStart(nome) => self.set_start_screen(&nome),
        }
    }

    /// Janela de renomear tela e a confirmacao antes de remover — remover tira do
    /// projeto e nao apaga o `.aether` do disco.
    fn show_screen_windows(&mut self, ctx: &egui::Context) {
        if let Some((atual, editado)) = self.renaming.clone() {
            let mut open = true;
            let mut texto = editado;
            let mut aplicar = false;
            let mut fechar = false;
            egui::Window::new(format!("Renomear tela — {atual}"))
                .id(egui::Id::new("rename_screen"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Nome da tela e do arquivo .aether");
                    ui.add(
                        egui::TextEdit::singleline(&mut texto)
                            .desired_width(260.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    ui.label(
                        RichText::new(
                            "Vira identificador Rust no código gerado: letras, números e _.",
                        )
                        .size(10.5)
                        .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Renomear").clicked() {
                            aplicar = true;
                            fechar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            fechar = true;
                        }
                    });
                });
            if aplicar {
                self.rename_screen(&atual, &texto);
                self.renaming = None;
            } else if open && !fechar {
                self.renaming = Some((atual, texto));
            } else {
                self.renaming = None;
            }
        }
        if let Some(nome) = self.confirm_delete_screen.clone() {
            let mut open = true;
            let mut sim = false;
            let mut fechar = false;
            let arquivo = self.screen_file(&nome);
            egui::Window::new(format!("Remover tela — {nome}"))
                .id(egui::Id::new("delete_screen"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("Tira a tela {nome} do projeto."));
                    ui.label(
                        RichText::new(format!(
                            "O arquivo {arquivo} continua no disco com o conteúdo atual."
                        ))
                        .size(10.5)
                        .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Remover").clicked() {
                            sim = true;
                            fechar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            fechar = true;
                        }
                    });
                });
            if sim {
                self.remove_screen(&nome);
            }
            if fechar || !open {
                self.confirm_delete_screen = None;
            }
        }
    }

    /// O mapa de navegação do app: cada tela, cada ação que troca de tela e para
    /// onde ela vai. Destino fora do projeto aparece marcado — é o "Form not found"
    /// do Delphi, porém visto antes de rodar.
    fn show_nav_window(&mut self, ctx: &egui::Context) {
        if !self.nav_window {
            return;
        }
        if self.quadro >= self.nav_refresh {
            self.nav_refresh = self.quadro + 24;
            self.nav_snapshot = self.nav_rows();
        }
        let inicial = self.project.start.clone();
        let nomes: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .collect();
        let linhas = self.nav_snapshot.clone();
        let mut vistos: HashSet<String> = HashSet::new();
        let soltos: Vec<String> = linhas
            .iter()
            .filter(|linha| linha.solto)
            .map(|linha| linha.flow.target.screen.clone())
            .filter(|nome| vistos.insert(nome.clone()))
            .collect();
        let mut aberto = true;
        egui::Window::new(format!("Navegação do app — {}", self.project.name))
            .id(egui::Id::new("nav_window"))
            .default_size([640.0, 460.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ações mudam de tela · tela inicial {inicial}",
                        linhas.len()
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
                if nomes.len() < 2 {
                    ui.label(
                        RichText::new(
                            "Um app com uma tela só não tem para onde ir: use Projeto › Nova tela.",
                        )
                        .size(11.5)
                        .color(ACCENT),
                    );
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for nome in &nomes {
                            let aqui: Vec<&NavRow> = linhas
                                .iter()
                                .filter(|linha| &linha.screen == nome)
                                .collect();
                            ui.label(
                                RichText::new(format!(
                                    "{nome}{}",
                                    if nome == &inicial { " · inicial" } else { "" }
                                ))
                                .strong()
                                .size(12.5),
                            );
                            if aqui.is_empty() {
                                ui.label(
                                    RichText::new("nenhuma ação troca de tela")
                                        .size(11.0)
                                        .color(MUTED),
                                );
                                continue;
                            }
                            for linha in aqui {
                                let modo = match linha.flow.target.mode {
                                    aether_core::NavMode::Back => "volta para",
                                    aether_core::NavMode::Replace => "troca por",
                                    aether_core::NavMode::Push => "empilha",
                                };
                                let destino = match linha.flow.target.mode {
                                    aether_core::NavMode::Back => "a tela anterior".to_string(),
                                    _ => linha.flow.target.screen.clone(),
                                };
                                let origem = if linha.flow.component.is_empty() {
                                    "componente sem nome"
                                } else {
                                    linha.flow.component.as_str()
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if linha.solto { "⚠" } else { "·" })
                                            .size(12.0)
                                            .color(if linha.solto { ACCENT } else { MUTED }),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} {modo} {destino}",
                                            origem, linha.flow.event
                                        ))
                                        .size(11.5)
                                        .color(TEXT),
                                    );
                                    if linha.solto {
                                        ui.label(
                                            RichText::new("fora do projeto")
                                                .size(10.5)
                                                .color(ACCENT),
                                        );
                                    }
                                });
                            }
                            ui.add_space(4.0);
                        }
                    });
                if !soltos.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new("Destinos que ainda não são tela do projeto:")
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        for nome in &soltos {
                            if ui
                                .button(format!("Criar {nome}"))
                                .on_hover_text("Cria a tela que estas ações procuram.")
                                .clicked()
                            {
                                self.add_screen(nome);
                                self.nav_refresh = 0;
                            }
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button("Gerar o app     Ctrl+G")
                        .on_hover_text("Escreve o app inteiro: um módulo por tela.")
                        .clicked()
                    {
                        self.generate_project();
                        self.nav_refresh = 0;
                    }
                    if ui
                        .button("Rodar     F5")
                        .on_hover_text("Abre o app com todas as telas no runtime nativo.")
                        .clicked()
                    {
                        self.run_project();
                    }
                });
            });
        self.nav_window = aberto;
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

    /// A janela do relatório: o inventário das ações e o que a sonda apontou ao clicar
    /// cada uma, com o atalho que leva o cursor ao componente do problema.
    fn show_validar_window(&mut self, ctx: &egui::Context) {
        if !self.validar_window {
            return;
        }
        let rel = self.relatorio.clone();
        let nome_projeto = self.project.name.clone();
        let bloqueios = rel.bloqueios();
        let avisos = rel.avisos();
        let mut aberto = true;
        egui::Window::new(format!("Validação do app — {nome_projeto}"))
            .id(egui::Id::new("validar_window"))
            .default_size([700.0, 480.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ações conferidas · {} bloqueiam · {} avisam",
                        rel.acoes.len(),
                        bloqueios.len(),
                        avisos.len()
                    ))
                    .size(12.0)
                    .color(if bloqueios.is_empty() {
                        MUTED
                    } else {
                        egui::Color32::DARK_RED
                    })
                    .strong(),
                );
                ui.label(
                    RichText::new(
                        "A sonda clicou cada ação do desenho sem abrir janela: conferiu a tela \
                         que abriu, o registro que mexeu e a letra nos estados do mouse.",
                    )
                    .size(10.5)
                    .color(MUTED),
                );
                if rel.esta_limpo() {
                    ui.label(
                        RichText::new("Nada a apontar: as ações levam aonde o desenho manda.")
                            .size(11.5)
                            .color(ACCENT),
                    );
                }
                for (titulo, lista, cor, marca) in [
                    (
                        "Para consertar antes de gerar",
                        &bloqueios,
                        egui::Color32::DARK_RED,
                        "✕",
                    ),
                    ("Avisos", &avisos, AMBER, "⚠"),
                ] {
                    if lista.is_empty() {
                        continue;
                    }
                    ui.separator();
                    ui.label(RichText::new(titulo).size(12.0).color(cor).strong());
                    for achado in lista.iter().copied() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(marca).size(12.0).color(cor));
                            let origem = if achado.componente.is_empty() {
                                achado.tela.as_str()
                            } else {
                                &achado.componente
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · {}",
                                    achado.tela, origem, achado.codigo
                                ))
                                .size(11.5)
                                .color(TEXT)
                                .strong(),
                            );
                            if ui
                                .button("ir")
                                .on_hover_text("Mostra o componente na tela.")
                                .clicked()
                            {
                                if achado.tela != self.screen_active {
                                    self.switch_screen(&achado.tela);
                                }
                                self.select_by_name(origem);
                            }
                        });
                        ui.label(RichText::new(&achado.descricao).size(11.0).color(MUTED));
                        ui.add_space(3.0);
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new("O que cada ação faz")
                        .size(12.0)
                        .color(TEXT)
                        .strong(),
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(220.0)
                    .show(ui, |ui| {
                        if rel.acoes.is_empty() {
                            ui.label(
                                RichText::new(
                                    "nenhuma ação declarada — os botões ainda não fazem nada",
                                )
                                .size(11.0)
                                .color(MUTED),
                            );
                        }
                        for acao in &rel.acoes {
                            ui.label(
                                RichText::new(acao.linha())
                                    .monospace()
                                    .size(11.0)
                                    .color(TEXT),
                            );
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button("Revalidar")
                        .on_hover_text("Roda a sonda de novo com o desenho atual.")
                        .clicked()
                    {
                        self.validar_app();
                    }
                    if ui
                        .button("Gerar o app     Ctrl+G")
                        .on_hover_text("Escreve o app inteiro: um módulo por tela.")
                        .clicked()
                    {
                        self.generate_project();
                    }
                    if ui
                        .button("Rodar     F5")
                        .on_hover_text("Abre o app com todas as telas no runtime nativo.")
                        .clicked()
                    {
                        self.run_project();
                    }
                });
            });
        self.validar_window = aberto;
    }

    /// O painel Dados do projeto: as fontes que as telas ligam, o esquema, as linhas
    /// e o CSV que as alimenta — o `TClientDataSet` à vista, como no Delphi.
    fn show_data_window(&mut self, ctx: &egui::Context) {
        if !self.data_window {
            return;
        }
        if self.quadro >= self.data_refresh {
            self.data_refresh = self.quadro + 24;
            self.data_snapshot = self.bind_rows();
        }
        let nomes: Vec<String> = self
            .project
            .sources
            .iter()
            .map(|fonte| fonte.nome.clone())
            .collect();
        let selecionada = self
            .data_selected
            .clone()
            .filter(|nome| nomes.contains(nome))
            .or_else(|| nomes.first().cloned());
        // O campo de origem pertence à fonte escolhida: sem trocar o buffer junto,
        // ligar um conector escreveria na fonte anterior.
        if self.data_origem_de != selecionada.as_deref().unwrap_or_default() {
            self.data_origem_de = selecionada.clone().unwrap_or_default();
            self.data_origem = selecionada
                .as_ref()
                .and_then(|nome| self.project.fonte(nome))
                .and_then(|fonte| fonte.origem.clone())
                .unwrap_or_default();
            self.data_feed = None;
        }
        let resumo = selecionada
            .as_ref()
            .and_then(|nome| self.project.fonte(nome))
            .map(|fonte| FonteResumo {
                colunas: fonte
                    .campos
                    .iter()
                    .map(|c| (c.nome.clone(), c.tipo.rotulo().to_string()))
                    .collect(),
                linhas: fonte.linhas.len(),
                origem: fonte.origem.clone().unwrap_or_default(),
                grade: fonte
                    .linhas
                    .iter()
                    .take(GRADE_LIMITE)
                    .map(|l| l.iter().map(DataValue::texto_exibicao).collect())
                    .collect(),
            });
        let snapshot = self.data_snapshot.clone();
        let liga = |fonte: &str, campo: Option<&str>| -> usize {
            snapshot
                .iter()
                .filter(|linha| {
                    linha.flow.bind.fonte == fonte
                        && campo.is_none_or(|c| linha.flow.bind.campo == c)
                })
                .count()
        };
        let quebradas: Vec<BindRow> = self
            .data_snapshot
            .iter()
            .filter(|linha| linha.quebrado)
            .cloned()
            .collect();
        let mut aberto = true;
        egui::Window::new(format!("Fontes de dados — {}", self.project.name))
            .id(egui::Id::new("data_window"))
            .default_size([880.0, 560.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} fontes · {} ligações · {} quebradas",
                        nomes.len(),
                        self.data_snapshot.len(),
                        quebradas.len()
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("FONTES DO PROJETO").size(10.5).color(MUTED));
                        egui::ScrollArea::vertical()
                            .max_height(210.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for nome in &nomes {
                                    let sel = selecionada.as_deref() == Some(nome.as_str());
                                    if ui
                                        .selectable_label(sel, RichText::new(nome).monospace())
                                        .on_hover_text("Escolher esta fonte")
                                        .clicked()
                                    {
                                        self.data_selected = Some(nome.clone());
                                        self.data_rename = nome.clone();
                                        self.data_edit = None;
                                        self.data_edit_row.clear();
                                    }
                                    if let Some(fonte) = self.project.fonte(nome) {
                                        ui.label(
                                            RichText::new(format!(
                                                "  {} colunas · {} linhas · {} ligações",
                                                fonte.campos.len(),
                                                fonte.linhas.len(),
                                                liga(nome, None)
                                            ))
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    }
                                }
                            });
                        if nomes.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Nenhuma fonte ainda. Crie uma e importe o CSV do projeto.",
                                )
                                .size(11.5)
                                .color(MUTED),
                            );
                        }
                        ui.separator();
                        ui.label(RichText::new("NOVA FONTE").size(10.5).color(MUTED));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_new)
                                    .desired_width(120.0)
                                    .hint_text("pedido"),
                            );
                            if ui
                                .small_button("criar")
                                .on_hover_text("Nasce com a coluna id; o resto vem do CSV.")
                                .clicked()
                            {
                                let base = self.data_new.clone();
                                self.nova_fonte(&base);
                                self.data_new.clear();
                            }
                        });
                        ui.separator();
                        ui.label(
                            RichText::new("CSV (caminho no disco)")
                                .size(10.5)
                                .color(MUTED),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.data_csv)
                                .desired_width(220.0)
                                .hint_text("dados/pedidos.csv"),
                        );
                        ui.horizontal(|ui| {
                            let tem = selecionada.is_some() && !self.data_csv.trim().is_empty();
                            ui.add_enabled_ui(tem, |ui| {
                                if ui
                                    .small_button("importar para a fonte")
                                    .on_hover_text(
                                        "O cabeçalho dá as colunas e os valores dão os tipos",
                                    )
                                    .clicked()
                                {
                                    let nome = selecionada.clone().unwrap_or_default();
                                    let caminho = self.data_csv.trim().to_string();
                                    self.importar_csv(&nome, &caminho);
                                }
                                if ui
                                    .small_button("exportar a fonte")
                                    .on_hover_text("Escreve a fonte como CSV no caminho acima.")
                                    .clicked()
                                {
                                    let nome = selecionada.clone().unwrap_or_default();
                                    let caminho = self.data_csv.trim().to_string();
                                    self.exportar_csv(&nome, &caminho);
                                }
                            });
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let (Some(resumo), Some(nome_sel)) = (resumo.clone(), selecionada.clone())
                        else {
                            ui.label(
                                RichText::new("Escolha ou crie uma fonte à esquerda.")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{nome_sel} · {} registros", resumo.linhas))
                                    .strong()
                                    .size(12.5),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_rename)
                                    .desired_width(110.0)
                                    .hint_text("novo nome"),
                            );
                            if ui.small_button("renomear").clicked() {
                                let para = self.data_rename.clone();
                                self.renomear_fonte(&nome_sel, &para);
                            }
                            if ui
                                .small_button("excluir")
                                .on_hover_text("Desliga quem aponta para ela antes de apagar.")
                                .clicked()
                            {
                                self.excluir_fonte(&nome_sel);
                            }
                        });
                        ui.separator();
                        ui.label(
                            RichText::new(
                                "CONECTOR EXTERNO — csv:dados.csv · sqlite:loja.db#pedidos · https://api/x#data.itens",
                            )
                            .size(10.5)
                            .color(MUTED),
                        );
                        ui.label(
                            RichText::new(
                                "REST — ?page=*P* anda sozinho · {Authorization: Bearer %TOKEN%} autentica",
                            )
                            .size(10.5)
                            .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_origem)
                                    .desired_width(320.0)
                                    .hint_text("sqlite:loja.db#clientes"),
                            );
                            if ui
                                .small_button("ligar")
                                .on_hover_text(
                                    "Confere a origem e grava na fonte. O token fica como %VAR%: o IDE expande na hora de abrir, nunca ao gravar o projeto.",
                                )
                                .clicked()
                            {
                                let origem = self.data_origem.clone();
                                self.ligar_conector(&nome_sel, &origem);
                            }
                            let vivo = aether_core::Conector::analisar(&self.data_origem)
                                .ok()
                                .flatten()
                                .is_some();
                            ui.add_enabled_ui(vivo, |ui| {
                                if ui
                                    .small_button("buscar linhas")
                                    .on_hover_text(
                                        "Abre a origem agora e troca o esquema e as linhas do desenho. O que estava lá volta no desfazer.",
                                    )
                                    .clicked()
                                {
                                    self.buscar_linhas(&nome_sel);
                                }
                            });
                        });
                        if let Some((ok, texto)) = self.data_feed.clone() {
                            ui.label(
                                RichText::new(texto)
                                    .size(11.0)
                                    .color(if ok {
                                        ACCENT
                                    } else {
                                        egui::Color32::DARK_RED
                                    }),
                            );
                        } else if !resumo.origem.is_empty() {
                            let nota = aether_core::Conector::analisar(&resumo.origem)
                                .ok()
                                .flatten()
                                .map(|plano| plano.rotulo().to_string())
                                .unwrap_or_else(|| "nota".to_string());
                            let aviso = self.conector_aviso(&nome_sel);
                            ui.label(
                                RichText::new(match &aviso {
                                    Some(motivo) => format!(
                                        "origem ligada: {nota} · {} — {motivo}",
                                        resumo.origem
                                    ),
                                    None => {
                                        format!("origem ligada: {nota} · {}", resumo.origem)
                                    }
                                })
                                .size(10.5)
                                .color(if aviso.is_some() {
                                    AMBER
                                } else {
                                    MUTED
                                }),
                            );
                        }
                        if resumo.colunas.is_empty() {
                            ui.label(
                                RichText::new("Sem colunas: o app não compila com fonte vazia.")
                                    .size(11.5)
                                    .color(ACCENT),
                            );
                        }
                        ui.label(RichText::new("COLUNAS").size(10.5).color(MUTED));
                        for (coluna, tipo) in &resumo.colunas {
                            let quantas = liga(&nome_sel, Some(coluna));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(coluna).monospace().size(11.5).color(TEXT));
                                ui.label(RichText::new(tipo).size(10.5).color(MUTED));
                                if quantas > 0 {
                                    ui.label(
                                        RichText::new(format!("{quantas} ligações"))
                                            .size(10.5)
                                            .color(ACCENT),
                                    );
                                }
                                if ui.small_button("remover").clicked() {
                                    self.drop_coluna(&nome_sel, coluna);
                                }
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_col_nome)
                                    .desired_width(90.0)
                                    .hint_text("coluna"),
                            );
                            egui::ComboBox::from_id_salt("data_col_tipo")
                                .selected_text(self.data_col_tipo.rotulo())
                                .show_ui(ui, |ui| {
                                    for tipo in [
                                        FieldType::Texto,
                                        FieldType::Inteiro,
                                        FieldType::Decimal,
                                        FieldType::Data,
                                        FieldType::Logico,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.data_col_tipo,
                                            tipo,
                                            tipo.rotulo(),
                                        );
                                    }
                                });
                            if ui.small_button("adicionar").clicked() {
                                let nome = self.data_col_nome.clone();
                                let tipo = self.data_col_tipo;
                                self.add_coluna(&nome_sel, &nome, tipo);
                            }
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("REGISTROS").size(10.5).color(MUTED));
                            if ui
                                .small_button("acrescentar linha")
                                .on_hover_text("Registro em branco no fim, como o Append.")
                                .clicked()
                            {
                                self.acrescentar_linha(&nome_sel);
                            }
                        });
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (i, linha) in resumo.grade.iter().enumerate() {
                                    let editando = self
                                        .data_edit
                                        .as_ref()
                                        .is_some_and(|(f, idx)| *idx == i && f == &nome_sel);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:>3}", i + 1))
                                                .monospace()
                                                .size(10.5)
                                                .color(MUTED),
                                        );
                                        if editando {
                                            for celula in self.data_edit_row.iter_mut() {
                                                ui.add(
                                                    egui::TextEdit::singleline(celula)
                                                        .desired_width(90.0)
                                                        .char_limit(120),
                                                );
                                            }
                                            if ui.small_button("ok").clicked() {
                                                self.aplicar_linha();
                                            }
                                            if ui.small_button("cancelar").clicked() {
                                                self.data_edit = None;
                                                self.data_edit_row.clear();
                                            }
                                        } else {
                                            for celula in linha {
                                                ui.label(
                                                    RichText::new(if celula.is_empty() {
                                                        "—"
                                                    } else {
                                                        celula.as_str()
                                                    })
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(TEXT),
                                                );
                                            }
                                            if ui.small_button("editar").clicked() {
                                                self.editar_linha(&nome_sel, i);
                                            }
                                            if ui.small_button("apagar").clicked() {
                                                self.drop_linha(&nome_sel, i);
                                            }
                                        }
                                    });
                                }
                            });
                        if resumo.linhas > resumo.grade.len() {
                            ui.label(
                                RichText::new(format!(
                                    "+ {} registros além dos {} mostrados",
                                    resumo.linhas - resumo.grade.len(),
                                    resumo.grade.len()
                                ))
                                .size(10.5)
                                .color(MUTED),
                            );
                        }
                    });
                });
                if !quebradas.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new("Ligações sem fonte ou coluna no projeto:")
                            .size(11.0)
                            .color(ACCENT),
                    );
                    for linha in &quebradas {
                        ui.label(
                            RichText::new(format!(
                                "{} · {} → {}.{}",
                                linha.screen,
                                if linha.flow.component.is_empty() {
                                    "componente sem nome"
                                } else {
                                    linha.flow.component.as_str()
                                },
                                linha.flow.bind.fonte,
                                linha.flow.bind.campo
                            ))
                            .size(11.0)
                            .color(TEXT),
                        );
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(self.data_undo.is_some(), |ui| {
                        if ui
                            .button("Desfazer o último gesto")
                            .on_hover_text("Volta as fontes do projeto ao estado de antes.")
                            .clicked()
                        {
                            self.desfazer_fontes();
                        }
                    });
                    if ui
                        .button("Gerar o app     Ctrl+G")
                        .on_hover_text("Escreve src/data.rs com o registro do projeto.")
                        .clicked()
                    {
                        self.generate_project();
                    }
                    if ui
                        .button("Rodar     F5")
                        .on_hover_text("Abre o app com as fontes já abertas no runtime.")
                        .clicked()
                    {
                        self.run_project();
                    }
                });
            });
        self.data_window = aberto;
    }

    /// O app gerado pode ser fechado pelo usuário; aqui o IDE percebe e libera o "Parar".
    fn poll_run(&mut self) {
        let vivo = self
            .run_child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
        if !vivo && self.run_child.is_some() {
            self.run_child = None;
            self.message = "App encerrado — F5 roda de novo.".into();
        }
    }

    /// Gera o projeto e abre o app no runtime nativo (F5).
    fn run_project(&mut self) {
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
        if self.run_child.is_some() {
            self.stop_project();
        }
        match run_command(&dir).spawn() {
            Ok(child) => {
                self.run_child = Some(child);
                self.message = format!("Rodando {} — Ctrl+F5 para parar.", dir.display());
            }
            Err(error) => {
                self.message = format!("Não foi possível abrir o console do cargo run: {error}");
            }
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
        self.message = format!("Parado (pid {pid}).");
    }

    fn generate_project(&mut self) {
        self.flush_inspector();
        self.flush_style_gesture();
        let override_handlers = self.handlers_buffer.clone();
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
                if let Some(handlers) = merged_handlers {
                    self.handlers_buffer = Some(handlers);
                    self.handlers_dirty = false;
                }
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
        let path = self.app_dir().join("src").join("handlers.rs");
        self.handlers_buffer = Some(match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => self.project_handlers_source(),
        });
    }

    /// Delphi-like: abre `handlers.rs` na função do evento, criando o vínculo
    /// explícito quando o componente ainda não tem handler para o evento.
    fn open_handler_for(&mut self, id: ComponentId, event: &str) {
        let Some(name) = aether_codegen::handler_for_event(&self.doc, id, event) else {
            self.message = "Este evento ainda não é disparado pelo runtime desktop.".into();
            return;
        };
        self.bind_event(id, event, &name);
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        if let Some(buffer) = self.handlers_buffer.take() {
            let needle = format!("fn {name}(");
            let merged = if buffer.contains(&needle) {
                buffer
            } else {
                aether_codegen::merge_handlers(&buffer, &self.doc)
            };
            self.handlers_buffer = Some(merged);
        }
        self.jump_fn = Some(name);
        self.code_window = true;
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
        let Some(buffer) = self.handlers_buffer.clone() else {
            return;
        };
        let dir = self.app_dir();
        if !dir.join("src").exists() {
            self.message = "Gere o projeto antes (Ctrl+G) para salvar handlers.rs.".into();
            return;
        }
        let merged = self.merge_handlers_buffer(&buffer);
        match std::fs::write(dir.join("src").join("handlers.rs"), &merged) {
            Ok(()) => {
                self.handlers_buffer = Some(merged);
                self.handlers_dirty = false;
                self.message = format!("handlers.rs salvo em {}", dir.display());
            }
            Err(error) => {
                self.message = format!("Não foi possível salvar handlers.rs: {error}");
            }
        }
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

    fn snapshot(&self, layer: StyleLayer) -> StyleSnapshot {
        match layer {
            StyleLayer::Theme => StyleSnapshot::Theme(self.doc.theme.clone()),
            StyleLayer::Styles => StyleSnapshot::Styles(self.doc.styles.clone()),
            StyleLayer::Mode => StyleSnapshot::Mode(self.doc.mode),
        }
    }

    /// Marca que este quadro mexeu no token `chave` da camada `layer`. Chave
    /// repetida mantém o instantâneo original; chave nova fecha o gesto anterior.
    fn style_touch(&mut self, layer: StyleLayer, chave: &str, descricao: &str) {
        if let Some(gesto) = &mut self.style_gesture
            && gesto.chave == chave
        {
            gesto.quadro = self.quadro;
            return;
        }
        self.flush_style_gesture();
        self.style_gesture = Some(StyleGesture {
            chave: chave.to_string(),
            descricao: descricao.to_string(),
            antes: self.snapshot(layer),
            quadro: self.quadro,
        });
    }

    /// Ação discreta (derivar tema, apagar grupo, +token): um passo de undo na hora.
    fn style_step(&mut self, layer: StyleLayer, antes: StyleSnapshot, descricao: &str) {
        self.flush_style_gesture();
        let depois = self.snapshot(layer);
        if antes == depois {
            return;
        }
        self.history.execute(
            Box::new(UpdateStyleDocCommand::new(antes, depois, descricao)),
            &mut self.doc,
        );
    }

    /// Fecha o gesto em andamento empilhando o undo (se algo mudou de verdade).
    fn flush_style_gesture(&mut self) {
        let Some(gesto) = self.style_gesture.take() else {
            return;
        };
        let depois = match gesto.antes {
            StyleSnapshot::Theme(_) => StyleSnapshot::Theme(self.doc.theme.clone()),
            StyleSnapshot::Styles(_) => StyleSnapshot::Styles(self.doc.styles.clone()),
            StyleSnapshot::Mode(_) => StyleSnapshot::Mode(self.doc.mode),
        };
        if gesto.antes == depois {
            return;
        }
        self.history.execute(
            Box::new(UpdateStyleDocCommand::new(
                gesto.antes,
                depois,
                gesto.descricao,
            )),
            &mut self.doc,
        );
    }

    /// Editor de Tema: os tokens de design do projeto (cores por modo, raios,
    /// tamanhos de fonte, sombras). Grava em `doc.theme`, que é salvo no
    /// `.aether` e escrito no `theme.rs` gerado — só o que o autor mudou.
    fn show_theme_window(&mut self, ctx: &egui::Context) {
        if !self.theme_window {
            return;
        }
        let mut open = true;
        egui::Window::new(format!("Tema — {}", self.doc.name))
            .id(egui::Id::new("theme_window"))
            .default_pos([300.0, 120.0])
            .default_size([470.0, 500.0])
            .open(&mut open)
            .show(ctx, |ui| {
                self.draw_theme_mode_row(ui);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (ThemeTab::Colors, "Cores"),
                        (ThemeTab::Radii, "Raios"),
                        (ThemeTab::Fonts, "Fontes"),
                        (ThemeTab::Shadows, "Sombras"),
                    ] {
                        if ui.selectable_label(self.theme_tab == tab, label).clicked() {
                            self.theme_tab = tab;
                            self.theme_reset_confirm = false;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("theme_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.theme_tab {
                        ThemeTab::Colors => self.draw_color_tokens(ui),
                        ThemeTab::Radii => self.draw_radius_tokens(ui),
                        ThemeTab::Fonts => self.draw_font_tokens(ui),
                        ThemeTab::Shadows => self.draw_shadow_tokens(ui),
                    });
                ui.add_space(6.0);
                ui.separator();
                self.draw_theme_actions(ui);
            });
        self.theme_window = open;
        if !open {
            self.theme_reset_confirm = false;
            self.flush_style_gesture();
        }
    }

    fn draw_theme_mode_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Modo").size(12.0).color(MUTED));
            if ui
                .selectable_label(self.doc.mode == ThemeMode::Light, "Claro")
                .on_hover_text("Como o app abre e como a prancheta desenha")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Mode);
                self.doc.mode = ThemeMode::Light;
                self.style_step(StyleLayer::Mode, antes, "Modo do tema");
            }
            if ui
                .selectable_label(self.doc.mode == ThemeMode::Dark, "Escuro")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Mode);
                self.doc.mode = ThemeMode::Dark;
                self.style_step(StyleLayer::Mode, antes, "Modo do tema");
            }
        });
    }

    fn draw_color_tokens(&mut self, ui: &mut egui::Ui) {
        let mut names: Vec<String> = Theme::semantic_colors()
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        names.extend(self.doc.theme.custom_color_names());
        for name in names {
            let overridden = self.doc.theme.colors.contains_key(&name)
                || self.doc.theme.dark_colors.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                for mode in [ThemeMode::Light, ThemeMode::Dark] {
                    let current = self
                        .doc
                        .theme
                        .color(&name, mode)
                        .unwrap_or(Color::rgb(0.0, 0.0, 0.0));
                    let mut bytes = current.to_rgba_bytes();
                    if ui
                        .color_edit_button_srgba_unmultiplied(&mut bytes)
                        .on_hover_text(if mode == ThemeMode::Light {
                            "Cor no modo claro"
                        } else {
                            "Cor no modo escuro"
                        })
                        .changed()
                    {
                        let color = Color::from_rgba_bytes(bytes);
                        self.style_touch(
                            StyleLayer::Theme,
                            &format!(
                                "color:{name}:{}",
                                if mode == ThemeMode::Light { "l" } else { "d" }
                            ),
                            "Cor do tema",
                        );
                        if mode == ThemeMode::Light {
                            self.doc.theme.set_color(&name, color);
                        } else {
                            self.doc.theme.set_dark_color(&name, color);
                        }
                    }
                    ui.label(
                        RichText::new(current.to_hex())
                            .monospace()
                            .size(11.0)
                            .color(if overridden { TEXT } else { MUTED }),
                    );
                }
                if overridden
                    && ui
                        .button("↺")
                        .on_hover_text("Voltar para o valor da escala padrão")
                        .clicked()
                {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.colors.remove(&name);
                    self.doc.theme.dark_colors.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de cor restaurado");
                }
            });
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Mexer num token cria a sobreposição no documento; o resto vem da escala padrão.",
            )
            .size(11.0)
            .color(MUTED),
        );
    }

    fn draw_radius_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.radius_names();
        for name in names {
            let overridden = self.doc.theme.radii.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                let mut value = self.doc.theme.radius(&name).unwrap_or(0.0);
                ui.add(egui::Slider::new(&mut value, 0.0..=48.0).suffix(" px"));
                if value != self.doc.theme.radius(&name).unwrap_or(0.0) {
                    self.style_touch(StyleLayer::Theme, &format!("radius:{name}"), "Raio do tema");
                    self.doc.theme.set_radius(&name, value);
                }
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, value.min(12.0), design::SELECTED);
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.radii.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de raio restaurado");
                }
            });
        }
    }

    fn draw_font_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.font_size_names();
        for name in names {
            let overridden = self.doc.theme.font_sizes.contains_key(&name);
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                let resolved = self.doc.theme.font_size(&name).unwrap_or(16.0);
                let mut value = resolved;
                ui.add(egui::Slider::new(&mut value, 6.0..=64.0).suffix(" px"));
                if value != resolved {
                    self.style_touch(StyleLayer::Theme, &format!("font:{name}"), "Fonte do tema");
                    self.doc.theme.set_font_size(&name, value);
                }
                ui.label(
                    RichText::new("Aa")
                        .size(resolved.clamp(8.0, 28.0))
                        .color(TEXT),
                );
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.font_sizes.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de fonte restaurado");
                }
            });
        }
    }

    fn draw_shadow_tokens(&mut self, ui: &mut egui::Ui) {
        let names = self.doc.theme.shadow_names();
        for name in names {
            let overridden = self.doc.theme.shadows.contains_key(&name);
            let resolved = self.doc.theme.shadow(&name).unwrap_or(Shadow::NONE);
            let mut shadow = resolved;
            ui.horizontal(|ui| {
                token_name(ui, &name, overridden);
                ui.add(
                    egui::Slider::new(&mut shadow.offset_y, 0.0..=40.0)
                        .text("y")
                        .suffix(" px"),
                );
                ui.add(
                    egui::Slider::new(&mut shadow.blur, 0.0..=80.0)
                        .text("blur")
                        .suffix(" px"),
                );
                let mut alpha = (shadow.color.a * 100.0).round();
                ui.add(
                    egui::Slider::new(&mut alpha, 0.0..=100.0)
                        .text("α")
                        .suffix("%"),
                );
                shadow.color.a = alpha / 100.0;
                if shadow != resolved {
                    self.style_touch(
                        StyleLayer::Theme,
                        &format!("shadow:{name}"),
                        "Sombra do tema",
                    );
                    self.doc.theme.set_shadow(&name, shadow);
                }
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(34.0, 24.0), egui::Sense::hover());
                let card = rect.shrink(6.0);
                if shadow.color.a > 0.001 {
                    ui.painter().add(
                        egui::epaint::Shadow {
                            offset: [shadow.offset_x as i8, shadow.offset_y as i8],
                            blur: shadow.blur as u8,
                            spread: 0,
                            color: egui_color(shadow.color),
                        }
                        .as_shape(card, 4.0),
                    );
                }
                ui.painter().rect_filled(card, 4.0, egui::Color32::WHITE);
                if overridden && reset_button(ui).clicked() {
                    let antes = self.snapshot(StyleLayer::Theme);
                    self.doc.theme.shadows.remove(&name);
                    self.style_step(StyleLayer::Theme, antes, "Token de sombra restaurado");
                }
            });
        }
    }

    fn draw_theme_actions(&mut self, ui: &mut egui::Ui) {
        let tab = self.theme_tab;
        ui.horizontal(|ui| {
            if ui
                .button("Derivar modo escuro")
                .on_hover_text("Cria os tokens escuros a partir das cores claras do projeto")
                .clicked()
            {
                let antes = self.snapshot(StyleLayer::Theme);
                self.doc.theme.derive_dark_colors();
                self.style_step(StyleLayer::Theme, antes, "Modo escuro derivado");
                self.theme_reset_confirm = false;
                self.message = "Tokens escuros derivados das cores claras — Ctrl+Z desfaz.".into();
            }
            if tab == ThemeTab::Colors
                && ui
                    .button("+ token")
                    .on_hover_text("Cria um token de cor próprio, tipo `marrom` → `bg-marrom`")
                    .clicked()
            {
                let name = next_token_name(&self.doc.theme);
                let antes = self.snapshot(StyleLayer::Theme);
                self.doc.theme.set_color(&name, Color::rgb(0.55, 0.6, 0.7));
                self.style_step(StyleLayer::Theme, antes, "Token de cor criado");
                self.theme_reset_confirm = false;
            }
            let label = if self.theme_reset_confirm {
                "Confirmar apagar"
            } else {
                match tab {
                    ThemeTab::Colors => "Apagar cores",
                    ThemeTab::Radii => "Apagar raios",
                    ThemeTab::Fonts => "Apagar fontes",
                    ThemeTab::Shadows => "Apagar sombras",
                }
            };
            if ui
                .button(label)
                .on_hover_text("Remove as sobreposições deste grupo; a escala padrão volta a valer")
                .clicked()
            {
                if self.theme_reset_confirm {
                    let antes = self.snapshot(StyleLayer::Theme);
                    match tab {
                        ThemeTab::Colors => {
                            self.doc.theme.colors.clear();
                            self.doc.theme.dark_colors.clear();
                        }
                        ThemeTab::Radii => self.doc.theme.radii.clear(),
                        ThemeTab::Fonts => self.doc.theme.font_sizes.clear(),
                        ThemeTab::Shadows => self.doc.theme.shadows.clear(),
                    }
                    self.style_step(StyleLayer::Theme, antes, "Sobreposições apagadas");
                    self.theme_reset_confirm = false;
                    self.message =
                        "Sobreposições removidas — a escala padrão vale de novo — Ctrl+Z desfaz."
                            .into();
                } else {
                    self.theme_reset_confirm = true;
                }
            }
        });
    }
    /// Biblioteca de estilos: as classes nomeadas do projeto — o camada de
    /// "componente" do Tailwind. Cada linha é `nome → utilitários`, com amostra
    /// do que a classe faz num botão e um botão para aplicar à seleção.
    fn show_styles_window(&mut self, ctx: &egui::Context) {
        if !self.styles_window {
            return;
        }
        let mut open = true;
        egui::Window::new(format!("Estilos — {}", self.doc.name))
            .id(egui::Id::new("styles_window"))
            .default_pos([360.0, 150.0])
            .default_size([540.0, 520.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Dê um nome a um conjunto de utilitários e use na aba Estilo do inspetor.",
                    )
                    .size(11.0)
                    .color(MUTED),
                );
                ui.add_space(6.0);
                let selected = self.selection.count();
                let rows = self.style_rows();
                for row in rows {
                    self.draw_style_row(ui, row, selected);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("+ classe")
                        .on_hover_text("Cria uma classe com os utilitários de botão padrão")
                        .clicked()
                    {
                        let name = next_class_name(&self.doc.styles);
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&name, &["btn", "bg-primary"]);
                        self.style_step(StyleLayer::Styles, antes, "Classe criada");
                    }
                    let presets: Vec<String> = aether_core::class_names(&StyleSheet::default());
                    let mut chosen: Option<String> = None;
                    ui.menu_button("Da galeria", |ui| {
                        for preset in presets {
                            if ui.button(&preset).clicked() {
                                chosen = Some(preset);
                                ui.close_menu();
                            }
                        }
                    });
                    if let Some(preset) = chosen {
                        let utilities = aether_core::builtin_presets()
                            .get(&preset)
                            .cloned()
                            .unwrap_or_default();
                        let refs: Vec<&str> = utilities.iter().map(String::as_str).collect();
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&preset, &refs);
                        self.style_step(StyleLayer::Styles, antes, "Preset copiado");
                        self.message =
                            format!("Preset `{preset}` copiado para a biblioteca — Ctrl+Z desfaz.");
                    }
                });
                ui.label(
                    RichText::new("As classes embutidas (btn, btn-primary, card, title, input…) já valem sem copiar; definir no documento permite editar.")
                        .size(11.0)
                        .color(MUTED),
                );
            });
        self.styles_window = open;
        if !open {
            self.flush_style_gesture();
        }
    }

    /// Fotografia das classes do documento com a amostra resolvida — resolver
    /// antes deixa `self.doc` livre para a edição.
    fn style_rows(&self) -> Vec<StyleRow> {
        let resolver = StyleResolver::new(&self.doc.theme, &self.doc.styles, self.doc.mode);
        let base = resolver.default_style(&ComponentType::Button);
        self.doc
            .styles
            .classes
            .keys()
            .cloned()
            .map(|name| {
                let utilities = self.doc.styles.get(&name).cloned().unwrap_or_default();
                let preview = resolver.resolve_classes(&base, &utilities);
                StyleRow {
                    name,
                    utilities,
                    preview: preview.state.base,
                }
            })
            .collect()
    }

    fn draw_style_row(&mut self, ui: &mut egui::Ui, row: StyleRow, selected: usize) {
        let StyleRow {
            name,
            utilities,
            preview,
        } = row;
        ui.push_id(&name, |ui| {
            egui::Frame::new()
                .fill(SURFACE)
                .inner_margin(6.0)
                .corner_radius(6.0)
                .stroke(egui::Stroke::new(1.0, BORDER))
                .show(ui, |ui| {
                    let mut edited = name.clone();
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut edited)
                                .desired_width(120.0)
                                .font(egui::TextStyle::Monospace),
                        );
                        if field.lost_focus() && field.changed() && class_name_ok(&edited) {
                            let antes = self.snapshot(StyleLayer::Styles);
                            self.doc.styles.rename(&name, &edited);
                            self.style_step(StyleLayer::Styles, antes, "Classe renomeada");
                        }
                        let (rect, _) = ui.allocate_exact_size(
                            egui::Vec2::new(46.0, 22.0),
                            egui::Sense::hover(),
                        );
                        design::paint_style_rect(ui.painter(), rect.shrink(2.0), &preview);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button("×")
                                    .on_hover_text("Apagar esta classe do documento")
                                    .clicked()
                                {
                                    let antes = self.snapshot(StyleLayer::Styles);
                                    self.doc.styles.classes.remove(&name);
                                    self.style_step(StyleLayer::Styles, antes, "Classe apagada");
                                }
                                if ui
                                    .button("usar")
                                    .on_hover_text(format!(
                                        "Acrescenta `{name}` às classes de {selected} componente(s) selecionado(s)"
                                    ))
                                    .clicked()
                                {
                                    self.apply_class_to_selection(&name);
                                }
                            },
                        );
                    });
                    let mut text = aether_core::format_class_list(&utilities);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(ui.available_width())
                            .font(egui::TextStyle::Monospace)
                            .hint_text("bg-primary text-white px-4 hover:bg-blue-700"),
                    );
                    if field.lost_focus() && field.changed() {
                        let parsed = aether_core::parse_class_list(&text);
                        let refs: Vec<&str> = parsed.iter().map(String::as_str).collect();
                        let antes = self.snapshot(StyleLayer::Styles);
                        self.doc.styles.define(&edited, &refs);
                        self.style_step(StyleLayer::Styles, antes, "Utilitários da classe");
                    }
                });
            ui.add_space(4.0);
        });
    }

    /// Acrescenta uma classe a todos os selecionados num único passo de undo —
    /// o "aplicar estilo" do Delphi.
    fn apply_class_to_selection(&mut self, class: &str) {
        self.flush_inspector();
        let root = self.doc.root.id;
        let ids: Vec<ComponentId> = self
            .selection
            .ids()
            .iter()
            .copied()
            .filter(|id| *id != root)
            .collect();
        if ids.is_empty() {
            self.message = "Selecione componentes para receber o estilo.".into();
            return;
        }
        let mut updates: Vec<ComponentNode> = Vec::new();
        for id in ids {
            let Some(node) = self.doc.root.find(id) else {
                continue;
            };
            if node.classes.iter().any(|existing| existing == class) {
                continue;
            }
            let mut updated = node.clone();
            updated.classes.push(class.to_string());
            updates.push(updated);
        }
        if updates.is_empty() {
            self.message = format!("A seleção já usa `{class}`.");
            return;
        }
        let count = updates.len();
        self.history
            .execute(Box::new(BatchCommand::new(updates)), &mut self.doc);
        self.message = format!("`{class}` aplicada a {count} componente(s) — Ctrl+Z desfaz.");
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
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    cmd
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
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dir.pop();
    dir.push("aether-runtime");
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
    let files = aether_codegen::generate(doc, &config)?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let mut handlers_merged = false;
    let mut handlers_out: Option<String> = None;
    for file in &files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let content = if file.path == "src/handlers.rs" {
            let base = match handlers_override {
                Some(text) => Some(text.to_string()),
                None if path.exists() => {
                    Some(std::fs::read_to_string(&path).map_err(|error| error.to_string())?)
                }
                None => None,
            };
            match base {
                Some(existing) => {
                    let merged = aether_codegen::merge_handlers(&existing, doc);
                    handlers_merged = merged != existing;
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
    let files = aether_codegen::generate_project(project, screens, &config)?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let mut handlers_merged = false;
    let mut handlers_out: Option<String> = None;
    for file in &files {
        let path = dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let content = if file.path == "src/handlers.rs" {
            let base = match handlers_override {
                Some(text) => Some(text.to_string()),
                None if path.exists() => {
                    Some(std::fs::read_to_string(&path).map_err(|error| error.to_string())?)
                }
                None => None,
            };
            match base {
                Some(existing) => {
                    let merged = aether_codegen::merge_handlers_project(&existing, screens);
                    handlers_merged = merged != existing;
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
    let texto = match std::fs::read_to_string(path) {
        Ok(texto) => texto,
        Err(error) => {
            eprintln!("Não foi possível abrir {path}: {error}");
            return Cli::Exit(1);
        }
    };
    let project = match AppProject::from_ron(&texto) {
        Ok(project) => project,
        Err(error) => {
            eprintln!("Projeto inválido: {error}");
            return Cli::Exit(1);
        }
    };
    let pasta = Path::new(path)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut docs = Vec::new();
    for tela in &project.screens {
        let caminho = pasta.join(&tela.file);
        let mut doc = match load_document(&caminho) {
            Ok(doc) => doc,
            Err(error) => {
                eprintln!("{}: {error}", caminho.display());
                return Cli::Exit(1);
            }
        };
        doc.name = tela.name.clone();
        docs.push((tela.name.clone(), doc));
    }
    let screens: Vec<aether_codegen::ProjectScreen<'_>> = docs
        .iter()
        .map(|(nome, doc)| (nome.as_str(), doc))
        .collect();
    match write_project_app(&project, &screens, &app_dir_of(&project.name, pasta), None) {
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

impl eframe::App for AetherIde {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.quadro += 1;
        self.poll_run();
        let text_editing = ctx.wants_keyboard_input();
        let panel_frame = egui::Frame::new()
            .fill(SURFACE)
            .inner_margin(egui::Margin::symmetric(12, 8));
        egui::TopBottomPanel::top("menu_bar")
            .exact_height(48.0)
            .frame(panel_frame)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (mark, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
                    ui.painter().rect_filled(mark, 7.0, ACCENT);
                    ui.painter().text(
                        mark.center(),
                        egui::Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::proportional(20.0),
                        SURFACE,
                    );
                    ui.label(egui::RichText::new("Aether").size(20.0).strong());
                    ui.add_space(16.0);
                    egui::menu::bar(ui, |ui| {
                        ui.menu_button("Arquivo", |ui| {
                            if ui.button("Novo projeto").clicked() {
                                self.request_new();
                                ui.close_menu();
                            }
                            if ui.button("Abrir projeto…").clicked() {
                                self.request_file(FileAction::Open);
                                ui.close_menu();
                            }
                            if ui
                                .button("Salvar tudo     Ctrl+S")
                                .on_hover_text("Grava cada tela no arquivo do projeto.")
                                .clicked()
                            {
                                self.save_shortcut();
                                ui.close_menu();
                            }
                            if ui.button("Salvar projeto como…").clicked() {
                                self.request_file(FileAction::Save);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button("Gerar projeto Rust…     Ctrl+G")
                                .on_hover_text(
                                    "Escreve Cargo.toml, src/main.rs, src/ui.rs e src/theme.rs; src/handlers.rs é seu",
                                )
                                .clicked()
                            {
                                self.generate_project();
                                ui.close_menu();
                            }
                            if ui
                                .button("Ver código da tela     F12")
                                .on_hover_text(
                                    "Abre handlers.rs (editável), ui.rs e theme.rs (gerados) da tela atual",
                                )
                                .clicked()
                            {
                                self.toggle_code();
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Editar", |ui| {
                            if ui
                                .add_enabled(
                                    self.history.can_undo(),
                                    egui::Button::new("Desfazer     Ctrl+Z"),
                                )
                                .clicked()
                            {
                                self.flush_inspector();
                                self.undo_step();
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    self.history.can_redo(),
                                    egui::Button::new("Refazer     Ctrl+Shift+Z"),
                                )
                                .clicked()
                            {
                                self.redo_step();
                                ui.close_menu();
                            }
                            ui.separator();
                            let tem_selecao = self.selection.count() > 0;
                            let tem_copias = !self.clipboard.is_empty();
                            if ui
                                .add_enabled(tem_selecao, egui::Button::new("Copiar     Ctrl+C"))
                                .on_hover_text("Área de transferência do IDE — cola no mesmo documento.")
                                .clicked()
                            {
                                self.copy_selection();
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(tem_copias, egui::Button::new("Colar      Ctrl+V"))
                                .clicked()
                            {
                                self.paste_clipboard();
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(tem_selecao, egui::Button::new("Duplicar   Ctrl+D"))
                                .on_hover_text("Cópia deslocada 16 px, com nomes novos — um Ctrl+Z desfaz.")
                                .clicked()
                            {
                                self.duplicate_selection();
                                ui.close_menu();
                            }
                            ui.separator();
                            let multi = self.selection.count() >= 2;
                            ui.add_enabled_ui(multi, |ui| {
                                for op in [
                                    AlignOp::Left,
                                    AlignOp::Right,
                                    AlignOp::Top,
                                    AlignOp::Bottom,
                                    AlignOp::CenterH,
                                    AlignOp::CenterV,
                                    AlignOp::DistributeH,
                                    AlignOp::DistributeV,
                                ] {
                                    if ui
                                        .button(format!("Alinhar · {}", op.label()))
                                        .on_hover_text(
                                            "Requer 2+ componentes selecionados (Ctrl+clique)",
                                        )
                                        .clicked()
                                    {
                                        self.align_selection(op);
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            ui.add_enabled_ui(tem_selecao, |ui| {
                                if ui
                                    .button("Trazer p/ frente   Ctrl+Shift+F")
                                    .on_hover_text(
                                        "Ordem de pintura do canvas: o último filho do pai desenha por cima.",
                                    )
                                    .clicked()
                                {
                                    self.order_selection(true);
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Enviar para trás    Ctrl+Shift+B")
                                    .on_hover_text("Empurra a seleção para o fundo da pilha do pai.")
                                    .clicked()
                                {
                                    self.order_selection(false);
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Selecionar tudo      Ctrl+A")
                                    .on_hover_text("Pega os componentes do topo da tela.")
                                    .clicked()
                                {
                                    self.select_all();
                                    ui.close_menu();
                                }
                            });
                            ui.label(
                                RichText::new("Setas movem · Shift+setas esticam · Ctrl+seta = 1 px")
                                    .size(10.5)
                                    .color(MUTED),
                            );
                        });
                        ui.menu_button("Projeto", |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} telas · inicial {}",
                                    self.project.name,
                                    self.project.screens.len(),
                                    self.project.start
                                ))
                                .size(10.5)
                                .color(MUTED),
                            );
                            ui.separator();
                            if ui
                                .button("Nova tela")
                                .on_hover_text(
                                    "Um form novo no projeto, como File → New Form do Delphi",
                                )
                                .clicked()
                            {
                                self.add_screen("Tela");
                                ui.close_menu();
                            }
                            let ativa = self.screen_active.clone();
                            if ui.button("Duplicar tela").clicked() {
                                self.duplicate_screen(&ativa);
                                ui.close_menu();
                            }
                            if ui.button("Renomear tela…").clicked() {
                                self.renaming = Some((ativa.clone(), ativa.clone()));
                                ui.close_menu();
                            }
                            ui.add_enabled_ui(self.project.screens.len() > 1, |ui| {
                                if ui.button("Remover tela…").clicked() {
                                    self.confirm_delete_screen = Some(ativa.clone());
                                    ui.close_menu();
                                }
                            });
                            if ui
                                .button("Subir tela")
                                .on_hover_text("Muda a ordem das abas e do manifesto.")
                                .clicked()
                            {
                                self.project.move_screen(&ativa, -1);
                                ui.close_menu();
                            }
                            if ui.button("Descer tela").clicked() {
                                self.project.move_screen(&ativa, 1);
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("Tela inicial do app")
                                    .size(10.5)
                                    .color(MUTED),
                            );
                            let telas: Vec<String> =
                                self.project.screens.iter().map(|t| t.name.clone()).collect();
                            for nome in telas {
                                let sel = self.project.is_start(&nome);
                                if ui.selectable_label(sel, nome.clone()).clicked() {
                                    self.set_start_screen(&nome);
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui
                                .button(format!(
                                    "Fontes de dados{}…",
                                    if self.project.sources.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", self.project.sources.len())
                                    }
                                ))
                                .on_hover_text(
                                    "Banco do app: colunas, registros e importação de CSV. Ligue o campo no inspetor, aba Propriedades.",
                                )
                                .clicked()
                            {
                                self.data_window = true;
                                self.data_refresh = 0;
                                ui.close_menu();
                            }
                            if ui
                                .button("Navegação do app…")
                                .on_hover_text(
                                    "Mapa de telas: para onde cada ação vai e o que está sem destino",
                                )
                                .clicked()
                            {
                                self.nav_window = true;
                                self.nav_refresh = 0;
                                ui.close_menu();
                            }
                            if ui
                                .button(format!(
                                    "Validação do app{}…",
                                    if self.relatorio.achados.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", self.relatorio.achados.len())
                                    }
                                ))
                                .on_hover_text(
                                    "Roda o desenho na sonda e mostra o que cada ação faz \
                                     — o mesmo texto que o rodar.bat validar cobra (F6).",
                                )
                                .clicked()
                            {
                                self.validar_app();
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button("Salvar tudo     Ctrl+S")
                                .on_hover_text("Grava cada tela no seu arquivo do projeto.")
                                .clicked()
                            {
                                self.save_shortcut();
                                ui.close_menu();
                            }
                            if ui.button("Salvar projeto…").clicked() {
                                self.request_file(FileAction::Save);
                                ui.close_menu();
                            }
                            if ui.button("Abrir projeto…").clicked() {
                                self.request_file(FileAction::Open);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Ferramentas", |ui| {
                            if ui
                                .button("Tema…")
                                .on_hover_text(
                                    "Tokens de cor, raio, fonte e sombra da aplicação inteira",
                                )
                                .clicked()
                            {
                                self.theme_window = true;
                                ui.close_menu();
                            }
                            if ui
                                .button("Biblioteca de estilos…")
                                .on_hover_text("Classes nomeadas: um nome, vários utilitários")
                                .clicked()
                            {
                                self.styles_window = true;
                                ui.close_menu();
                            }
                            let presets = aether_core::class_names(&self.doc.styles);
                            let some = self.selection.count() > 0;
                            ui.add_enabled_ui(some && !presets.is_empty(), |ui| {
                                ui.menu_button("Aplicar estilo à seleção", |ui| {
                                    for preset in presets {
                                        if ui
                                            .button(format!("· {preset}"))
                                            .on_hover_text(
                                                "Acrescenta a classe aos selecionados, num undo só",
                                            )
                                            .clicked()
                                        {
                                            self.apply_class_to_selection(&preset);
                                            ui.close_menu();
                                        }
                                    }
                                });
                            });
                            if ui
                                .button("Opções…")
                                .on_hover_text(
                                    "Grid, snap e ordem de tabulação — salvos entre sessões",
                                )
                                .clicked()
                            {
                                self.options_window = true;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .checkbox(
                                    &mut self.options.show_tab_order,
                                    "Mostrar ordem de tabulação",
                                )
                                .on_hover_text(
                                    "Numera os componentes que recebem foco, na ordem do Tab no runtime",
                                )
                                .changed()
                            {
                                let _ = save_options(&self.options);
                            }
                        });
                        ui.menu_button("Executar", |ui| {
                            if ui
                                .button("Rodar      F5")
                                .on_hover_text(
                                    "Gera o projeto e abre o app no runtime nativo, com console de build.",
                                )
                                .clicked()
                            {
                                self.run_project();
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    self.run_child.is_some(),
                                    egui::Button::new("Parar      Ctrl+F5"),
                                )
                                .clicked()
                            {
                                self.stop_project();
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Gerar projeto  Ctrl+G").clicked() {
                                self.generate_project();
                                ui.close_menu();
                            }
                            if ui
                                .button("Validar o app   F6")
                                .on_hover_text(
                                    "Roda o desenho na sonda: clica cada ação e confere a tela, \
                                     o registro da fonte e a letra — sem abrir janela.",
                                )
                                .clicked()
                            {
                                self.validar_app();
                                ui.close_menu();
                            }
                            ui.label(
                                RichText::new(if self.run_child.is_some() {
                                    "App em execução — o console mostra o build."
                                } else {
                                    "Nada rodando."
                                })
                                .size(10.5)
                                .color(MUTED),
                            );
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(
                                Path::new(&self.file_path)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                            )
                            .color(MUTED)
                            .size(12.0),
                        )
                        .on_hover_text(&self.file_path);
                    });
                });
            });
        egui::TopBottomPanel::top("toolbar")
            .exact_height(46.0)
            .frame(panel_frame.stroke(egui::Stroke::new(1.0, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if design::action(ui, Icon::New, "Novo", true, false).clicked() {
                        self.request_new();
                    }
                    if design::action(ui, Icon::Open, "Abrir", true, false).clicked() {
                        self.request_file(FileAction::Open);
                    }
                    if design::action(ui, Icon::Save, "Salvar", true, true)
                        .on_hover_text("Salva todas as telas do projeto · Ctrl+S")
                        .clicked()
                    {
                        self.save_shortcut();
                    }
                    if design::action(ui, Icon::Code, "Ver código", true, false)
                        .on_hover_text(
                            "Código da tela · handlers.rs editável · Ctrl+G gera o projeto",
                        )
                        .clicked()
                    {
                        self.toggle_code();
                    }
                    ui.separator();
                    if design::action(ui, Icon::Undo, "Desfazer", self.history.can_undo(), false)
                        .on_hover_text("Ctrl+Z")
                        .clicked()
                    {
                        self.flush_inspector();
                        self.undo_step();
                    }
                    if design::action(ui, Icon::Redo, "Refazer", self.history.can_redo(), false)
                        .on_hover_text("Ctrl+Y / Ctrl+Shift+Z")
                        .clicked()
                    {
                        self.redo_step();
                    }
                    ui.separator();
                    let multi = self.selection.count() >= 2;
                    ui.add_enabled_ui(multi, |ui| {
                        ui.horizontal(|ui| {
                            for (op, short) in [
                                (AlignOp::Left, "Esq"),
                                (AlignOp::Right, "Dir"),
                                (AlignOp::Top, "Topo"),
                                (AlignOp::Bottom, "Base"),
                                (AlignOp::CenterH, "Meio-H"),
                                (AlignOp::CenterV, "Meio-V"),
                                (AlignOp::DistributeH, "Espaço-H"),
                                (AlignOp::DistributeV, "Espaço-V"),
                            ] {
                                if ui
                                    .add(egui::Button::new(short).small())
                                    .on_hover_text(format!(
                                        "{} · selecione 2+ componentes com Ctrl+clique",
                                        op.label()
                                    ))
                                    .clicked()
                                {
                                    self.align_selection(op);
                                }
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}%", (self.canvas.zoom * 100.0).round()))
                                .monospace(),
                        );
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 96.0;
                            ui.add(
                                egui::Slider::new(&mut self.canvas.zoom, 0.4..=1.4)
                                    .show_value(false),
                            )
                            .on_hover_text("Zoom da prancheta");
                        });
                        ui.label(egui::RichText::new("Zoom").color(MUTED));
                    });
                });
            });
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let message_width = (ui.available_width() - 210.0).max(0.0);
                    ui.add_sized(
                        [message_width, 20.0],
                        egui::Label::new(
                            egui::RichText::new(&self.message).size(11.0).color(MUTED),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.message);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if self.is_dirty() {
                                "Não salvo"
                            } else {
                                "Salvo"
                            })
                            .size(11.0)
                            .color(MUTED),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(if self.options.snap {
                                format!("Snap {} px", self.options.snap_px)
                            } else {
                                "Snap off".into()
                            })
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                });
            });
        egui::SidePanel::left("toolbox")
            .default_width(224.0)
            .min_width(204.0)
            .max_width(300.0)
            .frame(egui::Frame::new().fill(SURFACE))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("structure_panel")
                    .default_height((ui.available_height() - 400.0).clamp(160.0, 280.0))
                    .min_height(160.0)
                    .resizable(true)
                    .frame(
                        egui::Frame::new()
                            .fill(SURFACE)
                            .inner_margin(12)
                            .stroke(egui::Stroke::new(1.0, BORDER)),
                    )
                    .show_inside(ui, |ui| {
                        ui.label(egui::RichText::new("Estrutura").size(14.0).strong());
                        ui.label(
                            egui::RichText::new("Ctrl+clique seleciona vários")
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .id_salt("tree_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                draw_tree(ui, &self.doc.root, &mut self.selection);
                                if self.doc.root.children.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Os componentes da tela aparecem aqui.",
                                        )
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                }
                            });
                    });
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(SURFACE).inner_margin(12))
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("palette_scroll")
                            .show(ui, Palette::draw);
                    });
            });
        egui::SidePanel::right("inspector")
            .default_width(300.0)
            .min_width(280.0)
            .max_width(380.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(12)
                    .stroke(egui::Stroke::new(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Propriedades").size(14.0).strong());
                ui.add_space(12.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let is_root = self.selection.primary() == Some(self.doc.root.id);
                    if is_root {
                        ui.label(egui::RichText::new("TELA").size(12.0).strong().color(MUTED));
                        ui.add_space(4.0);
                        let mut name = self.doc.name.clone();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut name)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Nome da tela"),
                            )
                            .changed()
                        {
                            let anterior = self.doc.name.clone();
                            self.doc.name = name.clone();
                            self.sync_screen_name(&anterior);
                        }
                        ui.columns(2, |columns| {
                            let sizes = [
                                ("Largura", &mut self.doc.metadata.target_width),
                                ("Altura", &mut self.doc.metadata.target_height),
                            ];
                            for (ui, (label, value)) in columns.iter_mut().zip(sizes) {
                                let label_response =
                                    ui.label(egui::RichText::new(label).size(12.0).color(MUTED));
                                let response = ui
                                    .add_sized(
                                        [ui.available_width(), 26.0],
                                        egui::DragValue::new(value)
                                            .range(100.0..=4096.0)
                                            .suffix(" px"),
                                    )
                                    .labelled_by(label_response.id);
                                if response.changed() {
                                    self.message =
                                        "Tamanho da tela alterado — gere o projeto com Ctrl+G."
                                            .into();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }
                    let node = self
                        .selection
                        .primary()
                        .and_then(|id| self.doc.root.find(id));
                    let updates = {
                        self.inspector.screens = self.other_screens();
                        if self.fontes_dirty {
                            self.inspector.fontes = self.project.sources.clone();
                            self.fontes_dirty = false;
                        }
                        let hints = aether_inspector::StyleHints::new(&self.doc);
                        self.inspector.draw(ui, node, is_root, &hints)
                    };
                    for update in updates {
                        self.history
                            .execute(Box::new(UpdateComponentCommand::new(update)), &mut self.doc);
                    }
                    if let Some((id, event)) = self.inspector.take_pending_handler() {
                        self.open_handler_for(id, &event);
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("document_tab")
                    .exact_height(40.0)
                    .frame(
                        egui::Frame::new()
                            .fill(SURFACE)
                            .inner_margin(egui::Margin::symmetric(16, 8)),
                    )
                    .show_inside(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            let (icon, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                            design::paint_icon(ui.painter(), icon, Icon::Container, ACCENT);
                            let acao = self.draw_screen_tabs(ui);
                            if let Some(acao) = acao {
                                self.apply_screen_action(acao);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} × {}",
                                            self.doc.metadata.target_width as u32,
                                            self.doc.metadata.target_height as u32
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                },
                            );
                        });
                    });
                egui::ScrollArea::both().show(ui, |ui| {
                    let options = self.canvas_options();
                    self.canvas.draw(
                        ui,
                        &mut self.doc,
                        &mut self.selection,
                        &mut self.history,
                        &options,
                    );
                    if let Some(id) = self.canvas.pending_open_code.take() {
                        self.open_default_handler(id);
                    }
                });
            });

        if self.file_dialog.is_none() && !self.confirm_new {
            if !text_editing {
                if ctx.input(|i| {
                    i.modifiers.ctrl
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z)))
                }) {
                    self.redo_step();
                } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
                    self.undo_step();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::C)) {
                    self.copy_selection();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::V)) {
                    self.paste_clipboard();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                    self.duplicate_selection();
                }
                let seta = ctx.input(|i| {
                    let eixo = |frente: egui::Key, tras: egui::Key| -> f32 {
                        (i.key_pressed(frente) as i8 - i.key_pressed(tras) as i8) as f32
                    };
                    (
                        eixo(egui::Key::ArrowRight, egui::Key::ArrowLeft),
                        eixo(egui::Key::ArrowDown, egui::Key::ArrowUp),
                        i.modifiers.shift,
                        i.modifiers.ctrl,
                    )
                });
                if seta.0 != 0.0 || seta.1 != 0.0 {
                    let passo = if seta.3 {
                        1.0
                    } else {
                        self.options.snap_px.max(1.0)
                    };
                    let op = if seta.2 {
                        NudgeOp::Resize {
                            dw: seta.0,
                            dh: seta.1,
                        }
                    } else {
                        NudgeOp::Move {
                            dx: seta.0,
                            dy: seta.1,
                        }
                    };
                    self.nudge_selection(op, passo);
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::A)) {
                    self.select_all();
                }
                if ctx
                    .input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::F))
                {
                    self.order_selection(true);
                }
                if ctx
                    .input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::B))
                {
                    self.order_selection(false);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                    let ids: Vec<ComponentId> = self
                        .selection
                        .ids()
                        .iter()
                        .copied()
                        .filter(|id| *id != self.doc.root.id)
                        .collect();
                    if !ids.is_empty() {
                        for id in ids {
                            self.history
                                .execute(Box::new(RemoveComponentCommand::new(id)), &mut self.doc);
                        }
                        self.selection.deselect();
                        self.message = "Componentes removidos — Ctrl+Z desfaz.".into();
                    }
                }
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
                self.save_shortcut();
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::G)) {
                self.generate_project();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
                self.toggle_code();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
                self.validar_app();
            }
            let f5 = ctx.input(|i| i.key_pressed(egui::Key::F5).then_some(i.modifiers.ctrl));
            if let Some(ctrl) = f5 {
                if ctrl {
                    self.stop_project();
                } else {
                    self.run_project();
                }
            }
        }
        if let Some(id) = self.selection.primary()
            && self.doc.root.find(id).is_none()
        {
            self.selection.deselect();
        }
        self.show_file_dialog(ctx);
        self.show_screen_windows(ctx);
        self.show_theme_window(ctx);
        self.show_styles_window(ctx);
        self.show_nav_window(ctx);
        self.show_data_window(ctx);
        self.show_validar_window(ctx);
        if self.code_window {
            let mut open = true;
            egui::Window::new(format!("Código — {}", self.doc.name))
                .id(egui::Id::new("code_window"))
                .default_size([680.0, 480.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.code_tab == CodeTab::Handlers,
                                "handlers.rs · código do app",
                            )
                            .clicked()
                        {
                            self.code_tab = CodeTab::Handlers;
                            self.load_handlers();
                        }
                        if ui
                            .selectable_label(self.code_tab == CodeTab::Ui, "ui.rs · gerado")
                            .clicked()
                        {
                            self.code_tab = CodeTab::Ui;
                        }
                        if ui
                            .selectable_label(self.code_tab == CodeTab::Theme, "theme.rs · gerado")
                            .clicked()
                        {
                            self.code_tab = CodeTab::Theme;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.code_tab == CodeTab::Handlers {
                                if ui
                                    .add_enabled(
                                        self.handlers_dirty,
                                        egui::Button::new("Salvar handlers.rs"),
                                    )
                                    .on_hover_text(
                                        "Mescla os stubs novos e escreve no projeto gerado",
                                    )
                                    .clicked()
                                {
                                    self.save_handlers();
                                }
                                if self.handlers_dirty {
                                    ui.label(
                                        egui::RichText::new("alterado")
                                            .size(11.0)
                                            .color(design::ACCENT),
                                    );
                                }
                            }
                        });
                    });
                    ui.separator();
                    match self.code_tab {
                        CodeTab::Ui | CodeTab::Theme => {
                            let source = if self.code_tab == CodeTab::Theme {
                                aether_codegen::theme_source(&self.doc)
                            } else {
                                aether_codegen::ui_source(&self.doc)
                            };
                            egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.monospace(source);
                                });
                        }
                        CodeTab::Handlers => {
                            let mut text = self.handlers_buffer.clone().unwrap_or_default();
                            let jump = self.jump_fn.take();
                            let mut changed_now = false;
                            egui::ScrollArea::vertical()
                                .id_salt("handlers_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let line_h = ui.text_style_height(&egui::TextStyle::Monospace);
                                    let response = ui.add(
                                        egui::TextEdit::multiline(&mut text)
                                            .code_editor()
                                            .interactive(true),
                                    );
                                    changed_now = response.changed();
                                    if let Some(target) = jump {
                                        response.request_focus();
                                        let needle = format!("fn {target}(");
                                        if let Some(index) =
                                            text.lines().position(|line| line.contains(&needle))
                                        {
                                            let y = response.rect.min.y
                                                + (index as f32 - 2.0).max(0.0) * line_h;
                                            ui.scroll_to_rect(
                                                egui::Rect::from_min_size(
                                                    egui::pos2(response.rect.min.x, y),
                                                    egui::vec2(response.rect.width(), line_h * 6.0),
                                                ),
                                                None,
                                            );
                                        }
                                    }
                                });
                            if changed_now {
                                self.handlers_buffer = Some(text);
                                self.handlers_dirty = true;
                            } else if self.handlers_buffer.is_none() {
                                self.handlers_buffer = Some(text);
                            }
                        }
                    }
                });
            self.code_window = open;
        }
        if self.confirm_new {
            egui::Window::new("Descartar alterações?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("O projeto atual tem alterações não salvas.");
                    ui.horizontal(|ui| {
                        if ui.button("Descartar e criar novo").clicked() {
                            self.new_document();
                        }
                        if ui.button("Cancelar").clicked() {
                            self.confirm_new = false;
                        }
                    });
                });
        }
        if self.options_window {
            let mut open = true;
            egui::Window::new("Opções do IDE")
                .id(egui::Id::new("ide_options"))
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new("Prancheta").strong());
                    ui.add_space(4.0);
                    if ui
                        .checkbox(&mut self.options.show_grid, "Mostrar grid de pontos")
                        .changed()
                    {
                        let _ = save_options(&self.options);
                    }
                    if ui
                        .checkbox(&mut self.options.snap, "Snap ao mover/redimensionar")
                        .changed()
                    {
                        let _ = save_options(&self.options);
                    }
                    ui.add_enabled_ui(self.options.snap, |ui| {
                        if ui
                            .add(
                                egui::Slider::new(&mut self.options.snap_px, 2.0..=32.0)
                                    .suffix(" px"),
                            )
                            .changed()
                        {
                            self.options.snap_px = (self.options.snap_px * 2.0).round() / 2.0;
                            let _ = save_options(&self.options);
                        }
                    });
                    if ui
                        .checkbox(
                            &mut self.options.show_tab_order,
                            "Mostrar ordem de tabulação no canvas",
                        )
                        .on_hover_text("Numera os componentes que recebem foco na ordem do Tab")
                        .changed()
                    {
                        let _ = save_options(&self.options);
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Restaurar padrões").clicked() {
                            self.options = IdeOptions::default();
                            let _ = save_options(&self.options);
                        }
                        ui.label(
                            egui::RichText::new(options_path().display().to_string())
                                .size(10.0)
                                .color(MUTED),
                        );
                    });
                });
            self.options_window = open;
        }
        // Um quadro sem mudança no token encerrou o gesto do slider/teclado.
        let ocioso = self
            .style_gesture
            .as_ref()
            .is_some_and(|gesto| self.quadro > gesto.quadro);
        if ocioso {
            self.flush_style_gesture();
        }
    }
}

fn draw_tree(ui: &mut egui::Ui, node: &ComponentNode, selection: &mut Selection) {
    ui.push_id(node.id.0, |ui| {
        let label = node
            .name
            .clone()
            .unwrap_or_else(|| format!("{:?}", node.component_type));
        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), 28.0),
            egui::Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                selection.is_selected(node.id),
                &label,
            )
        });
        let selected = selection.is_selected(node.id);
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 4.0, design::SELECTED);
        }
        if selected {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, egui::Vec2::new(3.0, rect.height())),
                2.0,
                ACCENT,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let color = if !node.visible {
            MUTED
        } else if selected {
            ACCENT
        } else {
            TEXT
        };
        design::paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 17.0, rect.center().y),
                egui::Vec2::splat(14.0),
            ),
            design::component_icon(&node.component_type),
            color,
        );
        let text_rect =
            egui::Rect::from_min_max(egui::pos2(rect.left() + 30.0, rect.top()), rect.max);
        ui.painter()
            .with_clip_rect(text_rect.intersect(ui.clip_rect()))
            .text(
                text_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                &label,
                egui::FontId::proportional(12.0),
                color,
            );
        let response = response.on_hover_text(format!(
            "{} · {}",
            label,
            design::component_name(&node.component_type)
        ));
        if response.clicked() {
            if ui.input(|i| i.modifiers.ctrl) {
                selection.toggle(node.id);
            } else {
                selection.select(node.id);
            }
        }
        if !node.children.is_empty() {
            ui.indent("children", |ui| {
                for child in &node.children {
                    draw_tree(ui, child, selection);
                }
            });
        }
    });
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
        Cli::Exit(code) => std::process::exit(code),
    };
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
            if let Some(path) = startup {
                app.open_any(&path);
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Debug)]
enum Cli {
    /// Abrir a janela, opcionalmente já com um documento carregado.
    Window(Option<String>),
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
fn cli_action(args: &[String]) -> Cli {
    let mut generate = false;
    let mut validate = false;
    let mut file: Option<String> = None;
    for arg in args {
        if arg == "--gerar" {
            generate = true;
        } else if arg == "--validar" {
            validate = true;
        } else if file.is_none() {
            file = Some(arg.clone());
        }
    }
    let Some(path) = file else {
        if generate || validate {
            eprintln!("Uso: aether-ide [--gerar|--validar] <arquivo.aether|arquivo.aetherproj>");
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
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.poll_run();
        assert!(app.run_child.is_none());
        assert!(app.message.contains("App encerrado"), "msg {}", app.message);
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
        docs[0]
            .1
            .root
            .children
            .push(ComponentNode::new(ComponentType::Switch).with_name("Alertas"));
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
        assert!(handlers.contains("pub fn container_on_click(app: &mut App)"));
        assert!(handlers.contains("pub fn custom_click(app: &mut App)"));
        assert!(!handlers.contains("pub fn botao_1_on_click("));
        let user_code = handlers.replace(
            "pub fn container_on_click(app: &mut App) {",
            "pub fn minha_ajuda() {}\n\npub fn container_on_click(app: &mut App) {",
        );
        std::fs::write(dir.join("src/handlers.rs"), &user_code).unwrap();
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Switch).with_name("Alertas"));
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
        let doc = DesignDocument::new("Tela Buffer");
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
        assert!(on_disk.contains("pub fn container_on_click(app: &mut App)"));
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
}
