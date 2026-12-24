//! Fonte de dados do projeto — o par `TClientDataSet` + `TDataSource` do Delphi.
//!
//! A fonte vive no manifesto `.aetherproj` porque é compartilhada entre telas: o
//! pedido aberto no cardápio e o pedido editado no cadastro são o mesmo registro.
//! O manifesto guarda o esquema e as linhas; o cursor vivo (próximo, anterior,
//! editar, postar) é do runtime.

use serde::{Deserialize, Serialize};

use crate::{AetherError, AppProject, ComponentNode, ComponentType, DesignDocument};

/// Teto do prazo de recarga: 24 h. Passou disso o número é erro de digitação, não
/// intenção — o `validate` do manifesto recusa com o teto na mensagem.
pub const TTL_MAXIMO: u32 = 86_400;

/// Tipos de coluna. Os nomes vão para o RON e para o código gerado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldType {
    Texto,
    Inteiro,
    Decimal,
    Data,
    Logico,
}

impl FieldType {
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Texto => "texto",
            Self::Inteiro => "inteiro",
            Self::Decimal => "decimal",
            Self::Data => "data",
            Self::Logico => "lógico",
        }
    }

    /// Chuta o tipo da coluna olhando os valores lidos.
    pub fn inferir(valores: &[String]) -> Self {
        let preenchidos: Vec<&str> = valores
            .iter()
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .collect();
        if preenchidos.is_empty() {
            return Self::Texto;
        }
        let logico = preenchidos.iter().all(|v| texto_logico(v).is_some());
        let inteiro = preenchidos.iter().all(|v| v.parse::<i64>().is_ok());
        if logico && !inteiro {
            return Self::Logico;
        }
        if inteiro {
            return Self::Inteiro;
        }
        if preenchidos
            .iter()
            .all(|v| v.replace(',', ".").parse::<f64>().is_ok())
        {
            return Self::Decimal;
        }
        if preenchidos.iter().all(|v| eh_data_iso(v)) {
            return Self::Data;
        }
        Self::Texto
    }
}

/// Um valor de célula. `Vazio` é o NULL da fonte: a linha existe, o campo não tem
/// conteúdo — o que um `Texto(String::new())` também parece, mas sem a intenção.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DataValue {
    Texto(String),
    Inteiro(i64),
    Decimal(f64),
    /// Data em ISO-8601 (`aaaa-mm-dd`) como string: a fonte não tem calendário próprio.
    Data(String),
    Logico(bool),
    Vazio,
}

impl DataValue {
    pub fn texto(v: &str) -> Self {
        Self::Texto(v.to_string())
    }

    pub fn inteiro(v: i64) -> Self {
        Self::Inteiro(v)
    }

    pub fn logico(v: bool) -> Self {
        Self::Logico(v)
    }

    pub fn decimal(v: f64) -> Self {
        Self::Decimal(v)
    }

    pub fn data(iso: &str) -> Self {
        Self::Data(iso.to_string())
    }

    /// Como o valor aparece na tela. `Vazio` é string vazia de propósito: ligar um
    /// Texto a um campo vazio limpa o rótulo do design em vez de deixar o antigo.
    pub fn texto_exibicao(&self) -> String {
        match self {
            Self::Texto(v) => v.clone(),
            Self::Inteiro(v) => v.to_string(),
            Self::Decimal(v) => format_decimal(*v),
            Self::Data(v) => v.clone(),
            Self::Logico(v) => if *v { "verdadeiro" } else { "falso" }.to_string(),
            Self::Vazio => String::new(),
        }
    }

    /// Número para Slider, total e ordenação. Texto de coluna numérica também conta.
    pub fn numero(&self) -> Option<f64> {
        match self {
            Self::Inteiro(v) => Some(*v as f64),
            Self::Decimal(v) if v.is_finite() => Some(*v),
            Self::Texto(t) => t.trim().replace(',', ".").parse().ok(),
            Self::Logico(v) => Some(if *v { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    pub fn booleano(&self) -> Option<bool> {
        match self {
            Self::Logico(v) => Some(*v),
            Self::Inteiro(v) => Some(*v != 0),
            Self::Texto(t) => texto_logico(t.trim()),
            _ => None,
        }
    }

    /// O valor como o mundo de fora o recebe: o JSON de uma API, peça por peça. Não é o
    /// texto da tela — `Logico` vai `true`/`false` e não erdadeiro\, `Decimal` não ganha
    /// separador de milhar, e `Vazio` sai da lista em vez de mandar string vazia: célula
    /// em branco é coluna sem valor, não coluna apagada.
    pub fn para_json(&self) -> ValorJson {
        match self {
            Self::Vazio => ValorJson::Ausente,
            Self::Logico(v) => ValorJson::Booleano(*v),
            Self::Inteiro(v) => ValorJson::Inteiro(*v),
            Self::Decimal(v) if v.is_finite() => ValorJson::Numero(*v),
            Self::Decimal(_) => ValorJson::Ausente,
            Self::Texto(v) | Self::Data(v) => ValorJson::Texto(v.clone()),
        }
    }

    /// O texto que identifica a linha num caminho de URL. `None` é linha sem o que
    /// escrever — quem monta o endereço recusa com nome em vez de mandar `/{Id}<`.
    pub fn no_caminho(&self) -> Option<String> {
        match self {
            Self::Vazio => None,
            Self::Logico(v) => Some(if *v { "true" } else { "false" }.to_string()),
            Self::Inteiro(v) => Some(v.to_string()),
            Self::Decimal(v) if v.is_finite() => Some(format_decimal(*v)),
            Self::Decimal(_) => None,
            Self::Texto(v) | Self::Data(v) => {
                let aparado = v.trim();
                (!aparado.is_empty()).then(|| aparado.to_string())
            }
        }
    }

    /// Converte o texto lido de um arquivo (ou digitado no IDE) para o tipo da coluna.
    /// O que não bate vira `Vazio` — importar um CSV torto não pode derrubar o app.
    pub fn analisar(tipo: FieldType, bruto: &str) -> Self {
        let bruto = bruto.trim();
        if bruto.is_empty() {
            return Self::Vazio;
        }
        match tipo {
            FieldType::Texto => Self::Texto(bruto.to_string()),
            FieldType::Inteiro => bruto
                .replace(',', "")
                .parse()
                .map_or(Self::Vazio, Self::Inteiro),
            FieldType::Decimal => {
                bruto
                    .replace(' ', "")
                    .replace(',', ".")
                    .parse()
                    .map_or(Self::Vazio, |v: f64| {
                        if v.is_finite() {
                            Self::Decimal(v)
                        } else {
                            Self::Vazio
                        }
                    })
            }
            FieldType::Data => Self::Data(bruto.to_string()),
            FieldType::Logico => bruto
                .parse::<bool>()
                .ok()
                .or_else(|| texto_logico(bruto))
                .map_or(Self::Vazio, Self::Logico),
        }
    }

    /// O valor cabe numa coluna deste tipo? `Vazio` cabe em todas.
    pub fn confunde_com(&self, tipo: FieldType) -> bool {
        match self {
            Self::Vazio => true,
            Self::Texto(_) => true,
            Self::Inteiro(_) => matches!(tipo, FieldType::Inteiro | FieldType::Decimal),
            Self::Decimal(v) => v.is_finite() && matches!(tipo, FieldType::Decimal),
            Self::Data(_) => matches!(tipo, FieldType::Data | FieldType::Texto),
            Self::Logico(_) => matches!(tipo, FieldType::Logico),
        }
    }
}

/// O escalar que uma célula vira em JSON. Mora no core porque é o tipo declarado no
/// manifesto que decide a forma, e quem manda (o `aether-data`) só traduz.
#[derive(Debug, Clone, PartialEq)]
pub enum ValorJson {
    /// Celula vazia: sai do corpo, em vez de mandar null ou string vazia e apagar a coluna.
    Ausente,
    Booleano(bool),
    Inteiro(i64),
    Numero(f64),
    Texto(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataField {
    pub nome: String,
    pub tipo: FieldType,
}

/// A fonte: esquema + linhas. `origem` diz de onde os dados vieram: pode ser uma
/// nota de exibição ou um conector que o IDE e o app gerado abrem de verdade
/// (`crate::connector::Conector`) — as linhas importadas sempre moram no
/// manifesto, então o desenho continua legível com o arquivo externo ausente.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataSource {
    pub nome: String,
    pub campos: Vec<DataField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linhas: Vec<Vec<DataValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
    /// Segundos que uma leitura do conector vale. Ausente é fonte parada: o desenho
    /// continua mandando, mesmo com a origem escrita.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl: Option<u32>,
    /// A operação que escreve de volta na origem REST — `POST https://api/pedidos`,
    /// `PUT https://api/pedidos/{id}`. Ausente é fonte só de leitura, que é o que toda
    /// origem REST sempre foi: o Aether não adivinha o caminho de escrita de uma API.
    /// Mora no manifesto, junto da origem, porque é dado do projeto — não de uma tela.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escrita: Option<String>,
}

/// Ligação de um componente a um campo, como `DataSource` + `DataField` no Delphi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataBind {
    pub fonte: String,
    pub campo: String,
}

/// O movimento de cursor que uma ação faz na fonte — os botões do `DBNavigator`
/// do Delphi, agora declarados no designer em vez de escritos à mão no handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorOp {
    Primeiro,
    Anterior,
    Proximo,
    Ultimo,
    /// Linha nova em branco: o usuário preenche e a ação posta.
    Acrescentar,
    /// Grava a linha em edição.
    Postar,
    /// Desfaz o que não foi postado.
    Reverter,
}

impl CursorOp {
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Primeiro => "primeiro",
            Self::Anterior => "anterior",
            Self::Proximo => "próximo",
            Self::Ultimo => "último",
            Self::Acrescentar => "acrescentar",
            Self::Postar => "postar",
            Self::Reverter => "reverter",
        }
    }

    pub fn todos() -> [Self; 7] {
        [
            Self::Primeiro,
            Self::Anterior,
            Self::Proximo,
            Self::Ultimo,
            Self::Acrescentar,
            Self::Postar,
            Self::Reverter,
        ]
    }
}

/// Ação de cursor amarrada a uma fonte do projeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorAction {
    pub fonte: String,
    pub op: CursorOp,
}

impl CursorAction {
    pub fn novo(fonte: &str, op: CursorOp) -> Self {
        Self {
            fonte: fonte.to_string(),
            op,
        }
    }
}

/// Componentes que sabem mostrar ou editar o campo de uma fonte. No `ListView` e no
/// `ComboBox` o campo não é uma célula: é a coluna inteira, uma linha por registro — e
/// a linha marcada é o cursor da fonte, do jeito do DBGrid e do DBLookupComboBox.
pub fn aceita_ligacao(tipo: &ComponentType) -> bool {
    matches!(
        tipo,
        ComponentType::Text
            | ComponentType::TextInput
            | ComponentType::Memo
            | ComponentType::CheckBox
            | ComponentType::Switch
            | ComponentType::Slider
            | ComponentType::ListView
            | ComponentType::ComboBox
    )
}

fn nome_valido(nome: &str) -> bool {
    !nome.is_empty() && nome.len() <= crate::project::MAX_NAME && crate::project::valid_ident(nome)
}

fn texto_logico(v: &str) -> Option<bool> {
    match v.to_lowercase().as_str() {
        "1" | "true" | "verdadeiro" | "sim" | "s" => Some(true),
        "0" | "false" | "falso" | "não" | "nao" | "n" => Some(false),
        _ => None,
    }
}

fn eh_data_iso(v: &str) -> bool {
    let partes: Vec<&str> = v.split('-').collect();
    partes.len() == 3
        && partes[0].len() == 4
        && partes[1].len() == 2
        && partes[2].len() == 2
        && partes.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
}

fn format_decimal(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let t = format!("{v:.6}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl DataSource {
    pub fn new(nome: &str) -> Self {
        Self {
            nome: nome.to_string(),
            campos: Vec::new(),
            linhas: Vec::new(),
            origem: None,
            ttl: None,
            escrita: None,
        }
    }

    pub fn with_field(mut self, campo: &str, tipo: FieldType) -> Self {
        self.campos.push(DataField {
            nome: campo.to_string(),
            tipo,
        });
        self
    }

    pub fn with_origem(mut self, origem: &str) -> Self {
        self.origem = Some(origem.to_string());
        self
    }

    /// Prazo da leitura. Zero é «parada», não prazo curto: o autor escreve `ttl: 0`
    /// para desligar a recarga sem apagar o número do manifesto.
    pub fn with_ttl(mut self, segundos: u32) -> Self {
        self.ttl = (segundos > 0).then_some(segundos);
        self
    }

    /// Declara a operação que escreve de volta na origem. Texto vazio volta a ser fonte
    /// só de leitura.
    pub fn with_escrita(mut self, operacao: &str) -> Self {
        let texto = operacao.trim();
        self.escrita = (!texto.is_empty()).then(|| texto.to_string());
        self
    }

    /// A operação como o autor a escreveu, já lida. `Err` é operação torta no manifesto:
    /// melhor o IDE apontar na hora do que o aperto do botão não fazer nada.
    pub fn operacao(&self) -> Result<Option<crate::Operacao>, crate::AetherError> {
        crate::Operacao::analisar(self.escrita.as_deref().unwrap_or(""))
    }

    /// A linha como as colunas da fonte a nomeiam: é o que vira corpo de API e o que
    /// preenche o `{campo}` do endereço. Fora da faixa é lista vazia, não pânico.
    pub fn registro(&self, linha: usize) -> Vec<(String, DataValue)> {
        let Some(valores) = self.linhas.get(linha) else {
            return Vec::new();
        };
        self.campos
            .iter()
            .enumerate()
            .map(|(casa, campo)| {
                (
                    campo.nome.clone(),
                    valores.get(casa).cloned().unwrap_or(DataValue::Vazio),
                )
            })
            .collect()
    }

    /// Quantos segundos a leitura vale, ou `None` quando a fonte é parada.
    pub fn prazo(&self) -> Option<u32> {
        self.ttl.filter(|segundos| *segundos > 0)
    }

    /// Fonte viva: tem conector que reabre e tem prazo. Sem origem o prazo não tem o
    /// que recarregar — nota de exibição não se recarrega.
    pub fn viva(&self) -> bool {
        self.origem.is_some() && self.prazo().is_some()
    }

    pub fn field_index(&self, campo: &str) -> Option<usize> {
        self.campos.iter().position(|f| f.nome == campo)
    }

    /// Nome livre entre as fontes do projeto: `pedido`, `pedido2`, `pedido3`, …
    pub fn proximo_nome(existentes: &[String], base: &str) -> String {
        let raiz = crate::project::snake_ident(base);
        let mut candidato = raiz.clone();
        let mut n = 2;
        while existentes.iter().any(|e| e == &candidato) {
            candidato = format!("{raiz}{n}");
            n += 1;
        }
        candidato
    }

    /// Importa CSV: a primeira linha dá os nomes das colunas e os valores dizem o
    /// tipo de cada uma. Aceita aspas, `""` escapado e separador `,` ou `;`.
    pub fn from_csv(nome: &str, conteudo: &str) -> Result<Self, AetherError> {
        let linhas = ler_csv(conteudo);
        let Some((cabecalho, corpo)) = linhas.split_first() else {
            return Err(AetherError::InvalidDocument(
                "o CSV não tem a linha de cabeçalho".into(),
            ));
        };
        let corpo: Vec<Vec<Option<String>>> = corpo
            .iter()
            .map(|l| l.iter().cloned().map(Some).collect())
            .collect();
        Self::montar(nome, cabecalho, &corpo)
    }

    /// Monta esquema + linhas a partir de nomes de coluna e valores em texto — a
    /// mesma regra do CSV, usada pelo SQLite e pelo REST para o autor ver em todo
    /// conector o mesmo nome de coluna e o mesmo chute de tipo.
    ///
    /// Celula vazia é `None`: coluna que a origem não tem não vira texto `"None"`
    /// na tela, vira o vazio que o `DBText` do Delphi mostra em branco.
    pub fn montar(
        nome: &str,
        cabecalho: &[String],
        corpo: &[Vec<Option<String>>],
    ) -> Result<Self, AetherError> {
        if cabecalho.iter().any(|c| c.trim().is_empty()) {
            return Err(AetherError::InvalidDocument(
                "tem coluna sem nome na origem dos dados".into(),
            ));
        }
        let mut fonte = Self::new(crate::project::snake_ident(nome).as_str());
        for (i, campo) in cabecalho.iter().enumerate() {
            let valores: Vec<String> = corpo
                .iter()
                .filter_map(|l| l.get(i).cloned().flatten())
                .collect();
            // O nome é do usuário: "Cliente do mês" vira coluna que o código aceita.
            let raiz = crate::project::snake_ident(campo.trim());
            let mut nome_coluna = if raiz.is_empty() {
                format!("coluna{}", i + 1)
            } else {
                raiz
            };
            let mut n = 2;
            while fonte.field_index(&nome_coluna).is_some() {
                nome_coluna = format!("{}{n}", crate::project::snake_ident(campo.trim()));
                n += 1;
            }
            fonte.campos.push(DataField {
                nome: nome_coluna,
                tipo: FieldType::inferir(&valores),
            });
        }
        for valores in corpo {
            // Linha torta (coluna de menos ou a mais) não importa: a origem é do usuário.
            if valores.len() != fonte.campos.len() {
                continue;
            }
            let linha = fonte
                .campos
                .iter()
                .zip(valores)
                .map(|(campo, bruto)| match bruto.as_deref() {
                    Some(bruto) => DataValue::analisar(campo.tipo, bruto),
                    None => DataValue::Vazio,
                })
                .collect();
            fonte.linhas.push(linha);
        }
        Ok(fonte)
    }

    /// Devolve o CSV da fonte, no formato que `from_csv` lê.
    pub fn para_csv(&self) -> String {
        let nomes: Vec<String> = self.campos.iter().map(|c| csv_campo(&c.nome)).collect();
        let mut out = format!("{}\n", nomes.join(","));
        for linha in &self.linhas {
            let celulas: Vec<String> = linha
                .iter()
                .map(|v| csv_campo(&v.texto_exibicao()))
                .collect();
            out.push_str(&celulas.join(","));
            out.push('\n');
        }
        out
    }

    /// Adiciona uma linha pelo texto cru de cada coluna, convertendo pelo tipo.
    /// O que falta vira `Vazio` para a fonte nunca ficar com linha de largura errada.
    pub fn push_bruto(&mut self, valores: &[&str]) {
        let linha = self
            .campos
            .iter()
            .enumerate()
            .map(|(i, campo)| match valores.get(i) {
                Some(bruto) => DataValue::analisar(campo.tipo, bruto),
                None => DataValue::Vazio,
            })
            .collect();
        self.linhas.push(linha);
    }

    /// Valor de uma célula por nome de coluna.
    pub fn valor(&self, linha: usize, campo: &str) -> Option<&DataValue> {
        let coluna = self.field_index(campo)?;
        self.linhas.get(linha)?.get(coluna)
    }

    pub fn texto(&self, linha: usize, campo: &str) -> String {
        self.valor(linha, campo)
            .map(DataValue::texto_exibicao)
            .unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), AetherError> {
        if !nome_valido(&self.nome) {
            return Err(AetherError::InvalidDocument(format!(
                "nome de fonte inválido: {}",
                self.nome
            )));
        }
        if self.campos.is_empty() {
            return Err(AetherError::InvalidDocument(format!(
                "a fonte {} não tem colunas",
                self.nome
            )));
        }
        let mut nomes = std::collections::HashSet::new();
        for campo in &self.campos {
            if !nome_valido(&campo.nome) {
                return Err(AetherError::InvalidDocument(format!(
                    "nome de coluna inválido: {} em {}",
                    campo.nome, self.nome
                )));
            }
            if !nomes.insert(campo.nome.as_str()) {
                return Err(AetherError::InvalidDocument(format!(
                    "coluna repetida: {} em {}",
                    campo.nome, self.nome
                )));
            }
        }
        for (i, linha) in self.linhas.iter().enumerate() {
            if linha.len() != self.campos.len() {
                return Err(AetherError::InvalidDocument(format!(
                    "a linha {i} de {} tem {} valores para {} colunas",
                    self.nome,
                    linha.len(),
                    self.campos.len()
                )));
            }
            for (campo, valor) in self.campos.iter().zip(linha) {
                if !valor.confunde_com(campo.tipo) {
                    return Err(AetherError::InvalidDocument(format!(
                        "{}.{} = \"{}\" não cabe numa coluna {}",
                        self.nome,
                        campo.nome,
                        valor.texto_exibicao(),
                        campo.tipo.rotulo()
                    )));
                }
            }
        }
        // Um prazo absurdo é erro de digitação (`ttl: 300000` quando se quis 300), e o
        // painel ia recarregar o conector para sempre sem ninguém ver.
        if let Some(segundos) = self.ttl
            && segundos > TTL_MAXIMO
        {
            return Err(AetherError::InvalidDocument(format!(
                "o ttl de {} é {} segundos, acima do teto de {TTL_MAXIMO}",
                self.nome, segundos
            )));
        }
        // A operação é lida na validação, não no aperto do botão: manifesto gravado com
        // «PUT https://…» torto tem de doer no IDE, onde o autor ainda vê o que escreveu.
        if let Some(operacao) = self.operacao()? {
            let algum = |texto: &str| {
                AetherError::InvalidDocument(format!(
                    "a operação de {} («{}») {texto}",
                    self.nome,
                    operacao.escrever()
                ))
            };
            let origem = self
                .origem
                .as_deref()
                .and_then(|origem| crate::Conector::analisar(origem).ok())
                .flatten();
            if !matches!(origem, Some(crate::Conector::Http { .. })) {
                return Err(algum(
                    "não tem onde escrever — a operação só vale em origem `https:`, que é o conector com endereço e verbo",
                ));
            }
            for marcador in operacao.marcadores() {
                if self.field_index(&marcador).is_none() {
                    return Err(algum(&format!(
                        "pede {{{marcador}}}, e a fonte não tem essa coluna"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Uma ligação encontrada num documento, com o componente de origem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindFlow {
    pub component: String,
    pub bind: DataBind,
}

/// Ligações do documento, em ordem de árvore.
pub fn data_binds(doc: &DesignDocument) -> Vec<BindFlow> {
    fn walk(node: &ComponentNode, out: &mut Vec<BindFlow>) {
        if let Some(bind) = &node.data_bind {
            out.push(BindFlow {
                component: node.name.clone().unwrap_or_default(),
                bind: bind.clone(),
            });
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.root, &mut out);
    out
}

impl AppProject {
    pub fn fonte(&self, nome: &str) -> Option<&DataSource> {
        self.sources.iter().find(|f| f.nome == nome)
    }

    pub fn fonte_mut(&mut self, nome: &str) -> Option<&mut DataSource> {
        self.sources.iter_mut().find(|f| f.nome == nome)
    }

    pub fn next_source_name(&self, base: &str) -> String {
        let nomes: Vec<String> = self.sources.iter().map(|s| s.nome.clone()).collect();
        DataSource::proximo_nome(&nomes, base)
    }

    /// Ligações que apontam fonte ou coluna que não existem no projeto — o mesmo
    /// cuidado que `dangling_navs` tem com destino de tela.
    pub fn dangling_binds<'a>(&self, binds: &'a [BindFlow]) -> Vec<&'a BindFlow> {
        binds
            .iter()
            .filter(|flow| {
                self.fonte(&flow.bind.fonte)
                    .is_none_or(|fonte| fonte.field_index(&flow.bind.campo).is_none())
            })
            .collect()
    }

    /// Quantas telas usam cada fonte — o painel mostra para não apagar em silêncio.
    pub fn fonte_em_uso(&self, docs: &[(String, DesignDocument)], nome: &str) -> usize {
        docs.iter()
            .filter(|(_, doc)| data_binds(doc).iter().any(|flow| flow.bind.fonte == nome))
            .count()
    }

    pub fn validate_sources(&self) -> Result<(), AetherError> {
        let mut nomes = std::collections::HashSet::new();
        for fonte in &self.sources {
            fonte.validate()?;
            if !nomes.insert(fonte.nome.as_str()) {
                return Err(AetherError::InvalidDocument(format!(
                    "fonte repetida: {}",
                    fonte.nome
                )));
            }
        }
        Ok(())
    }
}

/// Leitor de CSV pequeno e honesto: aspas envolvente, `""` escapado, linha `\n` ou
/// `\r\n` e separador `,` ou `;` (planilha brasileira).
fn ler_csv(conteudo: &str) -> Vec<Vec<String>> {
    let separador = if conteudo
        .lines()
        .next()
        .is_some_and(|l| !l.contains(',') && l.contains(';'))
    {
        ';'
    } else {
        ','
    };
    let mut linhas: Vec<Vec<String>> = Vec::new();
    let mut atual: Vec<String> = Vec::new();
    let mut campo = String::new();
    let mut entre_aspas = false;
    let mut letras = conteudo.chars().peekable();
    while let Some(c) = letras.next() {
        if entre_aspas {
            if c == '"' {
                if letras.peek() == Some(&'"') {
                    campo.push('"');
                    letras.next();
                } else {
                    entre_aspas = false;
                }
            } else {
                campo.push(c);
            }
            continue;
        }
        if c == '"' {
            entre_aspas = true;
        } else if c == separador {
            atual.push(std::mem::take(&mut campo));
        } else if c == '\r' {
            // O par \r\n já foi partido pelo \n; \r sozinho de Mac antigo não existe aqui.
        } else if c == '\n' {
            atual.push(std::mem::take(&mut campo));
            linhas.push(std::mem::take(&mut atual));
        } else {
            campo.push(c);
        }
    }
    if !campo.is_empty() || !atual.is_empty() {
        atual.push(campo);
        linhas.push(atual);
    }
    linhas.retain(|l| !(l.len() == 1 && l[0].trim().is_empty()));
    linhas
}

fn csv_campo(v: &str) -> String {
    if v.contains([',', ';', '"', '\n']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}
