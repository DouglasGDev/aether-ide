//! A lógica do app: ler e escrever o `handlers.rs` uma função por vez, sem perder o resto.

use std::path::PathBuf;

use aether_codegen::{Funcao, funcao_nova, funcoes_do_arquivo, indice_do_projeto};

use super::projeto::{Aberto, gravar_inteiro};

/// Uma função além disto não é uma ação de botão.
const MAIOR_CODIGO: usize = 64 * 1024;
/// Some da lista quem não fecha as próprias chaves: esta, depois de tudo, tem de aparecer.
const SENTINELA: &str = "aether_fim_do_arquivo";

/// O que uma ação pode fazer, do jeito que o `handlers.rs` escreve.
const REFERENCIA: &str = "\
O que `app` faz (os nomes são os dos componentes):
  app.text(\"Campo\").unwrap_or_default() · app.set_text(\"Texto\", \"olá\")
  app.checked(\"Caixa\") · app.set_checked(\"Caixa\", true) · app.value(\"Slider\") · app.set_value(\"Slider\", 5.0)
  app.selected(\"Lista\") · app.set_selected(\"Lista\", 0) · app.message(\"aviso na tela\")
  app.push(\"Tela\") abre · app.goto(\"Tela\") troca · app.back() volta
  app.fonte(\"dados\") lê uma fonte · app.fonte_mut(\"dados\") muda · app.vibrar(80) · app.compartilhar(\"texto\")
  app.abrir_link(\"https://…\") · app.tirar_foto(\"Imagem\") · app.pedir_localizacao(\"Texto\")
";

fn caminho(aberto: &Aberto) -> PathBuf {
    crate::app_dir_of(&aberto.projeto.name, aberto.pasta())
        .join("src")
        .join("handlers.rs")
}

/// O arquivo como está, ou como nasceria: com uma função vazia por ação do desenho.
fn fonte(aberto: &Aberto) -> Result<String, String> {
    let pasta = crate::app_dir_of(&aberto.projeto.name, aberto.pasta());
    let telas = telas(aberto);
    Ok(match crate::base_dos_handlers(&pasta, None)? {
        Some(texto) => aether_codegen::merge_handlers_project(&texto, &telas),
        None => aether_codegen::project_handlers_source(&telas),
    })
}

fn telas(aberto: &Aberto) -> Vec<aether_codegen::ProjectScreen<'_>> {
    aberto
        .telas
        .iter()
        .map(|(nome, doc)| (nome.as_str(), doc))
        .collect()
}

fn recorte(texto: &str, de: usize, ate: usize) -> String {
    texto
        .lines()
        .skip(de - 1)
        .take(ate + 1 - de)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn listar(aberto: &Aberto) -> Result<String, String> {
    use std::fmt::Write as _;
    let texto = fonte(aberto)?;
    let indice = indice_do_projeto(&telas(aberto), &texto);
    let arquivo = caminho(aberto);
    let mut out = if arquivo.is_file() {
        format!("Lógica do app: {}\n", arquivo.display())
    } else {
        // Dito sem o caminho: quem o lê tenta abrir um arquivo que não existe.
        "Lógica do app (o arquivo nasce quando a primeira função for gravada com app_codigo):\n"
            .to_string()
    };
    for funcao in &indice.funcoes {
        let quem = indice.quem_chama(&funcao.nome);
        let _ = writeln!(
            out,
            "  {} · linha {}{}{}",
            funcao.nome,
            funcao.linha,
            if funcao.stub { " · vazia" } else { "" },
            if quem.is_empty() {
                String::new()
            } else {
                format!(" · chamada por {}", quem.join(", "))
            }
        );
    }
    if indice.funcoes.is_empty() {
        out.push_str(
            "  nenhuma função. Ligue um botão a uma com app_alterar (eventos: funcao) ou \
             escreva a primeira.\n",
        );
    }
    out.push_str(REFERENCIA);
    Ok(out)
}

fn exigir<'a>(funcoes: &'a [Funcao], nome: &str) -> Result<&'a Funcao, String> {
    funcoes
        .iter()
        .find(|f| f.nome == nome && !f.metodo)
        .ok_or_else(|| {
            let nomes: Vec<&str> = funcoes.iter().map(|f| f.nome.as_str()).collect();
            format!(
                "não existe a função \"{nome}\". Funções: {}",
                nomes.join(", ")
            )
        })
}

pub(super) fn ler(aberto: &Aberto, nome: &str) -> Result<String, String> {
    let texto = fonte(aberto)?;
    let funcoes = funcoes_do_arquivo(&texto);
    let funcao = exigir(&funcoes, nome)?;
    Ok(recorte(&texto, funcao.linha, funcao.fim))
}

/// Grava a função, trocando a que existe ou acrescentando ao fim. `codigo` é a função inteira
/// ou só o corpo.
pub(super) fn escrever(aberto: &Aberto, nome: &str, codigo: &str) -> Result<String, String> {
    if !crate::class_name_ok(nome) || nome.contains('-') {
        return Err(format!("\"{nome}\" não serve de nome de função"));
    }
    if codigo.len() > MAIOR_CODIGO {
        return Err("código grande demais para uma função".into());
    }
    let antes = fonte(aberto)?;
    let havia = funcoes_do_arquivo(&antes);
    let nova = inteira(nome, codigo)?;
    let depois = match havia.iter().find(|f| f.nome == nome && !f.metodo) {
        Some(velha) => trocar(&antes, velha, &nova),
        None => {
            let moldura = funcao_nova(nome, &[]);
            let respiro = if moldura.starts_with('\n') { "\n" } else { "" };
            format!("{}\n{respiro}{nova}\n", antes.trim_end())
        }
    };
    conferir(&havia, nome, &depois)?;
    let destino = caminho(aberto);
    if let Some(pasta) = destino.parent() {
        std::fs::create_dir_all(pasta).map_err(|erro| erro.to_string())?;
    }
    gravar_inteiro(&destino, &depois)?;
    let quem = indice_do_projeto(&telas(aberto), &depois).quem_chama(nome);
    Ok(if quem.is_empty() {
        format!(
            "{nome} gravada em {}. Nenhum componente a chama ainda: ligue com app_alterar \
             (eventos: funcao).",
            destino.display()
        )
    } else {
        format!(
            "{nome} gravada em {}, chamada por {}.",
            destino.display(),
            quem.join(", ")
        )
    })
}

/// A função completa, com a assinatura que o app chama.
fn inteira(nome: &str, codigo: &str) -> Result<String, String> {
    let codigo = codigo.replace("\r\n", "\n");
    let codigo = codigo.trim_matches('\n').trim_end();
    let dentro = funcoes_do_arquivo(codigo);
    if dentro.iter().any(|f| f.nome == nome && !f.metodo) {
        return Ok(codigo.to_string());
    }
    let declara = codigo
        .lines()
        .map(str::trim_start)
        .find(|linha| !linha.is_empty() && !linha.starts_with("//") && !linha.starts_with('#'))
        .is_some_and(|linha| linha.starts_with("fn ") || linha.starts_with("pub fn "));
    if declara {
        return Err(format!(
            "o código declara outra função; \"funcao\" diz {nome}. Mande uma por vez."
        ));
    }
    let corpo: String = codigo
        .lines()
        .map(|linha| {
            if linha.trim().is_empty() {
                "\n".to_string()
            } else {
                format!("    {linha}\n")
            }
        })
        .collect();
    Ok(format!("pub fn {nome}(app: &mut App) {{\n{corpo}}}"))
}

fn trocar(texto: &str, velha: &Funcao, nova: &str) -> String {
    let linhas: Vec<&str> = texto.lines().collect();
    let mut out: Vec<&str> = linhas[..velha.linha - 1].to_vec();
    out.extend(nova.lines());
    out.extend(&linhas[velha.fim.min(linhas.len())..]);
    out.join("\n") + "\n"
}

/// O resto do arquivo tem de sair como entrou: uma chave a menos engoliria as funções de baixo.
fn conferir(havia: &[Funcao], nome: &str, depois: &str) -> Result<(), String> {
    let vigiado = format!("{depois}\npub fn {SENTINELA}() {{\n}}\n");
    let ha = funcoes_do_arquivo(&vigiado);
    let quantas = |lista: &[Funcao], alvo: &Funcao| {
        lista
            .iter()
            .filter(|f| f.nome == alvo.nome && f.metodo == alvo.metodo)
            .count()
    };
    let inteiro = ha.iter().any(|f| f.nome == SENTINELA && !f.metodo)
        && havia
            .iter()
            .all(|f| quantas(&ha, f) == quantas(havia, f).max(1));
    if !inteiro {
        return Err(
            "nada foi gravado: o código não fecha as chaves ou repete uma função que já existe"
                .into(),
        );
    }
    let alvo = exigir(&ha, nome)?;
    if !alvo.publica {
        return Err(format!("nada foi gravado: declare {nome} como pub fn"));
    }
    Ok(())
}
