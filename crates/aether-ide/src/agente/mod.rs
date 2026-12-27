//! A porta dos agentes: `aether-ide --mcp [projeto.aetherproj]` fala MCP pela entrada e pela
//! saída padrão. É por aqui que outro programa — o Aether, o opencode — lê e muda o app.
//!
//! O arquivo no disco é a verdade: cada chamada relê o projeto e grava o que mudou, e a
//! janela aberta da IDE percebe. Nada aqui depende de a janela existir.

mod catalogo;
mod codigo;
mod ferramentas;
mod peca;
mod previa;
mod projeto;

use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use serde_json::{Value, json};

pub(crate) use projeto::{Versao, arquivo_livre, gravar_inteiro, versao};

/// As versões do protocolo que respondemos; a primeira é a que oferecemos a quem pede outra.
const VERSOES: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
/// Uma mensagem maior que isto não é um pedido de desenho.
const MAIOR_PEDIDO: usize = 4 * 1024 * 1024;

const INSTRUCOES: &str = "Aether IDE: desenha apps de celular em Rust. O app é um projeto \
(.aetherproj) com várias telas (.aether) de 360x640. Comece por app_ver; app_catalogo diz que \
componentes, classes e eventos existem. Monte as telas com app_adicionar e app_alterar, ligue \
os botões com eventos (ir_para troca de tela, funcao chama código), rode app_conferir e, sem \
bloqueios, app_gerar. Escreva a lógica das funções com app_codigo; ela mora em src/handlers.rs do app \
gerado, que nunca é reescrito. Não edite os arquivos .aether à mão.";

/// O que a resposta de uma ferramenta leva: o texto para o modelo ler e, quando há, os
/// mesmos dados para um programa usar.
pub(crate) struct Resposta {
    pub(crate) texto: String,
    pub(crate) dados: Option<Value>,
}

impl From<String> for Resposta {
    fn from(texto: String) -> Self {
        Self { texto, dados: None }
    }
}

/// Atende até a entrada fechar — quem abriu o processo foi embora.
pub(crate) fn servir(padrao: Option<PathBuf>) -> i32 {
    let entrada = std::io::stdin().lock();
    let saida = std::io::stdout().lock();
    match atender(entrada, saida, padrao) {
        Ok(()) => 0,
        Err(erro) => {
            eprintln!("aether-ide --mcp: {erro}");
            1
        }
    }
}

fn atender(
    mut entrada: impl BufRead,
    mut saida: impl Write,
    padrao: Option<PathBuf>,
) -> std::io::Result<()> {
    let mut mesa = ferramentas::Mesa::nova(padrao);
    let mut linha = Vec::new();
    loop {
        linha.clear();
        let lidos = std::io::Read::take(&mut entrada, MAIOR_PEDIDO as u64 + 1)
            .read_until(b'\n', &mut linha)?;
        if lidos == 0 {
            return Ok(());
        }
        if linha.len() > MAIOR_PEDIDO {
            return Err(std::io::Error::other("pedido grande demais"));
        }
        if linha.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let resposta = match serde_json::from_slice::<Value>(&linha) {
            Ok(pedido) => responder(&mut mesa, &pedido),
            Err(erro) => Some(falha(
                Value::Null,
                -32700,
                &format!("JSON inválido: {erro}"),
            )),
        };
        if let Some(resposta) = resposta {
            writeln!(saida, "{resposta}")?;
            saida.flush()?;
        }
    }
}

/// `None` para notificação: quem não mandou `id` não espera resposta.
fn responder(mesa: &mut ferramentas::Mesa, pedido: &Value) -> Option<Value> {
    let id = pedido.get("id").filter(|id| !id.is_null())?.clone();
    let vazio = json!({});
    let parametros = pedido.get("params").unwrap_or(&vazio);
    let resultado = match pedido.get("method").and_then(Value::as_str) {
        Some("initialize") => {
            let pedida = parametros["protocolVersion"].as_str().unwrap_or_default();
            let versao = VERSOES
                .iter()
                .find(|versao| **versao == pedida)
                .unwrap_or(&VERSOES[0]);
            json!({
                "protocolVersion": versao,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "aether-ide", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCOES,
            })
        }
        Some("ping") => json!({}),
        Some("tools/list") => json!({ "tools": ferramentas::lista() }),
        Some("tools/call") => {
            let nome = parametros["name"].as_str().unwrap_or_default();
            if !ferramentas::existe(nome) {
                return Some(falha(
                    id,
                    -32602,
                    &format!("ferramenta desconhecida: {nome}"),
                ));
            }
            let argumentos = parametros.get("arguments").unwrap_or(&vazio);
            chamar(mesa, nome, argumentos)
        }
        outro => {
            let metodo = outro.unwrap_or("(sem método)");
            return Some(falha(id, -32601, &format!("método desconhecido: {metodo}")));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": resultado }))
}

/// O erro da ferramenta vai no resultado, não no protocolo: é o modelo que precisa lê-lo.
fn chamar(mesa: &mut ferramentas::Mesa, nome: &str, argumentos: &Value) -> Value {
    let resultado = catch_unwind(AssertUnwindSafe(|| mesa.executar(nome, argumentos)))
        .unwrap_or_else(|_| Err("a IDE falhou ao atender este pedido; nada foi gravado".into()));
    match resultado {
        Ok(resposta) => {
            let mut corpo = json!({ "content": [{ "type": "text", "text": resposta.texto }] });
            if let Some(dados) = resposta.dados {
                corpo["structuredContent"] = dados;
            }
            corpo
        }
        Err(erro) => json!({ "content": [{ "type": "text", "text": erro }], "isError": true }),
    }
}

fn falha(id: Value, codigo: i32, mensagem: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensagem } })
}

/// Conta a outros programas onde esta IDE está, para que se acoplem sem configuração.
/// Só grava quando mudou, e falhar não atrapalha ninguém.
pub(crate) fn anunciar(pasta: &std::path::Path) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let anuncio = json!({
        "programa": exe,
        "versao": env!("CARGO_PKG_VERSION"),
        "mcp": ["--mcp"],
    });
    let Ok(texto) = serde_json::to_string_pretty(&anuncio) else {
        return;
    };
    let caminho = pasta.join("instalada.json");
    if std::fs::read_to_string(&caminho).is_ok_and(|antes| antes == texto) {
        return;
    }
    let _ = std::fs::create_dir_all(pasta);
    let _ = gravar_inteiro(&caminho, &texto);
}

#[cfg(test)]
mod testes;
