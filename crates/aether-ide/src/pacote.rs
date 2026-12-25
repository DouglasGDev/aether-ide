//! Onde estão os arquivos que a IDE usa enquanto roda: o runtime dos apps, o exemplo e o
//! `Cargo.lock`. Na versão em .zip ficam ao lado do .exe; quem roda pelo cargo usa o código.

use std::path::{Path, PathBuf};

pub(crate) const FALTA_O_PACOTE: &str =
    "Não achei a pasta crates ao lado do aether-ide.exe. Extraia o .zip inteiro antes de abrir.";

/// A pasta do código. A versão distribuída não a tem, e o caminho de quem compilou não
/// pode ir dentro do binário.
#[cfg(not(feature = "pacote"))]
fn pasta_do_codigo() -> Option<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)
}

#[cfg(feature = "pacote")]
fn pasta_do_codigo() -> Option<&'static Path> {
    None
}

fn pasta_do_exe() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

fn tem_o_runtime(pasta: &Path) -> bool {
    pasta.join("crates/aether-runtime/Cargo.toml").is_file()
}

fn escolher<'a>(exe: Option<&'a Path>, codigo: Option<&'a Path>) -> Option<&'a Path> {
    [exe, codigo]
        .into_iter()
        .flatten()
        .find(|pasta| tem_o_runtime(pasta))
}

/// A pasta com tudo de que a IDE precisa, se houver uma.
pub(crate) fn achar() -> Option<PathBuf> {
    escolher(pasta_do_exe().as_deref(), pasta_do_codigo()).map(Path::to_path_buf)
}

/// Como [`achar`], caindo na pasta do executável para o erro dizer onde faltou.
pub(crate) fn raiz() -> PathBuf {
    achar()
        .or_else(pasta_do_exe)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// O app nasce com as mesmas versões de dependências com que o Aether foi testado. Um
/// `Cargo.lock` que já existe é do autor e fica.
pub(crate) fn semear_lock(raiz: &Path, app: &Path) {
    let destino = app.join("Cargo.lock");
    if !destino.exists() {
        // Sem o arquivo o cargo resolve sozinho: não há o que interromper.
        let _ = std::fs::copy(raiz.join("Cargo.lock"), destino);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("aether-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    fn com_runtime(raiz: &Path) {
        let runtime = raiz.join("crates/aether-runtime");
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("Cargo.toml"), "").unwrap();
    }

    #[test]
    fn o_que_esta_ao_lado_do_exe_vence_e_o_codigo_e_a_alternativa() {
        let base = pasta("pacote");
        let (exe, codigo) = (base.join("zip"), base.join("codigo"));
        std::fs::create_dir_all(&exe).unwrap();
        assert_eq!(escolher(Some(&exe), Some(&codigo)), None);

        com_runtime(&codigo);
        assert_eq!(escolher(Some(&exe), Some(&codigo)), Some(codigo.as_path()));

        com_runtime(&exe);
        assert_eq!(escolher(Some(&exe), Some(&codigo)), Some(exe.as_path()));
        assert_eq!(escolher(Some(&exe), None), Some(exe.as_path()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn o_lock_testado_entra_no_app_novo_e_nao_troca_o_do_autor() {
        let base = pasta("lock");
        let (raiz, app) = (base.join("raiz"), base.join("app"));
        std::fs::create_dir_all(&raiz).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        semear_lock(&raiz, &app);
        assert!(!app.join("Cargo.lock").exists());

        std::fs::write(raiz.join("Cargo.lock"), "testado").unwrap();
        semear_lock(&raiz, &app);
        let lido = || std::fs::read_to_string(app.join("Cargo.lock")).unwrap();
        assert_eq!(lido(), "testado");

        std::fs::write(app.join("Cargo.lock"), "do autor").unwrap();
        semear_lock(&raiz, &app);
        assert_eq!(lido(), "do autor");
        let _ = std::fs::remove_dir_all(&base);
    }
}
