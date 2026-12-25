//! O projeto de teste: uma cópia do exemplo, em `workspace/`, que a IDE abre quando
//! ninguém pediu outro arquivo. Dá para mexer sem sujar o repositório.

use crate::*;

const PASTA: &str = "workspace";
const MANIFESTO: &str = "vitrine.aetherproj";

/// A raiz do repositório de onde a IDE foi compilada.
fn raiz_do_codigo() -> Option<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)
}

/// Cria o que faltar em `workspace/` e devolve o manifesto. O que já está lá é do
/// visitante e não é sobrescrito. `None` quando não há exemplo para copiar.
fn preparar_teste(raiz: &Path) -> std::io::Result<Option<PathBuf>> {
    let destino = raiz.join(PASTA);
    let manifesto = destino.join(MANIFESTO);
    if manifesto.is_file() {
        return Ok(Some(manifesto));
    }
    let origem = raiz.join("examples/vitrine");
    if !origem.join(MANIFESTO).is_file() {
        return Ok(None);
    }
    let codigo = destino.join("vitrine_app/src");
    std::fs::create_dir_all(&codigo)?;
    for entrada in std::fs::read_dir(&origem)? {
        let arquivo = entrada?.path();
        let Some(nome) = arquivo.file_name() else {
            continue;
        };
        let para = match arquivo.extension().and_then(|e| e.to_str()) {
            Some("aether" | "aetherproj") => destino.join(nome),
            // O código do exemplo vai para onde o app gerado o guarda.
            Some("rs") => codigo.join(nome),
            _ => continue,
        };
        if !para.exists() {
            std::fs::copy(&arquivo, para)?;
        }
    }
    Ok(Some(manifesto))
}

impl AetherIde {
    pub(crate) fn abrir_teste(&mut self) {
        let Some(raiz) = raiz_do_codigo() else {
            return;
        };
        match preparar_teste(raiz) {
            Ok(Some(manifesto)) => {
                if self.open_any(&manifesto.to_string_lossy()) {
                    self.message = "Projeto de teste aberto: mude o que quiser e aperte Rodar. \
                                    Arquivo → Novo começa do zero."
                        .into();
                }
            }
            Ok(None) => {}
            Err(erro) => {
                self.message = format!("Não consegui preparar o projeto de teste: {erro}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raiz_vazia(nome: &str) -> PathBuf {
        let raiz = std::env::temp_dir().join(format!("aether-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        raiz
    }

    #[test]
    fn a_copia_traz_telas_e_codigo_e_nao_desfaz_o_que_o_visitante_mudou() {
        let raiz = raiz_vazia("teste");
        assert_eq!(preparar_teste(&raiz).unwrap(), None);
        let origem = raiz.join("examples/vitrine");
        std::fs::create_dir_all(&origem).unwrap();
        for (nome, texto) in [
            (MANIFESTO, "projeto"),
            ("inicio.aether", "tela"),
            ("handlers.rs", "codigo"),
            ("anotacoes.txt", "fora"),
        ] {
            std::fs::write(origem.join(nome), texto).unwrap();
        }
        let destino = raiz.join(PASTA);
        let ler = |nome: &str| std::fs::read_to_string(destino.join(nome)).ok();

        assert_eq!(
            preparar_teste(&raiz).unwrap(),
            Some(destino.join(MANIFESTO))
        );
        assert_eq!(ler("inicio.aether").as_deref(), Some("tela"));
        assert_eq!(
            ler("vitrine_app/src/handlers.rs").as_deref(),
            Some("codigo")
        );
        assert_eq!(ler("anotacoes.txt"), None);

        std::fs::write(destino.join("inicio.aether"), "minha tela").unwrap();
        preparar_teste(&raiz).unwrap();
        assert_eq!(ler("inicio.aether").as_deref(), Some("minha tela"));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// O exemplo que o visitante recebe precisa abrir, e o código dele precisa casar com
    /// os botões desenhados.
    #[test]
    fn o_exemplo_do_repositorio_abre_como_projeto_de_teste() {
        let raiz = raiz_vazia("teste-real");
        let origem = raiz_do_codigo().unwrap().join("examples/vitrine");
        let copia = raiz.join("examples/vitrine");
        std::fs::create_dir_all(&copia).unwrap();
        for entrada in std::fs::read_dir(&origem).unwrap() {
            let entrada = entrada.unwrap();
            if entrada.path().is_file() {
                std::fs::copy(entrada.path(), copia.join(entrada.file_name())).unwrap();
            }
        }
        let manifesto = preparar_teste(&raiz).unwrap().unwrap();
        let mut ide = AetherIde::default();
        assert!(ide.open_any(&manifesto.to_string_lossy()));
        ide.generate_project();
        let app = raiz.join(PASTA).join("vitrine_app");
        let codigo = std::fs::read_to_string(app.join("src/handlers.rs")).unwrap();
        for funcao in ["registrar_venda_on_click", "salvar_on_click"] {
            let escritas = codigo.matches(&format!("fn {funcao}(")).count();
            assert_eq!(escritas, 1, "{funcao}");
        }
        assert!(codigo.contains("Venda registrada!"));
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
