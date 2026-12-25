//! Ver no celular: o QR code do espelho e o envio de cada mudança do editor.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use aether_espelho::{Desenho, Espelho};

use crate::*;

/// De quanto em quanto tempo a IDE confere se o projeto mudou.
const INTERVALO: Duration = Duration::from_millis(200);

#[derive(Default)]
pub(crate) struct Celular {
    pub(crate) aberta: bool,
    espelho: Option<Espelho>,
    erro: Option<String>,
    /// O que já foi mandado: só o que muda viaja.
    enviado: String,
    conferido: Option<Instant>,
    enderecos: Vec<String>,
    escolhido: usize,
}

impl AetherIde {
    pub(crate) fn abrir_celular(&mut self) {
        self.celular.aberta = true;
        self.ligar_celular();
        // A rede pode ter mudado desde a última vez.
        if let Some(espelho) = &self.celular.espelho {
            self.celular.enderecos = espelho.enderecos();
            self.celular.escolhido = 0;
        }
    }

    /// Liga o servidor, se ainda não estiver ligado, e lembra disso para a próxima vez.
    pub(crate) fn ligar_celular(&mut self) {
        if self.celular.espelho.is_some() {
            return;
        }
        // Nos testes, só a própria máquina: o firewall não precisa ser perguntado.
        let interface = if cfg!(test) {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let porta = self.options.espelho_porta;
        match Espelho::ligar_em(interface, porta, &self.options.espelho_chave) {
            Ok(espelho) => {
                self.options.espelho = true;
                self.options.espelho_porta = espelho.porta();
                self.options.espelho_chave = espelho.chave().to_string();
                self.lembrar_opcoes();
                self.celular.enderecos = espelho.enderecos();
                self.celular.enviado.clear();
                self.celular.conferido = None;
                self.celular.erro = None;
                self.celular.espelho = Some(espelho);
            }
            Err(erro) => {
                self.celular.erro = Some(format!("Não deu para abrir o espelho: {erro}"));
            }
        }
    }

    pub(crate) fn desligar_celular(&mut self) {
        self.celular.espelho = None;
        self.options.espelho = false;
        self.lembrar_opcoes();
    }

    /// Os testes não podem mexer nas opções de quem está usando a máquina.
    fn lembrar_opcoes(&self) {
        if !cfg!(test) {
            let _ = save_options(&self.options);
        }
    }

    /// A cada quadro da IDE: se o que está no editor mudou, o celular recebe.
    pub(crate) fn sincronizar_celular(&mut self, ctx: &egui::Context) {
        if self.celular.espelho.is_none() {
            return;
        }
        ctx.request_repaint_after(INTERVALO);
        if self
            .celular
            .conferido
            .is_some_and(|quando| quando.elapsed() < INTERVALO)
        {
            return;
        }
        self.celular.conferido = Some(Instant::now());
        let assinatura = format!(
            "{}\n{}\n{}",
            self.screen_active,
            self.doc.to_ron().unwrap_or_default(),
            self.project.to_ron().unwrap_or_default()
        );
        if assinatura == self.celular.enviado {
            return;
        }
        self.celular.enviado = assinatura;
        let desenho = Desenho {
            inicial: self.project.start.clone(),
            atual: self.screen_active.clone(),
            telas: self.project_docs(),
            fontes: aether_runtime::fontes_do_projeto(&self.project),
        };
        if let Some(espelho) = &self.celular.espelho {
            espelho.atualizar(desenho);
        }
    }

    pub(crate) fn show_celular_window(&mut self, ctx: &egui::Context) {
        if !self.celular.aberta {
            return;
        }
        let mut aberta = true;
        egui::Window::new("Ver no celular")
            .id(egui::Id::new("celular_window"))
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut aberta)
            .show(ctx, |ui| self.corpo_do_celular(ui));
        if !aberta {
            // Fechar a janela não desliga: o celular continua acompanhando.
            self.celular.aberta = false;
        }
    }

    fn corpo_do_celular(&mut self, ui: &mut egui::Ui) {
        ui.set_width(320.0);
        if let Some(erro) = &self.celular.erro {
            ui.label(erro);
        }
        let Some(espelho) = &self.celular.espelho else {
            ui.label("O espelho está desligado.");
            if ui.button("Ligar").clicked() {
                self.abrir_celular();
            }
            return;
        };
        let conectados = espelho.conectados();
        let endereco = self.celular.enderecos.get(self.celular.escolhido).cloned();
        let Some(endereco) = endereco else {
            ui.label("Este computador não está em nenhuma rede. Ligue o Wi-Fi e abra de novo.");
            return;
        };
        ui.vertical_centered(|ui| {
            if let Some(modulos) = aether_espelho::qr(endereco.as_bytes()) {
                panel::qr(ui, &modulos, 260.0);
            }
        });
        ui.add_space(6.0);
        ui.label("1. Celular no Wi-Fi da mesma rede deste computador (ele pode estar no cabo).");
        ui.label("2. Se o Windows perguntar se o Aether pode usar a rede, clique em Permitir.");
        ui.label("3. Aponte a câmera do celular para o QR code.");
        ui.add_space(4.0);
        ui.label(if conectados == 0 {
            RichText::new("Esperando o celular…").color(MUTED)
        } else {
            RichText::new(format!(
                "{} conectado",
                panel::plural(conectados, "celular", "celulares")
            ))
            .color(ACCENT)
            .strong()
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copiar endereço").clicked() {
                ui.ctx().copy_text(endereco.clone());
            }
            if self.celular.enderecos.len() > 1 && ui.button("Outro endereço").clicked() {
                self.celular.escolhido =
                    (self.celular.escolhido + 1) % self.celular.enderecos.len();
            }
            if ui.button("Desligar").clicked() {
                self.desligar_celular();
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "O que você muda aqui aparece no celular na hora. O código Rust só roda no \
                 app, com F5. Quem estiver na mesma rede e tiver este endereço vê as telas.",
            )
            .small()
            .color(MUTED),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;

    /// O quadro que um aparelho receberia agora, passada a versão `v`.
    fn quadro(porta: u16, chave: &str, v: &mut u64) -> String {
        let mut conexao = TcpStream::connect(("127.0.0.1", porta)).unwrap();
        write!(conexao, "GET /quadro?k={chave}&v={v} HTTP/1.1\r\n\r\n").unwrap();
        let mut resposta = String::new();
        conexao.read_to_string(&mut resposta).unwrap();
        let corpo = resposta.split_once("\r\n\r\n").unwrap().1.to_string();
        *v = corpo
            .split("\"v\":")
            .nth(1)
            .and_then(|resto| resto.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        corpo
    }

    /// A promessa do espelho, pela rede: o que muda no editor chega no celular.
    #[test]
    fn o_que_muda_no_editor_chega_no_celular() {
        let mut app = AetherIde::default();
        app.options.espelho_porta = 47_940;
        app.options.espelho_chave.clear();
        app.ligar_celular();
        let espelho = app.celular.espelho.as_ref().expect("ligado");
        let (porta, chave) = (espelho.porta(), espelho.chave().to_string());
        let ctx = egui::Context::default();
        let enviar = |app: &mut AetherIde| {
            app.celular.conferido = None;
            app.sincronizar_celular(&ctx);
        };

        let mut texto = ComponentNode::new(ComponentType::Text).with_name("Aviso");
        texto.layout.width = Dimension::Px(200.0);
        texto.layout.height = Dimension::Px(24.0);
        texto.properties.set(
            "text",
            aether_core::PropertyValue::String("primeiro".into()),
        );
        let id = texto.id;
        app.doc.root.children.push(texto);
        enviar(&mut app);
        let mut v = 0;
        assert!(quadro(porta, &chave, &mut v).contains("primeiro"));

        app.doc
            .root
            .find_mut(id)
            .unwrap()
            .properties
            .set("text", aether_core::PropertyValue::String("segundo".into()));
        enviar(&mut app);
        assert!(quadro(porta, &chave, &mut v).contains("segundo"));

        // Um tema pronto também viaja.
        let antes = quadro(porta, &chave, &mut 0);
        app.aplicar_tema(&aether_core::temas_prontos()[7]);
        enviar(&mut app);
        assert_ne!(quadro(porta, &chave, &mut v), antes);

        // Outra tela aberta no editor: o celular vai junto.
        let nova = app.add_screen("Detalhe");
        enviar(&mut app);
        assert!(quadro(porta, &chave, &mut v).contains(&format!("\"tela\":\"{nova}\"")));

        app.desligar_celular();
        assert!(!app.options.espelho);
    }
}
