//! A prévia para quem está fora da IDE: o mesmo espelho do celular, só nesta máquina, lendo
//! os arquivos do projeto. O que a janela salva e o que o agente grava aparecem sozinhos.

use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use aether_espelho::{Desenho, Espelho};

use super::projeto::{Aberto, versao};

const INTERVALO: Duration = Duration::from_millis(300);
/// A primeira porta tentada; o espelho pega a próxima livre.
const PORTA: u16 = 47_860;

pub(super) struct Previa {
    pub(super) endereco: String,
    mostrar: Sender<String>,
}

fn desenho(aberto: Aberto, atual: &str) -> Desenho {
    Desenho {
        inicial: aberto.projeto.start.clone(),
        atual: if aberto.projeto.contains(atual) {
            atual.to_string()
        } else {
            aberto.projeto.start.clone()
        },
        fontes: aether_runtime::fontes_do_projeto(&aberto.projeto),
        telas: aberto.telas,
    }
}

impl Previa {
    pub(super) fn abrir(aberto: Aberto) -> Result<Self, String> {
        let espelho = Espelho::ligar_em(Ipv4Addr::LOCALHOST, PORTA, "")
            .map_err(|erro| format!("não deu para abrir a prévia: {erro}"))?;
        let endereco = espelho.endereco("127.0.0.1");
        let (mostrar, pedidos) = channel();
        std::thread::spawn(move || acompanhar(&espelho, aberto, &pedidos));
        Ok(Self { endereco, mostrar })
    }

    pub(super) fn mostrar(&self, tela: &str) {
        let _ = self.mostrar.send(tela.to_string());
    }
}

/// Até a `Previa` ser solta. Um arquivo que não abre — alguém no meio de uma edição à mão —
/// deixa o último desenho bom na tela.
fn acompanhar(espelho: &Espelho, aberto: Aberto, pedidos: &Receiver<String>) {
    let caminho = aberto.caminho.clone();
    let mut atual = aberto.projeto.start.clone();
    let mut visto = aberto.versoes.clone();
    espelho.atualizar(desenho(aberto, &atual));
    loop {
        let pedido = match pedidos.recv_timeout(INTERVALO) {
            Ok(tela) => Some(tela),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let igual = visto
            .iter()
            .all(|(arquivo, antes)| versao(arquivo) == *antes);
        if igual && pedido.is_none() {
            continue;
        }
        if let Some(tela) = pedido {
            atual = tela;
        }
        if let Ok(novo) = Aberto::ler(&caminho) {
            visto = novo.versoes.clone();
            espelho.atualizar(desenho(novo, &atual));
        }
    }
}
