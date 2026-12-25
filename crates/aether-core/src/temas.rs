//! Temas prontos: um clique troca as cores e os cantos do app inteiro.
//!
//! Um tema só escreve os tokens semânticos (`primary`, `background`…), que as classes
//! prontas e o estilo padrão dos componentes já usam. Os tokens que o autor criou e os
//! estilos das classes ficam como estão.

use crate::properties::Color;
use crate::style::{Theme, ThemeMode};

pub struct TemaPronto {
    pub nome: &'static str,
    /// O modo em que o tema foi pensado; o outro continua disponível.
    pub modo: ThemeMode,
    /// Na ordem de [`NOMES`]; `None` devolve as cores padrão.
    cores: Option<(Paleta, Paleta)>,
    /// Raio dos botões e campos (`md`) e o dos cartões (`xl`).
    cantos: Option<(f32, f32)>,
}

type Paleta = [&'static str; 11];

/// Os tokens que um tema escreve, na ordem das paletas.
const NOMES: Paleta = [
    "primary",
    "primary-fg",
    "danger",
    "success",
    "warning",
    "info",
    "background",
    "surface",
    "text",
    "muted",
    "border",
];

/// Os dois raios que um tema mexe.
const CANTOS: [&str; 2] = ["md", "xl"];

impl TemaPronto {
    /// As cores que mostram o tema numa amostra: fundo, destaque e texto, no modo dele.
    pub fn amostra(&self) -> (Color, Color, Color) {
        let mut tema = Theme::default();
        tema.aplicar(self);
        let cor = |nome: &str| {
            tema.color(nome, self.modo)
                .unwrap_or(Color::rgb(0.5, 0.5, 0.5))
        };
        (cor("background"), cor("primary"), cor("text"))
    }
}

impl Theme {
    /// Troca as cores semânticas e os cantos pelos do tema pronto.
    pub fn aplicar(&mut self, tema: &TemaPronto) {
        for (casa, nome) in NOMES.iter().enumerate() {
            self.colors.remove(*nome);
            self.dark_colors.remove(*nome);
            let Some((claro, escuro)) = &tema.cores else {
                continue;
            };
            if let Some(cor) = Color::from_hex(claro[casa]) {
                self.set_color(nome, cor);
            }
            if let Some(cor) = Color::from_hex(escuro[casa]) {
                self.set_dark_color(nome, cor);
            }
        }
        for nome in CANTOS {
            self.radii.remove(nome);
        }
        if let Some((botao, cartao)) = tema.cantos {
            self.set_radius(CANTOS[0], botao);
            self.set_radius(CANTOS[1], cartao);
        }
    }

    /// `true` quando aplicar o tema não mudaria nada — é como a IDE marca o escolhido.
    pub fn esta_com(&self, tema: &TemaPronto) -> bool {
        let mut depois = self.clone();
        depois.aplicar(tema);
        depois == *self
    }
}

pub fn temas_prontos() -> &'static [TemaPronto] {
    TEMAS
}

const TEMAS: &[TemaPronto] = &[
    TemaPronto {
        nome: "Padrão",
        modo: ThemeMode::Light,
        cores: None,
        cantos: None,
    },
    TemaPronto {
        nome: "Oceano",
        modo: ThemeMode::Light,
        cores: Some((
            [
                "#0369a1", "#ffffff", "#c81e1e", "#15803d", "#b45309", "#0369a1", "#f0f9ff",
                "#ffffff", "#0c3a5b", "#4b6a80", "#bae6fd",
            ],
            [
                "#38bdf8", "#06263a", "#f87171", "#4ade80", "#fbbf24", "#7dd3fc", "#071c2c",
                "#0d2b42", "#e0f2fe", "#93b8d1", "#1d4564",
            ],
        )),
        cantos: Some((8.0, 14.0)),
    },
    TemaPronto {
        nome: "Esmeralda",
        modo: ThemeMode::Light,
        cores: Some((
            [
                "#047857", "#ffffff", "#c81e1e", "#15803d", "#b45309", "#0369a1", "#f0fdf4",
                "#ffffff", "#064e3b", "#4d7265", "#bbf7d0",
            ],
            [
                "#34d399", "#022c1e", "#f87171", "#4ade80", "#fbbf24", "#38bdf8", "#05201a",
                "#0a3127", "#d1fae5", "#8fc4b0", "#15503f",
            ],
        )),
        cantos: None,
    },
    TemaPronto {
        nome: "Violeta",
        modo: ThemeMode::Light,
        cores: Some((
            [
                "#6d28d9", "#ffffff", "#c81e1e", "#15803d", "#b45309", "#0369a1", "#faf5ff",
                "#ffffff", "#2e1065", "#6b5b8a", "#e9d5ff",
            ],
            [
                "#a78bfa", "#1e1147", "#f87171", "#4ade80", "#fbbf24", "#38bdf8", "#150d2b",
                "#221541", "#ede9fe", "#b3a5da", "#3b2a66",
            ],
        )),
        cantos: Some((10.0, 18.0)),
    },
    TemaPronto {
        nome: "Pôr do sol",
        modo: ThemeMode::Light,
        cores: Some((
            [
                "#c2410c", "#ffffff", "#b91c1c", "#15803d", "#a16207", "#0369a1", "#fff7ed",
                "#ffffff", "#431407", "#865c4a", "#fed7aa",
            ],
            [
                "#fb923c", "#2b1002", "#f87171", "#4ade80", "#fbbf24", "#38bdf8", "#1f0f08",
                "#311a0f", "#ffedd5", "#cfa58f", "#5a3118",
            ],
        )),
        cantos: Some((14.0, 22.0)),
    },
    TemaPronto {
        nome: "Grafite",
        modo: ThemeMode::Light,
        cores: Some((
            [
                "#27272a", "#ffffff", "#c81e1e", "#15803d", "#a16207", "#0369a1", "#f4f4f5",
                "#ffffff", "#18181b", "#5b5b66", "#d4d4d8",
            ],
            [
                "#e4e4e7", "#18181b", "#f87171", "#4ade80", "#fbbf24", "#38bdf8", "#131316",
                "#1f1f24", "#f4f4f5", "#a1a1aa", "#36363e",
            ],
        )),
        cantos: Some((4.0, 8.0)),
    },
    TemaPronto {
        nome: "Meia-noite",
        modo: ThemeMode::Dark,
        cores: Some((
            [
                "#4338ca", "#ffffff", "#c81e1e", "#15803d", "#b45309", "#0369a1", "#eef2ff",
                "#ffffff", "#1e1b4b", "#5b5f8a", "#c7d2fe",
            ],
            [
                "#818cf8", "#0b1020", "#f87171", "#4ade80", "#fbbf24", "#38bdf8", "#0b1020",
                "#151b2e", "#e5e7ff", "#9aa3c7", "#2a3353",
            ],
        )),
        cantos: Some((8.0, 14.0)),
    },
    TemaPronto {
        nome: "Neon",
        modo: ThemeMode::Dark,
        cores: Some((
            [
                "#a21caf", "#ffffff", "#c81e1e", "#15803d", "#a16207", "#0369a1", "#fdf4ff",
                "#ffffff", "#3b0764", "#7a5a86", "#f5d0fe",
            ],
            [
                "#22d3ee", "#04252b", "#fb7185", "#4ade80", "#facc15", "#38bdf8", "#09090b",
                "#141418", "#f4f4f5", "#a1a1aa", "#2e2e36",
            ],
        )),
        cantos: Some((4.0, 8.0)),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn luminancia(cor: Color) -> f32 {
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(cor.r) + 0.7152 * linear(cor.g) + 0.0722 * linear(cor.b)
    }

    fn contraste(a: Color, b: Color) -> f32 {
        let (x, y) = (luminancia(a), luminancia(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Um tema bonito e ilegível não serve: os pares que o app usa passam de 4,5.
    #[test]
    fn todo_tema_se_le_nos_dois_modos() {
        for pronto in temas_prontos() {
            let mut tema = Theme::default();
            tema.aplicar(pronto);
            for modo in [ThemeMode::Light, ThemeMode::Dark] {
                let cor = |nome: &str| tema.color(nome, modo).expect("token semântico");
                for (letra, fundo, minimo) in [
                    ("text", "background", 4.5),
                    ("text", "surface", 4.5),
                    ("primary-fg", "primary", 4.5),
                    ("muted", "background", 4.0),
                    ("primary", "background", 3.0),
                ] {
                    let medido = contraste(cor(letra), cor(fundo));
                    assert!(
                        medido >= minimo,
                        "{} {modo:?}: {letra} sobre {fundo} = {medido:.2}",
                        pronto.nome
                    );
                }
            }
        }
    }

    #[test]
    fn aplicar_marca_o_tema_e_o_padrao_limpa_tudo_o_que_ele_mexeu() {
        let mut tema = Theme::default();
        let proprio = Color::rgb(0.2, 0.4, 0.6);
        tema.set_color("marrom", proprio);
        tema.set_radius("pill", 40.0);
        let oceano = &temas_prontos()[1];
        assert!(!tema.esta_com(oceano));
        tema.aplicar(oceano);
        assert!(tema.esta_com(oceano));
        assert!(!tema.esta_com(&temas_prontos()[2]));
        tema.aplicar(&temas_prontos()[0]);
        assert_eq!(tema.colors.len(), 1, "só o token do autor sobra");
        assert_eq!(tema.colors.get("marrom"), Some(&proprio));
        assert!(tema.dark_colors.is_empty());
        assert_eq!(tema.radii.len(), 1);
    }
}
