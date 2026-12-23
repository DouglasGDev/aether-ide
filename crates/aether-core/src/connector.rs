//! O conector declarado em `DataSource::origem` — o `TDatabase`/`TSQLQuery` do Delphi.
//!
//! Antes a origem era uma nota de exibição: dizer "dados/pedidos.csv" não fazia
//! nada. Aqui a mesma string vira um plano de leitura que o IDE executa na hora
//! de "Buscar linhas" e o app gerado executa ao abrir. O desenho continua
//! legível sem o conector: as linhas importadas moram no manifesto, então o app
//! funciona offline e o arquivo externo é a atualização.
//!
//! A gramática é curta de propósito — quatro fontes cobrem o que o autor de RPA
//! móvel usa no desktop:
//!
//! ```text
//! csv:<caminho>                      caminho termina em .csv; o prefixo é opcional
//! sqlite:<arquivo>#<tabela|SELECT>   leitura somente
//! odbc:<conexão>#<tabela|SELECT>     Access, SQL Server, Oracle, dBase… pelo driver
//! http://…[?<query>][#<caminho>][{<cabeçalhos>}]
//!                                    JSON: array de objetos ou {columns, rows}
//! ```
//!
//! No ODBC a `<conexão>` é o nome de um DSN ou a string de conexão inteira, e a
//! senha só entra como variável:
//!
//! ```text
//! odbc:Driver={SQL Server};Server=localhost;Database=loja;Trusted_Connection=yes#pedidos
//! odbc:DSN_LOJA#dbo.pedidos
//! odbc:Driver={Microsoft Access Driver (*.mdb)};Dbq=%BANCO_MDB%#pedidos
//! ```
//!
//! O ponto no nome da tabela é do ODBC só: `dbo.pedidos` é como o SQL Server se escreve
//! e `pedidos.csv` é o nome que o driver de arquivo dá à tabela. Quem fala o SQL é o
//! driver — o Aether garante que a consulta é leitura e que a senha é marcador.
//!
//! No REST, `#<caminho>` aponta o array dentro do corpo e `{Nome: valor; Outro: v}`
//! anexa cabeçalhos — é ali que mora a autenticação:
//!
//! ```text
//! https://api.acme.com/v1/pedidos?page=*P*#data.itens{Authorization: Bearer %MEU_TOKEN%}
//! ```
//!
//! `*P*` é a página (1, 2, 3… até a API devolver vazia) e `*N*` é o deslocamento
//! de linhas (0, 50, 100… somando o que já veio) — um endpoint por vez, o marcador
//! pode aparecer na URL e nos cabeçalhos.
//!
//! `%VAR%`/`${VAR}` são expandidos **na abertura**, nunca na gravação: o manifesto
//! guarda o texto com o marcador, então o segredo fica fora do projeto e o app
//! gerado continua funcionando na máquina de quem não tem o token.

use crate::{AetherError, DataSource};

/// Uma origem de dados que o runtime sabe abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conector {
    /// Arquivo CSV lido por `DataSource::from_csv`.
    Csv { caminho: String },
    /// Banco SQLite: nome de tabela ou um único `SELECT`.
    Sqlite { arquivo: String, consulta: String },
    /// Banco de fora, alcançado pelo gerenciador de ODBC do Windows: Access, SQL
    /// Server, Oracle, dBase, Paradox… A `<conexão>` é o nome de um DSN ou a
    /// string de conexão inteira; quem fala o SQL é o driver, não o Aether.
    Odbc { conexao: String, consulta: String },
    /// Serviço HTTP que devolve JSON.
    Http {
        url: String,
        /// Caminho pontado até o array, tipo `data.itens`. Sem ele, o corpo todo
        /// tem que ser o array.
        itens: Option<String>,
        /// Cabeçalhos da requisição — é aqui que entra `Authorization`.
        cabecalhos: Vec<Cabecalho>,
    },
}

/// Um cabeçalho HTTP declarado entre chaves na origem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cabecalho {
    pub nome: String,
    pub valor: String,
}

/// O marcador de página escrito na origem do REST.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marca {
    /// `*P*` — o número da página, começando em 1.
    Pagina,
    /// `*N*` — o deslocamento em linhas, começando em 0.
    Deslocamento,
}

/// `*P*` na query: a API quer número de página.
pub const MARCA_PAGINA: &str = "*P*";

/// `*N*` na query: a API quer deslocamento de linhas.
pub const MARCA_DESLOCAMENTO: &str = "*N*";

/// Cabeçalhos por origem. Mais que isso é config de servidor, não de fonte.
pub const LIMITE_CABECALHOS: usize = 16;

impl Conector {
    /// Nome curto para o botão e para o relatório.
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Csv { .. } => "CSV",
            Self::Sqlite { .. } => "SQLite",
            Self::Odbc { .. } => "ODBC",
            Self::Http { .. } => "REST",
        }
    }

    /// O que o autor vê no campo de origem: sempre a forma canônica com prefixo.
    /// Variável de ambiente continua escrita como `%VAR%` — expandir aqui entregaria
    /// o segredo para o manifesto.
    pub fn escrever(&self) -> String {
        match self {
            Self::Csv { caminho } => format!("csv:{caminho}"),
            Self::Sqlite { arquivo, consulta } => format!("sqlite:{arquivo}#{consulta}"),
            Self::Odbc { conexao, consulta } => format!("odbc:{conexao}#{consulta}"),
            Self::Http {
                url,
                itens,
                cabecalhos,
            } => {
                let mut saida = match itens {
                    Some(itens) if !itens.is_empty() => format!("{url}#{itens}"),
                    _ => url.clone(),
                };
                if !cabecalhos.is_empty() {
                    let bloco = cabecalhos
                        .iter()
                        .map(|c| format!("{}: {}", c.nome, c.valor))
                        .collect::<Vec<_>>()
                        .join("; ");
                    saida.push('{');
                    saida.push_str(&bloco);
                    saida.push('}');
                }
                saida
            }
        }
    }

    /// O marcador de página declarado, se houver. A API pode pedir a página na query
    /// ou num cabeçalho, então os dois lugares contam.
    pub fn pagina(&self) -> Option<Marca> {
        let Self::Http {
            url, cabecalhos, ..
        } = self
        else {
            return None;
        };
        let tem = |marcador: &str| {
            url.contains(marcador) || cabecalhos.iter().any(|c| c.valor.contains(marcador))
        };
        if tem(MARCA_PAGINA) {
            Some(Marca::Pagina)
        } else if tem(MARCA_DESLOCAMENTO) {
            Some(Marca::Deslocamento)
        } else {
            None
        }
    }

    /// Origem com o marcador trocado pelo valor desta busca — `*P*` vira 1, 2, 3…
    /// e `*N*` vira 0, 50, 100… O marcador também pode estar num cabeçalho, que
    /// algumas APIs usam no lugar da query.
    pub fn com_pagina(&self, valor: usize) -> Conector {
        let Self::Http {
            url,
            itens,
            cabecalhos,
        } = self
        else {
            return self.clone();
        };
        let troca = |texto: &str| {
            texto
                .replace(MARCA_PAGINA, &valor.to_string())
                .replace(MARCA_DESLOCAMENTO, &valor.to_string())
        };
        Self::Http {
            url: troca(url),
            itens: itens.clone(),
            cabecalhos: cabecalhos
                .iter()
                .map(|c| Cabecalho {
                    nome: c.nome.clone(),
                    valor: troca(&c.valor),
                })
                .collect(),
        }
    }

    /// O plano com `%VAR%`/`${VAR}` resolvidos do ambiente, revalidando o que só se
    /// vê depois da expansão: uma URL que ganha `@` do valor da variável continua
    /// sendo segredo na URL, e um valor com quebra de linha injetaria cabeçalho.
    pub fn expandido(&self) -> Result<Conector, AetherError> {
        fn aberto(c: &Cabecalho) -> Result<Cabecalho, AetherError> {
            let valor = expandir_variaveis(&c.valor)?;
            confere_valor(&c.nome, &valor)?;
            Ok(Cabecalho {
                nome: c.nome.clone(),
                valor,
            })
        }
        match self {
            Self::Csv { caminho } => Ok(Self::Csv {
                caminho: expandir_variaveis(caminho)?,
            }),
            Self::Sqlite { arquivo, consulta } => Ok(Self::Sqlite {
                arquivo: expandir_variaveis(arquivo)?,
                consulta: expandir_variaveis(consulta)?,
            }),
            Self::Odbc { conexao, consulta } => Ok(Self::Odbc {
                conexao: expandir_variaveis(conexao)?,
                consulta: expandir_variaveis(consulta)?,
            }),
            Self::Http {
                url,
                itens,
                cabecalhos,
            } => {
                let url = expandir_variaveis(url)?;
                if url.contains('@') {
                    return Err(invalido(
                        "não grave senha na URL do projeto — passe o token por variável de ambiente: ?token=%MEU_TOKEN%",
                    ));
                }
                let abertos = cabecalhos
                    .iter()
                    .map(aberto)
                    .collect::<Result<Vec<Cabecalho>, AetherError>>()?;
                Ok(Self::Http {
                    url,
                    itens: itens.clone(),
                    cabecalhos: abertos,
                })
            }
        }
    }

    /// Os cabeçalhos declarados, vazios fora do REST.
    pub fn cabecalhos(&self) -> &[Cabecalho] {
        match self {
            Self::Http { cabecalhos, .. } => cabecalhos,
            _ => &[],
        }
    }

    /// As variáveis de ambiente que a origem pede. O relatório e o painel usam para
    /// avisar qual falta antes de abrir: sem ela o app cai nas linhas do manifesto.
    pub fn variaveis(&self) -> Vec<String> {
        let partes = match self {
            Self::Csv { caminho } => vec![caminho.as_str()],
            Self::Sqlite { arquivo, consulta } => vec![arquivo.as_str(), consulta.as_str()],
            Self::Odbc { conexao, consulta } => vec![conexao.as_str(), consulta.as_str()],
            Self::Http {
                url, cabecalhos, ..
            } => {
                let mut v = vec![url.as_str()];
                v.extend(cabecalhos.iter().map(|c| c.valor.as_str()));
                v
            }
        };
        let mut saida = Vec::new();
        for parte in partes {
            for nome in variaveis_da_origem(parte) {
                if !saida.contains(&nome) {
                    saida.push(nome);
                }
            }
        }
        saida
    }

    /// A parte de arquivo, quando há arquivo. Serve para o aviso "sumiu do disco".
    pub fn arquivo(&self) -> Option<&str> {
        match self {
            Self::Csv { caminho } => Some(caminho),
            Self::Sqlite { arquivo, .. } => Some(arquivo),
            Self::Odbc { conexao, .. } => dbq_de(conexao),
            Self::Http { .. } => None,
        }
    }

    /// Origem reescrita para o app gerado, que o IDE escreve numa pasta dentro do
    /// projeto (`loja/loja_app`). O manifesto guarda o caminho que o autor vê
    /// (`csv:dados/pedidos.csv`); o código gerado precisa do `../` porque roda com a
    /// pasta do app como referência. Caminho absoluto e URL não mudam.
    pub fn para_o_app(&self) -> Conector {
        match self {
            Self::Csv { caminho } => Self::Csv {
                caminho: subir_um_nivel(caminho),
            },
            Self::Sqlite { arquivo, consulta } => Self::Sqlite {
                arquivo: subir_um_nivel(arquivo),
                consulta: consulta.clone(),
            },
            Self::Odbc { conexao, consulta } => Self::Odbc {
                conexao: dbq_subido(conexao),
                consulta: consulta.clone(),
            },
            outro => outro.clone(),
        }
    }

    /// Interpreta a string de origem. `Ok(None)` é nota de exibição — texto que não
    /// pretende ser conector, como a anotação que projetos antigos gravaram.
    /// Prefixo de conector (`csv:`/`sqlite:`/`http…`) malformado é erro, nunca
    /// `None`: silêncio aqui faria o autor jurar que o conector está ligado.
    /// Nenhum `%VAR%` é expandido aqui — quem abre chama `expandido`.
    pub fn analisar(origem: &str) -> Result<Option<Self>, AetherError> {
        let texto = origem.trim();
        if texto.is_empty() {
            return Ok(None);
        }
        // Bloco de cabeçalho só existe no REST; em nota de exibição as chaves são
        // texto do autor e não têm direito de virar erro.
        let (texto, cabecalhos) = if eh_http(texto) {
            separa_cabecalhes(texto)?
        } else {
            (texto, Vec::new())
        };
        if let Some(resto) = tira_prefixo(texto, "csv:") {
            let caminho = exigir(resto, "o conector csv pede o caminho do arquivo")?;
            return Ok(Some(Self::Csv { caminho }));
        }
        if let Some(resto) = tira_prefixo(texto, "sqlite:") {
            return Ok(Some(Self::sqlite(resto)?));
        }
        if let Some(resto) = tira_prefixo(texto, "odbc:") {
            return Ok(Some(Self::odbc(resto)?));
        }
        if eh_http(texto) {
            return Ok(Some(Self::http(texto, cabecalhos)?));
        }
        if texto.to_lowercase().ends_with(".csv") {
            return Ok(Some(Self::Csv {
                caminho: texto.to_string(),
            }));
        }
        Ok(None)
    }

    fn sqlite(resto: &str) -> Result<Self, AetherError> {
        let (arquivo, consulta) = match resto.split_once('#') {
            Some((arquivo, consulta)) => (arquivo, consulta),
            None => (resto, ""),
        };
        let arquivo = exigir(
            arquivo,
            "o conector sqlite pede o arquivo: sqlite:loja.db#pedidos",
        )?;
        if !fala_de_banco(&arquivo) {
            return Err(invalido(format!(
                "\"{arquivo}\" não parece um arquivo de banco — use sqlite:loja.db#pedidos"
            )));
        }
        let consulta = exigir(
            consulta,
            "o conector sqlite pede a tabela ou o SELECT depois de #",
        )?;
        let consulta = consulta.trim_end_matches(';').trim().to_string();
        if !eh_selecao(&consulta, eh_identificador) {
            return Err(invalido(format!(
                "a consulta \"{consulta}\" não é leitura — o sqlite aceita nome de tabela ou um SELECT"
            )));
        }
        Ok(Self::Sqlite { arquivo, consulta })
    }

    fn odbc(resto: &str) -> Result<Self, AetherError> {
        let (conexao, consulta) = match resto.split_once('#') {
            Some((conexao, consulta)) => (conexao, consulta),
            None => (resto, ""),
        };
        let conexao = exigir(
            conexao.trim(),
            "o conector odbc pede a conexão: odbc:Driver={SQL Server};Server=localhost;Database=loja#pedidos",
        )?;
        // O manifesto é lido por quem clona o projeto. Senha escrita aqui é segredo
        // vazado, pelo mesmo motivo de a URL do REST recusar `@`.
        if let Some(chave) = senha_literal(&conexao) {
            return Err(invalido(format!(
                "não grave senha na conexão do ODBC — use {chave}=%MINHA_SENHA% e guarde o valor no ambiente"
            )));
        }
        let consulta = exigir(
            consulta,
            "o conector odbc pede a tabela ou o SELECT depois de #",
        )?;
        let consulta = consulta.trim_end_matches(';').trim().to_string();
        if !eh_selecao(&consulta, eh_identificador_odbc) {
            return Err(invalido(format!(
                "a consulta \"{consulta}\" não é leitura — o odbc aceita nome de tabela ou um SELECT"
            )));
        }
        Ok(Self::Odbc {
            conexao: conexao.to_string(),
            consulta,
        })
    }

    fn http(texto: &str, cabecalhos: Vec<Cabecalho>) -> Result<Self, AetherError> {
        let (url, itens) = match texto.split_once('#') {
            Some((url, itens)) => (url, Some(itens.trim().to_string())),
            None => (texto, None),
        };
        if !eh_http(url) {
            return Err(invalido(
                "a URL do conector REST precisa começar com http:// ou https://",
            ));
        }
        if url.contains('@') {
            return Err(invalido(
                "não grave senha na URL do projeto — passe o token por variável de ambiente: ?token=%MEU_TOKEN%",
            ));
        }
        if url.chars().any(|c| c == ' ' || c == '\t') {
            return Err(invalido("a URL do conector REST não pode ter espaço"));
        }
        if sem_variaveis(url).contains(['{', '}']) {
            return Err(invalido(
                "o bloco de cabeçalhos {Nome: valor} vem no fim da origem, depois do #caminho",
            ));
        }
        confere_marcas(url, &cabecalhos)?;
        if let Some(itens) = &itens
            && !itens.is_empty()
            && !itens.split('.').all(eh_identificador)
        {
            return Err(invalido(format!(
                "\"{itens}\" não é um caminho de JSON — use pontos entre nomes, tipo data.itens"
            )));
        }
        Ok(Self::Http {
            url: url.to_string(),
            itens: itens.filter(|i| !i.is_empty()),
            cabecalhos,
        })
    }
}

/// O conector declarado pela fonte, ou `None` quando a origem é só uma nota.
impl DataSource {
    pub fn conector(&self) -> Result<Option<Conector>, AetherError> {
        Conector::analisar(self.origem.as_deref().unwrap_or(""))
    }

    /// Fixa um conector como origem, na forma canônica que o campo mostra.
    pub fn com_conector(mut self, conector: &Conector) -> Self {
        self.origem = Some(conector.escrever());
        self
    }

    /// `true` quando a origem existe mas não é um conector que sabemos abrir.
    pub fn origem_e_nota(&self) -> bool {
        match self.conector() {
            Ok(None) => self.origem.is_some(),
            _ => false,
        }
    }
}

fn invalido(mensagem: impl Into<String>) -> AetherError {
    AetherError::InvalidDocument(mensagem.into())
}

fn exigir(resto: &str, mensagem: &str) -> Result<String, AetherError> {
    let limpo = resto.trim();
    if limpo.is_empty() {
        Err(invalido(mensagem))
    } else {
        Ok(limpo.to_string())
    }
}

/// Prefixo sem diferenciar maiúscula, e sem fatiar meio caractere UTF-8.
fn tira_prefixo<'a>(texto: &'a str, prefixo: &str) -> Option<&'a str> {
    let cabeca = texto.get(..prefixo.len())?;
    if cabeca.eq_ignore_ascii_case(prefixo) {
        texto.get(prefixo.len()..)
    } else {
        None
    }
}

fn eh_http(texto: &str) -> bool {
    tira_prefixo(texto, "http://").is_some() || tira_prefixo(texto, "https://").is_some()
}

/// Tira o `{Nome: valor; …}` do fim da origem REST. Fora do REST isto nem é
/// chamado: nota de exibição com chaves continua inofensiva.
fn separa_cabecalhes(texto: &str) -> Result<(&str, Vec<Cabecalho>), AetherError> {
    // `${VAR}` também termina em `}`, então a busca é no texto com as variáveis
    // mascaradas — os índices batem com o original e a origem continua intacta.
    let mapa = sem_variaveis(texto);
    if !mapa.ends_with('}') {
        return Ok((texto, Vec::new()));
    }
    let Some(inicio) = mapa[..mapa.len() - 1].rfind('{') else {
        return Ok((texto, Vec::new()));
    };
    if mapa[..inicio].contains(['{', '}']) {
        return Err(invalido(
            "há um só bloco de cabeçalhos e ele vem no fim da origem",
        ));
    }
    Ok((
        texto.split_at(inicio).0,
        cabecalhes_do_bloco(&texto[inicio + 1..texto.len() - 1])?,
    ))
}

/// Troca cada `${VAR}` por letras do mesmo tamanho, preservando os índices de bytes.
/// Serve para procurar chaves de bloco sem confundir com variável de ambiente.
fn sem_variaveis(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(pos) = resto.find("${") {
        saida.push_str(&resto[..pos]);
        match resto[pos + 2..].find('}') {
            Some(fim) => {
                let ate = pos + 2 + fim + 1;
                saida.push_str(&"x".repeat(ate));
                resto = &resto[ate..];
            }
            None => {
                saida.push_str(&resto[pos..]);
                resto = "";
            }
        }
    }
    saida.push_str(resto);
    saida
}

fn cabecalhes_do_bloco(bloco: &str) -> Result<Vec<Cabecalho>, AetherError> {
    let mut saida = Vec::new();
    for par in bloco.split(';') {
        let par = par.trim();
        if par.is_empty() {
            continue;
        }
        let Some((nome, valor)) = par.split_once(':') else {
            return Err(invalido(format!(
                "\"{par}\" não é um cabeçalho — escreva Nome: valor, tipo Authorization: Bearer %TOKEN%"
            )));
        };
        let nome = nome.trim();
        if !eh_nome_de_cabecalho(nome) {
            return Err(invalido(format!(
                "\"{nome}\" não é nome de cabeçalho — use letras, número, hífen ou sublinhado"
            )));
        }
        let valor = valor.trim();
        if valor.is_empty() {
            return Err(invalido(format!("o cabeçalho \"{nome}\" está sem valor")));
        }
        confere_valor(nome, valor)?;
        if saida.len() >= LIMITE_CABECALHOS {
            return Err(invalido(format!(
                "só {LIMITE_CABECALHOS} cabeçalhos por origem — {} estava sobrando",
                nome
            )));
        }
        if saida
            .iter()
            .any(|c: &Cabecalho| c.nome.eq_ignore_ascii_case(nome))
        {
            return Err(invalido(format!(
                "o cabeçalho \"{nome}\" aparece duas vezes na origem"
            )));
        }
        saida.push(Cabecalho {
            nome: nome.to_string(),
            valor: valor.to_string(),
        });
    }
    if saida.is_empty() {
        return Err(invalido(
            "o bloco {…} da origem está vazio — escreva Authorization: Bearer %TOKEN%",
        ));
    }
    Ok(saida)
}

fn eh_nome_de_cabecalho(nome: &str) -> bool {
    let mut caracteres = nome.chars();
    match caracteres.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    nome.len() <= 64
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// O valor vai para a linha de requisição: quebra de linha é injeção de cabeçalho,
/// e `;`/`{`/`}` quebrariam a volta do `escrever()` para a mesma origem — salvo o
/// `}` que fecha um `${VAR}`, que é variável de ambiente e não chave de bloco.
fn confere_valor(nome: &str, valor: &str) -> Result<(), AetherError> {
    if valor.chars().any(|c| c == '\r' || c == '\n') {
        return Err(invalido(format!(
            "o valor do cabeçalho \"{nome}\" tem quebra de linha — isso injeta cabeçalho na requisição"
        )));
    }
    if valor.contains(';') || sem_variaveis(valor).contains(['{', '}']) {
        return Err(invalido(format!(
            "o valor do cabeçalho \"{nome}\" não pode ter {{, }} nem ;"
        )));
    }
    Ok(())
}

/// `*P*` (página) e `*N*` (deslocamento) são os únicos marcadores, um de cada vez.
/// A regra vale para a URL e para os cabeçalhos juntos — o mesmo número não pode
/// significar página e linha ao mesmo tempo. `*` sozinho só é proibido na URL, que é
/// onde não tem uso; em cabeçalho ele é curinga (`Accept: */*`).
fn confere_marcas(url: &str, cabecalhos: &[Cabecalho]) -> Result<(), AetherError> {
    let conta = |marcador: &str| {
        url.matches(marcador).count()
            + cabecalhos
                .iter()
                .map(|c| c.valor.matches(marcador).count())
                .sum::<usize>()
    };
    let paginas = conta(MARCA_PAGINA);
    let deslocamentos = conta(MARCA_DESLOCAMENTO);
    if paginas > 0 && deslocamentos > 0 {
        return Err(invalido(
            "use *P* (número da página) ou *N* (deslocamento de linhas), não os dois",
        ));
    }
    if paginas > 1 || deslocamentos > 1 {
        return Err(invalido(
            "o marcador de página aparece mais de uma vez na origem",
        ));
    }
    let sobra = url
        .replace(MARCA_PAGINA, "")
        .replace(MARCA_DESLOCAMENTO, "");
    if sobra.contains('*') {
        return Err(invalido(
            "o único * que a URL do REST entende é *P* (página) ou *N* (deslocamento)",
        ));
    }
    Ok(())
}

fn eh_identificador(nome: &str) -> bool {
    identificador(nome, false)
}

/// O identificador do ODBC aceita o ponto: `dbo.pedidos` é como o SQL Server se escreve
/// na vida real e `pedidos.csv` é o nome que o driver de arquivo dá à tabela. O ponto
/// não abre porta para escrita — sem espaço e sem `;`, um token só pode ser referência
/// de tabela.
fn eh_identificador_odbc(nome: &str) -> bool {
    identificador(nome, true)
}

fn identificador(nome: &str, ponto: bool) -> bool {
    match nome.chars().next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    nome.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || (ponto && c == '.'))
}

/// Nome de tabela ou SELECT puro. Escrever num `.db` alheio não é trabalho do
/// designer, e `;` abriria porta para uma instrução extra escondida.
fn eh_selecao(consulta: &str, identificador: fn(&str) -> bool) -> bool {
    let texto = consulta.trim().trim_end_matches(';').trim();
    if texto.is_empty() || texto.contains(';') {
        return false;
    }
    if identificador(texto) {
        return true;
    }
    if !tira_prefixo(texto, "select").is_some_and(|corpo| corpo.starts_with(char::is_whitespace)) {
        return false;
    }
    const ESCREVE: [&str; 12] = [
        "insert", "update", "delete", "drop", "alter", "create", "attach", "detach", "pragma",
        "vacuum", "reindex", "replace",
    ];
    let baixo = texto.to_lowercase();
    baixo
        .split(|c: char| !c.is_ascii_alphabetic() && c != '_')
        .all(|palavra| !ESCREVE.contains(&palavra))
}

/// O caminho relativo sobe um nível: o app gerado roda com a pasta do app como
/// referência, uma pasta abaixo do projeto.
fn subir_um_nivel(caminho: &str) -> String {
    let barra = if caminho.contains('\\') { '\\' } else { '/' };
    if caminho.starts_with("..") || caminho.contains("://") {
        return caminho.to_string();
    }
    let disco = caminho.get(1..2) == Some(":");
    if disco || caminho.starts_with(barra) {
        return caminho.to_string();
    }
    format!("..{barra}{caminho}")
}

/// O `Dbq=` de uma conexão Access: o arquivo do banco. `None` quando a conexão é
/// um DSN ou aponta um servidor.
fn dbq_de(conexao: &str) -> Option<&str> {
    conexao.split(';').find_map(|par| {
        let (chave, valor) = par.split_once('=')?;
        chave
            .trim()
            .eq_ignore_ascii_case("dbq")
            .then_some(valor.trim())
    })
}

/// A conexão com o `Dbq=` já subido um nível, para o app gerado achar o arquivo.
fn dbq_subido(conexao: &str) -> String {
    conexao
        .split(';')
        .map(|par| match par.split_once('=') {
            Some((chave, valor)) if chave.trim().eq_ignore_ascii_case("dbq") => {
                format!("{}={}", chave.trim(), subir_um_nivel(valor.trim()))
            }
            _ => par.to_string(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// A chave de senha com valor literal na string de conexão do ODBC. `%VAR%` e
/// `${VAR}` contam como marcador, não como segredo — a expansão acontece na abertura.
fn senha_literal(conexao: &str) -> Option<String> {
    for par in conexao.split(';') {
        let Some((chave, valor)) = par.split_once('=') else {
            continue;
        };
        let chave = chave.trim();
        if !chave.eq_ignore_ascii_case("pwd") && !chave.eq_ignore_ascii_case("password") {
            continue;
        }
        let valor = valor.trim();
        if valor.is_empty() || valor.starts_with('%') || valor.starts_with("${") {
            continue;
        }
        return Some(chave.to_string());
    }
    None
}

/// Caminhos de arquivo de banco reconhecíveis — evita `sqlite:https://x#y`.
fn fala_de_banco(arquivo: &str) -> bool {
    let baixo = arquivo.to_lowercase();
    if eh_http(&baixo) || baixo.contains('#') {
        return false;
    }
    ["db", "sqlite", "sqlite3", "s3db", "dl6"]
        .iter()
        .any(|ext| baixo.ends_with(&format!(".{ext}")))
}

/// Os nomes de `%VAR%`/`${VAR}` que um texto pede, na ordem de aparição. Mesma
/// varredura de `expandir_variaveis`, só que sem ler o ambiente.
pub fn variaveis_da_origem(texto: &str) -> Vec<String> {
    let mut nomes = Vec::new();
    let mut resto = texto;
    while let Some(inicio) = resto.find(['%', '$']) {
        let (fecha, nome_inicio) = match resto.as_bytes()[inicio] {
            b'%' => (b'%', inicio + 1),
            _ if resto[inicio..].starts_with("${") => (b'}', inicio + 2),
            _ => {
                resto = &resto[inicio + 1..];
                continue;
            }
        };
        let Some(pos) = resto.as_bytes()[nome_inicio..]
            .iter()
            .position(|c| *c == fecha)
        else {
            break;
        };
        let fim = nome_inicio + pos;
        let nome = &resto[nome_inicio..fim];
        if !nome.is_empty()
            && nome.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && !nomes.iter().any(|n: &String| n == nome)
        {
            nomes.push(nome.to_string());
        }
        resto = &resto[fim + 1..];
    }
    nomes
}

/// Substitui `%VAR%` e `${VAR}` pelo valor do ambiente. Variável ausente é erro:
/// abrir `sqlite:%APPDATA%/loja.db#t` com `%APPDATA%` vazio leria um caminho absurdo.
pub fn expandir_variaveis(texto: &str) -> Result<String, AetherError> {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = resto.find(['%', '$']) {
        let fecha = match resto.as_bytes()[inicio] {
            b'%' => b'%',
            _ if resto[inicio..].starts_with("${") => b'}',
            _ => {
                // `$` sozinho é texto: preço, prompt, o que o autor escreveu.
                saida.push_str(&resto[..=inicio]);
                resto = &resto[inicio + 1..];
                continue;
            }
        };
        let nome_inicio = inicio + if fecha == b'}' { 2 } else { 1 };
        let Some(fim) = resto.as_bytes()[nome_inicio..]
            .iter()
            .position(|c| *c == fecha)
        else {
            saida.push_str(resto);
            return Ok(saida);
        };
        let fim = nome_inicio + fim;
        let nome = &resto[nome_inicio..fim];
        if nome.is_empty() || !nome.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            saida.push_str(&resto[..=fim]);
            resto = &resto[fim + 1..];
            continue;
        }
        let valor = std::env::var(nome).map_err(|_| {
            invalido(format!(
                "a variável de ambiente {} não está definida",
                &resto[inicio..=fim]
            ))
        })?;
        saida.push_str(&resto[..inicio]);
        saida.push_str(&valor);
        resto = &resto[fim + 1..];
    }
    saida.push_str(resto);
    Ok(saida)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FieldType;

    fn fonte(origem: &str) -> DataSource {
        DataSource::new("pedidos")
            .with_field("id", FieldType::Inteiro)
            .with_origem(origem)
    }

    fn analisar(origem: &str) -> Option<Conector> {
        Conector::analisar(origem).unwrap()
    }

    fn http(url: &str, itens: Option<&str>) -> Conector {
        Conector::Http {
            url: url.into(),
            itens: itens.map(str::to_string),
            cabecalhos: Vec::new(),
        }
    }

    fn cabecalho(nome: &str, valor: &str) -> Cabecalho {
        Cabecalho {
            nome: nome.into(),
            valor: valor.into(),
        }
    }

    #[test]
    fn o_csv_nu_que_o_ide_grava_ja_e_um_conector() {
        // A Fase 21 gravava o caminho pelado na importação; tem que continuar vivo.
        assert_eq!(
            analisar("dados/pedidos.csv"),
            Some(Conector::Csv {
                caminho: "dados/pedidos.csv".into()
            })
        );
        assert_eq!(
            analisar("CSV:planilha.CSV"),
            Some(Conector::Csv {
                caminho: "planilha.CSV".into()
            })
        );
        let erro = Conector::analisar("csv:   ").unwrap_err();
        assert!(erro.to_string().contains("pede o caminho"), "{erro}");
    }

    #[test]
    fn a_nota_antiga_de_texto_nao_vira_conector() {
        assert_eq!(analisar("planilha do chefe"), None);
        assert_eq!(analisar(""), None);
        assert_eq!(analisar("   "), None);
        assert!(fonte("planilha do chefe").origem_e_nota());
        assert!(!fonte("dados/x.csv").origem_e_nota());
        assert!(!fonte("sqlite:loja.db#DROP TABLE x").origem_e_nota());
    }

    #[test]
    fn o_sqlite_aceita_tabela_e_select_e_recusa_escrita() {
        assert_eq!(
            analisar("sqlite:loja.db#pedidos"),
            Some(Conector::Sqlite {
                arquivo: "loja.db".into(),
                consulta: "pedidos".into()
            })
        );
        assert_eq!(
            analisar("sqlite:loja.db#SELECT id, nome FROM clientes WHERE ativo = 1"),
            Some(Conector::Sqlite {
                arquivo: "loja.db".into(),
                consulta: "SELECT id, nome FROM clientes WHERE ativo = 1".into()
            })
        );
        assert_eq!(
            analisar("sqlite:loja.db#pedidos;"),
            Some(Conector::Sqlite {
                arquivo: "loja.db".into(),
                consulta: "pedidos".into()
            })
        );
        for maldade in [
            "sqlite:loja.db#DROP TABLE pedidos",
            "sqlite:loja.db#pedidos; DELETE FROM pedidos",
            "sqlite:loja.db#UPDATE clientes SET nome = 'x'",
            "sqlite:loja.db#INSERT INTO pedidos VALUES (1)",
            "sqlite:loja.db#DELETE FROM pedidos",
            "sqlite:loja.db#PRAGMA journal_mode",
            "sqlite:loja.db#attach 'x' as y",
            "sqlite:loja.db#",
            "sqlite:#pedidos",
            "sqlite:loja.db",
            "sqlite:https://acme.com/loja.db#pedidos",
            "sqlite:loja.txt#pedidos",
        ] {
            assert!(
                Conector::analisar(maldade).is_err(),
                "{maldade} não devia abrir"
            );
        }
    }

    #[test]
    fn o_odbc_le_pelo_driver_e_recusa_escrita() {
        assert_eq!(
            analisar(
                "odbc:Driver={SQL Server};Server=localhost;Database=loja;Trusted_Connection=yes#pedidos"
            ),
            Some(Conector::Odbc {
                conexao:
                    "Driver={SQL Server};Server=localhost;Database=loja;Trusted_Connection=yes"
                        .into(),
                consulta: "pedidos".into()
            })
        );
        assert_eq!(
            analisar("ODBC:DSN_LOJA#SELECT id, nome FROM clientes WHERE ativo = 1"),
            Some(Conector::Odbc {
                conexao: "DSN_LOJA".into(),
                consulta: "SELECT id, nome FROM clientes WHERE ativo = 1".into()
            })
        );
        // O `;` final é ruído do autor, não uma segunda instrução escondida.
        assert_eq!(
            analisar("odbc:DSN_LOJA#pedidos;").unwrap(),
            Conector::Odbc {
                conexao: "DSN_LOJA".into(),
                consulta: "pedidos".into()
            }
        );
        // O ponto é do SQL Server (`dbo.pedidos`) e do driver de arquivo (`pedidos.csv`).
        assert_eq!(
            analisar("odbc:DSN_LOJA#dbo.pedidos").unwrap(),
            Conector::Odbc {
                conexao: "DSN_LOJA".into(),
                consulta: "dbo.pedidos".into()
            }
        );
        assert!(Conector::analisar("odbc:DSN_LOJA#pedidos.csv").is_ok());
        // O sqlite continua sem ponto: lá o identificador é tabela de banco, não arquivo.
        assert!(Conector::analisar("sqlite:loja.db#pedidos.xls").is_err());
        for maldade in [
            "odbc:DSN_LOJA#DROP TABLE pedidos",
            "odbc:DSN_LOJA#pedidos; DELETE FROM pedidos",
            "odbc:DSN_LOJA#UPDATE clientes SET nome = 'x'",
            "odbc:DSN_LOJA#INSERT INTO pedidos VALUES (1)",
            "odbc:DSN_LOJA#.pedidos",
            "odbc:DSN_LOJA#",
            "odbc:DSN_LOJA",
            "odbc:",
            "odbc:   #pedidos",
        ] {
            assert!(
                Conector::analisar(maldade).is_err(),
                "{maldade} não devia abrir"
            );
        }
    }

    #[test]
    fn a_senha_do_odbc_fica_fora_do_manifesto() {
        // O manifesto é clonado e versionado: senha escrita aqui é segredo vazado.
        for par in [
            "PWD=segredo",
            "Password=segredo",
            "pwd = segredo",
            "PWD=segredo;Server=localhost",
        ] {
            let erro = Conector::analisar(&format!("odbc:DSN_LOJA;{par}#pedidos")).unwrap_err();
            assert!(
                erro.to_string()
                    .contains("não grave senha na conexão do ODBC"),
                "{erro}"
            );
            // O erro aponta a chave e o marcador — nunca repete o valor vazado.
            assert!(!erro.to_string().contains("segredo"), "{erro}");
        }
        // Marcador e valor vazio não são segredo: a expansão acontece na abertura.
        for par in ["PWD=%SENHA_LOJA%", "Password=${SENHA_LOJA}", "PWD="] {
            assert!(
                Conector::analisar(&format!("odbc:DSN_LOJA;{par}#pedidos")).is_ok(),
                "{par} devia abrir"
            );
        }
    }

    #[test]
    fn o_odbc_guarda_a_conexao_do_driver_inteira() {
        const ACCESS: &str =
            "odbc:Driver={Microsoft Access Driver (*.mdb)};Dbq=dados/loja.mdb#pedidos";
        let plano = analisar(ACCESS).unwrap();
        assert_eq!(plano.rotulo(), "ODBC");
        assert_eq!(plano.escrever(), ACCESS);
        // O Dbq é o arquivo do banco: o aviso "sumiu do disco" precisa alcançá-lo.
        assert_eq!(plano.arquivo(), Some("dados/loja.mdb"));
        // O app gerado roda uma pasta abaixo, então o Dbq sobe um nível igual ao do sqlite.
        assert_eq!(
            plano.para_o_app().escrever(),
            "odbc:Driver={Microsoft Access Driver (*.mdb)};Dbq=../dados/loja.mdb#pedidos"
        );
        // DSN e servidor não têm arquivo: nada para o aviso procurar, nada para rebasar.
        let dsn = analisar("odbc:DSN_LOJA#pedidos").unwrap();
        assert_eq!(dsn.arquivo(), None);
        assert_eq!(dsn.para_o_app(), dsn);
        let servidor =
            analisar("odbc:Driver={SQL Server};Server=localhost;Database=loja#pedidos").unwrap();
        assert_eq!(servidor.arquivo(), None);
        assert_eq!(servidor.para_o_app(), servidor);
    }

    #[test]
    fn a_variavel_do_odbc_expande_na_abertura() {
        let plano = analisar("odbc:DSN_LOJA;Dbq=%AETHER_TESTE_MDB%#pedidos").unwrap();
        assert_eq!(plano.variaveis(), vec!["AETHER_TESTE_MDB"]);
        // Desenhar continua livre com a variável ainda sem valor.
        assert_eq!(
            plano.escrever(),
            "odbc:DSN_LOJA;Dbq=%AETHER_TESTE_MDB%#pedidos"
        );
        unsafe { std::env::set_var("AETHER_TESTE_MDB", "dados/loja.mdb") };
        assert_eq!(
            plano.expandido().unwrap().escrever(),
            "odbc:DSN_LOJA;Dbq=dados/loja.mdb#pedidos"
        );
    }

    #[test]
    fn a_url_aponta_o_array_e_recusa_segredo_e_espaco() {
        assert_eq!(
            analisar("https://api.acme.com/v1/pedidos#data.itens"),
            Some(http("https://api.acme.com/v1/pedidos", Some("data.itens")))
        );
        assert_eq!(
            analisar("http://localhost:8080/ping"),
            Some(http("http://localhost:8080/ping", None))
        );
        assert_eq!(
            analisar("https://acme.com/x#"),
            Some(http("https://acme.com/x", None))
        );
        for proibida in [
            "http://user:senha@acme.com/x",
            "https://acme.com/a b",
            "https://acme.com/x#data[0]",
            "https://acme.com/x#1itens",
        ] {
            assert!(
                Conector::analisar(proibida).is_err(),
                "{proibida} não devia abrir"
            );
        }
    }

    #[test]
    fn o_escrever_devolve_a_forma_canonica() {
        for origem in [
            "csv:dados/pedidos.csv",
            "sqlite:loja.db#pedidos",
            "https://acme.com/v1/pedidos",
            "https://acme.com/v1/pedidos#data.itens",
        ] {
            let conector = analisar(origem).unwrap();
            assert_eq!(
                analisar(&conector.escrever()).unwrap(),
                conector,
                "{origem}"
            );
            assert_eq!(conector.escrever(), origem, "{origem}");
        }
        assert_eq!(
            analisar("dados/pedidos.csv").unwrap().escrever(),
            "csv:dados/pedidos.csv"
        );
    }

    #[test]
    fn a_variavel_de_ambiente_expande_na_abertura_nao_na_analise() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "abc123") };
        let plano = analisar("https://acme.com/x?token=%AETHER_TESTE_TOKEN%").unwrap();
        // O manifesto e o código gerado guardam o nome da variável, nunca o segredo.
        assert_eq!(
            plano,
            http("https://acme.com/x?token=%AETHER_TESTE_TOKEN%", None)
        );
        assert_eq!(
            plano.escrever(),
            "https://acme.com/x?token=%AETHER_TESTE_TOKEN%"
        );
        assert_eq!(
            plano.expandido().unwrap(),
            http("https://acme.com/x?token=abc123", None)
        );
        assert_eq!(
            analisar("https://acme.com/x?token=${AETHER_TESTE_TOKEN}")
                .unwrap()
                .expandido()
                .unwrap(),
            http("https://acme.com/x?token=abc123", None)
        );
        // Variável ausente só erroa quando alguém abre — desenhar continua livre.
        assert!(Conector::analisar("sqlite:%AETHER_TESTE_AUSENTE%/loja.db#t").is_ok());
        let erro = Conector::analisar("sqlite:%AETHER_TESTE_AUSENTE%/loja.db#t")
            .unwrap()
            .unwrap()
            .expandido()
            .unwrap_err();
        assert!(erro.to_string().contains("não está definida"), "{erro}");
        // O valor da variável também é revalidado: segredo na URL e quebra de linha
        // num cabeçalho continuam proibidos mesmo chegando de fora.
        unsafe { std::env::set_var("AETHER_TESTE_CREDENCIAL", "user:senha@acme.com") };
        let erro = Conector::analisar("https://acme.com/x?c=%AETHER_TESTE_CREDENCIAL%")
            .unwrap()
            .unwrap()
            .expandido()
            .unwrap_err();
        assert!(erro.to_string().contains("não grave senha"), "{erro}");
        unsafe { std::env::set_var("AETHER_TESTE_SUJO", "um valor\r\nX-Extra: 1") };
        let erro = Conector::analisar("https://acme.com/x{Authorization: %AETHER_TESTE_SUJO%}")
            .unwrap()
            .unwrap()
            .expandido()
            .unwrap_err();
        assert!(erro.to_string().contains("injeta cabeçalho"), "{erro}");
        // `$` de dinheiro e texto comum continuam nota, não variável.
        assert_eq!(analisar("100$ de desconto"), None);
        assert_eq!(
            expandir_variaveis("50% off $ x%y").unwrap(),
            "50% off $ x%y"
        );
    }

    #[test]
    fn o_bloco_de_cabecalho_autentica_o_rest() {
        assert_eq!(
            analisar(
                "https://acme.com/v1/pedidos#data.itens{Authorization: Bearer %TOKEN%; X-Canal: ide}"
            ),
            Some(Conector::Http {
                url: "https://acme.com/v1/pedidos".into(),
                itens: Some("data.itens".into()),
                cabecalhos: vec![
                    cabecalho("Authorization", "Bearer %TOKEN%"),
                    cabecalho("X-Canal", "ide"),
                ],
            })
        );
        // `${VAR}` no valor é variável de ambiente, não fim de bloco.
        assert_eq!(
            analisar("https://acme.com/x{Authorization: Bearer ${TOKEN}}")
                .unwrap()
                .cabecalhos(),
            [cabecalho("Authorization", "Bearer ${TOKEN}")]
        );
        assert_eq!(
            analisar("https://acme.com/x?t=${TOKEN}&p=*P*").unwrap(),
            http("https://acme.com/x?t=${TOKEN}&p=*P*", None)
        );
        // Nome e valor são aparados; o nome pode ser repetido em caixa diferente? Não.
        assert_eq!(
            analisar("https://acme.com/x{  accept : application/json  }")
                .unwrap()
                .cabecalhos(),
            &[cabecalho("accept", "application/json")]
        );
        for quebrado in [
            "https://acme.com/x{}",
            "https://acme.com/x{Authorization}",
            "https://acme.com/x{9Authorization: x}",
            "https://acme.com/x{Authorization: }",
            "https://acme.com/x{Authorization: a; Authorization: b}",
            "https://acme.com/x{Authorization: a; authorization: b}",
            "https://acme.com/x{Auto rization: a}",
            "https://acme.com/x{Authorization: a{b}",
            "https://acme.com/x{Authorization: a; X: b",
            "https://acme.com/x{Authorization: a}#data",
        ] {
            assert!(
                Conector::analisar(quebrado).is_err(),
                "{quebrado} não devia abrir"
            );
        }
        // Chave em nota de exibição não é cabeçalho e não tem direito de erroar.
        assert_eq!(analisar("api do chefe {com token}"), None);
    }

    #[test]
    fn o_limite_de_cabecalhos_segura_o_bloco_grande() {
        let bloco = (0..=LIMITE_CABECALHOS)
            .map(|i| format!("X-T{i}: v"))
            .collect::<Vec<_>>()
            .join("; ");
        let erro = Conector::analisar(&format!("https://acme.com/x{{{bloco}}}")).unwrap_err();
        assert!(
            erro.to_string().contains(&LIMITE_CABECALHOS.to_string()),
            "{erro}"
        );
        let certo = (0..LIMITE_CABECALHOS)
            .map(|i| format!("X-T{i}: v"))
            .collect::<Vec<_>>()
            .join("; ");
        let plano = analisar(&format!("https://acme.com/x{{{certo}}}")).unwrap();
        assert_eq!(plano.cabecalhos().len(), LIMITE_CABECALHOS);
    }

    #[test]
    fn escrever_devolve_os_cabecalhos_na_ordem_que_o_autor_escreveu() {
        for origem in [
            "https://acme.com/v1/pedidos#data.itens{Authorization: Bearer x}",
            "https://acme.com/x{X-A: 1; X-B: 2; X-C: 3}",
        ] {
            let conector = analisar(origem).unwrap();
            assert_eq!(conector.escrever(), origem, "{origem}");
            assert_eq!(analisar(&conector.escrever()).unwrap(), conector);
        }
    }

    #[test]
    fn os_marcadores_de_pagina_andam_na_url_e_no_cabecalho() {
        let plano = analisar("https://acme.com/v1/pedidos?page=*P*{X-Canal: ide}");
        assert_eq!(
            plano,
            Some(Conector::Http {
                url: "https://acme.com/v1/pedidos?page=*P*".into(),
                itens: None,
                cabecalhos: vec![cabecalho("X-Canal", "ide")],
            })
        );
        let plano = plano.unwrap();
        assert_eq!(plano.pagina(), Some(Marca::Pagina));
        assert_eq!(
            plano.com_pagina(3).escrever(),
            "https://acme.com/v1/pedidos?page=3{X-Canal: ide}"
        );
        // Há API que quer a página num cabeçalho em vez da query.
        let no_cabecalho = analisar("https://acme.com/v1/pedidos{X-Offset: *N*}").unwrap();
        assert_eq!(no_cabecalho.pagina(), Some(Marca::Deslocamento));
        assert_eq!(
            no_cabecalho.com_pagina(100).escrever(),
            "https://acme.com/v1/pedidos{X-Offset: 100}"
        );
        // Curinga em cabeçalho é HTTP de verdade, não marcador.
        assert_eq!(
            analisar("https://acme.com/x{Accept: */*}")
                .unwrap()
                .cabecalhos(),
            [cabecalho("Accept", "*/*")]
        );
        let por_linha = analisar("https://acme.com/v1/pedidos?off=*N*").unwrap();
        assert_eq!(por_linha.pagina(), Some(Marca::Deslocamento));
        assert_eq!(
            por_linha.com_pagina(100).escrever(),
            "https://acme.com/v1/pedidos?off=100"
        );
        let sem_pagina = analisar("https://acme.com/v1/pedidos").unwrap();
        assert_eq!(sem_pagina.pagina(), None);
        assert_eq!(sem_pagina.com_pagina(7), sem_pagina);
        for quebrado in [
            "https://acme.com/x?p=*P*&o=*N*",
            "https://acme.com/x?p=*P*-*P*",
            "https://acme.com/x?p=*N**N*",
            "https://acme.com/x?p=*Q*",
            "https://acme.com/x?q=a*b",
            "https://acme.com/x?p=*P*{X-O: *N*}",
            "https://acme.com/x{X-A: *P*; X-B: *P*}",
        ] {
            assert!(
                Conector::analisar(quebrado).is_err(),
                "{quebrado} não devia abrir"
            );
        }
    }

    #[test]
    fn o_arquivo_do_conector_aparece_para_o_aviso() {
        assert_eq!(
            analisar("sqlite:banco/loja.db#pedidos").unwrap().arquivo(),
            Some("banco/loja.db")
        );
        assert_eq!(
            analisar("csv:dados/pedidos.csv").unwrap().arquivo(),
            Some("dados/pedidos.csv")
        );
        assert_eq!(analisar("https://acme.com/x").unwrap().arquivo(), None);
        assert_eq!(analisar("sqlite:loja.db#t").unwrap().rotulo(), "SQLite");
    }

    #[test]
    fn o_caminho_do_app_sobe_um_nivel() {
        // O app gerado mora em loja/loja_app, o dados/ fica em loja/.
        let csv = analisar("csv:dados/pedidos.csv").unwrap();
        assert_eq!(
            csv.para_o_app().escrever(),
            "csv:../dados/pedidos.csv",
            "{csv:?}"
        );
        let db = analisar("sqlite:banco/loja.db#pedidos").unwrap();
        assert_eq!(
            db.para_o_app().escrever(),
            "sqlite:../banco/loja.db#pedidos",
            "{db:?}"
        );
        // O que já subiu, o que é absoluto e a URL não se mexem.
        for origem in [
            "csv:../dados/pedidos.csv",
            "csv:C:\\dados\\p.csv",
            "csv:/srv/p.csv",
            "https://acme.com/v1/pedidos#data.itens",
        ] {
            let plano = analisar(origem).unwrap();
            assert_eq!(plano.para_o_app(), plano, "{origem}");
        }
        // A consulta do sqlite sobrevive ao rebase.
        let select = analisar("sqlite:loja.db#SELECT id FROM clientes").unwrap();
        assert_eq!(
            select.para_o_app().escrever(),
            "sqlite:../loja.db#SELECT id FROM clientes"
        );
    }

    #[test]
    fn com_conector_grava_a_origem_e_presa_o_esquema() {
        let fonte = DataSource::new("pedidos")
            .with_field("id", FieldType::Inteiro)
            .with_origem("nota velha")
            .com_conector(&Conector::Csv {
                caminho: "p.csv".into(),
            });
        assert_eq!(fonte.origem.as_deref(), Some("csv:p.csv"));
        assert_eq!(fonte.campos[0].tipo, FieldType::Inteiro);
        assert!(fonte.linhas.is_empty());
        assert_eq!(
            fonte.conector().unwrap(),
            Some(Conector::Csv {
                caminho: "p.csv".into()
            })
        );
    }
}
