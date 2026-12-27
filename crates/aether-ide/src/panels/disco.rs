//! O projeto também muda fora desta janela: um agente, outro editor, o git. O que não tem
//! alteração aqui é relido sozinho; o que tem vira pergunta, e nada é gravado por cima sem ela.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::agente::{Versao, arquivo_livre, versao};
use crate::*;

const INTERVALO: Duration = Duration::from_millis(700);

#[derive(Default)]
pub(crate) struct Disco {
    conferido: Option<Instant>,
    /// A última versão de cada arquivo já comparada: só relê o que mudou.
    vistos: HashMap<PathBuf, Versao>,
    /// O manifesto como estava no disco da última vez, no formato da IDE.
    manifesto: Option<(String, String)>,
    /// Telas mudadas aqui e no disco.
    conflitos: BTreeSet<String>,
    manifesto_em_conflito: bool,
    /// Telas cujo arquivo existe e não abre. O que está na prancheta delas não é o desenho.
    ilegiveis: BTreeSet<String>,
}

impl AetherIde {
    /// A cada quadro, com folga entre uma conferida e outra.
    pub(crate) fn vigiar_disco(&mut self, ctx: &egui::Context) {
        if self.sem_lugar() {
            return;
        }
        ctx.request_repaint_after(INTERVALO);
        let cedo = self
            .disco
            .conferido
            .is_some_and(|quando| quando.elapsed() < INTERVALO);
        if !cedo {
            self.conferir_disco();
        }
    }

    pub(crate) fn conferir_disco(&mut self) {
        self.disco.conferido = Some(Instant::now());
        self.conferir_manifesto();
        for nome in self.telas_na_memoria() {
            self.conferir_tela(&nome);
        }
    }

    fn telas_na_memoria(&self) -> Vec<String> {
        self.project
            .names()
            .into_iter()
            .filter(|nome| *nome == self.screen_active || self.stored.contains_key(*nome))
            .map(str::to_string)
            .collect()
    }

    /// `true` quando o arquivo mudou desde a última conferida.
    fn mudou(&self, caminho: &Path) -> Option<Versao> {
        let agora = versao(caminho);
        (agora.is_some() && self.disco.vistos.get(caminho) != Some(&agora)).then_some(agora)
    }

    fn conferir_manifesto(&mut self) {
        if self.project_path.is_empty() {
            return;
        }
        let caminho = PathBuf::from(&self.project_path);
        let Some(agora) = self.mudou(&caminho) else {
            return;
        };
        let lido = std::fs::read_to_string(&caminho)
            .ok()
            .and_then(|texto| AppProject::from_ron(&texto).ok());
        // Pela metade ou quebrado: a próxima conferida tenta de novo.
        let Some(novo) = lido else {
            return;
        };
        self.disco.vistos.insert(caminho, agora);
        let (Ok(do_disco), Ok(daqui)) = (novo.to_ron(), self.project.to_ron()) else {
            return;
        };
        let antes = self
            .disco
            .manifesto
            .replace((self.project_path.clone(), do_disco.clone()))
            .filter(|(caminho, _)| *caminho == self.project_path)
            .map_or_else(|| daqui.clone(), |(_, texto)| texto);
        self.disco.manifesto_em_conflito = false;
        if do_disco == daqui || do_disco == antes {
            return;
        }
        let perde_a_ativa = !novo.contains(&self.screen_active) && self.is_dirty();
        if daqui != antes || perde_a_ativa {
            self.disco.manifesto_em_conflito = true;
            return;
        }
        self.adotar_manifesto(novo);
    }

    fn adotar_manifesto(&mut self, novo: AppProject) {
        if novo.sources != self.project.sources {
            self.fechar_edicoes_de_fonte();
        }
        self.project = novo;
        self.semear_estampas();
        self.fontes_dirty = true;
        self.data_snapshot = self.bind_rows();
        let telas: Vec<String> = self.project.names().iter().map(|n| n.to_string()).collect();
        self.stored.retain(|nome, _| telas.contains(nome));
        if !telas.contains(&self.screen_active) {
            let inicial = self.project.start.clone();
            self.adopt_screen(&inicial);
            self.reset_screen_editors();
        }
        self.message = panel::plural(telas.len(), "tela", "telas")
            + " no projeto, que mudou fora desta janela.";
    }

    /// O desenho do disco e o texto dele no formato da IDE, para comparar com o que está aqui.
    fn ler_tela(&self, nome: &str) -> Option<(DesignDocument, String)> {
        let mut doc = load_document(Path::new(&self.screen_path(nome))).ok()?;
        doc.name = nome.to_string();
        let texto = doc.to_ron().ok()?;
        Some((doc, texto))
    }

    fn conferir_tela(&mut self, nome: &str) {
        let caminho = PathBuf::from(self.screen_path(nome));
        let Some(agora) = self.mudou(&caminho) else {
            return;
        };
        let Some((doc, texto)) = self.ler_tela(nome) else {
            return;
        };
        self.disco.vistos.insert(caminho, agora);
        let salvo = if nome == self.screen_active {
            // O que ainda está no campo do inspetor também é alteração.
            self.flush_inspector();
            self.flush_style_gesture();
            Some(&self.saved_document)
        } else {
            self.stored.get(nome).map(|estado| &estado.saved)
        };
        let ilegivel = self.disco.ilegiveis.contains(nome);
        if !ilegivel && salvo == Some(&texto) {
            self.disco.conflitos.remove(nome);
            return;
        }
        if self.screen_is_dirty(nome) {
            self.disco.conflitos.insert(nome.to_string());
            return;
        }
        self.trocar_pela_do_disco(nome, doc, texto);
        self.message = format!("A tela {nome} mudou fora desta janela e foi relida.");
    }

    fn trocar_pela_do_disco(&mut self, nome: &str, doc: DesignDocument, texto: String) {
        self.disco.conflitos.remove(nome);
        self.disco.ilegiveis.remove(nome);
        if nome == self.screen_active {
            self.canvas.cancel_gesture();
            self.doc = doc;
            self.saved_document = texto;
            self.history = CommandHistory::new();
            self.inspector = ObjectInspector::default();
            self.fontes_dirty = true;
            if self
                .selection
                .primary()
                .is_some_and(|id| self.doc.root.find(id).is_none())
            {
                self.selection.deselect();
            }
        } else if let Some(estado) = self.stored.get_mut(nome) {
            estado.doc = doc;
            estado.saved = texto;
            estado.history = CommandHistory::new();
        }
    }

    /// O arquivo existe e não abriu: a prancheta fica vazia, e esse vazio nunca é gravado.
    pub(crate) fn marcar_ilegivel(&mut self, nome: &str, erro: &str) {
        self.disco.ilegiveis.insert(nome.to_string());
        self.message = format!("A tela {nome} não abriu e não será gravada: {erro}");
    }

    pub(crate) fn tela_ilegivel(&self, nome: &str) -> bool {
        self.disco.ilegiveis.contains(nome)
    }

    /// Outro projeto: nada do que se sabia dos arquivos antigos vale.
    pub(crate) fn esquecer_disco(&mut self) {
        self.disco = Disco::default();
    }

    /// "Salvar como" num lugar que já tem arquivos: a pessoa confirmou que grava por cima, e
    /// o que está lá não é uma mudança deste projeto.
    pub(crate) fn adotar_alvo(&mut self) {
        self.disco.manifesto = None;
        self.disco.manifesto_em_conflito = false;
        self.disco.conflitos.clear();
        let telas = self
            .project
            .names()
            .into_iter()
            .map(|n| self.screen_path(n));
        self.disco.vistos = telas
            .chain([self.project_path.clone()])
            .map(|caminho| {
                let caminho = PathBuf::from(caminho);
                let agora = versao(&caminho);
                (caminho, agora)
            })
            .collect();
    }

    /// Uma tela que nasce aqui não toma o arquivo que outra deixou na pasta.
    pub(crate) fn desviar_do_disco(&mut self, nome: &str) {
        if self.sem_lugar() {
            return;
        }
        let livre = arquivo_livre(&self.project_folder(), &self.screen_file(nome));
        if let (Ok(arquivo), Some(casa)) = (livre, self.project.index_of(nome)) {
            self.project.screens[casa].file = arquivo;
        }
    }

    /// Antes de gravar: `Err` se gravar perderia o trabalho de alguém.
    pub(crate) fn pode_gravar(&mut self) -> Result<(), String> {
        if self.sem_lugar() {
            return Ok(());
        }
        self.conferir_disco();
        if self.em_conflito() {
            return Err("o projeto mudou aqui e no disco; escolha com qual ficar".into());
        }
        for nome in self.telas_na_memoria() {
            if self.tela_ilegivel(&nome) && self.screen_is_dirty(&nome) {
                return Err(format!(
                    "o arquivo da tela {nome} não abre; conserte-o ou remova a tela do projeto"
                ));
            }
        }
        Ok(())
    }

    fn em_conflito(&self) -> bool {
        self.disco.manifesto_em_conflito || !self.disco.conflitos.is_empty()
    }

    /// Fica com o que está nesta janela: o próximo salvar grava por cima do disco.
    fn ficar_com_o_daqui(&mut self) {
        self.disco.manifesto_em_conflito = false;
        for nome in std::mem::take(&mut self.disco.conflitos) {
            // O salvo passa a ser o do disco: a tela segue com alterações a gravar.
            let Some((_, texto)) = self.ler_tela(&nome) else {
                continue;
            };
            if nome == self.screen_active {
                self.saved_document = texto;
            } else if let Some(estado) = self.stored.get_mut(&nome) {
                estado.saved = texto;
            }
        }
        self.message = "Mantido o que está aqui — Ctrl+S grava no projeto.".into();
    }

    fn ficar_com_o_do_disco(&mut self) {
        for nome in std::mem::take(&mut self.disco.conflitos) {
            if let Some((doc, texto)) = self.ler_tela(&nome) {
                self.trocar_pela_do_disco(&nome, doc, texto);
            }
        }
        if std::mem::take(&mut self.disco.manifesto_em_conflito) {
            let lido = std::fs::read_to_string(&self.project_path)
                .ok()
                .and_then(|texto| AppProject::from_ron(&texto).ok());
            if let Some(novo) = lido {
                self.adotar_manifesto(novo);
            }
        }
        self.message = "Projeto relido do disco.".into();
    }

    pub(crate) fn show_conflito_window(&mut self, ctx: &egui::Context) {
        if !self.em_conflito() {
            return;
        }
        let mut quem: Vec<String> = self
            .disco
            .conflitos
            .iter()
            .map(|nome| format!("tela {nome}"))
            .collect();
        if self.disco.manifesto_em_conflito {
            quem.push("lista de telas e dados".into());
        }
        egui::Window::new("O projeto mudou fora desta janela")
            .id(egui::Id::new("conflito_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(
                    RichText::new(format!(
                        "Também há alterações não salvas aqui em: {}. Só uma das versões fica.",
                        quem.join(", ")
                    ))
                    .size(12.5)
                    .color(TEXT),
                );
                panel::footer(ui, |ui| {
                    if ui.button("Ficar com a daqui").clicked() {
                        self.ficar_com_o_daqui();
                    }
                    if ui.button("Usar a do disco").clicked() {
                        self.ficar_com_o_do_disco();
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um projeto de duas telas no disco, aberto na IDE.
    fn aberto(nome: &str) -> (PathBuf, AetherIde) {
        let dir = std::env::temp_dir().join(format!("aether-disco-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut projeto = AppProject::new("Loja");
        projeto.add_screen("Pedido");
        for tela in &projeto.screens {
            let doc = DesignDocument::new(&tela.name);
            std::fs::write(dir.join(&tela.file), doc.to_ron().unwrap()).unwrap();
        }
        std::fs::write(dir.join("loja.aetherproj"), projeto.to_ron().unwrap()).unwrap();
        let mut app = AetherIde::default();
        assert!(app.open_any(&dir.join("loja.aetherproj").to_string_lossy()));
        app.conferir_disco();
        (dir, app)
    }

    /// Outro programa põe um texto na tela, como o agente faz.
    fn de_fora(caminho: &Path, texto: &str) {
        let mut doc = load_document(caminho).unwrap();
        doc.root.children.push(
            ComponentNode::new(ComponentType::Text)
                .with_name(texto)
                .with_property("text", aether_core::PropertyValue::String(texto.into())),
        );
        crate::agente::gravar_inteiro(caminho, &doc.to_ron().unwrap()).unwrap();
    }

    fn nomes(doc: &DesignDocument) -> Vec<&str> {
        doc.root
            .children
            .iter()
            .filter_map(|no| no.name.as_deref())
            .collect()
    }

    fn desenhar_aqui(app: &mut AetherIde, nome: &str) {
        app.doc
            .root
            .children
            .push(ComponentNode::new(ComponentType::Button).with_name(nome));
    }

    #[test]
    fn a_tela_sem_alteracao_e_relida_a_da_frente_e_a_guardada() {
        let (dir, mut app) = aberto("rele");
        app.switch_screen("Pedido");
        de_fora(&dir.join("tela_principal.aether"), "Guardada");
        de_fora(&dir.join("pedido.aether"), "DaFrente");
        app.conferir_disco();
        assert_eq!(nomes(&app.doc), ["DaFrente"]);
        assert!(!app.is_dirty() && !app.em_conflito());
        app.switch_screen("TelaPrincipal");
        assert_eq!(nomes(&app.doc), ["Guardada"]);
        // O que a própria IDE grava não é mudança de fora.
        desenhar_aqui(&mut app, "Meu");
        app.save_project().unwrap();
        desenhar_aqui(&mut app, "Outro");
        app.conferir_disco();
        assert!(!app.em_conflito());
        assert_eq!(nomes(&app.doc), ["Guardada", "Meu", "Outro"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mudanca_dos_dois_lados_nao_grava_antes_da_escolha() {
        let (dir, mut app) = aberto("conflito");
        let arquivo = dir.join("tela_principal.aether");
        desenhar_aqui(&mut app, "Daqui");
        de_fora(&arquivo, "DeFora");
        // Ctrl+S direto, sem a conferida do quadro ter passado.
        assert!(app.save_project().is_err());
        assert_eq!(nomes(&load_document(&arquivo).unwrap()), ["DeFora"]);
        assert_eq!(nomes(&app.doc), ["Daqui"], "o trabalho daqui sumiu");

        app.ficar_com_o_daqui();
        assert!(app.is_dirty());
        app.save_project().unwrap();
        assert_eq!(nomes(&load_document(&arquivo).unwrap()), ["Daqui"]);

        desenhar_aqui(&mut app, "Perdido");
        de_fora(&arquivo, "Novo");
        app.conferir_disco();
        assert!(app.em_conflito());
        app.ficar_com_o_do_disco();
        assert_eq!(nomes(&app.doc), ["Daqui", "Novo"]);
        assert!(!app.is_dirty() && !app.em_conflito());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tela_criada_de_fora_aparece_e_a_removida_sai() {
        let (dir, mut app) = aberto("manifesto");
        let manifesto = dir.join("loja.aetherproj");
        let gravar = |projeto: &AppProject| {
            crate::agente::gravar_inteiro(&manifesto, &projeto.to_ron().unwrap()).unwrap();
        };
        let mut projeto = app.project.clone();
        let nova = projeto.add_screen("Ajuda");
        let doc = DesignDocument::new(&nova.name);
        std::fs::write(dir.join(&nova.file), doc.to_ron().unwrap()).unwrap();
        gravar(&projeto);
        app.conferir_disco();
        assert_eq!(app.project.names(), ["TelaPrincipal", "Pedido", "Ajuda"]);

        app.switch_screen("Ajuda");
        projeto.remove_screen("Ajuda").unwrap();
        gravar(&projeto);
        app.conferir_disco();
        assert_eq!(app.screen_active, "TelaPrincipal");

        // Uma tela nova aqui, ainda não salva, e outra de fora: pergunta.
        app.add_screen("Minha");
        projeto.add_screen("Deles");
        gravar(&projeto);
        app.conferir_disco();
        assert!(app.em_conflito());
        assert!(app.project.contains("Minha"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn salvar_como_por_cima_leva_o_que_esta_aqui() {
        let (dir, mut app) = aberto("como");
        let (outra, _) = aberto("como-alvo");
        de_fora(&outra.join("tela_principal.aether"), "Antiga");
        desenhar_aqui(&mut app, "Minha");
        app.salvar_como(&outra.join("loja.aetherproj").to_string_lossy())
            .unwrap();
        let gravada = load_document(&outra.join("tela_principal.aether")).unwrap();
        assert_eq!(nomes(&gravada), ["Minha"]);
        assert_eq!(nomes(&app.doc), ["Minha"]);
        for dir in [dir, outra] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_tela_nova_nao_herda_o_arquivo_da_removida() {
        let (dir, mut app) = aberto("herda");
        de_fora(&dir.join("pedido.aether"), "Velha");
        app.remove_screen("Pedido");
        app.add_screen("Pedido");
        app.conferir_disco();
        assert!(nomes(&app.doc).is_empty());
        app.save_project().unwrap();
        assert!(dir.join("pedido_2.aether").is_file());
        let velha = load_document(&dir.join("pedido.aether")).unwrap();
        assert_eq!(nomes(&velha), ["Velha"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// O furo que apagava trabalho: a tela que não abria virava uma vazia, e o Ctrl+S
    /// seguinte gravava o vazio por cima do arquivo.
    #[test]
    fn a_tela_que_nao_abre_nunca_e_gravada_vazia() {
        let (dir, mut app) = aberto("ilegivel");
        let arquivo = dir.join("pedido.aether");
        let bom = std::fs::read_to_string(&arquivo).unwrap();
        std::fs::write(&arquivo, "(quebrada").unwrap();
        app.switch_screen("Pedido");
        assert!(app.message.contains("Pedido") || app.tela_ilegivel("Pedido"));
        app.save_project().unwrap();
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "(quebrada");
        desenhar_aqui(&mut app, "Meu");
        assert!(app.save_project().is_err());
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "(quebrada");
        // Consertado o arquivo, a tela volta.
        app.doc = DesignDocument::new("Pedido");
        app.saved_document = app.doc.to_ron().unwrap();
        std::fs::write(&arquivo, &bom).unwrap();
        de_fora(&arquivo, "Voltou");
        app.conferir_disco();
        assert_eq!(nomes(&app.doc), ["Voltou"]);
        assert!(!app.tela_ilegivel("Pedido"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
