//! A escrita de volta em tabela — o laço que fecha o CRUD do Delphi.
//!
//! [`crate::fonte`] abre o banco e desenha a grade; este módulo faz o caminho contrário: a
//! grade editada volta para a tabela que é a origem dela, linha por linha, encontrada pela
//! chave que **o próprio banco declara** — `PRAGMA table_info` no SQLite, `SQLColumns` +
//! `SQLPrimaryKeys` no ODBC. O Aether não tem dicionário de esquema alheio nem adivinha
//! qual coluna é a identidade de um registro.
//!
//! Quatro regras mandam aqui:
//!
//! * **Só tabela inteira.** `sqlite:loja.db#pedidos` e `odbc:DSN#dbo.pedidos` recebem
//!   escrita; um `SELECT` não, porque com `WHERE` a fonte é um recorte do mundo e
//!   reconciliar o recorte contra o mundo apagaria tudo que o `WHERE` escondeu. A recusa sai
//!   antes de abrir conexão com qualquer banco.
//! * **Uma coluna de chave, e é o banco que diz qual.** Sem chave não há como saber qual
//!   linha é qual — gravaria cópia em vez de edição. Chave composta é recusada com a mesma
//!   frase dos dois lados: as duas pontas do laço têm de concordar no que é gravável.
//! * **Compara-se pelo que a grade mostra, escreve-se pelo tipo da coluna.** Se uma linha
//!   mudou é `chave_de`/`chave_celula` — a mesma conversão que a leitura fez — então o banco
//!   que devolve `-1` para um *SIM/NÃO* ou `2026-01-05 00:00:00` para uma data não faz de
//!   cada linha uma escrita nova. O valor que sai segue `afinidade` da coluna declarada,
//!   para entrar no banco na forma dele.
//! * **Ou tudo ou nada.** `UPDATE`, `INSERT` e `DELETE` numa transação só, todo valor como
//!   parâmetro ligado — célula de fonte nunca é concatenada em SQL — e o `ensaiar` conta sem
//!   escrever.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use aether_core::{Conector, DataField, DataSource, DataValue, FieldType};

use crate::{celula_sqlite, conector, encontrar, exigir_tamanho};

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

/// Grava a fonte de volta na tabela que é a origem dela — SQLite no arquivo do projeto ou
/// banco de fora pelo ODBC — sempre por tabela inteira e pela chave primária do catálogo.
pub fn gravar(origem: &str, fonte: &DataSource, base: &Path) -> Result<Gravacao, String> {
    reconciliar(origem, fonte, base, false)
}

/// O que `gravar` faria, sem tocar no banco. Saber que a escrita apaga três linhas é
/// informação que o aperto no botão não deve dar só depois.
pub fn ensaiar(origem: &str, fonte: &DataSource, base: &Path) -> Result<Gravacao, String> {
    reconciliar(origem, fonte, base, true)
}

/// Despacho: cada conector de tabela tem o seu aplicador; os outros não são tabela.
fn reconciliar(
    origem: &str,
    fonte: &DataSource,
    base: &Path,
    ensaio: bool,
) -> Result<Gravacao, String> {
    // `%VAR%` vira valor aqui, na abertura — o manifesto guarda o marcador.
    let plano = conector(origem)?.expandido().map_err(|e| e.to_string())?;
    match &plano {
        Conector::Sqlite { arquivo, consulta } => {
            reconciliar_sqlite(fonte, base, arquivo, consulta, ensaio)
        }
        Conector::Odbc { conexao, consulta } => reconciliar_odbc(fonte, conexao, consulta, ensaio),
        _ => Err(format!(
            "tabela inteira recebe escrita por tabela — «{origem}» não é \
             sqlite:arquivo.db#tabela nem odbc:DSN#tabela"
        )),
    }
}

/// O banco de destino manda no dialeto: como se escreve um nome.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dialeto {
    Sqlite,
    /// Entre dialectos de ODBC só o nome nu é entendido igual: `[x]` é Jet e SQL Server,
    /// `"` é SQLite e Postgres. O `Conector` já restringiu o nome a letra, dígito, `_` e
    /// ponto — palavra reservada no nome da coluna é o driver quem denuncia, com nome.
    Odbc,
}

impl Dialeto {
    fn nome(self, texto: &str) -> String {
        match self {
            Self::Sqlite => format!("\"{}\"", identificador(texto)),
            Self::Odbc => texto.to_string(),
        }
    }
}

/// Uma coluna da tabela, como o catálogo do banco a descreve.
#[derive(Clone, Debug)]
struct Coluna {
    nome: String,
    /// Tipo declarado no `CREATE TABLE` — `INTEGER`, `VARCHAR`, `YESNO`…; vazio é coluna
    /// sem tipo declarado.
    tipo: String,
    /// Posição na chave primária; 0 é coluna fora da chave.
    chave: i64,
}

/// O tipo declarado decide como a célula entra no banco. O SQLite tem cinco afinidades e
/// só três interessam aqui. Os nomes do catálogo do ODBC caem nos mesmos três baldes, e
/// `DECIMAL`/`NUMERIC` junto de `REAL` é o que impede `1.50` de virar escrita em cima de
/// `1.5`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Afinidade {
    Inteira,
    Real,
    Texto,
}

fn afinidade(tipo_db: &str) -> Afinidade {
    let tipo = tipo_db.to_lowercase();
    if tipo.contains("int") {
        Afinidade::Inteira
    } else if tipo.contains("real")
        || tipo.contains("floo")
        || tipo.contains("doub")
        || tipo.contains("decim")
        || tipo.contains("numer")
    {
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

/// O valor de uma célula pronto para virar parâmetro, em qualquer banco. `Nulo` carrega a
/// afinidade porque um `NULL` sem tipo é pergunta que o driver não sabe responder: a
/// ligação precisa saber de que espécie é o vazio.
#[derive(Clone, PartialEq, Debug)]
enum Ligadura {
    Nulo(Afinidade),
    Inteiro(i64),
    Real(f64),
    Texto(String),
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
    let Some(bruto) = bruto else {
        return chave_de(&DataValue::Vazio, campo.tipo);
    };
    let bruto = bruto.trim();
    let valor = match campo.tipo {
        // Access escreve `-1` para SIM e `0` para NÃO, SQL Server escreve `1`. `analisar`
        // não adivinha que número é lógico, e um `-1` lido como vazio seria escrito em
        // todas as linhas da tabela no primeiro «gravar».
        FieldType::Logico => match bruto.parse::<f64>() {
            Ok(n) if n.is_finite() => DataValue::Logico(n != 0.0),
            _ => DataValue::analisar(campo.tipo, bruto),
        },
        // A mesma meia-noite com a hora escrita: `2026-01-05 00:00:00` é o dia que o autor
        // pôs na grade, não um valor diferente.
        FieldType::Data => {
            DataValue::analisar(campo.tipo, bruto.strip_suffix(" 00:00:00").unwrap_or(bruto))
        }
        outro => DataValue::analisar(outro, bruto),
    };
    chave_de(&valor, campo.tipo)
}

/// A célula da linha do banco como texto, para a chave e para o `WHERE`.
fn celula(linha: &[Option<String>], coluna: usize) -> Option<&str> {
    linha.get(coluna).and_then(|c| c.as_deref())
}

/// O valor da fonte como parâmetro, pelo tipo declarado da coluna do banco. Guardar `1`
/// numa coluna `INTEGER` e `"1"` numa `TEXT` é o que faz a próxima leitura bater com a
/// chave que a grade mostra.
fn ligar(valor: &DataValue, tipo_db: &str) -> Ligadura {
    let afinidade = afinidade(tipo_db);
    use Ligadura as L;
    match afinidade {
        Afinidade::Inteira => match valor {
            DataValue::Vazio => L::Nulo(afinidade),
            DataValue::Inteiro(i) => L::Inteiro(*i),
            DataValue::Decimal(f) if f.is_finite() && f.fract() == 0.0 => L::Inteiro(*f as i64),
            DataValue::Decimal(f) if f.is_finite() => L::Real(*f),
            DataValue::Decimal(_) => L::Nulo(afinidade),
            DataValue::Logico(b) => L::Inteiro(i64::from(*b)),
            DataValue::Texto(t) => match t.trim().parse::<i64>() {
                Ok(i) => L::Inteiro(i),
                Err(_) => L::Texto(t.clone()),
            },
            DataValue::Data(t) => L::Texto(t.clone()),
        },
        Afinidade::Real => match valor {
            DataValue::Vazio => L::Nulo(afinidade),
            DataValue::Inteiro(i) => L::Real(*i as f64),
            DataValue::Decimal(f) if f.is_finite() => L::Real(*f),
            DataValue::Decimal(_) => L::Nulo(afinidade),
            DataValue::Logico(b) => L::Real(f64::from(*b)),
            DataValue::Texto(t) => match t.trim().parse::<f64>() {
                Ok(f) if f.is_finite() => L::Real(f),
                _ => L::Texto(t.clone()),
            },
            DataValue::Data(t) => L::Texto(t.clone()),
        },
        Afinidade::Texto => match valor {
            DataValue::Vazio => L::Nulo(afinidade),
            DataValue::Texto(t) => L::Texto(t.clone()),
            DataValue::Data(t) => L::Texto(t.clone()),
            DataValue::Inteiro(i) => L::Texto(i.to_string()),
            DataValue::Decimal(f) => L::Texto(f.to_string()),
            DataValue::Logico(b) => L::Texto(if *b { "true" } else { "false" }.to_string()),
        },
    }
}

/// A célula que o banco devolveu como parâmetro de `WHERE`. É o valor cru, no tipo da
/// coluna: o `UPDATE` e o `DELETE` têm de casar com o que está gravado, não com o que a
/// grade mostra.
fn ligar_chave(bruto: Option<&str>, tipo_db: &str) -> Ligadura {
    let afinidade = afinidade(tipo_db);
    let Some(bruto) = bruto else {
        return Ligadura::Nulo(afinidade);
    };
    match afinidade {
        Afinidade::Inteira => match bruto.trim().parse::<i64>() {
            Ok(inteiro) => Ligadura::Inteiro(inteiro),
            Err(_) => Ligadura::Texto(bruto.to_string()),
        },
        Afinidade::Real => match bruto.trim().parse::<f64>() {
            Ok(decimal) if decimal.is_finite() => Ligadura::Real(decimal),
            _ => Ligadura::Texto(bruto.to_string()),
        },
        Afinidade::Texto => Ligadura::Texto(bruto.to_string()),
    }
}

/// Um movimento da reconciliação, já com os valores ligados mas ainda sem banco.
#[derive(Debug)]
enum Movimento {
    Atualizar {
        chave: Ligadura,
        valores: Vec<Ligadura>,
    },
    Inserir {
        valores: Vec<Ligadura>,
    },
    Remover {
        chave: Ligadura,
    },
}

/// O SQL das três escritas, montado uma vez só, no dialeto da origem.
struct Sql {
    atualizar: Option<String>,
    inserir: String,
    remover: String,
}

/// O que a reconciliação sabe do banco antes de comparar uma linha: as colunas, qual delas
/// é a chave, e qual campo da fonte é qual coluna.
#[derive(Debug)]
struct Esquema {
    tabela: String,
    colunas: Vec<Coluna>,
    /// Par (campo da fonte, coluna da tabela) na ordem em que o `INSERT` escreve.
    pares: Vec<(usize, usize)>,
    /// Posição, em `colunas`, da coluna de chave.
    chave_coluna: usize,
    /// Posição, em `fonte.campos`, do campo que carrega a chave.
    chave_fonte: usize,
    /// Falso quando a fonte só tem a coluna de chave: aí não há `SET` que escrever.
    tem_set: bool,
}

impl Esquema {
    fn nome(&self, coluna: usize) -> &str {
        &self.colunas[coluna].nome
    }

    fn tipo(&self, coluna: usize) -> &str {
        &self.colunas[coluna].tipo
    }
}

/// A reconciliação decidida: o que mudou, o SQL de cada movimento e o resumo que o autor vê
/// antes do aperto.
struct Plano {
    gravacao: Gravacao,
    sql: Sql,
    movimentos: Vec<Movimento>,
}

/// O mapa do banco em colunas, chave e pares fonte↔tabela. Puro: quem traz as `colunas` é o
/// catálogo de cada conector, e nada aqui depende de banco vivo.
fn esquema_de(fonte: &DataSource, tabela: &str, colunas: Vec<Coluna>) -> Result<Esquema, String> {
    let chaves: Vec<usize> = colunas
        .iter()
        .enumerate()
        .filter(|(_, c)| c.chave > 0)
        .map(|(i, _)| i)
        .collect();
    match chaves.len() {
        0 => {
            return Err(format!(
                "\"{tabela}\" não tem chave primária — sem ela o Aether não sabe qual linha é \
                 qual e gravar viraria cópia; declare uma PRIMARY KEY na tabela"
            ));
        }
        1 => {}
        _ => {
            return Err(format!(
                "\"{tabela}\" tem chave composta de {} colunas — o Aether só grava em tabela \
                 com uma chave primária",
                chaves.len()
            ));
        }
    }
    let chave_coluna = chaves[0];

    // Os nomes da fonte saíram de `DataSource::montar` sobre as mesmas colunas, então
    // refazer a montagem dá o par nome-da-tabela → nome-da-fonte sem chute de string.
    let nomes: Vec<String> = colunas.iter().map(|c| c.nome.clone()).collect();
    let referencia = DataSource::montar(&fonte.nome, &nomes, &[]).map_err(|e| e.to_string())?;
    let mut pares: Vec<(usize, usize)> = Vec::with_capacity(fonte.campos.len());
    for (campo, nome) in fonte.campos.iter().enumerate() {
        let Some(coluna) = referencia.campos.iter().position(|c| c.nome == nome.nome) else {
            return Err(format!(
                "a tabela \"{tabela}\" não tem a coluna do campo \"{}\" — recarregue as \
                 linhas antes de gravar",
                nome.nome
            ));
        };
        pares.push((campo, coluna));
    }
    let chave_fonte = pares
        .iter()
        .position(|&(_, coluna)| coluna == chave_coluna)
        .ok_or_else(|| {
            format!(
                "a fonte não tem a coluna de chave \"{}\" — sem ela não há o que reconciliar",
                colunas[chave_coluna].nome
            )
        })?;
    if fonte.linhas.iter().any(|l| l.len() != fonte.campos.len()) {
        return Err("a fonte tem linha com largura diferente do esquema".into());
    }
    let tem_set = pares.iter().any(|&(_, coluna)| coluna != chave_coluna);
    Ok(Esquema {
        tabela: tabela.to_string(),
        colunas,
        pares,
        chave_coluna,
        chave_fonte,
        tem_set,
    })
}

/// As chaves da fonte, com as recusas que não dependem do banco: linha sem chave e chave
/// repetida. Chamada antes de qualquer leitura, para um manifesto torto não abrir conexão.
fn chaves_da_fonte(fonte: &DataSource, es: &Esquema) -> Result<HashMap<String, usize>, String> {
    let campo = &fonte.campos[es.chave_fonte];
    let mut chaves: HashMap<String, usize> = HashMap::with_capacity(fonte.linhas.len());
    for (indice, linha) in fonte.linhas.iter().enumerate() {
        let chave = chave_de(&linha[es.chave_fonte], campo.tipo);
        if chave.is_empty() {
            return Err(format!(
                "a linha {} da fonte não tem chave em \"{}\" — sem chave não há o que gravar",
                indice + 1,
                es.nome(es.chave_coluna)
            ));
        }
        if chaves.contains_key(&chave) {
            return Err(format!(
                "a fonte tem duas linhas com a chave «{chave}» de \"{}\"",
                es.nome(es.chave_coluna)
            ));
        }
        chaves.insert(chave, indice);
    }
    Ok(chaves)
}

/// A comparação das duas metades. `linhas_db` são as linhas da tabela na mesma ordem de
/// `es.colunas`, todas como texto — o que o banco devolve.
fn planejar(
    fonte: &DataSource,
    es: &Esquema,
    linhas_db: &[Vec<Option<String>>],
    chaves_fonte: HashMap<String, usize>,
    dialeto: Dialeto,
) -> Plano {
    let chave_campo = &fonte.campos[es.chave_fonte];
    let mut posicoes: HashMap<String, usize> = HashMap::with_capacity(linhas_db.len());
    for (pos, db) in linhas_db.iter().enumerate() {
        let chave = chave_celula(celula(db, es.chave_coluna), chave_campo);
        posicoes.entry(chave).or_insert(pos);
    }

    let mut movimentos: Vec<Movimento> = Vec::new();
    let (mut atualizadas, mut inseridas, mut removidas) = (0, 0, 0);
    for linha in &fonte.linhas {
        let chave = chave_de(&linha[es.chave_fonte], chave_campo.tipo);
        match posicoes.get(&chave) {
            Some(&pos) => {
                let db = &linhas_db[pos];
                // Só escreve quem mudou, medido pelo que a grade mostra: contar como
                // atualizada a linha que já estava igual enche o resumo de escrita que não
                // aconteceu, e um banco que formata `1` como `-1` reescreveria tudo.
                let mudou = es.tem_set
                    && es.pares.iter().any(|&(campo, coluna)| {
                        let campo_ref = &fonte.campos[campo];
                        chave_de(&linha[campo], campo_ref.tipo)
                            != chave_celula(celula(db, coluna), campo_ref)
                    });
                if !mudou {
                    continue;
                }
                // A chave sai do `SET`: o `WHERE` já crava em qual linha a escrita cai.
                let valores = es
                    .pares
                    .iter()
                    .filter(|&&(_, coluna)| coluna != es.chave_coluna)
                    .map(|&(campo, coluna)| ligar(&linha[campo], es.tipo(coluna)))
                    .collect();
                movimentos.push(Movimento::Atualizar {
                    chave: ligar_chave(celula(db, es.chave_coluna), es.tipo(es.chave_coluna)),
                    valores,
                });
                atualizadas += 1;
            }
            None => {
                let valores = es
                    .pares
                    .iter()
                    .map(|&(campo, coluna)| ligar(&linha[campo], es.tipo(coluna)))
                    .collect();
                movimentos.push(Movimento::Inserir { valores });
                inseridas += 1;
            }
        }
    }
    for db in linhas_db {
        let chave = chave_celula(celula(db, es.chave_coluna), chave_campo);
        if chaves_fonte.contains_key(&chave) {
            continue;
        }
        movimentos.push(Movimento::Remover {
            chave: ligar_chave(celula(db, es.chave_coluna), es.tipo(es.chave_coluna)),
        });
        removidas += 1;
    }

    Plano {
        gravacao: Gravacao {
            tabela: es.tabela.clone(),
            atualizadas,
            inseridas,
            removidas,
        },
        sql: sql_do(es, dialeto),
        movimentos,
    }
}

/// Os três comandos, no dialeto da origem. Uma vez só: o que muda entre movimentos são os
/// parâmetros, nunca o texto.
fn sql_do(es: &Esquema, dialeto: Dialeto) -> Sql {
    let tabela = dialeto.nome(&es.tabela);
    let chave = dialeto.nome(es.nome(es.chave_coluna));
    let lista = es
        .pares
        .iter()
        .map(|&(_, coluna)| dialeto.nome(es.nome(coluna)))
        .collect::<Vec<_>>()
        .join(", ");
    let set = es
        .pares
        .iter()
        .filter(|&&(_, coluna)| coluna != es.chave_coluna)
        .map(|&(_, coluna)| format!("{} = ?", dialeto.nome(es.nome(coluna))))
        .collect::<Vec<_>>()
        .join(", ");
    Sql {
        atualizar: es
            .tem_set
            .then(|| format!("UPDATE {tabela} SET {set} WHERE {chave} = ?")),
        inserir: format!(
            "INSERT INTO {tabela} ({lista}) VALUES ({})",
            vec!["?"; es.pares.len()].join(", ")
        ),
        remover: format!("DELETE FROM {tabela} WHERE {chave} = ?"),
    }
}

// ─── O SQLite ────────────────────────────────────────────────────────────────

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

fn para_sqlite(valor: Ligadura) -> rusqlite::types::Value {
    use rusqlite::types::Value;
    match valor {
        Ligadura::Nulo(_) => Value::Null,
        Ligadura::Inteiro(inteiro) => Value::Integer(inteiro),
        Ligadura::Real(decimal) => Value::Real(decimal),
        Ligadura::Texto(texto) => Value::Text(texto),
    }
}

fn aplicar_sqlite(conexao: &Connection, sql: &Sql, movimentos: &[Movimento]) -> Result<(), String> {
    use rusqlite::types::{ToSql, Value};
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
                let ligados: Vec<Value> = valores
                    .iter()
                    .cloned()
                    .map(para_sqlite)
                    .chain([para_sqlite(chave.clone())])
                    .collect();
                let parametros: Vec<&dyn ToSql> = ligados.iter().map(|v| v as &dyn ToSql).collect();
                alvo.execute(&parametros[..]).map_err(erro)?;
            }
            Movimento::Inserir { valores } => {
                let ligados: Vec<Value> = valores.iter().cloned().map(para_sqlite).collect();
                let parametros: Vec<&dyn ToSql> = ligados.iter().map(|v| v as &dyn ToSql).collect();
                inserir.execute(&parametros[..]).map_err(erro)?;
            }
            Movimento::Remover { chave } => {
                let ligada = para_sqlite(chave.clone());
                remover.execute([&ligada as &dyn ToSql]).map_err(erro)?;
            }
        }
    }
    Ok(())
}

fn reconciliar_sqlite(
    fonte: &DataSource,
    base: &Path,
    arquivo: &str,
    consulta: &str,
    ensaio: bool,
) -> Result<Gravacao, String> {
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
    let es = esquema_de(fonte, consulta, colunas)?;
    let chaves_fonte = chaves_da_fonte(fonte, &es)?;

    // A leitura da tabela é feita pelas colunas declaradas, na ordem do esquema:
    // `SELECT *` poderia devolver outra coisa se a tabela mudar no meio.
    let nomes: Vec<String> = es.colunas.iter().map(|c| c.nome.clone()).collect();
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
                    .map(|i| linha.get::<_, rusqlite::types::Value>(i).map(celula_sqlite))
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

    let plano = planejar(fonte, &es, &linhas_db, chaves_fonte, Dialeto::Sqlite);
    if ensaio || plano.movimentos.is_empty() {
        return Ok(plano.gravacao);
    }

    let tx = conexao
        .transaction()
        .map_err(|e| format!("não abri a transação: {e}"))?;
    if let Err(erro) = aplicar_sqlite(&tx, &plano.sql, &plano.movimentos) {
        let _ = tx.rollback();
        return Err(erro);
    }
    tx.commit()
        .map_err(|e| format!("não fechei a transação: {e}"))?;
    Ok(plano.gravacao)
}

// ─── O banco de fora, pelo ODBC ──────────────────────────────────────────────

/// A tabela como o catálogo a quer: `loja.dbo.pedidos` é catálogo, firma e nome;
/// `dbo.pedidos` é firma e nome; `pedidos` é só nome. O `Conector` já recusou o resto.
fn dividir_tabela(tabela: &str) -> (String, String, String) {
    let partes: Vec<&str> = tabela.split('.').map(str::trim).collect();
    match partes.len() {
        1 => (String::new(), String::new(), partes[0].to_string()),
        2 => (String::new(), partes[0].to_string(), partes[1].to_string()),
        _ => (
            partes[0].to_string(),
            partes[1].to_string(),
            partes[2].to_string(),
        ),
    }
}

#[cfg(windows)]
fn reconciliar_odbc(
    fonte: &DataSource,
    conexao: &str,
    consulta: &str,
    ensaio: bool,
) -> Result<Gravacao, String> {
    if consulta.contains(char::is_whitespace) {
        return Err(format!(
            "a origem «{consulta}» é uma consulta — o Aether só grava em tabela inteira, como \
             odbc:{conexao}#tabela"
        ));
    }
    crate::conectar_odbc(conexao, &fonte.nome, |banco| {
        let colunas = esquema_odbc(banco, consulta)?;
        let es = esquema_de(fonte, consulta, colunas)?;
        let chaves_fonte = chaves_da_fonte(fonte, &es)?;

        // A mesma leitura coluna a coluna do SQLite: os nomes que o catálogo declarou, na
        // ordem do catálogo — cabeçalho diferente do esquema é tabela que mudou no meio.
        let nomes: Vec<String> = es.colunas.iter().map(|c| c.nome.clone()).collect();
        let lista = nomes.join(", ");
        let (cabecalho, linhas_db) =
            crate::consultar_odbc(banco, &format!("SELECT {lista} FROM {consulta}"))?;
        if cabecalho != nomes {
            return Err(format!(
                "a tabela \"{consulta}\" devolveu {} colunas e o catálogo mostrou {} — nada foi \
                 gravado",
                cabecalho.len(),
                nomes.len()
            ));
        }

        let plano = planejar(fonte, &es, &linhas_db, chaves_fonte, Dialeto::Odbc);
        if ensaio || plano.movimentos.is_empty() {
            return Ok(plano.gravacao);
        }

        // Odbc não tem `transaction()`: a transação é a conexão em modo manual e o estorno é
        // pedido a dedo. Driver que não aceita modo manual é recusa antes da primeira escrita.
        banco
            .set_autocommit(false)
            .map_err(|e| format!("o driver não deixou abrir transação: {e}"))?;
        if let Err(erro) = aplicar_odbc(banco, &plano.sql, &plano.movimentos) {
            if let Err(estorno) = banco.rollback() {
                return Err(format!(
                    "{erro} — e o estorno também falhou, confira a tabela: {estorno}"
                ));
            }
            return Err(format!("{erro} — nada foi gravado"));
        }
        banco
            .commit()
            .map_err(|e| format!("o driver não fechou a transação: {e}"))?;
        Ok(plano.gravacao)
    })
}

/// As colunas da tabela como o catálogo do driver as vê: `SQLColumns` para nome e tipo
/// declarado, `SQLPrimaryKeys` para qual coluna é a chave e em que ordem. É o driver que
/// sabe — por isso a escrita ODBC existe: o Aether não copia dicionário de esquema nenhum.
#[cfg(windows)]
fn esquema_odbc(banco: &odbc_api::Connection<'_>, tabela: &str) -> Result<Vec<Coluna>, String> {
    let (catalogo, firma, nome) = dividir_tabela(tabela);
    // Vazio no catálogo é padrão: o driver filtra por nada, não por "sem catálogo" — que é
    // como SQL Server devolve `dbo.pedidos` sob o nome do banco.
    let varredura = banco
        .columns(
            if catalogo.is_empty() { "%" } else { &catalogo },
            if firma.is_empty() { "%" } else { &firma },
            &nome,
            "%",
        )
        .map_err(|e| {
            format!(
                "o driver não devolveu o catálogo das colunas de «{tabela}»: {e} — sem o tipo \
                 declarado de cada coluna o Aether não escreve"
            )
        })?;
    let mut vistas: Vec<(i32, Coluna)> = Vec::new();
    for linha in varredura {
        let linha =
            linha.map_err(|e| format!("o driver deu as colunas de «{tabela}» tortas: {e}"))?;
        if !tabela_bate(&linha.table, &nome) {
            continue;
        }
        let coluna = nome_do_catalogo(&linha.column_name, tabela, "de coluna")?;
        if coluna.is_empty() {
            continue;
        }
        vistas.push((
            linha.ordinal_position,
            Coluna {
                nome: coluna,
                tipo: nome_do_catalogo(&linha.type_name, tabela, "de tipo")?,
                chave: 0,
            },
        ));
    }
    if vistas.is_empty() {
        return Err(format!(
            "o catálogo do driver não conhece nenhuma coluna de «{tabela}» — nada foi gravado"
        ));
    }
    vistas.sort_by_key(|(posicao, _)| *posicao);
    let mut colunas: Vec<Coluna> = vistas.into_iter().map(|(_, coluna)| coluna).collect();

    let chaves = banco
        .primary_keys(
            (!catalogo.is_empty()).then_some(catalogo.as_str()),
            (!firma.is_empty()).then_some(firma.as_str()),
            &nome,
        )
        .map_err(|e| {
            format!(
                "o driver não devolveu a chave primária de «{tabela}»: {e} — sem ela o Aether \
                 não escreve"
            )
        })?;
    let mut marcadas: Vec<(String, i16)> = Vec::new();
    for linha in chaves {
        let linha =
            linha.map_err(|e| format!("o driver deu a chave primária de «{tabela}» torta: {e}"))?;
        if !tabela_bate(&linha.table, &nome) {
            continue;
        }
        let coluna = nome_do_catalogo(&linha.column, tabela, "de chave")?;
        if !coluna.is_empty() {
            marcadas.push((coluna, linha.key_seq));
        }
    }
    for (nome_chave, ordem) in &marcadas {
        let Some(posicao) = colunas
            .iter()
            .position(|c| c.nome.eq_ignore_ascii_case(nome_chave))
        else {
            return Err(format!(
                "o catálogo diz que «{nome_chave}» é chave de «{tabela}» e ela não está entre \
                 as colunas que o driver devolveu — nada foi gravado"
            ));
        };
        colunas[posicao].chave = i64::from(*ordem);
    }
    Ok(colunas)
}

/// O texto de uma célula de nome do catálogo. Um nome que estoura o buffer do catálogo ou
/// chega em UTF-8 inválido não é nome com que se possa escrever SQL: diz, não descarta.
#[cfg(windows)]
fn nome_do_catalogo<const N: usize>(
    bruto: &odbc_api::parameter::VarCharArray<N>,
    tabela: &str,
    o_que: &str,
) -> Result<String, String> {
    bruto
        .as_str()
        .map(|t| t.unwrap_or("").to_string())
        .map_err(|_| {
            format!(
                "o catálogo do driver devolveu um nome {o_que} torto em «{tabela}» — nada foi \
                 gravado"
            )
        })
}

/// O nome que o catálogo devolve é o que o autor escreveu? Compara sem caixa: `DBO.Pedidos`
/// e `dbo.pedidos` são a mesma tabela em SQL Server, e o `Conector` guarda o texto do autor.
#[cfg(windows)]
fn tabela_bate<const N: usize>(
    bruto: &odbc_api::parameter::VarCharArray<N>,
    esperado: &str,
) -> bool {
    bruto
        .as_str()
        .map(|t| t.unwrap_or("").eq_ignore_ascii_case(esperado))
        .unwrap_or(false)
}

#[cfg(windows)]
fn para_odbc(valor: &Ligadura) -> Box<dyn odbc_api::parameter::InputParameter> {
    use odbc_api::IntoParameter;
    match valor {
        Ligadura::Nulo(Afinidade::Inteira) => Box::new(None::<i64>.into_parameter()),
        Ligadura::Nulo(Afinidade::Real) => Box::new(None::<f64>.into_parameter()),
        Ligadura::Nulo(Afinidade::Texto) => Box::new(None::<String>.into_parameter()),
        Ligadura::Inteiro(inteiro) => Box::new(*inteiro),
        Ligadura::Real(decimal) => Box::new(*decimal),
        Ligadura::Texto(texto) => Box::new(texto.clone().into_parameter()),
    }
}

#[cfg(windows)]
fn aplicar_odbc(
    banco: &odbc_api::Connection<'_>,
    sql: &Sql,
    movimentos: &[Movimento],
) -> Result<(), String> {
    use odbc_api::parameter::InputParameter;
    let mut atualizar = sql
        .atualizar
        .as_deref()
        .map(|s| banco.prepare(s))
        .transpose()
        .map_err(|e| format!("o driver recusou o UPDATE: {e}"))?;
    let mut inserir = banco
        .prepare(&sql.inserir)
        .map_err(|e| format!("o driver recusou o INSERT: {e}"))?;
    let mut remover = banco
        .prepare(&sql.remover)
        .map_err(|e| format!("o driver recusou o DELETE: {e}"))?;
    for movimento in movimentos {
        let erro = |e: odbc_api::Error| format!("o driver recusou a escrita de uma linha: {e}");
        match movimento {
            Movimento::Atualizar { chave, valores } => {
                let Some(alvo) = atualizar.as_mut() else {
                    continue;
                };
                let mut parametros: Vec<Box<dyn InputParameter>> =
                    valores.iter().map(para_odbc).collect();
                parametros.push(para_odbc(chave));
                alvo.execute(&parametros[..]).map(drop).map_err(erro)?;
            }
            Movimento::Inserir { valores } => {
                let parametros: Vec<Box<dyn InputParameter>> =
                    valores.iter().map(para_odbc).collect();
                inserir.execute(&parametros[..]).map(drop).map_err(erro)?;
            }
            Movimento::Remover { chave } => {
                let parametros: Vec<Box<dyn InputParameter>> = vec![para_odbc(chave)];
                remover.execute(&parametros[..]).map(drop).map_err(erro)?;
            }
        }
    }
    Ok(())
}

/// Fora do Windows não há gerenciador de ODBC que abra a conexão — a escrita recusa com o
/// mesmo nome que o leitor dá. A consulta torta vem antes: ela seria recusada em qualquer
/// plataforma, e dizer isso não depende de driver nenhum.
#[cfg(not(windows))]
fn reconciliar_odbc(
    fonte: &DataSource,
    conexao: &str,
    consulta: &str,
    _ensaio: bool,
) -> Result<Gravacao, String> {
    if consulta.contains(char::is_whitespace) {
        return Err(format!(
            "a origem «{consulta}» é uma consulta — o Aether só grava em tabela inteira, como \
             odbc:{conexao}#tabela"
        ));
    }
    Err(format!(
        "a fonte «{}» não escreve fora do Windows: «{consulta}» precisa do driver \
         «{conexao}», que só o gerenciador de ODBC do Windows alcança",
        fonte.nome
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn campo(nome: &str, tipo: FieldType) -> DataField {
        DataField {
            nome: nome.into(),
            tipo,
        }
    }

    fn fonte_id(nome: &str, linhas: Vec<Vec<DataValue>>) -> DataSource {
        DataSource {
            nome: nome.into(),
            campos: vec![
                campo("id", FieldType::Inteiro),
                campo("nome", FieldType::Texto),
            ],
            linhas,
            origem: None,
            ttl: None,
            escrita: None,
        }
    }

    fn tabela() -> Vec<Coluna> {
        vec![
            Coluna {
                nome: "id".into(),
                tipo: "INTEGER".into(),
                chave: 1,
            },
            Coluna {
                nome: "nome".into(),
                tipo: "TEXT".into(),
                chave: 0,
            },
        ]
    }

    fn linha(id: i64, nome: &str) -> Vec<DataValue> {
        vec![DataValue::Inteiro(id), DataValue::Texto(nome.into())]
    }

    #[test]
    fn o_plano_muda_insere_e_remove_pela_chave() {
        let fonte = fonte_id(
            "forn",
            vec![linha(1, "Ana"), linha(2, "Bia"), linha(9, "Lia")],
        );
        let es = esquema_de(&fonte, "clientes", tabela()).unwrap();
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        // `id 2` está igual, `id 5` saiu da fonte, `id 9` é nova.
        let db = vec![
            vec![Some("1".into()), Some("Ana Maria".into())],
            vec![Some("2".into()), Some("Bia".into())],
            vec![Some("5".into()), Some("Eva".into())],
        ];
        let plano = planejar(&fonte, &es, &db, chaves, Dialeto::Sqlite);
        assert_eq!(
            plano.gravacao,
            Gravacao {
                tabela: "clientes".into(),
                atualizadas: 1,
                inseridas: 1,
                removidas: 1,
            }
        );
        assert_eq!(plano.movimentos.len(), 3);
        match &plano.movimentos[0] {
            Movimento::Atualizar { chave, valores } => {
                assert_eq!(*chave, Ligadura::Inteiro(1));
                assert_eq!(*valores, vec![Ligadura::Texto("Ana".into())]);
            }
            outro => panic!("o primeiro movimento era o update, veio {outro:?}"),
        }
        match &plano.movimentos[2] {
            Movimento::Remover { chave } => assert_eq!(*chave, Ligadura::Inteiro(5)),
            outro => panic!("o último movimento era o delete, veio {outro:?}"),
        }
    }

    #[test]
    fn o_dialeto_muda_o_nome_e_nao_a_reconciliacao() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let es = esquema_de(&fonte, "pedidos.clientes", tabela()).unwrap();
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        let db = vec![vec![Some("1".into()), Some("outra".into())]];
        let sqlite = planejar(&fonte, &es, &db, chaves.clone(), Dialeto::Sqlite).sql;
        let odbc = planejar(&fonte, &es, &db, chaves, Dialeto::Odbc).sql;
        assert_eq!(
            sqlite.atualizar.as_deref().unwrap(),
            "UPDATE \"pedidos.clientes\" SET \"nome\" = ? WHERE \"id\" = ?"
        );
        assert_eq!(
            odbc.atualizar.as_deref().unwrap(),
            "UPDATE pedidos.clientes SET nome = ? WHERE id = ?"
        );
        assert_eq!(
            odbc.inserir,
            "INSERT INTO pedidos.clientes (id, nome) VALUES (?, ?)"
        );
        assert_eq!(
            sqlite.remover,
            "DELETE FROM \"pedidos.clientes\" WHERE \"id\" = ?"
        );
        assert_eq!(odbc.remover, "DELETE FROM pedidos.clientes WHERE id = ?");
    }

    /// O que a grade mostra é o que compara: banco que formata `SIM` como `-1`, data com
    /// hora cortada e decimal com zero à direita não mudaram nada.
    #[test]
    fn o_formato_do_banco_nao_vira_escrita() {
        let fonte = DataSource {
            nome: "forn".into(),
            campos: vec![
                campo("id", FieldType::Inteiro),
                campo("ativo", FieldType::Logico),
                campo("nasc", FieldType::Data),
                campo("peso", FieldType::Decimal),
            ],
            linhas: vec![vec![
                DataValue::Inteiro(1),
                DataValue::Logico(true),
                DataValue::Data("2026-01-05".into()),
                DataValue::Decimal(1.5),
            ]],
            origem: None,
            ttl: None,
            escrita: None,
        };
        let colunas = vec![
            Coluna {
                nome: "id".into(),
                tipo: "INTEGER".into(),
                chave: 1,
            },
            Coluna {
                nome: "ativo".into(),
                tipo: "YESNO".into(),
                chave: 0,
            },
            Coluna {
                nome: "nasc".into(),
                tipo: "DATETIME".into(),
                chave: 0,
            },
            Coluna {
                nome: "peso".into(),
                tipo: "DECIMAL".into(),
                chave: 0,
            },
        ];
        let es = esquema_de(&fonte, "clientes", colunas).unwrap();
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        let db = vec![vec![
            Some("1".into()),
            Some("-1".into()),
            Some("2026-01-05 00:00:00".into()),
            Some("1.50".into()),
        ]];
        let plano = planejar(&fonte, &es, &db, chaves, Dialeto::Odbc);
        assert_eq!(
            plano.gravacao,
            Gravacao {
                tabela: "clientes".into(),
                atualizadas: 0,
                inseridas: 0,
                removidas: 0,
            },
            "banco que formata diferente não é banco que mudou"
        );
        assert!(plano.movimentos.is_empty());
        // Quem mudou de verdade continua mudando.
        let db = vec![vec![
            Some("1".into()),
            Some("0".into()),
            Some("2026-01-05 00:00:00".into()),
            Some("1.50".into()),
        ]];
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        let plano = planejar(&fonte, &es, &db, chaves, Dialeto::Odbc);
        assert_eq!(plano.gravacao.atualizadas, 1, "o SIM virou NÃO");
    }

    /// `CHAR(10)` chega do banco com espaços à direita. Se a identidade comparasse o texto
    /// cru — dos dois lados — toda linha existente seria também uma linha inserida e outra
    /// removida, e o ensaio prometeria escrita que não existe.
    #[test]
    fn a_chave_almofadada_do_char_nao_vira_linha_nova() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let es = esquema_de(&fonte, "clientes", tabela()).unwrap();
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        let db = vec![vec![Some("1         ".into()), Some("Ana".into())]];
        let plano = planejar(&fonte, &es, &db, chaves, Dialeto::Odbc);
        assert!(
            plano.movimentos.is_empty(),
            "a linha já está na tabela: {:?}",
            plano.movimentos
        );
        assert_eq!(plano.gravacao.atualizadas, 0);
    }

    /// Grade com a coluna de chave apenas não tem `SET` possível: o `UPDATE` não pode ser
    /// enviado ao banco com a lista de atribuição vazia, e é o `None` em `atualizar` que diz
    /// isso a quem aplica os movimentos.
    #[test]
    fn a_grade_so_com_a_chave_nao_tem_update() {
        let fonte = DataSource {
            nome: "forn".into(),
            campos: vec![campo("id", FieldType::Inteiro)],
            linhas: vec![vec![DataValue::Inteiro(1)], vec![DataValue::Inteiro(7)]],
            origem: None,
            ttl: None,
            escrita: None,
        };
        let colunas = vec![Coluna {
            nome: "id".into(),
            tipo: "INTEGER".into(),
            chave: 1,
        }];
        let es = esquema_de(&fonte, "clientes", colunas).unwrap();
        let chaves = chaves_da_fonte(&fonte, &es).unwrap();
        let db = vec![vec![Some("1".into())], vec![Some("5".into())]];
        let plano = planejar(&fonte, &es, &db, chaves, Dialeto::Odbc);
        assert!(
            plano.sql.atualizar.is_none(),
            "sem coluna fora da chave não há SET: {:?}",
            plano.sql.atualizar
        );
        assert_eq!(
            plano.gravacao,
            Gravacao {
                tabela: "clientes".into(),
                atualizadas: 0,
                inseridas: 1,
                removidas: 1,
            }
        );
    }

    #[test]
    fn a_chave_unicas_do_catalogo_manda() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let sem_chave = vec![Coluna {
            nome: "id".into(),
            tipo: "INTEGER".into(),
            chave: 0,
        }];
        let erro = esquema_de(&fonte, "clientes", sem_chave).unwrap_err();
        assert!(
            erro.contains("não tem chave primária"),
            "a recusa de chave ausente: {erro}"
        );

        let composta = vec![
            Coluna {
                nome: "id".into(),
                tipo: "INTEGER".into(),
                chave: 1,
            },
            Coluna {
                nome: "nome".into(),
                tipo: "TEXT".into(),
                chave: 2,
            },
        ];
        let erro = esquema_de(&fonte, "clientes", composta).unwrap_err();
        assert!(
            erro.contains("chave composta de 2 colunas"),
            "a recusa de chave composta: {erro}"
        );
    }

    #[test]
    fn a_fonte_que_nao_bate_com_a_tabela_recusa() {
        let fonte = DataSource {
            nome: "forn".into(),
            campos: vec![
                campo("id", FieldType::Inteiro),
                campo("telefone", FieldType::Texto),
            ],
            linhas: vec![vec![DataValue::Inteiro(1), DataValue::Texto("x".into())]],
            origem: None,
            ttl: None,
            escrita: None,
        };
        let erro = esquema_de(&fonte, "clientes", tabela()).unwrap_err();
        assert!(
            erro.contains("não tem a coluna do campo \"telefone\""),
            "a coluna que a tabela não tem: {erro}"
        );

        // Fonte sem o campo da chave: nada a reconciliar.
        let fonte = DataSource {
            nome: "forn".into(),
            campos: vec![campo("nome", FieldType::Texto)],
            linhas: vec![vec![DataValue::Texto("Ana".into())]],
            origem: None,
            ttl: None,
            escrita: None,
        };
        let erro = esquema_de(&fonte, "clientes", tabela()).unwrap_err();
        assert!(
            erro.contains("a fonte não tem a coluna de chave"),
            "a chave fora da fonte: {erro}"
        );
    }

    #[test]
    fn linha_sem_chave_e_chave_repetida_recusam_antes_de_ler() {
        let fonte = fonte_id(
            "forn",
            vec![
                linha(1, "Ana"),
                vec![DataValue::Vazio, DataValue::Texto("Bia".into())],
            ],
        );
        let es = esquema_de(&fonte, "clientes", tabela()).unwrap();
        let erro = chaves_da_fonte(&fonte, &es).unwrap_err();
        assert!(
            erro.contains("a linha 2 da fonte não tem chave"),
            "linha sem chave: {erro}"
        );

        let fonte = fonte_id("forn", vec![linha(1, "Ana"), linha(1, "Bia")]);
        let es = esquema_de(&fonte, "clientes", tabela()).unwrap();
        let erro = chaves_da_fonte(&fonte, &es).unwrap_err();
        assert!(
            erro.contains("duas linhas com a chave «1»"),
            "chave repetida: {erro}"
        );
    }

    #[test]
    fn a_ligadura_leva_o_tipo_do_vazio() {
        assert_eq!(
            ligar(&DataValue::Vazio, "INTEGER"),
            Ligadura::Nulo(Afinidade::Inteira)
        );
        assert_eq!(
            ligar(&DataValue::Vazio, "VARCHAR"),
            Ligadura::Nulo(Afinidade::Texto)
        );
        assert_eq!(
            ligar(&DataValue::Texto("42".into()), "NUMERIC"),
            Ligadura::Real(42.0)
        );
        assert_eq!(
            ligar(&DataValue::Logico(true), "TEXT"),
            Ligadura::Texto("true".into())
        );
        // A chave sai crua do banco, não do que a grade mostra.
        assert_eq!(ligar_chave(Some(" 7 "), "INTEGER"), Ligadura::Inteiro(7));
        assert_eq!(
            ligar_chave(Some("x"), "INTEGER"),
            Ligadura::Texto("x".into())
        );
        assert_eq!(
            ligar_chave(None, "VARCHAR"),
            Ligadura::Nulo(Afinidade::Texto)
        );
    }

    #[test]
    fn o_nome_da_tabela_se_divide_como_o_catalogo_ped() {
        assert_eq!(
            dividir_tabela("pedidos"),
            (String::new(), String::new(), "pedidos".into())
        );
        assert_eq!(
            dividir_tabela("dbo.pedidos"),
            (String::new(), "dbo".into(), "pedidos".into())
        );
        assert_eq!(
            dividir_tabela("loja.dbo.pedidos"),
            ("loja".into(), "dbo".into(), "pedidos".into())
        );
    }

    #[test]
    fn a_origem_que_nao_e_tabela_recusa_por_nome() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let erro = gravar("csv:dados/clientes.csv", &fonte, Path::new(".")).unwrap_err();
        assert!(
            erro.contains("não é sqlite:arquivo.db#tabela nem odbc:DSN#tabela"),
            "a recusa do csv: {erro}"
        );
        let erro = gravar("https://api.x/pedidos", &fonte, Path::new(".")).unwrap_err();
        assert!(erro.contains("tabela inteira"), "a recusa do rest: {erro}");
    }

    #[test]
    fn a_consulta_no_odbc_recusa_antes_de_falar_com_o_driver() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let erro = gravar(
            "odbc:DSN_LOJA#SELECT id FROM clientes",
            &fonte,
            Path::new("."),
        )
        .unwrap_err();
        assert!(
            erro.contains("é uma consulta"),
            "a recusa da consulta: {erro}"
        );
        assert!(
            erro.contains("tabela inteira"),
            "a saída que se sugere: {erro}"
        );
    }

    /// A conexão fantasma chega ao gerenciador de ODBC pela escrita também, com o mesmo
    /// nome que o leitor dá — e sem vazar o que a conexão tem de segredo.
    #[cfg(windows)]
    #[test]
    fn a_escrita_odbc_nomeia_a_conexao_que_nao_abre() {
        let fonte = fonte_id("forn", vec![linha(1, "Ana")]);
        let erro = gravar(
            "odbc:DSN_AETHER_QUE_NAO_EXISTE#pedidos",
            &fonte,
            Path::new("."),
        )
        .unwrap_err();
        assert!(
            erro.contains("não conectei em «DSN_AETHER_QUE_NAO_EXISTE»"),
            "{erro}"
        );
        assert!(erro.contains("este processo é de"), "{erro}");
    }

    /// Escrita de verdade batendo na porta de um driver de arquivo do Windows: ele não
    /// implementa `SQLColumns` (o `Conector` lê a tabela pelo cursor, o catálogo é outra
    /// função), e a recusa tem que nomear o catálogo que faltou em vez de adivinhar o tipo
    /// das colunas por fora. O arquivo fica byte por byte o mesmo.
    #[cfg(all(windows, target_pointer_width = "32"))]
    #[test]
    fn o_driver_sem_catalogo_recusa_em_vez_de_adivinhar_o_tipo() {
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
        std::fs::write(dir.path().join("pedidos.csv"), "id,nome\n1,Ana\n").unwrap();
        let conexao = format!(
            "Driver={{{}}};Dbq={};DefaultDir={};Extensions=csv",
            texto.description,
            dir.path().display(),
            dir.path().display()
        );
        let fonte = fonte_id("pedidos", vec![linha(1, "Ana")]);
        let erro = gravar(&format!("odbc:{conexao}#pedidos.csv"), &fonte, dir.path()).unwrap_err();
        assert!(
            erro.contains("catálogo das colunas de «pedidos.csv»"),
            "a recusa nomeia o catálogo que o driver não devolve: {erro}"
        );
        // O arquivo continua o mesmo: a recusa aconteceu antes de qualquer escrita.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("pedidos.csv")).unwrap(),
            "id,nome\n1,Ana\n"
        );
    }

    /// O filtro das duas varreduras de catálogo trabalha sobre o nome que o **driver**
    /// devolve, não sobre o que o autor digitou: SQL Server responde `Pedidos` a `pedidos`, um
    /// nome nulo não é a tabela, e um nome que não é texto legível tem de ser dito —
    /// descartado em silêncio ele some da reconciliação e a coluna vira nulo na escrita.
    #[cfg(windows)]
    #[test]
    fn o_nome_que_o_driver_devolve_manda_no_filtro() {
        use odbc_api::parameter::VarChar;
        let devolvido = VarChar::<[u8; 255]>::new(b"Pedidos");
        assert!(
            tabela_bate(&devolvido, "pedidos"),
            "o catálogo devolve o nome na caixa do servidor"
        );
        assert!(!tabela_bate(
            &VarChar::<[u8; 255]>::new(b"clientes"),
            "pedidos"
        ));
        assert!(
            !tabela_bate(&VarChar::<[u8; 255]>::NULL, "pedidos"),
            "nome nulo no catálogo não é a tabela procurada"
        );
        assert_eq!(
            nome_do_catalogo(&devolvido, "pedidos", "de coluna").unwrap(),
            "Pedidos"
        );
        let torto = VarChar::<[u8; 255]>::new(&[0xc3, 0x28, 0xa0, 0x41]);
        let erro = nome_do_catalogo(&torto, "pedidos", "de coluna").unwrap_err();
        assert!(
            erro.contains("nome de coluna torto"),
            "nome indecodável é dito, não trocado por vazio: {erro}"
        );
        assert!(
            !tabela_bate(&torto, ""),
            "nome indecodável não bate nem com o nome vazio"
        );
    }
}
