//! O conector declarado em `DataSource::origem` — o `TDatabase`/`TSQLQuery` do Delphi.
//!
//! Antes a origem era uma nota de exibição: dizer "dados/pedidos.csv" não fazia
//! nada. Aqui a mesma string vira um plano de leitura que o IDE executa na hora
//! de "Buscar linhas" e o app gerado executa ao abrir. O desenho continua
//! legível sem o conector: as linhas importadas moram no manifesto, então o app
//! funciona offline e o arquivo externo é a atualização.
//!
//! A gramática é curta de propósito — três fontes cobrem o que o autor de RPA
//! móvel usa no desktop:
//!
//! ```text
//! csv:<caminho>                      caminho termina em .csv; o prefixo é opcional
//! sqlite:<arquivo>#<tabela|SELECT>   leitura somente
//! http://…[?<query>][#<caminho>]     JSON: array de objetos ou {columns, rows}
//! ```
//!
//! `%VAR%`/`${VAR}` são expandidos do ambiente antes de analisar, então a URL
//! autenticada pode viver fora do projeto: `https://api/x?token=%MEU_TOKEN%`.

use crate::{AetherError, DataSource};

/// Uma origem de dados que o runtime sabe abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conector {
    /// Arquivo CSV lido por `DataSource::from_csv`.
    Csv { caminho: String },
    /// Banco SQLite: nome de tabela ou um único `SELECT`.
    Sqlite { arquivo: String, consulta: String },
    /// Serviço HTTP que devolve JSON.
    Http {
        url: String,
        /// Caminho pontado até o array, tipo `data.itens`. Sem ele, o corpo todo
        /// tem que ser o array.
        itens: Option<String>,
    },
}

impl Conector {
    /// Nome curto para o botão e para o relatório.
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Csv { .. } => "CSV",
            Self::Sqlite { .. } => "SQLite",
            Self::Http { .. } => "REST",
        }
    }

    /// O que o autor vê no campo de origem: sempre a forma canônica com prefixo.
    pub fn escrever(&self) -> String {
        match self {
            Self::Csv { caminho } => format!("csv:{caminho}"),
            Self::Sqlite { arquivo, consulta } => format!("sqlite:{arquivo}#{consulta}"),
            Self::Http { url, itens } => match itens {
                Some(itens) => format!("{url}#{itens}"),
                None => url.clone(),
            },
        }
    }

    /// A parte de arquivo, quando há arquivo. Serve para o aviso "sumiu do disco".
    pub fn arquivo(&self) -> Option<&str> {
        match self {
            Self::Csv { caminho } => Some(caminho),
            Self::Sqlite { arquivo, .. } => Some(arquivo),
            Self::Http { .. } => None,
        }
    }

    /// Origem reescrita para o app gerado, que o IDE escreve numa pasta dentro do
    /// projeto (`loja/loja_app`). O manifesto guarda o caminho que o autor vê
    /// (`csv:dados/pedidos.csv`); o código gerado precisa do `../` porque roda com a
    /// pasta do app como referência. Caminho absoluto e URL não mudam.
    pub fn para_o_app(&self) -> Conector {
        fn subir(caminho: &str) -> String {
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
        match self {
            Self::Csv { caminho } => Self::Csv {
                caminho: subir(caminho),
            },
            Self::Sqlite { arquivo, consulta } => Self::Sqlite {
                arquivo: subir(arquivo),
                consulta: consulta.clone(),
            },
            outro => outro.clone(),
        }
    }

    /// Interpreta a string de origem. `Ok(None)` é nota de exibição — texto que não
    /// pretende ser conector, como a anotação que projetos antigos gravaram.
    /// Prefixo de conector (`csv:`/`sqlite:`/`http…`) malformado é erro, nunca
    /// `None`: silêncio aqui faria o autor jurar que o conector está ligado.
    pub fn analisar(origem: &str) -> Result<Option<Self>, AetherError> {
        let bruto = expandir_variaveis(origem)?;
        let texto = bruto.trim();
        if texto.is_empty() {
            return Ok(None);
        }
        if let Some(resto) = tira_prefixo(texto, "csv:") {
            let caminho = exigir(resto, "o conector csv pede o caminho do arquivo")?;
            return Ok(Some(Self::Csv { caminho }));
        }
        if let Some(resto) = tira_prefixo(texto, "sqlite:") {
            return Ok(Some(Self::sqlite(resto)?));
        }
        if eh_http(texto) {
            return Ok(Some(Self::http(texto)?));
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
        if !eh_selecao(&consulta) {
            return Err(invalido(format!(
                "a consulta \"{consulta}\" não é leitura — o sqlite aceita nome de tabela ou um SELECT"
            )));
        }
        Ok(Self::Sqlite { arquivo, consulta })
    }

    fn http(texto: &str) -> Result<Self, AetherError> {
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

fn eh_identificador(nome: &str) -> bool {
    let mut caracteres = nome.chars();
    match caracteres.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Nome de tabela ou SELECT puro. Escrever num `.db` alheio não é trabalho do
/// designer, e `;` abriria porta para uma instrução extra escondida.
fn eh_selecao(consulta: &str) -> bool {
    let texto = consulta.trim().trim_end_matches(';').trim();
    if texto.is_empty() || texto.contains(';') {
        return false;
    }
    if eh_identificador(texto) {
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
    fn a_url_aponta_o_array_e_recusa_segredo_e_espaco() {
        assert_eq!(
            analisar("https://api.acme.com/v1/pedidos#data.itens"),
            Some(Conector::Http {
                url: "https://api.acme.com/v1/pedidos".into(),
                itens: Some("data.itens".into())
            })
        );
        assert_eq!(
            analisar("http://localhost:8080/ping"),
            Some(Conector::Http {
                url: "http://localhost:8080/ping".into(),
                itens: None
            })
        );
        assert_eq!(
            analisar("https://acme.com/x#"),
            Some(Conector::Http {
                url: "https://acme.com/x".into(),
                itens: None
            })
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
    fn a_variavel_de_ambiente_abre_o_caminho_de_fora() {
        unsafe { std::env::set_var("AETHER_TESTE_TOKEN", "abc123") };
        assert_eq!(
            analisar("https://acme.com/x?token=%AETHER_TESTE_TOKEN%"),
            Some(Conector::Http {
                url: "https://acme.com/x?token=abc123".into(),
                itens: None
            })
        );
        assert_eq!(
            analisar("https://acme.com/x?token=${AETHER_TESTE_TOKEN}"),
            Some(Conector::Http {
                url: "https://acme.com/x?token=abc123".into(),
                itens: None
            })
        );
        let erro = Conector::analisar("sqlite:%AETHER_TESTE_AUSENTE%/loja.db#t").unwrap_err();
        assert!(erro.to_string().contains("não está definida"), "{erro}");
        // `$` de dinheiro e texto comum continuam nota, não variável.
        assert_eq!(analisar("100$ de desconto"), None);
        assert_eq!(
            expandir_variaveis("50% off $ x%y").unwrap(),
            "50% off $ x%y"
        );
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
