//! «Bibliotecas do app»: instalar um pacote do crates.io sem abrir o `Cargo.toml`. A lista
//! mora no `.aetherproj` e o gerador a escreve no app a cada F5.

use crate::*;
use aether_core::Biblioteca;
use std::sync::mpsc::{Receiver, TryRecvError};

/// As que mais aparecem em app de negócio: nome, para que serve e os recursos que a tornam
/// usável sem leitura de documentação.
const SUGESTOES: &[(&str, &str, &[&str])] = &[
    ("chrono", "datas e horas", &[]),
    ("rand", "números aleatórios", &[]),
    ("serde_json", "ler e escrever JSON", &[]),
    ("regex", "procurar padrões em texto", &[]),
    ("ureq", "buscar um endereço da internet (HTTP)", &[]),
    ("uuid", "identificadores únicos", &["v4"]),
];

#[derive(Default)]
pub(crate) struct JanelaBibliotecas {
    pub(crate) aberta: bool,
    nome: String,
    versao: String,
    recursos: String,
    aviso: String,
    /// Consulta ao crates.io em andamento: a janela não congela esperando a rede.
    busca: Option<Receiver<Result<Biblioteca, String>>>,
}

/// A linha `nome = "1.2.3"` que o `cargo search` imprime para o pacote pedido. Os outros
/// resultados são parecidos, não são o pedido.
fn achar_versao(saida: &str, pedida: &Biblioteca) -> Option<Biblioteca> {
    saida.lines().find_map(|linha| {
        let (nome, resto) = linha.split_once('=')?;
        let nome = nome.trim();
        if !pedida.mesma(nome) {
            return None;
        }
        let versao = resto.trim().strip_prefix('"')?.split('"').next()?;
        let mut achada = pedida.clone();
        achada.nome = nome.to_string();
        achada.versao = versao.to_string();
        Some(achada)
    })
}

fn consultar_crates(pedida: &Biblioteca) -> Result<Biblioteca, String> {
    let mut comando = std::process::Command::new("cargo");
    comando.args(["search", &pedida.nome, "--limit", "10"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        comando.creation_flags(CREATE_NO_WINDOW);
    }
    let saida = comando
        .output()
        .map_err(|erro| format!("Não consegui chamar o cargo: {erro}"))?;
    if !saida.status.success() {
        return Err("Sem resposta do crates.io — confira a internet ou escreva a versão.".into());
    }
    achar_versao(&String::from_utf8_lossy(&saida.stdout), pedida).ok_or_else(|| {
        format!(
            "Não existe «{}» no crates.io — confira o nome.",
            pedida.nome
        )
    })
}

impl AetherIde {
    /// Entra no projeto aberto e já vai para o manifesto. Só a lista é regravada: o resto
    /// que estiver sem salvar continua esperando o Ctrl+S do autor.
    pub(crate) fn adicionar_biblioteca(&mut self, lib: Biblioteca) -> Result<(), String> {
        lib.validar().map_err(|erro| erro.to_string())?;
        if self
            .project
            .bibliotecas
            .iter()
            .any(|outra| outra.mesma(&lib.nome))
        {
            return Err(format!("{} já está no app.", lib.nome));
        }
        self.project.bibliotecas.push(lib);
        self.gravar_bibliotecas()
    }

    pub(crate) fn remover_biblioteca(&mut self, casa: usize) -> Result<(), String> {
        if casa < self.project.bibliotecas.len() {
            self.project.bibliotecas.remove(casa);
        }
        self.gravar_bibliotecas()
    }

    fn gravar_bibliotecas(&mut self) -> Result<(), String> {
        if self.project_path.is_empty() {
            return Ok(());
        }
        let caminho = &self.project_path;
        let texto = std::fs::read_to_string(caminho).map_err(|e| format!("{caminho}: {e}"))?;
        let mut disco = AppProject::from_ron(&texto).map_err(|e| e.to_string())?;
        disco.bibliotecas = self.project.bibliotecas.clone();
        let novo = disco.to_ron().map_err(|e| e.to_string())?;
        std::fs::write(caminho, novo).map_err(|e| format!("{caminho}: {e}"))
    }

    fn receber_busca(&mut self) {
        let Some(receptor) = &self.bibliotecas.busca else {
            return;
        };
        let resposta = match receptor.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(resposta) => resposta,
            Err(TryRecvError::Disconnected) => Err("A consulta ao crates.io parou.".into()),
        };
        self.bibliotecas.busca = None;
        self.concluir_adicao(resposta);
    }

    fn concluir_adicao(&mut self, resposta: Result<Biblioteca, String>) {
        let resultado = resposta.and_then(|lib| {
            let frase = format!(
                "{} {} entrou no app — no código: use {};",
                lib.nome,
                lib.versao,
                lib.no_codigo()
            );
            self.adicionar_biblioteca(lib).map(|()| frase)
        });
        match resultado {
            Ok(frase) => {
                self.bibliotecas.nome.clear();
                self.bibliotecas.versao.clear();
                self.bibliotecas.recursos.clear();
                self.bibliotecas.aviso = frase.clone();
                self.message = frase;
            }
            Err(erro) => self.bibliotecas.aviso = erro,
        }
    }

    fn pedir_biblioteca(&mut self, mut lib: Biblioteca) {
        if self
            .project
            .bibliotecas
            .iter()
            .any(|outra| outra.mesma(&lib.nome))
        {
            self.bibliotecas.aviso = format!("{} já está no app.", lib.nome);
            return;
        }
        if !lib.versao.is_empty() {
            self.concluir_adicao(Ok(lib));
            return;
        }
        // Versão provisória só para validar o nome antes de ele ir para a linha de comando.
        lib.versao = "*".into();
        if let Err(erro) = lib.validar() {
            self.bibliotecas.aviso = erro.to_string();
            return;
        }
        let (envio, receptor) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        self.bibliotecas.busca = Some(receptor);
        self.bibliotecas.aviso = format!("Procurando {} no crates.io…", lib.nome);
        std::thread::spawn(move || {
            let _ = envio.send(consultar_crates(&lib));
            ctx.request_repaint();
        });
    }

    pub(crate) fn show_bibliotecas_window(&mut self, ctx: &egui::Context) {
        self.receber_busca();
        if !self.bibliotecas.aberta {
            return;
        }
        let mut aberta = true;
        egui::Window::new("Bibliotecas do app")
            .id(egui::Id::new("libs_window"))
            .default_size([520.0, 480.0])
            .open(&mut aberta)
            .show(ctx, |ui| self.corpo_das_bibliotecas(ui));
        if !aberta {
            self.bibliotecas.aberta = false;
        }
    }

    fn corpo_das_bibliotecas(&mut self, ui: &mut egui::Ui) {
        ui.label("Pacotes do crates.io que o seu código pode usar. Entram no app no próximo F5.");
        if self.project_path.is_empty() {
            ui.add_space(8.0);
            panel::empty_state(ui, "Salve como projeto (.aetherproj) para guardar a lista.");
            if ui.button("Salvar projeto…").clicked() {
                self.request_file(FileAction::Save);
            }
            return;
        }
        let mut remover = None;
        panel::group(ui, "No app", None, |ui| {
            if self.project.bibliotecas.is_empty() {
                panel::empty_state(ui, "nenhuma ainda.");
            }
            for (casa, lib) in self.project.bibliotecas.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&lib.nome).strong());
                    ui.label(RichText::new(&lib.versao).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Remover").clicked() {
                            remover = Some(casa);
                        }
                        let linha = format!("use {};", lib.no_codigo());
                        if ui
                            .button("Copiar use")
                            .on_hover_text(format!("Copia «{linha}» para colar no handlers.rs"))
                            .clicked()
                        {
                            ui.ctx().copy_text(linha);
                        }
                    });
                });
            }
        });
        if let Some(casa) = remover
            && let Err(erro) = self.remover_biblioteca(casa)
        {
            self.bibliotecas.aviso = erro;
        }
        let ocupado = self.bibliotecas.busca.is_some();
        let mut pedida = None;
        panel::group(ui, "Adicionar", None, |ui| {
            let mut enter = false;
            let campos = [
                ("nome", &mut self.bibliotecas.nome, "ex.: chrono"),
                (
                    "versão",
                    &mut self.bibliotecas.versao,
                    "vazio = a mais nova",
                ),
                (
                    "recursos",
                    &mut self.bibliotecas.recursos,
                    "opcional, separados por vírgula",
                ),
            ];
            for (rotulo, valor, dica) in campos {
                let campo = panel::row(ui, rotulo, 280.0, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(valor)
                            .desired_width(280.0)
                            .hint_text(dica),
                    )
                });
                enter |= campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            }
            let pronto = !ocupado && !self.bibliotecas.nome.trim().is_empty();
            ui.horizontal(|ui| {
                let clicou = ui
                    .add_enabled(pronto, egui::Button::new("Adicionar"))
                    .clicked();
                if ocupado {
                    ui.spinner();
                }
                if clicou || (enter && pronto) {
                    let mut lib = Biblioteca::new(&self.bibliotecas.nome, &self.bibliotecas.versao);
                    lib.recursos = self
                        .bibliotecas
                        .recursos
                        .split(',')
                        .map(str::trim)
                        .filter(|r| !r.is_empty())
                        .map(str::to_string)
                        .collect();
                    pedida = Some(lib);
                }
            });
        });
        panel::group(ui, "Sugestões", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (nome, para_que, recursos) in SUGESTOES {
                    let ja = self.project.bibliotecas.iter().any(|l| l.mesma(nome));
                    if ui
                        .add_enabled(!ja && !ocupado, egui::Button::new(*nome))
                        .on_hover_text(*para_que)
                        .clicked()
                    {
                        let mut lib = Biblioteca::new(nome, "");
                        lib.recursos = recursos.iter().map(|r| r.to_string()).collect();
                        pedida = Some(lib);
                    }
                }
            });
        });
        if let Some(lib) = pedida {
            self.pedir_biblioteca(lib);
        }
        if !self.bibliotecas.aviso.is_empty() {
            ui.add_space(4.0);
            ui.label(&self.bibliotecas.aviso);
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Adicione só o que você conhece: uma biblioteca pode rodar código ao compilar.",
            )
            .size(11.0)
            .color(MUTED),
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_versao_vem_da_linha_do_pacote_pedido_e_nao_da_parecida() {
        let saida = "rand_core = \"0.9.3\"    # Core traits\n\
                     rand = \"0.9.2\"    # Random number generators\n\
                     ... and 1200 crates more (use --limit N to see more)\n";
        let achada = achar_versao(saida, &Biblioteca::new("rand", "*")).unwrap();
        assert_eq!(
            (achada.nome.as_str(), achada.versao.as_str()),
            ("rand", "0.9.2")
        );
        let outra = achar_versao(saida, &Biblioteca::new("Rand-Core", "*")).unwrap();
        assert_eq!(outra.nome, "rand_core");
        assert!(achar_versao(saida, &Biblioteca::new("randomico", "*")).is_none());
    }

    #[test]
    fn a_biblioteca_vai_para_o_manifesto_e_para_o_cargo_toml_do_app() {
        let pasta = std::env::temp_dir().join(format!("aether-libs-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let manifesto = pasta.join("loja.aetherproj");
        let mut app = AetherIde {
            project: AppProject::new("loja"),
            ..Default::default()
        };
        std::fs::write(&manifesto, app.project.to_ron().unwrap()).unwrap();
        app.project_path = manifesto.to_string_lossy().to_string();
        // Tela criada e ainda não salva: não pode entrar no manifesto de carona.
        app.project.add_screen("Cadastro");

        let mut lib = Biblioteca::new("uuid", "1.0");
        lib.recursos = vec!["v4".into()];
        app.adicionar_biblioteca(lib).unwrap();
        assert!(
            app.adicionar_biblioteca(Biblioteca::new("uuid", "1"))
                .is_err()
        );

        let disco = AppProject::from_ron(&std::fs::read_to_string(&manifesto).unwrap()).unwrap();
        assert_eq!(disco.bibliotecas, app.project.bibliotecas);
        assert_eq!(disco.screens.len(), 1);

        let doc = DesignDocument::new(&disco.start);
        let arquivos = aether_codegen::generate_project(
            &disco,
            &[(disco.start.as_str(), &doc)],
            &aether_codegen::CodegenConfig {
                project_name: "loja".into(),
                runtime_path: "../aether-runtime".into(),
            },
        )
        .unwrap();
        let cargo = &arquivos
            .iter()
            .find(|f| f.path == "Cargo.toml")
            .unwrap()
            .content;
        assert!(
            cargo.contains("uuid = { version = \"1.0\", features = [\"v4\"] }"),
            "{cargo}"
        );

        app.remover_biblioteca(0).unwrap();
        let disco = AppProject::from_ron(&std::fs::read_to_string(&manifesto).unwrap()).unwrap();
        assert!(disco.bibliotecas.is_empty());
        let _ = std::fs::remove_dir_all(pasta);
    }
}
