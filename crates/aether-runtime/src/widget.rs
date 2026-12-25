use aether_core::{Anchors, Color, ComponentId, ComponentType, StyleDecl, StyleState};

/// Widget que não veio de um documento — o case de um teste ou o `ui.rs` gerado. O contador
/// de ids do design começa em 1, então 0 nunca colide com um componente real.
const SEM_ID: ComponentId = ComponentId(0);

/// Função de evento chamada pelo runtime. Handlers gerados vivem no
/// `handlers.rs` do projeto do usuário e recebem o [`App`] mutável.
pub type Handler = fn(&mut crate::app::App);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    Container,
    GroupBox,
    ScrollView,
    Text,
    Memo,
    Image,
    ListView,
    Button,
    TextInput,
    CheckBox,
    RadioButton,
    ComboBox,
    ProgressBar,
    Slider,
    Switch,
    /// O `TPageControl`: a tira de abas com a página da frente.
    PageControl,
    /// O `TTabSheet`: o conteúdo de uma aba, filho de um [`WidgetKind::PageControl`].
    TabPage,
}

impl WidgetKind {
    /// Tipo de componente equivalente no design model — é por ele que o estilo é
    /// resolvido, então uma tela gerada e o preview usam os mesmos padrões.
    pub fn component_type(self) -> ComponentType {
        match self {
            Self::Container => ComponentType::Container,
            Self::GroupBox => ComponentType::GroupBox,
            Self::ScrollView => ComponentType::ScrollView,
            Self::Text => ComponentType::Text,
            Self::Memo => ComponentType::Memo,
            Self::Image => ComponentType::Image,
            Self::ListView => ComponentType::ListView,
            Self::Button => ComponentType::Button,
            Self::TextInput => ComponentType::TextInput,
            Self::CheckBox => ComponentType::CheckBox,
            Self::RadioButton => ComponentType::RadioButton,
            Self::ComboBox => ComponentType::ComboBox,
            Self::ProgressBar => ComponentType::ProgressBar,
            Self::Slider => ComponentType::Slider,
            Self::Switch => ComponentType::Switch,
            Self::PageControl => ComponentType::PageControl,
            Self::TabPage => ComponentType::TabPage,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WidgetProps {
    pub text: String,
    pub caption: String,
    pub placeholder: String,
    pub items: Vec<String>,
    pub checked: bool,
    pub enabled: bool,
    /// Propriedades de aparência definidas no design: vencem as classes, como a
    /// propriedade do objeto vence o estilo no Delphi.
    pub inline: StyleDecl,
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub selected: usize,
}

impl Default for WidgetProps {
    fn default() -> Self {
        Self {
            text: String::new(),
            caption: String::new(),
            placeholder: String::new(),
            items: Vec::new(),
            checked: false,
            enabled: true,
            inline: StyleDecl::default(),
            min: 0.0,
            max: 100.0,
            value: 0.0,
            selected: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Widget {
    pub kind: WidgetKind,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub props: WidgetProps,
    pub children: Vec<Widget>,
    pub handlers: Vec<(&'static str, Handler)>,
    /// Ação declarada no desenho; o runtime atende quando não há handler.
    pub acao: Vec<(&'static str, crate::action::AcaoDeclarada)>,
    /// Classes utilitárias/nomeadas aplicadas ao widget.
    pub classes: Vec<String>,
    /// Âncoras do design; `Anchors::default()` deixa o widget no lugar.
    pub anchors: Anchors,
    /// Layout do design. Só `layout.flex` muda o caminho do Taffy: um container com
    /// flex ligado distribui os filhos por flex em vez de posicioná-los no `(x, y)`.
    pub layout: aether_core::LayoutConstraints,
    /// O `AccessibleName` do desenho: o que o leitor de tela fala por cima do texto do
    /// controle. Vazio é o caso normal — o nome vem do que está escrito na tela.
    pub accessible_name: Option<String>,
    /// O componente do documento que originou este widget, quando ele veio de um `.aether`.
    /// É por aqui que a prévia do IDE devolve um rect do Taffy para o nó certo da árvore, sem
    /// depender de nome (o design permite `Ok`, `Ok_copia`, `Ok_copia2`). Widget de código
    /// gerado não tem: o id vale só para a ponte desenho→runtime.
    pub id: aether_core::ComponentId,
    /// Ligação `(fonte, campo)` do design; o runtime escreve o valor da linha atual.
    pub bind: Option<(String, String)>,
    /// Cascata resolvida por [`crate::StyleContext::resolve`]; consultada por frame.
    pub style: StyleState,
}

impl Widget {
    fn new(kind: WidgetKind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_string(),
            x: 0.0,
            y: 0.0,
            width: 120.0,
            height: 40.0,
            props: WidgetProps::default(),
            children: Vec::new(),
            handlers: Vec::new(),
            acao: Vec::new(),
            classes: Vec::new(),
            anchors: Anchors::default(),
            layout: aether_core::LayoutConstraints::default(),
            accessible_name: None,
            id: SEM_ID,
            bind: None,
            style: StyleState::default(),
        }
    }

    pub fn container(name: &str) -> Self {
        Self::new(WidgetKind::Container, name)
    }
    pub fn group_box(name: &str) -> Self {
        Self::new(WidgetKind::GroupBox, name)
    }
    pub fn scroll_view(name: &str) -> Self {
        Self::new(WidgetKind::ScrollView, name)
    }
    pub fn text(name: &str) -> Self {
        Self::new(WidgetKind::Text, name)
    }
    pub fn memo(name: &str) -> Self {
        Self::new(WidgetKind::Memo, name)
    }
    pub fn image(name: &str) -> Self {
        Self::new(WidgetKind::Image, name)
    }
    pub fn list_view(name: &str) -> Self {
        Self::new(WidgetKind::ListView, name)
    }
    pub fn button(name: &str) -> Self {
        Self::new(WidgetKind::Button, name)
    }
    pub fn text_input(name: &str) -> Self {
        Self::new(WidgetKind::TextInput, name)
    }
    pub fn check_box(name: &str) -> Self {
        Self::new(WidgetKind::CheckBox, name)
    }
    pub fn radio_button(name: &str) -> Self {
        Self::new(WidgetKind::RadioButton, name)
    }
    pub fn combo_box(name: &str) -> Self {
        Self::new(WidgetKind::ComboBox, name)
    }
    pub fn progress_bar(name: &str) -> Self {
        Self::new(WidgetKind::ProgressBar, name)
    }
    pub fn slider(name: &str) -> Self {
        Self::new(WidgetKind::Slider, name)
    }
    pub fn switch(name: &str) -> Self {
        Self::new(WidgetKind::Switch, name)
    }
    pub fn page_control(name: &str) -> Self {
        Self::new(WidgetKind::PageControl, name)
    }
    pub fn tab_page(name: &str) -> Self {
        Self::new(WidgetKind::TabPage, name)
    }

    pub fn rect(mut self, x: f32, y: f32, width: f32, height: f32) -> Self {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
        self
    }

    /// Âncoras estilo Delphi: como o widget se comporta quando o pai muda de tamanho.
    pub fn anchors(mut self, value: Anchors) -> Self {
        self.anchors = value;
        self
    }

    /// O layout do design. Com `flex` ligado este container distribui os filhos pelo
    /// Taffy, e cada filho lê do próprio `layout` o tamanho, a margem e os limites.
    pub fn layout(mut self, value: aether_core::LayoutConstraints) -> Self {
        self.layout = value;
        self
    }

    /// O `TabOrder` do Delphi: a casa deste widget entre os irmãos quando o Tab percorre a
    /// tela. Sem esta chamada, o widget fica onde foi desenhado.
    pub fn tab_order(mut self, ordem: i32) -> Self {
        self.layout.tab_order = Some(ordem);
        self
    }

    /// Liga o widget a um campo de fonte de dados, como `DataSource` + `DataField`.
    pub fn bind(mut self, fonte: &str, campo: &str) -> Self {
        self.bind = Some((fonte.to_string(), campo.to_string()));
        self
    }

    pub fn text_value(mut self, value: &str) -> Self {
        self.props.text = value.to_string();
        self
    }
    pub fn caption(mut self, value: &str) -> Self {
        self.props.caption = value.to_string();
        self
    }
    pub fn label(mut self, value: &str) -> Self {
        self.props.text = value.to_string();
        self
    }
    pub fn placeholder(mut self, value: &str) -> Self {
        self.props.placeholder = value.to_string();
        self
    }
    pub fn items(mut self, values: &[&str]) -> Self {
        self.props.items = values.iter().map(|v| v.to_string()).collect();
        self
    }
    pub fn checked(mut self, value: bool) -> Self {
        self.props.checked = value;
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.props.enabled = value;
        self
    }
    pub fn font_size(mut self, value: f32) -> Self {
        self.props.inline.font_size = Some(value);
        self
    }
    pub fn color(mut self, value: Color) -> Self {
        self.props.inline.foreground = Some(value);
        self
    }
    pub fn background(mut self, value: Color) -> Self {
        self.props.inline.background = Some(value);
        self
    }
    pub fn accent(mut self, value: Color) -> Self {
        self.props.inline.accent = Some(value);
        self
    }
    /// Classes utilitárias/nomeadas, na mesma sintaxe do campo do design model.
    pub fn classes(mut self, values: &[&str]) -> Self {
        for value in values {
            let token = (*value).to_string();
            if !self.classes.contains(&token) {
                self.classes.push(token);
            }
        }
        self
    }
    pub fn radius(mut self, value: f32) -> Self {
        self.props.inline.radius = Some(value);
        self
    }
    pub fn padding(mut self, value: f32) -> Self {
        let inline = &mut self.props.inline;
        inline.padding_top = Some(value);
        inline.padding_right = Some(value);
        inline.padding_bottom = Some(value);
        inline.padding_left = Some(value);
        self
    }
    pub fn shadow(mut self, value: aether_core::Shadow) -> Self {
        self.props.inline.shadow = Some(value);
        self
    }
    pub fn opacity(mut self, value: f32) -> Self {
        self.props.inline.opacity = Some(value);
        self
    }
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.props.min = min;
        self.props.max = max;
        self
    }
    pub fn value(mut self, value: f64) -> Self {
        self.props.value = value;
        self
    }
    pub fn selected(mut self, index: usize) -> Self {
        self.props.selected = index;
        self
    }
    pub fn children(mut self, children: Vec<Widget>) -> Self {
        self.children = children;
        self
    }

    /// O componente do documento que originou este widget.
    pub fn id(mut self, id: ComponentId) -> Self {
        self.id = id;
        self
    }

    /// O nome que o leitor de tela fala, por cima do texto do controle.
    pub fn accessible_name(mut self, value: &str) -> Self {
        self.accessible_name = Some(value.to_string());
        self
    }

    pub fn on_click(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_CLICK, handler));
        self
    }
    pub fn on_long_press(mut self, handler: Handler) -> Self {
        self.handlers
            .push((aether_core::EVENT_ON_LONG_PRESS, handler));
        self
    }
    pub fn on_change(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_CHANGE, handler));
        self
    }
    pub fn on_submit(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_SUBMIT, handler));
        self
    }
    pub fn on_focus(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_FOCUS, handler));
        self
    }
    pub fn on_blur(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_BLUR, handler));
        self
    }
    pub fn on_swipe_left(mut self, handler: Handler) -> Self {
        self.handlers
            .push((aether_core::EVENT_ON_SWIPE_LEFT, handler));
        self
    }

    pub fn on_swipe_right(mut self, handler: Handler) -> Self {
        self.handlers
            .push((aether_core::EVENT_ON_SWIPE_RIGHT, handler));
        self
    }

    pub fn on_scroll(mut self, handler: Handler) -> Self {
        self.handlers.push((aether_core::EVENT_ON_SCROLL, handler));
        self
    }

    /// Ação declarada no desenho para um evento, sem código gerado.
    pub fn acao(mut self, event: &'static str, acao: crate::action::AcaoDeclarada) -> Self {
        self.acao.push((event, acao));
        self
    }

    pub fn find(&self, name: &str) -> Option<&Widget> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// Estilo do estado de interação atual — a única leitura de estilo do renderer.
    pub fn style_for(
        &self,
        disabled: bool,
        pressed: bool,
        hovered: bool,
        focused: bool,
    ) -> &aether_core::ResolvedStyle {
        self.style.pick(disabled, pressed, hovered, focused)
    }

    /// Aparição parado, sem interação.
    pub fn base_style(&self) -> &aether_core::ResolvedStyle {
        &self.style.base
    }
}
