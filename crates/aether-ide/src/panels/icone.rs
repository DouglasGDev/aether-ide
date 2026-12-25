//! «Ícone do app»: a imagem que vai para o APK, com a prévia de como o celular mostra.
//! Ela mora na pasta do projeto como `icone.png`; sem o arquivo, vale a inicial do nome.

use crate::*;
use aether_apk::{ARQUIVO_DO_ICONE, Icone};
use std::time::SystemTime;

const ANTERIOR: &str = "icone-anterior.png";
const LADO_DA_PREVIA: u32 = 192;

/// O que muda a prévia: o arquivo do autor, o nome e a cor do tema.
type Retrato = (Option<SystemTime>, String, [u8; 3]);

#[derive(Default)]
pub(crate) struct JanelaIcone {
    pub(crate) aberta: bool,
    previa: Option<(Retrato, egui::TextureHandle)>,
    aviso: String,
}

/// Põe `nova` como o ícone do projeto, ou volta ao padrão sem ela. O ícone de antes não se
/// perde: fica como `icone-anterior.png`.
fn trocar_icone(pasta: &Path, nova: Option<&Path>) -> Result<(), String> {
    let destino = pasta.join(ARQUIVO_DO_ICONE);
    // Lida antes de mexer: a escolhida pode ser o próprio ícone, ou o anterior.
    let bytes = match nova {
        Some(nova) => {
            Icone::do_arquivo(nova)?;
            Some(std::fs::read(nova).map_err(|e| format!("Não consegui ler a imagem: {e}"))?)
        }
        None => None,
    };
    if destino.is_file() {
        if bytes.is_some() && std::fs::read(&destino).ok() == bytes {
            return Ok(());
        }
        std::fs::rename(&destino, pasta.join(ANTERIOR))
            .map_err(|e| format!("Não consegui guardar o ícone de antes: {e}"))?;
    }
    match bytes {
        Some(bytes) => std::fs::write(&destino, bytes)
            .map_err(|e| format!("Não consegui gravar o ícone no projeto: {e}")),
        None => Ok(()),
    }
}

impl AetherIde {
    pub(crate) fn abrir_icone(&mut self) {
        self.icone = JanelaIcone {
            aberta: true,
            ..Default::default()
        };
    }

    pub(crate) fn show_icone_window(&mut self, ctx: &egui::Context) {
        if !self.icone.aberta {
            return;
        }
        let mut aberta = true;
        egui::Window::new("Ícone do app")
            .id(egui::Id::new("icone_window"))
            .resizable(false)
            .default_width(380.0)
            .open(&mut aberta)
            .show(ctx, |ui| self.corpo_do_icone(ui));
        if !aberta {
            self.icone.aberta = false;
        }
    }

    /// A pasta do projeto: a que contém o app gerado, onde a montagem procura o ícone.
    fn pasta_do_icone(&self) -> PathBuf {
        self.app_dir()
            .parent()
            .filter(|pasta| !pasta.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    }

    /// O nome e a cor que a montagem vai usar quando não há imagem.
    fn inicial_do_icone(&self) -> (String, [u8; 3]) {
        let (nome, tela) = if self.shared_project() {
            let inicial = self.stored.get(&self.project.start);
            let tela = match inicial {
                Some(estado) if self.project.start != self.screen_active => &estado.doc,
                _ => &self.doc,
            };
            (&self.project.name, tela)
        } else {
            (&self.doc.name, &self.doc)
        };
        (
            aether_codegen::snake_case(nome),
            aether_codegen::cor_do_icone(tela),
        )
    }

    fn corpo_do_icone(&mut self, ui: &mut egui::Ui) {
        if self.sem_lugar() {
            ui.label("O ícone fica na pasta do projeto. Salve o projeto para escolher.");
            if ui.button("Salvar projeto…").clicked() {
                self.request_file(FileAction::Save);
            }
            return;
        }
        let pasta = self.pasta_do_icone();
        let arquivo = pasta.join(ARQUIVO_DO_ICONE);
        let modificado = std::fs::metadata(&arquivo).and_then(|m| m.modified()).ok();
        let proprio = arquivo.is_file();
        let (nome, cor) = self.inicial_do_icone();
        let retrato: Retrato = (modificado, nome, cor);
        if self.icone.previa.as_ref().map(|(feito, _)| feito) != Some(&retrato) {
            let icone = if proprio {
                Icone::do_arquivo(&arquivo)
            } else {
                Ok(Icone::da_inicial(&retrato.1, retrato.2))
            };
            // Imagem estragada: mostra a inicial e diz por quê.
            let icone = icone.unwrap_or_else(|erro| {
                self.icone.aviso = erro;
                Icone::da_inicial(&retrato.1, retrato.2)
            });
            let previa = icone.previa(LADO_DA_PREVIA);
            let tamanho = [LADO_DA_PREVIA as usize; 2];
            let imagem = egui::ColorImage::from_rgba_unmultiplied(tamanho, previa.as_raw());
            let textura =
                ui.ctx()
                    .load_texture("icone_do_app", imagem, egui::TextureOptions::LINEAR);
            self.icone.previa = Some((retrato, textura));
        }

        ui.horizontal(|ui| {
            if let Some((_, textura)) = &self.icone.previa {
                ui.add(
                    egui::Image::from_texture(textura).fit_to_exact_size(egui::Vec2::splat(96.0)),
                );
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_max_width(240.0);
                ui.label(if proprio {
                    "Usando o icone.png da pasta do projeto."
                } else {
                    "Sem imagem: a inicial do nome sobre a cor principal do tema."
                });
                ui.label(
                    RichText::new("O formato das bordas muda de um aparelho para outro.")
                        .color(MUTED),
                );
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Escolher imagem…").clicked()
                && let Some(escolhida) = rfd::FileDialog::new()
                    .add_filter("Imagem PNG", &["png"])
                    .pick_file()
            {
                self.aplicar_icone(&pasta, Some(&escolhida));
            }
            if proprio && ui.button("Voltar ao padrão").clicked() {
                self.aplicar_icone(&pasta, None);
            }
        });
        ui.label(RichText::new("PNG quadrado, de preferência 512 × 512 ou maior.").color(MUTED));
        ui.label(RichText::new("Vale no próximo Gerar APK.").color(MUTED));
        if !self.icone.aviso.is_empty() {
            ui.add_space(6.0);
            ui.label(&self.icone.aviso);
        }
    }

    fn aplicar_icone(&mut self, pasta: &Path, nova: Option<&Path>) {
        self.icone.aviso = match trocar_icone(pasta, nova) {
            Ok(()) if nova.is_some() => "Ícone trocado.".into(),
            Ok(()) => format!("Voltou ao padrão. A imagem ficou como {ANTERIOR}."),
            Err(erro) => erro,
        };
        self.icone.previa = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trocar_o_icone_guarda_o_de_antes_e_recusa_o_que_nao_e_imagem() {
        let pasta = std::env::temp_dir().join(format!("aether-ide-icone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        // Dois PNGs diferentes, feitos com a própria prévia.
        let fazer = |nome: &str, arquivo: &str| {
            let caminho = pasta.join(arquivo);
            Icone::da_inicial(nome, [10, 20, 30])
                .previa(64)
                .save(&caminho)
                .unwrap();
            caminho
        };
        let primeira = fazer("a", "a.png");
        let segunda = fazer("b", "b.png");
        let ler = |nome: &str| std::fs::read(pasta.join(nome)).ok();

        trocar_icone(&pasta, Some(&primeira)).unwrap();
        assert_eq!(ler(ARQUIVO_DO_ICONE), ler("a.png"));
        trocar_icone(&pasta, Some(&segunda)).unwrap();
        assert_eq!(ler(ARQUIVO_DO_ICONE), ler("b.png"));
        assert_eq!(ler(ANTERIOR), ler("a.png"));

        // Escolher o próprio ícone não o apaga, e o anterior continua o mesmo.
        trocar_icone(&pasta, Some(&pasta.join(ARQUIVO_DO_ICONE))).unwrap();
        assert_eq!(ler(ARQUIVO_DO_ICONE), ler("b.png"));
        assert_eq!(ler(ANTERIOR), ler("a.png"));
        // Voltar ao anterior escolhendo o arquivo dele.
        trocar_icone(&pasta, Some(&pasta.join(ANTERIOR))).unwrap();
        assert_eq!(ler(ARQUIVO_DO_ICONE), ler("a.png"));

        std::fs::write(pasta.join("texto.png"), "oi").unwrap();
        assert!(trocar_icone(&pasta, Some(&pasta.join("texto.png"))).is_err());
        assert_eq!(ler(ARQUIVO_DO_ICONE), ler("a.png"));

        trocar_icone(&pasta, None).unwrap();
        assert_eq!(ler(ARQUIVO_DO_ICONE), None);
        assert_eq!(ler(ANTERIOR), ler("a.png"));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
