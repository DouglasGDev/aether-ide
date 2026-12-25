//! A ajuda do IDE (F1): os textos de `docs/ajuda`, embutidos no executável, e a referência
//! dos componentes montada do mesmo registro que a paleta e o inspetor usam.

use crate::*;
use egui::text::LayoutJob;
use egui::{FontId, TextFormat};
use std::sync::OnceLock;

/// (título, texto). A ordem é a da lista à esquerda.
const TEXTOS: &[(&str, &str)] = &[
    (
        "Primeiros passos",
        include_str!("../../../../docs/ajuda/comecar.md"),
    ),
    (
        "Telas e componentes",
        include_str!("../../../../docs/ajuda/telas.md"),
    ),
    (
        "Aparência",
        include_str!("../../../../docs/ajuda/aparencia.md"),
    ),
    (
        "Ver no celular",
        include_str!("../../../../docs/ajuda/celular.md"),
    ),
    (
        "Gerar APK (Android)",
        include_str!("../../../../docs/ajuda/android.md"),
    ),
    (
        "Câmera e recursos do celular",
        include_str!("../../../../docs/ajuda/recursos.md"),
    ),
    (
        "Eventos e código",
        include_str!("../../../../docs/ajuda/eventos.md"),
    ),
    (
        "A linguagem (Rust)",
        include_str!("../../../../docs/ajuda/linguagem.md"),
    ),
    (
        "O que o app sabe fazer",
        include_str!("../../../../docs/ajuda/app.md"),
    ),
    ("Dados", include_str!("../../../../docs/ajuda/dados.md")),
    (
        "Bibliotecas",
        include_str!("../../../../docs/ajuda/bibliotecas.md"),
    ),
    (
        "Seus componentes",
        include_str!("../../../../docs/ajuda/componentes-proprios.md"),
    ),
    (
        "Atalhos e erros",
        include_str!("../../../../docs/ajuda/atalhos.md"),
    ),
];

const COMPONENTES: &str = "Componentes e seus eventos";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Bloco {
    Titulo(u8, String),
    Paragrafo(String),
    Item(String),
    Codigo(String),
}

fn blocos(texto: &str) -> Vec<Bloco> {
    let mut out = Vec::new();
    let mut paragrafo = String::new();
    let mut linhas = texto.lines();
    let fechar = |paragrafo: &mut String, out: &mut Vec<Bloco>| {
        if !paragrafo.is_empty() {
            out.push(Bloco::Paragrafo(std::mem::take(paragrafo)));
        }
    };
    while let Some(linha) = linhas.next() {
        let limpa = linha.trim_end();
        if limpa.starts_with("```") {
            fechar(&mut paragrafo, &mut out);
            let codigo: Vec<&str> = linhas
                .by_ref()
                .take_while(|l| !l.starts_with("```"))
                .collect();
            out.push(Bloco::Codigo(codigo.join("\n")));
        } else if let Some(item) = limpa.strip_prefix("- ") {
            fechar(&mut paragrafo, &mut out);
            out.push(Bloco::Item(item.to_string()));
        } else if limpa.starts_with('#') {
            fechar(&mut paragrafo, &mut out);
            let nivel = limpa.chars().take_while(|c| *c == '#').count();
            out.push(Bloco::Titulo(
                nivel.min(3) as u8,
                limpa[nivel..].trim().to_string(),
            ));
        } else if limpa.is_empty() {
            fechar(&mut paragrafo, &mut out);
        } else {
            if !paragrafo.is_empty() {
                paragrafo.push(' ');
            }
            paragrafo.push_str(limpa);
        }
    }
    fechar(&mut paragrafo, &mut out);
    out
}

/// A referência dos componentes: um título por peça, com os eventos e o código de costume.
fn referencia_dos_componentes() -> &'static str {
    static TEXTO: OnceLock<String> = OnceLock::new();
    TEXTO.get_or_init(|| {
        let mut out = format!(
            "# {COMPONENTES}\n\nCom um componente selecionado, F1 abre esta página nele. Nos exemplos, troque \
             o nome entre aspas pelo nome do seu componente.\n"
        );
        for def in aether_widgets::all_widget_defs() {
            out.push_str(&format!("\n## {}\n\n", def.display_name));
            let chave = format!("{:?}", def.component_type);
            let eventos: Vec<&str> = aether_core::supported_events_for(&chave)
                .iter()
                .map(|evento| nome_do_evento(evento))
                .collect();
            if eventos.is_empty() {
                out.push_str("Não dispara eventos.\n");
            } else {
                out.push_str(&format!("Eventos: {}.\n", eventos.join(", ")));
            }
            let exemplo = panels::code::exemplo_do_componente(&def.component_type, &chave);
            if !exemplo.is_empty() {
                out.push_str(&format!("\n```rust\n{exemplo}\n```\n"));
            }
        }
        out
    })
}

fn nome_do_evento(evento: &str) -> &'static str {
    match evento {
        "onClick" => "Clique",
        "onChange" => "Alteração",
        "onSubmit" => "Enter",
        "onFocus" => "Ganhou o foco",
        "onBlur" => "Perdeu o foco",
        "onLongPress" => "Toque longo",
        "onScroll" => "Rolagem",
        "onSwipeLeft" => "Deslizar para a esquerda",
        "onSwipeRight" => "Deslizar para a direita",
        _ => "Outro",
    }
}

fn paginas() -> Vec<(&'static str, &'static str)> {
    let mut out = TEXTOS.to_vec();
    out.insert(2, (COMPONENTES, referencia_dos_componentes()));
    out
}

#[derive(Default)]
pub(crate) struct Ajuda {
    pub(crate) aberta: bool,
    pagina: usize,
    busca: String,
    /// Título para onde rolar na próxima vez que a página for desenhada.
    alvo: Option<String>,
}

impl Ajuda {
    fn abrir_em(&mut self, titulo: &str, alvo: Option<String>) {
        self.pagina = paginas()
            .iter()
            .position(|(nome, _)| *nome == titulo)
            .unwrap_or(0);
        self.alvo = alvo;
        self.busca.clear();
        self.aberta = true;
    }
}

/// `texto com `código` e **negrito**` em trechos formatados.
fn formatado(texto: &str, tamanho: f32, largura: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = largura;
    for (i, parte) in texto.split('`').enumerate() {
        if i % 2 == 1 {
            job.append(
                parte,
                0.0,
                TextFormat {
                    font_id: FontId::monospace(tamanho - 1.0),
                    color: ACCENT,
                    background: CANVAS,
                    ..Default::default()
                },
            );
            continue;
        }
        for (j, trecho) in parte.split("**").enumerate() {
            let forte = j % 2 == 1;
            job.append(
                trecho,
                0.0,
                TextFormat {
                    font_id: FontId::proportional(if forte { tamanho + 0.5 } else { tamanho }),
                    color: if forte { ACCENT } else { TEXTO_DA_AJUDA },
                    ..Default::default()
                },
            );
        }
    }
    job
}

const TEXTO_DA_AJUDA: egui::Color32 = egui::Color32::from_rgb(31, 41, 55);

fn desenhar(ui: &mut egui::Ui, bloco: &Bloco) -> egui::Response {
    let largura = ui.available_width();
    match bloco {
        Bloco::Titulo(nivel, texto) => {
            let tamanho = match nivel {
                1 => 20.0,
                2 => 15.5,
                _ => 13.5,
            };
            ui.add_space(if *nivel == 1 { 2.0 } else { 10.0 });
            ui.label(RichText::new(texto).size(tamanho).strong())
        }
        Bloco::Paragrafo(texto) => ui.label(formatado(texto, 13.0, largura)),
        Bloco::Item(texto) => {
            ui.horizontal_top(|ui| {
                ui.label("•");
                let resto = ui.available_width();
                ui.label(formatado(texto, 13.0, resto));
            })
            .response
        }
        Bloco::Codigo(codigo) => {
            egui::Frame::new()
                .fill(CANVAS)
                .corner_radius(6.0)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(RichText::new(codigo).monospace().size(12.0))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    if ui.small_button("Copiar").clicked() {
                        ui.ctx().copy_text(codigo.clone());
                    }
                })
                .response
        }
    }
}

impl AetherIde {
    /// F1: no código abre a lista do que o `app` faz; com um componente marcado, a página dele.
    pub(crate) fn abrir_ajuda(&mut self) {
        if self.code_window {
            self.ajuda.abrir_em("O que o app sabe fazer", None);
            return;
        }
        let escolhido = self
            .selection
            .primary()
            .filter(|id| *id != self.doc.root.id)
            .and_then(|id| self.doc.root.find(id))
            .and_then(|no| {
                aether_widgets::all_widget_defs()
                    .into_iter()
                    .find(|d| d.component_type == no.component_type)
            });
        match escolhido {
            Some(def) => self
                .ajuda
                .abrir_em(COMPONENTES, Some(def.display_name.to_string())),
            None => self.ajuda.abrir_em("Primeiros passos", None),
        }
    }

    pub(crate) fn show_ajuda_window(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.abrir_ajuda();
        }
        if !self.ajuda.aberta {
            return;
        }
        let paginas = paginas();
        let mut aberta = true;
        egui::Window::new("Ajuda do Aether")
            .id(egui::Id::new("ajuda_window"))
            .default_size([780.0, 560.0])
            .open(&mut aberta)
            .show(ctx, |ui| {
                // Os dois painéis de dentro não empurram a janela: sem o mínimo ela fica do
                // tamanho do índice e o texto vaza para fora da moldura.
                ui.set_min_size(ui.available_size().max(egui::vec2(720.0, 480.0)));
                egui::SidePanel::left("ajuda_indice")
                    .resizable(false)
                    .exact_width(210.0)
                    .show_inside(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ajuda.busca)
                                .hint_text("buscar na ajuda")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                        let filtro = self.ajuda.busca.trim().to_lowercase();
                        let mut achou = false;
                        for (casa, (titulo, texto)) in paginas.iter().enumerate() {
                            if !filtro.is_empty()
                                && !titulo.to_lowercase().contains(&filtro)
                                && !texto.to_lowercase().contains(&filtro)
                            {
                                continue;
                            }
                            achou = true;
                            if ui
                                .selectable_label(self.ajuda.pagina == casa, *titulo)
                                .clicked()
                            {
                                self.ajuda.pagina = casa;
                                self.ajuda.alvo = None;
                            }
                        }
                        if !achou {
                            panel::empty_state(ui, "nada com essas palavras.");
                        }
                    });
                let (titulo, texto) = paginas[self.ajuda.pagina.min(paginas.len() - 1)];
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    // No quadro de medida ainda não há para onde rolar: o alvo espera.
                    let alvo = if ui.is_sizing_pass() {
                        None
                    } else {
                        self.ajuda.alvo.take()
                    };
                    egui::ScrollArea::vertical()
                        .id_salt(("ajuda_pagina", titulo))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for bloco in blocos(texto) {
                                let resposta = desenhar(ui, &bloco);
                                if let Bloco::Titulo(_, nome) = &bloco
                                    && alvo.as_deref() == Some(nome)
                                {
                                    resposta.scroll_to_me(Some(egui::Align::TOP));
                                }
                            }
                        });
                });
            });
        if !aberta {
            self.ajuda.aberta = false;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A ajuda não pode ensinar método que o `app` não tem.
    #[test]
    fn todo_metodo_do_app_citado_existe() {
        let fonte = include_str!("../../../aether-runtime/src/app.rs");
        let mut citados = 0;
        for (titulo, texto) in paginas() {
            for resto in texto.split("app.").skip(1) {
                let nome: String = resto
                    .chars()
                    .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                    .collect();
                if !resto[nome.len()..].starts_with('(') {
                    continue;
                }
                citados += 1;
                assert!(
                    fonte.contains(&format!("pub fn {nome}(")),
                    "«{titulo}» cita app.{nome}(), que não existe"
                );
            }
        }
        assert!(citados > 20);
    }

    #[test]
    fn toda_pagina_tem_titulo_e_a_referencia_cobre_a_paleta() {
        for (titulo, texto) in paginas() {
            let blocos = blocos(texto);
            assert!(
                matches!(blocos.first(), Some(Bloco::Titulo(1, _))),
                "«{titulo}» não começa com título"
            );
            assert_eq!(
                texto.matches("```").count() % 2,
                0,
                "«{titulo}»: cerca aberta"
            );
        }
        let referencia = blocos(referencia_dos_componentes());
        for def in aether_widgets::all_widget_defs() {
            assert!(
                referencia.contains(&Bloco::Titulo(2, def.display_name.to_string())),
                "{} ficou fora da ajuda",
                def.display_name
            );
        }
    }

    #[test]
    fn f1_abre_na_pagina_do_que_esta_selecionado() {
        let mut app = AetherIde::default();
        app.abrir_ajuda();
        assert_eq!(app.ajuda.pagina, 0);
        let botao = aether_widgets::all_widget_defs()
            .into_iter()
            .find(|d| d.component_type == ComponentType::Button)
            .unwrap()
            .create_node();
        let id = botao.id;
        app.doc.root.children.push(botao);
        app.selection.select(id);
        app.abrir_ajuda();
        assert_eq!(paginas()[app.ajuda.pagina].0, COMPONENTES);
        assert_eq!(app.ajuda.alvo.as_deref(), Some("Botão"));
        app.code_window = true;
        app.abrir_ajuda();
        assert_eq!(paginas()[app.ajuda.pagina].0, "O que o app sabe fazer");
    }
}
