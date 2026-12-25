//! Layout da tela gerada com Taffy.
//!
//! O design usa coordenadas absolutas, então cada componente vira um node
//! `Position::Absolute` no Taffy; os filhos recebem inset relativo ao node
//! pai porque o pai posicionado vira containing block.
//!
//! A exceção é um container com `layout.flex` ligado: ele vira um flex container e
//! os filhos deixam de ser absolutos, passando a medir o pai em `Dimension`
//! (`Px`, `Percent`, `Auto`) em vez do número que o codegen resolveu no desenho. É o
//! que faz a tela responder ao redimensionamento da janela.

use taffy::prelude::*;

use aether_core::{BoxF, Dimension as Dimensao, Edges};

use crate::widget::Widget;

/// Retângulo axis-aligned em coordenadas lógicas da tela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Parte comum de dois retângulos, ou `None` quando não se encostam. É como o
    /// recorte de uma caixa dentro de outra: o filho nunca mostra além do pai.
    pub fn intersection(&self, outro: &RectF) -> Option<RectF> {
        let x = self.x.max(outro.x);
        let y = self.y.max(outro.y);
        let right = self.right().min(outro.right());
        let bottom = self.bottom().min(outro.bottom());
        (x < right && y < bottom).then_some(RectF::new(x, y, right - x, bottom - y))
    }
}

impl From<aether_core::BoxF> for RectF {
    fn from(boxe: aether_core::BoxF) -> Self {
        Self::new(boxe.x, boxe.y, boxe.width, boxe.height)
    }
}

impl From<RectF> for aether_core::BoxF {
    fn from(rect: RectF) -> Self {
        Self::new(rect.x, rect.y, rect.width, rect.height)
    }
}

/// Components em pré-ordem; o índice acompanha os nodes do Taffy e os rects.
pub fn flatten<'a>(widget: &'a Widget, out: &mut Vec<&'a Widget>) {
    out.push(widget);
    for child in &widget.children {
        flatten(child, out);
    }
}

/// Os índices do achatamento na ordem em que o Tab visita a tela. A árvore é percorrida em
/// pré-ordem, como em `flatten`, mas os irmãos saem na ordem do `tab_order` escrito no design
/// — a mesma regra que a prancheta do IDE numera, aplicada ao widget vivo. O número de cada
/// peça não muda: o que muda é a casa dela na visita, não a de pintura.
pub fn percurso_do_tab(root: &Widget) -> Vec<usize> {
    let mut rotas: Vec<(Vec<usize>, usize)> = Vec::new();
    let mut caminho: Vec<usize> = Vec::new();
    coletar_rotas(root, &mut 0, &mut caminho, &mut rotas);
    rotas.sort_by(|a, b| a.0.cmp(&b.0));
    rotas.into_iter().map(|(_, casa)| casa).collect()
}

/// Numerar exige andar na ordem de pintura (o índice é a casa no achatamento), então a rota do
/// autor é guardada ao lado do número em vez de mandar no percurso.
fn coletar_rotas(
    widget: &Widget,
    casa: &mut usize,
    caminho: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, usize)>,
) {
    out.push((caminho.clone(), *casa));
    *casa += 1;
    let chaves: Vec<Option<i32>> = widget.children.iter().map(|f| f.layout.tab_order).collect();
    let ordem = aether_core::ordem_por_tab_order(&chaves);
    let mut rank = vec![0usize; ordem.len()];
    for (casa_no_grupo, filho) in ordem.iter().enumerate() {
        rank[*filho] = casa_no_grupo;
    }
    for (irmao, filho) in widget.children.iter().enumerate() {
        caminho.push(rank[irmao]);
        coletar_rotas(filho, casa, caminho, out);
        caminho.pop();
    }
}

/// Índice do pai de cada componente na ordem de `flatten`; `usize::MAX` no root.
pub fn parents_of(root: &Widget) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    fn walk(widget: &Widget, parent: usize, out: &mut Vec<usize>) {
        let index = out.len();
        out.push(parent);
        for child in &widget.children {
            walk(child, index, out);
        }
    }
    walk(root, usize::MAX, &mut out);
    out
}

/// Desloca os descendentes de cada `ScrollView` pelo scroll vertical guardado
/// em `scrolls` (índice do componente em `flatten`).
pub fn apply_scroll(rects: &[RectF], parents: &[usize], scrolls: &[(usize, f32)]) -> Vec<RectF> {
    let mut out = rects.to_vec();
    if scrolls.is_empty() {
        return out;
    }
    for (index, offset) in scrolls {
        if *offset == 0.0 {
            continue;
        }
        for (child, rect) in out.iter_mut().enumerate() {
            let mut cursor = parents[child];
            while cursor != usize::MAX {
                if cursor == *index {
                    rect.y -= offset;
                    break;
                }
                cursor = parents[cursor];
            }
        }
    }
    out
}

const NO_PARENT: usize = usize::MAX;

/// Aplica as âncoras do design: `design` são os rects no tamanho do documento e
/// `root_atual` é a área real (a janela). O root sempre preenche a área; os
/// demais seguem as bordas marcadas no pai já resolvido — por isso a pré-ordem.
/// Filho de container flex fica de fora: o rect dele já saiu do Taffy.
pub fn apply_anchors(
    design: &[RectF],
    parents: &[usize],
    widgets: &[&Widget],
    root_atual: RectF,
) -> Vec<RectF> {
    let mut out = design.to_vec();
    if out.is_empty() {
        return out;
    }
    out[0] = root_atual;
    for index in 1..out.len() {
        let parent = parents[index];
        // Âncora e flex são dois donos do mesmo retângulo; quem é filho de container
        // flex já foi resolvido pelo Taffy e não volta para a conta das bordas.
        if widgets[parent].layout.flex {
            continue;
        }
        let caixa = BoxF::from(design[index]);
        let design_pai = BoxF::from(design[parent]);
        let atual_pai = BoxF::from(out[parent]);
        let resolvido = widgets[index].anchors.apply(caixa, design_pai, atual_pai);
        out[index] = RectF::from(resolvido);
    }
    out
}
/// Altura da tira de abas de um `PageControl` — o mesmo número em todo o app, porque é por ele
/// que a pintura desenha as abas, o clique descobre qual aba foi tocada e o layout decide onde
/// começa a página. Quem inventar outro número desfaz as três telas.
pub use aether_core::ABA_ALTURA;

/// Os retângulos das abas, na ordem dos rótulos, dentro da largura do controle. A conta das
/// larguras é do design model — é por ela que a prancheta do IDE clica na aba que o app viraria.
pub fn rects_das_abas(rect: RectF, rotulos: &[String]) -> Vec<RectF> {
    let mut x = rect.x;
    aether_core::larguras_das_abas(rotulos, rect.width)
        .into_iter()
        .map(|largura| {
            let folha = RectF::new(
                x,
                rect.y,
                largura.min((rect.right() - x).max(0.0)),
                rect.height,
            );
            x += largura;
            folha
        })
        .collect()
}

/// A caixa onde o conteúdo da página entra: o retângulo do controle menos a tira de abas e a
/// borda. É o retângulo que um `TabPage` passa a ocupar — o autor desenha dentro da página, não
/// ao lado das abas.
pub fn area_da_pagina(rect: RectF, borda: f32) -> RectF {
    let (dy, largura, altura) = aether_core::caixa_da_pagina(rect.width, rect.height, borda, 1.0);
    RectF::new(rect.x + borda, rect.y + dy, largura, altura)
}

/// Página de aba não é o que o autor cravou em `(x, y)`: é o que sobra do `PageControl` depois
/// da tira. Esta passada põe cada `TabPage` na área da página do pai e leva os descendentes
/// junto, na mesma conta que `apply_scroll` faz com o scroll — uma aba que se move sem o conteúdo
/// dela é uma página com o formulário deslocado.
///
/// Roda em pré-ordem (o achatamento já vem assim), então quando uma aba é encaixada o retângulo
/// do controle acima dela é o final, e uma aba dentro de outra aba herda o deslocamento certo.
pub fn encaixa_as_abas(rects: &[RectF], parents: &[usize], widgets: &[&Widget]) -> Vec<RectF> {
    let mut out = rects.to_vec();
    for (index, widget) in widgets.iter().enumerate() {
        if widget.kind != crate::widget::WidgetKind::TabPage {
            continue;
        }
        let pai = parents[index];
        if pai == usize::MAX || widgets[pai].kind != crate::widget::WidgetKind::PageControl {
            continue;
        }
        // A borda de 1 px é o traço do Delphi e o padrão da caixa: encaixar por ela mantém a
        // página dentro do contorno pintado.
        let alvo = area_da_pagina(out[pai], 1.0);
        let atual = out[index];
        let (dx, dy) = (alvo.x - atual.x, alvo.y - atual.y);
        if dx == 0.0 && dy == 0.0 && alvo.width == atual.width && alvo.height == atual.height {
            continue;
        }
        out[index] = alvo;
        for (filho, rect) in out.iter_mut().enumerate().skip(index + 1) {
            let mut cursor = parents[filho];
            while cursor != usize::MAX {
                if cursor == index {
                    rect.x += dx;
                    rect.y += dy;
                    break;
                }
                cursor = parents[cursor];
            }
        }
    }
    out
}

/// Tamanho do Taffy a partir do `Dimension` do design. É o que faz um filho flex
/// medir o pai em vez de ficar preso ao número que o codegen resolveu no desenho.
/// O design guarda percentual de 0 a 100 (`Percent(50.0)` é metade); o Taffy guarda
/// fração, daí a divisão.
fn tamanho(valor: Dimensao) -> Dimension {
    match valor {
        Dimensao::Px(numero) => Dimension::from_length(numero),
        Dimensao::Percent(percentual) => Dimension::from_percent(percentual / 100.0),
        Dimensao::Auto => Dimension::AUTO,
    }
}

/// Min e max aceitam comprimento ou percentual; `Auto` aqui é o próprio limite do Taffy.
fn limite(valor: Dimensao) -> LengthPercentageAuto {
    match valor {
        Dimensao::Px(numero) => LengthPercentageAuto::from_length(numero),
        Dimensao::Percent(percentual) => LengthPercentageAuto::from_percent(percentual / 100.0),
        Dimensao::Auto => LengthPercentageAuto::AUTO,
    }
}

fn borda(m: Edges) -> Rect<LengthPercentageAuto> {
    Rect {
        top: LengthPercentageAuto::from_length(m.top),
        right: LengthPercentageAuto::from_length(m.right),
        bottom: LengthPercentageAuto::from_length(m.bottom),
        left: LengthPercentageAuto::from_length(m.left),
    }
}

fn preenchimento(p: Edges) -> Rect<LengthPercentage> {
    Rect {
        top: LengthPercentage::from_length(p.top),
        right: LengthPercentage::from_length(p.right),
        bottom: LengthPercentage::from_length(p.bottom),
        left: LengthPercentage::from_length(p.left),
    }
}

fn direcao(valor: aether_core::FlexDirection) -> FlexDirection {
    match valor {
        aether_core::FlexDirection::Row => FlexDirection::Row,
        aether_core::FlexDirection::Column => FlexDirection::Column,
        aether_core::FlexDirection::RowReverse => FlexDirection::RowReverse,
        aether_core::FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
    }
}

fn justificacao(valor: aether_core::JustifyContent) -> JustifyContent {
    match valor {
        aether_core::JustifyContent::Start => JustifyContent::START,
        aether_core::JustifyContent::End => JustifyContent::END,
        aether_core::JustifyContent::Center => JustifyContent::CENTER,
        aether_core::JustifyContent::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        aether_core::JustifyContent::SpaceAround => JustifyContent::SPACE_AROUND,
        aether_core::JustifyContent::SpaceEvenly => JustifyContent::SPACE_EVENLY,
    }
}

fn alinhamento(valor: aether_core::AlignItems) -> AlignItems {
    match valor {
        aether_core::AlignItems::Stretch => AlignItems::STRETCH,
        aether_core::AlignItems::Start => AlignItems::START,
        aether_core::AlignItems::End => AlignItems::END,
        aether_core::AlignItems::Center => AlignItems::CENTER,
        aether_core::AlignItems::Baseline => AlignItems::BASELINE,
    }
}

/// O estado que a montagem acumula: um node Taffy por widget e o índice do pai de cada
/// um, na mesma ordem de `flatten` — é assim que `layout` devolve um rect por componente.
struct Montagem {
    nodes: Vec<NodeId>,
    parents: Vec<usize>,
}

/// O que o pai entrega ao filho: o índice dele na montagem e se ele é container flex.
/// `NO_PARENT` marca o root, que é quem mede a janela.
struct Pai {
    indice: usize,
    flex: bool,
}

/// Monta o node do Taffy para um widget.
///
/// `pai.flex` diz se o widget é um item de flex: nesse caso ele mede o pai pelas suas
/// `Dimension`, em vez de se cravar no `(x, y)` do design. `area` é o retângulo que o root
/// recebe — o documento numa passada, a janela na outra.
///
/// `base` é o tamanho que cada node absoluto recebe em vez da `(largura, altura)` desenhada:
/// na passada da janela ele vem da conta das âncoras, para um container esticado nas laterais
/// distribuir os filhos pela largura nova. `None` é a passada do documento.
///
/// O `(x, y)` do design é **local ao pai**: o canvas grava assim, e o codegen escreve o
/// mesmo valor na tela do arquivo. Um node absoluto já nasce dentro do bloco de posição do
/// pai no Taffy, então o inset é o próprio `(x, y)` — subtrair o canto do pai empurrava o
/// neto de volta para a origem de um nível acima.
fn build(
    tree: &mut TaffyTree,
    widget: &Widget,
    area: RectF,
    pai: Pai,
    montagem: &mut Montagem,
    base: Option<&[RectF]>,
) -> NodeId {
    let indice = montagem.nodes.len();
    // O node absoluto só troca de tamanho quem a conta das âncoras esticou; item de flex já
    // mede o pai pelas `Dimension` do design e neto de flex herda da caixa do Taffy.
    let caixa = base.map(|b| b[indice]);
    let mut style = if pai.indice == NO_PARENT {
        Style {
            position: Position::Relative,
            size: Size {
                width: Dimension::from_length(area.width),
                height: Dimension::from_length(area.height),
            },
            ..Default::default()
        }
    } else if pai.flex {
        Style {
            position: Position::Relative,
            size: Size {
                width: tamanho(widget.layout.width),
                height: tamanho(widget.layout.height),
            },
            min_size: Size {
                width: limite(widget.layout.min_width),
                height: limite(widget.layout.min_height),
            },
            max_size: Size {
                width: limite(widget.layout.max_width),
                height: limite(widget.layout.max_height),
            },
            margin: borda(widget.layout.margin),
            flex_grow: widget.layout.flex_grow,
            ..Default::default()
        }
    } else {
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::from_length(widget.x),
                top: LengthPercentageAuto::from_length(widget.y),
                right: LengthPercentageAuto::AUTO,
                bottom: LengthPercentageAuto::AUTO,
            },
            size: Size {
                width: Dimension::from_length(caixa.map_or(widget.width, |c| c.width)),
                height: Dimension::from_length(caixa.map_or(widget.height, |c| c.height)),
            },
            ..Default::default()
        }
    };
    // As propriedades do container só valem com flex ligado: fora disso o padding e o
    // gap continuariam mudando a tela de documento que nunca pediu flex.
    if widget.layout.flex {
        style.padding = preenchimento(widget.layout.padding);
        style.flex_direction = direcao(widget.layout.flex_direction);
        style.justify_content = justificacao(widget.layout.justify_content);
        style.align_items = alinhamento(widget.layout.align_items);
        style.gap = Size {
            width: LengthPercentage::from_length(widget.layout.gap),
            height: LengthPercentage::from_length(widget.layout.gap),
        };
    }
    let node = tree.new_leaf(style).expect("node Taffy");
    montagem.nodes.push(node);
    montagem.parents.push(pai.indice);
    for child in &widget.children {
        let child_node = build(
            tree,
            child,
            area,
            Pai {
                indice,
                flex: widget.layout.flex,
            },
            montagem,
            base,
        );
        tree.add_child(node, child_node).expect("child Taffy");
    }
    node
}

/// Roda o layout na área do desenho e devolve um rect por componente, na mesma ordem de
/// `flatten`. É a tela como o autor a gravou no arquivo.
/// Se o Taffy falhar, cai no retângulo declarado no design.
pub fn layout(root: &Widget, area: RectF) -> Vec<RectF> {
    medir(root, area, None)
}

fn medir(root: &Widget, area: RectF, base: Option<&[RectF]>) -> Vec<RectF> {
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(root, &mut flat);
    let fallback: Vec<RectF> = flat
        .iter()
        .map(|w| RectF::new(w.x, w.y, w.width, w.height))
        .collect();
    let mut tree = TaffyTree::new();
    let mut montagem = Montagem {
        nodes: Vec::with_capacity(flat.len()),
        parents: Vec::with_capacity(flat.len()),
    };
    let root_node = build(
        &mut tree,
        root,
        area,
        Pai {
            indice: NO_PARENT,
            flex: false,
        },
        &mut montagem,
        base,
    );
    let available = Size {
        width: AvailableSpace::Definite(area.width),
        height: AvailableSpace::Definite(area.height),
    };
    if tree.compute_layout(root_node, available).is_err() || montagem.nodes.len() != flat.len() {
        return fallback;
    }
    // O Taffy reporta cada location relativa ao containing block; acumula a
    // origem do pai para chegar às coordenadas de tela.
    let mut origins: Vec<(f32, f32)> = Vec::with_capacity(montagem.nodes.len());
    for (index, node) in montagem.nodes.iter().enumerate() {
        let layout = tree.layout(*node).expect("layout Taffy");
        let parent_origin = if montagem.parents[index] == NO_PARENT {
            (0.0, 0.0)
        } else {
            origins[montagem.parents[index]]
        };
        origins.push((
            parent_origin.0 + layout.location.x,
            parent_origin.1 + layout.location.y,
        ));
    }
    montagem
        .nodes
        .iter()
        .zip(&origins)
        .map(|(node, origin)| {
            let layout = tree.layout(*node).expect("layout Taffy");
            RectF::new(origin.0, origin.1, layout.size.width, layout.size.height)
        })
        .collect()
}

/// A área que o autor desenhou: o retângulo do próprio root. É a base que as âncoras
/// comparam quando a janela muda — medidas já na área da janela, a conta não teria base.
pub fn area_do_desenho(root: &Widget) -> RectF {
    RectF::new(0.0, 0.0, root.width.max(1.0), root.height.max(1.0))
}

/// Os retângulos da tela como o app os vê numa janela de `area`, mais o índice do pai de
/// cada componente na ordem de `flatten`. É o caminho único do `gpu`, da sonda e da prévia
/// do IDE — uma regra só, para os três desenharem a mesma tela.
///
/// Duas passadas de Taffy porque âncora e flex pedem bases diferentes: as **âncoras**
/// partem dos rects do documento (raiz do tamanho desenhado) e esticam até a janela, enquanto
/// o **flex** precisa medir a janela para distribuir. Quem é filho de container flex fica com
/// o rect do Taffy — os dois dono do mesmo retângulo brigariam.
pub fn resolve_na_janela(root: &Widget, area: RectF) -> (Vec<RectF>, Vec<usize>) {
    let pais = parents_of(root);
    let desenho = area_do_desenho(root);
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(root, &mut flat);
    let design = encaixa_as_abas(&layout(root, desenho), &pais, &flat);
    if desenho == area {
        return (design, pais);
    }
    let mut out = apply_anchors(&design, &pais, &flat, area);
    // Segunda passada com a caixa que a âncora esticou: um container colado nas laterais
    // distribui os itens pela largura nova, não pela desenhada.
    let vivo = medir(root, area, Some(&out));
    // Quem tem um antepassado direto de container flex vive num rect do Taffy, e os
    // absolutos dentro dele acompanham a caixa nova — por isso a regra desce pela árvore.
    let mut do_taffy = vec![false; pais.len()];
    for (indice, pai) in pais.iter().enumerate().skip(1) {
        do_taffy[indice] = flat[*pai].layout.flex || do_taffy[*pai];
        if do_taffy[indice] {
            out[indice] = vivo[indice];
        }
    }
    // Última passada, depois de âncora e flex: a página acompanha a caixa que o controle ficou.
    (encaixa_as_abas(&out, &pais, &flat), pais)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::Widget;
    use aether_core::Anchors;
    /// A área do design é o próprio retângulo do root: é o tamanho de documento que
    /// os testes de âncora usam antes de pedir uma janela maior.
    fn area_de(widget: &Widget) -> RectF {
        RectF::new(0.0, 0.0, widget.width, widget.height)
    }

    fn rect_of(widget: &Widget, name: &str) -> RectF {
        rect_of_na(widget, name, area_de(widget))
    }

    #[test]
    fn absolute_layout_keeps_design_coordinates() {
        let root = Widget::container("Root").rect(0.0, 0.0, 360.0, 640.0);
        let rect = rect_of(&root, "Root");
        assert_eq!(rect, RectF::new(0.0, 0.0, 360.0, 640.0));
    }

    /// O root passou a medir a janela em vez do desenho. Num container sem flex os filhos
    /// são absolutos e não deveriam sentir a troca — mas uma janela **menor** que o desenho
    /// é o canto que os testes de âncora nunca cobriram (eles só usam janela igual e
    /// maior), e é onde uma tela que o autor desenhou em 360×640 poderia se mover sozinha.
    #[test]
    fn a_janela_menor_que_o_desenho_nao_move_quem_nao_pediu_flex() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![Widget::button("Um").rect(200.0, 500.0, 120.0, 40.0)]);
        let no_desenho = rect_of(&root, "Um");
        let na_janela_menor = rect_of_na(&root, "Um", RectF::new(0.0, 0.0, 180.0, 320.0));
        assert_eq!(no_desenho, na_janela_menor);
    }

    #[test]
    fn child_inside_container_uses_screen_coordinates() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![Widget::text("Text_2").rect(180.0, 56.0, 180.0, 32.0)]);
        let rect = rect_of(&root, "Text_2");
        assert_eq!(rect, RectF::new(180.0, 56.0, 180.0, 32.0));
    }

    /// `(x, y)` do design é local ao pai: é assim que o canvas grava um componente solto
    /// dentro de um container e é assim que o codegen escreve a tela gerada. O neto herda o
    /// canto do container — a conta antiga subtraía o canto do pai uma vez a mais e despencava
    /// o botão para a origem do nível de cima.
    #[test]
    fn neto_herda_o_canto_do_container() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![
                Widget::container("Box")
                    .rect(40.0, 40.0, 200.0, 200.0)
                    .children(vec![Widget::button("Btn").rect(100.0, 150.0, 80.0, 30.0)]),
            ]);
        let rect = rect_of(&root, "Btn");
        assert_eq!(rect, RectF::new(140.0, 190.0, 80.0, 30.0));
    }

    fn anchors_de(design: &[RectF], root: &Widget, area: RectF) -> Vec<RectF> {
        let mut flat = Vec::new();
        flatten(root, &mut flat);
        apply_anchors(design, &parents_of(root), &flat, area)
    }

    #[test]
    fn ancora_propaga_o_novo_tamanho_da_janela() {
        let rodape = Widget::button("Rodape")
            .rect(120.0, 580.0, 120.0, 40.0)
            .anchors(Anchors {
                left: true,
                right: true,
                bottom: true,
                top: false,
            });
        let rotulo = Widget::text("Rotulo").rect(120.0, 20.0, 80.0, 20.0);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![rodape, rotulo]);
        let design = layout(&root, area_de(&root));
        let maior = anchors_de(&design, &root, RectF::new(0.0, 0.0, 560.0, 840.0));
        assert_eq!(maior[0], RectF::new(0.0, 0.0, 560.0, 840.0));
        // left+right esticam, bottom desce junto com a janela.
        assert_eq!(maior[1], RectF::new(120.0, 780.0, 320.0, 40.0));
        // Sem âncora, o rótulo continua no topo do design.
        assert_eq!(maior[2], RectF::new(120.0, 20.0, 80.0, 20.0));
        // Janela do tamanho exato do design não move nada.
        let igual = anchors_de(&design, &root, RectF::new(0.0, 0.0, 360.0, 640.0));
        assert_eq!(igual, design);
    }

    /// O `(x, y)` do design é local ao pai — é assim que o canvas coloca um componente dentro
    /// de um container. No desenho o neto herda o canto da caixa (40+120, 40+20); a caixa
    /// estica de 200 para 400 com left+right e o botão, ancorado só à direita, acompanha a
    /// borda continuando a 20 px dela.
    #[test]
    fn ancora_filha_segue_o_container_ancorado() {
        let dentro = Widget::button("Dentro")
            .rect(120.0, 20.0, 60.0, 30.0)
            .anchors(Anchors {
                right: true,
                ..Default::default()
            });
        let caixa = Widget::container("Caixa")
            .rect(40.0, 40.0, 200.0, 120.0)
            .anchors(Anchors {
                left: true,
                right: true,
                ..Default::default()
            })
            .children(vec![dentro]);
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![caixa]);
        let design = layout(&root, area_de(&root));
        assert_eq!(design[2], RectF::new(160.0, 60.0, 60.0, 30.0));
        let largo = anchors_de(&design, &root, RectF::new(0.0, 0.0, 560.0, 640.0));
        assert_eq!(largo[1], RectF::new(40.0, 40.0, 400.0, 120.0));
        // 440 (borda da caixa esticada) - 60 (largura) - 20 (folga) = 360.
        assert_eq!(largo[2], RectF::new(360.0, 60.0, 60.0, 30.0));
    }

    /// A conta inteira do app, pela porta que o `gpu` e a sonda usam. Foi aqui que a fase
    /// anterior quebrou as âncoras sem querer: quando o root passou a medir a janela, o rect
    /// de base do documento virou o próprio `area` e a conta de borda virou identidade — a
    /// tela gerada acompanhava o flex, mas ficava parada no resto.
    #[test]
    fn a_janela_estica_quem_tem_ancora_pela_conta_do_app() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![
                Widget::button("Rodape")
                    .rect(20.0, 580.0, 320.0, 40.0)
                    .anchors(Anchors {
                        left: true,
                        top: false,
                        right: true,
                        bottom: true,
                    }),
                Widget::text("Rotulo").rect(20.0, 20.0, 80.0, 20.0),
            ]);
        let (na_janela, pais) = resolve_na_janela(&root, RectF::new(0.0, 0.0, 560.0, 840.0));
        assert_eq!(pais.len(), 3);
        assert_eq!(na_janela[0], RectF::new(0.0, 0.0, 560.0, 840.0));
        assert_eq!(na_janela[1], RectF::new(20.0, 780.0, 520.0, 40.0));
        // Sem âncora, o rótulo continua onde foi desenhado.
        assert_eq!(na_janela[2], RectF::new(20.0, 20.0, 80.0, 20.0));
    }

    /// Janela igual ao desenho é o caminho de uma passada só: a tela sai exatamente como o
    /// documento, e é isso que deixa a prancheta em coordenadas absolutas quando não há prévia.
    #[test]
    fn a_janela_do_tamanho_do_desenho_deixa_a_tela_no_desenho() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .children(vec![
                Widget::button("Rodape")
                    .rect(20.0, 580.0, 320.0, 40.0)
                    .anchors(Anchors {
                        left: true,
                        top: false,
                        right: true,
                        bottom: true,
                    }),
            ]);
        let (mesmo, _) = resolve_na_janela(&root, area_de(&root));
        assert_eq!(mesmo, layout(&root, area_de(&root)));
    }

    /// O flex de um container aninhado resolve contra a janela. A barra tem âncora left+right,
    /// então a passada de âncora a estica de 200 para 400, e o item de 50% mede a barra
    /// esticada — as duas contas precisam compor, uma depois da outra.
    #[test]
    fn o_flex_de_um_container_aninhado_resolve_contra_a_janela() {
        let item = |nome: &str| {
            Widget::button(nome)
                .rect(0.0, 0.0, 90.0, 30.0)
                .layout(aether_core::LayoutConstraints {
                    width: percentual(50.0),
                    height: px(30.0),
                    ..Default::default()
                })
        };
        let barra = |nome: &str, ancorada: bool| {
            let mut w = Widget::container(nome)
                .rect(40.0, 100.0, 200.0, 60.0)
                .layout(aether_core::LayoutConstraints {
                    flex: true,
                    flex_direction: aether_core::FlexDirection::Column,
                    ..Default::default()
                })
                .children(vec![item("Item")]);
            if ancorada {
                w = w.anchors(Anchors {
                    left: true,
                    top: false,
                    right: true,
                    bottom: false,
                });
            }
            w
        };
        let raiz_de = |barra: Widget| {
            Widget::container("Root")
                .rect(0.0, 0.0, 360.0, 640.0)
                .children(vec![barra])
        };
        // Barra absoluta: 200 px nos dois tamanhos de janela, o item fica em 100.
        let root = raiz_de(barra("Barra", false));
        let no_desenho = resolve_na_janela(&root, area_de(&root)).0;
        let na_janela = resolve_na_janela(&root, RectF::new(0.0, 0.0, 560.0, 640.0)).0;
        assert_eq!(no_desenho[2], RectF::new(40.0, 100.0, 100.0, 30.0));
        assert_eq!(na_janela[2], RectF::new(40.0, 100.0, 100.0, 30.0));
        // Barra ancorada nas laterais: a janela de 560 soma 200 px à caixa de 200 e o item de
        // 50% acompanha a largura nova — é a passada de âncora servindo de base ao flex.
        let root = raiz_de(barra("Barra", true));
        let na_janela = resolve_na_janela(&root, RectF::new(0.0, 0.0, 560.0, 640.0)).0;
        assert_eq!(na_janela[1], RectF::new(40.0, 100.0, 400.0, 60.0));
        assert_eq!(na_janela[2], RectF::new(40.0, 100.0, 200.0, 30.0));
    }

    /// Âncora e flex no mesmo componente: quem é item de container flex fica com o rect do
    /// Taffy, porque a passada de âncora parte do documento e anularia a distribuição.
    #[test]
    fn o_filho_flex_vence_a_propria_ancora_na_conta_do_app() {
        let item = Widget::button("Item")
            .rect(0.0, 0.0, 120.0, 40.0)
            .anchors(Anchors {
                left: true,
                top: false,
                right: true,
                bottom: false,
            })
            .layout(aether_core::LayoutConstraints {
                width: percentual(50.0),
                height: px(40.0),
                ..Default::default()
            });
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![item]);
        let na_janela = resolve_na_janela(&root, RectF::new(0.0, 0.0, 560.0, 640.0)).0;
        // 50% da janela (280), não a caixa esticada pela âncora (560 - 120 = 440).
        assert_eq!(na_janela[1], RectF::new(0.0, 0.0, 280.0, 40.0));
    }

    /// Absolute dentro de item de flex: a `Caixa` não ligou flex, mas mora num rect que o
    /// Taffy decidiu — ela desceu para baixo do `Topo` em vez de ficar no `(0, 0)` desenhado.
    /// Se o filho dela continuasse na conta do documento, se descolava da própria caixa.
    #[test]
    fn absoluto_dentro_de_item_de_flex_acompanha_a_caixa_nova() {
        let dentro = Widget::button("Dentro").rect(10.0, 10.0, 60.0, 30.0);
        let medida = |w: f32, h: f32| aether_core::LayoutConstraints {
            width: px(w),
            height: px(h),
            ..Default::default()
        };
        let caixa = Widget::container("Caixa")
            .rect(0.0, 0.0, 120.0, 50.0)
            .layout(medida(120.0, 50.0))
            .children(vec![dentro]);
        let topo = Widget::text("Topo")
            .rect(0.0, 0.0, 120.0, 60.0)
            .layout(medida(120.0, 60.0));
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                gap: 20.0,
                ..Default::default()
            })
            .children(vec![topo, caixa]);
        let na_janela = resolve_na_janela(&root, area_de(&root)).0;
        assert_eq!(na_janela[1], RectF::new(0.0, 0.0, 120.0, 60.0));
        // A caixa desce 80 px (o Topo + o gap) mesmo com o desenho mandando ela para o topo.
        assert_eq!(na_janela[2], RectF::new(0.0, 80.0, 120.0, 50.0));
        assert_eq!(na_janela[3], RectF::new(10.0, 90.0, 60.0, 30.0));
    }

    /// A mesma herança com a janela **maior** que o desenho, que é onde ela se paga: o
    /// `justify_content` do root redistribui com a altura nova, a caixa desce, e o neto
    /// absoluto — filho de um item que não ligou flex — só sai do lugar se a regra desceu da
    /// caixa para ele. Sem a herança ele fica na caixa velha e se descola dela.
    #[test]
    fn o_neto_absoluto_acompanha_a_caixa_que_o_flex_empurrou() {
        let dentro = Widget::button("Dentro").rect(10.0, 10.0, 60.0, 30.0);
        let fixo = |w: f32, h: f32| aether_core::LayoutConstraints {
            width: px(w),
            height: px(h),
            ..Default::default()
        };
        let caixa = Widget::container("Caixa")
            .rect(0.0, 0.0, 120.0, 50.0)
            .layout(fixo(120.0, 50.0))
            .children(vec![dentro]);
        let topo = Widget::text("Topo")
            .rect(0.0, 0.0, 120.0, 60.0)
            .layout(fixo(120.0, 60.0));
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                justify_content: aether_core::JustifyContent::Center,
                ..Default::default()
            })
            .children(vec![topo, caixa]);
        // Centro de 640 com 110 de conteúdo: o bloco começa em 265, a caixa fica em 325.
        let no_desenho = resolve_na_janela(&root, area_de(&root)).0;
        assert_eq!(no_desenho[2], RectF::new(0.0, 325.0, 120.0, 50.0));
        assert_eq!(no_desenho[3], RectF::new(10.0, 335.0, 60.0, 30.0));
        // Janela mais alta desloca o centro para 365, e o botão tem que descer junto.
        let na_janela = resolve_na_janela(&root, RectF::new(0.0, 0.0, 360.0, 840.0)).0;
        assert_eq!(na_janela[2], RectF::new(0.0, 425.0, 120.0, 50.0));
        assert_eq!(
            na_janela[3],
            RectF::new(10.0, 435.0, 60.0, 30.0),
            "o neto acompanha a caixa, não o documento"
        );
    }

    fn px(valor: f32) -> aether_core::Dimension {
        aether_core::Dimension::Px(valor)
    }

    fn percentual(valor: f32) -> aether_core::Dimension {
        aether_core::Dimension::Percent(valor)
    }

    fn rect_of_na(widget: &Widget, name: &str, area: RectF) -> RectF {
        let mut flat = Vec::new();
        flatten(widget, &mut flat);
        let rects = layout(widget, area);
        let index = flat
            .iter()
            .position(|w| w.name == name)
            .expect("componente");
        rects[index]
    }

    /// O `x`/`y` do design é o que o caminho absoluto obedece; dentro do flex é o
    /// Taffy que posiciona, então o valor declarado não pode aparecer no rect.
    #[test]
    fn o_container_flex_empilha_os_filhos_com_gap() {
        let um = Widget::button("Um").rect(0.0, 0.0, 360.0, 100.0).layout(
            aether_core::LayoutConstraints {
                width: px(360.0),
                height: px(100.0),
                ..Default::default()
            },
        );
        let dois = Widget::button("Dois")
            .rect(900.0, 900.0, 360.0, 100.0)
            .layout(aether_core::LayoutConstraints {
                width: px(360.0),
                height: px(100.0),
                ..Default::default()
            });
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                gap: 8.0,
                ..Default::default()
            })
            .children(vec![um, dois]);
        assert_eq!(rect_of(&root, "Um"), RectF::new(0.0, 0.0, 360.0, 100.0));
        assert_eq!(rect_of(&root, "Dois"), RectF::new(0.0, 108.0, 360.0, 100.0));
    }

    /// É este teste que dá sentido a "responsivo": o percentual é medido contra a
    /// janela atual, não contra o 360×640 que o documento tinha quando foi desenhado.
    #[test]
    fn o_filho_em_percentual_medida_a_janela_e_nao_o_desenho() {
        let filho = Widget::button("Filho").rect(0.0, 0.0, 180.0, 60.0).layout(
            aether_core::LayoutConstraints {
                width: percentual(50.0),
                height: px(60.0),
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![filho]);
        let estreita = rect_of_na(&root, "Filho", RectF::new(0.0, 0.0, 360.0, 640.0));
        let larga = rect_of_na(&root, "Filho", RectF::new(0.0, 0.0, 720.0, 640.0));
        assert_eq!(estreita.width, 180.0, "{estreita:?}");
        assert_eq!(larga.width, 360.0, "{larga:?}");
    }

    /// `align_items` é `Stretch` no padrão do design: um filho de largura `Auto`
    /// preenche a coluna, que é o jeito Delphi de um painel ter botões de largura total.
    #[test]
    fn o_filho_com_largura_auto_esticna_no_container_em_coluna() {
        let filho = Widget::button("Filho").rect(0.0, 0.0, 120.0, 40.0).layout(
            aether_core::LayoutConstraints {
                height: px(40.0),
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![filho]);
        assert_eq!(
            rect_of_na(&root, "Filho", RectF::new(0.0, 0.0, 360.0, 640.0)).width,
            360.0
        );
        assert_eq!(
            rect_of_na(&root, "Filho", RectF::new(0.0, 0.0, 720.0, 640.0)).width,
            720.0
        );
    }

    #[test]
    fn o_space_between_afasta_os_filhos_na_linha() {
        let um = Widget::button("Um").rect(0.0, 0.0, 60.0, 40.0).layout(
            aether_core::LayoutConstraints {
                width: px(60.0),
                height: px(40.0),
                ..Default::default()
            },
        );
        let dois = Widget::button("Dois")
            .rect(900.0, 900.0, 60.0, 40.0)
            .layout(aether_core::LayoutConstraints {
                width: px(60.0),
                height: px(40.0),
                ..Default::default()
            });
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Row,
                justify_content: aether_core::JustifyContent::SpaceBetween,
                ..Default::default()
            })
            .children(vec![um, dois]);
        assert_eq!(rect_of(&root, "Um").x, 0.0);
        assert_eq!(rect_of(&root, "Dois").x, 300.0);
    }

    #[test]
    fn o_padding_do_container_flex_empurra_os_filhos() {
        let filho = Widget::button("Filho").rect(0.0, 0.0, 360.0, 50.0).layout(
            aether_core::LayoutConstraints {
                width: px(360.0),
                height: px(50.0),
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                padding: aether_core::Edges {
                    top: 12.0,
                    ..aether_core::Edges::zero()
                },
                ..Default::default()
            })
            .children(vec![filho]);
        assert_eq!(rect_of(&root, "Filho").y, 12.0);
    }

    /// Âncora e flex são dois donos do mesmo retângulo. Quem é filho de container
    /// flex já veio do Taffy, e a âncora declarada no desenho não pode esticá-lo.
    #[test]
    fn a_ancora_nao_mexe_no_filho_de_container_flex() {
        let filho = Widget::button("Filho")
            .rect(120.0, 580.0, 120.0, 40.0)
            .anchors(Anchors {
                left: true,
                right: true,
                bottom: true,
                top: false,
            })
            .layout(aether_core::LayoutConstraints {
                width: px(120.0),
                height: px(40.0),
                ..Default::default()
            });
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![filho]);
        let design = layout(&root, area_de(&root));
        let maior = anchors_de(&design, &root, RectF::new(0.0, 0.0, 560.0, 840.0));
        assert_eq!(maior[1], RectF::new(0.0, 0.0, 120.0, 40.0));
    }

    /// O flex é opt-in: um documento que nunca pediu flex continua absoluto mesmo
    /// com `flex_direction` e `gap` escritos no arquivo, que é o estado de todo
    /// `.aether` gravado antes desta fase.
    #[test]
    fn sem_flex_ligado_direcao_e_gap_nao_mexem_na_tela() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex_direction: aether_core::FlexDirection::Column,
                gap: 40.0,
                ..Default::default()
            })
            .children(vec![Widget::button("Um").rect(10.0, 20.0, 60.0, 30.0)]);
        assert_eq!(rect_of(&root, "Um"), RectF::new(10.0, 20.0, 60.0, 30.0));
    }

    /// `padding` é o campo que a guarda realmente protege. O design o grava em todo
    /// documento — inclusive em quem nunca pediu flex — e num container de filhos
    /// absolutos ele entraria no estilo e moveria a tela que o autor desenhou no lugar.
    /// Direção e gap não pegam em filho absoluto; padding pega.
    #[test]
    fn o_padding_de_um_container_sem_flex_nao_move_os_filhos() {
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                padding: aether_core::Edges::all(24.0),
                ..Default::default()
            })
            .children(vec![Widget::button("Um").rect(10.0, 20.0, 60.0, 30.0)]);
        assert_eq!(rect_of(&root, "Um"), RectF::new(10.0, 20.0, 60.0, 30.0));
    }

    /// `max_width` é o freio do stretch: sem ele um filho de largura `Auto` preenche
    /// a janela inteira, com ele para no teto declarado no desenho.
    #[test]
    fn o_max_width_corta_o_filho_que_esticaria() {
        let filho = Widget::button("Filho").rect(0.0, 0.0, 120.0, 40.0).layout(
            aether_core::LayoutConstraints {
                height: px(40.0),
                max_width: px(200.0),
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![filho]);
        assert_eq!(
            rect_of_na(&root, "Filho", RectF::new(0.0, 0.0, 360.0, 640.0)).width,
            200.0
        );
    }

    /// `flex_grow` é o que ocupa a sobra do eixo principal: sem ele um item de
    /// largura `Auto` vale zero e a linha sobra vazia ao lado do item fixo.
    #[test]
    fn o_flex_grow_ocupa_a_sobra_da_linha() {
        let fixo = Widget::button("Fixo").rect(0.0, 0.0, 100.0, 40.0).layout(
            aether_core::LayoutConstraints {
                width: px(100.0),
                height: px(40.0),
                ..Default::default()
            },
        );
        let livre = Widget::button("Livre").rect(0.0, 0.0, 0.0, 40.0).layout(
            aether_core::LayoutConstraints {
                height: px(40.0),
                flex_grow: 1.0,
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Row,
                ..Default::default()
            })
            .children(vec![fixo, livre]);
        assert_eq!(rect_of(&root, "Fixo"), RectF::new(0.0, 0.0, 100.0, 40.0));
        assert_eq!(rect_of(&root, "Livre"), RectF::new(100.0, 0.0, 260.0, 40.0));
    }

    #[test]
    fn a_margem_do_item_filho_afasta_do_pai() {
        let filho = Widget::button("Filho").rect(0.0, 0.0, 360.0, 50.0).layout(
            aether_core::LayoutConstraints {
                width: px(360.0),
                height: px(50.0),
                margin: aether_core::Edges {
                    top: 10.0,
                    ..aether_core::Edges::zero()
                },
                ..Default::default()
            },
        );
        let root = Widget::container("Root")
            .rect(0.0, 0.0, 360.0, 640.0)
            .layout(aether_core::LayoutConstraints {
                flex: true,
                flex_direction: aether_core::FlexDirection::Column,
                ..Default::default()
            })
            .children(vec![filho]);
        assert_eq!(rect_of(&root, "Filho"), RectF::new(0.0, 10.0, 360.0, 50.0));
    }
}
