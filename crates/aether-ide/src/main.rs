use aether_core::{
    AddComponentCommand, AlignOp, BatchCommand, Color, Command, CommandHistory, ComponentId,
    ComponentNode, ComponentType, CompositeCommand, DesignDocument, Dimension, EventBinding,
    EventHandler, MoveComponentCommand, RemoveComponentCommand, ResolvedStyle, Shadow,
    StyleResolver, StyleSheet, StyleSnapshot, Theme, ThemeMode, UpdateComponentCommand,
    UpdateStyleDocCommand, apply_align, effective_size,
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

struct AetherIde {
    doc: DesignDocument,
    saved_document: String,
    canvas: DesignerCanvas,
    selection: Selection,
    history: CommandHistory,
    inspector: ObjectInspector,
    file_path: String,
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
        let doc = DesignDocument::new("Tela Principal");
        Self {
            saved_document: doc.to_ron().unwrap(),
            doc,
            canvas: DesignerCanvas::new(),
            selection: Selection::new(),
            history: CommandHistory::new(),
            inspector: ObjectInspector::default(),
            file_path: "tela.aether".into(),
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
                ui.label("Caminho do arquivo .aether");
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
                                self.flush_inspector();
                                self.flush_style_gesture();
                                let result = self.doc.validate().and_then(|()| {
                                    self.doc.to_ron().map_err(aether_core::AetherError::from)
                                });
                                match result {
                                    Ok(ron) => match std::fs::write(&dialog.path, &ron) {
                                        Ok(()) => {
                                            self.saved_document = ron;
                                            self.file_path = dialog.path.clone();
                                            self.message =
                                                format!("Projeto salvo: {}", dialog.path);
                                            keep = false;
                                        }
                                        Err(error) => {
                                            self.message =
                                                format!("Não foi possível salvar: {error}")
                                        }
                                    },
                                    Err(error) => {
                                        self.message = format!("Projeto inválido: {error}")
                                    }
                                }
                            }
                            FileAction::Open => {
                                if self.open_document(&dialog.path) {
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

    /// Carrega um `.aether` e zera o estado de edição. Retorna `false` quando o
    /// arquivo não pôde ser lido (a mensagem fica na barra de status).
    fn open_document(&mut self, path: &str) -> bool {
        match load_document(Path::new(path)) {
            Ok(doc) => {
                self.saved_document = doc.to_ron().unwrap();
                self.doc = doc;
                self.selection.deselect();
                self.history.clear();
                self.inspector = ObjectInspector::default();
                self.canvas.cancel_gesture();
                self.handlers_buffer = None;
                self.handlers_dirty = false;
                self.jump_fn = None;
                self.style_gesture = None;
                self.clipboard.clear();
                self.file_path = path.to_string();
                self.message = format!("Projeto aberto: {}", self.file_path);
                true
            }
            Err(error) => {
                self.message = format!("Não foi possível abrir: {error}");
                false
            }
        }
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
        let dir = project_dir(&self.file_path);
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
        match write_project(
            &self.doc,
            &project_dir(&self.file_path),
            override_handlers.as_deref(),
        ) {
            Ok((message, merged_handlers)) => {
                self.message = message;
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
        let path = project_dir(&self.file_path).join("src").join("handlers.rs");
        self.handlers_buffer = Some(match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => aether_codegen::handlers_source(&self.doc),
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
        let dir = project_dir(&self.file_path);
        if !dir.join("src").exists() {
            self.message = "Gere o projeto antes (Ctrl+G) para salvar handlers.rs.".into();
            return;
        }
        let merged = aether_codegen::merge_handlers(&buffer, &self.doc);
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
                            if ui.button("Salvar projeto…     Ctrl+S").clicked() {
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
                        .on_hover_text("Salvar projeto · Ctrl+S")
                        .clicked()
                    {
                        self.request_file(FileAction::Save);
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
                            self.doc.name = name;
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
                            ui.label(egui::RichText::new(&self.doc.name).strong());
                            if self.is_dirty() {
                                let (dot, _) = ui.allocate_exact_size(
                                    egui::Vec2::splat(8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot.center(), 3.0, ACCENT);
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
                self.file_dialog = Some(FileDialog {
                    action: FileAction::Save,
                    path: self.file_path.clone(),
                    overwrite: false,
                });
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::G)) {
                self.generate_project();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
                self.toggle_code();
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
        self.show_theme_window(ctx);
        self.show_styles_window(ctx);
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
                app.open_document(&path);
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
fn cli_action(args: &[String]) -> Cli {
    let mut generate = false;
    let mut file: Option<String> = None;
    for arg in args {
        if arg == "--gerar" {
            generate = true;
        } else if file.is_none() {
            file = Some(arg.clone());
        }
    }
    let Some(path) = file else {
        if generate {
            eprintln!("Uso: aether-ide [--gerar] <arquivo.aether>");
            return Cli::Exit(2);
        }
        return Cli::Window(None);
    };
    if !generate {
        return Cli::Window(Some(path));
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
    use aether_core::{AddComponentCommand, ComponentType};

    #[test]
    fn copiar_e_colar_preservam_arvore_e_unem_nomes_ids() {
        let mut app = AetherIde::default();
        let mut grupo = ComponentNode::new(ComponentType::Container).with_name("Grupo");
        let mut botao = ComponentNode::new(ComponentType::Button).with_name("Ok");
        botao.events.push(EventBinding {
            source: grupo.id,
            event_name: "onClick".into(),
            handler: EventHandler::NavigateTo("outra".into()),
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

    #[test]
    fn write_project_generates_files_and_preserves_user_handlers() {
        let mut doc = DesignDocument::new("Tela Teste");
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Botao_1");
        button.events.push(aether_core::EventBinding {
            source: button.id,
            event_name: "onClick".into(),
            handler: aether_core::EventHandler::CallFunction("custom_click".into()),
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
}
