//! A linha que roda o app sem janela. O `Probe` não atravessa threads, então ela é a dona
//! dele: recebe desenhos e toques por um canal e publica o quadro pronto no mural.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use aether_core::DesignDocument;
use aether_runtime::{Dataset, Probe};

use crate::quadro::quadro;

/// Quanto o dedo anda antes de o gesto virar rolagem em vez de toque.
const FOLGA: f32 = 10.0;

/// O que o editor tem agora.
pub struct Desenho {
    /// A tela que abre o app.
    pub inicial: String,
    /// A tela aberta no editor: quando ela muda, o celular vai junto.
    pub atual: String,
    pub telas: Vec<(String, DesignDocument)>,
    pub fontes: Vec<(String, Dataset)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Gesto {
    Baixo(f32, f32),
    Mover(f32, f32),
    Cima(f32, f32),
    Texto { campo: String, valor: String },
    Enter,
}

pub(crate) enum Comando {
    Atualizar(Box<Desenho>),
    Gesto(Gesto, Sender<()>),
    Fim,
}

/// O último quadro publicado; quem espera é acordado quando ele muda.
#[derive(Default)]
pub(crate) struct Mural {
    quadro: Mutex<(u64, Arc<String>)>,
    novo: Condvar,
}

impl Mural {
    /// O quadro em JSON. Espera até `limite` se quem pergunta já tem a `versao` atual.
    pub(crate) fn ler(&self, versao: u64, limite: Duration) -> Arc<String> {
        let guarda = self.quadro.lock().unwrap_or_else(|e| e.into_inner());
        let (guarda, _) = self
            .novo
            .wait_timeout_while(guarda, limite, |(atual, _)| *atual == versao)
            .unwrap_or_else(|e| e.into_inner());
        if guarda.1.is_empty() {
            Arc::new("{}".into())
        } else {
            Arc::clone(&guarda.1)
        }
    }

    fn publicar(&self, mut corpo: serde_json::Value, anterior: &mut String) {
        let texto = corpo.to_string();
        if texto == *anterior {
            return;
        }
        *anterior = texto;
        let mut guarda = self.quadro.lock().unwrap_or_else(|e| e.into_inner());
        guarda.0 += 1;
        corpo["v"] = guarda.0.into();
        guarda.1 = Arc::new(corpo.to_string());
        self.novo.notify_all();
    }
}

struct Toque {
    inicio: (f32, f32),
    ultimo_y: f32,
    rolando: bool,
}

struct Sessao {
    probe: Probe,
    /// A tela que o editor mostrava no último desenho.
    do_editor: String,
    toque: Option<Toque>,
}

impl Sessao {
    fn nova(desenho: Desenho, anterior: Option<&Sessao>) -> Option<Self> {
        if desenho.telas.is_empty() {
            return None;
        }
        let docs: Vec<(&str, DesignDocument)> = desenho
            .telas
            .iter()
            .map(|(nome, doc)| (nome.as_str(), doc.clone()))
            .collect();
        let fontes = desenho
            .fontes
            .iter()
            .map(|(nome, dados)| (nome.as_str(), dados.clone()))
            .collect();
        let mut probe = Probe::desenho(&desenho.inicial, &docs, fontes);
        match anterior {
            Some(antiga) => {
                probe.retomar(&antiga.probe);
                if antiga.do_editor != desenho.atual {
                    probe.mostrar(&desenho.atual);
                }
            }
            None => {
                probe.mostrar(&desenho.atual);
            }
        }
        Some(Self {
            probe,
            do_editor: desenho.atual,
            toque: None,
        })
    }

    fn gesto(&mut self, gesto: Gesto) {
        match gesto {
            Gesto::Baixo(x, y) => {
                self.toque = Some(Toque {
                    inicio: (x, y),
                    ultimo_y: y,
                    rolando: false,
                });
                self.probe.baixo((x, y));
            }
            Gesto::Mover(x, y) => {
                let Some(toque) = self.toque.as_mut() else {
                    return;
                };
                if self.probe.arrastando_controle() {
                    self.probe.mover((x, y));
                    return;
                }
                if !toque.rolando && (y - toque.inicio.1).abs() <= FOLGA {
                    return;
                }
                if !toque.rolando {
                    toque.rolando = true;
                    // Solta fora de tudo: rolar não pode apertar o botão onde começou.
                    self.probe.cima((-1000.0, -1000.0));
                }
                let delta = toque.ultimo_y - y;
                toque.ultimo_y = y;
                self.probe.rodar_no_ponto(toque.inicio, delta);
            }
            Gesto::Cima(x, y) => {
                if self.toque.take().is_some_and(|t| !t.rolando) {
                    self.probe.cima((x, y));
                }
            }
            Gesto::Texto { campo, valor } => {
                self.probe.preencher(&campo, &valor);
            }
            Gesto::Enter => {
                self.probe.enter();
            }
        }
    }
}

pub(crate) fn abrir() -> (Sender<Comando>, Arc<Mural>) {
    let (envio, recebimento) = channel();
    let mural = Arc::new(Mural::default());
    let do_fio = Arc::clone(&mural);
    std::thread::spawn(move || rodar(recebimento, &do_fio));
    (envio, mural)
}

fn rodar(comandos: Receiver<Comando>, mural: &Mural) {
    let mut sessao: Option<Sessao> = None;
    let mut publicado = String::new();
    for comando in comandos {
        // Um desenho que derrube o runtime não derruba o espelho: o próximo refaz a sessão.
        let resultado = catch_unwind(AssertUnwindSafe(|| {
            let responder = match comando {
                Comando::Atualizar(desenho) => {
                    if let Some(nova) = Sessao::nova(*desenho, sessao.as_ref()) {
                        sessao = Some(nova);
                    }
                    None
                }
                Comando::Gesto(gesto, responder) => {
                    if let Some(sessao) = sessao.as_mut() {
                        sessao.gesto(gesto);
                    }
                    Some(responder)
                }
                Comando::Fim => return false,
            };
            if let Some(sessao) = &sessao {
                mural.publicar(quadro(&sessao.probe), &mut publicado);
            }
            if let Some(responder) = responder {
                let _ = responder.send(());
            }
            true
        }));
        match resultado {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => sessao = None,
        }
    }
}
