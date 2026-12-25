//! Onde estão o SDK, o NDK e o Java nesta máquina.

use std::path::{Path, PathBuf};

/// O Android mais antigo em que o app instala (8.0).
pub(crate) const ANDROID_MINIMO: u32 = 26;

pub struct Ferramentas {
    pub(crate) aapt: PathBuf,
    pub(crate) aapt2: PathBuf,
    pub(crate) zipalign: PathBuf,
    pub(crate) apksigner: PathBuf,
    pub(crate) adb: PathBuf,
    pub(crate) android_jar: PathBuf,
    pub(crate) ndk_bin: PathBuf,
    pub(crate) keytool: PathBuf,
    /// Compilam a atividade Java que vai dentro do APK.
    pub(crate) javac: PathBuf,
    pub(crate) java: PathBuf,
    pub(crate) d8: PathBuf,
    /// `None` quando o único Java é o do `PATH`.
    pub(crate) java_home: Option<PathBuf>,
}

fn executavel(nome: &str) -> String {
    if cfg!(windows) {
        format!("{nome}.exe")
    } else {
        nome.to_string()
    }
}

/// Os scripts do SDK e do NDK têm outra extensão no Windows.
pub(crate) fn script(nome: &str, no_windows: &str) -> String {
    if cfg!(windows) {
        format!("{nome}.{no_windows}")
    } else {
        nome.to_string()
    }
}

fn pasta_do_sdk() -> Option<PathBuf> {
    let declaradas = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from);
    let de_costume = [
        ("LOCALAPPDATA", "Android/Sdk"),
        ("HOME", "Android/Sdk"),
        ("HOME", "Library/Android/sdk"),
    ]
    .iter()
    .filter_map(|(var, resto)| std::env::var_os(var).map(|base| Path::new(&base).join(resto)));
    declaradas.chain(de_costume).find(|p| p.is_dir())
}

/// A subpasta de maior versão: `36.0.0`, `android-36.1`, `27.1.12297006`.
pub(crate) fn mais_nova(nomes: &[String]) -> Option<&String> {
    nomes.iter().max_by_key(|nome| {
        nome.split(|c: char| !c.is_ascii_digit())
            .filter_map(|parte| parte.parse::<u64>().ok())
            .collect::<Vec<_>>()
    })
}

fn subpasta_mais_nova(pasta: &Path) -> Option<PathBuf> {
    let nomes: Vec<String> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    Some(pasta.join(mais_nova(&nomes)?))
}

fn tem_java(home: &Path) -> bool {
    home.join("bin").join(executavel("java")).is_file()
}

/// Um `JAVA_HOME` que de fato tenha Java. O da máquina pode apontar para uma instalação
/// que já foi removida, e o Android Studio traz o seu junto.
fn primeiro_java(candidatas: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidatas.into_iter().find(|home| tem_java(home))
}

fn java_instalado() -> Option<PathBuf> {
    let declarado = std::env::var_os("JAVA_HOME").map(PathBuf::from);
    let do_studio = [
        ("ProgramFiles", "Android/Android Studio/jbr"),
        ("LOCALAPPDATA", "Programs/Android Studio/jbr"),
    ]
    .iter()
    .filter_map(|(var, resto)| std::env::var_os(var).map(|base| Path::new(&base).join(resto)));
    let fora_do_windows = [
        "/Applications/Android Studio.app/Contents/jbr/Contents/Home",
        "/opt/android-studio/jbr",
    ]
    .map(PathBuf::from);
    primeiro_java(
        declarado
            .into_iter()
            .chain(do_studio)
            .chain(fora_do_windows),
    )
}

fn java_no_path() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|pasta| pasta.join(executavel("java")).is_file())
    })
}

impl Ferramentas {
    /// Acha tudo o que o APK precisa; o erro diz o que falta e como instalar.
    pub fn achar() -> Result<Self, String> {
        let sdk = pasta_do_sdk().ok_or(
            "Não achei o SDK do Android. Instale o Android Studio, ou aponte ANDROID_HOME \
             para a pasta do SDK.",
        )?;
        let build = subpasta_mais_nova(&sdk.join("build-tools"))
            .ok_or("Falta o Android SDK Build-Tools (Android Studio → SDK Manager → SDK Tools).")?;
        let plataforma = subpasta_mais_nova(&sdk.join("platforms"))
            .ok_or("Falta uma plataforma Android (Android Studio → SDK Manager).")?;
        let ndk = subpasta_mais_nova(&sdk.join("ndk"))
            .ok_or("Falta o NDK (Android Studio → SDK Manager → SDK Tools → NDK).")?;
        let ndk_bin = subpasta_mais_nova(&ndk.join("toolchains/llvm/prebuilt"))
            .ok_or("O NDK instalado não tem compilador.")?
            .join("bin");
        let java_home = java_instalado();
        if java_home.is_none() && !java_no_path() {
            return Err(
                "Não achei o Java, que assina o APK. O Android Studio traz um junto; \
                        ou aponte JAVA_HOME para um JDK instalado."
                    .into(),
            );
        }
        let do_java = |nome: &str| {
            java_home.as_ref().map_or_else(
                || PathBuf::from(executavel(nome)),
                |home| home.join("bin").join(executavel(nome)),
            )
        };
        let (keytool, javac, java) = (do_java("keytool"), do_java("javac"), do_java("java"));
        let ferramentas = Self {
            aapt: build.join(executavel("aapt")),
            aapt2: build.join(executavel("aapt2")),
            zipalign: build.join(executavel("zipalign")),
            apksigner: build.join(script("apksigner", "bat")),
            adb: sdk.join("platform-tools").join(executavel("adb")),
            android_jar: plataforma.join("android.jar"),
            ndk_bin,
            keytool,
            javac,
            java,
            d8: build.join("lib/d8.jar"),
            java_home,
        };
        for arquivo in [
            &ferramentas.aapt,
            &ferramentas.aapt2,
            &ferramentas.zipalign,
            &ferramentas.apksigner,
            &ferramentas.android_jar,
            &ferramentas.d8,
        ] {
            if !arquivo.is_file() {
                return Err(format!("Falta no SDK: {}", arquivo.display()));
            }
        }
        Ok(ferramentas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_versao_se_compara_por_numero_e_nao_por_letra() {
        let nomes = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            mais_nova(&nomes(&[
                "android-34",
                "android-36.1",
                "android-36",
                "android-9"
            ])),
            Some(&"android-36.1".to_string())
        );
        assert_eq!(
            mais_nova(&nomes(&["9.0.0", "36.0.0", "35.0.1"])),
            Some(&"36.0.0".to_string())
        );
        assert_eq!(mais_nova(&[]), None);
    }

    #[test]
    fn o_java_home_apagado_e_ignorado() {
        let base = std::env::temp_dir().join(format!("aether-java-{}", std::process::id()));
        let bom = base.join("jbr");
        std::fs::create_dir_all(bom.join("bin")).unwrap();
        std::fs::write(bom.join("bin").join(executavel("java")), b"").unwrap();
        let apagado = base.join("jdk-removido");
        assert_eq!(primeiro_java([apagado.clone(), bom.clone()]), Some(bom));
        assert_eq!(primeiro_java([apagado]), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
