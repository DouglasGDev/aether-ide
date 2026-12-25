//! A saída do `cargo run` dentro do IDE: o build, os erros clicáveis e o que o app imprime.
//!
//! O console separado fechava junto com o processo — um erro de compilação piscava e
//! sumia, e o IDE só sabia dizer "app encerrado".

use crate::*;
use egui::Color32;
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

/// Linhas guardadas: um app que imprime em laço não pode comer a memória do IDE.
const LIMITE: usize = 4000;

/// Em que pé está a execução.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Fase {
    #[default]
    Parado,
    Compilando,
    Rodando,
    Encerrado,
    /// O APK ficou pronto.
    Pronto,
    Falhou,
}

#[derive(Default)]
pub(crate) struct Saida {
    pub(crate) visivel: bool,
    pub(crate) fase: Fase,
    linhas: Vec<String>,
    canal: Option<Receiver<String>>,
    /// Quando a execução é a montagem de um APK: a pasta em que ele sai.
    pub(crate) apk: Option<std::path::PathBuf>,
}

impl Saida {
    /// Começa uma execução: as linhas do processo passam a chegar por aqui.
    pub(crate) fn acompanhar(&mut self, filho: &mut std::process::Child, aviso: egui::Context) {
        let (envia, recebe) = std::sync::mpsc::channel();
        if let Some(fluxo) = filho.stdout.take() {
            ler(fluxo, envia.clone(), aviso.clone());
        }
        if let Some(fluxo) = filho.stderr.take() {
            ler(fluxo, envia, aviso);
        }
        self.canal = Some(recebe);
        self.linhas.clear();
        self.apk = None;
        self.fase = Fase::Compilando;
        self.visivel = true;
    }

    /// Traz o que chegou desde o último quadro. `true` enquanto ainda há quem escreva.
    pub(crate) fn drenar(&mut self) -> bool {
        let Some(canal) = &self.canal else {
            return false;
        };
        loop {
            match canal.try_recv() {
                Ok(linha) => {
                    if self.fase == Fase::Compilando && linha.trim_start().starts_with("Running `")
                    {
                        self.fase = Fase::Rodando;
                    }
                    self.linhas.push(linha);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.canal = None;
                    break;
                }
            }
        }
        if self.linhas.len() > LIMITE {
            self.linhas.drain(..self.linhas.len() - LIMITE);
        }
        self.canal.is_some()
    }

    pub(crate) fn erros(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| l.starts_with("error[") || l.starts_with("error:"))
            // O resumo do cargo não é um erro a mais.
            .filter(|l| !l.starts_with("error: could not compile"))
            .count()
    }

    /// Cada erro com o lugar dele — a lista de mensagens do Delphi, sem garimpar o log.
    pub(crate) fn diagnosticos(&self) -> Vec<Diagnostico> {
        let mut out = Vec::new();
        let mut pendente: Option<&str> = None;
        for linha in &self.linhas {
            if linha.starts_with("error") && !linha.starts_with("error: could not compile") {
                pendente = Some(linha.split_once(": ").map_or(linha.as_str(), |(_, m)| m));
            } else if linha.starts_with("warning") {
                pendente = None;
            } else if let Some((arquivo, numero)) = local_do_erro(linha) {
                let mensagem = if linha.contains("panicked at") {
                    Some("o app parou com um erro aqui")
                } else {
                    pendente.take()
                };
                if let Some(mensagem) = mensagem {
                    out.push(Diagnostico {
                        mensagem: mensagem.to_string(),
                        arquivo: arquivo.to_string(),
                        linha: numero,
                    });
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn com_linhas(linhas: &[&str]) -> Self {
        Self {
            linhas: linhas.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostico {
    pub(crate) mensagem: String,
    pub(crate) arquivo: String,
    pub(crate) linha: usize,
}

/// Uma thread por cano: `cargo` fala no stderr, o `println!` do app no stdout.
fn abrir_pasta(pasta: &std::path::Path) {
    let programa = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    // O Explorer só entende as barras do Windows.
    let caminho: std::path::PathBuf = pasta.components().collect();
    let _ = std::process::Command::new(programa).arg(caminho).spawn();
}

fn ler(fluxo: impl Read + Send + 'static, envia: Sender<String>, aviso: egui::Context) {
    std::thread::spawn(move || {
        let mut leitor = BufReader::new(fluxo);
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            match leitor.read_until(b'\n', &mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let linha = String::from_utf8_lossy(&bytes);
                    if envia.send(linha.trim_end().to_string()).is_err() {
                        break;
                    }
                    aviso.request_repaint();
                }
            }
        }
        aviso.request_repaint();
    });
}

/// O `arquivo:linha` de uma linha de diagnóstico do `rustc` ou de um `panic`.
pub(crate) fn local_do_erro(linha: &str) -> Option<(&str, usize)> {
    let resto = linha
        .trim_start()
        .strip_prefix("--> ")
        .or_else(|| linha.split_once("panicked at ").map(|(_, r)| r))?;
    let onde = resto.find(".rs:")? + 3;
    let numero = resto[onde + 1..].split(':').next()?.trim().parse().ok()?;
    Some((&resto[..onde], numero))
}

fn cor_da_linha(linha: &str) -> Color32 {
    let limpa = linha.trim_start();
    if linha.starts_with("error") || linha.contains("panicked at") {
        panel::Tone::Bad.cor()
    } else if linha.starts_with("warning") {
        panel::Tone::Warn.cor()
    } else if [
        "Compiling ",
        "Finished ",
        "Running ",
        "Locking ",
        "Updating ",
    ]
    .iter()
    .any(|p| limpa.starts_with(p))
    {
        MUTED
    } else {
        TEXT
    }
}

impl AetherIde {
    /// O painel de baixo. Só existe depois da primeira execução e até o autor fechar.
    pub(crate) fn draw_output(&mut self, ctx: &egui::Context) {
        if !self.saida.visivel {
            return;
        }
        let mut abrir: Option<(String, usize)> = None;
        egui::TopBottomPanel::bottom("output")
            .resizable(true)
            .default_height(190.0)
            .height_range(90.0..=480.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .stroke(egui::Stroke::new(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                self.draw_output_header(ui);
                let erros = self.saida.diagnosticos();
                for erro in erros.iter().take(4) {
                    let arquivo = erro.arquivo.replace('\\', "/");
                    let texto = format!(
                        "{}, linha {}: {}",
                        arquivo.trim_start_matches("src/"),
                        erro.linha,
                        erro.mensagem
                    );
                    if ui
                        .link(
                            RichText::new(texto)
                                .size(12.5)
                                .color(panel::Tone::Bad.cor()),
                        )
                        .on_hover_text("Abrir esta linha no editor")
                        .clicked()
                    {
                        abrir = Some((erro.arquivo.clone(), erro.linha));
                    }
                }
                if !erros.is_empty() {
                    ui.separator();
                }
                egui::ScrollArea::both()
                    .id_salt("output_lines")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for linha in &self.saida.linhas {
                            let texto = RichText::new(linha)
                                .monospace()
                                .size(12.0)
                                .color(cor_da_linha(linha));
                            match local_do_erro(linha) {
                                Some((arquivo, numero)) => {
                                    if ui
                                        .link(texto.underline())
                                        .on_hover_text("Abrir esta linha no editor")
                                        .clicked()
                                    {
                                        abrir = Some((arquivo.to_string(), numero));
                                    }
                                }
                                None => {
                                    ui.label(texto);
                                }
                            }
                        }
                    });
            });
        if let Some((arquivo, linha)) = abrir {
            self.ir_ao_erro(&arquivo, linha);
        }
    }

    fn draw_output_header(&mut self, ui: &mut egui::Ui) {
        let (estado, tom) = match self.saida.fase {
            Fase::Parado => ("parado", Tone::Neutral),
            Fase::Compilando => ("compilando…", Tone::Warn),
            Fase::Rodando => ("app aberto", Tone::Accent),
            Fase::Encerrado => ("app encerrado", Tone::Neutral),
            Fase::Pronto => ("APK pronto", Tone::Accent),
            Fase::Falhou => ("falhou", Tone::Bad),
        };
        let erros = self.saida.erros();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Saída").size(13.0).strong());
            panel::chip(ui, estado, tom);
            if erros > 0 {
                panel::chip(ui, &panel::plural(erros, "erro", "erros"), Tone::Bad);
            }
            if self.saida.fase == Fase::Compilando {
                ui.spinner();
                if self.saida.linhas.is_empty() {
                    ui.label(
                        RichText::new("a primeira compilação leva alguns minutos")
                            .size(11.0)
                            .color(MUTED),
                    );
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("Fechar a saída").clicked() {
                    self.saida.visivel = false;
                }
                if ui.button("Copiar").clicked() {
                    ui.ctx().copy_text(self.saida.linhas.join("\n"));
                }
                if self.saida.fase == Fase::Pronto
                    && let Some(pasta) = &self.saida.apk
                    && ui.button("Abrir a pasta do APK").clicked()
                {
                    abrir_pasta(pasta);
                }
            });
        });
    }

    /// Clique no erro: `handlers.rs` abre na linha; arquivo gerado abre para leitura.
    pub(crate) fn ir_ao_erro(&mut self, arquivo: &str, linha: usize) {
        self.flush_inspector();
        self.code_window = true;
        if arquivo.replace('\\', "/").ends_with("src/handlers.rs") {
            self.code_tab = CodeTab::Handlers;
            self.load_handlers();
            self.jump_fn = None;
            self.jump_linha = Some(linha);
        } else {
            self.code_tab = CodeTab::Ui;
            self.message = format!("O erro está em {arquivo}, linha {linha}, um arquivo gerado.");
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_erro_do_rustc_aponta_arquivo_e_linha() {
        assert_eq!(
            local_do_erro("  --> src\\handlers.rs:12:5"),
            Some(("src\\handlers.rs", 12))
        );
        assert_eq!(
            local_do_erro("thread 'main' panicked at src/handlers.rs:3:9:"),
            Some(("src/handlers.rs", 3))
        );
        assert_eq!(local_do_erro("   Compiling loja v0.1.0"), None);
        assert_eq!(local_do_erro("--> sem numero.rs:x"), None);
    }

    #[test]
    fn o_resumo_do_cargo_nao_conta_como_erro() {
        let saida = Saida::com_linhas(&[
            "error[E0425]: cannot find value `x` in this scope",
            "  --> src\\handlers.rs:12:5",
            "error: could not compile `loja` due to 1 previous error",
        ]);
        assert_eq!(saida.erros(), 1);
    }

    #[test]
    fn cada_erro_sai_com_a_mensagem_e_a_linha() {
        let saida = Saida::com_linhas(&[
            "warning: unused",
            "  --> src\\screens\\a.rs:1:1",
            "error[E0599]: no method named `mensagem`",
            "  --> src\\handlers.rs:9:9",
            "error: could not compile `loja` due to 1 previous error",
        ]);
        assert_eq!(
            saida.diagnosticos(),
            vec![Diagnostico {
                mensagem: "no method named `mensagem`".into(),
                arquivo: "src\\handlers.rs".into(),
                linha: 9,
            }]
        );
    }

    #[test]
    fn clicar_no_erro_dos_handlers_abre_a_linha() {
        let mut app = AetherIde::default();
        app.ir_ao_erro("src\\handlers.rs", 7);
        assert!(app.code_window);
        assert_eq!(app.jump_linha, Some(7));
        assert!(app.handlers_buffer.is_some());
    }
}
