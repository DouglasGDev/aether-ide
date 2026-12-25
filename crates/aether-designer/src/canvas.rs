use std::collections::HashMap;

use aether_core::{
    AccessibleRole, AddComponentCommand, BoxF, ChangePropertyCommand, CommandHistory, ComponentId,
    ComponentNode, ComponentType, CompositeCommand, DesignDocument, Dimension,
    MoveComponentCommand, PropertyValue, RemoveComponentCommand, ResolvedStyle, StyleResolver,
    UpdateComponentCommand, nomes_acessiveis, ordem_de_tab, papel_acessivel, papel_da_plataforma,
};
use aether_widgets::{
    all_widget_defs,
    ui::{ACCENT, BORDER, MUTED, TEXT},
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::selection::Selection;

/// Mesmas opacidades do `scene` do runtime: traços secundários/placeholder e a
/// linha selecionada da lista. Iguais nos dois lados é o que faz a prancheta
/// parecer o app executado.
const FAINT: f32 = 0.5;
const TINT: f32 = 0.24;

/// Preferências do designer persistidas pelo IDE (Tools → Options do Delphi).
#[derive(Debug, Clone)]
pub struct CanvasOptions {
    pub show_grid: bool,
    pub snap: bool,
    pub snap_px: f32,
    pub show_tab_order: bool,
}

impl Default for CanvasOptions {
    fn default() -> Self {
        Self {
            show_grid: true,
            snap: true,
            snap_px: 8.0,
            show_tab_order: false,
        }
    }
}

/// As casas do Tab sobre o documento: `id → 1..=n`, na ordem em que o teclado do app passa.
/// É a conta de `aether_core`, não uma cópia daqui — o número pintado na prancheta e o caminho
/// do Tab têm de ser o mesmo, senão o autor desenha uma tela e testa outra.
fn casas_de_tab(root: &ComponentNode) -> HashMap<ComponentId, usize> {
    ordem_de_tab(root)
        .into_iter()
        .enumerate()
        .map(|(casa, id)| (id, casa + 1))
        .collect()
}

struct PlacedNode {
    id: ComponentId,
    parent: Option<ComponentId>,
    rect: Rect,
    clip: Rect,
}

struct Gesture {
    original: ComponentNode,
    preview: ComponentNode,
    press: Pos2,
    parent: Rect,
    resize: bool,
}

/// Onde o layout do app já manda mais que o desenho: a origem da tela em coordenadas de
/// canvas, os rect resolvidos contra a área pedida, e `tudo` dizendo que a conta vale para
/// cada nó (âncora incluída) em vez de só para item de container flex.
struct Resolvido<'a> {
    base: Pos2,
    rects: &'a HashMap<ComponentId, BoxF>,
    tudo: bool,
}

/// O retângulo gravado no arquivo, em px de design.
fn desenho(doc: &DesignDocument) -> Vec2 {
    Vec2::new(doc.metadata.target_width, doc.metadata.target_height)
}

/// O canto mínimo e máximo que se pode pedir para a janela do app na prévia.
const PREVIA_MIN: f32 = 120.0;
const PREVIA_MAX: f32 = 2560.0;

/// Algum componente do desenho reage à janela? Flex distribui, âncora estica — se nenhum dos
/// dois foi pedido, arrastar o canto da tela não teria o que mostrar e a alça não aparece.
fn reage_a_janela(node: &ComponentNode) -> bool {
    node.layout.flex || node.anchors.is_some() || node.children.iter().any(reage_a_janela)
}

/// Algum container liga flex? É o mínimo para a prancheta sair das coordenadas do arquivo:
/// os filhos dele já são do layout mesmo no tamanho desenhado.
fn tem_flex(node: &ComponentNode) -> bool {
    node.layout.flex || node.children.iter().any(tem_flex)
}

/// Algum `PageControl` na tela? A página de abas não é o que o autor cravou em `(x, y)`: a caixa
/// de cada folha vem da conta do controle, então a prancheta precisa dos retângulos resolvidos do
/// app para desenhar onde ela desenha de verdade.
fn tem_pagina_de_abas(node: &ComponentNode) -> bool {
    node.component_type.is_page_control() || node.children.iter().any(tem_pagina_de_abas)
}

/// A aba que o documento marca como da frente — o que a prancheta pinta e clica, contado pela
/// mesma propriedade `selected` que o runtime lê. Sem controle de abas, `None`.
fn aba_do_desenho(node: &ComponentNode) -> Option<usize> {
    if !node.component_type.is_page_control() {
        return None;
    }
    let casa = match node.properties.get("selected") {
        Some(PropertyValue::Number(n)) => (*n).max(0.0) as usize,
        _ => 0,
    };
    Some(casa.min(node.children.len().saturating_sub(1)))
}

/// A casa da tira que um ponto do canvas toca, em larguras de px de desenho — a mesma conta que o
/// app usa para o clique virar página.
fn aba_no_ponto(rotulos: &[String], rect: Rect, escala: f32, pos: Pos2) -> Option<usize> {
    if rotulos.is_empty() || !rect.contains(pos) {
        return None;
    }
    let larguras = aether_core::larguras_das_abas(rotulos, rect.width() / escala);
    let tira = aether_core::ABA_ALTURA * escala;
    let faixa = Rect::from_min_size(rect.min, Vec2::new(rect.width(), tira));
    if !faixa.contains(pos) {
        return None;
    }
    let mut x = rect.left();
    larguras.iter().position(|largura| {
        x += largura * escala;
        pos.x < x
    })
}

/// As caixas da tira em px de quadro, na ordem das folhas. Quem conta o aperto e quem pinta o
/// arrasto percorrem o mesmo mapa: um desenho que não bate com a área de toque engana mais que
/// nenhum, e duas contas iguais sempre se desviam em algum zoom.
fn caixas_da_tira(rotulos: &[String], rect: Rect, escala: f32) -> Vec<Rect> {
    let larguras = aether_core::larguras_das_abas(rotulos, rect.width() / escala);
    let fundo = rect.top() + aether_core::ABA_ALTURA * escala;
    let mut x = rect.left();
    larguras
        .into_iter()
        .map(|largura| {
            let caixa = Rect::from_min_max(
                Pos2::new(x, rect.top()),
                Pos2::new(x + largura * escala, fundo),
            );
            x = caixa.right();
            caixa
        })
        .collect()
}

/// As legendas da tira, na ordem das folhas — o que a pintura escreve e o arrasto percorre.
fn rótulos_do_controle(node: &ComponentNode) -> Vec<String> {
    node.children
        .iter()
        .map(|aba| property_text(aba, "caption").to_string())
        .collect()
}

/// Uma folha da tira em arrasto: o que o autor pegou e em que controle. A ordem nova nasce da
/// casa onde a mão solta, e só a soltura decide — por isto mora aqui e não no `Gesture`, que escreve
/// retângulo no arquivo e nada tem com a sequência das folhas.
struct AbaArrastada {
    casa: ComponentId,
    folha: ComponentId,
}

pub struct DesignerCanvas {
    pub zoom: f32,
    gesture: Option<Gesture>,
    /// O tamanho de janela em prévia, em px de design. `None` é o retângulo gravado no arquivo.
    previa: Option<Vec2>,
    /// Arrasto em curso na alça do canto da tela: (ponto do aperta, tamanho de partida).
    grip: Option<(Pos2, Vec2)>,
    /// Arrasto em curso numa folha da tira — a soltura troca a ordem das folhas do controle.
    aba_arrastada: Option<AbaArrastada>,
    /// O controle de abas sob o último clique direito: é dele o menu que está aberto.
    menu_das_abas: Option<ComponentId>,
    /// Componente atingido por duplo clique — o IDE abre o handler, como no Delphi.
    pub pending_open_code: Option<ComponentId>,
}

impl Default for DesignerCanvas {
    fn default() -> Self {
        Self {
            zoom: 0.9,
            gesture: None,
            previa: None,
            grip: None,
            aba_arrastada: None,
            menu_das_abas: None,
            pending_open_code: None,
        }
    }
}

impl DesignerCanvas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel_gesture(&mut self) {
        self.gesture = None;
        self.aba_arrastada = None;
    }

    /// O tamanho de janela que a prancheta desenha: a prévia arrastada no canto, ou o
    /// retângulo gravado no arquivo.
    fn forma(&self, doc: &DesignDocument) -> Vec2 {
        self.previa.unwrap_or_else(|| desenho(doc))
    }

    /// A prancheta vai pedir os rect do app nesta moldura? O IDE usa a resposta para não
    /// percorrer o documento inteiro quando ele todo vive em coordenadas absolutas.
    pub fn precisa_de_conta(&self, doc: &DesignDocument) -> bool {
        self.forma(doc) != desenho(doc) || tem_flex(&doc.root)
    }

    /// A moldura arrastada no canto da tela, ou `None` quando a prancheta mostra o arquivo.
    pub fn janela_previa(&self) -> Option<Vec2> {
        self.previa
    }

    /// Desenha a prancheta. `tela` devolve os rect do app para uma janela do tamanho pedido —
    /// quem chama é o IDE, com a mesma conta que o runtime pinta (`resolve_na_janela`); o
    /// designer não conhece Taffy, só consome os retângulos.
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        doc: &mut DesignDocument,
        selection: &mut Selection,
        history: &mut CommandHistory,
        options: &CanvasOptions,
        tela: &dyn Fn(Vec2) -> HashMap<ComponentId, BoxF>,
    ) {
        // ── antes de medir a tela: o arrasto da alça muda o tamanho da janela prévia, então
        // ele tem que valer para o próprio frame, não para o seguinte.
        let ponteiro = ui.input(|i| i.pointer.hover_pos());
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.grip = None;
            self.previa = None;
            self.cancel_gesture();
        }
        if let Some((inicio, base)) = self.grip
            && let Some(pos) = ponteiro
        {
            let novo = base + (pos - inicio) / self.zoom;
            self.previa = Some(Vec2::new(
                snap_to(novo.x, options).clamp(PREVIA_MIN, PREVIA_MAX),
                snap_to(novo.y, options).clamp(PREVIA_MIN, PREVIA_MAX),
            ));
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.grip = None;
        }
        let desenho = desenho(doc);
        let forma = self.forma(doc);
        let previa = forma != desenho;
        // A alça do canto só existe onde há o que ver: ninguém arrasta uma tela que não reage
        // à janela. Flex já muda a prancheta mesmo no tamanho do arquivo.
        let reage = reage_a_janela(&doc.root);
        let precisa_conta = previa || tem_flex(&doc.root) || tem_pagina_de_abas(&doc.root);
        let mut rects = HashMap::new();
        if precisa_conta {
            rects = tela(forma);
        }
        let form_size = forma * self.zoom;
        let available = ui.available_size();
        let size = Vec2::new(
            available.x.max(form_size.x + 112.0),
            available.y.max(form_size.y + 104.0),
        );
        let (canvas, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let form = Rect::from_min_size(
            canvas.min + Vec2::new(((canvas.width() - form_size.x) / 2.0).max(56.0), 64.0),
            form_size,
        );
        let resolvido = Resolvido {
            base: form.min,
            rects: &rects,
            tudo: previa,
        };
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if let Some(gesture) = &mut self.gesture
            && let Some(pos) = pointer
        {
            let delta = (pos - gesture.press) / self.zoom;
            let original_size = node_size(&gesture.original, gesture.parent.size() / self.zoom);
            if gesture.resize {
                let parent_size = gesture.parent.size() / self.zoom;
                gesture.preview.layout.width = Dimension::Px(
                    snap_to(original_size.x + delta.x, options)
                        .clamp(16.0, (parent_size.x - gesture.original.layout.x).max(16.0)),
                );
                gesture.preview.layout.height = Dimension::Px(
                    snap_to(original_size.y + delta.y, options)
                        .clamp(16.0, (parent_size.y - gesture.original.layout.y).max(16.0)),
                );
            } else {
                let position = bounded_position(
                    Vec2::new(gesture.original.layout.x, gesture.original.layout.y) + delta,
                    original_size,
                    gesture.parent.size() / self.zoom,
                    options,
                );
                gesture.preview.layout.x = position.x;
                gesture.preview.layout.y = position.y;
            }
        }

        let mut placed = Vec::new();
        collect_nodes(
            &doc.root,
            form,
            None,
            form,
            self.zoom,
            self.gesture.as_ref().map(|g| &g.preview),
            &resolvido,
            &mut placed,
        );
        let painter = ui.painter_at(canvas);
        let resolver = StyleResolver::new(&doc.theme, &doc.styles, doc.mode);
        let paper = canvas_color(&resolver.resolve_node(&doc.root).state.base.background, 1.0);
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(18),
            }
            .as_shape(form, 2.0),
        );
        painter.rect_filled(form, 2.0, paper);
        painter.rect_stroke(form, 2.0, Stroke::new(1.0, BORDER), StrokeKind::Outside);
        painter.text(
            form.min - Vec2::new(0.0, 12.0),
            egui::Align2::LEFT_BOTTOM,
            &doc.name,
            egui::FontId::proportional(12.0),
            MUTED,
        );
        draw_rulers(&painter, canvas, form, self.zoom);
        if options.show_grid {
            let grid_painter = painter.with_clip_rect(form);
            let spacing = 16.0 * self.zoom;
            let mut x = form.left() + spacing;
            while x < form.right() {
                let mut y = form.top() + spacing;
                while y < form.bottom() {
                    grid_painter.circle_filled(
                        Pos2::new(x, y),
                        0.65,
                        Color32::from_rgb(227, 233, 237),
                    );
                    y += spacing;
                }
                x += spacing;
            }
        }
        if doc.root.children.is_empty() {
            let icon =
                Rect::from_center_size(form.center() - Vec2::new(0.0, 52.0), Vec2::splat(32.0));
            aether_widgets::ui::paint_icon(
                &painter,
                icon,
                aether_widgets::ui::Icon::Container,
                ACCENT,
            );
            painter.text(
                form.center() - Vec2::new(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "Sua tela começa aqui",
                egui::FontId::proportional(17.0),
                TEXT,
            );
            painter.text(
                form.center() + Vec2::new(0.0, 20.0),
                egui::Align2::CENTER_CENTER,
                "Arraste um componente da biblioteca",
                egui::FontId::proportional(12.0),
                MUTED,
            );
        }
        for item in &placed {
            if item.parent.is_none() {
                continue;
            }
            let node = self
                .gesture
                .as_ref()
                .filter(|g| g.preview.id == item.id)
                .map(|g| &g.preview)
                .unwrap_or_else(|| doc.root.find(item.id).unwrap());
            let disabled = node.properties.get("enabled") == Some(&PropertyValue::Boolean(false));
            let resolution = resolver.resolve_node(node);
            let state = &resolution.state;
            draw_widget(
                &painter.with_clip_rect(item.clip),
                node,
                item.rect,
                self.zoom,
                if disabled {
                    &state.disabled
                } else {
                    &state.base
                },
            );
        }
        // Container com flex ligado: o badge nomeia quem mandou nos filhos do lugar onde
        // estavam no desenho. A prancheta já desenha a conta do layout — o selo diz por quê.
        for item in placed.iter() {
            let Some(node) = doc.root.find(item.id) else {
                continue;
            };
            if !node.layout.flex {
                continue;
            }
            let galley = painter.layout_no_wrap(
                "flex".into(),
                egui::FontId::monospace(10.0),
                Color32::WHITE,
            );
            let caixa = galley.size() + Vec2::new(12.0, 8.0);
            let caixa = Rect::from_min_size(item.rect.max - caixa, caixa);
            painter.rect_filled(caixa, 3.0, ACCENT);
            painter.galley(caixa.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
        }
        if options.show_tab_order {
            let casas = casas_de_tab(&doc.root);
            let falas = nomes_acessiveis(&doc.root);
            let total = casas.len();
            for item in placed.iter() {
                let Some(casa) = casas.get(&item.id).copied() else {
                    continue;
                };
                let Some(node) = doc.root.find(item.id) else {
                    continue;
                };
                let badge =
                    Rect::from_min_size(item.rect.min + Vec2::new(-4.0, -4.0), Vec2::splat(16.0));
                painter.circle_filled(badge.center(), 8.0, ACCENT);
                painter.text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    casa.to_string(),
                    egui::FontId::monospace(10.0),
                    Color32::WHITE,
                );
                // O número sozinho não diz quem é: o selo fala o nome e o papel que o app
                // anuncia, para o autor conferir a ordem sem sair do desenho.
                let papel = papel_acessivel(&node.component_type);
                let nome = falas.get(&item.id).cloned().unwrap_or_default();
                let fala = if papel.rotulo().is_empty() {
                    format!("Tab {casa} de {total} — {nome}")
                } else {
                    format!("Tab {casa} de {total} — {nome}, {}", papel.rotulo())
                };
                ui.interact(badge, ui.id().with(("tab-badge", item.id)), Sense::hover())
                    .on_hover_text(fala);
            }
        }
        for selected in selection.ids() {
            if let Some(item) = placed.iter().find(|p| p.id == *selected) {
                painter.rect_stroke(
                    item.rect,
                    2.0,
                    Stroke::new(1.5, ACCENT),
                    StrokeKind::Outside,
                );
            }
        }
        if let Some(selected) = selection.primary()
            && let Some(item) = placed.iter().find(|p| p.id == selected)
        {
            let painter = painter.with_clip_rect(form.expand(6.0));
            if item.parent.is_some() {
                painter.rect_filled(resize_handle(item.rect), 1.0, Color32::WHITE);
                painter.rect_stroke(
                    resize_handle(item.rect),
                    1.0,
                    Stroke::new(1.5, ACCENT),
                    StrokeKind::Inside,
                );
                let dimensions = format!(
                    "{} × {}",
                    (item.rect.width() / self.zoom).round(),
                    (item.rect.height() / self.zoom).round()
                );
                let text = painter.layout_no_wrap(
                    dimensions,
                    egui::FontId::monospace(10.0),
                    Color32::WHITE,
                );
                let badge = Rect::from_min_size(
                    item.rect.left_bottom() + Vec2::new(0.0, 10.0),
                    text.size() + Vec2::new(12.0, 8.0),
                );
                painter.rect_filled(badge, 3.0, ACCENT);
                painter.galley(badge.min + Vec2::new(6.0, 4.0), text, Color32::WHITE);
                if pointer.is_some_and(|pos| resize_handle(item.rect).expand(4.0).contains(pos)) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
            }
        }

        // A alça do canto da tela: arrastar daqui é o "test resize" do Align do Delphi — a
        // janela do app muda e a prancheta acompanha, sem tocar no tamanho gravado no arquivo.
        let alca = grip_handle(form);
        if reage {
            let pegada = self.grip.is_some();
            painter.rect_filled(alca, 2.0, if pegada { ACCENT } else { Color32::WHITE });
            painter.rect_stroke(alca, 2.0, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
            painter.line_segment(
                [
                    alca.min + Vec2::new(3.0, 9.0),
                    alca.min + Vec2::new(9.0, 3.0),
                ],
                Stroke::new(1.0, if pegada { Color32::WHITE } else { ACCENT }),
            );
            if pointer.is_some_and(|pos| alca.expand(3.0).contains(pos)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            }
        }
        if previa {
            let rótulo = format!(
                "prévia {} × {} · Esc volta ao desenho",
                forma.x.round() as u32,
                forma.y.round() as u32
            );
            let galley =
                painter.layout_no_wrap(rótulo, egui::FontId::proportional(11.0), Color32::WHITE);
            let caixa = Rect::from_min_size(
                Pos2::new(form.right() - galley.size().x - 12.0, form.bottom() + 26.0),
                galley.size() + Vec2::new(12.0, 8.0),
            );
            painter.rect_filled(caixa, 3.0, MUTED);
            painter.galley(caixa.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
        }

        // O arrasto da tira se mostra durante o caminho: sem isto o autor reordena às cegas, e a
        // casa marcada é a que a soltura vai contar — não uma terceira conta inventada aqui.
        if let Some(aba) = self.aba_arrastada.as_ref()
            && let Some(p) = pointer
            && let Some(node) = doc.root.find(aba.casa)
            && let Some(caixa) = placed.iter().find(|i| i.id == aba.casa)
        {
            let rótulos = rótulos_do_controle(node);
            let caixas = caixas_da_tira(&rótulos, caixa.rect, self.zoom);
            if let Some(origem) = node.children.iter().position(|f| f.id == aba.folha) {
                painter.rect_filled(caixas[origem], 2.0, ACCENT.linear_multiply(0.15));
            }
            if let Some(destino) = aba_no_ponto(&rótulos, caixa.rect, self.zoom, p) {
                painter.rect_stroke(
                    caixas[destino],
                    2.0,
                    Stroke::new(2.0, ACCENT),
                    StrokeKind::Inside,
                );
            }
        }

        if let Some(payload) = response.dnd_hover_payload::<ComponentType>()
            && let Some(pos) = pointer.filter(|pos| form.contains(*pos))
            && let Some(parent) = drop_parent(doc, &placed, pos, &payload)
        {
            painter.rect_stroke(
                parent.rect,
                2.0,
                Stroke::new(2.0, ACCENT),
                StrokeKind::Inside,
            );
            if let Some(def) = all_widget_defs()
                .into_iter()
                .find(|d| d.component_type == *payload)
            {
                let size = Vec2::new(def.default_size.0, def.default_size.1)
                    .min(parent.rect.size() / self.zoom);
                let local = bounded_position(
                    (pos - parent.rect.min) / self.zoom,
                    size,
                    parent.rect.size() / self.zoom,
                    options,
                );
                painter.rect_filled(
                    Rect::from_min_size(parent.rect.min + local * self.zoom, size * self.zoom),
                    4.0,
                    ACCENT.linear_multiply(0.2),
                );
            }
        }
        if let Some(payload) = response.dnd_release_payload::<ComponentType>()
            && !previa
            && let Some(pos) = pointer.filter(|pos| form.contains(*pos))
        {
            insert_at(
                doc, &placed, pos, self.zoom, &payload, selection, history, options,
            );
        }
        // Clique na tira de uma página de abas: a prancheta mostra outra página gravando a casa no
        // arquivo — é o desenho que muda, não uma prévia de execução. Casa repetida não empurra
        // desfazer vazio para o histórico.
        if response.clicked()
            && !previa
            && self.gesture.is_none()
            && let Some(pos) = pointer
            && let Some(item) = hit_test(&placed, pos)
        {
            let node = doc.root.find(item.id).unwrap();
            if node.component_type.is_page_control() {
                let rótulos: Vec<String> = node
                    .children
                    .iter()
                    .map(|aba| property_text(aba, "caption").to_string())
                    .collect();
                if let Some(casa) = aba_no_ponto(&rótulos, item.rect, self.zoom, pos)
                    && aba_do_desenho(node) != Some(casa)
                {
                    history.execute(
                        Box::new(ChangePropertyCommand::new(
                            item.id,
                            "selected".into(),
                            PropertyValue::Number(casa as f64),
                        )),
                        doc,
                    );
                    selection.select(item.id);
                }
            }
        }
        if response.clicked() && self.gesture.is_none() {
            if let Some(item) = pointer.and_then(|pos| hit_test(&placed, pos)) {
                if ui.input(|i| i.modifiers.ctrl) {
                    selection.toggle(item.id);
                } else {
                    selection.select(item.id);
                }
            } else {
                selection.deselect();
            }
        }
        if response.double_clicked() && self.gesture.is_none() {
            self.pending_open_code = pointer
                .and_then(|pos| hit_test(&placed, pos))
                .map(|item| item.id);
        }
        // Pegar a folha pela tira é arrasto de ordem; pegar o corpo é arrasto de geometria. O da
        // tira é decidido primeiro para que o mesmo aperto não mova o controle de lugar. A casa
        // pega é a de onde o botão desceu — no quadro em que o `drag_started` chega a mão já saiu
        // dela, e contar a posição atual trocaria a folha errada (ou nenhuma).
        if response.drag_started()
            && !previa
            && self.gesture.is_none()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && let Some(item) = hit_test(&placed, p)
            && let Some(node) = doc.root.find(item.id)
            && node.component_type.is_page_control()
        {
            let rótulos = rótulos_do_controle(node);
            if let Some(casa) = aba_no_ponto(&rótulos, item.rect, self.zoom, p)
                && let Some(folha) = node.children.get(casa)
            {
                selection.select(item.id);
                self.aba_arrastada = Some(AbaArrastada {
                    casa: item.id,
                    folha: folha.id,
                });
            }
        }
        if response.drag_started()
            && self.aba_arrastada.is_none()
            && !egui::DragAndDrop::has_any_payload(ui.ctx())
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
        {
            let alca_de_resize = handle_of(selection, &placed, press);
            if reage && grip_handle(form).expand(3.0).contains(press) {
                self.grip = Some((press, forma));
            } else if let Some(item) = alca_de_resize.or_else(|| hit_test(&placed, press))
                && let Some(parent_id) = item.parent
                && !previa
            {
                let node = doc.root.find(item.id).unwrap().clone();
                let parent = placed.iter().find(|p| p.id == parent_id).unwrap().rect;
                selection.select(item.id);
                self.gesture = Some(Gesture {
                    original: node.clone(),
                    preview: node,
                    press,
                    parent,
                    resize: alca_de_resize.is_some(),
                });
            }
        }
        if response.drag_stopped()
            && let Some(aba) = self.aba_arrastada.take()
            && let Some(node) = doc.root.find(aba.casa)
            && let Some(caixa) = placed.iter().find(|i| i.id == aba.casa)
            && let Some(p) = pointer
        {
            let rótulos = rótulos_do_controle(node);
            let de = node.children.iter().position(|f| f.id == aba.folha);
            let para = aba_no_ponto(&rótulos, caixa.rect, self.zoom, p);
            if let (Some(de), Some(para)) = (de, para)
                && de != para
            {
                // O comando acompanha a folha aberta: o arrasto muda a ordem, não o que se vê.
                history.execute(
                    Box::new(CompositeCommand::new(
                        "Reordenar aba",
                        vec![Box::new(MoveComponentCommand::new(
                            aba.folha,
                            Some(aba.casa),
                            para,
                        ))],
                    )),
                    doc,
                );
            }
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
            && let Some(gesture) = self.gesture.take()
            && gesture.original.layout != gesture.preview.layout
        {
            history.execute(Box::new(UpdateComponentCommand::new(gesture.preview)), doc);
        }
        self.menu_de_abas(&response, pointer, &placed, previa, doc, selection, history);
        publicar_prancheta(ui, doc, &placed, form);
    }

    /// O clique direito numa página de abas, como o do `TPageControl`: na tira ou dentro dela.
    #[allow(clippy::too_many_arguments)]
    fn menu_de_abas(
        &mut self,
        response: &egui::Response,
        pointer: Option<Pos2>,
        placed: &[PlacedNode],
        previa: bool,
        doc: &mut DesignDocument,
        selection: &mut Selection,
        history: &mut CommandHistory,
    ) {
        if response.secondary_clicked() {
            self.menu_das_abas = pointer
                .filter(|_| !previa)
                .and_then(|pos| hit_test(placed, pos))
                .and_then(|item| controle_de_abas_de(&doc.root, item.id));
        }
        let Some(controle) = self.menu_das_abas else {
            return;
        };
        let folhas = doc.root.find(controle).map_or(0, |n| n.children.len());
        let (mut nova, mut excluir) = (false, false);
        response.context_menu(|ui| {
            nova = ui.button("Nova aba").clicked();
            excluir = ui
                .add_enabled(folhas > 1, egui::Button::new("Excluir esta aba"))
                .clicked();
            if nova || excluir {
                ui.close_menu();
            }
        });
        if nova {
            acrescentar_folha(doc, selection, history, controle);
        } else if excluir {
            excluir_folha_da_frente(doc, selection, history, controle);
        }
    }
}

/// O controle de abas que é `id` ou o contém; aninhados, vence o de dentro.
fn controle_de_abas_de(no: &ComponentNode, id: ComponentId) -> Option<ComponentId> {
    no.find(id)?;
    no.children
        .iter()
        .find_map(|filho| controle_de_abas_de(filho, id))
        .or_else(|| no.component_type.is_page_control().then_some(no.id))
}

/// Uma folha nova no fim da tira, já na frente: legenda numerada e a caixa das outras folhas.
fn acrescentar_folha(
    doc: &mut DesignDocument,
    selection: &mut Selection,
    history: &mut CommandHistory,
    controle: ComponentId,
) {
    let Some(no) = doc.root.find(controle) else {
        return;
    };
    let Some(def) = all_widget_defs()
        .into_iter()
        .find(|d| d.component_type == ComponentType::TabPage)
    else {
        return;
    };
    let casa = no.children.len();
    let mut folha = def.create_node();
    let mut numero = casa + 1;
    while no
        .children
        .iter()
        .any(|outra| property_text(outra, "caption") == format!("Aba {numero}"))
    {
        numero += 1;
    }
    folha
        .properties
        .set("caption", PropertyValue::String(format!("Aba {numero}")));
    folha.name = Some(format!("TabPage_{}", folha.id.0));
    if let Some(vizinha) = no.children.first() {
        folha.layout = vizinha.layout.clone();
    } else {
        let px = |medida: &Dimension, padrao: f32| match medida {
            Dimension::Px(v) => *v,
            _ => padrao,
        };
        let (dy, largura, altura) = aether_core::caixa_da_pagina(
            px(&no.layout.width, 260.0),
            px(&no.layout.height, 180.0),
            1.0,
            1.0,
        );
        folha.layout.x = 1.0;
        folha.layout.y = dy;
        folha.layout.width = Dimension::Px(largura);
        folha.layout.height = Dimension::Px(altura);
    }
    let id = folha.id;
    history.execute(
        Box::new(CompositeCommand::new(
            "Nova aba",
            vec![
                Box::new(AddComponentCommand::new(Some(controle), folha, casa)),
                Box::new(ChangePropertyCommand::new(
                    controle,
                    "selected".into(),
                    PropertyValue::Number(casa as f64),
                )),
            ],
        )),
        doc,
    );
    selection.select(id);
}

/// Tira a folha que está à vista, com o que há dentro. A última fica: sem folha, o controle não
/// teria onde receber nada de volta pela prancheta.
fn excluir_folha_da_frente(
    doc: &mut DesignDocument,
    selection: &mut Selection,
    history: &mut CommandHistory,
    controle: ComponentId,
) {
    let Some(no) = doc.root.find(controle) else {
        return;
    };
    if no.children.len() < 2 {
        return;
    }
    let Some(folha) = aba_do_desenho(no).and_then(|casa| no.children.get(casa)) else {
        return;
    };
    let folha = folha.id;
    history.execute(Box::new(RemoveComponentCommand::new(folha)), doc);
    selection.select(controle);
}

/// A prancheta na árvore de acessibilidade do IDE: um leitor de tela percorre os componentes
/// pela mesma fala e na mesma ordem do Tab que o app publica. Quem desenha tem de ouvir a tela
/// como quem usa, não só ver os círculos numerados.
///
/// Sem leitor conectado o egui não cria nó nenhum: o primeiro builder devolve `None` e a função
/// sai ali, então o frame normal do designer não paga por uma árvore que ninguém lê.
fn publicar_prancheta(ui: &Ui, doc: &DesignDocument, placed: &[PlacedNode], form: Rect) {
    let ctx = ui.ctx();
    let prancheta = ui.id().with("a11y-prancheta");
    let tem_leitor = ctx
        .accesskit_node_builder(prancheta, |node| {
            node.set_role(accesskit::Role::Group);
            node.set_label(format!("Prancheta — {}", doc.name));
            node.set_bounds(caixa_accesskit(form));
        })
        .is_some();
    if !tem_leitor {
        return;
    }
    let falas = nomes_acessiveis(&doc.root);
    let casas = casas_de_tab(&doc.root);
    let total = casas.len();
    ctx.with_accessibility_parent(prancheta, || {
        for item in placed.iter().filter(|p| p.parent.is_some()) {
            let Some(node) = doc.root.find(item.id) else {
                continue;
            };
            let papel = papel_acessivel(&node.component_type);
            let nome = falas.get(&item.id).cloned().unwrap_or_default();
            let id = ui.id().with(("a11y-campo", item.id));
            ctx.accesskit_node_builder(id, |campo| {
                campo.set_role(papel_da_plataforma(papel));
                // O AccessKit pede o texto do `Role::Label` no valor, não no rótulo — a mesma
                // escolha do runtime, para as duas árvores dizerem a mesma coisa.
                if papel == AccessibleRole::LabelText {
                    campo.set_value(nome);
                } else {
                    campo.set_label(nome);
                }
                campo.set_bounds(caixa_accesskit(item.rect));
                if let Some(casa) = casas.get(&item.id).copied() {
                    campo.set_position_in_set(casa);
                    campo.set_size_of_set(total);
                }
                if node.properties.get("enabled") == Some(&PropertyValue::Boolean(false)) {
                    campo.set_disabled();
                }
            });
        }
    });
}

/// `egui::Rect` → `accesskit::Rect`: a árvore fala em pontos lógicos globais, que é de onde o
/// retângulo da prancheta já vem — o zoom do canvas está aplicado ali, não se refaz aqui.
fn caixa_accesskit(caixa: Rect) -> accesskit::Rect {
    accesskit::Rect {
        x0: caixa.min.x as f64,
        y0: caixa.min.y as f64,
        x1: caixa.max.x as f64,
        y1: caixa.max.y as f64,
    }
}

fn draw_rulers(painter: &egui::Painter, canvas: Rect, form: Rect, scale: f32) {
    let fill = Color32::from_rgb(246, 248, 250);
    let top = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), 24.0));
    let left = Rect::from_min_size(
        canvas.min + Vec2::new(0.0, 24.0),
        Vec2::new(28.0, canvas.height() - 24.0),
    );
    painter.rect_filled(top, 0.0, fill);
    painter.rect_filled(left, 0.0, fill);
    painter.line_segment(
        [top.left_bottom(), top.right_bottom()],
        Stroke::new(1.0, BORDER),
    );
    painter.line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, BORDER),
    );
    for value in (0..=(form.width() / scale) as u32).step_by(50) {
        let x = form.left() + value as f32 * scale;
        let major = value % 100 == 0;
        painter.line_segment(
            [
                Pos2::new(x, top.bottom() - if major { 7.0 } else { 4.0 }),
                Pos2::new(x, top.bottom()),
            ],
            Stroke::new(1.0, BORDER),
        );
        if major {
            painter.text(
                Pos2::new(x + 3.0, top.top() + 3.0),
                egui::Align2::LEFT_TOP,
                value.to_string(),
                egui::FontId::monospace(10.0),
                MUTED,
            );
        }
    }
    for value in (0..=(form.height() / scale) as u32).step_by(50) {
        let y = form.top() + value as f32 * scale;
        let major = value % 100 == 0;
        painter.line_segment(
            [
                Pos2::new(left.right() - if major { 7.0 } else { 4.0 }, y),
                Pos2::new(left.right(), y),
            ],
            Stroke::new(1.0, BORDER),
        );
        if major {
            painter.text(
                Pos2::new(left.left() + 2.0, y + 3.0),
                egui::Align2::LEFT_TOP,
                value.to_string(),
                egui::FontId::monospace(9.0),
                MUTED,
            );
        }
    }
}

fn snap_to(value: f32, options: &CanvasOptions) -> f32 {
    if options.snap && options.snap_px > 0.0 {
        (value / options.snap_px).round() * options.snap_px
    } else {
        value
    }
}

fn bounded_position(position: Vec2, size: Vec2, parent: Vec2, options: &CanvasOptions) -> Vec2 {
    Vec2::new(
        snap_to(position.x, options).clamp(0.0, (parent.x - size.x).max(0.0)),
        snap_to(position.y, options).clamp(0.0, (parent.y - size.y).max(0.0)),
    )
}

fn dimension(value: Dimension, parent: f32, default: f32) -> f32 {
    match value {
        Dimension::Px(value) => value,
        Dimension::Percent(value) => parent * value / 100.0,
        Dimension::Auto => default,
    }
}

fn node_size(node: &ComponentNode, parent: Vec2) -> Vec2 {
    Vec2::new(
        dimension(node.layout.width, parent.x, 120.0),
        dimension(node.layout.height, parent.y, 44.0),
    )
}

#[allow(clippy::too_many_arguments)]
fn collect_nodes(
    node: &ComponentNode,
    rect: Rect,
    parent: Option<ComponentId>,
    clip: Rect,
    scale: f32,
    preview: Option<&ComponentNode>,
    resolvido: &Resolvido,
    placed: &mut Vec<PlacedNode>,
) {
    if !node.visible {
        return;
    }
    placed.push(PlacedNode {
        id: node.id,
        parent,
        rect,
        clip: clip.intersect(rect),
    });
    let da_frente = aba_do_desenho(node);
    for (ordem, filha) in node.children.iter().enumerate() {
        // O que mora atrás de outra aba não se pinta, não se seleciona e não se arrasta na
        // prancheta — o autor edita a página que vê, que é a página que o app mostra.
        if da_frente.is_some_and(|frente| frente != ordem) {
            continue;
        }
        let child = preview
            .filter(|draft| draft.id == filha.id)
            .unwrap_or(filha);
        // Filho de container flex é do layout, não do `(x, y)` gravado no arquivo; em prévia,
        // todo nó vem da conta do app, porque a âncora também mexe ali. O resto fica na
        // coordenada do desenho — a prancheta continua o documento quando não há nada a rodar.
        // Filho de página de abas também é do layout: a folha ocupa a caixa que o controle dá,
        // não o `(x, y)` de quando ela foi desenhada.
        let do_layout = (resolvido.tudo
            || node.layout.flex
            || node.component_type.is_page_control())
        .then(|| resolvido.rects.get(&child.id))
        .flatten()
        .map(|caixa| {
            Rect::from_min_max(
                resolvido.base + Vec2::new(caixa.x, caixa.y) * scale,
                resolvido.base + Vec2::new(caixa.x + caixa.width, caixa.y + caixa.height) * scale,
            )
        });
        let child_rect = do_layout.unwrap_or_else(|| {
            Rect::from_min_size(
                rect.min + Vec2::new(child.layout.x, child.layout.y) * scale,
                node_size(child, rect.size() / scale) * scale,
            )
        });
        collect_nodes(
            child,
            child_rect,
            Some(node.id),
            clip.intersect(rect),
            scale,
            preview,
            resolvido,
            placed,
        );
    }
}

/// A alça de resize do componente selecionado — o único caso em que arrastar estica em vez
/// de mover. Em prévia a busca nem começa: quem manda no rect é o layout.
fn handle_of<'a>(
    selection: &Selection,
    placed: &'a [PlacedNode],
    press: Pos2,
) -> Option<&'a PlacedNode> {
    selection
        .primary()
        .and_then(|id| placed.iter().find(|p| p.id == id))
        .filter(|p| p.parent.is_some() && resize_handle(p.rect).expand(4.0).contains(press))
}

fn hit_test(placed: &[PlacedNode], pointer: Pos2) -> Option<&PlacedNode> {
    placed.iter().rev().find(|p| p.clip.contains(pointer))
}

/// A caixa que recebe a peça sob o apontador. Varre de cima para baixo — o filho antes do pai —, e
/// respeita o par do Delphi: soltar uma peça sobre uma página de abas a leva para a folha aberta,
/// onde ela aparece, e não para a raiz, onde a caixa do controle a taparia; soltar uma Aba sobre o
/// conteúdo de uma folha a leva até o `PageControl` que a contém. Par que nenhuma dessas caixas
/// aceita fica sem destino — rejeitar aqui é o que faz o retângulo de destino mostrar a verdade.
fn drop_parent<'a>(
    doc: &DesignDocument,
    placed: &'a [PlacedNode],
    pointer: Pos2,
    tipo: &ComponentType,
) -> Option<&'a PlacedNode> {
    for p in placed.iter().rev() {
        if !p.clip.contains(pointer) {
            continue;
        }
        let Some(node) = doc.root.find(p.id) else {
            continue;
        };
        if node.component_type.accepts_children() && node.component_type.aceita_como_filho(tipo) {
            return Some(p);
        }
        if !node.component_type.is_page_control() || tipo.is_tab_page() {
            continue;
        }
        let Some(folha) = aba_do_desenho(node).and_then(|casa| node.children.get(casa)) else {
            continue;
        };
        if let Some(alvo) = placed.iter().find(|caixa| caixa.id == folha.id) {
            return Some(alvo);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn insert_at(
    doc: &mut DesignDocument,
    placed: &[PlacedNode],
    pointer: Pos2,
    scale: f32,
    component_type: &ComponentType,
    selection: &mut Selection,
    history: &mut CommandHistory,
    options: &CanvasOptions,
) {
    let Some(parent) = drop_parent(doc, placed, pointer, component_type) else {
        return;
    };
    // A folha não tem lugar próprio: quem manda na caixa dela é o controle.
    if component_type.is_tab_page() {
        acrescentar_folha(doc, selection, history, parent.id);
        return;
    }
    let Some(def) = all_widget_defs()
        .into_iter()
        .find(|d| &d.component_type == component_type)
    else {
        return;
    };
    let mut node = def.create_node();
    let parent_size = parent.rect.size() / scale;
    let size = Vec2::new(def.default_size.0, def.default_size.1).min(parent_size);
    let position = bounded_position(
        (pointer - parent.rect.min) / scale,
        size,
        parent_size,
        options,
    );
    node.layout.x = position.x;
    node.layout.y = position.y;
    node.layout.width = Dimension::Px(size.x);
    node.layout.height = Dimension::Px(size.y);
    let id = node.id;
    let index = doc.root.find(parent.id).unwrap().children.len();
    history.execute(
        Box::new(AddComponentCommand::new(Some(parent.id), node, index)),
        doc,
    );
    selection.select(id);
}

fn resize_handle(rect: Rect) -> Rect {
    Rect::from_center_size(rect.right_bottom(), Vec2::splat(8.0))
}

/// A alça de prévia fica fora da tela de propósito: dentro dela o aperta pertence a um
/// componente, e as duas coisas não podem brigar pelo mesmo ponto.
fn grip_handle(form: Rect) -> Rect {
    Rect::from_center_size(form.right_bottom() + Vec2::splat(10.0), Vec2::splat(13.0))
}

fn property_text<'a>(node: &'a ComponentNode, key: &str) -> &'a str {
    match node.properties.get(key) {
        Some(PropertyValue::String(text)) => text,
        _ => "",
    }
}

/// A legenda do jeito que o codegen e o runtime a leem: `text` abre e `label` cobre.
/// Ler uma chave só deixa componente mudo na prancheta enquanto o app gerado mostra o
/// texto — foi o `label` do CheckBox do `examples/tela_demo.aether`.
fn legenda(node: &ComponentNode) -> String {
    let label = property_text(node, "label");
    if label.is_empty() {
        property_text(node, "text").to_string()
    } else {
        label.to_string()
    }
}

fn property_number(node: &ComponentNode, key: &str, default: f32) -> f32 {
    match node.properties.get(key) {
        Some(PropertyValue::Number(value)) => *value as f32,
        _ => default,
    }
}

fn property_items(node: &ComponentNode, key: &str) -> Vec<String> {
    match node.properties.get(key) {
        Some(PropertyValue::String(text)) => text.lines().map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// Aparência de um componente já resolvida pela cascata e trazida para a
/// escala do canvas. É o mesmo `ResolvedStyle` que o runtime desenha, então a
/// prancheta e o app executado batem.
struct Look {
    rect: Rect,
    content: Rect,
    radius: f32,
    fill: Color32,
    ink: Color32,
    accent: Color32,
    border: Stroke,
    font: egui::FontId,
    bold: bool,
    shadow: Option<egui::epaint::Shadow>,
}

/// A transparência é aplicada direto no sRGB, como o app mistura. `from_rgba_unmultiplied`
/// e `linear_multiply` fazem a conta em linear, e a prancheta sairia mais clara que a janela.
fn canvas_color(color: &aether_core::Color, opacity: f32) -> Color32 {
    let channel = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(color.r), channel(color.g), channel(color.b))
        .gamma_multiply((color.a * opacity).clamp(0.0, 1.0))
}

fn i8_offset(value: f32) -> i8 {
    value.round().clamp(-127.0, 127.0) as i8
}

impl Look {
    fn new(style: &ResolvedStyle, rect: Rect, scale: f32) -> Self {
        let pad = &style.padding;
        let left = rect.left() + pad.left * scale;
        let top = rect.top() + pad.top * scale;
        let content = Rect::from_min_max(
            egui::pos2(left, top),
            egui::pos2(
                (rect.right() - pad.right * scale).max(left),
                (rect.bottom() - pad.bottom * scale).max(top),
            ),
        );
        let opacity = style.opacity.clamp(0.0, 1.0);
        let blur = style.shadow.blur * scale;
        let shadow = if style.shadow.color.a > 0.001 && (blur > 0.5 || style.shadow.offset_y != 0.0)
        {
            Some(egui::epaint::Shadow {
                offset: [
                    i8_offset(style.shadow.offset_x * scale),
                    i8_offset(style.shadow.offset_y * scale),
                ],
                blur: blur.round().clamp(0.0, 255.0) as u8,
                spread: 0,
                color: canvas_color(&style.shadow.color, opacity),
            })
        } else {
            None
        };
        let border = Stroke::new(
            style.border_width * scale,
            canvas_color(&style.border_color, opacity),
        );
        Self {
            rect,
            content,
            radius: (style.radius * scale).max(0.0),
            fill: canvas_color(&style.background, opacity),
            ink: canvas_color(&style.foreground, opacity),
            accent: canvas_color(&style.accent, opacity),
            border,
            font: egui::FontId::proportional((style.font_size * scale).clamp(5.0, 160.0)),
            bold: style.font_weight.value() >= 600,
            shadow,
        }
    }

    /// Fundo, raio, borda e sombra — na ordem em que o runtime empilha.
    fn paint(&self, painter: &egui::Painter) {
        self.paint_rect(painter, self.rect);
    }

    fn paint_rect(&self, painter: &egui::Painter, rect: Rect) {
        if let Some(shadow) = self.shadow {
            painter.add(shadow.as_shape(rect, self.radius));
        }
        painter.rect_filled(rect, self.radius, self.fill);
        if self.border.width > 0.1 {
            painter.rect_stroke(rect, self.radius, self.border, StrokeKind::Inside);
        }
    }

    /// Círculo com a mesma roupa do retângulo — RadioButton e polegar do Slider.
    fn circle(&self, painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32) {
        painter.circle_filled(center, radius, fill);
        if self.border.width > 0.1 {
            painter.circle_stroke(center, radius, self.border);
        }
    }

    /// O texto em várias linhas, quando a caixa tem altura para duas e ele não cabe numa —
    /// a mesma regra com que o app quebra. `false` quando é texto de uma linha.
    fn paragrafo(&self, painter: &egui::Painter, caixa: Rect, texto: &str) -> bool {
        if caixa.height() < self.font.size * aether_core::ENTRELINHA * 2.0 {
            return false;
        }
        let galley = painter.layout(
            texto.to_string(),
            self.font.clone(),
            self.ink,
            caixa.width(),
        );
        if galley.rows.len() < 2 {
            return false;
        }
        if self.bold {
            painter.galley(caixa.min + Vec2::new(0.35, 0.35), galley.clone(), self.ink);
        }
        painter.galley(caixa.min, galley, self.ink);
        true
    }

    fn text(&self, painter: &egui::Painter, pos: Pos2, align: egui::Align2, text: &str) {
        self.text_with(painter, pos, align, text, self.ink);
    }

    fn text_with(
        &self,
        painter: &egui::Painter,
        pos: Pos2,
        align: egui::Align2,
        text: &str,
        color: Color32,
    ) {
        painter.text(pos, align, text, self.font.clone(), color);
        if self.bold {
            // egui não tem negrito na fonte padrão: o deslocamento sub-pixel
            // engrossa o traço, como o `Weight` faz no runtime.
            painter.text(
                pos + Vec2::new(0.35, 0.35),
                align,
                text,
                self.font.clone(),
                color,
            );
        }
    }
}

/// É esta a aba que está na frente do controle?
fn aba_da_frente_do_desenho(da_frente: Option<usize>, ordem: usize) -> bool {
    da_frente == Some(ordem)
}

/// Uma aba da tira: o fundo da página para quem está na frente, o tom secundário para as outras,
/// a borda e a legenda centrada na altura da tira. A mesma ordem e os mesmos tons do `scene` da GPU.
fn desenha_aba(
    painter: &egui::Painter,
    look: &Look,
    rect: Rect,
    na_frente: bool,
    rótulo: &str,
    tira: f32,
) {
    let tinta = if na_frente {
        look.ink
    } else {
        look.ink.gamma_multiply(FAINT)
    };
    let fundo = if na_frente {
        look.fill
    } else {
        look.fill.gamma_multiply(FAINT)
    };
    painter.rect_filled(rect, look.radius, fundo);
    painter.rect_stroke(rect, look.radius, look.border, StrokeKind::Inside);
    if !rótulo.is_empty() {
        look.text_with(
            painter,
            Pos2::new(rect.center().x, rect.top() + tira / 2.0),
            egui::Align2::CENTER_CENTER,
            rótulo,
            tinta,
        );
    }
}

fn draw_widget(
    painter: &egui::Painter,
    node: &ComponentNode,
    rect: Rect,
    scale: f32,
    resolved: &ResolvedStyle,
) {
    let painter = painter.with_clip_rect(rect.expand(64.0));
    let look = Look::new(resolved, rect, scale);
    let content = look.content;
    match node.component_type {
        ComponentType::Container => look.paint(&painter),
        ComponentType::Text => {
            look.paint(&painter);
            let texto = legenda(node);
            if !look.paragrafo(&painter, content, &texto) {
                look.text(
                    &painter,
                    content.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &texto,
                );
            }
        }
        ComponentType::Button => {
            look.paint(&painter);
            look.text(
                &painter,
                content.center(),
                egui::Align2::CENTER_CENTER,
                &legenda(node),
            );
        }
        ComponentType::TextInput => {
            look.paint(&painter);
            let text = legenda(node);
            if text.is_empty() {
                look.text_with(
                    &painter,
                    content.left_center(),
                    egui::Align2::LEFT_CENTER,
                    property_text(node, "placeholder"),
                    look.ink.gamma_multiply(FAINT),
                );
            } else {
                look.text(
                    &painter,
                    content.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &text,
                );
            }
        }
        ComponentType::CheckBox | ComponentType::RadioButton => {
            let side = rect.height().clamp(10.0 * scale, 18.0 * scale);
            let marker = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - side / 2.0),
                egui::vec2(side, side),
            );
            let checked = node.properties.get("checked") == Some(&PropertyValue::Boolean(true));
            if matches!(node.component_type, ComponentType::CheckBox) {
                look.paint_rect(&painter, marker);
                if checked {
                    let inset = (side * 0.28).max(2.0);
                    painter.rect_filled(marker.shrink(inset), (inset * 0.5).min(3.0), look.accent);
                }
            } else {
                look.circle(&painter, marker.center(), side / 2.0, look.fill);
                if checked {
                    painter.circle_filled(marker.center(), side * 0.22, look.accent);
                }
            }
            look.text(
                &painter,
                egui::pos2(
                    rect.left() + side + (resolved.padding.left + 8.0) * scale,
                    rect.center().y,
                ),
                egui::Align2::LEFT_CENTER,
                &legenda(node),
            );
        }
        ComponentType::Switch => {
            // As mesmas medidas do app.
            let height = rect.height().clamp(14.0 * scale, 24.0 * scale);
            let track = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - height / 2.0),
                Vec2::new(height * 1.8, height),
            );
            let checked = node.properties.get("checked") == Some(&PropertyValue::Boolean(true));
            let fill = if checked {
                look.accent
            } else {
                look.border.color
            };
            painter.rect_filled(track, height / 2.0, fill);
            let x = if checked {
                track.right() - height / 2.0
            } else {
                track.left() + height / 2.0
            };
            let knob = Pos2::new(x, track.center().y);
            look.circle(&painter, knob, height / 2.0 - 2.0 * scale, look.fill);
            look.text(
                &painter,
                egui::pos2(track.right() + 10.0 * scale, rect.center().y),
                egui::Align2::LEFT_CENTER,
                &legenda(node),
            );
        }
        ComponentType::ComboBox => {
            look.paint(&painter);
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0)
                .clamp(0.0, items.len().saturating_sub(1) as f32)
                as usize;
            look.text(
                &painter,
                content.left_center(),
                egui::Align2::LEFT_CENTER,
                items.get(selected).map(String::as_str).unwrap_or(""),
            );
            let arrow = rect.right() - 14.0 * scale;
            let half = 4.5 * scale;
            painter.add(egui::Shape::closed_line(
                vec![
                    egui::pos2(arrow - half, rect.center().y - half * 0.5),
                    egui::pos2(arrow + half, rect.center().y - half * 0.5),
                    egui::pos2(arrow, rect.center().y + half * 0.6),
                ],
                Stroke::new(1.5, look.ink.gamma_multiply(FAINT)),
            ));
        }
        ComponentType::Memo => {
            look.paint(&painter);
            let galley = painter.layout(
                legenda(node),
                look.font.clone(),
                look.ink,
                content.width().max(0.0),
            );
            painter.galley(content.min, galley, Color32::WHITE);
        }
        ComponentType::ListView => {
            look.paint(&painter);
            let items = property_items(node, "items");
            let selected = property_number(node, "selected", 0.0) as usize;
            let row_height = 22.0 * scale;
            for (index, item) in items.iter().enumerate() {
                let row = Rect::from_min_size(
                    egui::pos2(content.left(), content.top() + index as f32 * row_height),
                    Vec2::new(content.width(), row_height.min(content.height())),
                );
                if row.top() >= content.bottom() {
                    break;
                }
                if index == selected {
                    painter.rect_filled(row, 0.0, look.accent.gamma_multiply(TINT));
                }
                look.text(
                    &painter,
                    row.left_center() + Vec2::new(4.0 * scale, 0.0),
                    egui::Align2::LEFT_CENTER,
                    item,
                );
            }
        }
        ComponentType::GroupBox => {
            look.paint(&painter);
            let caption = property_text(node, "caption");
            if !caption.is_empty() {
                let galley =
                    painter.layout_no_wrap(caption.to_string(), look.font.clone(), look.ink);
                let padding = 4.0 * scale;
                let patch = Rect::from_min_size(
                    egui::pos2(
                        rect.left() + (resolved.padding.left + 6.0) * scale,
                        rect.top(),
                    ),
                    egui::vec2(
                        galley.size().x + padding * 2.0,
                        galley.size().y + 4.0 * scale,
                    ),
                );
                painter.rect_filled(patch, 0.0, look.fill);
                painter.galley(
                    patch.min + Vec2::new(padding, 2.0 * scale),
                    galley,
                    Color32::WHITE,
                );
            }
        }
        // A folha não desenha nada: quem pinta a caixa e a tira é o `PageControl`, e o retângulo
        // dela é onde o layout já pôs o conteúdo — o mesmo que a app pinta.
        ComponentType::TabPage => {}
        ComponentType::PageControl => {
            let da_frente = aba_do_desenho(node);
            let borda = look.border.width.max(scale);
            let rótulos: Vec<String> = node
                .children
                .iter()
                .map(|aba| property_text(aba, "caption").to_string())
                .collect();
            let (dy, largura, altura) =
                aether_core::caixa_da_pagina(rect.width(), rect.height(), borda, scale);
            let topo = rect.min + Vec2::new(borda, dy);
            let pagina = Rect::from_min_max(
                topo,
                egui::pos2(
                    topo.x + largura,
                    (topo.y + altura).min(rect.bottom() - borda),
                ),
            );
            let tira = aether_core::ABA_ALTURA * scale;
            let mut x = rect.left();
            let abas: Vec<(Rect, &str)> =
                aether_core::larguras_das_abas(&rótulos, rect.width() / scale.max(f32::EPSILON))
                    .into_iter()
                    .zip(rótulos.iter().map(String::as_str))
                    .map(|(largura, rótulo)| {
                        // Uma borda além da tira: é o que faz a aba da frente emendar no fundo da página em
                        // vez de parar na linha dela.
                        let folha = Rect::from_min_size(
                            Pos2::new(x, rect.top()),
                            Vec2::new(largura * scale, tira + borda),
                        );
                        x += largura * scale;
                        (folha, rótulo)
                    })
                    .collect();
            // As de trás primeiro: a caixa da página corta pelo pé o que não está na frente.
            for (ordem, (aba, rótulo)) in abas.iter().enumerate() {
                if aba_da_frente_do_desenho(da_frente, ordem) {
                    continue;
                }
                desenha_aba(&painter, &look, *aba, false, rótulo, tira);
            }
            painter.rect_filled(pagina, 0.0, look.fill);
            painter.rect_stroke(pagina, 0.0, look.border, StrokeKind::Inside);
            for (ordem, (aba, rótulo)) in abas.iter().enumerate() {
                if aba_da_frente_do_desenho(da_frente, ordem) {
                    desenha_aba(&painter, &look, *aba, true, rótulo, tira);
                }
            }
        }
        ComponentType::ProgressBar => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            look.paint(&painter);
            painter.rect_filled(
                Rect::from_min_max(rect.min, rect.min + rect.size() * fraction),
                look.radius,
                look.accent,
            );
        }
        ComponentType::Slider => {
            let min = property_number(node, "min", 0.0);
            let max = property_number(node, "max", 100.0).max(min + 1.0);
            let position = property_number(node, "position", 0.0).clamp(min, max);
            let fraction = (position - min) / (max - min);
            let track = (4.0 * scale).max(2.0);
            let rail = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - track / 2.0),
                Vec2::new(rect.width(), track),
            );
            painter.rect_filled(rail, track / 2.0, look.border.color);
            painter.rect_filled(
                Rect::from_min_max(
                    rail.min,
                    Pos2::new(rail.left() + rail.width() * fraction, rail.bottom()),
                ),
                track / 2.0,
                look.accent,
            );
            let thumb = Pos2::new(rect.left() + rect.width() * fraction, rect.center().y);
            look.circle(&painter, thumb, (7.0 * scale).max(5.0), look.accent);
        }
        ComponentType::Image => {
            look.paint(&painter);
            let width = rect.width() * 0.6;
            let height = rect.height() * 0.5;
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(
                        rect.center().x - width / 2.0,
                        rect.center().y + height / 2.0,
                    ),
                    egui::pos2(
                        rect.center().x - width * 0.1,
                        rect.center().y - height * 0.2,
                    ),
                    egui::pos2(
                        rect.center().x + width * 0.15,
                        rect.center().y + height * 0.1,
                    ),
                    egui::pos2(
                        rect.center().x + width / 2.0,
                        rect.center().y + height / 2.0,
                    ),
                ],
                Stroke::new(1.5, look.ink.gamma_multiply(FAINT)),
            ));
            painter.circle_filled(
                egui::pos2(
                    rect.center().x + width * 0.28,
                    rect.center().y - height * 0.3,
                ),
                rect.width() * 0.06,
                look.ink.gamma_multiply(FAINT),
            );
        }
        _ => {
            look.paint(&painter);
            look.text(
                &painter,
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Preview não disponível",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{Color, Edges, FontWeight, Shadow};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn look_do_canvas_segue_o_estilo_resolvido() {
        let style = ResolvedStyle {
            radius: 12.0,
            padding: Edges::all(8.0),
            background: Color::rgb(1.0, 0.0, 0.0),
            opacity: 0.5,
            font_weight: FontWeight::Bold,
            ..Default::default()
        };
        let look = Look::new(
            &style,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 100.0)),
            0.5,
        );
        assert_eq!(look.radius, 6.0);
        assert_eq!(look.content.min, egui::pos2(4.0, 4.0));
        assert_eq!(look.content.max, egui::pos2(196.0, 96.0));
        assert_eq!(look.fill, Color32::from_rgba_premultiplied(128, 0, 0, 128));
        assert_eq!(look.font.size, 8.0);
        assert!(look.bold);
    }

    /// Sobre branco, a prancheta tem de dar o pixel que o app dá: `#2563EB` a 24% é
    /// `#CBDAFA` (o teste do runtime confere o mesmo número na GPU).
    #[test]
    fn a_transparencia_da_prancheta_mistura_como_o_app() {
        let azul = Color::from_hex("#2563EB").expect("hex");
        let pintado = canvas_color(&azul, 0.24);
        let sobre_branco =
            [pintado.r(), pintado.g(), pintado.b()].map(|canal| canal + (255 - pintado.a()));
        for (canal, esperado) in sobre_branco.into_iter().zip([0xCB_u8, 0xDA, 0xFA]) {
            assert!(canal.abs_diff(esperado) <= 1, "{sobre_branco:?}");
        }
    }

    #[test]
    fn sombra_do_preview_so_com_estilo_sombreado() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
        assert!(
            Look::new(&ResolvedStyle::default(), rect, 1.0)
                .shadow
                .is_none()
        );
        let style = ResolvedStyle {
            shadow: Shadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 12.0,
                color: Color::rgba(0.0, 0.0, 0.0, 0.25),
            },
            ..Default::default()
        };
        let shadow = Look::new(&style, rect, 1.0).shadow.expect("sombra");
        assert_eq!(shadow.offset, [0, 4]);
        assert_eq!(shadow.blur, 12);
    }

    #[test]
    fn padding_grande_nao_inverte_o_retangulo_de_conteudo() {
        let style = ResolvedStyle {
            padding: Edges::all(60.0),
            ..Default::default()
        };
        let look = Look::new(
            &style,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(40.0, 30.0)),
            1.0,
        );
        assert!(look.content.min.x <= look.content.max.x);
        assert!(look.content.min.y <= look.content.max.y);
    }

    fn placed(doc: &DesignDocument) -> Vec<PlacedNode> {
        placed_na(doc, &HashMap::new(), false)
    }

    /// `rects` são os rect do app em coordenadas de design — o que a prévia põe no lugar da
    /// coordenada do arquivo. `tudo` é o modo prévia, onde até quem não é item de flex obedece.
    fn placed_na(
        doc: &DesignDocument,
        rects: &HashMap<ComponentId, BoxF>,
        tudo: bool,
    ) -> Vec<PlacedNode> {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0));
        let resolvido = Resolvido {
            base: rect.min,
            rects,
            tudo,
        };
        let mut placed = Vec::new();
        collect_nodes(
            &doc.root,
            rect,
            None,
            rect,
            1.0,
            None,
            &resolvido,
            &mut placed,
        );
        placed
    }

    /// (container flex com um filho, id do filho)
    fn doc_flex() -> (DesignDocument, ComponentId) {
        let mut doc = DesignDocument::default();
        let mut caixa = all_widget_defs()[0].create_node();
        caixa.layout.flex = true;
        caixa.layout.x = 24.0;
        caixa.layout.y = 32.0;
        let mut filho = all_widget_defs()[2].create_node();
        filho.layout.x = 200.0;
        filho.layout.y = 400.0;
        let id = filho.id;
        caixa.children.push(filho);
        doc.root.children.push(caixa);
        (doc, id)
    }

    fn rect_de(placed: &[PlacedNode], id: ComponentId) -> Rect {
        placed.iter().find(|p| p.id == id).unwrap().rect
    }

    /// É isto que a fase veio buscar: filho de container flex se desenha onde o layout põe,
    /// não no `(x, y)` que o arquivo guarda. Sem o mapa, o autor só via o selo.
    #[test]
    fn o_filho_de_container_flex_e_desenhado_pelo_layout() {
        let (doc, id) = doc_flex();
        let mapa = HashMap::from([(id, BoxF::new(24.0, 92.0, 312.0, 44.0))]);
        assert_eq!(
            rect_de(&placed_na(&doc, &mapa, false), id),
            Rect::from_min_size(Pos2::new(24.0, 92.0), Vec2::new(312.0, 44.0))
        );
        // Sem a conta do layout o desenho antigo volta — a prancheta não muda sozinha.
        assert_eq!(
            rect_de(&placed(&doc), id),
            Rect::from_min_size(Pos2::new(224.0, 432.0), Vec2::new(180.0, 32.0))
        );
    }

    /// Em prévia o mapa manda em todo nó: é assim que uma âncora esticada aparece na
    /// prancheta enquanto se arrasta o canto, sem o autor ligar flex em nada.
    #[test]
    fn a_previa_tira_todos_os_no_da_coordenada_do_desenho() {
        let mut doc = DesignDocument::default();
        let mut botao = all_widget_defs()[2].create_node();
        botao.layout.x = 20.0;
        botao.layout.y = 30.0;
        botao.anchors = aether_core::Anchors {
            left: true,
            top: false,
            right: true,
            bottom: true,
        };
        let id = botao.id;
        doc.root.children.push(botao);
        assert_eq!(rect_de(&placed(&doc), id).min, Pos2::new(20.0, 30.0));
        let mapa = HashMap::from([(id, BoxF::new(20.0, 560.0, 320.0, 40.0))]);
        assert_eq!(
            rect_de(&placed_na(&doc, &mapa, true), id),
            Rect::from_min_size(Pos2::new(20.0, 560.0), Vec2::new(320.0, 40.0))
        );
        // A mesma conta sem o modo prévia não entra em nó que não é item de flex.
        assert_eq!(
            rect_de(&placed_na(&doc, &mapa, false), id).min,
            Pos2::new(20.0, 30.0)
        );
    }

    /// A alça do canto só aparece onde há o que ver, e o selo de flex só onde ele existe.
    #[test]
    fn a_alca_so_aparece_onde_a_tela_reage_a_janela() {
        let doc = DesignDocument::default();
        assert!(!reage_a_janela(&doc.root));
        assert!(!tem_flex(&doc.root));
        let (flex, _) = doc_flex();
        assert!(reage_a_janela(&flex.root));
        assert!(tem_flex(&flex.root));
        // Âncora em neto conta: é a janela que estica aquilo, e a alça tem que existir.
        let mut doc = DesignDocument::default();
        let mut caixa = all_widget_defs()[0].create_node();
        let mut fundo = all_widget_defs()[1].create_node();
        fundo.anchors = aether_core::Anchors {
            bottom: true,
            ..Default::default()
        };
        caixa.children.push(fundo);
        doc.root.children.push(caixa);
        assert!(reage_a_janela(&doc.root));
        assert!(!tem_flex(&doc.root));
    }

    #[test]
    fn nested_hit_test_uses_absolute_bounds_and_topmost_sibling() {
        let mut doc = DesignDocument::default();
        let mut container = all_widget_defs()[0].create_node();
        container.layout.x = 24.0;
        container.layout.y = 32.0;
        let mut button = all_widget_defs()[2].create_node();
        button.layout.x = 16.0;
        button.layout.y = 24.0;
        let button_id = button.id;
        container.children.push(button);
        doc.root.children.push(container);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(48.0, 64.0)).unwrap().id,
            button_id
        );
        let mut sibling = all_widget_defs()[1].create_node();
        sibling.layout.x = 40.0;
        sibling.layout.y = 56.0;
        let sibling_id = sibling.id;
        doc.root.children.push(sibling);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(48.0, 64.0)).unwrap().id,
            sibling_id
        );
    }

    #[test]
    fn drop_into_container_is_bounded_and_undoable() {
        let mut doc = DesignDocument::default();
        doc.root.children.push(all_widget_defs()[0].create_node());
        let mut history = CommandHistory::new();
        let mut selection = Selection::new();
        let options = CanvasOptions::default();
        insert_at(
            &mut doc,
            &placed(&DesignDocument::default()),
            Pos2::new(-10.0, -10.0),
            1.0,
            &ComponentType::Button,
            &mut selection,
            &mut history,
            &options,
        );
        assert_eq!(history.undo_count(), 0);
        let nodes = placed(&doc);
        insert_at(
            &mut doc,
            &nodes,
            Pos2::new(230.0, 150.0),
            1.0,
            &ComponentType::Button,
            &mut selection,
            &mut history,
            &options,
        );
        let button = &doc.root.children[0].children[0];
        assert_eq!(button.layout.x, 120.0);
        assert_eq!(button.layout.y, 116.0);
        assert_eq!(selection.primary(), Some(button.id));
        assert!(history.undo(&mut doc));
        assert!(doc.root.children[0].children.is_empty());
        assert!(history.redo(&mut doc));
        assert_eq!(doc.root.children[0].children.len(), 1);
    }

    #[test]
    fn snap_respects_options_and_can_be_disabled() {
        let snapped = CanvasOptions::default();
        assert_eq!(snap_to(13.0, &snapped), 16.0);
        let coarse = CanvasOptions {
            snap_px: 24.0,
            ..Default::default()
        };
        assert_eq!(snap_to(35.0, &coarse), 24.0);
        let off = CanvasOptions {
            snap: false,
            ..Default::default()
        };
        assert_eq!(snap_to(13.0, &off), 13.0);
        let position = bounded_position(
            Vec2::new(13.4, 20.2),
            Vec2::new(40.0, 20.0),
            Vec2::new(360.0, 640.0),
            &off,
        );
        assert_eq!(position, Vec2::new(13.4, 20.2));
    }

    /// A prancheta numera pela conta do design model. Amarrar os dois aqui é o que impede o
    /// IDE de pintar um "Tab 2" que o app nunca foca — o caso que a cópia local errava era o
    /// componente invisível, que sai da ordem mas continuava numerado.
    #[test]
    fn as_casas_do_tab_na_prancheta_sao_as_do_teclado_do_app() {
        let mut raiz = ComponentNode::new(ComponentType::Container).with_name("Forma");
        for (i, kind) in [
            ComponentType::Button,
            ComponentType::CheckBox,
            ComponentType::RadioButton,
            ComponentType::Switch,
            ComponentType::TextInput,
            ComponentType::ComboBox,
            ComponentType::ListView,
            ComponentType::Slider,
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                aether_core::focavel_por_tab(&kind),
                "{kind:?} deve receber foco"
            );
            let mut filho = ComponentNode::new(kind).with_name(&format!("c{i}"));
            filho.layout.y = 20.0 + i as f32 * 30.0;
            raiz = raiz.with_child(filho);
        }
        for kind in [
            ComponentType::Text,
            ComponentType::Container,
            ComponentType::Memo,
            ComponentType::Image,
            ComponentType::GroupBox,
            ComponentType::ScrollView,
            ComponentType::ProgressBar,
        ] {
            assert!(
                !aether_core::focavel_por_tab(&kind),
                "{kind:?} não recebe foco"
            );
            raiz = raiz.with_child(ComponentNode::new(kind).with_name("nao_focavel"));
        }

        let casas = casas_de_tab(&raiz);
        assert_eq!(casas.len(), 8, "só os focáveis têm casa");
        let ordem = ordem_de_tab(&raiz);
        for (i, id) in ordem.iter().enumerate() {
            assert_eq!(casas.get(id), Some(&(i + 1)), "casa {i}");
        }
        let apagado = raiz
            .children
            .iter_mut()
            .find(|n| n.component_type == ComponentType::Button)
            .unwrap();
        apagado.visible = false;
        assert_eq!(
            casas_de_tab(&raiz).len(),
            7,
            "o que não aparece na tela não recebe Tab"
        );
    }

    /// O número pintado é o do autor: um botão desenhado por último e escrito na casa zero
    /// recebe o `Tab 1` da prancheta, e os demais descem — a prancheta não tem conta própria.
    #[test]
    fn a_prancheta_numero_pelo_tab_order_escrito() {
        let mut ultimo = ComponentNode::new(ComponentType::Button).with_name("Cancelar");
        ultimo.layout.tab_order = Some(0);
        let raiz = ComponentNode::new(ComponentType::Container)
            .with_name("Forma")
            .with_child(ComponentNode::new(ComponentType::Button).with_name("Salvar"))
            .with_child(ComponentNode::new(ComponentType::TextInput).with_name("Campo"))
            .with_child(ultimo);
        let ordem: Vec<&str> = ordem_de_tab(&raiz)
            .iter()
            .filter_map(|id| raiz.find(*id))
            .map(|n| n.name.as_deref().unwrap_or_default())
            .collect();
        assert_eq!(ordem, vec!["Cancelar", "Salvar", "Campo"]);
        let casas = casas_de_tab(&raiz);
        assert_eq!(
            casas.get(&raiz.children[2].id),
            Some(&1),
            "quem escreveu zero leva o Tab 1"
        );
        assert_eq!(casas.get(&raiz.children[0].id), Some(&2));
    }

    #[test]
    fn invisible_and_clipped_children_do_not_capture_pointer() {
        let mut doc = DesignDocument::default();
        let mut container = all_widget_defs()[0].create_node();
        let mut child = all_widget_defs()[2].create_node();
        child.layout.x = 230.0;
        container.children.push(child);
        doc.root.children.push(container);
        assert_eq!(
            hit_test(&placed(&doc), Pos2::new(260.0, 20.0)).unwrap().id,
            doc.root.id
        );
        doc.root.children[0].visible = false;
        assert_eq!(placed(&doc).len(), 1);
    }

    /// O que foi pintado como letra, num stringão só para procurar frase.
    fn letra_pintada(forma: &egui::Shape, fora: &mut String) {
        match forma {
            egui::Shape::Text(t) => {
                fora.push_str(t.galley.text());
                fora.push('\n');
            }
            egui::Shape::Vec(lista) => {
                for s in lista {
                    letra_pintada(s, fora);
                }
            }
            _ => {}
        }
    }

    struct Previa<'a> {
        node: &'a ComponentNode,
    }

    impl egui::Widget for Previa<'_> {
        fn ui(self, ui: &mut Ui) -> egui::Response {
            let (caixa, resposta) = ui.allocate_exact_size(Vec2::new(200.0, 28.0), Sense::hover());
            draw_widget(
                ui.painter(),
                self.node,
                caixa,
                1.0,
                &ResolvedStyle::default(),
            );
            resposta
        }
    }

    #[test]
    fn a_prancheta_pinta_a_legenda_de_qualquer_das_duas_chaves() {
        // O codegen e o runtime leem `text` e `label` (label vence); a prévia lia uma
        // chave por tipo, então o CheckBox de `label` do exemplo saía mudo na prancheta
        // enquanto o app gerado mostrava a frase.
        let caixa = ComponentNode::new(ComponentType::CheckBox)
            .with_name("Aceito")
            .with_property("label", PropertyValue::String("Aceito os termos".into()));
        let botao = ComponentNode::new(ComponentType::Button)
            .with_name("Entrar")
            .with_property("text", PropertyValue::String("Entrar já".into()));
        let radio = ComponentNode::new(ComponentType::RadioButton)
            .with_name("Pagamento")
            .with_property("text", PropertyValue::String("Cartão".into()))
            .with_property("label", PropertyValue::String("Pix".into()));
        let rotulo = ComponentNode::new(ComponentType::Text)
            .with_name("Titulo")
            .with_property("label", PropertyValue::String("Bem-vindo".into()));
        let campo = ComponentNode::new(ComponentType::TextInput)
            .with_name("Nome")
            .with_property("label", PropertyValue::String("Maria".into()))
            .with_property("placeholder", PropertyValue::String("digite".into()));
        let ctx = egui::Context::default();
        let mut pintado = String::new();
        for _ in 0..3 {
            // O primeiro quadro de um Context novo não pinta letra nenhuma: as fontes
            // ainda não estão montadas.
            let saida = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("previa_legenda")).show(ctx, |ui| {
                    ui.add(Previa { node: &caixa });
                    ui.add(Previa { node: &botao });
                    ui.add(Previa { node: &radio });
                    ui.add(Previa { node: &rotulo });
                    ui.add(Previa { node: &campo });
                });
            });
            pintado.clear();
            for forma in &saida.shapes {
                letra_pintada(&forma.shape, &mut pintado);
            }
        }
        assert!(
            pintado.contains("Aceito os termos"),
            "a prancheta não pintou o `label` do CheckBox: {pintado:?}"
        );
        assert!(
            pintado.contains("Entrar já"),
            "a prancheta não pintou o `text` do Button: {pintado:?}"
        );
        assert!(
            pintado.contains("Pix") && !pintado.contains("Cartão"),
            "`label` não cobriu o `text` na prévia, ao contrário do app: {pintado:?}"
        );
        assert!(
            pintado.contains("Bem-vindo"),
            "a prancheta não pintou o `label` do Texto: {pintado:?}"
        );
        assert!(
            pintado.contains("Maria") && !pintado.contains("digite"),
            "o campo tinha `label` e a prévia mostrou o placeholder no lugar: {pintado:?}"
        );
    }

    // ── o arrasto da alça, conferido pelo caminho do ponteiro ─────────────────────────
    //
    // Os eventos entram pelo `RawInput` do próprio egui, dentro do processo do teste: é a conta
    // de layout do canvas que se confere aqui, nada toca o teclado ou o mouse da máquina.
    //
    // Geometria num quadro de 1200 × 1000, zoom 1 e snap 8:
    //   tela 360 × 640 → form = (420, 64)-(780, 704) → alça no centro (790, 714);
    //   arrastar (+64, +64) dá prévia 424 × 704, que re-centra o form para (388, 64).

    const QUADRO: Vec2 = Vec2::new(1200.0, 1000.0);
    const ALCA: Pos2 = Pos2::new(790.0, 714.0);
    /// Centro do botão ancorado no tamanho do arquivo: form (420, 64) + (40, 400), 180 × 32.
    const BOTAO: Pos2 = Pos2::new(500.0, 480.0);
    /// O mesmo botão com a tela em prévia 424 × 704: form (388, 64) + (104, 400).
    const BOTAO_NA_PREVIA: Pos2 = Pos2::new(540.0, 480.0);

    fn mover(para: Pos2) -> egui::Event {
        egui::Event::PointerMoved(para)
    }

    fn aperta(em: Pos2) -> egui::Event {
        egui::Event::PointerButton {
            pos: em,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn solta(em: Pos2) -> egui::Event {
        egui::Event::PointerButton {
            pos: em,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Tela de 360 × 640 com um único botão ancorado embaixo à direita: `reage_a_janela` é
    /// verdadeiro, `tem_flex` não, e o rect dele fica onde o arquivo gravou.
    fn doc_ancorado() -> DesignDocument {
        let mut doc = DesignDocument::default();
        let mut botao = all_widget_defs()[2].create_node();
        botao.layout.x = 40.0;
        botao.layout.y = 400.0;
        botao.anchors = aether_core::Anchors {
            right: true,
            bottom: true,
            ..Default::default()
        };
        doc.root.children.push(botao);
        doc
    }

    /// A prancheta viva, com o que ela pediu de conta do app em cada quadro e o mapa que devolve.
    struct Prancheta {
        ctx: egui::Context,
        canvas: DesignerCanvas,
        doc: DesignDocument,
        selection: Selection,
        history: CommandHistory,
        pedidas: Rc<RefCell<Vec<Vec2>>>,
        rects: RefCell<HashMap<ComponentId, BoxF>>,
        /// O relógio que o egui vê: cada quadro soma 20 ms. `dupla` ainda adianta um segundo
        /// antes dos dois apertos — o `is_double` do egui exige contagem exatamente dois, e sem o
        /// salto o aperto anterior conta junto e a sequência vira tripla.
        tempo: f64,
        /// O que o último quadro pintou — é onde um teste acha o botão de um menu aberto.
        pintado: Vec<egui::epaint::ClippedShape>,
    }

    impl Prancheta {
        fn nova() -> Self {
            let mut canvas = DesignerCanvas::new();
            canvas.zoom = 1.0;
            Self {
                ctx: egui::Context::default(),
                canvas,
                doc: doc_ancorado(),
                selection: Selection::new(),
                history: CommandHistory::new(),
                pedidas: Rc::new(RefCell::new(Vec::new())),
                rects: RefCell::new(HashMap::new()),
                tempo: 10.0,
                pintado: Vec::new(),
            }
        }

        /// Um quadro da prancheta com estes eventos, na ordem em que o egui os veria. O mapa vem
        /// vazio de propósito nos testes de arrasto: aqui se prova *quando* e *com que tamanho* a
        /// prancheta pede a conta, não o resultado dela — isso é tarefa dos testes de `layout`.
        fn quadro(&mut self, eventos: impl IntoIterator<Item = egui::Event>) {
            self.tempo += 0.02;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, QUADRO)),
                time: Some(self.tempo),
                events: eventos.into_iter().collect(),
                ..Default::default()
            };
            let Self {
                ctx,
                canvas,
                doc,
                selection,
                history,
                pedidas,
                rects,
                tempo: _,
                pintado,
            } = self;
            let tela = {
                let pedidas = pedidas.clone();
                move |forma: Vec2| {
                    pedidas.borrow_mut().push(forma);
                    rects.borrow().clone()
                }
            };
            let saida = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        canvas.draw(
                            ui,
                            doc,
                            selection,
                            history,
                            &CanvasOptions::default(),
                            &tela,
                        );
                    });
            });
            *pintado = saida.shapes;
        }

        /// O centro do texto pintado no último quadro.
        fn onde_esta(&self, texto: &str) -> Option<Pos2> {
            fn procura(forma: &egui::Shape, texto: &str) -> Option<Pos2> {
                match forma {
                    egui::Shape::Text(t) if t.galley.text() == texto => {
                        Some(t.pos + t.galley.rect.center().to_vec2())
                    }
                    egui::Shape::Vec(formas) => formas.iter().find_map(|f| procura(f, texto)),
                    _ => None,
                }
            }
            self.pintado.iter().find_map(|c| procura(&c.shape, texto))
        }

        /// Clique direito em `em` e, no menu que abrir, clique em `item`.
        fn pelo_menu(&mut self, em: Pos2, item: &str) {
            let direito = |pressed| egui::Event::PointerButton {
                pos: em,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            };
            self.quadro([mover(em)]);
            self.quadro([direito(true)]);
            self.quadro([direito(false)]);
            self.quadro([]);
            self.quadro([]);
            let alvo = self
                .onde_esta(item)
                .unwrap_or_else(|| panic!("o menu não mostrou «{item}»"));
            self.quadro([mover(alvo)]);
            self.quadro([aperta(alvo)]);
            self.quadro([solta(alvo)]);
            self.quadro([]);
        }

        /// Põe a tela em prévia 424 × 704 arrastando a alça do canto (+64, +64) a partir dela.
        fn arrastar_alca(&mut self) {
            self.quadro([mover(ALCA)]);
            self.quadro([aperta(ALCA)]);
            self.quadro([mover(ALCA + Vec2::splat(64.0))]);
            self.quadro([solta(ALCA + Vec2::splat(64.0))]);
        }

        /// O gesto da paleta: um componente arrastado de fora e solto em `em`, com o payload
        /// entrando pela API de drag-and-drop do próprio egui.
        fn soltar_na_prancheta(&mut self, tipo: ComponentType, em: Pos2) {
            self.quadro([mover(em), aperta(em)]);
            egui::DragAndDrop::set_payload(&self.ctx, tipo);
            let para = em + Vec2::new(16.0, 0.0);
            self.quadro([mover(para), solta(para)]);
        }

        /// Um aperto: o `clicked()` do egui só nasce quando a pressão e a soltura caem em
        /// quadros diferentes — no mesmo quadro o área vê só a soltura.
        fn clicar(&mut self, em: Pos2) {
            self.quadro([mover(em)]);
            self.quadro([aperta(em)]);
            self.quadro([solta(em)]);
        }

        /// Arrasta a folha da casa `de` até a casa `para` da tira, em quatro quadros: o egui só vê
        /// o arrasto quando o movimento cai em outro quadro que a pressão.
        fn arrastar_aba(&mut self, de: Pos2, para: Pos2) {
            self.quadro([mover(de)]);
            self.quadro([aperta(de)]);
            self.quadro([mover(para)]);
            self.quadro([solta(para)]);
        }

        /// Dois apertas seguidos no mesmo ponto — o caminho do "abrir o código" do Delphi.
        fn dupla(&mut self, em: Pos2) {
            self.tempo += 1.0;
            self.quadro([mover(em)]);
            self.quadro([aperta(em)]);
            self.quadro([solta(em)]);
            self.quadro([aperta(em)]);
            self.quadro([solta(em)]);
        }

        fn x_do_botao(&self) -> f32 {
            self.doc.root.children[0].layout.x
        }
    }

    #[test]
    fn arrastar_a_alca_do_canto_poe_a_prancheta_na_janela_nova() {
        let mut p = Prancheta::nova();
        p.quadro([mover(ALCA)]);
        p.quadro([aperta(ALCA)]);
        assert!(
            p.pedidas.borrow().is_empty(),
            "tela ancorada no tamanho do arquivo não tem conta a fazer"
        );
        p.quadro([mover(ALCA + Vec2::splat(64.0))]);
        p.quadro([mover(ALCA + Vec2::splat(64.0))]);
        let nova = Vec2::new(424.0, 704.0);
        assert_eq!(
            p.canvas.janela_previa(),
            Some(nova),
            "a alça não pegou: ou não é ali que ela está, ou o arrasto não chegou ao `draw`"
        );
        let pedidas = p.pedidas.borrow().clone();
        assert!(
            !pedidas.is_empty() && pedidas.iter().all(|forma| *forma == nova),
            "a prancheta pediu a conta do app em {pedidas:?}, não na janela {nova:?} arrastada"
        );
        assert_eq!(p.doc.metadata.target_width, 360.0, "o arquivo não se mexe");
        p.quadro([solta(ALCA + Vec2::splat(64.0))]);
        assert_eq!(p.canvas.janela_previa(), Some(nova));
        p.quadro([egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(
            p.canvas.janela_previa(),
            None,
            "Esc devolve a prancheta ao tamanho gravado"
        );
    }

    /// O motivo de a prévia ser leitura: em prévia o rect é do layout, então arrastar um
    /// componente não tem o que escrever em `(x, y)`. Sem a trava, o autor movia no desenho o
    /// que via na conta e gravava um coordenada que ele nunca viu na tela.
    #[test]
    fn na_previa_arrastar_um_componente_nao_reescreve_o_arquivo() {
        let mut p = Prancheta::nova();
        p.quadro([mover(BOTAO)]);
        p.quadro([aperta(BOTAO)]);
        p.quadro([mover(BOTAO + Vec2::new(64.0, 0.0))]);
        p.quadro([solta(BOTAO + Vec2::new(64.0, 0.0))]);
        assert_eq!(p.x_do_botao(), 104.0, "fora da prévia o arrasto grava");
        assert_eq!(p.history.undo_count(), 1);

        p.arrastar_alca();
        assert_eq!(p.canvas.janela_previa(), Some(Vec2::new(424.0, 704.0)));

        let arrasto = BOTAO_NA_PREVIA + Vec2::new(64.0, 0.0);
        p.quadro([mover(BOTAO_NA_PREVIA)]);
        p.quadro([aperta(BOTAO_NA_PREVIA)]);
        p.quadro([mover(arrasto)]);
        p.quadro([solta(arrasto)]);
        assert_eq!(
            p.x_do_botao(),
            104.0,
            "em prévia o arrasto não podia escrever no arquivo"
        );
        assert_eq!(p.history.undo_count(), 1, "nem empilhar comando desfazível");
    }

    /// O mesmo motivo da trava acima, visto pelo lado de quem lê: em prévia o ponto quente da
    /// tela é onde a conta do app pintou, não onde o arquivo gravou. Se o modo prévia não entrar
    /// no `Resolvido`, o duplo clique abre o handler do componente errado — o autor bate no
    /// desenho velho.
    #[test]
    fn na_previa_o_aperta_bate_onde_o_layout_pintou() {
        let mut p = Prancheta::nova();
        let id = p.doc.root.children[0].id;
        let raiz = p.doc.root.id;
        // A conta manda o botão para o pé da tela, longe dos (40, 400) do arquivo. Com o form em
        // (388, 64), ele passa a ocupar (398, 684)-(498, 724).
        *p.rects.borrow_mut() = HashMap::from([(id, BoxF::new(10.0, 620.0, 100.0, 40.0))]);
        p.arrastar_alca();
        assert_eq!(p.canvas.janela_previa(), Some(Vec2::new(424.0, 704.0)));

        p.dupla(Pos2::new(448.0, 704.0));
        assert_eq!(
            p.canvas.pending_open_code,
            Some(id),
            "o duplo clique no rect novo não abriu o botão"
        );
        p.canvas.pending_open_code = None;
        p.dupla(BOTAO);
        assert_eq!(
            p.canvas.pending_open_code,
            Some(raiz),
            "o canto velho do arquivo ainda respondia pelo botão"
        );
    }

    /// Soltar da paleta é escrita: o componente nasce num `(x, y)` do arquivo. Em prévia aquele
    /// ponto é da conta, então o gesto não pode gravar — do contrário o autor cria um widget que
    /// aparece em outro lugar no app.
    #[test]
    fn na_previa_a_paleta_nao_insere_no_arquivo() {
        let mut p = Prancheta::nova();
        let canto = Pos2::new(600.0, 400.0);
        let antes = p.doc.root.children.len();
        p.soltar_na_prancheta(ComponentType::Button, canto);
        assert_eq!(
            p.doc.root.children.len(),
            antes + 1,
            "fora da prévia a paleta insere como sempre"
        );

        p.arrastar_alca();
        assert_eq!(p.canvas.janela_previa(), Some(Vec2::new(424.0, 704.0)));
        p.soltar_na_prancheta(ComponentType::Button, canto);
        assert_eq!(
            p.doc.root.children.len(),
            antes + 1,
            "em prévia a soltura não tem coordenada para onde escrever"
        );
    }

    /// Numa tela que não reage à janela não há o que prever: a alça nem é desenhada. Sem a
    /// trava, o mesmo arrasto de canto pegaria numa alça invisível — e o autor
    /// veria a tela saltar de tamanho sem ter tocado em nada.
    #[test]
    fn a_alca_nao_existe_onde_a_tela_e_toda_absoluta() {
        let mut p = Prancheta::nova();
        p.doc = DesignDocument::default();
        p.quadro([mover(ALCA)]);
        p.quadro([aperta(ALCA)]);
        p.quadro([mover(ALCA + Vec2::splat(64.0))]);
        p.quadro([solta(ALCA + Vec2::splat(64.0))]);
        assert_eq!(
            p.canvas.janela_previa(),
            None,
            "tela que não reage à janela não tem prévia"
        );
        assert!(
            p.pedidas.borrow().is_empty(),
            "nem conta a pedir, muito menos a conta de uma janela que ninguém abriu"
        );
    }

    /// A alça vive na tela, o tamanho é do design: com zoom 0.5, arrastar 64 px de mouse abre 128
    /// px de janela. Dividir por multiplicar aqui é a prévia andando na contramão do zoom.
    #[test]
    fn a_alca_arrasta_em_px_de_tela_e_grava_em_px_de_design() {
        let mut p = Prancheta::nova();
        p.canvas.zoom = 0.5;
        // form (510, 64)-(690, 384) → alça em (700, 394).
        let alca = Pos2::new(700.0, 394.0);
        p.quadro([mover(alca)]);
        p.quadro([aperta(alca)]);
        p.quadro([mover(alca + Vec2::splat(64.0))]);
        p.quadro([solta(alca + Vec2::splat(64.0))]);
        assert_eq!(
            p.canvas.janela_previa(),
            Some(Vec2::new(488.0, 768.0)),
            "64 px de mouse a meio zoom valem 128 px de tela"
        );
    }

    // ── a página de abas na prancheta ──────────────────────────────────────────────────
    //
    // Geometria no quadro de teste (zoom 1, form em (420, 64), snap 8):
    //   controle de abas em (24, 32) com 260 × 180 → (444, 96)-(704, 276);
    //   a caixa do app põe cada folha em (25, 61) com 258 × 150 → (445, 125)-(703, 275);
    //   a tira tem 28 de altura e cada "Aba n" tem 5 × 8 + 24 = 64: 444..508 e 508..572.

    const TIRA_1: Pos2 = Pos2::new(470.0, 110.0);
    const TIRA_2: Pos2 = Pos2::new(530.0, 110.0);
    /// Terceira casa (572..636) e um ponto dentro do form mas fora da tira — onde soltar não deve
    /// reordenar nada.
    const TIRA_3: Pos2 = Pos2::new(604.0, 110.0);
    const FORA_DA_TIRA: Pos2 = Pos2::new(470.0, 400.0);
    const CORPO: Pos2 = Pos2::new(470.0, 200.0);
    /// A folha como o retângulo do app a desenha, em coordenadas de design.
    const CAIXA_DA_FOLHA: (f32, f32, f32, f32) = (25.0, 61.0, 258.0, 150.0);

    /// Uma `Página de abas` de 260 × 180 em (24, 32), cada folha com um botão em altura própria.
    /// Devolve o documento, o controle, as duas folhas e os dois botões.
    fn doc_abas(
        frente: usize,
    ) -> (
        DesignDocument,
        ComponentId,
        Vec<ComponentId>,
        Vec<ComponentId>,
    ) {
        let mut doc = DesignDocument::default();
        let def = all_widget_defs()
            .into_iter()
            .find(|d| d.component_type == ComponentType::PageControl)
            .expect("a paleta tem página de abas");
        let mut controle = def.create_node();
        controle.layout.x = 24.0;
        controle.layout.y = 32.0;
        controle
            .properties
            .set("selected", PropertyValue::Number(frente as f64));
        let abas = controle.children.iter().map(|a| a.id).collect::<Vec<_>>();
        let mut botoes = Vec::new();
        for (ordem, aba) in controle.children.iter_mut().enumerate() {
            let mut botao = all_widget_defs()[2].create_node();
            botao.layout.x = 8.0;
            botao.layout.y = 8.0 + 40.0 * ordem as f32;
            botoes.push(botao.id);
            aba.children.push(botao);
        }
        doc.root.children.push(controle);
        let casa = doc.root.children[0].id;
        (doc, casa, abas, botoes)
    }

    /// A terceira folha da tira. Com duas apenas, "inserir na casa do apontador" e "trocar as duas"
    /// dão a mesma ordem — o teste não distinguiria um arrasto do outro.
    fn terceira_folha(doc: &mut DesignDocument, casa: ComponentId, rótulo: &str) -> ComponentId {
        let def = all_widget_defs()
            .into_iter()
            .find(|d| d.component_type == ComponentType::TabPage)
            .expect("a paleta tem folha de aba");
        let mut folha = def.create_node();
        folha
            .properties
            .set("caption", PropertyValue::String(rótulo.to_string()));
        let id = folha.id;
        doc.root
            .find_mut(casa)
            .expect("o controle de abas existe")
            .children
            .push(folha);
        id
    }

    #[test]
    fn o_clique_direito_cria_e_exclui_abas_numeradas() {
        let (doc, casa, abas, _) = doc_abas(0);
        let mut p = Prancheta::nova();
        p.doc = doc;
        p.quadro([]);
        // Clicar no vazio da página seleciona a folha: é por ali que o inspetor muda o título.
        const VAZIO: Pos2 = Pos2::new(600.0, 220.0);
        p.quadro([mover(VAZIO)]);
        p.quadro([aperta(VAZIO)]);
        p.quadro([solta(VAZIO)]);
        assert_eq!(p.selection.ids(), [abas[0]]);
        p.pelo_menu(TIRA_1, "Nova aba");
        let controle = p.doc.root.find(casa).unwrap();
        assert_eq!(controle.children.len(), 3);
        let nova = &controle.children[2];
        assert_eq!(property_text(nova, "caption"), "Aba 3");
        assert_eq!(
            nova.layout, controle.children[0].layout,
            "na caixa da página"
        );
        assert_eq!(
            aba_do_desenho(controle),
            Some(2),
            "a nova vem para a frente"
        );
        // De dentro da página o menu é o mesmo, e tira a folha que está à vista.
        p.quadro([]);
        p.pelo_menu(CORPO, "Excluir esta aba");
        let controle = p.doc.root.find(casa).unwrap();
        let restantes: Vec<ComponentId> = controle.children.iter().map(|f| f.id).collect();
        assert_eq!(restantes, abas);
        p.history.undo(&mut p.doc);
        p.history.undo(&mut p.doc);
        let controle = p.doc.root.find(casa).unwrap();
        assert_eq!(controle.children.len(), 2);
        assert_eq!(aba_do_desenho(controle), Some(0));
    }

    /// A ordem das folhas gravada no arquivo.
    fn ordem_das_folhas(doc: &DesignDocument, casa: ComponentId) -> Vec<ComponentId> {
        doc.root
            .find(casa)
            .expect("o controle de abas existe")
            .children
            .iter()
            .map(|f| f.id)
            .collect()
    }

    /// Os retângulos que o app devolveria para as duas folhas — o mapa que a prancheta recebe na
    /// conta de layout. Sem ele a folha cairia no `(x, y)` gravado no arquivo.
    fn rect_das_folhas(abas: &[ComponentId]) -> HashMap<ComponentId, BoxF> {
        abas.iter()
            .map(|id| {
                (
                    *id,
                    BoxF::new(
                        CAIXA_DA_FOLHA.0,
                        CAIXA_DA_FOLHA.1,
                        CAIXA_DA_FOLHA.2,
                        CAIXA_DA_FOLHA.3,
                    ),
                )
            })
            .collect()
    }

    /// A prancheta mostra a página que o arquivo marca, e só ela: o conteúdo da outra folha não se
    /// pinta, não se seleciona e não se arrasta — editar o que a tira esconde faria o autor mover
    /// uma peça que não existe na tela.
    #[test]
    fn a_prancheta_edita_a_pagina_marcada_no_arquivo() {
        let (doc, _, abas, botoes) = doc_abas(1);
        let p = placed(&doc);
        assert!(
            p.iter().any(|n| n.id == abas[1]),
            "a folha aberta está na prancheta"
        );
        assert!(
            !p.iter().any(|n| n.id == abas[0]),
            "a folha de trás não é desenhada nem selecionável"
        );
        assert!(p.iter().any(|n| n.id == botoes[1]));
        assert!(
            !p.iter().any(|n| n.id == botoes[0]),
            "o botão escondido sai do caminho do apontador"
        );
        // Espelho: marcando a outra folha, os dois lados trocam.
        let (doc, _, abas, botoes) = doc_abas(0);
        let p = placed(&doc);
        assert!(p.iter().any(|n| n.id == abas[0]) && !p.iter().any(|n| n.id == abas[1]));
        assert!(p.iter().any(|n| n.id == botoes[0]) && !p.iter().any(|n| n.id == botoes[1]));
    }

    /// A casa que o apontador toca na tira, contada pelas larguras que o app usa — e em zoom da
    /// prancheta, não só em 1: ampliar não pode trocar de aba no meio do caminho.
    #[test]
    fn a_tira_divide_as_casas_por_largura_e_zoom() {
        let rotulos = vec!["Aba 1".to_string(), "Aba 2".to_string()];
        let rect = Rect::from_min_max(Pos2::new(24.0, 32.0), Pos2::new(284.0, 212.0));
        assert_eq!(
            aba_no_ponto(&rotulos, rect, 1.0, Pos2::new(24.0 + 30.0, 32.0 + 12.0)),
            Some(0)
        );
        assert_eq!(
            aba_no_ponto(
                &rotulos,
                rect,
                1.0,
                Pos2::new(24.0 + 64.0 + 30.0, 32.0 + 12.0)
            ),
            Some(1),
            "a segunda casa começa onde a primeira acaba"
        );
        assert_eq!(
            aba_no_ponto(
                &rotulos,
                rect,
                1.0,
                Pos2::new(24.0 + 30.0, 32.0 + 28.0 + 20.0)
            ),
            None,
            "no corpo da página não há aba para virar"
        );
        assert_eq!(
            aba_no_ponto(&rotulos, rect, 1.0, Pos2::new(24.0 + 200.0, 32.0 + 12.0)),
            None,
            "depois da última aba a tira está vazia"
        );
        // Zoom 2: o mesmo controle em px de quadro, as mesmas duas casas.
        let ampliado = Rect::from_min_max(rect.min, rect.min + rect.size() * 2.0);
        assert_eq!(
            aba_no_ponto(&rotulos, ampliado, 2.0, Pos2::new(24.0 + 60.0, 32.0 + 24.0)),
            Some(0)
        );
        assert_eq!(
            aba_no_ponto(
                &rotulos,
                ampliado,
                2.0,
                Pos2::new(24.0 + 128.0 + 60.0, 32.0 + 24.0)
            ),
            Some(1)
        );
        assert_eq!(rotulos.len(), 2, "sem rótulo não há tira");
        assert_eq!(
            aba_no_ponto(&[], rect, 1.0, Pos2::new(24.0 + 30.0, 32.0 + 12.0)),
            None
        );
    }

    /// A folha não é o `(x, y)` que o autor cravou: é a caixa que o controle dá. Esticar o controle
    /// sem regravar as folhas não pode deixar a prancheta desenhando a página no tamanho velho.
    #[test]
    fn a_folha_obedece_a_caixa_que_o_app_devolve() {
        let (mut doc, casa, abas, _) = doc_abas(0);
        // O autor estreitou o controle depois de criar as abas: o arquivo ainda diz 258 de largura.
        doc.root.find_mut(casa).unwrap().layout.width = Dimension::Px(200.0);
        let sem_conta = placed(&doc);
        assert_eq!(
            rect_de(&sem_conta, abas[0]).width(),
            CAIXA_DA_FOLHA.2,
            "sem a conta do app a prancheta usa o que o arquivo gravou"
        );
        let rects = rect_das_folhas(&abas);
        let com_conta = placed_na(&doc, &rects, false);
        assert_eq!(
            rect_de(&com_conta, abas[0]),
            Rect::from_min_max(
                Pos2::new(CAIXA_DA_FOLHA.0, CAIXA_DA_FOLHA.1),
                Pos2::new(
                    CAIXA_DA_FOLHA.0 + 258.0,
                    CAIXA_DA_FOLHA.1 + CAIXA_DA_FOLHA.3
                ),
            ),
            "a folha vem da conta do app, não do desenho"
        );
        assert!(
            !com_conta.iter().any(|n| n.id == abas[1]),
            "a conta não faz a folha escondida reaparecer"
        );
    }

    /// Clique na tira da prancheta: grava a casa no arquivo — é o desenho que muda, não uma prévia
    /// de execução — e o desfazer devolve. Casa repetida não empurra histórico vazio.
    #[test]
    fn clicar_na_tira_da_prancheta_grava_a_pagina_aberta() {
        let (doc, casa, abas, _) = doc_abas(0);
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(0),
            "o arquivo começa na primeira folha"
        );
        p.clicar(TIRA_1);
        assert_eq!(
            p.history.undo_count(),
            0,
            "apertar a folha aberta não é virar página"
        );
        p.clicar(TIRA_2);
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(1),
            "a prancheta mostra a folha que o arquivo agora marca"
        );
        assert_eq!(
            p.selection.primary(),
            Some(casa),
            "virar a página seleciona o controle, não a folha"
        );
        assert_eq!(p.history.undo_count(), 1, "um aperto, um passo de desfazer");
        p.clicar(TIRA_2);
        assert_eq!(
            p.history.undo_count(),
            1,
            "clicar a folha aberta de novo não é mudança"
        );
        assert!(p.history.undo(&mut p.doc));
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(0),
            "o desfazer devolve a página anterior"
        );
    }

    /// Arrastar uma folha da tira até outra casa reordena as folhas do arquivo, num passo só de
    /// desfazer. A casa contada é a onde a mão solta — a ordem nova é a antiga com a folha tirada
    /// e recolocada ali.
    #[test]
    fn arrastar_a_folha_da_tira_grava_a_ordem_no_arquivo() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]]
        );
        p.arrastar_aba(TIRA_1, TIRA_3);
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[1], abas[2], abas[0]],
            "a primeira folha caiu na terceira casa, empurrando as outras para trás"
        );
        assert_eq!(
            p.history.undo_count(),
            1,
            "um arrasto, um passo de desfazer"
        );
        assert_eq!(
            p.selection.primary(),
            Some(casa),
            "segurar a folha seleciona o controle, não a folha"
        );
        assert!(p.history.undo(&mut p.doc), "o arrasto é desfazível");
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "o desfazer devolve a ordem inteira"
        );
    }

    /// A folha aberta é contada por casa no `selected`, então arrastá-la tem de levar o número
    /// junto: sem isto, reordenar trocaria também a página que o autor estava vendo.
    #[test]
    fn arrastar_a_folha_aberta_deixa_el_na_frente() {
        let (mut doc, casa, mut abas, _) = doc_abas(1);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        assert_eq!(aba_do_desenho(p.doc.root.find(casa).unwrap()), Some(1));
        p.arrastar_aba(TIRA_2, TIRA_1);
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[1], abas[0], abas[2]],
            "a folha aberta foi para a primeira casa"
        );
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(0),
            "e continua sendo ela a da frente, não a que ocupava a casa zero"
        );
        assert!(p.history.undo(&mut p.doc));
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]]
        );
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(1),
            "o desfazer devolve a ordem e a frente juntas, num passo só"
        );
    }

    /// O aperta da tira continua sendo virar página, e o arrasto continua não sendo: um só gesto
    /// por ponto, decidido por quem andou.
    #[test]
    fn apertar_a_tira_vira_a_pagina_e_nao_reordena() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.clicar(TIRA_3);
        assert_eq!(
            aba_do_desenho(p.doc.root.find(casa).unwrap()),
            Some(2),
            "o aperta na terceira casa abre a terceira folha"
        );
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "e não troca nada de lugar"
        );
        assert_eq!(
            p.history.undo_count(),
            1,
            "um aperto, um passo — sem reorder embutida"
        );
    }

    /// Soltar fora da tira não tem casa de destino, então não há ordem a gravar: o arrasto morre
    /// ali, sem passo de desfazer fantasma.
    #[test]
    fn soltar_a_folha_fora_da_tira_nao_reordena() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.arrastar_aba(TIRA_1, FORA_DA_TIRA);
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "a ordem fica como estava"
        );
        assert_eq!(
            p.history.undo_count(),
            0,
            "soltar sem casa de destino não empurra histórico"
        );
    }

    /// A mesma casa no fim e no começo: o arrasto não muda nada e não pode deixar passo de
    /// desfazer no histórico, senão o autor aperta Ctrl+Z e vê uma troca que não houve.
    #[test]
    fn arrastar_a_folha_para_a_casa_dela_nao_e_mudanca() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        // 444..508 é a primeira casa: os dois pontos abaixo andam dentro dela.
        p.arrastar_aba(Pos2::new(450.0, 110.0), Pos2::new(500.0, 110.0));
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "a folha voltou para onde já estava"
        );
        assert_eq!(
            p.history.undo_count(),
            0,
            "arrastar para a casa dela não empurra histórico"
        );
    }

    /// Escapar no meio do arrasto abandona a folha: soltar depois não pode reordenar, porque o
    /// autor já desistiu — é o que o `cancel_gesture` tem de alcançar.
    #[test]
    fn o_escape_solta_a_folha_sem_reordenar() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.quadro([mover(TIRA_1)]);
        p.quadro([aperta(TIRA_1)]);
        p.quadro([mover(TIRA_3)]);
        p.quadro([egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        p.quadro([solta(TIRA_3)]);
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "depois do Escape a soltura não manda em nada"
        );
        assert_eq!(
            p.history.undo_count(),
            0,
            "nem passo de desfazer fica para trás"
        );
    }

    /// Em prévia o autor está olhando o app numa janela maior que a gravada, e nada ali pode
    /// reescrever o arquivo — reordenar a tira na prévia é leitura virando escrita.
    #[test]
    fn na_previa_arrastar_a_folha_nao_reescreve_o_arquivo() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.canvas.previa = Some(Vec2::new(424.0, 704.0));
        // Com a moldura de 424 o form começa em x 388: as casas ficam 412..476, 476..540, 540..628.
        p.arrastar_aba(Pos2::new(420.0, 110.0), Pos2::new(560.0, 110.0));
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[1], abas[2]],
            "a prévia não reordena o arquivo"
        );
        assert_eq!(p.history.undo_count(), 0, "e não empurra histórico");
    }

    /// A prancheta ampliada em zoom 2: cada casa da tira mede o dobro em px de quadro, e tanto a
    /// casa pega quanto a de destino têm de ser contadas com essa escala — senão o arrasto entrega
    /// a folha errada em qualquer tela ampliada, que é como o autor desenha em monitor grande.
    #[test]
    fn arrastar_a_folha_na_tira_ampliada_usa_o_zoom_da_prancheta() {
        let (mut doc, casa, mut abas, _) = doc_abas(0);
        abas.push(terceira_folha(&mut doc, casa, "Terceira"));
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.canvas.zoom = 2.0;
        // A moldura fica em (240, 64) e o controle em (288, 128) com 520 × 360; a tira, de 56 de
        // altura, tem casas 288..416, 416..544 e 544..720 — nenhum destes pontos cairia na casa
        // certa se a conta usasse zoom 1, nem dentro da tira se a altura não ampliasse.
        p.arrastar_aba(Pos2::new(470.0, 170.0), Pos2::new(640.0, 170.0));
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[0], abas[2], abas[1]],
            "a folha do meio foi solta na terceira casa ampliada"
        );
        p.arrastar_aba(Pos2::new(600.0, 170.0), Pos2::new(300.0, 170.0));
        assert_eq!(
            ordem_das_folhas(&p.doc, casa),
            vec![abas[1], abas[0], abas[2]],
            "e a da frente voltou para a primeira casa"
        );
    }

    /// A tira é contada no zoom da prancheta, não no de desenho: uma casa de "Aba n" mede 64 de
    /// design e 128 de quadro quando a tela está ampliada duas vezes.
    #[test]
    fn a_contagem_da_tira_usa_o_zoom_da_prancheta() {
        let rótulos = vec![
            "Aba 1".to_string(),
            "Aba 2".to_string(),
            "Aba 3".to_string(),
        ];
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(600.0, 300.0));
        assert_eq!(
            aba_no_ponto(&rótulos, rect, 1.0, Pos2::new(100.0, 10.0)),
            Some(1),
            "em zoom 1 a segunda casa começa em 64"
        );
        assert_eq!(
            aba_no_ponto(&rótulos, rect, 2.0, Pos2::new(100.0, 10.0)),
            Some(0),
            "em zoom 2 a primeira vai até 128"
        );
        assert_eq!(
            aba_no_ponto(&rótulos, rect, 1.0, Pos2::new(100.0, 40.0)),
            None,
            "a tira tem 28 de altura em design"
        );
        assert_eq!(
            aba_no_ponto(&rótulos, rect, 2.0, Pos2::new(100.0, 40.0)),
            Some(0),
            "e 56 ampliada"
        );
    }

    /// Soltar uma peça sobre a página de abas a leva para a folha aberta — onde ela aparece —, e
    /// soltar uma Aba sobre o conteúdo sobe até o controle. Na raiz, a peça ficaria atrás da caixa.
    #[test]
    fn soltar_sobre_a_pagina_de_abas_escolhe_a_caixa_certa() {
        let (doc, casa, abas, _) = doc_abas(0);
        let mut p = Prancheta::nova();
        *p.rects.borrow_mut() = rect_das_folhas(&abas);
        p.doc = doc;
        p.soltar_na_prancheta(ComponentType::Button, TIRA_2);
        let folha = p.doc.root.find(abas[0]).unwrap();
        assert!(
            folha
                .children
                .iter()
                .any(|c| c.component_type == ComponentType::Button),
            "o botão solto na tira entra na folha aberta, não na raiz"
        );
        assert_eq!(
            p.doc.root.find(casa).unwrap().children.len(),
            2,
            "o controle continua aceitando só as duas folhas"
        );
        let antes = folha.children.len();
        p.soltar_na_prancheta(ComponentType::Button, CORPO);
        assert_eq!(
            p.doc.root.find(abas[0]).unwrap().children.len(),
            antes + 1,
            "o corpo da página é a folha"
        );
        p.soltar_na_prancheta(ComponentType::TabPage, CORPO);
        assert_eq!(
            p.doc.root.find(casa).unwrap().children.len(),
            3,
            "uma aba solta sobre a folha sobe até o controle de abas"
        );
        assert_eq!(
            p.doc
                .root
                .children
                .iter()
                .filter(|c| c.component_type == ComponentType::TabPage)
                .count(),
            0,
            "nenhuma aba fica solta no form"
        );
    }
}
