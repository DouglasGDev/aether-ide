//! Espelho no celular: o app roda sem janela no computador, e o navegador do celular só
//! desenha o quadro e devolve os toques. Nada é compilado, então o que muda no editor chega
//! na hora. Em troca, o código Rust (`handlers.rs`) não roda no espelho — só o desenho e as
//! ações declaradas nele.
//!
//! O servidor escuta na rede local e só responde a quem tem a chave que vai no QR code.

mod qr;
mod quadro;
mod rede;
mod servidor;
mod sessao;

pub use qr::qr;
pub use rede::enderecos_locais;
pub use sessao::Desenho;

use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// O espelho ligado. Soltar o valor desliga o servidor.
pub struct Espelho {
    porta: u16,
    chave: String,
    comandos: Sender<sessao::Comando>,
    servidor: servidor::Servidor,
}

impl Espelho {
    /// Liga na `porta` pedida, ou na próxima livre. A `chave` de uma sessão anterior
    /// mantém válido o endereço que o celular já abriu; vazia, nasce uma nova.
    pub fn ligar(porta: u16, chave: &str) -> io::Result<Self> {
        Self::ligar_em(Ipv4Addr::UNSPECIFIED, porta, chave)
    }

    /// Como `ligar`, escutando numa interface só. Os testes usam a local, para o firewall
    /// não perguntar a cada compilação.
    pub fn ligar_em(interface: Ipv4Addr, porta: u16, chave: &str) -> io::Result<Self> {
        let chave = if chave.len() >= 16 {
            chave.to_string()
        } else {
            chave_nova()?
        };
        let (comandos, mural) = sessao::abrir();
        let servidor = servidor::abrir(
            interface,
            porta,
            chave.clone(),
            comandos.clone(),
            Arc::clone(&mural),
        )?;
        Ok(Self {
            porta: servidor.porta(),
            chave,
            comandos,
            servidor,
        })
    }

    /// Entrega o desenho de agora. O celular mantém a tela e o que foi digitado.
    pub fn atualizar(&self, desenho: Desenho) {
        let _ = self
            .comandos
            .send(sessao::Comando::Atualizar(Box::new(desenho)));
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    pub fn chave(&self) -> &str {
        &self.chave
    }

    /// Os endereços para abrir no celular, o da rede de casa primeiro.
    pub fn enderecos(&self) -> Vec<String> {
        enderecos_locais()
            .into_iter()
            .map(|ip| self.endereco(&ip.to_string()))
            .collect()
    }

    pub fn endereco(&self, host: &str) -> String {
        format!("http://{host}:{}/?k={}", self.porta, self.chave)
    }

    /// Quantos aparelhos pediram o quadro há pouco.
    pub fn conectados(&self) -> usize {
        self.servidor.conectados()
    }
}

impl Drop for Espelho {
    fn drop(&mut self) {
        self.servidor.parar();
        let _ = self.comandos.send(sessao::Comando::Fim);
    }
}

/// 64 bits do sistema em hexadecimal: curto o bastante para o QR, longo para adivinhar.
fn chave_nova() -> io::Result<String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|erro| io::Error::other(erro.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
