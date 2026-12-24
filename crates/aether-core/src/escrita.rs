//! A operação de escrita que o autor declara no manifesto — o `TUpdateSQL` /
//! `UpdateTableName` do Delphi para quem fala com uma API em vez de uma tabela.
//!
//! Uma API não tem chave primária nem `UPDATE`: o que ela tem é um caminho e um verbo, e
//! só o autor sabe qual é. Por isso a origem REST continua sendo `GET` por padrão e a
//! escrita só acontece quando o manifesto escreve a operação, no mesmo formato que o
//! campo mostra: `PUT https://api.acme.test/pedidos/{id}`.
//!
//! Duas peças moram aqui e não em quem envia: a **gramática** (o que é uma operação
//! válida) e a **conta do caminho** (`{campo}` preenchido pela linha). O transporte é do
//! `aether-data`, e o `%VAR%` do ambiente é do `connector` — a operação só os nomeia.

use crate::connector::{expandir_variaveis, variaveis_da_origem};
use crate::data::DataValue;
use crate::error::AetherError;

/// O verbo que a operação usa. Não tem `GET`: ler é o que a origem já faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbo {
    /// Cria na coleção — a URL é o caminho da coleção, sem `{campo}`.
    Post,
    /// Troca o registro inteiro, identificado pela URL.
    Put,
    /// Mexe só nas colunas que a fonte tem.
    Patch,
    /// Apaga o registro. Sem corpo: quem diz qual é é o caminho.
    Delete,
}

impl Verbo {
    /// Como o autor escreve e como o IDE mostra — sempre em caixa alta, como o HTTP.
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    pub fn todos() -> [Self; 4] {
        [Self::Post, Self::Put, Self::Patch, Self::Delete]
    }

    fn analisar(texto: &str) -> Option<Self> {
        Self::todos()
            .into_iter()
            .find(|v| v.rotulo().eq_ignore_ascii_case(texto))
    }

    /// Se o verbo precisa saber *qual* registro é. Um `PUT` na coleção manda todas as
    /// linhas para o mesmo endereço, que é outra coisa — e o autor não quis.
    pub fn pede_registro(&self) -> bool {
        !matches!(self, Self::Post)
    }
}

/// Uma operação de escrita: verbo + URL, com `{campo}` onde a linha entra no caminho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operacao {
    pub verbo: Verbo,
    /// Como o autor escreveu, com `%VAR%` ainda por expandir.
    pub url: String,
}

fn torta(mensagem: impl Into<String>) -> AetherError {
    AetherError::InvalidDocument(mensagem.into())
}

impl Operacao {
    /// Lê o campo do manifesto. Vazio é fonte sem escrita — o caso de sempre, e não é
    /// erro; texto que não é verbo nem URL é erro, porque meia operação gravada vira
    /// silêncio no aperto do botão.
    pub fn analisar(texto: &str) -> Result<Option<Self>, AetherError> {
        let limpo = texto.trim();
        if limpo.is_empty() {
            return Ok(None);
        }
        let mut partes = limpo.splitn(2, char::is_whitespace);
        let (algum, resto) = match (partes.next(), partes.next()) {
            (Some(algum), Some(resto)) => (algum, resto.trim()),
            _ => {
                return Err(torta(format!(
                    "«{limpo}» não é uma operação: escreva o verbo e o endereço, tipo \
                     \"POST https://api.acme.test/pedidos\""
                )));
            }
        };
        let Some(verbo) = Verbo::analisar(algum) else {
            let nomes = Verbo::todos()
                .iter()
                .map(|v| v.rotulo())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(torta(format!(
                "o verbo «{algum}» não escreve nada — use {nomes} (ler é o que a origem já faz)"
            )));
        };
        if resto.split(char::is_whitespace).nth(1).is_some() {
            return Err(torta(format!(
                "o endereço «{resto}» tem espaço — `{}` pega um caminho só",
                verbo.rotulo()
            )));
        }
        let url = exigir_url(verbo, resto)?;
        Ok(Some(Self { verbo, url }))
    }

    /// O texto que volta para o campo do manifesto e para o código gerado.
    pub fn escrever(&self) -> String {
        format!("{} {}", self.verbo.rotulo(), self.url)
    }

    /// Os `{campo}` do endereço, na ordem em que aparecem e sem repetição.
    pub fn marcadores(&self) -> Vec<String> {
        let mut nomes = Vec::new();
        let mut resto = &self.url[..];
        while let Some(inicio) = resto.find('{') {
            let Some(fim) = resto[inicio..].find('}') else {
                break;
            };
            let nome = &resto[inicio + 1..inicio + fim];
            if !nome.is_empty() && !nomes.iter().any(|n| n == nome) {
                nomes.push(nome.to_string());
            }
            resto = &resto[inicio + fim + 1..];
        }
        nomes
    }

    /// Os `%VAR%` que o endereço pede, para a auditoria reclamar antes do aperto.
    pub fn variaveis(&self) -> Vec<String> {
        variaveis_da_origem(&self.url)
    }

    /// O endereço com o ambiente dentro, mas ainda com os `{campo}` — é a ordem certa,
    /// não escolha: o valor digitado na grade nunca pode ser lido como `%VAR%`, senão
    /// quem escreve `%PATH%` numa célula faz a API falar com o ambiente de quem clica.
    /// Só quem manda de verdade chama isto; a prévia mostra o endereço como o autor o
    /// escreveu, com `%VAR%` por expandir.
    fn expandida(&self) -> Result<Self, AetherError> {
        Ok(Self {
            verbo: self.verbo,
            url: expandir_variaveis(&self.url)?,
        })
    }

    /// O endereço pronto para a requisição, com cada `{campo}` trocado pelo valor da
    /// linha, codificado como peça de caminho. Linha sem o campo é recusa com nome:
    /// mandar `/{}` para a API apagaria coisa que ninguém pediu.
    pub fn url_resolvida(&self, registro: &[(String, DataValue)]) -> Result<String, AetherError> {
        let mut saida = String::with_capacity(self.url.len());
        let mut resto = &self.url[..];
        while let Some(inicio) = resto.find('{') {
            let Some(fim) = resto[inicio..].find('}') else {
                saida.push_str(resto);
                return Ok(saida);
            };
            saida.push_str(&resto[..inicio]);
            let nome = &resto[inicio + 1..inicio + fim];
            let valor = registro
                .iter()
                .find(|(campo, _)| campo == nome)
                .map(|(_, valor)| valor)
                .ok_or_else(|| {
                    let colunas = registro
                        .iter()
                        .map(|(campo, _)| campo.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    torta(format!(
                        "a operação pede {{{nome}}} e a fonte não tem essa coluna — as colunas são {colunas}"
                    ))
                })?;
            let texto = valor.no_caminho().ok_or_else(|| {
                torta(format!(
                    "a linha não tem {nome} — sem valor no caminho não dá para escrever"
                ))
            })?;
            saida.push_str(&codifica(&texto));
            resto = &resto[inicio + fim + 1..];
        }
        saida.push_str(resto);
        Ok(saida)
    }

    /// O endereço da requisição: o ambiente primeiro, a linha depois. A ordem é a única
    /// que não deixa o conteúdo de uma célula ser lido como variável de ambiente.
    pub fn endereco(&self, registro: &[(String, DataValue)]) -> Result<String, AetherError> {
        self.expandida()?.url_resolvida(registro)
    }

    /// Se o corpo da requisição leva as colunas da linha.
    pub fn manda_corpo(&self) -> bool {
        self.verbo != Verbo::Delete
    }
}

/// O endereço da operação, conferido peça por peça. Cada recusa nomeia o que o autor
/// escreveu, porque a alternativa é o aperto do botão não fazer nada.
fn exigir_url(verbo: Verbo, texto: &str) -> Result<String, AetherError> {
    if !(texto.starts_with("https://") || texto.starts_with("http://")) {
        return Err(torta(format!(
            "«{texto}» não é um endereço — a escrita vai para `http(s)://…`"
        )));
    }
    let depois_do_esquema = texto.split_once("://").map_or("", |(_, resto)| resto);
    if depois_do_esquema.contains("//") {
        return Err(torta(format!(
            "o endereço «{texto}» tem `//` solto — escreva o caminho de uma vez"
        )));
    }
    let autoridade = texto.split_once("://").map_or("", |(_, resto)| {
        resto.split(['/', '?', '#']).next().unwrap_or(resto)
    });
    if autoridade.contains('@') {
        return Err(torta(
            "a URL da operação não leva usuário e senha — o acesso vem do cabeçalho da origem, \
             com `%VAR%` do ambiente",
        ));
    }
    if texto.contains(crate::connector::MARCA_PAGINA)
        || texto.contains(crate::connector::MARCA_DESLOCAMENTO)
    {
        return Err(torta(format!(
            "«{texto}» traz marcador de página, que é da leitura — a escrita manda uma linha só"
        )));
    }
    if texto.contains('#') {
        return Err(torta(format!(
            "o `#` de «{texto}» é do leitor, que aponta o array dentro da resposta — na escrita o \
             endereço vai inteiro"
        )));
    }
    let mut resto = texto;
    while let Some(inicio) = resto.find('{') {
        let Some(fim) = resto[inicio..].find('}') else {
            return Err(torta(format!(
                "a operação «{texto}» abriu um {{{}}} e não fechou",
                if verbo.pede_registro() { "campo" } else { "" }
            )));
        };
        let nome = &resto[inicio + 1..inicio + fim];
        if nome.is_empty()
            || !nome
                .bytes()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            || !nome
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        {
            return Err(torta(format!(
                "«{{{nome}}}» não é nome de coluna — escreva o nome de uma coluna da fonte, \
                 como {{id}}"
            )));
        }
        resto = &resto[inicio + fim + 1..];
    }
    if resto.contains('}') {
        return Err(torta(format!(
            "a operação «{texto}» fecha uma chave sem ter aberto outra"
        )));
    }
    if verbo.pede_registro() && !texto.contains('{') {
        return Err(torta(format!(
            "{} na coleção não diz qual registro é — escreva o caminho da linha, tipo \
             {{{}}} em «{texto}»",
            verbo.rotulo(),
            "id"
        )));
    }
    Ok(texto.to_string())
}

/// Percent-encoding de peça de caminho: o que sobra é o que um segmento aguenta sem
/// mudar de sentido. Espaço, `/`, `?` e `%` viram `%XX` — senão uma célula com `/` no nome
/// vira outro caminho na URL.
fn codifica(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for byte in texto.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                saida.push(*byte as char)
            }
            _ => saida.push_str(&format!("%{byte:02X}")),
        }
    }
    saida
}

/// A gramática é do autor: o que ele escreve no manifesto tem de voltar igual, e o que ele
/// escreve errado tem de ser dito com o nome do que ele escreveu.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::DataValue;

    fn linha(pares: &[(&str, DataValue)]) -> Vec<(String, DataValue)> {
        pares
            .iter()
            .map(|(c, v)| (c.to_string(), v.clone()))
            .collect()
    }

    fn operacao(texto: &str) -> Operacao {
        Operacao::analisar(texto)
            .unwrap_or_else(|e| panic!("«{texto}» tinha de ser operação: {e}"))
            .unwrap_or_else(|| panic!("«{texto}» não é nada"))
    }

    #[test]
    fn os_quatro_verbos_voltem_como_o_autor_escreveu() {
        for (texto, verbo) in [
            ("POST https://api.acme.test/pedidos", Verbo::Post),
            ("PUT https://api.acme.test/pedidos/{id}", Verbo::Put),
            ("PATCH https://api.acme.test/pedidos/{id}", Verbo::Patch),
            ("DELETE https://api.acme.test/pedidos/{id}", Verbo::Delete),
        ] {
            let suja = format!("  {texto}  \n");
            let op = Operacao::analisar(&suja)
                .unwrap_or_else(|e| panic!("«{texto}»: {e}"))
                .expect("operação");
            assert_eq!(op.verbo, verbo, "{texto}");
            assert_eq!(op.escrever(), texto, "o texto que volta para o manifesto");
        }
        let caixa = operacao("put https://api.acme.test/p/{id}");
        assert_eq!(caixa.escrever(), "PUT https://api.acme.test/p/{id}");
        assert_eq!(caixa.url, "https://api.acme.test/p/{id}");
    }

    #[test]
    fn campo_vazio_e_fonte_sem_escrita() {
        assert_eq!(Operacao::analisar("").unwrap(), None);
        assert_eq!(Operacao::analisar("   \n\t ").unwrap(), None);
    }

    #[test]
    fn meia_operacao_e_recusada_com_o_que_falta() {
        for (texto, trecho) in [
            ("PUT", "escreva o verbo e o endereço"),
            (
                "https://api.acme.test/pedidos/{id}",
                "escreva o verbo e o endereço",
            ),
            ("GET https://api.acme.test/pedidos", "não escreve nada"),
            (
                "MERGE https://api.acme.test/pedidos/{id}",
                "não escreve nada",
            ),
        ] {
            let erro = Operacao::analisar(texto).unwrap_err().to_string();
            assert!(erro.contains(trecho), "{texto} → {erro}");
        }
    }

    #[test]
    fn o_endereco_e_conferido_peca_por_peca() {
        for (texto, trecho) in [
            ("PUT https://api.acme.test/a b/{id}", "tem espaço"),
            ("PUT https://api.acme.test//pedidos/{id}", "tem `//` solto"),
            ("PUT ftp://api.acme.test/pedidos/{id}", "não é um endereço"),
            (
                "PUT https://user:senha@api.acme.test/pedidos/{id}",
                "não leva usuário e senha",
            ),
            (
                "PUT https://api.acme.test/pedidos/{id}?page=*P*",
                "marcador de página",
            ),
            (
                "PUT https://api.acme.test/pedidos/{id}?o=*N*",
                "marcador de página",
            ),
            (
                "PUT https://api.acme.test/pedidos/{id}#itens",
                "é do leitor",
            ),
            (
                "PUT https://api.acme.test/pedidos/{}",
                "não é nome de coluna",
            ),
            (
                "PUT https://api.acme.test/pedidos/{1id}",
                "não é nome de coluna",
            ),
            ("PUT https://api.acme.test/pedidos/{id no}", "tem espaço"),
            ("PUT https://api.acme.test/pedidos/{id", "abriu um"),
            ("PUT https://api.acme.test/pedidos/{id}}", "fecha uma chave"),
            (
                "PUT https://api.acme.test/pedidos",
                "na coleção não diz qual registro é",
            ),
            (
                "DELETE https://api.acme.test/pedidos",
                "na coleção não diz qual registro é",
            ),
        ] {
            let erro = Operacao::analisar(texto).unwrap_err().to_string();
            assert!(erro.contains(trecho), "{texto} → {erro}");
        }
        // POST é o verbo da coleção: cria, então não pede registro.
        assert!(operacao("POST https://api.acme.test/pedidos").manda_corpo());
    }

    #[test]
    fn a_linha_entra_no_endereco_como_peca_de_caminho() {
        let op = operacao("PUT https://api.acme.test/pedidos/{id}");
        let reg = linha(&[
            ("id", DataValue::inteiro(42)),
            ("cliente", DataValue::texto("Ana")),
        ]);
        assert_eq!(
            op.url_resolvida(&reg).unwrap(),
            "https://api.acme.test/pedidos/42"
        );

        // Nome com espaço, barra e percentual têm de continuar sendo uma peça só: sem
        // codificar, uma célula com `/` abre outro caminho na URL.
        let op = operacao("PUT https://api.acme.test/clientes/{nome}");
        let reg = linha(&[("nome", DataValue::texto("Ana/Paula 100%"))]);
        assert_eq!(
            op.url_resolvida(&reg).unwrap(),
            "https://api.acme.test/clientes/Ana%2FPaula%20100%25"
        );
    }

    #[test]
    fn dois_marcadores_na_mesma_url_sao_preenchidos_na_ordem() {
        let op = operacao("PUT https://api.acme.test/p/{pedido}/itens/{id}");
        assert_eq!(op.marcadores(), ["pedido", "id"]);
        let reg = linha(&[
            ("pedido", DataValue::inteiro(7)),
            ("id", DataValue::texto("a b")),
        ]);
        assert_eq!(
            op.url_resolvida(&reg).unwrap(),
            "https://api.acme.test/p/7/itens/a%20b"
        );
    }

    #[test]
    fn marcadores_repetidos_contam_uma_vez() {
        assert_eq!(
            operacao("PUT https://api.acme.test/p/{id}/x/{id}").marcadores(),
            ["id"]
        );
        assert_eq!(
            operacao("POST https://api.acme.test/pedidos").marcadores(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn linha_que_nao_tem_o_campo_nao_escreve() {
        let op = operacao("PUT https://api.acme.test/pedidos/{id}");
        let sem_coluna = op
            .url_resolvida(&linha(&[("cliente", DataValue::texto("Ana"))]))
            .unwrap_err()
            .to_string();
        assert!(
            sem_coluna.contains("pede {id}") && sem_coluna.contains("cliente"),
            "{sem_coluna}"
        );

        let celula_vazia = op
            .url_resolvida(&linha(&[("id", DataValue::Vazio)]))
            .unwrap_err()
            .to_string();
        assert!(
            celula_vazia.contains("a linha não tem id"),
            "{celula_vazia}"
        );

        let em_branco = op
            .url_resolvida(&linha(&[("id", DataValue::texto("   "))]))
            .unwrap_err()
            .to_string();
        assert!(em_branco.contains("a linha não tem id"), "{em_branco}");
    }

    /// A ordem é segurança, não escolha: o `%VAR%` é do endereço que o autor escreveu e é
    /// expandido antes de qualquer célula entrar no caminho. Valor digitado na grade com
    /// cara de variável tem de virar texto codificado — senão quem escreve `%SEGREDU%` numa
    /// célula faz a escrita falar com o ambiente de quem clica.
    #[test]
    fn celula_com_cara_de_variavel_nao_e_lida_como_variavel() {
        let op = operacao("PUT https://api.acme.test/clientes/{token}");
        let reg = linha(&[("token", DataValue::texto("%AETHER_TESTE_AUSENTE%"))]);
        let url = op.url_resolvida(&reg).unwrap();
        assert_eq!(
            url,
            "https://api.acme.test/clientes/%25AETHER_TESTE_AUSENTE%25"
        );
        assert_eq!(
            op.endereco(&reg).unwrap(),
            url,
            "sem %VAR% no endereço do autor, o enviado é o mesmo da prévia"
        );
    }

    #[test]
    fn a_previsao_mostra_o_endereco_como_o_autor_escreveu() {
        let op = operacao("PUT https://api.acme.test/%AETHER_TESTE_AUSENTE%/pedidos/{id}");
        assert_eq!(op.variaveis(), ["AETHER_TESTE_AUSENTE"]);
        let reg = linha(&[("id", DataValue::inteiro(1))]);
        assert_eq!(
            op.url_resolvida(&reg).unwrap(),
            "https://api.acme.test/%AETHER_TESTE_AUSENTE%/pedidos/1",
            "a prévia não toca no ambiente"
        );
        assert!(
            op.endereco(&reg).is_err(),
            "mandar de verdade sem a variável é recusa, não URL pela metade"
        );
    }

    #[test]
    fn apagar_e_o_unico_verbo_sem_corpo() {
        assert!(!operacao("DELETE https://api.acme.test/pedidos/{id}").manda_corpo());
        assert!(operacao("POST https://api.acme.test/pedidos").manda_corpo());
        assert!(operacao("PUT https://api.acme.test/pedidos/{id}").manda_corpo());
        assert!(operacao("PATCH https://api.acme.test/pedidos/{id}").manda_corpo());
    }

    #[test]
    fn pede_registro_e_tudo_menos_o_post() {
        for verbo in Verbo::todos() {
            assert_eq!(
                verbo.pede_registro(),
                verbo != Verbo::Post,
                "{}",
                verbo.rotulo()
            );
        }
    }
}
