//! Sonda do app gerado: dirige o mesmo caminho de código da janela — hit-test,
//! interação, despacho de handler, roteamento e cena pintada — sem abrir janela,
//! sem GPU e sem tocar no mouse do usuário. É o que valida ação, destino e cor.

use std::collections::HashMap;

use aether_core::Color;

use crate::app::{App, NavAction, ScreenFn, seed_state};
use crate::data::Dataset;
use crate::interact::{self, Fired, Interaction};
use crate::layout::{RectF, flatten, parents_of};
use crate::router::{Router, mesclar_estado};
use crate::scene::{Scene, TextSpec};
use crate::style::StyleContext;
use crate::toque::{Lado, Tocavel};
use crate::widget::{Widget, WidgetKind};

/// Cor composta do que foi pintado antes do texto — o fundo real da letra.
fn fundo_sob(scene: &Scene, spec: &TextSpec) -> Option<[f32; 4]> {
    let centro = spec.rect.center();
    let mut base = [0.0f32; 4];
    let mut pintado = false;
    for quad in scene
        .quads
        .iter()
        .filter(|quad| quad.rect.contains(centro.0, centro.1))
    {
        let alpha = quad.fill[3].clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        for (canal, fundo) in base.iter_mut().take(3).enumerate() {
            *fundo = quad.fill[canal] * alpha + *fundo * (1.0 - alpha);
        }
        base[3] = (base[3] + alpha).clamp(0.0, 1.0);
        pintado = true;
    }
    pintado.then_some(base)
}

/// Razão de contraste WCAG entre tinta e fundo: 1 é invisível, 21 é preto no branco.
/// A fórmula mora no auditor — o relatório e a sonda têm de discordar nunca.
pub fn contraste(tinta: [f32; 4], fundo: [f32; 4]) -> f32 {
    aether_core::auditoria::contraste(tinta, fundo)
}

/// As páginas que precisam estar na frente para `alvo` aparecer: o controle e o número da aba.
fn abas_ate(widget: &Widget, alvo: &str) -> Option<Vec<(String, usize)>> {
    if widget.name == alvo {
        return Some(Vec::new());
    }
    widget
        .children
        .iter()
        .enumerate()
        .find_map(|(ordem, filho)| {
            let mut caminho = abas_ate(filho, alvo)?;
            if widget.kind == WidgetKind::PageControl {
                caminho.push((widget.name.clone(), ordem));
            }
            Some(caminho)
        })
}

fn achatados(root: &Widget) -> Vec<&Widget> {
    let mut out = Vec::new();
    flatten(root, &mut out);
    out
}

fn retangulos(root: &Widget, area: RectF, scrolls: &[(usize, f32)]) -> Vec<RectF> {
    let (ancorado, pais) = crate::layout::resolve_na_janela(root, area);
    crate::layout::apply_scroll(&ancorado, &pais, scrolls)
}

/// Um campo de texto à vista — onde o celular abre o teclado.
#[derive(Debug, Clone)]
pub struct Campo {
    pub nome: String,
    pub rect: RectF,
    pub texto: String,
    pub varias_linhas: bool,
}

/// O app aberto em modo teste.
pub struct Probe {
    root: Widget,
    app: App,
    inter: Interaction,
    router: Router,
    area: RectF,
}

impl Probe {
    /// Uma tela só, como o `run_styled` do app gerado de documento único.
    pub fn tela(mut root: Widget, context: &StyleContext) -> Self {
        context.resolve(&mut root);
        let mut state = HashMap::new();
        seed_state(&root, &mut state);
        let area = RectF::new(0.0, 0.0, root.width.max(1.0), root.height.max(1.0));
        Self {
            root,
            app: App::new(state),
            inter: Interaction::default(),
            router: Router::novo("", Vec::new()),
            area,
        }
    }

    /// O projeto inteiro, como o `run_project_data` do app gerado de um manifesto.
    pub fn projeto(
        start: &str,
        screens: &[(&str, ScreenFn)],
        fontes: Vec<(&str, Dataset)>,
    ) -> Self {
        let registro: Vec<(String, ScreenFn)> = screens
            .iter()
            .map(|(nome, build)| (nome.to_string(), *build))
            .collect();
        Self::com_router(Router::novo(start, registro), fontes)
    }

    /// O projeto ainda só desenhado: mesma sonda, mas as telas vêm do `.aether`
    /// com a ação declarada em vez do código gerado.
    pub fn desenho(
        start: &str,
        docs: &[(&str, aether_core::DesignDocument)],
        fontes: Vec<(&str, Dataset)>,
    ) -> Self {
        let registro: Vec<(String, aether_core::DesignDocument)> = docs
            .iter()
            .map(|(nome, doc)| (nome.to_string(), doc.clone()))
            .collect();
        Self::com_router(crate::design::router_dos_desenhos(start, &registro), fontes)
    }

    fn com_router(router: Router, fontes: Vec<(&str, Dataset)>) -> Self {
        let root = router
            .abrir_inicio()
            .expect("o projeto precisa de ao menos uma tela");
        let mut state = HashMap::new();
        seed_state(&root, &mut state);
        let abertas: HashMap<String, Dataset> = fontes
            .into_iter()
            .map(|(nome, dataset)| (nome.to_string(), dataset))
            .collect();
        let mut app = App::new(state);
        app.datasets = abertas;
        if app.tem_fontes() {
            app.aplicar_ligacoes(&root);
        }
        let area = RectF::new(0.0, 0.0, root.width.max(1.0), root.height.max(1.0));
        Self {
            root,
            app,
            inter: Interaction::default(),
            router,
            area,
        }
    }

    /// Área útil da janela — é o que as âncoras perseguem.
    pub fn com_area(&mut self, largura: f32, altura: f32) -> &mut Self {
        self.area = RectF::new(0.0, 0.0, largura.max(1.0), altura.max(1.0));
        self
    }

    pub fn tela_atual(&self) -> &str {
        self.router.atual()
    }

    pub fn historico(&self) -> &[String] {
        self.router.historico()
    }

    pub fn mensagem(&self) -> Option<&str> {
        self.app.message.as_deref()
    }

    pub fn texto(&self, widget: &str) -> Option<String> {
        self.app.text(widget).map(str::to_string)
    }

    pub fn valor(&self, widget: &str) -> Option<f64> {
        self.app.value(widget)
    }

    pub fn checado(&self, widget: &str) -> Option<bool> {
        self.app.checked(widget)
    }

    /// Cursor da fonte: (registro, total).
    pub fn registro(&self, fonte: &str) -> Option<(usize, usize)> {
        self.app.fonte(fonte).map(|dataset| dataset.posicao())
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn cena(&self) -> Scene {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        crate::scene::build(&self.root, &flat, &rects, &self.app, &self.inter)
    }

    /// O retângulo pintado do componente, já com âncora e scroll.
    pub fn retangulo(&self, widget: &str) -> Option<RectF> {
        let flat = achatados(&self.root);
        let index = flat.iter().position(|w| w.name == widget)?;
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        Some(rects[index])
    }

    /// Cor com que a letra deste componente foi para a cena.
    pub fn cor_do_texto(&self, widget: &str) -> Option<[f32; 4]> {
        let spec = self
            .cena()
            .texts
            .into_iter()
            .find(|spec| dono_do_texto(spec) == widget)?;
        Some(spec.color)
    }

    /// O corpo de letra pintado de cada componente da tela, sem repetir nomes.
    pub fn letras(&self) -> Vec<(String, f32)> {
        let mut out: Vec<(String, f32)> = Vec::new();
        for spec in self.cena().texts {
            let dono = dono_do_texto(&spec).to_string();
            if !out.iter().any(|(nome, _)| *nome == dono) {
                out.push((dono, spec.size));
            }
        }
        out
    }

    /// O desenho apagou o componente (`enabled = false`)?
    pub fn desabilitado(&self, widget: &str) -> bool {
        let flat = achatados(&self.root);
        flat.iter()
            .find(|w| w.name == widget)
            .is_some_and(|w| !w.props.enabled)
    }

    /// Contraste real entre a letra e o que foi pintado atrás dela.
    pub fn contraste(&self, widget: &str) -> Option<f32> {
        let scene = self.cena();
        let spec = scene
            .texts
            .iter()
            .find(|spec| dono_do_texto(spec) == widget)?;
        let fundo = fundo_sob(&scene, spec)?;
        Some(contraste(spec.color, fundo))
    }

    /// Corpo da letra que foi para a cena — é o que decide o contraste exigido.
    pub fn tamanho_da_letra(&self, widget: &str) -> Option<f32> {
        let scene = self.cena();
        let spec = scene
            .texts
            .iter()
            .find(|spec| dono_do_texto(spec) == widget)?;
        Some(spec.size)
    }

    /// Cor de fundo resolvida do componente (sem a mistura com o pai).
    pub fn cor_do_fundo(&self, widget: &str) -> Option<Color> {
        let flat = achatados(&self.root);
        let widget = flat.iter().find(|w| w.name == widget)?;
        Some(
            widget
                .style_for(!widget.props.enabled, false, false, false)
                .background,
        )
    }

    // ---------- Quem dirige o app de fora, por ponto: o espelho no celular ----------

    /// O dedo encostou.
    pub fn baixo(&mut self, ponto: (f32, f32)) -> &mut Self {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, ponto);
        self.despachar(fired);
        self.pressionar_em(ponto)
    }

    /// O dedo andou sem levantar.
    pub fn mover(&mut self, ponto: (f32, f32)) -> &mut Self {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, ponto);
        self.despachar(fired);
        self
    }

    /// O dedo saiu.
    pub fn cima(&mut self, ponto: (f32, f32)) -> &mut Self {
        self.soltar_em(ponto);
        // Sem mouse não há o que continuar "por cima" depois do toque.
        self.inter.hovered = None;
        self
    }

    /// `true` enquanto o toque em curso arrasta um controle — aí o gesto não rola a tela.
    pub fn arrastando_controle(&self) -> bool {
        self.inter.slider_drag.is_some()
    }

    /// Largura e altura em que a tela é desenhada.
    pub fn tamanho(&self) -> (f32, f32) {
        (self.area.width, self.area.height)
    }

    /// Os campos de texto que estão à vista e aceitam digitação.
    pub fn campos(&self) -> Vec<Campo> {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let mostra = interact::na_tela(&flat, &self.app);
        flat.iter()
            .enumerate()
            .filter(|(index, widget)| {
                matches!(widget.kind, WidgetKind::TextInput | WidgetKind::Memo)
                    && mostra[*index]
                    && widget.props.enabled
            })
            .map(|(index, widget)| Campo {
                nome: widget.name.clone(),
                rect: rects[index],
                texto: self.app.text(&widget.name).unwrap_or_default().to_string(),
                varias_linhas: widget.kind == WidgetKind::Memo,
            })
            .collect()
    }

    /// Troca o texto inteiro de um campo, como o teclado do celular entrega.
    pub fn preencher(&mut self, widget: &str, texto: &str) -> &mut Self {
        let flat = achatados(&self.root);
        let Some(indice) = flat.iter().position(|w| w.name == widget) else {
            return self;
        };
        let atual = self.app.text(widget).map_or(0, str::len);
        self.inter.focused = Some(indice);
        self.inter.selection = Some((0, atual));
        self.inter.caret = 0;
        let fired =
            interact::type_text(&mut self.app, flat[indice], &mut self.inter, indice, texto);
        self.despachar(fired);
        self
    }

    /// Vai para uma tela por fora do app, como quem troca de aba no editor.
    pub fn mostrar(&mut self, tela: &str) -> &mut Self {
        if self.router.atual() != tela {
            // Empilha, para o **Voltar** da tela aberta assim ter para onde ir.
            self.app.nav = Some(NavAction::Push(tela.to_string()));
            self.despachar(Vec::new());
        }
        self
    }

    /// Recarregamento sem perder o lugar: volta à tela e ao histórico em que `anterior`
    /// estava e devolve o que foi digitado ou marcado. O que o desenho mudou vale o
    /// desenho.
    pub fn retomar(&mut self, anterior: &Probe) -> &mut Self {
        let mut caminho = anterior.router.historico().to_vec();
        caminho.push(anterior.router.atual().to_string());
        for (casa, tela) in caminho.into_iter().enumerate() {
            self.app.nav = Some(if casa == 0 {
                NavAction::Goto(tela)
            } else {
                NavAction::Push(tela)
            });
            self.despachar(Vec::new());
        }
        self.app.message = None;
        self.router.herdar(&anterior.router);
        if self.router.atual() != anterior.router.atual() {
            return self;
        }
        let (mut antes, mut agora) = (HashMap::new(), HashMap::new());
        seed_state(&anterior.root, &mut antes);
        seed_state(&self.root, &mut agora);
        self.app.state = mesclar_estado(&antes, agora, &anterior.app.state);
        if achatados(&self.root).len() == achatados(&anterior.root).len() {
            self.inter.scrolls = anterior.inter.scrolls.clone();
        }
        self
    }

    /// O mesmo caminho do `Runner`: handler, refresh das ligações e navegação.
    fn despachar(&mut self, fired: Vec<Fired>) {
        let flat = achatados(&self.root);
        for ev in fired {
            crate::action::atender_evento(flat[ev.widget], ev.event, &mut self.app);
        }
        if self.app.fontes_mudaram() {
            self.app.aplicar_ligacoes(&self.root);
        }
        if let Some(root) = self.router.atender(&mut self.app) {
            self.root = root;
            self.inter = Interaction::default();
            if self.app.tem_fontes() {
                self.app.aplicar_ligacoes(&self.root);
            }
        }
    }

    fn ponto(&self, widget: &str) -> (f32, f32) {
        self.retangulo(widget)
            .unwrap_or_else(|| panic!("o componente {widget} não está na tela"))
            .center()
    }

    /// Passa o mouse por cima — é o que liga a variante `hover:`.
    pub fn passear(&mut self, widget: &str) -> &mut Self {
        let ponto = self.ponto(widget);
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, ponto);
        self.despachar(fired);
        self
    }

    pub fn pressionar(&mut self, widget: &str) -> &mut Self {
        let ponto = self.ponto(widget);
        self.pressionar_em(ponto)
    }

    /// Aperta a aba `casa` da tira de um `PageControl`. O centro do controle é o corpo da página,
    /// e o corpo não responde a clique — por isso virar aba precisa do retângulo da aba, não do
    /// `pressionar`. É o mesmo retângulo que a pintura usa, vindo de `layout::abas_do`.
    pub fn pressionar_aba(&mut self, widget: &str, casa: usize) -> &mut Self {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let indice = flat
            .iter()
            .position(|w| w.name == widget)
            .unwrap_or_else(|| panic!("o componente {widget} não está na tela"));
        let Some(aba) = interact::abas_do(flat[indice], rects[indice])
            .into_iter()
            .nth(casa)
        else {
            panic!("o controle {widget} não tem a aba {casa}");
        };
        self.pressionar_em(aba.center())
    }

    /// A aba que está na frente num `PageControl`, lida do estado do app — o que a pintura mostra.
    pub fn aba_da_frente(&self, widget: &str) -> Option<usize> {
        let flat = achatados(&self.root);
        let indice = flat.iter().position(|w| w.name == widget)?;
        interact::aba_da_frente(flat[indice], &self.app)
    }

    fn pressionar_em(&mut self, ponto: (f32, f32)) -> &mut Self {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::pointer_down(&mut self.inter, &flat, &rects, &mut self.app, ponto);
        self.despachar(fired);
        self
    }

    pub fn soltar(&mut self, widget: &str) -> &mut Self {
        let ponto = self.ponto(widget);
        self.soltar_em(ponto)
    }

    fn soltar_em(&mut self, ponto: (f32, f32)) -> &mut Self {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let pais = parents_of(&self.root);
        let fired =
            interact::pointer_up(&mut self.inter, &flat, &rects, &pais, &mut self.app, ponto);
        self.despachar(fired);
        self
    }

    /// Clique completo: passa, aperta e solta no centro do componente.
    pub fn clicar(&mut self, widget: &str) -> &mut Self {
        self.passear(widget);
        self.pressionar(widget);
        self.soltar(widget)
    }

    /// Mantém o dedo em cima por `segundos` sem esperar de verdade: envelhece a pressão
    /// registrada, então o `soltar` encontra um toque longo.
    pub fn segurar(&mut self, segundos: f64) -> &mut Self {
        self.inter.envelhecer_pressao(segundos);
        self
    }

    /// Toque longo: aperta, passa do limite e solta no mesmo ponto. É o gesto que dispara o
    /// `onLongPress` em vez do `onClick`.
    pub fn pressionar_longo(&mut self, widget: &str) -> &mut Self {
        self.passear(widget);
        self.pressionar(widget);
        self.segurar(interact::PRESSAO_LONGA + 0.1);
        self.soltar(widget)
    }

    /// As linhas que uma lista mostra na tela, na ordem de pintura — é o que prova que
    /// o `ListView` está lendo a coluna da fonte, não os itens do desenho.
    pub fn linhas(&self, widget: &str) -> Vec<String> {
        self.cena()
            .texts
            .iter()
            .filter(|spec| dono_do_texto(spec) == widget)
            .map(|spec| spec.text.clone())
            .collect()
    }

    /// O ponto da linha `n` de uma lista: altura fixa, a mesma conta da pintura.
    fn ponto_da_linha(&self, widget: &str, linha: usize) -> Option<(f32, f32)> {
        let flat = achatados(&self.root);
        let index = flat.iter().position(|w| w.name == widget)?;
        let caixa = self.retangulo(widget)?;
        let dentro = crate::scene::area_das_linhas(flat[index], caixa);
        Some((
            dentro.x + 4.0,
            dentro.y + (linha as f32 + 0.5) * crate::app::LINHA_DA_LISTA,
        ))
    }

    /// Clique numa linha da lista, que é como se escolhe um registro no DBGrid.
    pub fn clicar_linha(&mut self, widget: &str, linha: usize) -> &mut Self {
        let Some(ponto) = self.ponto_da_linha(widget, linha) else {
            return self;
        };
        self.pressionar_em(ponto);
        self.soltar_em(ponto)
    }

    /// A suspensa aberta deste ComboBox e a contagem de opções dela: a mesma geometria da
    /// pintura e do hit-test, conferida contra a janela e não contra a caixa.
    fn popup_da(&self, widget: &str) -> Option<(RectF, usize)> {
        let flat = achatados(&self.root);
        let index = flat.iter().position(|w| w.name == widget)?;
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let total = crate::app::contagem_da_caixa(flat[index], &self.app);
        Some((interact::popup_rect(&rects[index], total, rects[0]), total))
    }

    /// O ponto da linha `n` da lista suspensa de um ComboBox, com a mesma conta da
    /// pintura e do hit-test: a suspensa rolada pinta a fatia a partir da rolagem, então
    /// a opção é clicada onde ela está desenhada.
    fn ponto_da_opcao(&self, widget: &str, linha: usize) -> Option<(f32, f32)> {
        let (popup, total) = self.popup_da(widget)?;
        let rolagem = self
            .inter
            .combo_scroll
            .min(interact::fundo_da_suspensa(total, popup.height));
        let topo = popup.y + linha as f32 * interact::POPUP_ROW - rolagem;
        // A linha cortada pelo pé da caixa tem o meio fora dela, e o autor bate na parte
        // que está visível. Linha que a suspensa não pinta não tem ponto: clicar nela
        // fecharia a caixa sem escolher nada.
        let de = topo.max(popup.y);
        let ate = (topo + interact::POPUP_ROW).min(popup.bottom());
        if de >= ate {
            return None;
        }
        Some((popup.x + 4.0, (de + ate) / 2.0))
    }

    /// O ponto do meio da suspensa aberta: onde a roda do mouse cai para rolar as opções.
    pub fn ponto_da_suspensa(&self, widget: &str) -> Option<(f32, f32)> {
        let (popup, _) = self.popup_da(widget)?;
        Some((popup.x + popup.width / 2.0, popup.y + popup.height / 2.0))
    }

    /// Abre a suspensa e clica na linha `n`, o gesto do autor no app: numa caixa ligada
    /// à fonte, isso move o cursor do registro como o clique na grade.
    pub fn escolher_caixa(&mut self, widget: &str, linha: usize) -> &mut Self {
        self.pressionar(widget);
        let Some(ponto) = self.ponto_da_opcao(widget, linha) else {
            return self;
        };
        self.pressionar_em(ponto);
        self.soltar_em(ponto)
    }

    /// Bate numa ação como o autor bateria: num ComboBox um clique só abre a caixa,
    /// então a sonda abre e escolhe uma linha que a suspensa pinta.
    pub fn agir(&mut self, widget: &str) -> &mut Self {
        let flat = achatados(&self.root);
        let Some(index) = flat.iter().position(|w| w.name == widget) else {
            return self;
        };
        if flat[index].kind != WidgetKind::ComboBox {
            return self.clicar(widget);
        }
        let total = crate::app::contagem_da_caixa(flat[index], &self.app);
        let marcada = self.app.selected(widget).unwrap_or(0);
        if total < 2 {
            return self.escolher_caixa(widget, 0);
        }
        // A suspensa pinta só o que cabe na janela — abaixo da caixa, ou acima quando
        // embaixo não tem espaço — então a escolha tem de cair numa linha pintada: do
        // contrário o clique fecharia a caixa sem escolher nada e a validação veria uma
        // ação que não faz nada.
        let Some((popup, _)) = self.popup_da(widget) else {
            return self;
        };
        let cabem = interact::fatia_da_suspensa(total, 0.0, popup.height)
            .1
            .max(1);
        let escolha = (0..cabem).find(|linha| *linha != marcada).unwrap_or(0);
        self.escolher_caixa(widget, escolha)
    }

    /// Desliza o dedo de lado em cima do componente. O meio dele pode estar coberto por
    /// quem fica com o gesto (abas, por exemplo), então procura de alto a baixo um lugar onde
    /// o gesto chega nele.
    pub fn deslizar_sobre(&mut self, widget: &str, lado: Lado) -> &mut Self {
        let meio = self.ponto(widget);
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let ponto = flat
            .iter()
            .position(|w| w.name == widget)
            .and_then(|index| {
                let rect = rects[index];
                std::iter::once(meio.1)
                    .chain((1..20).map(|parte| rect.y + rect.height * parte as f32 / 20.0))
                    .map(|y| (meio.0, y))
                    .find(|ponto| {
                        interact::alvo_do_deslizar(&flat, &rects, &self.app, *ponto, lado)
                            .is_some_and(|(alvo, _)| alvo == index)
                    })
            });
        Tocavel::deslizar(self, ponto.unwrap_or(meio), lado);
        self
    }

    /// Faz o gesto que dispara o evento: é como a validação percorre as ações do desenho.
    pub fn disparar(&mut self, widget: &str, evento: &str) -> &mut Self {
        self.trazer_para_a_frente(widget);
        match evento {
            aether_core::EVENT_ON_LONG_PRESS => self.pressionar_longo(widget),
            aether_core::EVENT_ON_SWIPE_LEFT => self.deslizar_sobre(widget, Lado::Esquerda),
            aether_core::EVENT_ON_SWIPE_RIGHT => self.deslizar_sobre(widget, Lado::Direita),
            aether_core::EVENT_ON_CHANGE if self.muda_pelo_aparelho(widget) => {
                self.responder_como_o_aparelho(widget)
            }
            _ => self.agir(widget),
        }
    }

    /// Vira as páginas que escondem `widget`: sem isto, a validação acusava como quebrado
    /// todo botão fora da primeira aba. É sem clique na tira, para não disparar o "ao mudar"
    /// das abas, que é outra ação.
    fn trazer_para_a_frente(&mut self, widget: &str) {
        for (controle, aba) in abas_ate(&self.root, widget).unwrap_or_default() {
            self.app.set_selected(&controle, aba);
        }
    }

    fn muda_pelo_aparelho(&self, widget: &str) -> bool {
        achatados(&self.root)
            .iter()
            .any(|w| w.name == widget && matches!(w.kind, WidgetKind::Image | WidgetKind::Text))
    }

    /// Dispara o `onChange` como a chegada de uma foto ou da localização faria: num Imagem
    /// ou num Texto não há toque que o dispare.
    fn responder_como_o_aparelho(&mut self, widget: &str) -> &mut Self {
        if let Some(indice) = achatados(&self.root).iter().position(|w| w.name == widget) {
            self.despachar(vec![Fired {
                widget: indice,
                event: aether_core::EVENT_ON_CHANGE,
            }]);
        }
        self
    }

    /// O que os handlers pediram ao aparelho desde a última olhada. A sonda não atende:
    /// quem escreve o teste confere o pedido.
    pub fn pedidos(&mut self) -> Vec<crate::aparelho::Pedido> {
        self.app.tomar_pedidos()
    }

    /// Aperta e solta em outro ponto, como o arrasto do slider ou a seleção de texto.
    pub fn arrastar_ate(&mut self, widget: &str, ate: (f32, f32)) -> &mut Self {
        self.pressionar(widget);
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, ate);
        self.despachar(fired);
        self.soltar_em(ate)
    }

    /// Roda a roda do mouse sobre o componente (`delta` em pixels lógicos).
    pub fn rodar(&mut self, widget: &str, delta: f32) -> &mut Self {
        self.rodar_no_ponto(self.ponto(widget), delta)
    }

    /// Roda a roda sobre um ponto qualquer da tela. É assim que a sonda rola a suspensa
    /// aberta de um ComboBox, que não é o retângulo do componente.
    pub fn rodar_no_ponto(&mut self, ponto: (f32, f32), delta: f32) -> &mut Self {
        self.girar_a_roda(ponto, delta);
        self
    }

    /// A roda num ponto, dizendo se algo andou: é o que a rolagem arremessada pergunta.
    fn girar_a_roda(&mut self, ponto: (f32, f32), delta: f32) -> bool {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let pais = parents_of(&self.root);
        let (andou, fired) = interact::wheel(
            &mut self.inter,
            &flat,
            &rects,
            &pais,
            &self.app,
            ponto,
            delta,
        );
        self.despachar(fired);
        andou
    }

    /// Digita no componente com foco.
    pub fn teclar(&mut self, texto: &str) -> &mut Self {
        let Some(focado) = self.inter.focused else {
            return self;
        };
        let flat = achatados(&self.root);
        let fired =
            interact::type_text(&mut self.app, flat[focado], &mut self.inter, focado, texto);
        self.despachar(fired);
        self
    }

    pub fn enter(&mut self) -> &mut Self {
        let Some(focado) = self.inter.focused else {
            return self;
        };
        let flat = achatados(&self.root);
        let fired = interact::enter(&flat, &mut self.app, focado);
        self.despachar(fired);
        self
    }

    pub fn apagar(&mut self) -> &mut Self {
        let Some(focado) = self.inter.focused else {
            return self;
        };
        let flat = achatados(&self.root);
        let fired = interact::backspace(&mut self.app, flat[focado], &mut self.inter, focado);
        self.despachar(fired);
        self
    }

    /// O nome do componente com foco no teclado, ou `None` antes do primeiro Tab.
    pub fn focado(&self) -> Option<String> {
        let indice = self.inter.focused?;
        achatados(&self.root)
            .get(indice)
            .map(|widget| widget.name.clone())
    }

    /// O que o leitor de tela fala do controle focado agora: `Salvar, botão, 2 de 4`.
    /// É a conta da árvore de acessibilidade, conferida aqui sem abrir janela.
    pub fn anuncio(&self) -> Option<String> {
        let indice = self.inter.focused?;
        crate::a11y::anuncio(&self.root, &self.app, indice)
    }

    /// As peças que o Tab visita, na ordem em que visita — a mesma ordem que a prancheta
    /// pinta e que a árvore de acessibilidade entrega ao leitor de tela.
    pub fn ordem_de_tab(&self) -> Vec<String> {
        let mut itens: Vec<_> = crate::a11y::itens(&self.root, &self.app)
            .into_iter()
            .filter(|item| item.passo > 0)
            .collect();
        itens.sort_by_key(|item| item.passo);
        itens.iter().map(|item| item.nome.clone()).collect()
    }

    /// A árvore de acessibilidade da tela atual, no formato da plataforma.
    pub fn arvore(&self) -> accesskit::TreeUpdate {
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        crate::a11y::arvore("", &self.root, &rects, &self.app, self.inter.focused)
    }

    pub fn tab(&mut self, reverso: bool) -> &mut Self {
        self.tecla_tab(false, reverso)
    }

    /// Ctrl+Tab (e com Shift, para trás) — a tecla que gira a tira do controle focado.
    pub fn ctrl_tab(&mut self, reverso: bool) -> &mut Self {
        self.tecla_tab(true, reverso)
    }

    fn tecla_tab(&mut self, ctrl: bool, reverso: bool) -> &mut Self {
        let fired = interact::tecla_tab(&mut self.inter, &self.root, &mut self.app, ctrl, reverso);
        self.despachar(fired);
        self
    }
}

/// O nome do componente dono de um texto da cena (`"Cliente:label"`).
fn dono_do_texto(spec: &TextSpec) -> &str {
    spec.key.split(':').next().unwrap_or_default()
}

impl Tocavel for Probe {
    fn apertar(&mut self, ponto: (f32, f32)) {
        self.baixo(ponto);
    }

    fn arrastar(&mut self, ponto: (f32, f32)) {
        self.mover(ponto);
    }

    fn soltar(&mut self, ponto: (f32, f32)) {
        self.cima(ponto);
    }

    fn arrastando_controle(&self) -> bool {
        Probe::arrastando_controle(self)
    }

    fn rolar(&mut self, ponto: (f32, f32), delta: f32) -> bool {
        self.girar_a_roda(ponto, delta)
    }

    fn toque_longo(&mut self) -> bool {
        let fired = interact::toque_longo(&mut self.inter, &achatados(&self.root));
        let respondeu = !fired.is_empty();
        self.despachar(fired);
        respondeu
    }

    fn deslizar(&mut self, inicio: (f32, f32), lado: Lado) {
        let flat = achatados(&self.root);
        let rects = retangulos(&self.root, self.area, &self.inter.scrolls);
        let fired = interact::deslizou(&flat, &rects, &mut self.app, inicio, lado);
        self.despachar(fired);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::{DataValue, FieldType, StyleSheet};

    const TINTA_CLARA: [f32; 3] = [0.10, 0.10, 0.12];
    const TINTA_ESCURA: [f32; 3] = [0.95, 0.95, 0.98];

    fn contexto(modo: aether_core::ThemeMode) -> StyleContext {
        let mut theme = aether_core::Theme::default();
        theme.set_color(
            "tinta",
            Color::rgb(TINTA_CLARA[0], TINTA_CLARA[1], TINTA_CLARA[2]),
        );
        theme.set_dark_color(
            "tinta",
            Color::rgb(TINTA_ESCURA[0], TINTA_ESCURA[1], TINTA_ESCURA[2]),
        );
        StyleContext::new(theme, StyleSheet::default(), modo)
    }

    fn perto(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..4).all(|canal| (a[canal] - b[canal]).abs() < 1e-5)
    }

    /// Mesma tinta, alpha à parte — é o que o placeholder muda.
    fn mesmo_rgb(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..3).all(|canal| (a[canal] - b[canal]).abs() < 1e-5)
    }

    fn fonte() -> Dataset {
        Dataset::novo("pedido")
            .coluna("cliente", FieldType::Texto)
            .coluna("itens", FieldType::Inteiro)
            .linha(vec![DataValue::texto("Ana"), DataValue::Inteiro(2)])
            .linha(vec![DataValue::texto("Bruno"), DataValue::Inteiro(5)])
            .linha(vec![DataValue::texto("Carla"), DataValue::Inteiro(11)])
    }

    fn sonda() -> Probe {
        Probe::projeto(
            "Pedido",
            &[("Pedido", pedido), ("Cardapio", cardapio)],
            vec![("pedido", fonte())],
        )
    }

    /// O texto que foi para a cena, não o que está na bolsa de estado.
    fn pintado(probe: &Probe, widget: &str) -> Option<String> {
        probe
            .cena()
            .texts
            .into_iter()
            .find(|spec| dono_do_texto(spec) == widget)
            .map(|spec| spec.text)
    }

    fn pedido() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 640.0);
        root.children.push(
            Widget::text_input("Nome")
                .rect(24.0, 72.0, 312.0, 36.0)
                .placeholder("seu nome")
                .bind("pedido", "cliente"),
        );
        root.children.push(
            Widget::slider("Quantidade")
                .rect(24.0, 124.0, 312.0, 32.0)
                .range(1.0, 12.0)
                .bind("pedido", "itens"),
        );
        root.children.push(
            Widget::text_input("Nota")
                .rect(24.0, 220.0, 312.0, 36.0)
                .on_submit(|app| app.message("enviou a nota")),
        );
        root.children.push(
            Widget::button("Proximo")
                .rect(24.0, 280.0, 150.0, 40.0)
                .text_value(">>")
                .on_click(|app| {
                    if let Some(fonte) = app.fonte_mut("pedido") {
                        fonte.proximo();
                    }
                }),
        );
        root.children.push(
            Widget::button("Ir")
                .rect(186.0, 280.0, 150.0, 40.0)
                .text_value("cardápio")
                .on_click(|app| app.push("Cardapio")),
        );
        root.children.push(
            Widget::button("Perdido")
                .rect(24.0, 340.0, 150.0, 40.0)
                .text_value("tela que não existe")
                .on_click(|app| app.goto("Fantasma")),
        );
        root.children.push(
            Widget::button("Volta")
                .rect(186.0, 340.0, 150.0, 40.0)
                .text_value("voltar")
                .on_click(|app| app.back()),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    fn cardapio() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz2")
            .rect(0.0, 0.0, 360.0, 640.0)
            .background(Color::rgb(0.07, 0.08, 0.11));
        root.children.push(
            Widget::text("Cliente")
                .rect(24.0, 24.0, 200.0, 32.0)
                .text_value("-")
                .bind("pedido", "cliente"),
        );
        root.children.push(
            Widget::button("Volta2")
                .rect(24.0, 80.0, 150.0, 40.0)
                .text_value("voltar")
                .on_click(|app| app.back()),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    #[test]
    fn clicar_anda_o_cursor_pelo_handler() {
        let mut probe = sonda();
        assert_eq!(probe.registro("pedido"), Some((1, 3)));
        assert_eq!(probe.texto("Nome").as_deref(), Some("Ana"));
        assert_eq!(pintado(&probe, "Nome").as_deref(), Some("Ana"));

        probe.clicar("Proximo");

        assert_eq!(probe.registro("pedido"), Some((2, 3)));
        assert_eq!(probe.texto("Nome").as_deref(), Some("Bruno"));
        assert_eq!(probe.valor("Quantidade"), Some(5.0));
        assert_eq!(pintado(&probe, "Nome").as_deref(), Some("Bruno"));
    }

    #[test]
    fn push_muda_a_tela_e_back_traz_de_volta_o_estado_digitado() {
        let mut probe = sonda();
        probe.pressionar("Nota");
        probe.teclar("orç");
        assert_eq!(probe.texto("Nota").as_deref(), Some("orç"));

        probe.clicar("Ir");
        assert_eq!(probe.tela_atual(), "Cardapio");
        assert_eq!(probe.historico(), ["Pedido".to_string()]);
        // a fonte é do projeto: o cursor não volta à linha 1 ao trocar de tela
        assert_eq!(probe.registro("pedido"), Some((1, 3)));
        // o texto ligado chega na cena pintada da tela nova
        assert_eq!(pintado(&probe, "Cliente").as_deref(), Some("Ana"));

        probe.clicar("Volta2");
        assert_eq!(probe.tela_atual(), "Pedido");
        assert!(probe.historico().is_empty());
        assert_eq!(probe.texto("Nota").as_deref(), Some("orç"));
        assert_eq!(pintado(&probe, "Nome").as_deref(), Some("Ana"));
    }

    #[test]
    fn o_cursor_da_tela_origem_manda_na_tela_aberta() {
        let mut probe = sonda();
        probe.clicar("Proximo");
        probe.clicar("Ir");
        assert_eq!(probe.tela_atual(), "Cardapio");
        assert_eq!(probe.registro("pedido"), Some((2, 3)));
        assert_eq!(pintado(&probe, "Cliente").as_deref(), Some("Bruno"));
    }

    #[test]
    fn tela_fora_do_projeto_avisa_e_deixa_a_tela_no_lugar() {
        let mut probe = sonda();
        probe.clicar("Perdido");
        assert_eq!(probe.mensagem(), Some("tela fora do projeto: Fantasma"));
        assert_eq!(probe.tela_atual(), "Pedido");
    }

    #[test]
    fn voltar_sem_historico_nao_sai_da_tela_nem_reclama() {
        let mut probe = sonda();
        probe.clicar("Volta");
        assert_eq!(probe.tela_atual(), "Pedido");
        assert!(probe.historico().is_empty());
        assert_eq!(probe.mensagem(), None);
    }

    #[test]
    fn app_de_tela_unica_avisa_em_vez_de_sumir_a_tela() {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 200.0, 200.0);
        root.children.push(
            Widget::button("Ir")
                .rect(10.0, 10.0, 100.0, 40.0)
                .on_click(|app| app.goto("Outra")),
        );
        let context = contexto(aether_core::ThemeMode::Light);
        let mut probe = Probe::tela(root, &context);
        probe.clicar("Ir");
        assert_eq!(
            probe.mensagem(),
            Some("o app tem uma tela só — gere o projeto para navegar")
        );
        assert_eq!(probe.tela_atual(), "");
    }

    #[test]
    fn arrastar_o_slider_escreve_o_valor_na_tela() {
        let mut probe = sonda();
        let antes = probe.valor("Quantidade").unwrap_or_default();
        probe.arrastar_ate("Quantidade", (180.0, 140.0));
        let depois = probe.valor("Quantidade").unwrap_or_default();
        assert!((depois - 6.5).abs() < 0.01, "depois={depois}");
        assert!(depois > antes);
    }

    #[test]
    fn enter_no_campo_dispara_o_submit() {
        let mut probe = sonda();
        probe.pressionar("Nota");
        probe.teclar("Ana");
        probe.enter();
        assert_eq!(probe.mensagem(), Some("enviou a nota"));
        assert_eq!(probe.texto("Nota").as_deref(), Some("Ana"));
    }

    #[test]
    fn rodar_sobre_a_area_desloca_o_conteudo_pintado() {
        let mut root = Widget::scroll_view("Area").rect(24.0, 100.0, 312.0, 200.0);
        root.children
            .push(Widget::text("Alvo").rect(24.0, 250.0, 280.0, 100.0));
        root.children
            .push(Widget::text("Rodape").rect(24.0, 300.0, 280.0, 100.0));
        let context = contexto(aether_core::ThemeMode::Light);
        let mut probe = Probe::tela(root, &context);
        let antes = probe.retangulo("Alvo").unwrap().y;
        probe.rodar("Area", 40.0);
        let depois = probe.retangulo("Alvo").unwrap().y;
        assert!(
            (antes - depois - 40.0).abs() < 0.01,
            "antes={antes} depois={depois}"
        );
    }

    #[test]
    fn a_letra_vai_para_a_cena_na_cor_resolvida_sobre_o_fundo_pintado() {
        let mut root = Widget::container("Raiz")
            .rect(0.0, 0.0, 300.0, 200.0)
            .background(Color::rgb(0.05, 0.09, 0.20));
        root.children.push(
            Widget::text("Rotulo")
                .rect(20.0, 20.0, 260.0, 32.0)
                .text_value("Bom contraste")
                .color(Color::rgb(0.95, 0.97, 1.0)),
        );
        let context = contexto(aether_core::ThemeMode::Light);
        let probe = Probe::tela(root, &context);

        assert!(perto(
            probe.cor_do_texto("Rotulo").unwrap(),
            [0.95, 0.97, 1.0, 1.0]
        ));
        let razao = probe.contraste("Rotulo").unwrap();
        assert!(razao > 12.0, "razão {razao}");
    }

    #[test]
    fn letra_da_mesma_cor_do_fundo_e_flagrada_pelo_contraste() {
        let mut root = Widget::container("Raiz")
            .rect(0.0, 0.0, 300.0, 200.0)
            .background(Color::rgb(0.90, 0.90, 0.92));
        root.children.push(
            Widget::text("Apagado")
                .rect(20.0, 20.0, 260.0, 32.0)
                .text_value("Quase invisível")
                .color(Color::rgb(0.90, 0.90, 0.92)),
        );
        let context = contexto(aether_core::ThemeMode::Light);
        let probe = Probe::tela(root, &context);
        let razao = probe.contraste("Apagado").unwrap();
        assert!(razao < 1.2, "razão {razao}");
    }

    #[test]
    fn hover_pressionado_e_desabilitado_trocam_a_cor_pintada_da_letra() {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 300.0, 200.0);
        root.children.push(
            Widget::button("Salvar")
                .rect(20.0, 20.0, 200.0, 44.0)
                .text_value("Confirmar")
                .classes(&[
                    "text-white",
                    "hover:text-amber-300",
                    "pressed:text-red-500",
                    "disabled:text-slate-400",
                ]),
        );
        root.children.push(
            Widget::button("Morto")
                .rect(20.0, 90.0, 200.0, 44.0)
                .text_value("Desabilitado")
                .enabled(false)
                .classes(&["text-white", "disabled:text-slate-400"]),
        );
        let contexto_base = contexto(aether_core::ThemeMode::Light);
        let mut probe = Probe::tela(root, &contexto_base);

        let amostra = |classe: &str| {
            let contexto = contexto(aether_core::ThemeMode::Light);
            let raiz = Widget::text("Amostra")
                .rect(0.0, 0.0, 100.0, 20.0)
                .text_value("x")
                .classes(&[classe]);
            Probe::tela(raiz, &contexto)
                .cor_do_texto("Amostra")
                .expect("a amostra pinta letra")
        };
        assert!(perto(
            probe.cor_do_texto("Salvar").unwrap(),
            amostra("text-white")
        ));

        probe.passear("Salvar");
        assert!(
            perto(
                probe.cor_do_texto("Salvar").unwrap(),
                amostra("text-amber-300")
            ),
            "hover: {:?}",
            probe.cor_do_texto("Salvar")
        );

        probe.pressionar("Salvar");
        assert!(perto(
            probe.cor_do_texto("Salvar").unwrap(),
            amostra("text-red-500")
        ));

        let morto = probe.cor_do_texto("Morto").unwrap();
        assert!(
            perto(morto, amostra("text-slate-400")),
            "desabilitado: {morto:?}"
        );
    }

    #[test]
    fn modo_escuro_usa_a_tinta_do_tema_no_modo_escuro() {
        let raiz = |modo: aether_core::ThemeMode| {
            let mut root = Widget::container("Raiz").rect(0.0, 0.0, 300.0, 200.0);
            root.children.push(
                Widget::text("Rotulo")
                    .rect(20.0, 20.0, 260.0, 32.0)
                    .text_value("Rótulo")
                    .classes(&["text-tinta"]),
            );
            let contexto = contexto(modo);
            Probe::tela(root, &contexto)
        };
        let claro = raiz(aether_core::ThemeMode::Light);
        let escuro = raiz(aether_core::ThemeMode::Dark);
        assert!(perto(
            claro.cor_do_texto("Rotulo").unwrap(),
            [TINTA_CLARA[0], TINTA_CLARA[1], TINTA_CLARA[2], 1.0]
        ));
        assert!(perto(
            escuro.cor_do_texto("Rotulo").unwrap(),
            [TINTA_ESCURA[0], TINTA_ESCURA[1], TINTA_ESCURA[2], 1.0]
        ));
        assert!(escuro.contraste("Rotulo").unwrap() > 4.5);
    }

    #[test]
    fn placeholder_entra_na_cena_com_a_metade_da_opacidade() {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 300.0, 200.0);
        root.children.push(
            Widget::text_input("Nome")
                .rect(20.0, 20.0, 260.0, 36.0)
                .placeholder("seu nome"),
        );
        let context = contexto(aether_core::ThemeMode::Light);
        let mut probe = Probe::tela(root, &context);

        let vazio = probe.cor_do_texto("Nome").unwrap();
        assert_eq!(pintado(&probe, "Nome").as_deref(), Some("seu nome"));
        assert!(
            perto(vazio, [vazio[0], vazio[1], vazio[2], 0.5]),
            "{vazio:?}"
        );

        probe.pressionar("Nome");
        probe.teclar("Ana");
        let cheio = probe.cor_do_texto("Nome").unwrap();
        assert_eq!(pintado(&probe, "Nome").as_deref(), Some("Ana"));
        assert!((cheio[3] - 1.0).abs() < 1e-5, "{cheio:?}");
    }

    #[test]
    fn a_letra_focada_muda_de_cor_e_o_tab_roda_o_foco() {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 300.0, 200.0);
        root.children.push(
            Widget::text_input("Um")
                .rect(20.0, 20.0, 260.0, 36.0)
                .classes(&["focus:text-blue-600"]),
        );
        root.children
            .push(Widget::text_input("Dois").rect(20.0, 70.0, 260.0, 36.0));
        let context = contexto(aether_core::ThemeMode::Light);
        let mut probe = Probe::tela(root, &context);

        probe.tab(false);
        let focado = probe.cor_do_texto("Um").unwrap();
        let amostra = {
            let contexto = contexto(aether_core::ThemeMode::Light);
            Probe::tela(
                Widget::text("Amostra")
                    .rect(0.0, 0.0, 100.0, 20.0)
                    .text_value("x")
                    .classes(&["text-blue-600"]),
                &contexto,
            )
            .cor_do_texto("Amostra")
            .unwrap()
        };
        assert!(
            mesmo_rgb(focado, amostra),
            "foco: {focado:?} != {amostra:?}"
        );
        assert!(
            (focado[3] - 0.5).abs() < 1e-5,
            "placeholder vazio continua apagado mesmo focado: {focado:?}"
        );

        probe.teclar("oi");
        assert_eq!(probe.texto("Um").as_deref(), Some("oi"));
        let cheio = probe.cor_do_texto("Um").unwrap();
        assert!(perto(cheio, amostra), "texto focado: {cheio:?}");

        probe.apagar();
        assert_eq!(probe.texto("Um").as_deref(), Some("o"));

        probe.tab(true);
        let fora_de_foco = probe.cor_do_texto("Dois").unwrap();
        assert!(
            !mesmo_rgb(fora_de_foco, amostra),
            "\"Dois\" sem foco não pode herdar a cor de foco: {fora_de_foco:?}"
        );
    }

    /// A tela do DBGrid: a lista ligada à coluna e um campo da mesma fonte.
    fn tela_lista() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 640.0);
        root.children.push(
            Widget::list_view("Clientes")
                .rect(24.0, 40.0, 312.0, 44.0)
                .bind("pedido", "cliente")
                .on_change(|app| app.message("escolhi")),
        );
        root.children.push(
            Widget::text("Cliente")
                .rect(24.0, 130.0, 312.0, 24.0)
                .bind("pedido", "cliente"),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    fn sonda_lista() -> Probe {
        Probe::projeto("Lista", &[("Lista", tela_lista)], vec![("pedido", fonte())])
    }

    #[test]
    fn a_lista_da_sonda_le_a_fonte_e_o_clique_troca_o_registro() {
        let mut probe = sonda_lista();
        assert_eq!(probe.linhas("Clientes"), ["Ana", "Bruno"]);
        assert_eq!(pintado(&probe, "Cliente").as_deref(), Some("Ana"));

        probe.clicar_linha("Clientes", 1);
        assert_eq!(probe.registro("pedido"), Some((2, 3)));
        assert_eq!(
            pintado(&probe, "Cliente").as_deref(),
            Some("Bruno"),
            "escolher a linha troca o registro da tela inteira"
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    #[test]
    fn a_roda_na_tela_sobe_as_linhas_da_lista() {
        let mut probe = sonda_lista();
        probe.rodar("Clientes", 22.0);
        assert_eq!(
            probe.linhas("Clientes"),
            ["Bruno", "Carla"],
            "a lista rola por dentro da caixa"
        );
        // Rolada, a primeira linha da tela é a segunda da fonte.
        probe.clicar_linha("Clientes", 0);
        assert_eq!(probe.registro("pedido"), Some((2, 3)));
    }

    /// Uma fonte com 5.000 registros, como um catálogo de verdade.
    fn pedido_grande() -> Dataset {
        let mut dataset = Dataset::novo("pedido").coluna("cliente", FieldType::Texto);
        for i in 0..5_000 {
            let nome = format!("registro {i}");
            dataset = dataset.linha(vec![DataValue::texto(&nome)]);
        }
        dataset
    }

    /// A sonda de catálogo grande: a mesma tela da DBGrid, com 5.000 registros na fonte.
    fn tela_lista_grande() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 640.0);
        root.children.push(
            Widget::list_view("Clientes")
                .rect(24.0, 40.0, 312.0, 132.0)
                .bind("pedido", "cliente")
                .on_change(|app| app.message("escolhi")),
        );
        root.children.push(
            Widget::text("Cliente")
                .rect(24.0, 200.0, 312.0, 24.0)
                .bind("pedido", "cliente"),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    fn sonda_lista_grande() -> Probe {
        Probe::projeto(
            "Lista",
            &[("Lista", tela_lista_grande)],
            vec![("pedido", pedido_grande())],
        )
    }

    /// A sonda só alcança o que está na tela: uma fonte de 5.000 registros pinta a fatia
    /// da caixa, a roda chega ao último registro e o clique troca o registro da tela.
    #[test]
    fn a_sonda_de_catalogo_grande_alcanca_o_ultimo_registro() {
        let mut probe = sonda_lista_grande();
        let pintadas = probe.linhas("Clientes");
        assert!(
            pintadas.len() <= 8,
            "5.000 registros pintaram {} linhas numa caixa de 132 px",
            pintadas.len()
        );
        assert_eq!(pintadas.first().unwrap(), "registro 0");

        probe.rodar("Clientes", 200_000.0);
        let pintadas = probe.linhas("Clientes");
        assert_eq!(
            pintadas.last().unwrap(),
            "registro 4999",
            "a roda alcança o fim da fonte, não o começo da fatia"
        );

        probe.clicar_linha("Clientes", 0);
        let (registro, total) = probe.registro("pedido").unwrap();
        assert_eq!(total, 5_000, "a fonte inteira continua na memória");
        assert!(
            registro >= 4_990,
            "rolada até o fim o clique caiu no registro {registro}"
        );
        // O registro escolhido é o que está pintado na primeira linha da tela, e o campo
        // da tela acompanhou — o efeito DBGrid, com a lista virtualizada.
        let escolhido = probe.app().fonte("pedido").unwrap().texto("cliente");
        assert_eq!(probe.linhas("Clientes").first().unwrap(), &escolhido);
        assert_eq!(
            pintado(&probe, "Cliente").as_deref(),
            Some(escolhido.as_str())
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    /// O DBLookupComboBox da sonda: a suspensa vem da coluna ligada e escolher uma
    /// linha move o cursor, como o clique na grade.
    fn tela_caixa() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 640.0);
        root.children.push(
            Widget::combo_box("Fornecedor")
                .rect(24.0, 40.0, 312.0, 28.0)
                .bind("pedido", "cliente")
                .on_change(|app| app.message("escolhi")),
        );
        root.children.push(
            Widget::text("Cliente")
                .rect(24.0, 200.0, 312.0, 24.0)
                .bind("pedido", "cliente"),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    #[test]
    fn a_caixa_da_sonda_abre_a_coluna_e_escolher_troca_o_registro() {
        let mut probe =
            Probe::projeto("Caixa", &[("Caixa", tela_caixa)], vec![("pedido", fonte())]);
        assert_eq!(
            pintado(&probe, "Fornecedor").as_deref(),
            Some("Ana"),
            "a caixa aberta no primeiro registro da fonte"
        );

        probe.pressionar("Fornecedor");
        assert_eq!(
            probe.linhas("Fornecedor"),
            ["Ana", "Ana", "Bruno", "Carla"],
            "a suspensa mostra a coluna da fonte, não os itens do desenho"
        );

        probe.escolher_caixa("Fornecedor", 2);
        assert_eq!(probe.registro("pedido"), Some((3, 3)));
        assert_eq!(
            pintado(&probe, "Fornecedor").as_deref(),
            Some("Carla"),
            "a caixa mostra o registro em que o cursor parou"
        );
        assert_eq!(
            pintado(&probe, "Cliente").as_deref(),
            Some("Carla"),
            "escolher na caixa troca o registro da tela inteira"
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    /// A caixa ligada a uma fonte de 5.000 registros: a suspensa tem teto, a roda rola o
    /// que passa dele e o clique escolhe o registro que está pintado.
    fn sonda_caixa_grande() -> Probe {
        Probe::projeto(
            "Caixa",
            &[("Caixa", tela_caixa)],
            vec![("pedido", pedido_grande())],
        )
    }

    #[test]
    fn a_suspensa_de_fonte_grande_tem_teto_rolagem_e_escolha() {
        let mut probe = sonda_caixa_grande();
        probe.pressionar("Fornecedor");
        let abertas = probe.linhas("Fornecedor");
        assert_eq!(
            abertas.len(),
            crate::interact::POPUP_TETO_LINHAS + 1,
            "a suspensa de 5.000 registros pintou {} linhas (mais o valor fechado)",
            abertas.len()
        );
        assert_eq!(abertas[1], "registro 0");

        let meio = probe.ponto_da_suspensa("Fornecedor").unwrap();
        probe.rodar_no_ponto(meio, 200_000.0);
        let fim = crate::interact::fundo_da_suspensa(
            5_000,
            crate::interact::POPUP_ROW * crate::interact::POPUP_TETO_LINHAS as f32,
        );
        assert_eq!(probe.inter.combo_scroll, fim);
        let pintadas = probe.linhas("Fornecedor");
        assert_eq!(
            pintadas[1], "registro 4990",
            "rolada até o fim a fatia pintada é a do fim da coluna"
        );
        assert_eq!(pintadas.last().unwrap(), "registro 4999");

        let ponto = probe.ponto_da_opcao("Fornecedor", 4_999).unwrap();
        probe.pressionar_em(ponto);
        probe.soltar_em(ponto);
        assert_eq!(probe.registro("pedido"), Some((5_000, 5_000)));
        assert_eq!(probe.mensagem(), Some("escolhi"));
        assert_eq!(
            pintado(&probe, "Cliente").as_deref(),
            Some("registro 4999"),
            "escolher na suspensa rolada troca o registro da tela inteira"
        );
    }

    /// A validação bate em toda ação do desenho: com o cursor na última linha que a
    /// suspensa pinta, a ação da sonda não pode escapar do teto — do contrário o clique
    /// fecharia a caixa sem escolher nada e a ação pareceria quebrada.
    #[test]
    fn a_acao_da_sonda_numa_caixa_grande_escolhe_o_que_esta_pintado() {
        let mut probe = sonda_caixa_grande();
        probe.escolher_caixa("Fornecedor", crate::interact::POPUP_TETO_LINHAS - 1);
        assert_eq!(probe.registro("pedido"), Some((10, 5_000)));
        probe.agir("Fornecedor");
        let (registro, total) = probe.registro("pedido").unwrap();
        assert_eq!(total, 5_000, "a fonte inteira continua na memória");
        assert_eq!(
            registro, 1,
            "a ação da sonda escolheu o registro {registro}, fora do que a suspensa pinta"
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    /// A caixa colada no rodapé da janela: a suspensa abre para cima, cabe inteira e a
    /// sonda continua escolhendo o que está pintado — sem janela para conferir, é a sonda
    /// que prova que a ação não cai numa linha invisível.
    fn tela_caixa_no_rodape() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 640.0);
        root.children.push(
            Widget::combo_box("Fornecedor")
                .rect(24.0, 580.0, 312.0, 28.0)
                .bind("pedido", "cliente")
                .on_change(|app| app.message("escolhi")),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    #[test]
    fn a_sonda_no_rodape_abre_para_cima_e_escolhe_o_que_esta_pintado() {
        let mut probe = Probe::projeto(
            "Rodape",
            &[("Rodape", tela_caixa_no_rodape)],
            vec![("pedido", pedido_grande())],
        );
        probe.pressionar("Fornecedor");
        let (popup, _) = probe.popup_da("Fornecedor").unwrap();
        assert_eq!(popup.bottom(), 580.0, "a suspensa encosta no topo da caixa");
        assert!(
            popup.y >= 0.0,
            "a suspensa abriu para baixo e sairia da janela de 640 px"
        );
        assert_eq!(
            probe.linhas("Fornecedor").len(),
            crate::interact::POPUP_TETO_LINHAS + 1,
            "a suspensa pintou o teto de linhas dentro da janela"
        );

        probe.agir("Fornecedor");
        assert_eq!(
            probe.registro("pedido"),
            Some((2, 5_000)),
            "a ação da sonda caiu na linha pintada 1"
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));

        // Rolada até o fim, o clique alcança o último registro sem sair da janela.
        probe.pressionar("Fornecedor");
        let meio = probe.ponto_da_suspensa("Fornecedor").unwrap();
        probe.rodar_no_ponto(meio, 200_000.0);
        assert_eq!(probe.linhas("Fornecedor").last().unwrap(), "registro 4999");
        let ponto = probe.ponto_da_opcao("Fornecedor", 4_999).unwrap();
        assert!(
            ponto.1 < 640.0,
            "a linha clicada está em y = {} , fora da janela",
            ponto.1
        );
        probe.pressionar_em(ponto);
        probe.soltar_em(ponto);
        assert_eq!(probe.registro("pedido"), Some((5_000, 5_000)));
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    /// Janela tão curta que uma linha cortada é tudo que a suspensa mostra: 22 px de
    /// espaço embaixo e 20 em cima da caixa. É o caso em que o teto de dez linhas não
    /// existe e a ação da sonda só pode cair na linha pintada.
    fn tela_caixa_de_uma_linha() -> (Widget, StyleContext) {
        let mut root = Widget::container("Raiz").rect(0.0, 0.0, 360.0, 70.0);
        root.children.push(
            Widget::combo_box("Fornecedor")
                .rect(24.0, 20.0, 312.0, 28.0)
                .bind("pedido", "cliente")
                .on_change(|app| app.message("escolhi")),
        );
        (root, contexto(aether_core::ThemeMode::Light))
    }

    #[test]
    fn a_sonda_numa_janela_de_uma_linha_clica_o_que_foi_pintado() {
        let mut probe = Probe::projeto(
            "Curta",
            &[("Curta", tela_caixa_de_uma_linha)],
            vec![("pedido", pedido_grande())],
        );
        probe.pressionar("Fornecedor");
        let (popup, _) = probe.popup_da("Fornecedor").unwrap();
        assert_eq!(
            popup.height, 22.0,
            "embaixo cabem 22 px e é para lá que a caixa abre"
        );
        assert!(popup.bottom() <= 70.0, "a suspensa não sai da janela curta");
        assert_eq!(
            crate::interact::fatia_da_suspensa(5_000, 0.0, popup.height),
            (0, 1),
            "a linha cortada pelo pé da janela é a que se pinta"
        );

        // A ação da sonda tem de clicar a linha pintada: com o teto de dez linhas ela
        // clicaria fora da caixa, que fecharia sem escolher nada e deixaria a validação
        // sem efeito nenhum para relatar.
        probe.agir("Fornecedor");
        assert!(
            probe.inter.combo_open.is_none(),
            "a caixa continua aberta: a ação da sonda não clicou o que foi pintado"
        );
        assert_eq!(probe.registro("pedido"), Some((1, 5_000)));
    }

    /// A linha de baixo é um fiapo de dois pixels dentro da caixa: o clique cai na parte
    /// visível dela, não no meio que ficou do lado de fora — que fecharia a caixa sem
    /// escolher nada.
    #[test]
    fn a_sonda_clica_a_parte_visivel_da_linha_cortada() {
        let mut probe = Probe::projeto(
            "Curta",
            &[("Curta", tela_caixa_de_uma_linha)],
            vec![("pedido", pedido_grande())],
        );
        probe.com_area(360.0, 78.0);
        probe.escolher_caixa("Fornecedor", 1);
        assert!(probe.inter.combo_open.is_none(), "a escolha fechou a caixa");
        assert_eq!(
            probe.registro("pedido"),
            Some((2, 5_000)),
            "a linha cortada pelo pé da caixa foi a escolhida"
        );
        assert_eq!(probe.mensagem(), Some("escolhi"));
    }

    fn sem_handler(_: &mut App) {}

    /// A tela de cadastro do README: rótulo, campo, botão, caixa e um botão apagado.
    fn tela_formulario() -> (Widget, StyleContext) {
        let root = Widget::container("Raiz")
            .rect(0.0, 0.0, 320.0, 260.0)
            .children(vec![
                Widget::text("Cliente_rotulo")
                    .rect(16.0, 16.0, 120.0, 20.0)
                    .text_value("Cliente"),
                Widget::text_input("Cliente")
                    .rect(16.0, 44.0, 220.0, 28.0)
                    .placeholder("nome do cliente")
                    .on_change(sem_handler),
                Widget::button("SalvarBtn")
                    .rect(16.0, 88.0, 110.0, 32.0)
                    .text_value("Salvar")
                    .on_click(sem_handler),
                Widget::check_box("Termos")
                    .rect(16.0, 132.0, 200.0, 24.0)
                    .text_value("Aceito os termos")
                    .on_click(sem_handler),
                Widget::button("ExcluirBtn")
                    .rect(16.0, 172.0, 110.0, 32.0)
                    .text_value("Excluir")
                    .enabled(false)
                    .on_click(sem_handler),
            ]);
        (root, contexto(aether_core::ThemeMode::Light))
    }

    /// O que se ouve percorrendo a tela com o Tab, na tela de verdade — não a conta da
    /// função isolada: é o caminho do teclado que anuncia.
    #[test]
    fn o_tab_percorre_a_tela_anunciando_cada_controle() {
        let (root, ctx) = tela_formulario();
        let mut probe = Probe::tela(root, &ctx);
        assert_eq!(
            probe.anuncio(),
            None,
            "antes do primeiro Tab não há o que falar"
        );
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Cliente"));
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Cliente, campo de texto, 1 de 3")
        );
        probe.tab(false);
        assert_eq!(probe.anuncio().as_deref(), Some("Salvar, botão, 2 de 3"));
        probe.tab(false);
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Aceito os termos, caixa de seleção, 3 de 3, desmarcado")
        );
        // Fecha o ciclo e volta: o apagado não entra, e o Shift+Tab anda para trás.
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Cliente"));
        probe.tab(true);
        assert_eq!(probe.focado().as_deref(), Some("Termos"));
        probe.tab(true);
        assert_eq!(probe.focado().as_deref(), Some("SalvarBtn"));
        assert_eq!(
            probe.ordem_de_tab(),
            vec!["Cliente", "Salvar", "Aceito os termos"]
        );
    }

    /// O que se digita é o valor do campo — a fala vem depois do nome, e o nome continua o
    /// rótulo que o autor desenhou acima dele.
    #[test]
    fn o_que_se_digita_e_anunciado_como_valor_do_campo() {
        let (root, ctx) = tela_formulario();
        let mut probe = Probe::tela(root, &ctx);
        probe.tab(false);
        probe.teclar("Ana");
        assert_eq!(
            probe.anuncio().as_deref(),
            Some("Cliente, campo de texto, 1 de 3: Ana")
        );
        let arvore = probe.arvore();
        let casa = crate::a11y::no_da_casa(2);
        let node = &arvore
            .nodes
            .iter()
            .find(|(id, _)| *id == casa)
            .expect("o campo tem nó")
            .1;
        assert_eq!(node.value(), Some("Ana"));
        assert_eq!(node.label(), Some("Cliente"));
        assert_eq!(arvore.focus, casa, "o leitor foca a casa do campo");
    }

    /// O botão apagado perde o Tab mas não perde o nó: quem não vê precisa saber que ele
    /// existe e que não dá para apertar agora.
    #[test]
    fn o_apagado_continua_na_arvore_com_a_fala_de_esta_desabilitado() {
        let (root, ctx) = tela_formulario();
        let probe = Probe::tela(root, &ctx);
        let arvore = probe.arvore();
        let casa = crate::a11y::no_da_casa(5);
        let node = &arvore.nodes.iter().find(|(id, _)| *id == casa).unwrap().1;
        assert_eq!(node.role(), accesskit::Role::Button);
        assert_eq!(node.label(), Some("Excluir"));
        assert!(node.is_disabled());
        assert_eq!(node.position_in_set(), None);
        assert!(probe.retangulo("ExcluirBtn").is_some());
    }

    /// A mensagem que o handler escreve é o "registro salvo" que hoje só existe em pixels.
    #[test]
    fn a_mensagem_do_handler_ganha_uma_casa_de_status_na_arvore() {
        let mut probe = sonda();
        assert!(
            !probe
                .arvore()
                .nodes
                .iter()
                .any(|(id, _)| *id == crate::a11y::STATUS)
        );
        probe.clicar("Nota");
        probe.enter();
        assert_eq!(probe.mensagem(), Some("enviou a nota"));
        let arvore = probe.arvore();
        let status = &arvore
            .nodes
            .iter()
            .find(|(id, _)| *id == crate::a11y::STATUS)
            .expect("a mensagem vira nó")
            .1;
        assert_eq!(status.role(), accesskit::Role::Status);
        assert_eq!(
            status.value(),
            probe.mensagem(),
            "a árvore fala a mesma frase da barra"
        );
    }

    /// A tela de abas do Delphi: um controle, duas folhas com um botão cada, e um campo fora delas.
    /// As alturas dos botões diferem de propósito — as duas folhas ocupam a mesma caixa, e dois
    /// retângulos no mesmo ponto fariam um clique acertar o botão da folha vizinha.
    fn tela_abas(frente: usize) -> (Widget, StyleContext) {
        let root = Widget::container("Raiz")
            .rect(0.0, 0.0, 320.0, 260.0)
            .children(vec![
                Widget::page_control("Painel")
                    .rect(16.0, 16.0, 288.0, 160.0)
                    .selected(frente)
                    .on_change(|app| app.message("virei"))
                    .children(vec![
                        Widget::tab_page("Dados").caption("Dados").children(vec![
                            Widget::button("SalvarDados")
                                .rect(8.0, 8.0, 120.0, 32.0)
                                .text_value("dados")
                                .on_click(|app| app.message("dados")),
                        ]),
                        Widget::tab_page("Itens").caption("Itens").children(vec![
                            Widget::button("SalvarItens")
                                .rect(8.0, 64.0, 120.0, 32.0)
                                .text_value("itens")
                                .on_click(|app| app.message("itens")),
                        ]),
                    ]),
                Widget::text_input("Nota")
                    .rect(16.0, 192.0, 200.0, 28.0)
                    .on_change(sem_handler),
            ]);
        (root, contexto(aether_core::ThemeMode::Light))
    }

    /// O que está atrás de outra aba não está na tela: o aperta não chega e o teclado não para na
    /// folha — uma parada pelo controle, como no `TPageControl`.
    #[test]
    fn a_pagina_escondida_nao_aperta_e_o_teclado_para_no_controle() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        assert_eq!(probe.aba_da_frente("Painel"), Some(0));
        assert_eq!(
            probe.ordem_de_tab(),
            vec!["Painel", "dados", "Nota"],
            "a folha de trás tira o botão do caminho, o controle é que é o ponto de parada"
        );
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Painel"));
        probe.clicar("SalvarItens");
        assert_eq!(
            probe.mensagem(),
            None,
            "o botão da folha escondida não aperta"
        );
        probe.clicar("SalvarDados");
        assert_eq!(probe.mensagem(), Some("dados"));
    }

    /// Ctrl+Tab é a volta na tira. O controle de abas é **um** ponto de parada, então sem esta
    /// tecla o teclado pulava para o próximo controle e a segunda folha nunca vinha por ele — e o
    /// `onChange` roda, porque virar página é ação do app, não detalhe de pintura.
    #[test]
    fn o_ctrl_tab_gira_a_folha_e_o_shift_devolve() {
        // Três folhas: com duas, virar para trás e para a frente dão o mesmo número, e o teste não
        // distinguiria o `shift` de um `false` qualquer.
        let (mut root, ctx) = tela_abas(0);
        root.children[0]
            .children
            .push(Widget::tab_page("Anexos").caption("Anexos").children(vec![
                    Widget::button("SalvarAnexos")
                        .rect(8.0, 120.0, 120.0, 32.0)
                        .text_value("anexos"),
                ]));
        let mut probe = Probe::tela(root, &ctx);
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Painel"));
        probe.ctrl_tab(false);
        assert_eq!(
            probe.aba_da_frente("Painel"),
            Some(1),
            "Ctrl+Tab vira a folha sem sair do controle"
        );
        assert_eq!(
            probe.mensagem(),
            Some("virei"),
            "virar a página dispara o onChange"
        );
        assert_eq!(
            probe.focado().as_deref(),
            Some("Painel"),
            "a tecla da tira não move o foco"
        );
        probe.ctrl_tab(true);
        assert_eq!(
            probe.aba_da_frente("Painel"),
            Some(0),
            "Ctrl+Shift+Tab devolve a folha"
        );
        // Wrap para trás: antes da primeira vem a última, número que o caminho da frente não dá.
        probe.ctrl_tab(true);
        assert_eq!(
            probe.aba_da_frente("Painel"),
            Some(2),
            "a tira gira para trás, não para na beirada"
        );
    }

    /// Fora da tira a mesma tecla continua sendo a volta do foco: dois donos, uma decisão — se o
    /// `ctrl_tab` decidisse por conta própria em qualquer foco, o Ctrl+Tab engoliria o Tab.
    #[test]
    fn o_ctrl_tab_fora_do_controle_anda_o_foco() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        probe.tab(false);
        probe.tab(false);
        assert_eq!(probe.tab(false).focado().as_deref(), Some("Nota"));
        probe.ctrl_tab(false);
        assert_eq!(
            probe.aba_da_frente("Painel"),
            Some(0),
            "fora do controle a tecla não vira página"
        );
        assert_eq!(probe.focado().as_deref(), Some("Painel"), "só anda o foco");
    }

    #[test]
    fn disparar_alcanca_o_botao_de_uma_aba_de_tras() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        probe.disparar("SalvarItens", aether_core::EVENT_ON_CLICK);
        assert_eq!(probe.mensagem(), Some("itens"));
        assert_eq!(probe.aba_da_frente("Painel"), Some(1));
    }

    /// Como no `TPageControl`: quem está num campo da página troca de página sem sair à tira.
    #[test]
    fn o_ctrl_tab_de_dentro_da_folha_vira_a_pagina() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        probe.tab(false);
        assert_eq!(probe.tab(false).focado().as_deref(), Some("SalvarDados"));
        probe.ctrl_tab(false);
        assert_eq!(probe.aba_da_frente("Painel"), Some(1));
        assert_eq!(
            probe.focado().as_deref(),
            Some("Painel"),
            "o botão que tinha o foco ficou atrás: o foco sobe para a tira"
        );
    }

    /// Aperta a tira e a outra folha vem para a frente na mesma hora, pelo mesmo caminho do clique
    /// num botão: o `onChange` do controle dispara e é ele que decide o que a tela mostra.
    #[test]
    fn clicar_na_tira_vira_a_pagina_e_dispara_o_change() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        probe.pressionar_aba("Painel", 1);
        assert_eq!(probe.aba_da_frente("Painel"), Some(1));
        assert_eq!(probe.mensagem(), Some("virei"));
        probe.clicar("SalvarDados");
        assert_eq!(
            probe.mensagem(),
            Some("virei"),
            "a folha que ficou atrás voltou a não apertar"
        );
        probe.clicar("SalvarItens");
        assert_eq!(
            probe.mensagem(),
            Some("itens"),
            "a página aberta é a que responde"
        );
        // Casa repetida não re-dispara: virar para a página que já está na frente não é mudança.
        probe.pressionar_aba("Painel", 1);
        assert_eq!(
            probe.mensagem(),
            Some("itens"),
            "clicar a aba aberta não dispara o handler de novo"
        );
    }

    /// Enter no controle de abas focado vira a página, o caminho de quem não usa o mouse. Com duas
    /// folhas, o segundo Enter dá a volta — o mesmo `Ctrl+Tab` do Delphi numa tecla só.
    #[test]
    fn enter_no_controle_de_abas_vira_a_pagina() {
        let (root, ctx) = tela_abas(0);
        let mut probe = Probe::tela(root, &ctx);
        probe.tab(false);
        assert_eq!(probe.focado().as_deref(), Some("Painel"));
        probe.enter();
        assert_eq!(probe.aba_da_frente("Painel"), Some(1));
        assert_eq!(probe.mensagem(), Some("virei"));
        probe.enter();
        assert_eq!(
            probe.aba_da_frente("Painel"),
            Some(0),
            "duas folhas: o Enter dá a volta na tira"
        );
        probe.clicar("SalvarDados");
        assert_eq!(
            probe.mensagem(),
            Some("dados"),
            "a página que o Enter abriu é a que aperta"
        );
    }

    #[test]
    fn a_sonda_guarda_o_pedido_e_simula_a_resposta() {
        let tela = Widget::container("Tela")
            .rect(0.0, 0.0, 200.0, 200.0)
            .children(vec![
                Widget::button("Fotografar")
                    .rect(0.0, 0.0, 100.0, 30.0)
                    .on_click(|app| app.tirar_foto("Foto")),
                Widget::image("Foto")
                    .rect(0.0, 40.0, 100.0, 100.0)
                    .on_change(|app| app.message("chegou")),
            ]);
        let mut probe = Probe::tela(tela, &StyleContext::default());
        probe.clicar("Fotografar");
        assert_eq!(
            probe.pedidos(),
            [crate::aparelho::Pedido::Foto("Foto".into())]
        );
        probe.disparar("Foto", aether_core::EVENT_ON_CHANGE);
        assert_eq!(probe.mensagem(), Some("chegou"));
    }
}
