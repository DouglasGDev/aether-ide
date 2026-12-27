//! A janela desta IDE dentro da de outro programa: `aether-ide --encaixada <janela> <projeto>`.
//!
//! Quem abriu manda ordens pela entrada padrão, uma por linha, em JSON, e lê da saída a janela
//! a posicionar e o que está na tela. Encaixada, a IDE grava sozinha: a pessoa e o agente mexem
//! nos mesmos arquivos, e o que um faz tem de chegar ao outro sem ninguém lembrar do Ctrl+S.
//!
//! A entrada fechar é o fim: quem abriu foi embora.

#[cfg(windows)]
mod janela;

use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use crate::agente::gravar_inteiro;
use crate::*;

/// Quanto a mão fica parada antes de gravar.
const FOLGA: Duration = Duration::from_millis(900);
/// Quem mexeu há menos que isto não tem a tela trocada debaixo da mão.
const OCUPADA: Duration = Duration::from_millis(2_500);
/// O laço da janela pode estar parado; o processo não fica para trás por isso.
const PRAZO_DE_SAIDA: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Ordem {
    /// O projeto e, se for o caso, o arquivo dele que a pessoa clicou.
    Abrir {
        projeto: String,
        arquivo: Option<String>,
    },
    /// Leva os olhos aonde o agente acabou de mexer.
    Mostrar {
        projeto: String,
        tela: Option<String>,
        componente: Option<String>,
        funcao: Option<String>,
    },
    /// O que quem hospeda desenha por cima, a partir do canto desta janela: x, y, largura, altura.
    Recortar {
        furos: Vec<[i32; 4]>,
    },
    Sair,
}

pub(crate) use janela::abrir;

pub(crate) struct Encaixe {
    janela: isize,
    ordens: Receiver<Ordem>,
    apresentada: bool,
    /// A última linha de estado que saiu, para só falar quando muda.
    dito: String,
    mexida: Instant,
    conferida: Instant,
    encerrada: bool,
}

impl Encaixe {
    pub(crate) fn novo(janela: isize, ctx: egui::Context) -> Self {
        let (manda, ordens) = channel();
        std::thread::spawn(move || {
            for linha in std::io::stdin().lock().lines() {
                let Ok(linha) = linha else { break };
                if let Ok(ordem) = serde_json::from_str::<Ordem>(&linha) {
                    let _ = manda.send(ordem);
                    ctx.request_repaint();
                }
            }
            let _ = manda.send(Ordem::Sair);
            ctx.request_repaint();
            std::thread::sleep(PRAZO_DE_SAIDA);
            std::process::exit(0);
        });
        Self::com(janela, ordens)
    }

    fn com(janela: isize, ordens: Receiver<Ordem>) -> Self {
        let antes = Instant::now()
            .checked_sub(OCUPADA)
            .unwrap_or_else(Instant::now);
        Self {
            janela,
            ordens,
            apresentada: false,
            dito: String::new(),
            mexida: antes,
            conferida: antes,
            encerrada: false,
        }
    }
}

/// Quem lê pode já ter ido embora; isso não derruba a janela antes de ela gravar.
fn dizer(linha: &serde_json::Value) {
    let mut saida = std::io::stdout().lock();
    let _ = writeln!(saida, "{linha}").and_then(|()| saida.flush());
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

impl AetherIde {
    pub(crate) fn encaixada(&self) -> bool {
        self.encaixe.is_some()
    }

    /// No começo de cada quadro.
    pub(crate) fn atender_encaixe(&mut self, ctx: &egui::Context) {
        let Some(encaixe) = &mut self.encaixe else {
            return;
        };
        if !std::mem::replace(&mut encaixe.apresentada, true) {
            dizer(&json!({ "janela": encaixe.janela }));
        }
        let (apertou, mexendo) = ctx.input(|i| {
            let digitou = i.events.iter().any(|evento| {
                matches!(
                    evento,
                    egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Paste(_)
                )
            });
            (
                i.pointer.any_pressed(),
                i.pointer.any_down() || i.pointer.any_released() || digitou,
            )
        });
        if mexendo {
            encaixe.mexida = Instant::now();
        }
        if apertou {
            janela::focar(encaixe.janela);
        }
        let ordens: Vec<Ordem> = encaixe.ordens.try_iter().collect();
        for ordem in ordens {
            self.cumprir(ordem);
        }
        self.gravar_sozinha(ctx);
        self.contar_o_que_se_ve();
    }

    fn cumprir(&mut self, ordem: Ordem) {
        match ordem {
            Ordem::Abrir { projeto, arquivo } => {
                if !self.e_o_projeto(&projeto) {
                    self.gravar_ao_sair();
                    if !self.open_any(&projeto) {
                        return;
                    }
                    self.code_window = false;
                    self.handlers_buffer = None;
                    self.handlers_dirty = false;
                }
                if let Some(arquivo) = arquivo {
                    self.abrir_arquivo_do_projeto(Path::new(&arquivo));
                }
            }
            Ordem::Mostrar {
                projeto,
                tela,
                componente,
                funcao,
            } => {
                if !self.e_o_projeto(&projeto) {
                    return;
                }
                self.conferir_disco();
                let ocupada = self
                    .encaixe
                    .as_ref()
                    .is_some_and(|encaixe| encaixe.mexida.elapsed() < OCUPADA);
                if !ocupada {
                    self.mostrar(tela.as_deref(), componente.as_deref(), funcao);
                }
            }
            Ordem::Recortar { furos } => {
                if let Some(encaixe) = &self.encaixe {
                    janela::recortar(encaixe.janela, &furos);
                }
            }
            Ordem::Sair => {
                self.gravar_ao_sair();
                self.fechar_janela();
            }
        }
    }

    fn e_o_projeto(&self, caminho: &str) -> bool {
        !self.project_path.is_empty()
            && mesmo_arquivo(Path::new(&self.project_path), Path::new(caminho))
    }

    fn mostrar(&mut self, tela: Option<&str>, componente: Option<&str>, funcao: Option<String>) {
        if let Some(funcao) = funcao {
            self.ver_codigo();
            self.jump_fn = Some(funcao);
            self.jump_linha = None;
            return;
        }
        let Some(tela) = tela.filter(|tela| self.project.contains(tela)) else {
            return;
        };
        self.code_window = false;
        self.switch_screen(tela);
        if let Some(componente) = componente {
            self.select_by_name(componente);
        }
    }

    fn ver_codigo(&mut self) {
        self.flush_inspector();
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        self.code_window = true;
    }

    /// Uma tela ou o `handlers.rs`, clicados na árvore de quem nos hospeda.
    fn abrir_arquivo_do_projeto(&mut self, arquivo: &Path) {
        if mesmo_arquivo(arquivo, &self.caminho_dos_handlers()) {
            self.ver_codigo();
            return;
        }
        let tela = self
            .project
            .names()
            .into_iter()
            .find(|nome| mesmo_arquivo(arquivo, Path::new(&self.screen_path(nome))))
            .map(str::to_string);
        if let Some(tela) = tela {
            self.code_window = false;
            self.switch_screen(&tela);
        }
    }

    fn gravar_sozinha(&mut self, ctx: &egui::Context) {
        let Some(encaixe) = &mut self.encaixe else {
            return;
        };
        ctx.request_repaint_after(FOLGA);
        if encaixe.mexida.elapsed() < FOLGA || encaixe.conferida.elapsed() < FOLGA {
            return;
        }
        encaixe.conferida = Instant::now();
        if self.sem_lugar() || !self.pendente() {
            return;
        }
        // Mudado dos dois lados: a janela já está perguntando com qual ficar.
        match self.gravar_codigo_como_esta() {
            Ok(true) => {}
            Ok(false) => return,
            Err(erro) => {
                self.message = format!("Não foi possível salvar handlers.rs: {erro}");
                return;
            }
        }
        match self.save_project() {
            Ok(_) => self.message = "Salvo.".into(),
            Err(erro) => self.message = format!("Não foi possível salvar: {erro}"),
        }
    }

    /// Sem acrescentar as funções que faltam: com um nome pela metade, elas nasceriam a cada
    /// pausa de quem digita. `false` quando o arquivo também mudou no disco.
    fn gravar_codigo_como_esta(&mut self) -> Result<bool, String> {
        if !self.handlers_dirty {
            return Ok(true);
        }
        if self.vigiar_handlers() {
            return Ok(false);
        }
        let Some(buffer) = &self.handlers_buffer else {
            return Ok(true);
        };
        let caminho = self.caminho_dos_handlers();
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta).map_err(|erro| erro.to_string())?;
        }
        gravar_inteiro(&caminho, buffer)?;
        self.handlers_dirty = false;
        self.marcar_disco();
        Ok(true)
    }

    /// Ninguém vai responder a uma pergunta agora: o que não puder ser gravado no lugar fica
    /// ao lado, com `nao-salvo` no nome.
    pub(crate) fn gravar_ao_sair(&mut self) {
        if self.sem_lugar() || !self.pendente() {
            return;
        }
        if !matches!(self.gravar_codigo_como_esta(), Ok(true))
            && let Some(buffer) = &self.handlers_buffer
        {
            let ao_lado = self
                .caminho_dos_handlers()
                .with_file_name("handlers.nao-salvo.rs");
            let _ = gravar_inteiro(&ao_lado, buffer);
            self.handlers_dirty = false;
        }
        if self.save_project().is_ok() {
            return;
        }
        let nomes: Vec<String> = self.project.names().iter().map(|n| n.to_string()).collect();
        for nome in nomes.iter().filter(|nome| self.screen_is_dirty(nome)) {
            if let Some(Ok(texto)) = self.owned_ron(nome) {
                let ao_lado = Path::new(&self.screen_path(nome)).with_extension("nao-salvo.aether");
                let _ = gravar_inteiro(&ao_lado, &texto);
            }
        }
    }

    /// A janela fechou por fora, ou pelo Sair: das duas, só a primeira a chegar grava.
    pub(crate) fn encerrar_encaixe(&mut self) {
        let Some(encaixe) = &mut self.encaixe else {
            return;
        };
        if !std::mem::replace(&mut encaixe.encerrada, true) {
            self.gravar_ao_sair();
        }
    }

    fn contar_o_que_se_ve(&mut self) {
        let componente = self
            .selection
            .primary()
            .and_then(|id| self.doc.root.find(id))
            .map(|no| no.name.clone().unwrap_or_else(|| format!("#{}", no.id.0)));
        let arquivo = if self.code_window {
            self.caminho_dos_handlers().display().to_string()
        } else {
            self.file_path.clone()
        };
        let estado = json!({ "estado": {
            "projeto": self.project_path,
            "tela": self.screen_active,
            "componente": componente,
            "arquivo": arquivo,
            "codigo": self.code_window,
        }});
        let texto = estado.to_string();
        if let Some(encaixe) = &mut self.encaixe
            && encaixe.dito != texto
        {
            encaixe.dito = texto;
            dizer(&estado);
        }
    }
}

#[cfg(not(windows))]
mod janela {
    pub(crate) fn abrir(_: isize, _: String) -> Result<(), Box<dyn std::error::Error>> {
        Err("encaixar a janela só funciona no Windows".into())
    }
    pub(super) fn focar(_: isize) {}
    pub(super) fn recortar(_: isize, _: &[[i32; 4]]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projeto(nome: &str) -> (PathBuf, PathBuf) {
        let pasta =
            std::env::temp_dir().join(format!("aether-encaixe-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let mut app = AetherIde::default();
        app.add_screen("Pedido");
        app.salvar_como(&pasta.join("loja.aetherproj").display().to_string())
            .unwrap();
        (pasta.clone(), pasta.join("loja.aetherproj"))
    }

    fn encaixada(caminho: &Path) -> AetherIde {
        let (_, ordens) = channel();
        let mut app = AetherIde {
            encaixe: Some(Encaixe::com(0, ordens)),
            ..AetherIde::default()
        };
        assert!(app.open_any(&caminho.display().to_string()));
        app
    }

    fn botao(app: &mut AetherIde, nome: &str) {
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name(nome));
    }

    #[test]
    fn as_ordens_chegam_em_json() {
        let ler = |texto: &str| serde_json::from_str::<Ordem>(texto).unwrap();
        assert_eq!(
            ler(r#"{"abrir":{"projeto":"a.aetherproj"}}"#),
            Ordem::Abrir {
                projeto: "a.aetherproj".into(),
                arquivo: None
            }
        );
        assert!(matches!(
            ler(r#"{"mostrar":{"projeto":"a","tela":"Inicio","componente":"Ok"}}"#),
            Ordem::Mostrar { funcao: None, .. }
        ));
    }

    #[test]
    fn grava_sozinha_quando_a_mao_para() {
        let (pasta, caminho) = projeto("sozinha");
        let mut app = encaixada(&caminho);
        botao(&mut app, "Novo");
        let ctx = egui::Context::default();
        app.encaixe.as_mut().unwrap().mexida = Instant::now();
        app.gravar_sozinha(&ctx);
        assert!(app.pendente(), "ainda mexendo");
        app.encaixe.as_mut().unwrap().mexida = Instant::now() - FOLGA * 2;
        app.gravar_sozinha(&ctx);
        assert!(!app.pendente(), "{}", app.message);
        let _ = std::fs::remove_dir_all(pasta);
    }

    /// O nome pela metade no `handlers.rs` não faz nascer função a cada pausa.
    #[test]
    fn o_codigo_e_gravado_como_esta() {
        let (pasta, caminho) = projeto("codigo");
        let mut app = encaixada(&caminho);
        app.handlers_buffer = Some("pub fn meio(".into());
        app.handlers_dirty = true;
        app.gravar_sozinha(&egui::Context::default());
        let gravado = std::fs::read_to_string(app.caminho_dos_handlers()).unwrap();
        assert_eq!(gravado, "pub fn meio(");
        let _ = std::fs::remove_dir_all(pasta);
    }

    #[test]
    fn a_tela_segue_o_agente_mas_nao_a_mao_ocupada() {
        let (pasta, caminho) = projeto("segue");
        let mut app = encaixada(&caminho);
        let inicial = app.screen_active.clone();
        let outra = app
            .project
            .names()
            .into_iter()
            .find(|n| *n != inicial)
            .unwrap()
            .to_string();
        let ordem = Ordem::Mostrar {
            projeto: caminho.display().to_string(),
            tela: Some(outra.clone()),
            componente: None,
            funcao: None,
        };
        app.encaixe.as_mut().unwrap().mexida = Instant::now();
        app.cumprir(ordem.clone());
        assert_eq!(app.screen_active, inicial);
        app.encaixe.as_mut().unwrap().mexida = Instant::now() - OCUPADA * 2;
        app.cumprir(ordem);
        assert_eq!(app.screen_active, outra);

        // Clicar no arquivo da tela, na árvore, também leva a ela.
        let arquivo = app.screen_path(&inicial);
        app.cumprir(Ordem::Abrir {
            projeto: caminho.display().to_string(),
            arquivo: Some(arquivo),
        });
        assert_eq!(app.screen_active, inicial);
        let _ = std::fs::remove_dir_all(pasta);
    }

    /// Mudada aqui e no disco, ao fechar: as duas versões sobrevivem.
    #[test]
    fn ao_sair_em_conflito_a_versao_daqui_fica_ao_lado() {
        let (pasta, caminho) = projeto("conflito");
        let mut app = encaixada(&caminho);
        app.conferir_disco();
        let arquivo = PathBuf::from(app.screen_path(&app.screen_active));
        let mut de_fora = load_document(&arquivo).unwrap();
        de_fora
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text).with_name("DeFora"));
        std::fs::write(&arquivo, de_fora.to_ron().unwrap()).unwrap();
        botao(&mut app, "Daqui");
        app.encerrar_encaixe();
        assert!(
            std::fs::read_to_string(&arquivo)
                .unwrap()
                .contains("DeFora")
        );
        let ao_lado = std::fs::read_to_string(arquivo.with_extension("nao-salvo.aether")).unwrap();
        assert!(ao_lado.contains("Daqui"));
        let _ = std::fs::remove_dir_all(pasta);
    }
}
