//! Sistema de estilo: tokens de design + classes utilitárias no espírito do
//! Tailwind, resolvidas em Rust puro (sem CSS, sem WebView).
//!
//! A cascata, da menor para a maior prioridade, é:
//! 1. default do tipo de componente (`StyleResolver::default_style`);
//! 2. classes nomeadas da biblioteca (`StyleSheet`), na ordem escrita;
//! 3. classes utilitárias (`bg-blue-600`, `rounded-lg`, `hover:bg-blue-700`);
//! 4. propriedade inline do inspector (`background`, `foreground`, `font_size`).

use crate::layout::Edges;
use crate::properties::{Color, PropertyMap, PropertyValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Raio usado por `rounded-full`; o shader recorta no menor semieixo, então
/// qualquer valor grande vira pílula/círculo.
pub const PILL_RADIUS: f32 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

/// Estado de interação sobre o qual uma variante de classe pode agir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum Variant {
    Base,
    Hover,
    Pressed,
    Focus,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FontWeight {
    Light,
    #[default]
    Normal,
    Medium,
    Semibold,
    Bold,
}

impl FontWeight {
    /// Peso numérico usado pelo cosmic-text/glyphon no runtime.
    pub fn value(&self) -> u16 {
        match self {
            FontWeight::Light => 300,
            FontWeight::Normal => 400,
            FontWeight::Medium => 500,
            FontWeight::Semibold => 600,
            FontWeight::Bold => 700,
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "light" | "thin" | "extralight" => FontWeight::Light,
            "normal" => FontWeight::Normal,
            "medium" => FontWeight::Medium,
            "semibold" => FontWeight::Semibold,
            "bold" | "extrabold" | "black" => FontWeight::Bold,
            _ => return None,
        })
    }
}

/// A altura de uma linha de texto em relação ao tamanho da letra, no app e na prancheta.
pub const ENTRELINHA: f32 = 1.35;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub color: Color,
}

impl Shadow {
    pub const NONE: Shadow = Shadow {
        offset_x: 0.0,
        offset_y: 0.0,
        blur: 0.0,
        color: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        },
    };

    fn new(offset_y: f32, blur: f32, alpha: f32) -> Self {
        Self {
            offset_x: 0.0,
            offset_y,
            blur,
            color: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: alpha,
            },
        }
    }
}

/// Uma camada de estilo: só o que estiver presente sobrescreve a camada anterior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleDecl {
    pub background: Option<Color>,
    pub foreground: Option<Color>,
    pub accent: Option<Color>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub radius: Option<f32>,
    pub border_width: Option<f32>,
    pub border_color: Option<Color>,
    /// Padding em longhands: `px-3 pt-1` precisa compor, não se anular.
    pub padding_top: Option<f32>,
    pub padding_right: Option<f32>,
    pub padding_bottom: Option<f32>,
    pub padding_left: Option<f32>,
    pub opacity: Option<f32>,
    pub shadow: Option<Shadow>,
}

impl StyleDecl {
    fn merge(&mut self, other: &StyleDecl) {
        let Self {
            background,
            foreground,
            accent,
            font_size,
            font_weight,
            radius,
            border_width,
            border_color,
            padding_top,
            padding_right,
            padding_bottom,
            padding_left,
            opacity,
            shadow,
        } = self;
        *background = other.background.or(*background);
        *foreground = other.foreground.or(*foreground);
        *accent = other.accent.or(*accent);
        *font_size = other.font_size.or(*font_size);
        *font_weight = other.font_weight.or(*font_weight);
        *radius = other.radius.or(*radius);
        *border_width = other.border_width.or(*border_width);
        *border_color = other.border_color.or(*border_color);
        *padding_top = other.padding_top.or(*padding_top);
        *padding_right = other.padding_right.or(*padding_right);
        *padding_bottom = other.padding_bottom.or(*padding_bottom);
        *padding_left = other.padding_left.or(*padding_left);
        *opacity = other.opacity.or(*opacity);
        *shadow = other.shadow.or(*shadow);
    }

    /// Aplica a camada sobre um estilo já resolvido.
    pub fn apply(&self, out: &mut ResolvedStyle) {
        if let Some(value) = self.background {
            out.background = value;
        }
        if let Some(value) = self.foreground {
            out.foreground = value;
        }
        if let Some(value) = self.accent {
            out.accent = value;
        }
        if let Some(value) = self.font_size {
            out.font_size = value;
        }
        if let Some(value) = self.font_weight {
            out.font_weight = value;
        }
        if let Some(value) = self.radius {
            out.radius = value;
        }
        if let Some(value) = self.border_width {
            out.border_width = value;
        }
        if let Some(value) = self.border_color {
            out.border_color = value;
        }
        if let Some(value) = self.padding_top {
            out.padding.top = value;
        }
        if let Some(value) = self.padding_right {
            out.padding.right = value;
        }
        if let Some(value) = self.padding_bottom {
            out.padding.bottom = value;
        }
        if let Some(value) = self.padding_left {
            out.padding.left = value;
        }
        if let Some(value) = self.opacity {
            out.opacity = value;
        }
        if let Some(value) = self.shadow {
            out.shadow = value;
        }
    }

    pub fn is_empty(&self) -> bool {
        self == &StyleDecl::default()
    }

    /// Camada final da cascata: as propriedades do inspector viram um `StyleDecl`
    /// que vence as classes, como uma propriedade do objeto vence o estilo no Delphi.
    pub fn inline_from_properties(properties: &PropertyMap) -> StyleDecl {
        let mut decl = StyleDecl::default();
        if let Some(PropertyValue::Color(color)) = properties.get("background") {
            decl.background = Some(*color);
        }
        if let Some(PropertyValue::Color(color)) = properties.get("foreground") {
            decl.foreground = Some(*color);
        }
        if let Some(&PropertyValue::Number(size)) = properties.get("font_size") {
            decl.font_size = size.is_finite().then(|| (size as f32).clamp(6.0, 96.0));
        }
        decl
    }
}

/// Estilo concreto de um componente num estado.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResolvedStyle {
    pub background: Color,
    pub foreground: Color,
    /// Cor de destaque: marca do CheckBox, ponto do RadioButton, trilho do
    /// Switch, polegar do Slider e preenchimento do ProgressBar.
    pub accent: Color,
    pub font_size: f32,
    pub font_weight: FontWeight,
    pub radius: f32,
    pub border_width: f32,
    pub border_color: Color,
    pub padding: Edges,
    pub opacity: f32,
    pub shadow: Shadow,
}

impl Default for ResolvedStyle {
    fn default() -> Self {
        Self {
            background: Color::rgb(1.0, 1.0, 1.0),
            foreground: Color::rgb(0.15, 0.18, 0.23),
            accent: Color::rgb(0.145, 0.388, 0.922),
            font_size: 16.0,
            font_weight: FontWeight::Normal,
            radius: 4.0,
            border_width: 0.0,
            border_color: Color::rgb(0.82, 0.87, 0.91),
            padding: Edges::zero(),
            opacity: 1.0,
            shadow: Shadow::NONE,
        }
    }
}

impl ResolvedStyle {
    /// Escurece as superfícies mantendo o texto — o hover/pressed herdado do
    /// comportamento que antes estava fixo no renderizador.
    pub fn shaded(&self, factor: f32) -> Self {
        let dark = |color: Color| Color {
            r: color.r * factor,
            g: color.g * factor,
            b: color.b * factor,
            a: color.a,
        };
        Self {
            background: dark(self.background),
            border_color: dark(self.border_color),
            accent: dark(self.accent),
            ..*self
        }
    }

    /// Reduz a opacidade de tudo, como um controle desabilitado.
    pub fn dimmed(&self, scale: f32) -> Self {
        let fade = |color: Color| Color {
            a: color.a * scale,
            ..color
        };
        Self {
            background: fade(self.background),
            foreground: fade(self.foreground),
            accent: fade(self.accent),
            border_color: fade(self.border_color),
            opacity: self.opacity * scale,
            ..*self
        }
    }
}

/// O mesmo estilo para cada estado de interação; é o que o runtime consulta por
/// frame e o que o preview do IDE desenha no estado base.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StyleState {
    pub base: ResolvedStyle,
    pub hover: ResolvedStyle,
    pub pressed: ResolvedStyle,
    pub focus: ResolvedStyle,
    pub disabled: ResolvedStyle,
}

impl Default for StyleState {
    fn default() -> Self {
        Self::uniform(ResolvedStyle::default())
    }
}

impl StyleState {
    pub fn uniform(style: ResolvedStyle) -> Self {
        Self {
            base: style,
            hover: style,
            pressed: style,
            focus: style,
            disabled: style,
        }
    }

    pub fn get(&self, variant: Variant) -> &ResolvedStyle {
        match variant {
            Variant::Base => &self.base,
            Variant::Hover => &self.hover,
            Variant::Pressed => &self.pressed,
            Variant::Focus => &self.focus,
            Variant::Disabled => &self.disabled,
        }
    }

    /// Prioridade de estado: desabilitado vence pressionar, que vence hover, que
    /// vence foco — o mesmo critério que o runtime e o preview aplicam.
    pub fn pick(
        &self,
        disabled: bool,
        pressed: bool,
        hovered: bool,
        focused: bool,
    ) -> &ResolvedStyle {
        if disabled {
            &self.disabled
        } else if pressed {
            &self.pressed
        } else if hovered {
            &self.hover
        } else if focused {
            &self.focus
        } else {
            &self.base
        }
    }

    /// Aplica uma camada sobre todos os estados — é assim que a propriedade
    /// inline do inspector se sobrepõe às classes.
    pub fn apply_decl(&mut self, decl: &StyleDecl) {
        for variant in [
            Variant::Base,
            Variant::Hover,
            Variant::Pressed,
            Variant::Focus,
            Variant::Disabled,
        ] {
            decl.apply(self.variant_mut(variant));
        }
    }

    fn variant_mut(&mut self, variant: Variant) -> &mut ResolvedStyle {
        match variant {
            Variant::Base => &mut self.base,
            Variant::Hover => &mut self.hover,
            Variant::Pressed => &mut self.pressed,
            Variant::Focus => &mut self.focus,
            Variant::Disabled => &mut self.disabled,
        }
    }
}

/// Tipos que reagem a interação; estes recebem os estados derivados por padrão.
pub fn is_interactive(component_type: &crate::ComponentType) -> bool {
    use crate::ComponentType as T;
    matches!(
        component_type,
        T::Button
            | T::TextInput
            | T::Memo
            | T::CheckBox
            | T::RadioButton
            | T::ComboBox
            | T::Switch
            | T::Slider
            | T::ListView
    )
}

/// Biblioteca de classes nomeadas: cada nome expande para uma lista de tokens
/// utilitários, o que mantém um único vocabulário para presets e utilitários.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleSheet {
    #[serde(default)]
    pub classes: BTreeMap<String, Vec<String>>,
}

impl StyleSheet {
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    pub fn define(&mut self, name: &str, utilities: &[&str]) {
        self.classes.insert(
            name.to_string(),
            utilities.iter().map(|value| value.to_string()).collect(),
        );
    }

    pub fn get(&self, name: &str) -> Option<&Vec<String>> {
        self.classes.get(name)
    }

    /// Troca o nome de uma classe mantendo os utilitários. Não faz nada se a
    /// origem não existir; se já houver classe com o nome novo, ela é
    /// substituída — o editor avisa antes de chamar.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        if from == to || !self.classes.contains_key(from) || to.trim().is_empty() {
            return false;
        }
        match self.classes.remove(from) {
            Some(utilities) => {
                self.classes.insert(to.to_string(), utilities);
                true
            }
            None => false,
        }
    }
}

/// Camada de sobreposição do documento. As escalas vêm dos tokens embutidos e o
/// que o autor escrever aqui tem prioridade — assim um `.aether` guarda apenas os
/// tokens que ele mudou, não a paleta inteira.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    #[serde(default)]
    pub colors: BTreeMap<String, Color>,
    #[serde(default)]
    pub dark_colors: BTreeMap<String, Color>,
    #[serde(default)]
    pub radii: BTreeMap<String, f32>,
    #[serde(default)]
    pub font_sizes: BTreeMap<String, f32>,
    #[serde(default)]
    pub shadows: BTreeMap<String, Shadow>,
}

const SCALE_STEPS: [u32; 10] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900];

const FAMILIES: [(&str, [&str; 10]); 11] = [
    (
        "gray",
        [
            "#f9fafb", "#f3f4f6", "#e5e7eb", "#d1d5db", "#9ca3af", "#6b7280", "#4b5563", "#374151",
            "#1f2937", "#111827",
        ],
    ),
    (
        "slate",
        [
            "#f8fafc", "#f1f5f9", "#e2e8f0", "#cbd5e1", "#94a3b8", "#64748b", "#475569", "#334155",
            "#1e293b", "#0f172a",
        ],
    ),
    (
        "red",
        [
            "#fef2f2", "#fee2e2", "#fecaca", "#fca5a5", "#f87171", "#ef4444", "#dc2626", "#b91c1c",
            "#991b1b", "#7f1d1d",
        ],
    ),
    (
        "orange",
        [
            "#fff7ed", "#ffedd5", "#fed7aa", "#fdba74", "#fb923c", "#f97316", "#ea580c", "#c2410c",
            "#9a3412", "#7c2d12",
        ],
    ),
    (
        "amber",
        [
            "#fffbeb", "#fef3c7", "#fde68a", "#fcd34d", "#fbbf24", "#f59e0b", "#d97706", "#b45309",
            "#92400e", "#78350f",
        ],
    ),
    (
        "green",
        [
            "#f0fdf4", "#dcfce7", "#bbf7d0", "#86efac", "#4ade80", "#22c55e", "#16a34a", "#15803d",
            "#166534", "#14532d",
        ],
    ),
    (
        "teal",
        [
            "#f0fdfa", "#ccfbf1", "#99f6e4", "#5eead4", "#2dd4bf", "#14b8a6", "#0d9488", "#0f766e",
            "#115e59", "#134e4a",
        ],
    ),
    (
        "blue",
        [
            "#eff6ff", "#dbeafe", "#bfdbfe", "#93c5fd", "#60a5fa", "#3b82f6", "#2563eb", "#1d4ed8",
            "#1e40af", "#1e3a8a",
        ],
    ),
    (
        "indigo",
        [
            "#eef2ff", "#e0e7ff", "#c7d2fe", "#a5b4fc", "#818cf8", "#6366f1", "#4f46e5", "#4338ca",
            "#3730a3", "#312e81",
        ],
    ),
    (
        "purple",
        [
            "#faf5ff", "#f3e8ff", "#e9d5ff", "#d8b4fe", "#c084fc", "#a855f7", "#9333ea", "#7e22ce",
            "#6b21a8", "#581c87",
        ],
    ),
    (
        "pink",
        [
            "#fdf2f8", "#fce7f3", "#fbcfe8", "#f9a8d4", "#f472b6", "#ec4899", "#db2777", "#be185d",
            "#9d174d", "#831843",
        ],
    ),
];

const SEMANTIC_LIGHT: [(&str, &str); 11] = [
    ("primary", "#2563eb"),
    ("primary-fg", "#ffffff"),
    ("danger", "#dc2626"),
    ("success", "#16a34a"),
    ("warning", "#d97706"),
    ("info", "#0284c7"),
    ("background", "#ffffff"),
    ("surface", "#f9fafb"),
    ("text", "#111827"),
    ("muted", "#6b7280"),
    ("border", "#d1d5db"),
];

const SEMANTIC_DARK: [(&str, &str); 11] = [
    ("primary", "#3b82f6"),
    ("primary-fg", "#0b1220"),
    ("danger", "#f87171"),
    ("success", "#4ade80"),
    ("warning", "#fbbf24"),
    ("info", "#38bdf8"),
    ("background", "#0f172a"),
    ("surface", "#1e293b"),
    ("text", "#e2e8f0"),
    ("muted", "#94a3b8"),
    ("border", "#334155"),
];

fn build_palette(entries: &[(&str, &str)]) -> BTreeMap<String, Color> {
    let mut map = BTreeMap::new();
    for (name, hex) in entries {
        if let Some(color) = Color::from_hex(hex) {
            map.insert((*name).to_string(), color);
        }
    }
    for (family, hexes) in FAMILIES.iter() {
        for (index, hex) in hexes.iter().enumerate() {
            if let Some(color) = Color::from_hex(hex) {
                map.insert(format!("{family}-{}", SCALE_STEPS[index]), color);
            }
        }
    }
    map.insert("white".into(), Color::rgb(1.0, 1.0, 1.0));
    map.insert("black".into(), Color::rgb(0.0, 0.0, 0.0));
    map.insert(
        "transparent".into(),
        Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        },
    );
    map
}

fn builtin_light() -> &'static BTreeMap<String, Color> {
    static MAP: OnceLock<BTreeMap<String, Color>> = OnceLock::new();
    MAP.get_or_init(|| build_palette(&SEMANTIC_LIGHT))
}

fn builtin_dark() -> &'static BTreeMap<String, Color> {
    static MAP: OnceLock<BTreeMap<String, Color>> = OnceLock::new();
    MAP.get_or_init(|| build_palette(&SEMANTIC_DARK))
}

fn builtin_radii() -> &'static BTreeMap<String, f32> {
    static MAP: OnceLock<BTreeMap<String, f32>> = OnceLock::new();
    MAP.get_or_init(|| {
        [
            ("none", 0.0),
            ("sm", 2.0),
            ("base", 4.0),
            ("md", 6.0),
            ("lg", 8.0),
            ("xl", 12.0),
            ("2xl", 16.0),
            ("3xl", 24.0),
            ("full", PILL_RADIUS),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
    })
}

fn builtin_font_sizes() -> &'static BTreeMap<String, f32> {
    static MAP: OnceLock<BTreeMap<String, f32>> = OnceLock::new();
    MAP.get_or_init(|| {
        [
            ("xs", 12.0),
            ("sm", 14.0),
            ("base", 16.0),
            ("lg", 18.0),
            ("xl", 20.0),
            ("2xl", 24.0),
            ("3xl", 30.0),
            ("4xl", 36.0),
            ("5xl", 48.0),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
    })
}

fn builtin_shadows() -> &'static BTreeMap<String, Shadow> {
    static MAP: OnceLock<BTreeMap<String, Shadow>> = OnceLock::new();
    MAP.get_or_init(|| {
        [
            ("none", Shadow::NONE),
            ("sm", Shadow::new(1.0, 2.0, 0.10)),
            ("base", Shadow::new(1.0, 3.0, 0.12)),
            ("md", Shadow::new(2.0, 6.0, 0.14)),
            ("lg", Shadow::new(4.0, 12.0, 0.16)),
            ("xl", Shadow::new(8.0, 24.0, 0.20)),
            ("2xl", Shadow::new(16.0, 40.0, 0.26)),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
    })
}

/// Variante escura de um token claro: neutrais trocam de luminância com teto e
/// piso para não virar preto puro; cores sobem de luz para continuarem legíveis
/// sobre fundo escuro (a mesma lógica das escalas `*-400` do Tailwind).
fn dark_variant(color: Color) -> Color {
    let channels = [color.r, color.g, color.b];
    let spread = channels.iter().fold(0.0f32, |acc, c| acc.max(*c))
        - channels.iter().fold(1.0f32, |acc, c| acc.min(*c));
    let [r, g, b] = if spread < 0.12 {
        channels.map(|c| 0.06 + (1.0 - c) * 0.88)
    } else {
        channels.map(|c| c + (1.0 - c) * 0.28)
    };
    Color {
        r,
        g,
        b,
        a: color.a,
    }
}

/// Espaçamento no padrão do Tailwind: `p-4` = 16 px, `p-1.5` = 6 px.
pub fn spacing_unit(steps: f32) -> f32 {
    steps * 4.0
}

impl Theme {
    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
            && self.dark_colors.is_empty()
            && self.radii.is_empty()
            && self.font_sizes.is_empty()
            && self.shadows.is_empty()
    }

    /// Registra um token de cor no modo claro (ou no único modo do documento).
    pub fn set_color(&mut self, name: &str, color: Color) {
        self.colors.insert(name.to_string(), color);
    }

    pub fn set_dark_color(&mut self, name: &str, color: Color) {
        self.dark_colors.insert(name.to_string(), color);
    }

    pub fn set_radius(&mut self, name: &str, value: f32) {
        self.radii.insert(name.to_string(), value);
    }

    pub fn set_font_size(&mut self, name: &str, value: f32) {
        self.font_sizes.insert(name.to_string(), value);
    }

    pub fn set_shadow(&mut self, name: &str, shadow: Shadow) {
        self.shadows.insert(name.to_string(), shadow);
    }

    pub fn color(&self, name: &str, mode: ThemeMode) -> Option<Color> {
        if mode == ThemeMode::Dark {
            if let Some(color) = self.dark_colors.get(name) {
                return Some(*color);
            }
            if let Some(color) = builtin_dark().get(name) {
                return Some(*color);
            }
        }
        if let Some(color) = self.colors.get(name) {
            return Some(*color);
        }
        builtin_light().get(name).copied()
    }

    pub fn radius(&self, name: &str) -> Option<f32> {
        self.radii
            .get(name)
            .copied()
            .or_else(|| builtin_radii().get(name).copied())
    }

    pub fn font_size(&self, name: &str) -> Option<f32> {
        self.font_sizes
            .get(name)
            .copied()
            .or_else(|| builtin_font_sizes().get(name).copied())
    }

    pub fn shadow(&self, name: &str) -> Option<Shadow> {
        self.shadows
            .get(name)
            .copied()
            .or_else(|| builtin_shadows().get(name).copied())
    }

    /// Nomes de raio conhecidos pela cascata, escala embutida + documento.
    pub fn radius_names(&self) -> Vec<String> {
        merged_keys(builtin_radii(), &self.radii)
    }

    /// Nomes de tamanho de fonte conhecidos, escala embutida + documento.
    pub fn font_size_names(&self) -> Vec<String> {
        merged_keys(builtin_font_sizes(), &self.font_sizes)
    }

    /// Nomes de sombra conhecidos, escala embutida + documento.
    pub fn shadow_names(&self) -> Vec<String> {
        merged_keys(builtin_shadows(), &self.shadows)
    }

    /// Nomes de cor conhecidos, para o autocomplete do inspector.
    pub fn color_names(&self, mode: ThemeMode) -> Vec<String> {
        let builtin = merged_keys(builtin_light(), builtin_dark());
        let mut names = builtin;
        let extra = if mode == ThemeMode::Dark {
            &self.dark_colors
        } else {
            &self.colors
        };
        for name in extra.keys() {
            if !names.iter().any(|existing| existing == name) {
                names.push(name.clone());
            }
        }
        names.sort();
        names
    }

    /// Nomes que o editor de Tema destaca: os papéis semânticos da cascata. O
    /// resto da escala embutida (`blue-600`, `gray-300`, …) continua utilizável
    /// nos utilitários sem aparecer na lista.
    pub fn semantic_colors() -> &'static [&'static str] {
        &[
            "primary",
            "primary-fg",
            "background",
            "surface",
            "text",
            "muted",
            "border",
        ]
    }

    /// Nomes criados pelo autor (fora da escala embutida), em ordem estável.
    pub fn custom_color_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .colors
            .keys()
            .chain(self.dark_colors.keys())
            .filter(|name| {
                !builtin_light().contains_key(*name) && !builtin_dark().contains_key(*name)
            })
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Preenche os tokens escuros derivando cada papel semântico do modo claro.
    /// Cores criadas pelo autor ficam como estão até ele editá-las à mão.
    pub fn derive_dark_colors(&mut self) {
        for name in Theme::semantic_colors() {
            if let Some(color) = self.color(name, ThemeMode::Light) {
                self.dark_colors
                    .insert((*name).to_string(), dark_variant(color));
            }
        }
    }
}

/// União de duas escalas nomeadas, sem repetição e em ordem estável.
fn merged_keys<T>(base: &BTreeMap<String, T>, extra: &BTreeMap<String, T>) -> Vec<String> {
    let mut names: Vec<String> = base.keys().cloned().collect();
    for name in extra.keys() {
        if !names.iter().any(|existing| existing == name) {
            names.push(name.clone());
        }
    }
    names.sort();
    names
}

const COLOR_HEADS: [&str; 4] = ["bg", "text", "accent", "border"];
const WEIGHTS: [&str; 8] = [
    "thin",
    "light",
    "normal",
    "medium",
    "semibold",
    "bold",
    "extrabold",
    "black",
];
const PADDING_SIDES: [&str; 7] = ["p", "px", "py", "pt", "pr", "pb", "pl"];
const PADDING_STEPS: [&str; 17] = [
    "0", "0.5", "1", "1.5", "2", "2.5", "3", "3.5", "4", "5", "6", "8", "10", "12", "16", "20",
    "24",
];
const OPACITIES: [u32; 14] = [0, 10, 20, 25, 30, 40, 50, 60, 70, 75, 80, 90, 95, 100];

/// Expande escalas nomeadas nos tokens concretos que `parse_utility` aceita.
fn tokens_for(
    colors: &[String],
    radii: &[String],
    font_sizes: &[String],
    shadows: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    for name in colors {
        for head in COLOR_HEADS {
            out.push(format!("{head}-{name}"));
        }
    }
    for name in font_sizes {
        out.push(format!("text-{name}"));
    }
    for weight in WEIGHTS {
        out.push(format!("font-{weight}"));
    }
    out.push("rounded".into());
    for name in radii {
        out.push(format!("rounded-{name}"));
    }
    out.push("border".into());
    out.push("border-none".into());
    for width in 1..=8 {
        out.push(format!("border-{width}"));
    }
    out.push("shadow".into());
    for name in shadows {
        out.push(format!("shadow-{name}"));
    }
    for percent in OPACITIES {
        out.push(format!("opacity-{percent}"));
    }
    for side in PADDING_SIDES {
        out.push(format!("{side}-px"));
        for step in PADDING_STEPS {
            out.push(format!("{side}-{step}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Tokens da escala padrão, construídos uma vez — é o grosso do autocomplete.
pub fn builtin_utility_suggestions() -> &'static [String] {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        tokens_for(
            &merged_keys(builtin_light(), builtin_dark()),
            &builtin_radii().keys().cloned().collect::<Vec<_>>(),
            &builtin_font_sizes().keys().cloned().collect::<Vec<_>>(),
            &builtin_shadows().keys().cloned().collect::<Vec<_>>(),
        )
    })
}

/// Nomes que um documento acrescenta a uma escala embutida.
fn fresh_names<T>(extra: &BTreeMap<String, T>, builtin: &BTreeMap<String, T>) -> Vec<String> {
    let mut names: Vec<String> = extra
        .keys()
        .filter(|name| !builtin.contains_key(*name))
        .cloned()
        .collect();
    names.sort();
    names
}

/// Tokens que só existem porque este documento batizou um nome novo.
pub fn document_utility_suggestions(theme: &Theme) -> Vec<String> {
    let mut colors: Vec<String> = theme
        .colors
        .keys()
        .chain(theme.dark_colors.keys())
        .filter(|name| !builtin_light().contains_key(*name) && !builtin_dark().contains_key(*name))
        .cloned()
        .collect();
    colors.sort();
    colors.dedup();
    tokens_for(
        &colors,
        &fresh_names(&theme.radii, builtin_radii()),
        &fresh_names(&theme.font_sizes, builtin_font_sizes()),
        &fresh_names(&theme.shadows, builtin_shadows()),
    )
}

/// Nomes de classe nomeada que o autor pode usar: as do documento e os presets.
pub fn class_names(sheet: &StyleSheet) -> Vec<String> {
    merged_keys(&builtin_presets().classes, &sheet.classes)
}

/// Remove prefixos de variante (`hover:`, `dark:hover:` …) e devolve o corpo.
fn split_variants(token: &str, mode: ThemeMode) -> Option<(Variant, &str)> {
    let mut variant = Variant::Base;
    let mut dark_only = false;
    let mut rest = token;
    while let Some((prefix, tail)) = rest.split_once(':') {
        match prefix {
            "hover" => variant = Variant::Hover,
            "pressed" | "active" => variant = Variant::Pressed,
            "focus" => variant = Variant::Focus,
            "disabled" => variant = Variant::Disabled,
            "dark" => dark_only = true,
            "light" => {
                if mode == ThemeMode::Dark {
                    return None;
                }
            }
            _ => break,
        }
        rest = tail;
    }
    if dark_only && mode == ThemeMode::Light {
        return None;
    }
    Some((variant, rest))
}

/// Valor arbitrário entre colchetes: `[10]`, `[#ff0000]`, `[1.5]`.
fn bracket_value(body: &str) -> Option<&str> {
    let inner = body.strip_prefix('[')?.strip_suffix(']')?;
    (!inner.is_empty()).then_some(inner)
}

fn number(value: &str) -> Option<f32> {
    let parsed = value.parse::<f32>().ok()?;
    parsed.is_finite().then_some(parsed)
}

/// Comprimento entre colchetes, com ou sem unidade: `[10]`, `[10px]`.
fn bracket_number(raw: &str) -> Option<f32> {
    let inner = bracket_value(raw)?;
    number(inner.strip_suffix("px").unwrap_or(inner).trim())
}

/// Cor de um sufixo de classe, aceitando modificador de opacidade (`/50`) e
/// valor arbitrário (`[#3b82f6]`).
fn resolve_color(theme: &Theme, mode: ThemeMode, raw: &str) -> Option<Color> {
    let (name, modifier) = match raw.split_once('/') {
        Some((name, alpha)) => (name, Some(alpha)),
        None => (raw, None),
    };
    let mut color = if let Some(hex) = bracket_value(name) {
        Color::from_hex(hex)?
    } else {
        theme.color(name, mode)?
    };
    if let Some(alpha) = modifier {
        let percent = number(alpha)?;
        // `50` é percentual; `.5` e `0.5` já são fração
        let scale = if alpha.contains('.') {
            percent
        } else {
            percent / 100.0
        };
        color.a *= scale.clamp(0.0, 1.0);
    }
    Some(color)
}

fn padding_value(raw: &str) -> Option<f32> {
    if let Some(value) = bracket_number(raw) {
        return Some(value);
    }
    // `p-px` é o passo de 1 px do Tailwind
    if raw == "px" {
        return Some(1.0);
    }
    number(raw).map(spacing_unit)
}

/// Compõe `Edges` a partir do lado da classe (`px`, `pt` … ou nada para todos).
fn apply_padding(decl: &mut StyleDecl, side: &str, value: f32) {
    match side {
        "" => {
            decl.padding_top = Some(value);
            decl.padding_right = Some(value);
            decl.padding_bottom = Some(value);
            decl.padding_left = Some(value);
        }
        "x" => {
            decl.padding_left = Some(value);
            decl.padding_right = Some(value);
        }
        "y" => {
            decl.padding_top = Some(value);
            decl.padding_bottom = Some(value);
        }
        "t" => decl.padding_top = Some(value),
        "r" => decl.padding_right = Some(value),
        "b" => decl.padding_bottom = Some(value),
        "l" => decl.padding_left = Some(value),
        _ => {}
    }
}

/// Traduz um token utilitário (`bg-blue-600/50`, `rounded-lg`, `p-4`) em camada
/// de estilo. Devolve `None` para tokens desconhecidos.
fn parse_utility(theme: &Theme, mode: ThemeMode, body: &str) -> Option<StyleDecl> {
    let mut decl = StyleDecl::default();
    // utilitários sem sufixo têm significado próprio
    match body {
        "rounded" => {
            return Some(StyleDecl {
                radius: theme.radius("base"),
                ..Default::default()
            });
        }
        "border" => {
            return Some(StyleDecl {
                border_width: Some(1.0),
                border_color: theme.color("border", mode),
                ..Default::default()
            });
        }
        "shadow" => {
            return Some(StyleDecl {
                shadow: theme.shadow("base"),
                ..Default::default()
            });
        }
        _ => {}
    }

    let (head, tail) = body.split_once('-')?;

    match head {
        "bg" => {
            decl.background = Some(resolve_color(theme, mode, tail)?);
            Some(decl)
        }
        "accent" => {
            decl.accent = Some(resolve_color(theme, mode, tail)?);
            Some(decl)
        }
        "text" => {
            if let Some(size) = bracket_number(tail) {
                decl.font_size = Some(size);
                return Some(decl);
            }
            if let Some(size) = theme.font_size(tail) {
                decl.font_size = Some(size);
                return Some(decl);
            }
            decl.foreground = Some(resolve_color(theme, mode, tail)?);
            Some(decl)
        }
        "font" => {
            if let Some(weight) = FontWeight::from_name(tail) {
                decl.font_weight = Some(weight);
                return Some(decl);
            }
            decl.foreground = Some(resolve_color(theme, mode, tail)?);
            Some(decl)
        }
        "rounded" => {
            decl.radius = Some(match bracket_number(tail) {
                Some(value) => value,
                None => theme.radius(tail)?,
            });
            Some(decl)
        }
        "border" => {
            if tail == "none" {
                decl.border_width = Some(0.0);
                return Some(decl);
            }
            if let Some(width) = bracket_number(tail).or_else(|| number(tail)) {
                decl.border_width = Some(width);
                return Some(decl);
            }
            decl.border_color = Some(resolve_color(theme, mode, tail)?);
            Some(decl)
        }
        "opacity" => {
            let value = bracket_number(tail).or_else(|| number(tail))?;
            decl.opacity = Some((value / 100.0).clamp(0.0, 1.0));
            Some(decl)
        }
        "shadow" => {
            decl.shadow = Some(match tail {
                "none" => Shadow::NONE,
                name => theme.shadow(name)?,
            });
            Some(decl)
        }
        "p" | "px" | "py" | "pt" | "pr" | "pb" | "pl" => {
            let value = padding_value(tail)?;
            apply_padding(&mut decl, head.strip_prefix('p').unwrap_or(""), value);
            Some(decl)
        }
        _ => None,
    }
}

/// Contexto de resolução: a camada de tokens do documento, a biblioteca de
/// classes e o modo de tema ativo.
#[derive(Debug, Clone, Copy)]
pub struct StyleResolver<'a> {
    pub theme: &'a Theme,
    pub sheet: &'a StyleSheet,
    pub mode: ThemeMode,
}

/// Estilo resolvido por estado + os tokens que não bateram com nada.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub state: StyleState,
    pub unknown: Vec<String>,
}

impl<'a> StyleResolver<'a> {
    pub fn new(theme: &'a Theme, sheet: &'a StyleSheet, mode: ThemeMode) -> Self {
        Self { theme, sheet, mode }
    }

    fn expand(
        &self,
        classes: &[String],
        by_variant: &mut BTreeMap<Variant, StyleDecl>,
    ) -> Vec<String> {
        let mut unknown = Vec::new();
        let mut stack: Vec<String> = Vec::new();
        for token in classes {
            self.expand_token(token, by_variant, &mut stack, &mut unknown);
        }
        unknown
    }

    fn expand_token(
        &self,
        token: &str,
        by_variant: &mut BTreeMap<Variant, StyleDecl>,
        stack: &mut Vec<String>,
        unknown: &mut Vec<String>,
    ) {
        for part in token.split_whitespace() {
            let Some((variant, body)) = split_variants(part, self.mode) else {
                continue;
            };
            let named = self.sheet.get(body).or_else(|| builtin_presets().get(body));
            if let Some(named) = named {
                // profundidade e ciclo: um nome não pode chamar a si mesmo
                if stack.len() >= 8 || stack.iter().any(|used| used == body) {
                    unknown.push(part.to_string());
                    continue;
                }
                stack.push(body.to_string());
                for child in named {
                    self.expand_token(child, by_variant, stack, unknown);
                }
                stack.pop();
                continue;
            }
            if let Some(decl) = parse_utility(self.theme, self.mode, body) {
                by_variant.entry(variant).or_default().merge(&decl);
            } else {
                unknown.push(part.to_string());
            }
        }
    }

    /// Cascata completa de um componente: default do tipo + classes + inline.
    /// Tipos interativos ganham estados derivados quando o autor não os define,
    /// para que o visual reagir a hover/foco/desabilitado sem trabalho.
    pub fn resolve_style(
        &self,
        component_type: &crate::ComponentType,
        classes: &[String],
        inline: &StyleDecl,
    ) -> Resolution {
        let defaults = self.default_style(component_type);
        let mut resolution =
            self.resolve_states(&defaults, classes, is_interactive(component_type));
        if !inline.is_empty() {
            resolution.state.apply_decl(inline);
        }
        resolution
    }

    /// Atalho usado pelo preview, pelo codegen e pelo runtime.
    pub fn resolve_node(&self, node: &crate::ComponentNode) -> Resolution {
        let inline = StyleDecl::inline_from_properties(&node.properties);
        self.resolve_style(&node.component_type, &node.classes, &inline)
    }

    /// Resolve classes sobre o estilo base, derivando os estados que faltam.
    fn resolve_states(
        &self,
        defaults: &ResolvedStyle,
        classes: &[String],
        interactive: bool,
    ) -> Resolution {
        let mut by_variant: BTreeMap<Variant, StyleDecl> = BTreeMap::new();
        let unknown = self.expand(classes, &mut by_variant);
        let base = match by_variant.get(&Variant::Base) {
            Some(decl) => {
                let mut style = *defaults;
                decl.apply(&mut style);
                style
            }
            None => *defaults,
        };
        let derived = |variant: Variant| -> Option<ResolvedStyle> {
            if !interactive {
                return None;
            }
            match variant {
                Variant::Base => None,
                Variant::Hover => Some(base.shaded(0.94)),
                Variant::Pressed => Some(base.shaded(0.86)),
                Variant::Focus => Some(ResolvedStyle {
                    border_width: base.border_width.max(1.5),
                    border_color: base.accent,
                    ..base
                }),
                Variant::Disabled => Some(base.dimmed(0.5)),
            }
        };
        let layer = |variant: Variant| {
            if let Some(decl) = by_variant.get(&variant) {
                let mut style = base;
                decl.apply(&mut style);
                return style;
            }
            derived(variant).unwrap_or(base)
        };
        Resolution {
            state: StyleState {
                base,
                hover: layer(Variant::Hover),
                pressed: layer(Variant::Pressed),
                focus: layer(Variant::Focus),
                disabled: layer(Variant::Disabled),
            },
            unknown,
        }
    }

    /// Resolve só as classes, sem estados derivados — usado por quem quer o
    /// resultado literal (testes e código escrito à mão).
    pub fn resolve_classes(&self, defaults: &ResolvedStyle, classes: &[String]) -> Resolution {
        self.resolve_states(defaults, classes, false)
    }

    /// Aparição inicial de cada tipo de componente, derivada dos tokens — é o
    /// que o preview e o runtime usam quando o autor não aplica classe alguma.
    /// Os valores reproduzem o visual que antes estava fixo nos renderizadores.
    pub fn default_style(&self, component_type: &crate::ComponentType) -> ResolvedStyle {
        use crate::ComponentType as T;
        let token =
            |name: &str, fallback: Color| self.theme.color(name, self.mode).unwrap_or(fallback);
        let white = Color::rgb(1.0, 1.0, 1.0);
        let clear = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let border = token("border", Color::rgb(0.82, 0.87, 0.91));
        let mut style = ResolvedStyle {
            background: token("background", white),
            foreground: token("text", Color::rgb(0.15, 0.18, 0.23)),
            accent: token("primary", Color::rgb(0.145, 0.388, 0.922)),
            border_color: border,
            ..ResolvedStyle::default()
        };
        match component_type {
            T::Container => style.border_width = 0.0,
            T::ScrollView => {
                style.background = clear;
                style.border_width = 0.0;
                style.radius = 0.0;
            }
            T::GroupBox => {
                style.background = clear;
                style.border_width = 1.0;
                style.radius = 4.0;
            }
            T::Text => {
                style.background = clear;
                style.border_width = 0.0;
                style.radius = 0.0;
            }
            T::Button => {
                style.background = token("primary", Color::rgb(0.16, 0.37, 0.83));
                style.foreground = token("primary-fg", white);
                style.radius = 6.0;
                style.padding = Edges {
                    top: 8.0,
                    right: 14.0,
                    bottom: 8.0,
                    left: 14.0,
                };
            }
            T::TextInput => {
                style.border_width = 1.0;
                style.radius = 4.0;
                style.padding = Edges {
                    top: 6.0,
                    right: 8.0,
                    bottom: 6.0,
                    left: 8.0,
                };
            }
            T::Memo => {
                style.border_width = 1.0;
                style.radius = 4.0;
                style.padding = Edges::all(6.0);
            }
            T::CheckBox => {
                style.background = token("surface", white);
                style.border_width = 1.5;
                style.radius = 3.0;
            }
            T::RadioButton => {
                style.background = clear;
                style.border_width = 1.5;
                style.radius = 3.0;
            }
            T::ComboBox => {
                style.border_width = 1.0;
                style.radius = 4.0;
                style.padding = Edges {
                    top: 6.0,
                    right: 8.0,
                    bottom: 6.0,
                    left: 8.0,
                };
            }
            T::ListView => {
                style.border_width = 1.0;
                style.radius = 4.0;
            }
            T::Image => {
                style.background = token("surface", Color::rgb(0.976, 0.98, 0.984));
                style.border_width = 1.0;
                style.radius = 2.0;
            }
            // Para Switch e Slider o `background` é o botão/cursor; o trilho vem
            // de `accent`/`border`.
            T::Switch | T::Slider => {
                style.background = token("surface", white);
                style.border_width = 0.0;
            }
            T::ProgressBar => {
                style.background = border;
                style.border_width = 0.0;
                style.radius = 4.0;
            }
            // O `PageControl` é a caixa da página da vez; a aba não pinta nada porque quem
            // desenha a tira e o contorno é o controle — assim a aba da frente continua o
            // traço da caixa em vez de cortá-lo.
            T::PageControl => {
                style.background = token("surface", white);
                style.border_width = 1.0;
                style.radius = 4.0;
            }
            T::TabPage => {
                style.background = clear;
                style.border_width = 0.0;
                style.radius = 0.0;
            }
            T::Custom(_) => style.border_width = 0.0,
        }
        style
    }
}

/// Classes prontas no espírito Delphi: um nome, um visual reutilizável. O autor
/// pode editar, apagar e criar as suas no editor de estilos do IDE.
pub fn default_stylesheet() -> StyleSheet {
    let mut sheet = StyleSheet::default();
    sheet.define(
        "btn",
        &[
            "font-medium",
            "rounded-md",
            "px-4",
            "py-2",
            "focus:border-2",
            "disabled:opacity-50",
        ],
    );
    sheet.define(
        "btn-primary",
        &["btn", "bg-primary", "text-primary-fg", "shadow-sm"],
    );
    sheet.define(
        "btn-secondary",
        &["btn", "bg-surface", "text-text", "border", "border-border"],
    );
    sheet.define(
        "btn-danger",
        &["btn", "bg-danger", "text-white", "shadow-sm"],
    );
    // Ghost não tem fundo para escurecer na derivação, então o estado vem de um
    // token semântico — assim o realce acompanha o tema claro/escuro do projeto.
    sheet.define(
        "btn-ghost",
        &[
            "btn",
            "bg-transparent",
            "text-primary",
            "hover:bg-surface",
            "pressed:bg-border",
        ],
    );
    sheet.define(
        "input",
        &[
            "bg-background",
            "text-text",
            "border",
            "border-border",
            "rounded-md",
            "px-3",
            "py-2",
            "focus:border-primary",
        ],
    );
    sheet.define(
        "card",
        &[
            "bg-surface",
            "border",
            "border-border",
            "rounded-xl",
            "p-4",
            "shadow-md",
        ],
    );
    sheet.define(
        "chip",
        &["bg-muted/25", "text-text", "rounded-full", "px-3", "py-1"],
    );
    sheet.define("title", &["text-2xl", "font-bold", "text-text"]);
    sheet.define("subtitle", &["text-lg", "font-medium", "text-text"]);
    sheet.define("caption", &["text-sm", "text-muted"]);
    sheet.define("link", &["text-primary", "font-medium"]);
    sheet
}

/// Os presets são embutidos como a escala de cores: um documento grava apenas a
/// classe que o autor realmente editou, e uma classe homóloga no documento vence.
pub fn builtin_presets() -> &'static StyleSheet {
    static SHEET: OnceLock<StyleSheet> = OnceLock::new();
    SHEET.get_or_init(default_stylesheet)
}

/// Lista de classes a partir de uma string digitada no inspector.
pub fn parse_class_list(input: &str) -> Vec<String> {
    input
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
        .collect()
}

/// Classes de volta para uma string editável, preservando a ordem.
pub fn format_class_list(classes: &[String]) -> String {
    classes.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme_color(name: &str) -> Color {
        Theme::default()
            .color(name, ThemeMode::Light)
            .unwrap_or_else(|| panic!("token de cor ausente: {name}"))
    }

    fn theme() -> &'static Theme {
        static MAP: OnceLock<Theme> = OnceLock::new();
        MAP.get_or_init(Theme::default)
    }

    fn sheet() -> &'static StyleSheet {
        static MAP: OnceLock<StyleSheet> = OnceLock::new();
        MAP.get_or_init(StyleSheet::default)
    }

    fn light() -> StyleResolver<'static> {
        StyleResolver::new(theme(), sheet(), ThemeMode::Light)
    }

    /// Lista de classes como o documento guarda: `Vec<String>`.
    fn cls(list: &str) -> Vec<String> {
        parse_class_list(list)
    }

    #[test]
    fn paleta_padrao_tem_familias_e_tokens_semanticos() {
        let theme = Theme::default();
        assert!(theme.color("blue-600", ThemeMode::Light).is_some());
        assert!(theme.color("gray-50", ThemeMode::Light).unwrap().r > 0.9);
        assert!(theme.color("primary", ThemeMode::Light).is_some());
        assert!(theme.color("nao-existe", ThemeMode::Light).is_none());
        assert_ne!(
            theme.color("background", ThemeMode::Dark).unwrap().r,
            theme.color("background", ThemeMode::Light).unwrap().r
        );
        // a escala numérica não vira no escuro
        assert_eq!(
            theme.color("blue-600", ThemeMode::Dark),
            theme.color("blue-600", ThemeMode::Light)
        );
    }

    #[test]
    fn utilitarios_resolvem_as_escamas() {
        let r = light();
        let defaults = ResolvedStyle::default();
        let state = r
            .resolve_classes(
                &defaults,
                &parse_class_list("bg-blue-600 text-white rounded-lg p-4 font-bold text-lg"),
            )
            .state;
        assert_eq!(state.base.background, theme_color("blue-600"));
        assert_eq!(state.base.foreground, theme_color("white"));
        assert_eq!(state.base.radius, 8.0);
        assert_eq!(state.base.padding, Edges::all(16.0));
        assert_eq!(state.base.font_weight, FontWeight::Bold);
        assert_eq!(state.base.font_size, 18.0);
        let bad = r.resolve_classes(&defaults, &cls("banana-1"));
        assert_eq!(bad.unknown, vec!["banana-1".to_string()]);
    }

    #[test]
    fn variantes_so_alteram_o_estado_alvo() {
        let state = light()
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list(
                    "bg-blue-600 hover:bg-blue-700 active:bg-blue-800 focus:border-blue-300 disabled:opacity-50",
                ),
            )
            .state;
        assert_eq!(state.base.background, theme_color("blue-600"));
        assert_eq!(state.hover.background, theme_color("blue-700"));
        assert_eq!(state.pressed.background, theme_color("blue-800"));
        assert_eq!(
            state.base.border_color,
            ResolvedStyle::default().border_color
        );
        assert_eq!(state.focus.border_color, theme_color("blue-300"));
        assert_eq!(state.disabled.opacity, 0.5);
        // o hover não vazou para os outros estados
        assert_eq!(state.focus.background, theme_color("blue-600"));
    }

    #[test]
    fn prioridade_de_estado() {
        let state = light()
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list(
                    "bg-white hover:bg-gray-100 pressed:bg-gray-200 focus:bg-gray-50 disabled:bg-gray-300",
                ),
            )
            .state;
        assert_eq!(
            state.pick(false, false, false, false).background,
            theme_color("white")
        );
        assert_eq!(
            state.pick(false, false, true, true).background,
            theme_color("gray-100")
        );
        assert_eq!(
            state.pick(false, true, true, true).background,
            theme_color("gray-200")
        );
        assert_eq!(
            state.pick(false, false, false, true).background,
            theme_color("gray-50")
        );
        assert_eq!(
            state.pick(true, true, true, true).background,
            theme_color("gray-300")
        );
    }

    #[test]
    fn renomear_classe_mantem_os_utilitarios() {
        let mut sheet = StyleSheet::default();
        sheet.define("aviso", &["p-3", "bg-amber-100"]);
        assert!(!sheet.rename("fantasma", "aviso"), "origem inexistente");
        assert!(!sheet.rename("aviso", "  "), "nome vazio");
        assert!(!sheet.rename("aviso", "aviso"), "mesmo nome");
        assert!(sheet.rename("aviso", "alerta"));
        assert_eq!(
            sheet.get("alerta").unwrap(),
            &vec!["p-3".to_string(), "bg-amber-100".to_string()]
        );
        assert!(sheet.get("aviso").is_none());
        sheet.define("outra", &["m-2"]);
        assert!(
            sheet.rename("alerta", "outra"),
            "substitui quem já tinha o nome"
        );
        assert_eq!(sheet.classes.len(), 1);
    }

    #[test]
    fn classe_nomeada_expande_e_pode_ser_sobreposta() {
        let mut sheet = StyleSheet::default();
        sheet.define("btn", &["rounded-lg", "p-3", "font-medium"]);
        sheet.define("btn-primary", &["btn", "bg-blue-600", "text-white"]);
        let theme = Theme::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let state = r
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list("btn-primary bg-indigo-600"),
            )
            .state;
        assert_eq!(state.base.radius, 8.0);
        assert_eq!(state.base.padding, Edges::all(12.0));
        assert_eq!(state.base.foreground, theme_color("white"));
        // utilitário explícito depois da classe nomeada vence
        assert_eq!(state.base.background, theme_color("indigo-600"));
    }

    #[test]
    fn classe_nomeada_recursiva_nao_trava() {
        let mut sheet = StyleSheet::default();
        sheet.define("a", &["b", "p-1"]);
        sheet.define("b", &["a", "rounded"]);
        let theme = Theme::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let out = r.resolve_classes(&ResolvedStyle::default(), &cls("a"));
        assert_eq!(out.state.base.padding, Edges::all(4.0));
        assert!(!out.unknown.is_empty(), "ciclo deve ser reportado");
    }

    #[test]
    fn valores_arbitrarios_e_modificador_de_alpha() {
        let r = light();
        let state = r
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list("p-[22] text-[22] rounded-[3] opacity-[65]"),
            )
            .state;
        assert_eq!(state.base.padding, Edges::all(22.0));
        assert_eq!(state.base.font_size, 22.0);
        assert_eq!(state.base.radius, 3.0);
        assert_eq!(state.base.opacity, 0.65);
        let hex = r.resolve_classes(&ResolvedStyle::default(), &cls("bg-[#3366cc]"));
        assert_eq!(
            hex.state.base.background,
            Color::from_hex("#3366cc").unwrap()
        );
        let translucent = r.resolve_classes(&ResolvedStyle::default(), &cls("bg-blue-600/25"));
        assert!((translucent.state.base.background.a - 0.25).abs() < 1e-6);
        let black = r.resolve_classes(&ResolvedStyle::default(), &cls("bg-black/50"));
        assert_eq!(black.state.base.background, Color::rgba(0.0, 0.0, 0.0, 0.5));
    }

    #[test]
    fn borda_aceita_largura_e_cor() {
        let r = light();
        let state = r
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list("border border-2 border-red-500"),
            )
            .state;
        assert_eq!(state.base.border_width, 2.0);
        assert_eq!(state.base.border_color, theme_color("red-500"));
        let none = r.resolve_classes(&ResolvedStyle::default(), &cls("border-none"));
        assert_eq!(none.state.base.border_width, 0.0);
        let bare = r.resolve_classes(&ResolvedStyle::default(), &cls("border"));
        assert_eq!(bare.state.base.border_width, 1.0);
    }

    #[test]
    fn sombra_e_pill() {
        let r = light();
        let state = r
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list("shadow-lg rounded-full"),
            )
            .state;
        assert!(state.base.shadow.blur > 0.0);
        assert!(state.base.shadow.color.a > 0.0);
        assert_eq!(state.base.radius, PILL_RADIUS);
        let flat = r.resolve_classes(&ResolvedStyle::default(), &cls("shadow-none"));
        assert_eq!(flat.state.base.shadow.blur, 0.0);
        let bare = r.resolve_classes(&ResolvedStyle::default(), &cls("shadow"));
        assert!(bare.state.base.shadow.blur > 0.0);
    }

    #[test]
    fn prefixo_dark_so_vale_no_modo_escuro() {
        let theme = Theme::default();
        let sheet = StyleSheet::default();
        let light = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let dark = StyleResolver::new(&theme, &sheet, ThemeMode::Dark);
        let classes = parse_class_list("bg-white dark:bg-gray-900");
        assert_eq!(
            light
                .resolve_classes(&ResolvedStyle::default(), &classes)
                .state
                .base
                .background,
            theme_color("white")
        );
        assert_eq!(
            dark.resolve_classes(&ResolvedStyle::default(), &classes)
                .state
                .base
                .background,
            theme_color("gray-900")
        );
        // o token semântico vira sozinho no escuro
        let semantic = dark.resolve_classes(&ResolvedStyle::default(), &cls("bg-background"));
        assert_eq!(
            semantic.state.base.background,
            theme.color("background", ThemeMode::Dark).unwrap()
        );
    }

    #[test]
    fn theme_do_documento_sobrepoe_a_escala_padrao() {
        let mut theme = Theme::default();
        theme
            .colors
            .insert("primary".to_string(), Color::rgb(0.1, 0.2, 0.3));
        theme.radii.insert("brand".to_string(), 14.0);
        let sheet = StyleSheet::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let state = r
            .resolve_classes(
                &ResolvedStyle::default(),
                &parse_class_list("bg-primary rounded-brand"),
            )
            .state;
        assert_eq!(state.base.background, Color::rgb(0.1, 0.2, 0.3));
        assert_eq!(state.base.radius, 14.0);
    }

    #[test]
    fn propriedade_inline_vence_as_classes() {
        let r = light();
        let node = crate::ComponentNode::new(crate::ComponentType::Button)
            .with_classes(&["bg-blue-600", "hover:bg-blue-700", "text-lg"])
            .with_property(
                "background",
                PropertyValue::Color(Color::rgb(0.5, 0.0, 0.5)),
            )
            .with_property("font_size", PropertyValue::Number(28.0));
        let out = r.resolve_node(&node);
        assert_eq!(out.state.base.background, Color::rgb(0.5, 0.0, 0.5));
        assert_eq!(out.state.base.font_size, 28.0);
        // a classe continua válida para o que não foi sobrescrito
        assert_eq!(
            out.state.base.foreground,
            r.default_style(&crate::ComponentType::Button).foreground
        );
        // e o override vale também sobre as variantes
        assert_eq!(out.state.hover.background, Color::rgb(0.5, 0.0, 0.5));
    }

    #[test]
    fn estados_derivados_reproduzem_o_comportamento_antigo() {
        let r = light();
        let bare = r.resolve_node(&crate::ComponentNode::new(crate::ComponentType::Button));
        let base = bare.state.base;
        assert!(base.background.r > 0.0 && base.background.b > 0.5);
        assert!(bare.state.hover.background.r < base.background.r);
        assert!(bare.state.pressed.background.r < bare.state.hover.background.r);
        assert!(bare.state.disabled.opacity < 1.0);
        assert_eq!(bare.state.focus.border_color, base.accent);
        assert!(bare.state.focus.border_width >= 1.5);
        // Text não é interativo: nenhum estado derivado
        let label = r.resolve_node(&crate::ComponentNode::new(crate::ComponentType::Text));
        assert_eq!(label.state.hover, label.state.base);
        assert_eq!(label.state.disabled, label.state.base);
    }

    #[test]
    fn padding_por_lado_e_eixo() {
        let state = light()
            .resolve_classes(&ResolvedStyle::default(), &parse_class_list("px-3 pt-1"))
            .state;
        assert_eq!(
            state.base.padding,
            Edges {
                top: 4.0,
                right: 12.0,
                bottom: 0.0,
                left: 12.0
            }
        );
        // `py-2` depois de `pt-1` vence só em cima, embaixo herda o default
        let mixed = light()
            .resolve_classes(&ResolvedStyle::default(), &parse_class_list("pt-1 py-2"))
            .state;
        assert_eq!(mixed.base.padding.top, 8.0);
        assert_eq!(mixed.base.padding.bottom, 8.0);
        // e uma classe nomeada pode ser parcialmente sobrescrita por lado
        let mut sheet = StyleSheet::default();
        sheet.define("box", &["p-4"]);
        let theme = Theme::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let overridden = r
            .resolve_classes(&ResolvedStyle::default(), &parse_class_list("box pl-0"))
            .state;
        assert_eq!(overridden.base.padding.left, 0.0);
        assert_eq!(overridden.base.padding.right, 16.0);
    }

    #[test]
    fn texto_resolve_tamanho_antes_de_cor() {
        let r = light();
        let size = r.resolve_classes(&ResolvedStyle::default(), &cls("text-sm"));
        assert_eq!(size.state.base.font_size, 14.0);
        let hue = r.resolve_classes(&ResolvedStyle::default(), &cls("text-red-500"));
        assert_eq!(hue.state.base.foreground, theme_color("red-500"));
        assert_eq!(hue.state.base.font_size, ResolvedStyle::default().font_size);
    }

    #[test]
    fn default_style_por_tipo_bate_com_o_visual_atual() {
        let r = light();
        let button = r.default_style(&crate::ComponentType::Button);
        assert_eq!(button.background, theme_color("primary"));
        assert_eq!(button.foreground, theme_color("primary-fg"));
        assert_eq!(button.radius, 6.0);
        assert_eq!(button.border_width, 0.0);
        let text = r.default_style(&crate::ComponentType::Text);
        assert_eq!(text.background.a, 0.0, "Texto não pinta fundo");
        assert_eq!(text.border_width, 0.0);
        let input = r.default_style(&crate::ComponentType::TextInput);
        assert_eq!(input.border_width, 1.0);
        assert_eq!(input.radius, 4.0);
        let bar = r.default_style(&crate::ComponentType::ProgressBar);
        assert_eq!(bar.border_width, 0.0);
        assert!(bar.background.a > 0.0);
        // no escuro o fundo do container vira o token de superfície do tema
        let dark = StyleResolver::new(theme(), sheet(), ThemeMode::Dark);
        assert_ne!(
            dark.default_style(&crate::ComponentType::Container)
                .background,
            r.default_style(&crate::ComponentType::Container).background
        );
    }

    #[test]
    fn resolve_node_aplica_a_cascata_completa() {
        let mut sheet = StyleSheet::default();
        // redefinir um preset embutido: a definição do documento vale inteira
        sheet.define("btn", &["rounded-lg", "px-4", "font-medium"]);
        let theme = Theme::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let node = crate::ComponentNode::new(crate::ComponentType::Button)
            .with_classes(&["btn", "btn-perigo"])
            .with_property("font_size", PropertyValue::Number(20.0));
        // "btn-perigo" não existe em lugar nenhum: vira desconhecido, btn sim
        let out = r.resolve_node(&node);
        assert_eq!(out.unknown, vec!["btn-perigo".to_string()]);
        assert_eq!(out.state.base.radius, 8.0);
        assert_eq!(out.state.base.padding.left, 16.0);
        assert_eq!(out.state.base.font_size, 20.0);
        // o default do tipo (primary) continua valendo para o fundo
        assert_eq!(out.state.base.background, theme_color("primary"));
    }

    #[test]
    fn presets_embutidos_valem_sem_biblioteca_no_documento() {
        let theme = Theme::default();
        let sheet = StyleSheet::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let out = r.resolve_node(
            &crate::ComponentNode::new(crate::ComponentType::Button).with_classes(&["btn-danger"]),
        );
        assert!(out.unknown.is_empty());
        assert_eq!(out.state.base.background, theme_color("danger"));
        assert!(out.state.base.radius > 4.0);
    }

    /// O preset não pode fixar uma cor de escala onde o autor trocou o token
    /// semântico: trocar `primary` tem de levar o hover/pressed junto.
    #[test]
    fn presets_seguem_o_token_semantico_sobreposto() {
        let mut theme = Theme::default();
        let marca = Color::from_hex("#11685f").unwrap();
        theme.set_color("primary", marca);
        let sheet = StyleSheet::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        let btn = r
            .resolve_node(
                &crate::ComponentNode::new(crate::ComponentType::Button)
                    .with_classes(&["btn-primary"]),
            )
            .state;
        assert_eq!(btn.base.background, marca);
        assert_ne!(btn.hover.background, theme_color("blue-700"));
        assert_ne!(btn.pressed.background, theme_color("blue-800"));
        let brilho = |c: Color| c.r + c.g + c.b;
        assert!(brilho(btn.hover.background) < brilho(marca));
        assert!(brilho(btn.pressed.background) < brilho(btn.hover.background));
        let ghost = r
            .resolve_node(
                &crate::ComponentNode::new(crate::ComponentType::Button)
                    .with_classes(&["btn-ghost"]),
            )
            .state;
        assert_eq!(ghost.base.background, Color::rgba(0.0, 0.0, 0.0, 0.0));
        assert_eq!(ghost.hover.background, theme_color("surface"));
        assert_eq!(ghost.base.foreground, marca);
    }

    #[test]
    fn folha_padrao_fornece_presets_prontos() {
        let sheet = default_stylesheet();
        let theme = Theme::default();
        let r = StyleResolver::new(&theme, &sheet, ThemeMode::Light);
        for preset in [
            "btn",
            "btn-primary",
            "btn-secondary",
            "btn-danger",
            "btn-ghost",
            "input",
            "card",
            "chip",
            "title",
            "caption",
            "link",
        ] {
            let out = r.resolve_node(
                &crate::ComponentNode::new(crate::ComponentType::Button).with_classes(&[preset]),
            );
            assert!(
                out.unknown.is_empty(),
                "preset {preset} tem token morto: {:?}",
                out.unknown
            );
        }
        let danger = r.resolve_node(
            &crate::ComponentNode::new(crate::ComponentType::Button).with_classes(&["btn-danger"]),
        );
        assert_eq!(danger.state.base.background, theme_color("danger"));
        assert_eq!(danger.state.base.border_width, 0.0);
        assert_eq!(danger.state.disabled.opacity, 0.5);
    }

    #[test]
    fn derivar_tema_escuro_preserva_o_claro_e_sobe_as_cores() {
        let mut theme = Theme::default();
        theme.set_color("marrom", Color::from_hex("#7c4a1e").unwrap());
        theme.derive_dark_colors();
        let saved = theme.clone();
        theme.derive_dark_colors();
        assert_eq!(theme, saved, "derivar duas vezes não muda nada");
        // o modo claro do autor não é tocado
        assert_eq!(
            theme.color("primary", ThemeMode::Light).unwrap(),
            Color::from_hex("#2563eb").unwrap()
        );
        // fundo vira escuro, primary vira um azul mais claro
        let bg = theme.color("background", ThemeMode::Dark).unwrap();
        assert!(bg.r < 0.2 && bg.g < 0.2 && bg.b < 0.3, "fundo {bg:?}");
        let primary = theme.color("primary", ThemeMode::Dark).unwrap();
        assert!(primary.r > 0.3 && primary.b > 0.9, "primário {primary:?}");
        // tokens próprios ficam quietos até o autor mexer neles
        assert_eq!(
            theme.color("marrom", ThemeMode::Dark),
            theme.color("marrom", ThemeMode::Light)
        );
        assert_eq!(theme.custom_color_names(), vec!["marrom".to_string()]);
    }

    #[test]
    fn documento_antigo_carrega_e_nao_grava_tema_vazio() {
        let ron = r#"
            DesignDocument(version: 1, name: "T", root: ComponentNode(id: ComponentId(1), name: None, component_type: Container, properties: PropertyMap(entries: {}), layout: LayoutConstraints(x: 0.0, y: 0.0, width: Px(100.0), height: Px(100.0), min_width: Auto, min_height: Auto, max_width: Auto, max_height: Auto, margin: Edges(top: 0.0, right: 0.0, bottom: 0.0, left: 0.0), padding: Edges(top: 0.0, right: 0.0, bottom: 0.0, left: 0.0), flex_direction: Row, justify_content: Start, align_items: Stretch, gap: 0.0), children: [], events: [], visible: true), event_bindings: [], metadata: DocumentMetadata(target_width: 360.0, target_height: 640.0, target_platform: Both))
        "#;
        let doc = crate::DesignDocument::from_ron(ron).expect("documento antigo deve carregar");
        assert!(doc.root.classes.is_empty());
        assert!(doc.theme.is_empty());
        assert!(doc.styles.is_empty());
        assert_eq!(doc.mode, ThemeMode::Light);
        let saved = doc.to_ron().unwrap();
        // sem overrides do autor, nada de paleta inteira no arquivo
        assert!(!saved.contains("blue-600"));
        assert!(!saved.contains("classes:"));
        assert!(!saved.contains("theme:"));
        // o round-trip preserva as classes quando existem
        let mut with_classes = doc.clone();
        with_classes.root.classes = parse_class_list("bg-blue-600 p-4");
        with_classes
            .styles
            .define("card", &["rounded-xl", "shadow-md"]);
        let reloaded = crate::DesignDocument::from_ron(&with_classes.to_ron().unwrap()).unwrap();
        assert_eq!(reloaded.root.classes, vec!["bg-blue-600", "p-4"]);
        assert_eq!(reloaded.styles.get("card").unwrap().len(), 2);
    }

    #[test]
    fn catalogo_de_tokens_para_o_autocomplete() {
        let all = builtin_utility_suggestions();
        for wanted in [
            "bg-blue-600",
            "text-primary",
            "accent-danger",
            "border-gray-300",
            "text-xs",
            "font-bold",
            "rounded-lg",
            "rounded-full",
            "p-4",
            "px-2",
            "shadow-md",
            "opacity-50",
            "border-2",
        ] {
            assert!(all.iter().any(|token| token == wanted), "faltou {wanted}");
        }
        let mut doc = Theme::default();
        doc.set_color("marrom", Color::rgb(0.55, 0.35, 0.17));
        doc.set_radius("bolha", 30.0);
        let extras = document_utility_suggestions(&doc);
        assert!(extras.contains(&"bg-marrom".to_string()));
        assert!(extras.contains(&"rounded-bolha".to_string()));
        // a escala padrão não se repete na lista do documento
        assert!(!extras.contains(&"bg-blue-600".to_string()));
        assert!(class_names(&StyleSheet::default()).contains(&"btn-primary".to_string()));
    }

    #[test]
    fn todo_token_sugerado_resolve_de_verdade() {
        let mut doc = Theme::default();
        doc.set_color("marrom", Color::rgb(0.55, 0.35, 0.17));
        doc.set_radius("bolha", 30.0);
        doc.set_shadow("dura", Shadow::new(2.0, 2.0, 0.5));
        doc.set_font_size("gigante", 64.0);
        let sheet = StyleSheet::default();
        let resolver = StyleResolver::new(&doc, &sheet, ThemeMode::Light);
        let mut tokens: Vec<String> = builtin_utility_suggestions().to_vec();
        tokens.extend(document_utility_suggestions(&doc));
        assert!(tokens.len() > 400);
        for token in &tokens {
            let found = resolver.resolve_style(
                &crate::ComponentType::Container,
                &cls(token),
                &StyleDecl::default(),
            );
            assert!(
                found.unknown.is_empty(),
                "token sugerido não resolve: {token}"
            );
        }
    }
}
