//! Conectores externos — CSV, SQLite, ODBC e REST alimentando a mesma `DataSource`.
//!
//! O desenho guarda esquema e linhas no manifesto; este crate abre a origem
//! declarada em `DataSource::origem` (a gramática é `aether_core::Conector`) e devolve
//! o mesmo par `campos`/`linhas` que o `from_csv` do core produzia. É o que o
//! botão "Buscar linhas" do IDE chama e o que o app gerado chama ao abrir.
//!
//! Três regras mandam aqui:
//!
//! * **A leitura não muda o mundo externo.** O SQLite abre somente leitura, o ODBC só
//!   executa o `SELECT` do autor e o REST é `GET`. Se o autor escreveu um `UPDATE` na
//!   origem, o `Conector` já recusou antes de chegar aqui. A escrita é outro caminho,
//!   explícito e de tabela inteira: [`gravar`]/[`ensaiar`] só abrem um banco SQLite com
//!   chave primária e numa transação.
//! * **Tamanho tem teto.** Uma busca devolve no máximo `LIMITE_LINHAS` linhas e o
//!   corpo REST no máximo `LIMITE_BYTES` — arrastar um milhão de registros para o
//!   desenho congela o IDE e o app.
//! * **Erro fala português.** Com o caminho procurado e o código HTTP. Conector
//!   mudo é pior que conector quebrado.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::Connection;

use aether_core::{
    Cabecalho, Conector, DataField, DataSource, DataValue, FieldType, Marca, Operacao, ValorJson,
    Verbo,
};

/// Linhas máximas de uma busca. Passou disso, o autor precisa de um `WHERE`.
pub const LIMITE_LINHAS: usize = 5_000;

/// Bytes máximos de uma resposta REST lida.
pub const LIMITE_BYTES: u64 = 8 * 1024 * 1024;

/// Requisições de página que uma origem paginada faz numa busca. A API que ignora o
/// marcador pararia aqui em vez de martelar o servidor.
pub const LIMITE_PAGINAS: usize = 50;

/// Linhas que o buffer do ODBC traz do driver de uma vez.
const ODBC_LOTE: usize = 500;

/// Teto de bytes de uma célula lida pelo ODBC. O buffer é dimensionado por este valor;
/// dado que passa dele seria cortado em silêncio, e a leitura prefere parar e dizer.
const ODBC_TETO_CELULA: usize = 4096;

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
        Conector::Odbc { conexao, consulta } => odbc(nome, conexao, consulta)?,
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
                 sqlite:loja.db#pedidos, odbc:DSN_LOJA#pedidos ou https://servidor/pedidos"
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
    use rusqlite::{OpenFlags, types::Value};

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

/// O ODBC é a porta dos bancos que o Aether não fala por fora: Access, SQL Server,
/// Oracle, dBase, Paradox… quem fala o SQL é o driver, não o Aether. `conexao` é o nome
/// de um DSN ou a string de conexão inteira; `consulta` é o identificador da tabela ou
/// um `SELECT` — o `Conector` já recusou qualquer outra coisa.
#[cfg(windows)]
fn odbc(nome: &str, conexao: &str, consulta: &str) -> Result<DataSource, String> {
    use odbc_api::{ConnectionOptions, Cursor, ResultSetMetadata, buffers::TextRowSet};

    let ambiente = odbc_api::environment()
        .map_err(|e| format!("não abri o gerenciador de ODBC do Windows: {e}"))?;
    let banco = ambiente
        .connect_with_connection_string(conexao, ConnectionOptions::default())
        .map_err(|e| {
            // A conexão já veio de `expandido()`: dizê-la inteira vazaria a senha no painel
            // do IDE e na barra de status. Diz-se o que se pode dizer — o driver, ou o DSN
            // quando não há parâmetro nenhum — e o diagnóstico que nomeia a largura, que é
            // o que explica "instalei o driver e o IDE não acha".
            let alvo = nome_dizivel(conexao).unwrap_or_else(|| nome.to_string());
            let pedido = driver_pedido(conexao);
            format!(
                "não conectei em «{alvo}»: {e} — {}",
                diagnostico(
                    largura(),
                    pedido.as_deref(),
                    &drivers_visiveis(),
                    &drivers_da_outra_largura()
                )
            )
        })?;
    // Entre dialectos só o identificador sem aspas é portátil: `[...]` é SQL Server e
    // Access, `"` é SQLite e Postgres. O core já garantiu que é ASCII, não há o que fugir.
    let sql = if consulta.contains(char::is_whitespace) {
        consulta.to_string()
    } else {
        format!("SELECT * FROM {consulta}")
    };
    // `()` é o marcador de "sem parâmetros" do odbc-api; `None` viria de uma consulta que
    // não devolve conjunto de resultados, e aí o erro é do autor, não do driver.
    let mut cursor = match banco.execute(&sql, (), None) {
        Ok(Some(cursor)) => cursor,
        Ok(None) => {
            return Err(format!(
                "o driver não devolveu resultado para «{sql}» — o conector odbc só lê"
            ));
        }
        Err(e) => return Err(format!("o driver recusou a consulta «{sql}»: {e}")),
    };
    let colunas: Vec<String> = cursor
        .column_names()
        .map_err(|e| format!("o driver não deu o cabeçalho de «{sql}»: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("o driver não deu o cabeçalho de «{sql}»: {e}"))?;
    let mut buffers = TextRowSet::for_cursor(ODBC_LOTE, &mut cursor, Some(ODBC_TETO_CELULA))
        .map_err(|e| format!("não preparei o buffer para «{sql}»: {e}"))?;
    // `bind_buffer` consome o cursor e guarda o buffer emprestado: o `block` tem que
    // viver até a última `fetch`, senão o borrow cai no meio da leitura.
    let mut block = cursor
        .bind_buffer(&mut buffers)
        .map_err(|e| format!("não prendi o buffer no cursor: {e}"))?;
    let mut linhas = Vec::new();
    while let Some(lote) = block
        // Cortar célula em silêncio é conector mudo: quem passa do teto faz a leitura parar.
        .fetch_with_truncation_check(true)
        .map_err(|e| {
            format!(
                "a leitura parou — alguma célula passou de {ODBC_TETO_CELULA} bytes ou o driver \
                 falhou: {e}"
            )
        })?
    {
        for linha in 0..lote.num_rows() {
            exigir_tamanho(linhas.len(), "a consulta")?;
            linhas.push(
                (0..colunas.len())
                    .map(|coluna| {
                        lote.at(coluna, linha)
                            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                    })
                    .collect(),
            );
        }
    }
    DataSource::montar(nome, &colunas, &linhas).map_err(|e| e.to_string())
}

/// Fora do Windows não existe gerenciador de ODBC que abra a conexão — a recusa com nome
/// vale mais que um `odbc-sys` que não acha cabeçalho para linkar.
#[cfg(not(windows))]
fn odbc(nome: &str, conexao: &str, consulta: &str) -> Result<DataSource, String> {
    Err(format!(
        "a fonte «{nome}» não abre fora do Windows: «{consulta}» precisa do driver \
         «{conexao}», que só o gerenciador de ODBC do Windows alcança"
    ))
}

/// A largura deste processo. O gerenciador de ODBC só mostra driver da mesma largura, e
/// é isso que deixa um Access de 32 bits invisível para um IDE de 64 bits: a recusa
/// precisa dizer as duas larguras, não só a que este processo alcança.
#[cfg(windows)]
fn largura() -> &'static str {
    if cfg!(target_pointer_width = "64") {
        "64 bits"
    } else {
        "32 bits"
    }
}

/// O nome do driver que a conexão pede, quando ela pede. O valor vai até o próximo `;`
/// porque `;` separa par no formato do ODBC; a chave é case-insensitive, que é como o
/// gerenciador lê. `Driver=` vazio não é pedido — é ruído do autor.
#[cfg(windows)]
fn driver_pedido(conexao: &str) -> Option<String> {
    conexao
        .split(';')
        .filter_map(|par| {
            let (chave, valor) = par.split_once('=')?;
            chave
                .trim()
                .eq_ignore_ascii_case("driver")
                .then(|| {
                    valor
                        .trim()
                        .trim_start_matches('{')
                        .trim_end_matches('}')
                        .trim()
                        .to_string()
                })
                .filter(|pedido| !pedido.is_empty())
        })
        .next()
}

/// O que da conexão pode ser dito em voz alta. A string já veio de `expandido()`: um
/// `PWD=%SENHA%` chega aqui com a senha de verdade dentro, e ecoar a conexão é vazar
/// segredo no painel do IDE e na barra de status. Só o nome do driver e, quando não há
/// parâmetro nenhum, o nome do DSN podem ser ditos.
#[cfg(windows)]
fn nome_dizivel(conexao: &str) -> Option<String> {
    if let Some(driver) = driver_pedido(conexao) {
        return Some(driver);
    }
    if conexao.contains(['=', ';']) {
        return None;
    }
    Some(conexao.trim().to_string()).filter(|dsn| !dsn.is_empty())
}

/// Os drivers que este processo vê — a lista que o gerenciador de ODBC mostra para ele.
/// Best-effort: sem gerenciador não há lista, e a recusa vale mais que o diagnóstico que
/// ela não conseguiu fazer.
#[cfg(windows)]
fn drivers_visiveis() -> Vec<String> {
    let Ok(ambiente) = odbc_api::environment() else {
        return Vec::new();
    };
    let Ok(lista) = ambiente.drivers() else {
        return Vec::new();
    };
    lista.iter().map(|d| d.description.to_string()).collect()
}

/// Os drivers instalados na largura **outra**. O registro é o único lugar que os diz: o
/// nó `Wow6432Node` é excluído do redirecionamento do WOW64, então este mesmo caminho é
/// a lista da outra largura para quem é de 64 bits e para quem é de 32. Best-effort como
/// a lista visível — sem registro não há esconderijo que dar nome.
#[cfg(windows)]
fn drivers_da_outra_largura() -> Vec<String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    const CAMINHO: &str = r"SOFTWARE\Wow6432Node\ODBC\ODBCINST.INI\ODBC Drivers";
    let Ok(chave) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(CAMINHO) else {
        return Vec::new();
    };
    chave
        .enum_values()
        .filter_map(Result::ok)
        .map(|(nome, _)| nome)
        .collect()
}

/// Lista de nomes para a frase, com teto: dezessete drivers não cabem num aviso e o
/// aviso que ninguém lê não resolve nada.
#[cfg(windows)]
fn enumera(nomes: &[String], teto: usize) -> String {
    match nomes.len() {
        0 => "nenhum".to_string(),
        n if n > teto => format!("{} … e mais {}", nomes[..teto].join(", "), n - teto),
        _ => nomes.join(", "),
    }
}

/// O veredicto sobre o driver que a conexão pediu, contra as duas listas. Puro de
/// propósito — recebe duas listas de nome e a largura deste processo — porque é a lógica
/// que se prova sem driver, sem registro e sem janela.
#[cfg(windows)]
fn veredicto(
    largura: &str,
    pedido: Option<&str>,
    visiveis: &[String],
    escondidos: &[String],
) -> String {
    let outras = if largura == "64 bits" {
        "32 bits"
    } else {
        "64 bits"
    };
    let esbarra = |alvo: &str, lista: &[String]| lista.iter().any(|d| d.eq_ignore_ascii_case(alvo));
    match pedido {
        Some(d) if esbarra(d, visiveis) => {
            format!("o driver «{d}» está entre os que este processo vê")
        }
        Some(d) if esbarra(d, escondidos) => format!(
            "o driver «{d}» está instalado, mas na largura de {outras} — driver de outra \
             largura é invisível para um processo de {largura}; precisa de um driver de \
             {largura}, e o painel da outra largura é o \
             {}",
            if largura == "64 bits" {
                r"SysWOW64\odbcad32.exe"
            } else {
                r"System32\odbcad32.exe"
            }
        ),
        Some(d) => {
            format!("o driver «{d}» não está instalado em nenhuma das duas larguras deste Windows")
        }
        None => format!(
            "sem `Driver=` na conexão o que se pede é um DSN, e um DSN só abre com driver \
             da mesma largura deste processo ({largura})"
        ),
    }
}

/// A frase inteira da recusa: o veredicto sobre o driver pedido, o que este processo vê
/// e o que está instalado na outra largura. É isto que responde "instalei o driver e o
/// IDE não acha" — a mensagem do gerenciador ("Nome da fonte de dados não encontrado")
/// não diz a largura, e é justamente a largura que explica.
#[cfg(windows)]
fn diagnostico(
    largura: &str,
    pedido: Option<&str>,
    visiveis: &[String],
    escondidos: &[String],
) -> String {
    let outras = if largura == "64 bits" {
        "32 bits"
    } else {
        "64 bits"
    };
    let contagem = |n: usize| {
        if n == 1 {
            "1 driver".to_string()
        } else {
            format!("{n} drivers")
        }
    };
    let mut texto = format!(
        "{} — este processo é de {largura} e vê {}: {}",
        veredicto(largura, pedido, visiveis, escondidos),
        contagem(visiveis.len()),
        enumera(visiveis, 6)
    );
    if !escondidos.is_empty() {
        texto.push_str(&format!(
            "; na largura de {outras} há {} {}: {}",
            contagem(escondidos.len()),
            if escondidos.len() == 1 {
                "instalado"
            } else {
                "instalados"
            },
            enumera(escondidos, 6)
        ));
    }
    texto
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

/// O que a escrita de volta deixou na tabela. `removidas` é a parte que apaga, e é por
/// isso que o IDE mostra o ensaio antes de deixar gravar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gravacao {
    /// A tabela que foi gravada.
    pub tabela: String,
    /// Linhas que já estavam na tabela e receberam as colunas da fonte.
    pub atualizadas: usize,
    /// Linhas cuja chave não estava na tabela e entraram com os valores da fonte.
    pub inseridas: usize,
    /// Linhas da tabela cuja chave já não está na fonte.
    pub removidas: usize,
}

/// Grava a fonte de volta na tabela SQLite que é a origem dela — o laço que fecha o
/// CRUD do Delphi, em que o `TTable` pega a grade editada e devolve o que mudou.
///
/// Só tabela inteira recebe escrita (`sqlite:arquivo.db#tabela`), nunca um `SELECT`:
/// com `WHERE` a fonte é um recorte do mundo, e reconciliar o recorte contra o mundo
/// apagaria tudo que o `WHERE` escondeu.
///
/// A linha é encontrada pela chave primária da tabela. Sem chave — ou com chave composta —
/// o Aether não tem como saber qual linha é qual, e gravar produziria cópia em vez de
/// edição: a recusa é o resultado certo, não limite do formato.
///
/// A reconciliação é `UPDATE` nas chaves que já estão na tabela, `INSERT` nas que só a
/// fonte tem e `DELETE` nas que só a tabela tem, numa transação só — ou as três partes
/// acontecem, ou nenhuma acontece. Todo valor entra como parâmetro ligado: célula de
/// fonte nunca é concatenada em SQL.
pub fn gravar(origem: &str, fonte: &DataSource, base: &Path) -> Result<Gravacao, String> {
    reconciliar(origem, fonte, base, false)
}

/// O que `gravar` faria, sem tocar no arquivo. Saber que a escrita apaga três linhas é
/// informação que o aperto no botão não deve dar só depois.
pub fn ensaiar(origem: &str, fonte: &DataSource, base: &Path) -> Result<Gravacao, String> {
    reconciliar(origem, fonte, base, true)
}

/// Uma coluna da tabela, como o `PRAGMA table_info` a descreve.
struct Coluna {
    nome: String,
    /// Tipo declarado no `CREATE TABLE`; vazio é coluna sem tipo declarado.
    tipo: String,
    /// Posição na chave primária; 0 é coluna fora da chave.
    chave: i64,
}

/// O tipo declarado decide como a célula entra no banco. O SQLite tem cinco afinidades
/// e só três interessam aqui: inteiro, real e texto.
enum Afinidade {
    Inteira,
    Real,
    Texto,
}

fn afinidade(tipo_db: &str) -> Afinidade {
    let tipo = tipo_db.to_lowercase();
    if tipo.contains("int") {
        Afinidade::Inteira
    } else if tipo.contains("real") || tipo.contains("floo") || tipo.contains("doub") {
        Afinidade::Real
    } else {
        Afinidade::Texto
    }
}

/// Nome de tabela ou coluna entre aspas duplas. Os nomes vêm do `CREATE TABLE` e o
/// `Conector` já recusou identifier fora do padrão, mas dobrar as aspas é o que fecha
/// o buraco de um nome esquisito sem depender de quem o escreveu.
fn identificador(texto: &str) -> String {
    texto.replace('"', "\"\"")
}

fn pragma_da_tabela(conexao: &Connection, tabela: &str) -> Result<Vec<Coluna>, String> {
    let mut stmt = conexao
        .prepare(&format!("PRAGMA table_info(\"{}\")", identificador(tabela)))
        .map_err(|e| format!("o SQLite não deixou olhar o esquema: {e}"))?;
    let varredura = stmt
        .query_map([], |linha| {
            Ok(Coluna {
                nome: linha.get::<_, String>(1)?,
                tipo: linha.get::<_, Option<String>>(2)?.unwrap_or_default(),
                chave: linha.get::<_, i64>(5)?,
            })
        })
        .map_err(|e| format!("o SQLite não devolveu o esquema: {e}"))?;
    varredura
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| format!("o esquema da tabela veio torto: {e}"))
}

/// A chave de uma linha em texto que não depende de como o banco guardou o valor: o
/// tipo da coluna na fonte é o que manda, então `1`, `"1"` e `true` caem na mesma chave
/// quando a coluna é a mesma. Chave vazia é linha sem chave — e linha sem chave não se
/// grava, então quem chama recusa antes.
fn chave_de(valor: &DataValue, tipo: FieldType) -> String {
    match tipo {
        FieldType::Logico => valor
            .booleano()
            .map_or(String::new(), |b| if b { "1" } else { "0" }.to_string()),
        FieldType::Inteiro | FieldType::Decimal => valor
            .numero()
            .filter(|n| n.is_finite())
            .map_or(String::new(), |n| n.to_string()),
        FieldType::Texto | FieldType::Data => match valor {
            DataValue::Vazio => String::new(),
            outro => outro.texto_exibicao().trim().to_string(),
        },
    }
}

/// A chave da célula que o banco devolveu, pelo tipo da coluna na fonte — a mesma
/// conversão que a leitura fez, para as duas metades da comparação caírem no mesmo texto.
fn chave_celula(bruto: Option<&str>, campo: &DataField) -> String {
    let valor = match bruto {
        Some(bruto) => DataValue::analisar(campo.tipo, bruto),
        None => DataValue::Vazio,
    };
    chave_de(&valor, campo.tipo)
}

/// A célula da linha do banco como texto, para a chave e para o `WHERE`.
fn celula(linha: &[Option<String>], coluna: usize) -> Option<&str> {
    linha.get(coluna).and_then(|c| c.as_deref())
}

/// O valor da fonte como parâmetro SQL, pelo tipo declarado da coluna do banco. O
/// SQLite é dinâmico, mas guardar `1` numa coluna `INTEGER` e `"1"` numa `TEXT` é o que
/// faz a próxima leitura bater com a chave.
fn ligar(valor: &DataValue, tipo_db: &str) -> rusqlite::types::Value {
    use rusqlite::types::Value;
    match afinidade(tipo_db) {
        Afinidade::Inteira => match valor {
            DataValue::Vazio => Value::Null,
            DataValue::Inteiro(i) => Value::Integer(*i),
            DataValue::Decimal(f) if f.is_finite() && f.fract() == 0.0 => Value::Integer(*f as i64),
            DataValue::Decimal(f) if f.is_finite() => Value::Real(*f),
            DataValue::Decimal(_) => Value::Null,
            DataValue::Logico(b) => Value::Integer(i64::from(*b)),
            DataValue::Texto(t) => match t.trim().parse::<i64>() {
                Ok(i) => Value::Integer(i),
                Err(_) => Value::Text(t.clone()),
            },
            DataValue::Data(t) => Value::Text(t.clone()),
        },
        Afinidade::Real => match valor {
            DataValue::Vazio => Value::Null,
            DataValue::Inteiro(i) => Value::Real(*i as f64),
            DataValue::Decimal(f) if f.is_finite() => Value::Real(*f),
            DataValue::Decimal(_) => Value::Null,
            DataValue::Logico(b) => Value::Real(f64::from(*b)),
            DataValue::Texto(t) => match t.trim().parse::<f64>() {
                Ok(f) if f.is_finite() => Value::Real(f),
                _ => Value::Text(t.clone()),
            },
            DataValue::Data(t) => Value::Text(t.clone()),
        },
        Afinidade::Texto => match valor {
            DataValue::Vazio => Value::Null,
            DataValue::Texto(t) => Value::Text(t.clone()),
            DataValue::Data(t) => Value::Text(t.clone()),
            DataValue::Inteiro(i) => Value::Text(i.to_string()),
            DataValue::Decimal(f) => Value::Text(f.to_string()),
            DataValue::Logico(b) => Value::Text(if *b { "true" } else { "false" }.to_string()),
        },
    }
}

/// A célula que o banco devolveu como parâmetro SQL. É ela que o `WHERE` casa, então
/// ligar do jeito que o banco guardou é o que faz o `DELETE` achar a linha.
fn ligar_bruto(bruto: Option<&str>, tipo_db: &str) -> rusqlite::types::Value {
    use rusqlite::types::Value;
    let Some(bruto) = bruto else {
        return Value::Null;
    };
    match afinidade(tipo_db) {
        Afinidade::Inteira => match bruto.trim().parse::<i64>() {
            Ok(inteiro) => Value::Integer(inteiro),
            Err(_) => Value::Text(bruto.to_string()),
        },
        Afinidade::Real => match bruto.trim().parse::<f64>() {
            Ok(decimal) if decimal.is_finite() => Value::Real(decimal),
            _ => Value::Text(bruto.to_string()),
        },
        Afinidade::Texto => Value::Text(bruto.to_string()),
    }
}

/// Um movimento da reconciliação, já com os valores ligados.
enum Movimento {
    Atualizar {
        chave: rusqlite::types::Value,
        valores: Vec<rusqlite::types::Value>,
    },
    Inserir {
        valores: Vec<rusqlite::types::Value>,
    },
    Remover {
        chave: rusqlite::types::Value,
    },
}

/// O SQL das três escritas, montado uma vez só.
struct Sql {
    atualizar: Option<String>,
    inserir: String,
    remover: String,
}

fn aplicar(conexao: &Connection, sql: &Sql, movimentos: &[Movimento]) -> Result<(), String> {
    use rusqlite::types::ToSql;
    let mut atualizar = sql
        .atualizar
        .as_deref()
        .map(|s| conexao.prepare(s))
        .transpose()
        .map_err(|e| format!("o SQLite recusou o UPDATE: {e}"))?;
    let mut inserir = conexao
        .prepare(&sql.inserir)
        .map_err(|e| format!("o SQLite recusou o INSERT: {e}"))?;
    let mut remover = conexao
        .prepare(&sql.remover)
        .map_err(|e| format!("o SQLite recusou o DELETE: {e}"))?;
    for movimento in movimentos {
        let erro = |e: rusqlite::Error| format!("o SQLite recusou a escrita de uma linha: {e}");
        match movimento {
            Movimento::Atualizar { chave, valores } => {
                let Some(alvo) = atualizar.as_mut() else {
                    continue;
                };
                let mut parametros: Vec<&dyn ToSql> =
                    valores.iter().map(|v| v as &dyn ToSql).collect();
                parametros.push(chave as &dyn ToSql);
                alvo.execute(&parametros[..]).map_err(erro)?;
            }
            Movimento::Inserir { valores } => {
                let parametros: Vec<&dyn ToSql> = valores.iter().map(|v| v as &dyn ToSql).collect();
                inserir.execute(&parametros[..]).map_err(erro)?;
            }
            Movimento::Remover { chave } => {
                remover.execute([chave as &dyn ToSql]).map_err(erro)?;
            }
        }
    }
    Ok(())
}

fn reconciliar(
    origem: &str,
    fonte: &DataSource,
    base: &Path,
    ensaio: bool,
) -> Result<Gravacao, String> {
    use rusqlite::{OpenFlags, types::Value};

    let plano = conector(origem)?.expandido().map_err(|e| e.to_string())?;
    let Conector::Sqlite { arquivo, consulta } = &plano else {
        return Err(format!(
            "só sqlite: recebe escrita por tabela — «{origem}» não é tabela inteira de SQLite"
        ));
    };
    if consulta.contains(char::is_whitespace) {
        return Err(format!(
            "a origem «{consulta}» é uma consulta — o Aether só grava em tabela inteira, \
             como sqlite:{arquivo}#tabela"
        ));
    }
    let caminho = encontrar(arquivo, base)?;
    let abertura = if ensaio {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let mut conexao = Connection::open_with_flags(&caminho, abertura | OpenFlags::SQLITE_OPEN_URI)
        .map_err(|e| format!("não abri \"{arquivo}\": {e}"))?;
    conexao
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|e| format!("\"{arquivo}\" não é um banco SQLite que eu saiba abrir: {e}"))?;

    let colunas = pragma_da_tabela(&conexao, consulta)?;
    if colunas.is_empty() {
        return Err(format!("\"{consulta}\" não é uma tabela de \"{arquivo}\""));
    }
    let chaves: Vec<usize> = colunas
        .iter()
        .enumerate()
        .filter(|(_, c)| c.chave > 0)
        .map(|(i, _)| i)
        .collect();
    match chaves.len() {
        0 => {
            return Err(format!(
                "\"{consulta}\" não tem chave primária — sem ela o Aether não sabe qual linha é \
                 qual e gravar viraria cópia; declare uma PRIMARY KEY na tabela"
            ));
        }
        1 => {}
        _ => {
            return Err(format!(
                "\"{consulta}\" tem chave composta de {} colunas — o Aether só grava em tabela \
                 com uma chave primária",
                chaves.len()
            ));
        }
    }
    let chave_pos = chaves[0];
    let chave_coluna = &colunas[chave_pos];

    // Os nomes da fonte saíram de `DataSource::montar` sobre as mesmas colunas, então
    // refazer a montagem dá o par nome-da-tabela → nome-da-fonte sem chute de string.
    let nomes: Vec<String> = colunas.iter().map(|c| c.nome.clone()).collect();
    let referencia = DataSource::montar(&fonte.nome, &nomes, &[]).map_err(|e| e.to_string())?;
    let mut pares: Vec<(usize, usize)> = Vec::with_capacity(fonte.campos.len());
    for (campo, nome) in fonte.campos.iter().enumerate() {
        let Some(coluna) = referencia.campos.iter().position(|c| c.nome == nome.nome) else {
            return Err(format!(
                "a tabela \"{consulta}\" não tem a coluna do campo \"{}\" — recarregue as \
                 linhas antes de gravar",
                nome.nome
            ));
        };
        pares.push((campo, coluna));
    }
    let chave_fonte = pares
        .iter()
        .position(|&(_, coluna)| coluna == chave_pos)
        .ok_or_else(|| {
            format!(
                "a fonte não tem a coluna de chave \"{}\" — sem ela não há o que reconciliar",
                chave_coluna.nome
            )
        })?;
    let chave_campo = &fonte.campos[chave_fonte];
    if fonte.linhas.iter().any(|l| l.len() != fonte.campos.len()) {
        return Err("a fonte tem linha com largura diferente do esquema".into());
    }

    let mut chaves_fonte: HashMap<String, usize> = HashMap::with_capacity(fonte.linhas.len());
    for (indice, linha) in fonte.linhas.iter().enumerate() {
        let chave = chave_de(&linha[chave_fonte], chave_campo.tipo);
        if chave.is_empty() {
            return Err(format!(
                "a linha {} da fonte não tem chave em \"{}\" — sem chave não há o que gravar",
                indice + 1,
                chave_coluna.nome
            ));
        }
        if chaves_fonte.contains_key(&chave) {
            return Err(format!(
                "a fonte tem duas linhas com a chave «{chave}» de \"{}\"",
                chave_coluna.nome
            ));
        }
        chaves_fonte.insert(chave, indice);
    }

    // A leitura da tabela é feita coluna por coluna declaradas, na ordem do esquema:
    // `SELECT *` poderia devolver outra coisa se a tabela mudar no meio.
    let linhas_db = {
        let lista = nomes
            .iter()
            .map(|c| format!("\"{}\"", identificador(c)))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conexao
            .prepare(&format!(
                "SELECT {lista} FROM \"{}\"",
                identificador(consulta)
            ))
            .map_err(|e| format!("o SQLite recusou a leitura da tabela: {e}"))?;
        let lidas: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        if lidas != nomes {
            return Err(format!(
                "a tabela \"{consulta}\" devolveu {} colunas e o esquema mostrou {} — nada foi \
                 gravado",
                lidas.len(),
                nomes.len()
            ));
        }
        let mut linhas: Vec<Vec<Option<String>>> = Vec::new();
        let varredura = stmt
            .query_map([], |linha| {
                (0..nomes.len())
                    .map(|i| linha.get::<_, Value>(i).map(celula_sqlite))
                    .collect::<rusqlite::Result<Vec<Option<String>>>>()
            })
            .map_err(|e| format!("o SQLite não devolveu as linhas: {e}"))?;
        for linha in varredura {
            let linha = linha.map_err(|e| format!("o SQLite não devolveu a linha: {e}"))?;
            exigir_tamanho(linhas.len(), "a tabela")?;
            linhas.push(linha);
        }
        linhas
    };

    let mut posicoes: HashMap<String, usize> = HashMap::with_capacity(linhas_db.len());
    for (pos, db) in linhas_db.iter().enumerate() {
        let chave = chave_celula(celula(db, chave_pos), chave_campo);
        posicoes.entry(chave).or_insert(pos);
    }

    let tem_set = pares.iter().any(|&(_, coluna)| coluna != chave_pos);
    let mut movimentos: Vec<Movimento> = Vec::new();
    let (mut atualizadas, mut inseridas, mut removidas) = (0, 0, 0);
    for linha in &fonte.linhas {
        let chave = chave_de(&linha[chave_fonte], chave_campo.tipo);
        match posicoes.get(&chave) {
            Some(&pos) => {
                let db = &linhas_db[pos];
                // Só escreve quem mudou: contar linha que já estava igual como
                // atualizada enche o resumo de escrita que não aconteceu.
                let mudou = tem_set
                    && pares.iter().any(|&(campo, coluna)| {
                        ligar(&linha[campo], &colunas[coluna].tipo)
                            != ligar_bruto(celula(db, coluna), &colunas[coluna].tipo)
                    });
                if !mudou {
                    continue;
                }
                // A chave sai do `SET`: o `WHERE` já crava em qual linha a escrita cai.
                let valores: Vec<Value> = pares
                    .iter()
                    .filter(|&&(_, coluna)| coluna != chave_pos)
                    .map(|&(campo, coluna)| ligar(&linha[campo], &colunas[coluna].tipo))
                    .collect();
                movimentos.push(Movimento::Atualizar {
                    chave: ligar_bruto(celula(db, chave_pos), &colunas[chave_pos].tipo),
                    valores,
                });
                atualizadas += 1;
            }
            None => {
                let valores: Vec<Value> = pares
                    .iter()
                    .map(|&(campo, coluna)| ligar(&linha[campo], &colunas[coluna].tipo))
                    .collect();
                movimentos.push(Movimento::Inserir { valores });
                inseridas += 1;
            }
        }
    }
    for db in &linhas_db {
        let chave = chave_celula(celula(db, chave_pos), chave_campo);
        if chaves_fonte.contains_key(&chave) {
            continue;
        }
        let bruto = celula(db, chave_pos);
        movimentos.push(Movimento::Remover {
            chave: ligar_bruto(bruto, &colunas[chave_pos].tipo),
        });
        removidas += 1;
    }

    let gravacao = Gravacao {
        tabela: consulta.to_string(),
        atualizadas,
        inseridas,
        removidas,
    };
    if ensaio || movimentos.is_empty() {
        return Ok(gravacao);
    }

    let chave_sql = format!("\"{}\"", identificador(&nomes[chave_pos]));
    let sql = Sql {
        atualizar: tem_set.then(|| {
            let set = pares
                .iter()
                .filter(|&&(_, coluna)| coluna != chave_pos)
                .map(|&(_, coluna)| format!("\"{}\" = ?", identificador(&nomes[coluna])))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "UPDATE \"{}\" SET {set} WHERE {chave_sql} = ?",
                identificador(consulta)
            )
        }),
        inserir: format!(
            "INSERT INTO \"{}\" ({}) VALUES ({})",
            identificador(consulta),
            pares
                .iter()
                .map(|&(_, coluna)| format!("\"{}\"", identificador(&nomes[coluna])))
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; pares.len()].join(", ")
        ),
        remover: format!(
            "DELETE FROM \"{}\" WHERE {chave_sql} = ?",
            identificador(consulta)
        ),
    };

    let tx = conexao
        .transaction()
        .map_err(|e| format!("não abri a transação: {e}"))?;
    if let Err(erro) = aplicar(&tx, &sql, &movimentos) {
        let _ = tx.rollback();
        return Err(erro);
    }
    tx.commit()
        .map_err(|e| format!("não fechei a transação: {e}"))?;
    Ok(gravacao)
}

// ─── A escrita de volta em REST ──────────────────────────────────────────────
//
// A gramática da operação mora no `aether-core` (`escrita.rs`), porque é o autor quem a
// escreve no manifesto; aqui mora só o transporte: o corpo que sai da linha, o cabeçalho
// herdado da origem de leitura e o que a API respondeu. Ler já era `GET`; escrever é o verbo
// que o manifesto declara.

/// A resposta de uma escrita que a API aceitou.
#[derive(Debug, Clone, PartialEq)]
pub struct Envio {
    /// O verbo como o HTTP o escreve.
    pub verbo: &'static str,
    /// O código que a API deu — `201` criado, `204` sem corpo. Só isso: `4xx` e `5xx` viram
    /// `Err`, porque o aperto que falhou precisa dizer que falhou.
    pub codigo: u16,
    /// O JSON que a API devolveu. `None` é resposta sem JSON, que é o caso de um `204`
    /// bem-educado — não é erro, e o autor não precisa ver aviso vermelho.
    pub corpo: Option<serde_json::Value>,
}

impl Envio {
    /// A linha que o painel mostra: o verbo, o código e o que veio, aparado. Saber que a API
    /// respondeu `{"id":7}` é o que faz o aperto parecer ter chegado em algum lugar.
    pub fn resumo(&self) -> String {
        let resposta = match &self.corpo {
            Some(valor) => {
                let texto = valor.to_string();
                let caracteres = texto.chars().count();
                if caracteres > 120 {
                    let corto: String = texto.chars().take(120).collect();
                    format!("{corto}… ({caracteres} caracteres)")
                } else {
                    texto
                }
            }
            None => "sem corpo".to_string(),
        };
        format!("{} {} — {resposta}", self.verbo, self.codigo)
    }
}

/// O que seria mandado, montado sem tocar na rede. O aperto mostra isto antes: um `PUT` que
/// leva a coluna errada no caminho é descoberto na tela, não no servidor.
#[derive(Debug, Clone, PartialEq)]
pub struct Previa {
    pub verbo: &'static str,
    /// O endereço como o autor o escreveu, com a linha dentro e o `%VAR%` por expandir —
    /// mostrar o token expandido seria escrever o segredo na tela do IDE.
    pub url: String,
    /// O corpo JSON compacto. `None` é o verbo que não manda corpo.
    pub corpo: Option<String>,
    /// Os nomes dos cabeçalhos que vão junto. Os valores ficam onde nasceram: no ambiente.
    pub cabecalhos: Vec<String>,
}

/// Resposta de escrita não é lista: um eco de erro enorme não precisa entrar na memória, e o
/// corpo de sucesso costuma ser a linha que acabou de ser gravada.
const LIMITE_RESPOSTA_ESCRITA: u64 = 64 * 1024;

/// A linha como a API a lê: as colunas da fonte em objeto JSON, sem as células vazias. Mandar
/// `null` no que ninguém tocou apagaria coluna na API, e mandar `""` num inteiro daria erro de
/// validação em vez de deixar o campo de fora.
fn corpo_da_linha(registro: &[(String, DataValue)]) -> Option<serde_json::Value> {
    let mut mapa = serde_json::Map::new();
    for (nome, valor) in registro {
        match valor.para_json() {
            ValorJson::Ausente => {}
            ValorJson::Booleano(v) => {
                mapa.insert(nome.clone(), serde_json::Value::Bool(v));
            }
            ValorJson::Inteiro(v) => {
                mapa.insert(nome.clone(), serde_json::json!(v));
            }
            ValorJson::Numero(v) => {
                if let Some(n) = serde_json::Number::from_f64(v) {
                    mapa.insert(nome.clone(), serde_json::Value::Number(n));
                }
            }
            ValorJson::Texto(v) => {
                mapa.insert(nome.clone(), serde_json::Value::String(v));
            }
        }
    }
    (!mapa.is_empty()).then(|| serde_json::Value::Object(mapa))
}

/// Esquema + servidor de um endereço, em caixa baixa: é o que diz para onde o cabeçalho de
/// acesso vai. Comparar a casa, e não o caminho inteiro, deixa a escrita morar em outro
/// caminho do mesmo servidor.
fn casa_do(url: &str) -> String {
    let Some((esquema, resto)) = url.split_once("://") else {
        return String::new();
    };
    let casa = resto.split(['/', '?', '#']).next().unwrap_or(resto);
    format!("{}{}", esquema.to_lowercase(), casa.to_lowercase())
}

/// A origem lida e o endereço conferidos antes de qualquer byte sair da máquina.
struct Rota {
    verbo: &'static str,
    /// Com o ambiente dentro: é o que a requisição usa.
    envio: String,
    /// Sem ambiente, com a linha dentro: é o que a tela mostra e o que o erro nomeia.
    mostra: String,
    corpo: Option<serde_json::Value>,
    /// Os cabeçalhos da origem já expandidos. Só quem manda de verdade os vê.
    cabecalhos: Vec<Cabecalho>,
}

fn rota(
    operacao: &Operacao,
    origem: &str,
    registro: &[(String, DataValue)],
) -> Result<Rota, String> {
    // A origem é a dona do acesso: foi ela que o autor abasteceu de `%VAR%`, então é ela que
    // diz quem somos. Ler o plano expandido herda o cabeçalho sem duplicá-lo em lugar nenhum.
    let Conector::Http {
        url, cabecalhos, ..
    } = conector(origem)?.expandido().map_err(|e| e.to_string())?
    else {
        return Err(format!(
            "a origem «{origem}» não é REST — escrita de volta só faz sentido em endereço com verbo"
        ));
    };
    // Ambiente primeiro, linha depois: é a ordem que impede o conteúdo de uma célula de ser
    // lido como variável de ambiente.
    let envio = operacao.endereco(registro).map_err(|e| e.to_string())?;
    if casa_do(&envio) != casa_do(&url) {
        return Err(format!(
            "a operação {} vai para outra casa que não a da origem — o acesso declarado na \
             origem iria junto, e a escrita nunca é para um servidor que o autor não escolheu",
            operacao.verbo.rotulo()
        ));
    }
    Ok(Rota {
        verbo: operacao.verbo.rotulo(),
        envio,
        mostra: operacao
            .url_resolvida(registro)
            .map_err(|e| e.to_string())?,
        corpo: operacao
            .manda_corpo()
            .then(|| corpo_da_linha(registro))
            .flatten(),
        cabecalhos,
    })
}

/// O pedido que a operação faria, sem sair do lugar.
pub fn prever(
    operacao: &Operacao,
    origem: &str,
    registro: &[(String, DataValue)],
) -> Result<Previa, String> {
    let rota = rota(operacao, origem, registro)?;
    Ok(Previa {
        verbo: rota.verbo,
        url: rota.mostra,
        corpo: rota
            .corpo
            .as_ref()
            .map(|valor| serde_json::to_string(valor).map_err(|e| e.to_string()))
            .transpose()?,
        cabecalhos: rota.cabecalhos.iter().map(|c| c.nome.clone()).collect(),
    })
}

/// Manda a linha para a operação declarada no manifesto e traz o que a API respondeu.
///
/// Uma linha por aperto, como o `Post` do `TDataSource`: mandar a grade inteira criaria a
/// mesma linha tantas vezes quanto registros ela tem, e o Aether não adivinha qual das duas o
/// autor quis.
pub fn enviar(
    operacao: &Operacao,
    origem: &str,
    registro: &[(String, DataValue)],
) -> Result<Envio, String> {
    let rota = rota(operacao, origem, registro)?;
    let agente = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(20))
        .redirects(3)
        .build();
    let mut pedido = match operacao.verbo {
        Verbo::Post => agente.post(&rota.envio),
        Verbo::Put => agente.put(&rota.envio),
        Verbo::Patch => agente.patch(&rota.envio),
        Verbo::Delete => agente.delete(&rota.envio),
    };
    for cabecalho in &rota.cabecalhos {
        pedido = pedido.set(&cabecalho.nome, &cabecalho.valor);
    }
    let corpo = match &rota.corpo {
        Some(valor) => {
            let texto = serde_json::to_vec(valor).map_err(|e| e.to_string())?;
            pedido = pedido.set("Content-Type", "application/json");
            Some(texto)
        }
        None => None,
    };
    let resposta = match match &corpo {
        Some(texto) => pedido.send_bytes(texto),
        None => pedido.call(),
    } {
        Ok(resposta) => resposta,
        Err(ureq::Error::Status(codigo, resposta)) => {
            // O nome que aparece é o endereço como o autor o escreveu, nunca o ambiente
            // dentro dele: o aperto pode falhar na frente de outra pessoa.
            return Err(format!(
                "{} {} respondeu {codigo}{}",
                rota.verbo,
                rota.mostra,
                eco_da_resposta(resposta)
            ));
        }
        Err(erro) => {
            return Err(format!(
                "não falei com {} {}: {}",
                rota.verbo,
                rota.mostra,
                detalhe(&erro)
            ));
        }
    };
    Ok(Envio {
        verbo: rota.verbo,
        codigo: resposta.status() as u16,
        corpo: ler_corpo_json(resposta),
    })
}

/// A porta do código gerado: a operação como o manifesto a escreve, em texto. É o mesmo
/// caminho do `enviar`, com a leitura do texto dentro — o app não precisa conhecer o tipo da
/// operação nem carregar um parser no handler que aperta o botão.
pub fn enviar_por(
    origem: &str,
    operacao: &str,
    registro: &[(String, DataValue)],
) -> Result<Envio, String> {
    let declarada = Operacao::analisar(operacao)
        .map_err(|e| e.to_string())?
        .ok_or("a fonte não declara operação de escrita")?;
    enviar(&declarada, origem, registro)
}

/// O JSON da resposta, quando ela é JSON e cabe no bolso. Resposta sem JSON não é erro:
/// `204 No Content` e API que só diz "ok" em texto existem, e a escrita deu certo.
fn ler_corpo_json(resposta: ureq::Response) -> Option<serde_json::Value> {
    let mut bruto = Vec::new();
    resposta
        .into_reader()
        .take(LIMITE_RESPOSTA_ESCRITA)
        .read_to_end(&mut bruto)
        .ok()?;
    serde_json::from_slice(&bruto).ok()
}

/// Por que a API recusou, em uma linha. O corpo do erro costuma dizer o nome do campo — é a
/// resposta mais útil do aperto —, e ela é aparada para não virar parede de texto.
fn eco_da_resposta(resposta: ureq::Response) -> String {
    let Some(valor) = ler_corpo_json(resposta) else {
        return String::new();
    };
    let texto: String = valor.to_string().chars().take(240).collect();
    if texto.is_empty() || texto == "null" {
        String::new()
    } else {
        format!(" — {texto}")
    }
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

    /// Um banco de teste com uma tabela de chave primária simples e duas linhas.
    fn banco_de_teste() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conexao = rusqlite::Connection::open(dir.path().join("loja.db")).unwrap();
        conexao
            .execute_batch(
                "CREATE TABLE fornecedores (id INTEGER PRIMARY KEY, nome TEXT, prazo INTEGER, ativo TEXT);
                 INSERT INTO fornecedores VALUES (1,'Ana',5,'true'),(2,'Beto',10,'false');",
            )
            .unwrap();
        drop(conexao);
        dir
    }

    fn origem_do_banco(dir: &tempfile::TempDir) -> String {
        format!(
            "sqlite:{}#fornecedores",
            dir.path().join("loja.db").display()
        )
    }

    /// O que a tabela tem depois da escrita, lida fora do Aether.
    fn linhas_da_tabela(dir: &tempfile::TempDir) -> Vec<(i64, String, i64, String)> {
        let conexao = rusqlite::Connection::open(dir.path().join("loja.db")).unwrap();
        let mut stmt = conexao
            .prepare("SELECT id, nome, prazo, ativo FROM fornecedores ORDER BY id")
            .unwrap();
        stmt.query_map([], |linha| {
            Ok((
                linha.get::<_, i64>(0)?,
                linha.get::<_, String>(1)?,
                linha.get::<_, i64>(2)?,
                linha.get::<_, String>(3)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
    }

    #[test]
    fn a_escrita_atualiza_insere_e_remove_pela_chave() {
        let dir = banco_de_teste();
        let origem = origem_do_banco(&dir);
        let mut fonte = fonte("fornecedores", &origem, dir.path()).unwrap();
        // Ana ganha prazo, a linha do Beto sai da grade e entra uma terceira.
        fonte.linhas[0][2] = aether_core::DataValue::Inteiro(7);
        fonte.linhas.remove(1);
        fonte.push_bruto(&["3", "Carla", "2", "true"]);

        let gravacao = gravar(&origem, &fonte, dir.path()).unwrap();
        assert_eq!(
            gravacao,
            Gravacao {
                tabela: "fornecedores".into(),
                atualizadas: 1,
                inseridas: 1,
                removidas: 1,
            }
        );
        assert_eq!(
            linhas_da_tabela(&dir),
            vec![
                (1, "Ana".into(), 7, "true".into()),
                (3, "Carla".into(), 2, "true".into()),
            ]
        );
    }

    #[test]
    fn o_ensaio_conta_o_que_a_escrita_faria_sem_tocar_no_banco() {
        let dir = banco_de_teste();
        let origem = origem_do_banco(&dir);
        let mut fonte = fonte("fornecedores", &origem, dir.path()).unwrap();
        fonte.linhas[0][2] = aether_core::DataValue::Inteiro(99);
        fonte.linhas.remove(1);

        let plano = ensaiar(&origem, &fonte, dir.path()).unwrap();
        assert_eq!(
            plano,
            Gravacao {
                tabela: "fornecedores".into(),
                atualizadas: 1,
                inseridas: 0,
                removidas: 1,
            }
        );
        // O banco continua como estava: ensaiar abre somente leitura.
        assert_eq!(linhas_da_tabela(&dir)[0].2, 5);
        assert_eq!(linhas_da_tabela(&dir).len(), 2);
    }

    #[test]
    fn a_escrita_recusa_o_que_nao_e_tabela_inteira() {
        let dir = banco_de_teste();
        let arquivo = dir.path().join("loja.db");
        let fonte = fonte("fornecedores", &origem_do_banco(&dir), dir.path()).unwrap();

        // SELECT com filtro: a fonte é um recorte, e reconciliar o recorte apagaria o
        // que o WHERE escondeu.
        let consulta = format!(
            "sqlite:{}#SELECT * FROM fornecedores WHERE id > 1",
            arquivo.display()
        );
        let erro = gravar(&consulta, &fonte, dir.path()).unwrap_err();
        assert!(erro.contains("consulta"), "{erro}");

        let csv = dir.path().join("tabela.csv");
        std::fs::write(&csv, "id,nome\n1,Ana\n").unwrap();
        let erro = gravar(&format!("csv:{}", csv.display()), &fonte, dir.path()).unwrap_err();
        assert!(erro.contains("só sqlite"), "{erro}");

        let erro = gravar("https://servidor/fornecedores", &fonte, dir.path()).unwrap_err();
        assert!(erro.contains("só sqlite"), "{erro}");

        // O odbc lê o banco de fora, mas a recusa vem antes de qualquer driver: vale
        // em qualquer plataforma e não toca no mundo externo.
        let erro = gravar("odbc:DSN_LOJA#fornecedores", &fonte, dir.path()).unwrap_err();
        assert!(erro.contains("só sqlite"), "{erro}");
        assert_eq!(linhas_da_tabela(&dir).len(), 2);
    }

    #[test]
    fn a_escrita_recusa_tabela_sem_chave_e_com_chave_composta() {
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join("loja.db");
        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        conexao
            .execute_batch(
                "CREATE TABLE sem_chave (id INTEGER, nome TEXT);
                 CREATE TABLE composta (a INTEGER, b INTEGER, corpo TEXT, PRIMARY KEY (a, b));
                 INSERT INTO sem_chave VALUES (1,'Ana');
                 INSERT INTO composta VALUES (1,2,'x');",
            )
            .unwrap();
        drop(conexao);

        let sem_chave = format!("sqlite:{}#sem_chave", arquivo.display());
        let dados = fonte("sem_chave", &sem_chave, dir.path()).unwrap();
        let erro = gravar(&sem_chave, &dados, dir.path()).unwrap_err();
        assert!(erro.contains("não tem chave primária"), "{erro}");

        let composta = format!("sqlite:{}#composta", arquivo.display());
        let dados = fonte("composta", &composta, dir.path()).unwrap();
        let erro = gravar(&composta, &dados, dir.path()).unwrap_err();
        assert!(erro.contains("chave composta"), "{erro}");
    }

    #[test]
    fn a_escrita_recusa_coluna_e_chave_que_a_fonte_nao_tem() {
        let dir = banco_de_teste();
        let origem = origem_do_banco(&dir);

        // Campo que a tabela não tem.
        let mut dados = fonte("fornecedores", &origem, dir.path()).unwrap();
        dados.campos.push(aether_core::DataField {
            nome: "saldo".into(),
            tipo: aether_core::FieldType::Decimal,
        });
        for linha in &mut dados.linhas {
            linha.push(aether_core::DataValue::Vazio);
        }
        let erro = gravar(&origem, &dados, dir.path()).unwrap_err();
        assert!(erro.contains("saldo"), "{erro}");

        // A chave fora da fonte: sem ela não há o que reconciliar.
        let mut dados = fonte("fornecedores", &origem, dir.path()).unwrap();
        dados.campos.remove(0);
        for linha in &mut dados.linhas {
            linha.remove(0);
        }
        let erro = gravar(&origem, &dados, dir.path()).unwrap_err();
        assert!(erro.contains("chave"), "{erro}");
        assert_eq!(linhas_da_tabela(&dir).len(), 2);
    }

    #[test]
    fn a_linha_sem_chave_recusa_em_vez_de_apagar_a_tabela() {
        let dir = banco_de_teste();
        let origem = origem_do_banco(&dir);
        let mut fonte = fonte("fornecedores", &origem, dir.path()).unwrap();
        fonte.linhas[0][0] = aether_core::DataValue::Vazio;

        let erro = gravar(&origem, &fonte, dir.path()).unwrap_err();
        assert!(erro.contains("chave"), "{erro}");
        assert_eq!(linhas_da_tabela(&dir).len(), 2);
    }

    #[test]
    fn o_valor_com_aspas_e_ponto_e_vira_dado_e_nao_sql() {
        let dir = banco_de_teste();
        let origem = origem_do_banco(&dir);
        let mut fonte = fonte("fornecedores", &origem, dir.path()).unwrap();
        fonte.linhas[0][1] =
            aether_core::DataValue::Texto("O'Brien'; DROP TABLE fornecedores; --".into());

        gravar(&origem, &fonte, dir.path()).unwrap();
        assert_eq!(
            linhas_da_tabela(&dir)[0].1,
            "O'Brien'; DROP TABLE fornecedores; --"
        );
    }

    #[test]
    fn a_chave_casa_com_o_valor_guardado_de_outro_jeito() {
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join("notas.db");
        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        // `codigo` é TEXT na tabela: a fonte lê "1"/"2" e chuta inteiro, e a chave
        // precisa casar mesmo assim — senão toda linha viraria insert.
        conexao
            .execute_batch(
                "CREATE TABLE notas (codigo TEXT PRIMARY KEY, corpo TEXT);
                 INSERT INTO notas VALUES ('1','primeira'),('2','segunda');",
            )
            .unwrap();
        drop(conexao);
        let origem = format!("sqlite:{}#notas", arquivo.display());
        let mut fonte = fonte("notas", &origem, dir.path()).unwrap();
        assert_eq!(fonte.campos[0].tipo, aether_core::FieldType::Inteiro);
        fonte.linhas[0][1] = aether_core::DataValue::Texto("editada".into());

        let gravacao = gravar(&origem, &fonte, dir.path()).unwrap();
        assert_eq!(gravacao.atualizadas, 1, "só a linha editada é escrita");
        assert_eq!(gravacao.inseridas, 0);
        assert_eq!(gravacao.removidas, 0);

        let conexao = rusqlite::Connection::open(&arquivo).unwrap();
        let mut stmt = conexao
            .prepare("SELECT corpo FROM notas ORDER BY codigo")
            .unwrap();
        let corpos = stmt
            .query_map([], |linha| linha.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(corpos, vec!["editada".to_string(), "segunda".to_string()]);
    }

    /// O conector chega de verdade ao gerenciador de ODBC: um DSN que não está
    /// cadastrado tem que voltar como recusa em português nomeando a conexão — não
    /// como pânico, não como silêncio, não como "deu errado".
    #[cfg(windows)]
    #[test]
    fn o_odbc_recusa_o_dsn_ausente_nomeando_a_conexao() {
        let dir = tempfile::tempdir().unwrap();
        let erro = fonte(
            "pedidos",
            "odbc:DSN_AETHER_QUE_NAO_EXISTE#pedidos",
            dir.path(),
        )
        .unwrap_err();
        assert!(
            erro.contains("não conectei em «DSN_AETHER_QUE_NAO_EXISTE»"),
            "{erro}"
        );
        // A recusa passou a dizer a largura e o que este processo vê: é o que explica
        // "instalei o driver e o IDE não acha", que a mensagem do gerenciador não explica.
        assert!(erro.contains("este processo é de"), "{erro}");
        assert!(erro.contains("sem `Driver=` na conexão"), "{erro}");
    }

    /// A conexão já veio de `expandido()`, então um `PWD=%SENHA%` chega ao driver com a
    /// senha de verdade dentro. A recusa não pode ecoar a conexão: o painel do IDE e a
    /// barra de status não são lugar de segredo.
    #[cfg(windows)]
    #[test]
    fn a_recusa_do_odbc_nao_ecoa_a_senha_expandida() {
        unsafe { std::env::set_var("AETHER_TESTE_SENHA_ODBC", "segredo") };
        let dir = tempfile::tempdir().unwrap();
        let erro = fonte(
            "pedidos",
            "odbc:DSN_AETHER_QUE_NAO_EXISTE;PWD=%AETHER_TESTE_SENHA_ODBC%#pedidos",
            dir.path(),
        )
        .unwrap_err();
        assert!(!erro.contains("segredo"), "vazou a senha na recusa: {erro}");
        // Sem parâmetro dizível, a recusa cai no nome da fonte — que o autor já sabia.
        assert!(erro.contains("não conectei em «pedidos»"), "{erro}");
        assert!(erro.contains("este processo é de"), "{erro}");
    }

    /// O nome do driver sai da conexão sem levar o resto: a chave é case-insensitive, o
    /// valor pode ter espaço, parêntese e ponto, e `Driver=` vazio não é pedido.
    #[cfg(windows)]
    #[test]
    fn o_driver_pedido_soi_so_o_driver() {
        assert_eq!(
            driver_pedido("Driver={SQL Server};Server=localhost;Database=loja"),
            Some("SQL Server".to_string())
        );
        assert_eq!(
            driver_pedido("driver=Microsoft Access Driver (*.mdb);Dbq=dados/loja.mdb"),
            Some("Microsoft Access Driver (*.mdb)".to_string())
        );
        // Sem chave `Driver=` não há pedido: o que se tem é um DSN ou uma string sem driver.
        assert_eq!(driver_pedido("DSN_LOJA"), None);
        assert_eq!(driver_pedido("DSN_LOJA;PWD=x"), None);
        assert_eq!(driver_pedido("Driver=;Server=x"), None);
    }

    /// O que da conexão pode ser dito em voz alta. A string já veio expandida, então a
    /// regra é dura: com parâmetro, só o driver; sem parâmetro, o DSN.
    #[cfg(windows)]
    #[test]
    fn o_dizivel_da_conexao_deixa_a_senha_fora() {
        assert_eq!(
            nome_dizivel("Driver={SQL Server};Server=localhost;PWD=segredo"),
            Some("SQL Server".to_string())
        );
        // Com parâmetro e sem driver, nada da conexão é dizível: o DSN mora junto do `PWD=`.
        assert_eq!(nome_dizivel("DSN_LOJA;PWD=segredo"), None);
        assert_eq!(nome_dizivel("DSN_LOJA"), Some("DSN_LOJA".to_string()));
        assert_eq!(nome_dizivel(""), None);
        for conexao in [
            "Driver={SQL Server};PWD=segredo",
            "DSN_LOJA;PWD=segredo;UID=dbo",
            "DSN_LOJA;Password=segredo",
        ] {
            assert!(
                !nome_dizivel(conexao).is_some_and(|dizivel| dizivel.contains("segredo")),
                "{conexao}"
            );
        }
    }

    /// O veredicto sobre o driver pedido nas três situações que importam: ele está
    /// visível, está escondido na outra largura, ou não está instalado em nenhuma.
    #[cfg(windows)]
    #[test]
    fn o_veredicto_diz_onde_o_driver_esta() {
        let visiveis = vec!["SQL Server".to_string()];
        let escondidos = vec!["Microsoft Access Driver (*.mdb)".to_string()];

        let texto = veredicto("64 bits", Some("SQL Server"), &visiveis, &escondidos);
        assert!(
            texto.contains("está entre os que este processo vê"),
            "{texto}"
        );

        // O caso que motivou a fase: instalado, mas na largura errada, e invisível por isso.
        let texto = veredicto(
            "64 bits",
            Some("Microsoft Access Driver (*.mdb)"),
            &visiveis,
            &escondidos,
        );
        assert!(
            texto.contains("está instalado, mas na largura de 32 bits"),
            "{texto}"
        );
        assert!(texto.contains(r"SysWOW64\odbcad32.exe"), "{texto}");

        let texto = veredicto("64 bits", Some("Oracle odbc"), &visiveis, &escondidos);
        assert!(texto.contains("não está instalado"), "{texto}");

        // Sem `Driver=` o que se pede é um DSN, e um DSN não é driver.
        let texto = veredicto("64 bits", None, &visiveis, &escondidos);
        assert!(texto.contains("sem `Driver=`"), "{texto}");
        assert!(texto.contains("64 bits"), "{texto}");
    }

    /// A frase inteira diz as duas larguras. A derivação de "a outra" é lógica sobre o
    /// parâmetro, não `cfg` — por isso um processo de 32 bits se prova passando "32 bits".
    #[cfg(windows)]
    #[test]
    fn a_frase_do_diagnostico_diz_as_duas_larguras() {
        let visiveis = vec!["SQL Server".to_string()];
        let escondidos = vec![
            "Microsoft Access Driver (*.mdb)".to_string(),
            "Microsoft Excel Driver (*.xls)".to_string(),
        ];
        let texto = diagnostico(
            "64 bits",
            Some("Microsoft Access Driver (*.mdb)"),
            &visiveis,
            &escondidos,
        );
        assert!(
            texto.contains("este processo é de 64 bits e vê 1 driver: SQL Server"),
            "{texto}"
        );
        assert!(
            texto.contains("na largura de 32 bits há 2 drivers instalados"),
            "{texto}"
        );
        assert!(texto.contains("Microsoft Excel Driver (*.xls)"), "{texto}");

        // Um processo de 32 bits fala ao contrário: a outra largura é a de 64 e o painel
        // dela é o System32.
        let de32 = vec!["Microsoft Text Driver (*.txt; *.csv)".to_string()];
        let de64 = vec!["SQL Server".to_string()];
        let texto = diagnostico("32 bits", Some("SQL Server"), &de32, &de64);
        assert!(
            texto.contains(
                "este processo é de 32 bits e vê 1 driver: Microsoft Text Driver (*.txt; *.csv)"
            ),
            "{texto}"
        );
        assert!(
            texto.contains("na largura de 64 bits há 1 driver instalado: SQL Server"),
            "{texto}"
        );
        assert!(texto.contains(r"System32\odbcad32.exe"), "{texto}");
    }

    /// Dezessete drivers não cabem num aviso, e um aviso que ninguém lê não resolve nada:
    /// a lista corta com contagem do que sobrou.
    #[cfg(windows)]
    #[test]
    fn a_lista_longa_corta_com_contagem() {
        let nomes: Vec<String> = (1..=17).map(|i| format!("Driver {i}")).collect();
        let texto = enumera(&nomes, 6);
        assert!(
            texto.starts_with("Driver 1, Driver 2, Driver 3, Driver 4, Driver 5, Driver 6"),
            "{texto}"
        );
        assert!(texto.ends_with("… e mais 11"), "{texto}");
        assert_eq!(enumera(&[], 6), "nenhum");
        assert_eq!(enumera(&["um".to_string()], 6), "um");
    }

    /// O diagnóstico com as listas de verdade desta máquina. As contagens não são
    /// afirmadas — o que se afirma é a coerência entre a lista e a frase, que é o que uma
    /// mutação quebra, e as duas listas ficam impressas para quem lê o teste ver o real.
    #[cfg(windows)]
    #[test]
    fn o_diagnostico_usa_as_listas_de_verdade() {
        let visiveis = drivers_visiveis();
        let escondidos = drivers_da_outra_largura();
        eprintln!("visíveis neste processo ({}): {visiveis:?}", visiveis.len());
        eprintln!("na outra largura ({}): {escondidos:?}", escondidos.len());
        assert!(
            !visiveis.is_empty(),
            "o gerenciador de ODBC não viu nenhum driver — sem lista não há diagnóstico"
        );
        let texto = diagnostico(
            largura(),
            Some(visiveis[0].as_str()),
            &visiveis,
            &escondidos,
        );
        assert!(
            texto.contains("está entre os que este processo vê"),
            "{texto}"
        );
        if let Some(escondido) = escondidos.first() {
            let texto = diagnostico(largura(), Some(escondido.as_str()), &visiveis, &escondidos);
            assert!(
                texto.contains("está instalado, mas na largura de"),
                "{texto}"
            );
        }
    }

    /// Leitura de verdade por um driver de arquivo do Windows. Só compila no build de
    /// 32 bits: o gerenciador só mostra driver da mesma largura do processo, e o IDE é
    /// 64 bits — no build normal não há driver de arquivo que alcance um CSV.
    #[cfg(all(windows, target_pointer_width = "32"))]
    #[test]
    fn o_odbc_le_o_arquivo_que_o_driver_texto_traz() {
        let ambiente = odbc_api::environment().unwrap();
        let drivers = ambiente.drivers().unwrap();
        let Some(texto) = drivers.iter().find(|d| {
            let baixo = d.description.to_lowercase();
            baixo.contains("text") || baixo.contains("texto")
        }) else {
            eprintln!("sem driver texto visível num processo de 32 bits — nada a provar");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pedidos.csv"), "id,nome\n1,Ana\n2,Beto\n").unwrap();
        std::fs::write(dir.path().join("vazios.csv"), "id,obs\n1,\n").unwrap();
        let conexao = format!(
            "Driver={{{}}};Dbq={};DefaultDir={};Extensions=csv",
            texto.description,
            dir.path().display(),
            dir.path().display()
        );
        // O driver de arquivo chama a tabela pelo nome do arquivo, extensão incluída.
        let dados = fonte(
            "pedidos",
            &format!("odbc:{conexao}#pedidos.csv"),
            dir.path(),
        )
        .unwrap();
        assert_eq!(
            dados.linhas,
            vec![
                vec![DataValue::Inteiro(1), DataValue::Texto("Ana".into())],
                vec![DataValue::Inteiro(2), DataValue::Texto("Beto".into())],
            ]
        );
        // A célula vazia do arquivo não vira a string "None": é célula vazia.
        let vazios = fonte("vazios", &format!("odbc:{conexao}#vazios.csv"), dir.path()).unwrap();
        assert_eq!(vazios.linhas[0][1], DataValue::Vazio);
        // Célula acima do teto para a leitura em vez de entregar dado cortado.
        std::fs::write(
            dir.path().join("grandes.csv"),
            format!("id,corpo\n1,{}\n", "x".repeat(ODBC_TETO_CELULA + 500)),
        )
        .unwrap();
        let erro = fonte(
            "grandes",
            &format!("odbc:{conexao}#grandes.csv"),
            dir.path(),
        )
        .unwrap_err();
        assert!(erro.contains("passou de"), "{erro}");
    }

    // ─── A escrita de volta em REST ─────────────────────────────────────────
    //
    // O servidor daqui é sempre um `TcpListener` na porta que o sistema der: nenhuma prova
    // desta fase fala com endereço de verdade.

    fn registro(pares: &[(&str, DataValue)]) -> Vec<(String, DataValue)> {
        pares
            .iter()
            .map(|(c, v)| (c.to_string(), v.clone()))
            .collect()
    }

    fn operacao(texto: &str) -> Operacao {
        Operacao::analisar(texto)
            .unwrap_or_else(|e| panic!("«{texto}»: {e}"))
            .expect("operação")
    }

    /// Servidor que grava o pedido inteiro — linha, cabeçalhos e corpo. A escrita só é
    /// provada de verdade quando dá para ler o que saiu da máquina.
    fn servidor_escrita(
        corpo: &'static str,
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
            for conexão in escala.incoming() {
                let Ok(mut conexão) = conexão else { break };
                let texto = ler_pedido_com_corpo(&mut conexão);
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

    /// Cabeçalho + o corpo que o `Content-Length` promete, com prazo de leitura: sem prazo,
    /// um cliente que não fecha a conexão deixaria o teste pendurado.
    fn ler_pedido_com_corpo(conexão: &mut std::net::TcpStream) -> String {
        let _ = conexão.set_read_timeout(Some(Duration::from_secs(5)));
        let mut tamponamento = [0u8; 1024];
        let mut bruto: Vec<u8> = Vec::new();
        let mut corte = None;
        let mut prometido = 0usize;
        while bruto.len() < 64 * 1024 {
            match conexão.read(&mut tamponamento) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    bruto.extend_from_slice(&tamponamento[..n]);
                    if corte.is_none() {
                        corte = bruto.windows(4).position(|w| w == b"\r\n\r\n");
                        if let Some(corte) = corte {
                            let cabecalho = String::from_utf8_lossy(&bruto[..corte]).into_owned();
                            prometido = cabecalho
                                .lines()
                                .find_map(|linha| {
                                    let (nome, valor) = linha.split_once(':')?;
                                    nome.trim()
                                        .eq_ignore_ascii_case("content-length")
                                        .then(|| valor.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                        }
                    }
                    let Some(corte) = corte else { continue };
                    if bruto.len() >= corte + 4 + prometido {
                        break;
                    }
                }
            }
        }
        String::from_utf8_lossy(&bruto).into_owned()
    }

    /// A prévia é o que o IDE mostra antes do aperto: o endereço como o autor o escreveu, o
    /// corpo que a linha forma, e o nome dos cabeçalhos — nunca o segredo deles.
    #[test]
    fn a_preve_mostra_o_pedido_sem_tocar_na_rede() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        unsafe { std::env::set_var("AETHER_TESTE_CANAL", "ide") };
        let (url, pedidos) = servidor_escrita("{}", 200);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%; X-Canal: ide}}");
        let op = operacao(&format!("PUT {url}/{{id}}?canal=%AETHER_TESTE_CANAL%"));
        let linha = registro(&[
            ("id", DataValue::Inteiro(7)),
            ("cliente", DataValue::texto("Ana")),
            ("nota", DataValue::Vazio),
        ]);

        let previa = prever(&op, &origem, &linha).unwrap();
        assert_eq!(previa.verbo, "PUT");
        assert_eq!(
            previa.url,
            format!("{url}/7?canal=%AETHER_TESTE_CANAL%"),
            "a tela mostra o endereço do autor, com a variável por expandir"
        );
        assert_eq!(
            previa.corpo.as_deref(),
            Some("{\"id\":7,\"cliente\":\"Ana\"}"),
            "célula vazia fica de fora do corpo"
        );
        assert_eq!(previa.cabecalhos, ["Authorization", "X-Canal"]);
        assert!(
            !format!("{previa:?}").contains("segredo-que-nao-entra"),
            "a prévia não escreve o token na tela: {previa:?}"
        );
        assert!(
            pedidos.lock().unwrap().is_empty(),
            "olhar a prévia não manda nada"
        );
    }

    /// O aperto: verbo, caminho com a variável expandida, corpo sem as células vazias e o
    /// acesso herdado da origem — tudo junto no que o servidor recebeu.
    #[test]
    fn a_escrita_manda_a_linha_pela_operacao_declarada() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        unsafe { std::env::set_var("AETHER_TESTE_CANAL", "ide") };
        let (url, pedidos) = servidor_escrita("{\"id\":9}", 201);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%}}");
        let op = operacao(&format!("POST {url}?canal=%AETHER_TESTE_CANAL%"));
        let linha = registro(&[
            ("cliente", DataValue::texto("Ana")),
            ("itens", DataValue::Inteiro(2)),
            ("total", DataValue::Decimal(12.5)),
            ("pago", DataValue::logico(false)),
            ("nota", DataValue::Vazio),
        ]);

        let envio = enviar(&op, &origem, &linha).unwrap();
        assert_eq!(envio.codigo, 201);
        assert_eq!(envio.verbo, "POST");
        assert_eq!(envio.corpo, Some(serde_json::json!({ "id": 9 })));
        assert!(envio.resumo().contains("201"), "{}", envio.resumo());
        assert!(envio.resumo().contains("{\"id\":9}"), "{}", envio.resumo());

        let eco = pedidos.lock().unwrap().join("|");
        assert!(
            eco.starts_with("POST /pedidos?canal=ide HTTP/1.1"),
            "a linha de pedido: {eco}"
        );
        assert!(eco.contains("Content-Type: application/json"), "{eco}");
        assert!(
            eco.contains("\"cliente\":\"Ana\",\"itens\":2,\"total\":12.5,\"pago\":false"),
            "o corpo é a linha nos tipos dela: {eco}"
        );
        assert!(!eco.contains("\"nota\""), "{eco}");
        assert!(
            eco.contains("Authorization: Bearer segredo-que-nao-entra-no-manifesto"),
            "o acesso vem da origem: {eco}"
        );
    }

    /// Apagar é o verbo que não tem o que mandar: o caminho diz qual linha é.
    #[test]
    fn apagar_manda_s_o_endereco() {
        let (url, pedidos) = servidor_escrita("", 204);
        let op = operacao(&format!("DELETE {url}/{{id}}"));
        let linha = registro(&[
            ("id", DataValue::Inteiro(7)),
            ("cliente", DataValue::texto("Ana")),
        ]);

        assert_eq!(prever(&op, &url, &linha).unwrap().corpo, None);
        let envio = enviar(&op, &url, &linha).unwrap();
        assert_eq!(envio.codigo, 204);
        assert_eq!(envio.corpo, None, "204 não devolve JSON");
        assert!(envio.resumo().contains("sem corpo"), "{}", envio.resumo());

        let eco = pedidos.lock().unwrap().join("|");
        assert!(eco.starts_with("DELETE /pedidos/7 HTTP/1.1"), "{eco}");
        assert!(!eco.contains("application/json"), "{eco}");
    }

    /// A API recusou: o aperto diz o código e o motivo que ela deu, no endereço como o autor
    /// o escreveu — o valor da variável não vai para a mensagem.
    #[test]
    fn a_recusa_da_api_vem_com_codigo_e_motivo() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        unsafe { std::env::set_var("AETHER_TESTE_CANAL", "ide") };
        let (url, _) = servidor_escrita("{\"erro\":\"campo obrigatório\"}", 422);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%}}");
        let op = operacao(&format!("PUT {url}/{{id}}?canal=%AETHER_TESTE_CANAL%"));
        let linha = registro(&[("id", DataValue::Inteiro(7))]);

        let erro = enviar(&op, &origem, &linha).unwrap_err();
        assert!(erro.contains("422"), "{erro}");
        assert!(erro.contains("campo obrigatório"), "{erro}");
        assert!(erro.contains("%AETHER_TESTE_CANAL%"), "{erro}");
        assert!(!erro.contains("canal=ide"), "{erro}");
        assert!(!erro.contains("segredo-que-nao-entra"), "{erro}");
    }

    /// O acesso é da origem. Mandar a linha para outro servidor levaria o token dela junto,
    /// então a escrita recusa antes de conectar — e a prévia recusa junto, para o IDE não
    /// prometer o que o aperto não faz.
    #[test]
    fn a_escrita_nao_sai_da_casa_da_origem() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        let (url, pedidos) = servidor_escrita("{}", 200);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%}}");
        let linha = registro(&[("id", DataValue::Inteiro(7))]);

        for casa in [
            "PUT https://api.de-fora.test/pedidos/{id}",
            "PUT http://127.0.0.1:1/pedidos/{id}",
            "PUT http://localhost/pedidos/{id}",
        ] {
            let op = Operacao::analisar(casa).unwrap().expect("operação");
            let erro = enviar(&op, &origem, &linha).unwrap_err();
            assert!(erro.contains("outra casa"), "{casa} → {erro}");
            assert!(
                prever(&op, &origem, &linha).is_err(),
                "{casa} passou na prévia?"
            );
        }
        assert!(
            pedidos.lock().unwrap().is_empty(),
            "recusou antes de conectar"
        );
        // Mesmo servidor, outro caminho, continua sendo a casa da origem.
        let outro = format!("PUT {url}/chefes/{{id}}");
        let op = Operacao::analisar(&outro).unwrap().expect("operação");
        prever(&op, &origem, &linha).unwrap();
    }

    /// Sem a variável não há para onde mandar: o Aether não manda URL pela metade.
    #[test]
    fn variavel_que_nao_existe_recusa_antes_de_mandar() {
        let (url, pedidos) = servidor_escrita("{}", 200);
        let op = operacao(&format!("PUT {url}/{{id}}?canal=%AETHER_TESTE_AUSENTE%"));
        let linha = registro(&[("id", DataValue::Inteiro(7))]);
        let erro = enviar(&op, &url, &linha).unwrap_err();
        assert!(erro.contains("AETHER_TESTE_AUSENTE"), "{erro}");
        assert!(pedidos.lock().unwrap().is_empty());
    }

    /// A célula da grade nunca é lida como ambiente: valor com cara de `%VAR%` sai codificado
    /// no caminho, e o token do servidor não vai no lombo de quem digitou.
    #[test]
    fn celula_com_cara_de_variavel_nao_abre_o_servidor() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "segredo-que-nao-entra-no-manifesto") };
        let (url, pedidos) = servidor_escrita("{}", 200);
        let origem = format!("{url}{{Authorization: Bearer %AETHER_TESTE_TOKEN%}}");
        let op = operacao(&format!("PUT {url}/clientes/{{nome}}"));
        let linha = registro(&[("nome", DataValue::texto("%AETHER_TESTE_TOKEN%/Ana"))]);

        enviar(&op, &origem, &linha).unwrap();
        let eco = pedidos.lock().unwrap().join("|");
        assert!(
            eco.starts_with("PUT /pedidos/clientes/%25AETHER_TESTE_TOKEN%25%2FAna HTTP/1.1"),
            "{eco}"
        );
        assert!(
            eco.matches("segredo-que-nao-entra").count() == 1,
            "o token só uma vez, no cabeçalho: {eco}"
        );
    }

    #[test]
    fn origem_que_nao_e_rest_nao_tem_onde_escrever() {
        for origem in [
            "csv:dados/pedidos.csv",
            "sqlite:loja.db#pedidos",
            "odbc:DSN_LOJA#pedidos",
        ] {
            let op = operacao("PUT https://api.acme.test/pedidos/{id}");
            let linha = registro(&[("id", DataValue::Inteiro(1))]);
            let erro = prever(&op, origem, &linha).unwrap_err();
            assert!(erro.contains("não é REST"), "{origem} → {erro}");
        }
    }
}
