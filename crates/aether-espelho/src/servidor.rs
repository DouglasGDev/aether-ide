//! HTTP no tamanho do espelho: a página, o quadro (espera longa) e os toques.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::sessao::{Comando, Gesto, Mural};

const PAGINA: &str = include_str!("pagina.html");
/// Quanto o pedido do quadro espera por uma mudança.
const ESPERA: Duration = Duration::from_secs(20);
const CABECALHO_MAXIMO: usize = 8 * 1024;
const CORPO_MAXIMO: usize = 64 * 1024;
const CONVERSAS_MAXIMAS: usize = 32;

struct Estado {
    chave: String,
    comandos: Mutex<Sender<Comando>>,
    mural: Arc<Mural>,
    parar: AtomicBool,
    abertas: AtomicUsize,
    vistos: Mutex<HashMap<IpAddr, Instant>>,
}

pub(crate) struct Servidor {
    porta: u16,
    estado: Arc<Estado>,
}

impl Servidor {
    pub(crate) fn porta(&self) -> u16 {
        self.porta
    }

    pub(crate) fn conectados(&self) -> usize {
        let vistos = self.estado.vistos.lock().unwrap_or_else(|e| e.into_inner());
        vistos
            .values()
            .filter(|quando| quando.elapsed() < ESPERA + Duration::from_secs(5))
            .count()
    }

    pub(crate) fn parar(&self) {
        self.estado.parar.store(true, Ordering::SeqCst);
        // Acorda o `accept`, que só então vê o pedido de parada.
        let _ = TcpStream::connect(("127.0.0.1", self.porta));
    }
}

pub(crate) fn abrir(
    interface: Ipv4Addr,
    porta: u16,
    chave: String,
    comandos: Sender<Comando>,
    mural: Arc<Mural>,
) -> io::Result<Servidor> {
    let escuta = (0..10)
        .filter_map(|passo| porta.checked_add(passo))
        .find_map(|p| TcpListener::bind((interface, p)).ok())
        .map_or_else(|| TcpListener::bind((interface, 0)), Ok)?;
    let porta = escuta.local_addr()?.port();
    let estado = Arc::new(Estado {
        chave,
        comandos: Mutex::new(comandos),
        mural,
        parar: AtomicBool::new(false),
        abertas: AtomicUsize::new(0),
        vistos: Mutex::default(),
    });
    let do_fio = Arc::clone(&estado);
    std::thread::spawn(move || {
        for conexao in escuta.incoming() {
            if do_fio.parar.load(Ordering::SeqCst) {
                break;
            }
            let Ok(conexao) = conexao else {
                continue;
            };
            if do_fio.abertas.load(Ordering::SeqCst) >= CONVERSAS_MAXIMAS {
                continue;
            }
            do_fio.abertas.fetch_add(1, Ordering::SeqCst);
            let estado = Arc::clone(&do_fio);
            std::thread::spawn(move || {
                let _ = conversar(conexao, &estado);
                estado.abertas.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(Servidor { porta, estado })
}

struct Pedido {
    metodo: String,
    caminho: String,
    consulta: HashMap<String, String>,
    corpo: Vec<u8>,
}

fn invalido() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

fn ler_pedido(conexao: &mut TcpStream) -> io::Result<Pedido> {
    let mut dados = Vec::new();
    let mut pedaco = [0u8; 2048];
    let fim = loop {
        if let Some(fim) = dados.windows(4).position(|j| j == b"\r\n\r\n") {
            break fim;
        }
        if dados.len() > CABECALHO_MAXIMO {
            return Err(invalido());
        }
        let lidos = conexao.read(&mut pedaco)?;
        if lidos == 0 {
            return Err(invalido());
        }
        dados.extend_from_slice(&pedaco[..lidos]);
    };
    let cabecalho = String::from_utf8_lossy(&dados[..fim]).into_owned();
    let mut linhas = cabecalho.split("\r\n");
    let mut primeira = linhas.next().unwrap_or_default().split(' ');
    let metodo = primeira.next().unwrap_or_default().to_string();
    let alvo = primeira.next().ok_or_else(invalido)?;
    let (caminho, consulta) = alvo.split_once('?').unwrap_or((alvo, ""));
    let tamanho = linhas
        .filter_map(|l| l.split_once(':'))
        .find(|(nome, _)| nome.eq_ignore_ascii_case("content-length"))
        .map_or(Ok(0), |(_, v)| v.trim().parse::<usize>())
        .map_err(|_| invalido())?;
    if tamanho > CORPO_MAXIMO {
        return Err(invalido());
    }
    let mut corpo = dados.split_off(fim + 4);
    while corpo.len() < tamanho {
        let lidos = conexao.read(&mut pedaco)?;
        if lidos == 0 {
            return Err(invalido());
        }
        corpo.extend_from_slice(&pedaco[..lidos]);
    }
    Ok(Pedido {
        metodo,
        caminho: caminho.to_string(),
        consulta: consulta
            .split('&')
            .filter_map(|par| par.split_once('='))
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        corpo,
    })
}

fn responder(conexao: &mut TcpStream, situacao: &str, tipo: &str, corpo: &[u8]) -> io::Result<()> {
    write!(
        conexao,
        "HTTP/1.1 {situacao}\r\nContent-Type: {tipo}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        corpo.len()
    )?;
    conexao.write_all(corpo)
}

fn gesto_de(corpo: &[u8]) -> Option<Gesto> {
    let v: serde_json::Value = serde_json::from_slice(corpo).ok()?;
    let numero = |nome: &str| v[nome].as_f64().map(|n| n as f32);
    let ponto = || Some((numero("x")?, numero("y")?));
    Some(match v["tipo"].as_str()? {
        "baixo" => ponto().map(|(x, y)| Gesto::Baixo(x, y))?,
        "mover" => ponto().map(|(x, y)| Gesto::Mover(x, y))?,
        "cima" => ponto().map(|(x, y)| Gesto::Cima(x, y))?,
        "texto" => Gesto::Texto {
            campo: v["campo"].as_str()?.to_string(),
            valor: v["valor"].as_str()?.to_string(),
        },
        "enter" => Gesto::Enter,
        _ => return None,
    })
}

fn conversar(mut conexao: TcpStream, estado: &Estado) -> io::Result<()> {
    conexao.set_read_timeout(Some(Duration::from_secs(5)))?;
    conexao.set_write_timeout(Some(Duration::from_secs(5)))?;
    let pedido = ler_pedido(&mut conexao)?;
    if pedido.consulta.get("k") != Some(&estado.chave) {
        return responder(
            &mut conexao,
            "403 Forbidden",
            "text/plain",
            "Leia o QR code da IDE de novo.".as_bytes(),
        );
    }
    let par = conexao.peer_addr()?.ip();
    match (pedido.metodo.as_str(), pedido.caminho.as_str()) {
        ("GET", "/") => responder(&mut conexao, "200 OK", "text/html", PAGINA.as_bytes()),
        ("GET", "/quadro") => {
            estado
                .vistos
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(par, Instant::now());
            let versao = pedido
                .consulta
                .get("v")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let quadro = estado.mural.ler(versao, ESPERA);
            responder(
                &mut conexao,
                "200 OK",
                "application/json",
                quadro.as_bytes(),
            )
        }
        ("POST", "/evento") => {
            let Some(gesto) = gesto_de(&pedido.corpo) else {
                return responder(&mut conexao, "400 Bad Request", "text/plain", b"?");
            };
            let (envio, feito) = channel();
            let _ = estado
                .comandos
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send(Comando::Gesto(gesto, envio));
            let _ = feito.recv_timeout(Duration::from_secs(3));
            // Versão que ninguém tem: devolve o quadro de agora sem esperar.
            let quadro = estado.mural.ler(u64::MAX, Duration::ZERO);
            responder(
                &mut conexao,
                "200 OK",
                "application/json",
                quadro.as_bytes(),
            )
        }
        _ => responder(&mut conexao, "404 Not Found", "text/plain", b"?"),
    }
}
