//! Conectores externos — CSV, SQLite e REST alimentando a mesma `DataSource`.
//!
//! O desenho guarda esquema e linhas no manifesto; este crate abre a origem
//! declarada em `DataSource::origem` (a gramática é `aether_core::Conector`) e devolve
//! o mesmo par `campos`/`linhas` que o `from_csv` do core produzia. É o que o
//! botão "Buscar linhas" do IDE chama e o que o app gerado chama ao abrir.
//!
//! Três regras mandam aqui:
//!
//! * **Nada muda o mundo externo.** O SQLite abre somente leitura e o REST é
//!   `GET`. Se o autor escreveu um `UPDATE` na origem, o `Conector` já recusou
//!   antes de chegar aqui.
//! * **Tamanho tem teto.** Uma busca devolve no máximo `LIMITE_LINHAS` linhas e o
//!   corpo REST no máximo `LIMITE_BYTES` — arrastar um milhão de registros para o
//!   desenho congela o IDE e o app.
//! * **Erro fala português.** Com o caminho procurado e o código HTTP. Conector
//!   mudo é pior que conector quebrado.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aether_core::{Cabecalho, Conector, DataSource, Marca};

/// Linhas máximas de uma busca. Passou disso, o autor precisa de um `WHERE`.
pub const LIMITE_LINHAS: usize = 5_000;

/// Bytes máximos de uma resposta REST lida.
pub const LIMITE_BYTES: u64 = 8 * 1024 * 1024;

/// Requisições de página que uma origem paginada faz numa busca. A API que ignora o
/// marcador pararia aqui em vez de martelar o servidor.
pub const LIMITE_PAGINAS: usize = 50;

/// Abre a origem declarada. `base` é a pasta do projeto — o IDE passa a pasta do
/// `.aetherproj` e o app gerado passa `base_do_app`.
pub fn fonte(nome: &str, origem: &str, base: &Path) -> Result<DataSource, String> {
    // `%VAR%` só é expandido agora, na abertura: o manifesto guarda o marcador.
    let plano = conector(origem)?.expandido().map_err(|e| e.to_string())?;
    let mut dados = match &plano {
        Conector::Csv { caminho } => csv(nome, caminho, base)?,
        Conector::Sqlite {
            arquivo, consulta, ..
        } => sqlite(nome, arquivo, consulta, base)?,
        Conector::Http { .. } => http(nome, &plano)?,
    };
    dados.origem = Some(origem.to_string());
    Ok(dados)
}

/// A origem como plano de leitura, com a mensagem de erro já em português.
pub fn conector(origem: &str) -> Result<Conector, String> {
    Conector::analisar(origem)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            format!(
                "\"{origem}\" não é um conector que o Aether abra — use csv:dados/pedidos.csv, \
                 sqlite:loja.db#pedidos ou https://servidor/pedidos"
            )
        })
}

/// Onde o app gerado procura arquivo relativo: a pasta de trabalho. Caminhos que
/// não batem ali ainda têm chance pela pasta do executável, em `candidatos`.
pub fn base_do_app() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn csv(nome: &str, caminho: &str, base: &Path) -> Result<DataSource, String> {
    let arquivo = encontrar(caminho, base)?;
    let conteudo = std::fs::read_to_string(&arquivo)
        .map_err(|e| format!("não consegui ler \"{}\": {e}", arquivo.display()))?;
    DataSource::from_csv(nome, &conteudo).map_err(|e| e.to_string())
}

fn sqlite(nome: &str, arquivo: &str, consulta: &str, base: &Path) -> Result<DataSource, String> {
    use rusqlite::{Connection, OpenFlags, types::Value};

    let caminho = encontrar(arquivo, base)?;
    // Somente leitura: o designer não tem negócio escrever no banco de alguém.
    let conexao = Connection::open_with_flags(
        &caminho,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|e| format!("não abri \"{}\": {e}", caminho.display()))?;
    // O cabeçalho do arquivo só é lido no primeiro acesso: provar sqlite_master aqui
    // separa "isto não é um banco" de "a consulta do autor está errada".
    conexao
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|e| {
            format!(
                "\"{}\" não é um banco SQLite que eu saiba abrir: {e}",
                caminho.display()
            )
        })?;
    let sql = if consulta.contains(char::is_whitespace) {
        consulta.to_string()
    } else {
        // O core já garantiu que é identificador ASCII, não há o que escapar.
        format!("SELECT * FROM \"{consulta}\"")
    };
    let mut stmt = conexao
        .prepare(&sql)
        .map_err(|e| format!("o SQLite recusou a consulta: {e}"))?;
    let colunas: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let varredura = stmt
        .query_map([], |linha| {
            (0..colunas.len())
                .map(|i| linha.get::<_, Value>(i).map(celula_sqlite))
                .collect::<rusqlite::Result<Vec<Option<String>>>>()
        })
        .map_err(|e| format!("o SQLite não devolveu as linhas: {e}"))?;
    let mut linhas = Vec::new();
    for linha in varredura {
        let linha = linha.map_err(|e| format!("o SQLite não devolveu a linha: {e}"))?;
        exigir_tamanho(linhas.len(), "a consulta")?;
        linhas.push(linha);
    }
    DataSource::montar(nome, &colunas, &linhas).map_err(|e| e.to_string())
}

fn celula_sqlite(valor: rusqlite::types::Value) -> Option<String> {
    use rusqlite::types::Value;
    match valor {
        Value::Null => None,
        Value::Integer(inteiro) => Some(inteiro.to_string()),
        Value::Real(decimal) => Some(decimal.to_string()),
        Value::Text(texto) => Some(texto),
        // Blob não tem tela: o autor vê o tamanho e traz o campo como texto.
        Value::Blob(bytes) => Some(format!("<{} bytes>", bytes.len())),
    }
}

/// O REST da origem: uma chamada sem marcador, ou a volta das páginas até a API
/// devolver vazia / estourar um teto. Cabeçalhos vão como declarados.
fn http(nome: &str, plano: &Conector) -> Result<DataSource, String> {
    let Conector::Http {
        url,
        itens,
        cabecalhos,
    } = plano
    else {
        return Err("o plano não é REST".to_string());
    };
    let agente = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(20))
        .redirects(3)
        .build();
    let Some(marca) = plano.pagina() else {
        let (colunas, linhas) = pagina(&agente, url, itens.as_deref(), cabecalhos, false)?;
        return DataSource::montar(nome, &colunas, &linhas).map_err(|e| e.to_string());
    };
    let mut colunas: Vec<String> = Vec::new();
    let mut linhas: Vec<Vec<Option<String>>> = Vec::new();
    let mut ultima: Option<(usize, String)> = None;
    for ida in 1..=LIMITE_PAGINAS {
        let valor = match marca {
            Marca::Pagina => ida,
            Marca::Deslocamento => linhas.len(),
        };
        // O marcador é trocado no plano, então ele também anda dentro do cabeçalho
        // quando é ali que a API pede a página.
        let Conector::Http {
            url,
            itens,
            cabecalhos,
        } = plano.com_pagina(valor)
        else {
            unreachable!();
        };
        let (novas_colunas, novas_linhas) =
            pagina(&agente, &url, itens.as_deref(), &cabecalhos, true)?;
        if novas_linhas.is_empty() {
            break;
        }
        let retrato = format!("{:?}", novas_linhas.first());
        if ultima.is_some_and(|(antes, retrato_antes)| {
            antes == novas_linhas.len() && retrato_antes == retrato
        }) {
            return Err(format!(
                "a página {valor} de {url} repetiu a anterior — o servidor ignorou o marcador de página"
            ));
        }
        ultima = Some((novas_linhas.len(), retrato));
        juntar(&mut colunas, &mut linhas, &novas_colunas, novas_linhas);
        if linhas.len() >= LIMITE_LINHAS {
            break;
        }
    }
    if colunas.is_empty() {
        return Err(format!(
            "{url} não devolveu nenhuma linha na primeira página — confira o caminho e o marcador"
        ));
    }
    DataSource::montar(nome, &colunas, &linhas).map_err(|e| e.to_string())
}

/// Junta a página que chegou no esquema já acumulado: API que traz coluna nova não
/// perde linha, e linha de página antiga não perde o valor dela.
fn juntar(
    colunas: &mut Vec<String>,
    linhas: &mut Vec<Vec<Option<String>>>,
    novas: &[String],
    novas_linhas: Vec<Vec<Option<String>>>,
) {
    for nome in novas {
        if !colunas.iter().any(|c| c == nome) {
            colunas.push(nome.clone());
            for linha in linhas.iter_mut() {
                linha.push(None);
            }
        }
    }
    for linha in novas_linhas {
        let mut alinhada = vec![None; colunas.len()];
        for (nome, valor) in novas.iter().zip(linha) {
            if let Some(posicao) = colunas.iter().position(|c| c == nome) {
                alinhada[posicao] = valor;
            }
        }
        linhas.push(alinhada);
    }
}

/// Uma requisição REST: cabeçalhos declarados, corpo limitado, JSON lido.
/// Com marcador de página na origem, `http` chama isto várias vezes.
fn pagina(
    agente: &ureq::Agent,
    url: &str,
    itens: Option<&str>,
    cabecalhos: &[Cabecalho],
    permite_vazia: bool,
) -> Result<Esquema, String> {
    let mut pedido = agente.get(url);
    if !cabecalhos
        .iter()
        .any(|c| c.nome.eq_ignore_ascii_case("accept"))
    {
        pedido = pedido.set("Accept", "application/json");
    }
    for cabecalho in cabecalhos {
        pedido = pedido.set(&cabecalho.nome, &cabecalho.valor);
    }
    let resposta = match pedido.call() {
        Ok(resposta) => resposta,
        Err(ureq::Error::Status(codigo, _)) => {
            return Err(format!(
                "o servidor respondeu {codigo} para {url} — confira o caminho, o cabeçalho e o token"
            ));
        }
        Err(erro) => return Err(format!("não falei com {url}: {}", detalhe(&erro))),
    };
    let mut bruto = Vec::new();
    resposta
        .into_reader()
        .take(LIMITE_BYTES.saturating_add(1))
        .read_to_end(&mut bruto)
        .map_err(|e| format!("a resposta de {url} chegou incompleta: {e}"))?;
    if bruto.len() as u64 > LIMITE_BYTES {
        return Err(format!(
            "a resposta de {url} passou de {} MB — use um endpoint paginado",
            LIMITE_BYTES / (1024 * 1024)
        ));
    }
    let texto = String::from_utf8_lossy(&bruto);
    let valor: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| format!("a resposta de {url} não é JSON válido: {e}"))?;
    let alvo = seguir(&valor, itens)?;
    if permite_vazia && esta_vazia(alvo) {
        return Ok((Vec::new(), Vec::new()));
    }
    projetar(alvo, itens)
}

/// Página além do fim: array vazio, ou `rows`/`linhas` vazias.
fn esta_vazia(alvo: &serde_json::Value) -> bool {
    match alvo {
        serde_json::Value::Array(itens) => itens.is_empty(),
        serde_json::Value::Object(mapa) => mapa
            .get("rows")
            .or_else(|| mapa.get("linhas"))
            .is_some_and(|linhas| linhas.as_array().is_some_and(|a| a.is_empty())),
        _ => false,
    }
}

fn detalhe(erro: &ureq::Error) -> String {
    match erro {
        ureq::Error::Transport(transporte) => transporte.to_string(),
        outra => outra.to_string(),
    }
}

fn exigir_tamanho(ja: usize, o_que: &str) -> Result<(), String> {
    if ja >= LIMITE_LINHAS {
        return Err(format!(
            "{o_que} passou de {LIMITE_LINHAS} linhas — afine com WHERE/LIMIT ou use um endpoint paginado"
        ));
    }
    Ok(())
}

/// Desce o caminho pontado (`data.itens`) até onde a busca acontece.
fn seguir<'a>(
    valor: &'a serde_json::Value,
    itens: Option<&str>,
) -> Result<&'a serde_json::Value, String> {
    let Some(itens) = itens else { return Ok(valor) };
    let mut atual = valor;
    for parte in itens.split('.') {
        let serde_json::Value::Object(mapa) = atual else {
            return Err(format!(
                "o JSON não tem \"{parte}\" dentro de um {} em \"{itens}\"",
                descricao(atual)
            ));
        };
        atual = mapa.get(parte).ok_or_else(|| {
            format!(
                "o JSON não tem \"{parte}\" em \"{itens}\" — os campos são {}",
                nomes_da(mapa)
            )
        })?;
    }
    Ok(atual)
}

fn nomes_da(mapa: &serde_json::Map<String, serde_json::Value>) -> String {
    if mapa.is_empty() {
        return "nada".to_string();
    }
    mapa.keys().take(6).cloned().collect::<Vec<_>>().join(", ")
}

/// Aceita o array de objetos que quase toda API devolve e o `{columns, rows}` das
/// APIs de banco.
/// Nomes de coluna + células em texto, no formato que `DataSource::montar` aceita.
type Esquema = (Vec<String>, Vec<Vec<Option<String>>>);

fn projetar(valor: &serde_json::Value, itens: Option<&str>) -> Result<Esquema, String> {
    let origem = itens.unwrap_or("a resposta");
    match valor {
        serde_json::Value::Array(itens) => {
            // Duas passadas: o objeto da frente pode não ter o campo do de trás, e
            // linha com menos célula que a coluna seria descartada na montagem.
            let mut colunas: Vec<String> = Vec::new();
            for item in itens {
                let serde_json::Value::Object(mapa) = item else {
                    return Err(format!(
                        "{origem}: o array precisa trazer objetos com nomes de campo, não {}",
                        descricao(item)
                    ));
                };
                for chave in mapa.keys() {
                    if !colunas.iter().any(|c| c == chave) {
                        colunas.push(chave.clone());
                    }
                }
            }
            if colunas.is_empty() {
                return Err(format!(
                    "{origem}: o array de JSON está vazio, não tem coluna para desenhar"
                ));
            }
            let mut linhas = Vec::with_capacity(itens.len().min(64));
            for item in itens {
                let mapa = item
                    .as_object()
                    .expect("o laço acima já recusou o que não é objeto");
                exigir_tamanho(linhas.len(), origem)?;
                linhas.push(colunas.iter().map(|c| texto_json(mapa.get(c))).collect());
            }
            Ok((colunas, linhas))
        }
        serde_json::Value::Object(mapa) => {
            let nomes = mapa.get("columns").or_else(|| mapa.get("colunas"));
            let linhas = mapa.get("rows").or_else(|| mapa.get("linhas"));
            let (Some(nomes), Some(linhas)) = (nomes, linhas) else {
                return Err(format!(
                    "{origem}: o JSON precisa ser um array de objetos ou trazer \"columns\" e \"rows\""
                ));
            };
            let colunas: Vec<String> = colunas_da(nomes)?;
            let mut saida = Vec::new();
            for linha in linhas
                .as_array()
                .ok_or_else(|| format!("{origem}: \"rows\" precisa ser uma lista de listas"))?
            {
                let celulas: Vec<Option<String>> = linha
                    .as_array()
                    .ok_or_else(|| {
                        format!("{origem}: cada linha de \"rows\" precisa ser uma lista")
                    })?
                    .iter()
                    .map(|celula| texto_json(Some(celula)))
                    .collect();
                if celulas.len() != colunas.len() {
                    return Err(format!(
                        "{origem}: a linha traz {} valores para {} colunas",
                        celulas.len(),
                        colunas.len()
                    ));
                }
                exigir_tamanho(saida.len(), origem)?;
                saida.push(celulas);
            }
            Ok((colunas, saida))
        }
        _ => Err(format!(
            "{origem}: o JSON é {}, não sei montar fonte a partir disso",
            descricao(valor)
        )),
    }
}

fn colunas_da(nomes: &serde_json::Value) -> Result<Vec<String>, String> {
    let lista = nomes
        .as_array()
        .ok_or_else(|| "o JSON: \"columns\" precisa ser uma lista de nomes".to_string())?;
    let colunas: Vec<String> = lista
        .iter()
        .map(|n| texto_json(Some(n)).unwrap_or_default())
        .collect();
    if colunas.iter().any(|c| c.trim().is_empty()) {
        return Err("o JSON: tem coluna sem nome em \"columns\"".to_string());
    }
    Ok(colunas)
}

fn texto_json(valor: Option<&serde_json::Value>) -> Option<String> {
    match valor? {
        serde_json::Value::Null => None,
        serde_json::Value::String(texto) => Some(texto.clone()),
        serde_json::Value::Bool(logico) => Some(logico.to_string()),
        serde_json::Value::Number(numero) => Some(numero.to_string()),
        // Objeto dentro de objeto não tem coluna própria: vira o JSON em texto.
        outro => Some(outro.to_string()),
    }
}

fn descricao(valor: &serde_json::Value) -> &'static str {
    match valor {
        serde_json::Value::Null => "nulo",
        serde_json::Value::Bool(_) => "lógico",
        serde_json::Value::Number(_) => "número",
        serde_json::Value::String(_) => "texto",
        serde_json::Value::Array(_) => "uma lista",
        serde_json::Value::Object(_) => "um objeto",
    }
}

/// Resolve caminho relativo: pasta do projeto, caminho como veio, pasta do exe.
fn encontrar(caminho: &str, base: &Path) -> Result<PathBuf, String> {
    let pedido = Path::new(caminho);
    let vistos = candidatos(pedido, base);
    for candidato in &vistos {
        if candidato.is_file() {
            return Ok(candidato.clone());
        }
    }
    Err(format!(
        "não encontrei \"{caminho}\" — procurei em {}",
        vistos
            .iter()
            .map(|c| c.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn candidatos(pedido: &Path, base: &Path) -> Vec<PathBuf> {
    if pedido.is_absolute() {
        return vec![pedido.to_path_buf()];
    }
    let mut vistos = vec![base.join(pedido), pedido.to_path_buf()];
    if let Some(pasta) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        vistos.push(pasta.join(pedido));
    }
    vistos
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::thread;

    fn tipos(dados: &DataSource) -> Vec<(&str, &str)> {
        dados
            .campos
            .iter()
            .map(|c| (c.nome.as_str(), c.tipo.rotulo()))
            .collect()
    }

    /// Um servidor HTTP de uma resposta só, na porta que o sistema der.
    fn servidor(corpo: String, codigo: u16) -> String {
        let (url, _) = servidor_paginas(vec![corpo], codigo);
        url
    }

    /// Servidor que responde uma página por conexão e grava o pedido recebido.
    /// Devolve a URL e o eco compartilhado, na ordem das conexões.
    fn servidor_paginas(
        paginas: Vec<String>,
        codigo: u16,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let escala = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://127.0.0.1:{}/pedidos",
            escala.local_addr().unwrap().port()
        );
        let pedidos = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let eco = pedidos.clone();
        thread::spawn(move || {
            for (numero, conexão) in escala.incoming().enumerate() {
                let Ok(mut conexão) = conexão else { break };
                let Some(corpo) = paginas.get(numero) else {
                    break;
                };
                let texto = ler_pedido(&mut conexão);
                eco.lock().unwrap().push(texto);
                let cabecalho = format!(
                    "HTTP/1.1 {codigo} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    corpo.len()
                );
                let _ = conexão.write_all(cabecalho.as_bytes());
                let _ = conexão.write_all(corpo.as_bytes());
                let _ = conexão.flush();
            }
        });
        (url, pedidos)
    }

    /// Só o cabeçalho: `read_to_end` esperaria o cliente fechar e a conversa morava.
    fn ler_pedido(conexão: &mut std::net::TcpStream) -> String {
        let mut tamponamento = [0u8; 512];
        let mut pedido: Vec<u8> = Vec::new();
        while pedido.len() < 16 * 1024 {
            match conexão.read(&mut tamponamento) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    pedido.extend_from_slice(&tamponamento[..n]);
                    if pedido.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        String::from_utf8_lossy(&pedido).into_owned()
    }

    #[test]
    fn o_csv_do_disco_alimenta_a_mesma_fonte() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("dados")).unwrap();
        std::fs::write(
            dir.path().join("dados/pedidos.csv"),
            "id,cliente,total,qtde\n1,douglas,12,50\n2,ana,7,5\n",
        )
        .unwrap();
        let dados = fonte("pedidos", "csv:dados/pedidos.csv", dir.path()).unwrap();
        assert_eq!(dados.nome, "pedidos");
        assert_eq!(
            tipos(&dados),
            vec![
                ("id", "inteiro"),
                ("cliente", "texto"),
                ("total", "inteiro"),
                ("qtde", "inteiro")
            ]
        );
        assert_eq!(dados.linhas.len(), 2);
        assert_eq!(dados.origem.as_deref(), Some("csv:dados/pedidos.csv"));
        // O caminho pelado que a Fase 21 gravava continua sendo um conector.
        assert_eq!(
            fonte("pedidos", "dados/pedidos.csv", dir.path())
                .unwrap()
                .linhas
                .len(),
            2
        );
        // CSV decimal e lógico pelo mesmo caminho.
        std::fs::write(
            dir.path().join("troca.csv"),
            "id,total,ago\n1,12.5,true\n2,7,false\n",
        )
        .unwrap();
        let dados = fonte("troca", "csv:troca.csv", dir.path()).unwrap();
        assert_eq!(
            tipos(&dados),
            vec![("id", "inteiro"), ("total", "decimal"), ("ago", "lógico")]
        );
    }

    #[test]
    fn o_sqlite_le_tabela_e_select_so_de_leitura() {
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join("loja.db");
        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        conexao
            .execute_batch(
                "CREATE TABLE clientes (id INTEGER PRIMARY KEY, nome TEXT, saldo REAL, nota BLOB, ativo);
                 INSERT INTO clientes VALUES (1,'douglas',12.5,x'0102','true'),(2,'ana',NULL,NULL,'false');",
            )
            .unwrap();
        drop(conexao);
        let origem = format!("sqlite:{}#clientes", arquivo.display());

        let dados = fonte("clientes", &origem, dir.path()).unwrap();
        assert_eq!(
            tipos(&dados),
            vec![
                ("id", "inteiro"),
                ("nome", "texto"),
                ("saldo", "decimal"),
                ("nota", "texto"),
                ("ativo", "lógico")
            ]
        );
        assert_eq!(dados.linhas.len(), 2);
        assert_eq!(dados.valor(0, "nome").unwrap().texto_exibicao(), "douglas");
        assert_eq!(
            dados.valor(1, "saldo"),
            Some(&aether_core::DataValue::Vazio)
        );
        assert_eq!(
            dados.valor(0, "nota").unwrap().texto_exibicao(),
            "<2 bytes>"
        );
        assert_eq!(dados.origem.as_deref(), Some(origem.as_str()));

        // SELECT com filtro e com o `;` que o autor digitou a mais.
        let filtro = format!(
            "sqlite:{}#SELECT nome, saldo FROM clientes WHERE id = 1;",
            arquivo.display()
        );
        let dados = fonte("clientes", &filtro, dir.path()).unwrap();
        assert_eq!(tipos(&dados), vec![("nome", "texto"), ("saldo", "decimal")]);
        assert_eq!(dados.linhas.len(), 1);

        // O banco não foi tocado: abrir só leitura é o contrato.
        let depois = rusqlite::Connection::open(&arquivo).unwrap();
        let total: i64 = depois
            .query_row("SELECT count(*) FROM clientes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 2);
    }

    #[test]
    fn o_banco_que_nao_abre_diz_onde_procurou() {
        let dir = tempfile::tempdir().unwrap();
        let erro = fonte("clientes", "sqlite:banco/loja.db#clientes", dir.path()).unwrap_err();
        assert!(erro.contains("não encontrei"), "{erro}");
        assert!(erro.contains(&dir.path().display().to_string()), "{erro}");
        assert!(erro.contains("banco"), "{erro}");
        // Arquivo que existe mas não é banco.
        std::fs::write(dir.path().join("sujo.db"), "isto é texto").unwrap();
        let erro = fonte("clientes", "sqlite:sujo.db#clientes", dir.path()).unwrap_err();
        assert!(erro.contains("não é um banco SQLite"), "{erro}");
        // Banco que abre mas a tabela não existe.
        let bom = dir.path().join("ok.db");
        rusqlite::Connection::open(&bom)
            .unwrap()
            .execute_batch("CREATE TABLE pedidos (id INTEGER)")
            .unwrap();
        let erro = fonte(
            "clientes",
            &format!("sqlite:{}#clientes", bom.display()),
            dir.path(),
        )
        .unwrap_err();
        assert!(erro.contains("recusou a consulta"), "{erro}");
    }

    #[test]
    fn a_origem_torta_fala_portugues() {
        let dir = tempfile::tempdir().unwrap();
        let erro = fonte("pedidos", "planilha do chefe", dir.path()).unwrap_err();
        assert!(erro.contains("não é um conector"), "{erro}");
        let erro = fonte("pedidos", "sqlite:loja.db#DROP TABLE x", dir.path()).unwrap_err();
        assert!(erro.contains("não é leitura"), "{erro}");
        let erro = fonte("pedidos", "csv:", dir.path()).unwrap_err();
        assert!(erro.contains("pede o caminho"), "{erro}");
        let erro = fonte("pedidos", "", dir.path()).unwrap_err();
        assert!(erro.contains("não é um conector"), "{erro}");
    }

    #[test]
    fn o_rest_le_array_de_objetos() {
        let url = servidor(
            "[{\"id\":1,\"cliente\":\"douglas\",\"total\":12.5,\"ago\":true,\"obs\":null,\"end\":{\"rua\":\"x\"}}]"
                .into(),
            200,
        );
        let dados = fonte("pedidos", &url, Path::new(".")).unwrap();
        assert_eq!(
            tipos(&dados),
            vec![
                ("id", "inteiro"),
                ("cliente", "texto"),
                ("total", "decimal"),
                ("ago", "lógico"),
                ("obs", "texto"),
                ("end", "texto")
            ]
        );
        assert_eq!(dados.linhas.len(), 1);
        assert_eq!(dados.valor(0, "obs"), Some(&aether_core::DataValue::Vazio));
        assert!(
            dados
                .valor(0, "end")
                .unwrap()
                .texto_exibicao()
                .contains("rua")
        );
        assert_eq!(dados.origem.as_deref(), Some(url.as_str()));
    }

    #[test]
    fn o_objeto_de_baixo_pode_ter_campo_que_o_de_cima_nao_tem() {
        // API paginada costuma trazer isso; sem as duas passadas a primeira linha
        // chegaria com menos célula que a coluna e sumiria do desenho.
        let url = servidor("[{\"id\":1},{\"id\":2,\"nome\":\"ana\"}]".into(), 200);
        let dados = fonte("pedidos", &url, Path::new(".")).unwrap();
        assert_eq!(dados.campos.len(), 2);
        assert_eq!(dados.linhas.len(), 2, "a primeira linha não pode sumir");
        assert_eq!(dados.valor(0, "nome"), Some(&aether_core::DataValue::Vazio));
        assert_eq!(dados.valor(1, "nome").unwrap().texto_exibicao(), "ana");
    }

    #[test]
    fn o_rest_le_columns_rows_e_o_caminho_pontado() {
        let url = servidor(
            "{\"page\":1,\"data\":{\"itens\":[{\"id\":7,\"qtd\":2},{\"id\":8,\"qtd\":3}]}}".into(),
            200,
        );
        let origem = format!("{url}#data.itens");
        let dados = fonte("itens", &origem, Path::new(".")).unwrap();
        assert_eq!(dados.campos.len(), 2);
        assert_eq!(dados.linhas.len(), 2);
        assert_eq!(dados.valor(1, "id").unwrap().texto_exibicao(), "8");
        assert_eq!(dados.origem.as_deref(), Some(origem.as_str()));

        let url = servidor(
            "{\"columns\":[\"id\",\"nome\"],\"rows\":[[1,\"a\"],[2,null]]}".into(),
            200,
        );
        let dados = fonte("pedidos", &url, Path::new(".")).unwrap();
        assert_eq!(
            dados
                .campos
                .iter()
                .map(|c| c.nome.as_str())
                .collect::<Vec<_>>(),
            vec!["id", "nome"]
        );
        assert_eq!(dados.linhas.len(), 2);
        assert_eq!(dados.valor(1, "nome"), Some(&aether_core::DataValue::Vazio));

        let url = servidor("{\"columns\":[\"id\"],\"rows\":[[1,2]]}".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("valores para"), "{erro}");

        let url = servidor("{\"columns\":[\"id\",\"\"],\"rows\":[[1,2]]}".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("sem nome"), "{erro}");
    }

    #[test]
    fn o_rest_que_da_erro_ou_nao_e_json_explica() {
        let url = servidor("{\"erro\":\"nao achei\"".into(), 404);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("404"), "{erro}");

        let url = servidor("<html>nao e json</html>".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("não é JSON"), "{erro}");

        let url = servidor("{\"a\":1}".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("array de objetos"), "{erro}");

        let url = servidor("[1,2,3]".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("objetos com nomes"), "{erro}");

        let url = servidor("{\"data\":{\"outro\":[]}}".into(), 200);
        let erro = fonte("pedidos", &format!("{url}#data.itens"), Path::new(".")).unwrap_err();
        assert!(erro.contains("não tem \"itens\""), "{erro}");
        assert!(erro.contains("outro"), "{erro}");

        let url = servidor("[]".into(), 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("está vazio"), "{erro}");
    }

    #[test]
    fn a_busca_para_no_tamanho_para_nao_congelar_o_ide() {
        let mut itens = String::from("[");
        for i in 0..=LIMITE_LINHAS {
            if i > 0 {
                itens.push(',');
            }
            itens.push_str(&format!("{{\"id\":{i}}}"));
        }
        itens.push(']');
        let url = servidor(itens, 200);
        let erro = fonte("pedidos", &url, Path::new(".")).unwrap_err();
        assert!(erro.contains("passou de 5000 linhas"), "{erro}");

        // O SQLite pelo mesmo teto.
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join("muito.db");
        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        conexao
            .execute_batch(&format!(
                "CREATE TABLE t (id INTEGER);
                 INSERT INTO t WITH RECURSIVE s(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM s WHERE i < {}) SELECT i FROM s;",
                LIMITE_LINHAS
            ))
            .unwrap();
        drop(conexao);
        let erro = fonte("t", &format!("sqlite:{}#t", arquivo.display()), dir.path()).unwrap_err();
        assert!(erro.contains("passou de 5000 linhas"), "{erro}");
    }

    #[test]
    fn o_url_morta_diz_que_nao_falou_com_servidor() {
        let erro = fonte("pedidos", "http://127.0.0.1:1/nada", Path::new(".")).unwrap_err();
        assert!(erro.contains("não falei com"), "{erro}");
    }

    /// O app gerado mora dentro do projeto, então o `../` do caminho rebasado tem
    /// que achar o arquivo real — sem isso o connector viraria reserva silenciosa.
    #[test]
    fn o_app_dentro_do_projeto_sobe_um_nivel_para_o_dados() {
        let raiz = tempfile::tempdir().unwrap();
        let projeto = raiz.path().join("loja");
        let app = projeto.join("loja_app");
        std::fs::create_dir_all(projeto.join("dados")).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(projeto.join("dados/pedidos.csv"), "id\n5\n7\n").unwrap();
        let arquivo = projeto.join("dados/loja.db");
        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        conexao
            .execute_batch("CREATE TABLE clientes (id INTEGER, nome TEXT); INSERT INTO clientes VALUES (1,'ana');")
            .unwrap();
        drop(conexao);

        let csv = fonte("pedidos", "csv:../dados/pedidos.csv", &app).unwrap();
        assert_eq!(csv.linhas.len(), 2, "{csv:?}");
        let db = fonte("clientes", "sqlite:../dados/loja.db#clientes", &app).unwrap();
        assert_eq!(db.valor(0, "nome").unwrap().texto_exibicao(), "ana");
    }

    #[test]
    fn o_caminho_absoluto_nao_depende_da_base() {
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join("x.csv");
        std::fs::write(&arquivo, "id\n5\n").unwrap();
        let dados = fonte(
            "x",
            &format!("csv:{}", arquivo.display()),
            Path::new("Z:\\nada"),
        )
        .unwrap();
        assert_eq!(dados.linhas.len(), 1);
        assert_eq!(dados.valor(0, "id").unwrap().texto_exibicao(), "5");
    }

    #[test]
    fn o_conector_publico_explica_o_plano() {
        assert_eq!(
            conector("sqlite:loja.db#pedidos").unwrap(),
            Conector::Sqlite {
                arquivo: "loja.db".into(),
                consulta: "pedidos".into()
            }
        );
        assert!(
            conector("nota de exibição")
                .unwrap_err()
                .contains("não é um conector")
        );
        assert_eq!(base_do_app(), std::env::current_dir().unwrap());
    }

    /// A prova de que o segredo fica fora do projeto: a origem guarda o nome da
    /// variável, o servidor recebe o valor.
    #[test]
    fn o_rest_manda_o_cabeçalho_de_autenticação_da_variável() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        let (url, pedidos) = servidor_paginas(vec!["[{\"id\":1}]".into()], 200);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%; X-Canal: ide}}");
        let dados = fonte("pedidos", &origem, Path::new(".")).unwrap();
        assert_eq!(dados.linhas.len(), 1);
        // O que volta para o manifesto/geração é o texto com o marcador.
        assert_eq!(dados.origem.as_deref(), Some(origem.as_str()));
        assert!(!dados.origem.as_deref().unwrap().contains("segredo"));
        let eco = pedidos.lock().unwrap().join("|");
        assert!(
            eco.contains("Authorization: Bearer segredo-que-nao-entra-no-manifesto"),
            "{eco}"
        );
        assert!(eco.contains("X-Canal: ide"), "{eco}");
        assert!(eco.contains("Accept: application/json"), "{eco}");
    }

    #[test]
    fn o_cabeçalho_declarado_manda_ver_e_só() {
        let (url, pedidos) = servidor_paginas(vec!["[{\"id\":1}]".into()], 200);
        let origem = format!("{url}{{Accept: text/csv}}");
        fonte("pedidos", &origem, Path::new(".")).unwrap();
        let eco = pedidos.lock().unwrap().join("|");
        assert!(eco.contains("Accept: text/csv"), "{eco}");
        assert!(!eco.contains("Accept: application/json"), "{eco}");
    }

    #[test]
    fn a_pagina_anda_de_um_em_um_ate_a_api_devolver_vazio() {
        let (url, pedidos) = servidor_paginas(
            vec![
                "[{\"id\":1},{\"id\":2}]".into(),
                "[{\"id\":3}]".into(),
                "[]".into(),
            ],
            200,
        );
        let dados = fonte("pedidos", &format!("{url}?page=*P*"), Path::new(".")).unwrap();
        assert_eq!(dados.linhas.len(), 3);
        assert_eq!(dados.valor(2, "id").unwrap().texto_exibicao(), "3");
        let eco = pedidos.lock().unwrap();
        assert_eq!(eco.len(), 3, "a página vazia encerra a volta");
        for (n, pedido) in eco.iter().enumerate() {
            assert!(
                pedido.contains(&format!("GET /pedidos?page={} ", n + 1)),
                "ida {}: {pedido}",
                n + 1
            );
        }
    }

    #[test]
    fn o_deslocamento_soma_o_que_ja_veio_e_pode_morar_no_cabeçalho() {
        let (url, pedidos) = servidor_paginas(
            vec![
                "[{\"id\":1},{\"id\":2}]".into(),
                "[{\"id\":3}]".into(),
                "[]".into(),
            ],
            200,
        );
        // Sem marcador na URL: a página mora no cabeçalho que a API inventou.
        let origem = format!("{url}{{X-Offset: *N*}}");
        let dados = fonte("pedidos", &origem, Path::new(".")).unwrap();
        assert_eq!(dados.linhas.len(), 3);
        let eco = pedidos.lock().unwrap();
        for (esperado, pedido) in [0usize, 2, 3].iter().zip(eco.iter()) {
            assert!(
                pedido.contains(&format!("X-Offset: {esperado}")),
                "esperava {esperado}: {pedido}"
            );
        }
    }

    #[test]
    fn a_pagina_que_se_repete_nao_vira_laço_infinito() {
        let (url, pedidos) = servidor_paginas(vec!["[{\"id\":1}]".into(); 8], 200);
        let erro = fonte("pedidos", &format!("{url}?page=*P*"), Path::new(".")).unwrap_err();
        assert!(erro.contains("repetiu a anterior"), "{erro}");
        assert!(
            pedidos.lock().unwrap().len() <= 3,
            "parou de bater na porta?"
        );
    }

    #[test]
    fn a_primeira_pagina_vazia_diz_o_que_conferir() {
        let (url, _) = servidor_paginas(vec!["[]".into()], 200);
        let erro = fonte("pedidos", &format!("{url}?page=*P*"), Path::new(".")).unwrap_err();
        assert!(erro.contains("não devolveu nenhuma linha"), "{erro}");
        assert!(erro.contains("marcador"), "{erro}");
    }

    #[test]
    fn a_pagina_nova_pode_trazer_coluna_que_a_anterior_nao_tinha() {
        let (url, _) = servidor_paginas(
            vec![
                "[{\"id\":1,\"qtd\":5}]".into(),
                "[{\"id\":2,\"nota\":\"segunda\"}]".into(),
                "[]".into(),
            ],
            200,
        );
        let dados = fonte("pedidos", &format!("{url}?page=*P*"), Path::new(".")).unwrap();
        assert_eq!(
            dados
                .campos
                .iter()
                .map(|c| c.nome.as_str())
                .collect::<Vec<_>>(),
            vec!["id", "qtd", "nota"]
        );
        assert_eq!(dados.linhas.len(), 2);
        assert_eq!(dados.valor(0, "qtd").unwrap().texto_exibicao(), "5");
        assert_eq!(dados.valor(0, "nota"), Some(&aether_core::DataValue::Vazio));
        assert_eq!(dados.valor(1, "nota").unwrap().texto_exibicao(), "segunda");
    }
}
