//! Os passos, na ordem: compilar, empacotar, alinhar, assinar e, se pedido, instalar.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ferramentas::{ANDROID_MINIMO, Ferramentas, script};
use crate::icone::{self, Icone};
use crate::{ALVO, BIBLIOTECA};

const ABI: &str = "arm64-v8a";
/// Acima do 34 o Android desenha por baixo das barras do sistema, e o app ainda não
/// reserva esse espaço.
const ANDROID_ALVO: u32 = 34;
/// A chave de teste do Android: senha e apelido são convenção pública.
const SENHA_DE_TESTE: &str = "android";
const APELIDO_DE_TESTE: &str = "androiddebugkey";
/// A atividade dos apps, com o que o Android só entrega a código Java. Vai dentro da IDE e é
/// compilada junto com cada APK.
const JAVA: [(&str, &str); 2] = [
    (
        "AetherActivity.java",
        include_str!("../java/br/aether/runtime/AetherActivity.java"),
    ),
    (
        "Arquivos.java",
        include_str!("../java/br/aether/runtime/Arquivos.java"),
    ),
];
/// As permissões que só entram no APK quando o código do app chama a função que precisa delas.
const PERMISSOES: [(&str, &[&str]); 2] = [
    (
        "pedir_localizacao(",
        &["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"],
    ),
    ("vibrar(", &["VIBRATE"]),
];
/// A cor do ícone quando o app gerado não diz a do tema.
const COR_PADRAO: [u8; 3] = [37, 99, 235];

/// O app gerado que vai virar APK.
#[derive(Debug)]
pub struct App {
    pub pasta: PathBuf,
    /// O nome do pacote do cargo.
    pub nome: String,
    /// O nome embaixo do ícone.
    pub rotulo: String,
    /// O identificador no Android, `br.aether.<nome>`.
    pub pacote: String,
    /// O `icone.png` do projeto, quando há um.
    pub icone: Option<PathBuf>,
    /// A cor principal do tema, para o ícone feito com a inicial.
    pub cor: [u8; 3],
}

impl App {
    pub fn ler(pasta: &Path) -> Result<Self, String> {
        let manifesto = std::fs::read_to_string(pasta.join("Cargo.toml"))
            .map_err(|erro| format!("Não achei o app gerado em {}: {erro}", pasta.display()))?;
        if manifesto.contains("aether-data") {
            return Err(
                "O APK ainda não leva fontes de dados ligadas a banco ou internet. \
                 Fontes com linhas gravadas no projeto funcionam."
                    .into(),
            );
        }
        if !manifesto.contains(&format!("name = \"{BIBLIOTECA}\"")) {
            return Err("O app foi gerado por uma versão anterior: gere o projeto de novo.".into());
        }
        let nome = manifesto
            .lines()
            .find_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"'))
            .ok_or("O Cargo.toml do app não tem nome.")?
            .to_string();
        Ok(Self {
            // Inteiro: as ferramentas do Android rodam de dentro da pasta de montagem, e
            // um caminho relativo passaria a apontar para outro lugar.
            pasta: std::path::absolute(pasta).map_err(|erro| erro.to_string())?,
            // O nome do projeto como foi escrito; sem ele, o do pacote.
            rotulo: rotulo(
                texto_do_manifesto(&manifesto, "rotulo")
                    .as_deref()
                    .unwrap_or(&nome),
            ),
            pacote: pacote(&nome),
            nome,
            icone: icone::procurar(pasta),
            cor: cor(&manifesto).unwrap_or(COR_PADRAO),
        })
    }

    pub fn apk(&self) -> PathBuf {
        self.pasta.join("apk").join(format!("{}.apk", self.nome))
    }
}

/// O valor de uma linha `chave = "valor"` dos metadados do pacote.
fn texto_do_manifesto(manifesto: &str, chave: &str) -> Option<String> {
    let inicio = format!("{chave} = \"");
    let valor = manifesto
        .lines()
        .find_map(|l| l.strip_prefix(inicio.as_str())?.strip_suffix('"'))?;
    Some(valor.replace("\\\"", "\"").replace("\\\\", "\\"))
}

/// A linha `cor = "#rrggbb"` que o gerador escreve nos metadados do pacote.
fn cor(manifesto: &str) -> Option<[u8; 3]> {
    let hex = manifesto
        .lines()
        .find_map(|l| l.strip_prefix("cor = \"#")?.strip_suffix('"'))?;
    let numero = u32::from_str_radix(hex, 16)
        .ok()
        .filter(|_| hex.len() == 6)?;
    let [_, r, g, b] = numero.to_be_bytes();
    Some([r, g, b])
}

fn rotulo(nome: &str) -> String {
    let limpo = nome.replace('_', " ");
    let mut letras = limpo.chars();
    match letras.next() {
        Some(primeira) => primeira.to_uppercase().chain(letras).collect(),
        None => "App".into(),
    }
}

/// Cada parte do identificador começa por letra e só tem letras minúsculas, números e `_`.
fn pacote(nome: &str) -> String {
    let mut parte: String = nome
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if !parte.starts_with(|c: char| c.is_ascii_lowercase()) {
        parte.insert_str(0, "app_");
    }
    format!("br.aether.{parte}")
}

fn xml(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// O código Rust do app sem as linhas de comentário, para saber o que ele chama.
fn codigo(pasta: &Path) -> String {
    let mut junto = String::new();
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return junto;
    };
    for caminho in entradas.filter_map(Result::ok).map(|e| e.path()) {
        if caminho.is_dir() {
            junto.push_str(&codigo(&caminho));
        } else if caminho.extension().is_some_and(|e| e == "rs")
            && let Ok(fonte) = std::fs::read_to_string(&caminho)
        {
            for linha in fonte.lines().filter(|l| !l.trim_start().starts_with("//")) {
                junto.push_str(linha);
                junto.push('\n');
            }
        }
    }
    junto
}

/// As permissões do Android que o app vai pedir, além da internet.
fn permissoes(codigo: &str) -> Vec<&'static str> {
    PERMISSOES
        .iter()
        .filter(|(chamada, _)| codigo.contains(chamada))
        .flat_map(|(_, nomes)| nomes.iter().copied())
        .collect()
}

fn manifesto(app: &App, permissoes: &[&str]) -> String {
    let extras: String = permissoes
        .iter()
        .map(|nome| format!("\n  <uses-permission android:name=\"android.permission.{nome}\" />"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{pacote}" android:versionCode="1" android:versionName="0.1.0">
  <uses-sdk android:minSdkVersion="{ANDROID_MINIMO}" android:targetSdkVersion="{ANDROID_ALVO}" />
  <uses-permission android:name="android.permission.INTERNET" />{extras}
  <application android:label="{rotulo}" android:icon="@mipmap/icone"
      android:roundIcon="@mipmap/icone" android:hasCode="true" android:debuggable="true">
    <activity android:name="br.aether.runtime.AetherActivity" android:exported="true"
        android:configChanges="orientation|screenSize|screenLayout|smallestScreenSize|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection"
        android:theme="@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen"
        android:windowSoftInputMode="adjustPan">
      <meta-data android:name="android.app.lib_name" android:value="{BIBLIOTECA}" />
      <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
      </intent-filter>
    </activity>
    <provider android:name="br.aether.runtime.Arquivos" android:authorities="{pacote}.arquivos"
        android:exported="false" android:grantUriPermissions="true" />
  </application>
</manifest>
"#,
        pacote = app.pacote,
        rotulo = xml(&app.rotulo),
    )
}

fn rodar(comando: &mut Command, passo: &str) -> Result<(), String> {
    let situacao = comando
        .status()
        .map_err(|erro| format!("{passo}: não foi possível executar ({erro})"))?;
    if situacao.success() {
        Ok(())
    } else {
        Err(format!("{passo} falhou — veja as linhas acima."))
    }
}

fn pasta_do_target(app: &App) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| app.pasta.join("target"))
}

fn compilar(app: &App, f: &Ferramentas) -> Result<PathBuf, String> {
    let ligador = f
        .ndk_bin
        .join(script(&format!("{ALVO}{ANDROID_MINIMO}-clang"), "cmd"));
    let cxx = f
        .ndk_bin
        .join(script(&format!("{ALVO}{ANDROID_MINIMO}-clang++"), "cmd"));
    let ar = f.ndk_bin.join(if cfg!(windows) {
        "llvm-ar.exe"
    } else {
        "llvm-ar"
    });
    let sufixo = ALVO.replace('-', "_");
    let maiusculo = sufixo.to_ascii_uppercase();
    rodar(
        Command::new("cargo")
            .args([
                "build",
                "--release",
                "--target",
                ALVO,
                "--example",
                BIBLIOTECA,
            ])
            .current_dir(&app.pasta)
            .env(format!("CC_{sufixo}"), &ligador)
            .env(format!("CXX_{sufixo}"), &cxx)
            .env(format!("AR_{sufixo}"), &ar)
            .env(format!("CARGO_TARGET_{maiusculo}_LINKER"), &ligador)
            // Aparelhos com páginas de 16 KB só carregam bibliotecas alinhadas assim.
            .env(
                format!("CARGO_TARGET_{maiusculo}_RUSTFLAGS"),
                "-C link-arg=-Wl,-z,max-page-size=16384",
            )
            .env("CARGO_PROFILE_RELEASE_STRIP", "true"),
        "A compilação para Android",
    )
    .map_err(|erro| format!("{erro} Se o alvo falta, rode: rustup target add {ALVO}"))?;
    Ok(pasta_do_target(app)
        .join(ALVO)
        .join("release/examples")
        .join(format!("lib{BIBLIOTECA}.so")))
}

/// Compila a atividade Java e a transforma no `classes.dex`, na raiz da montagem.
fn compilar_java(montagem: &Path, f: &Ferramentas) -> Result<(), String> {
    let pacote = montagem.join("java/br/aether/runtime");
    let classes = montagem.join("classes");
    std::fs::create_dir_all(&pacote).map_err(|e| e.to_string())?;
    let mut javac = Command::new(&f.javac);
    javac
        .args(["-encoding", "utf-8", "--release", "11", "-d", "classes"])
        .arg("-classpath")
        .arg(&f.android_jar)
        .current_dir(montagem);
    for (arquivo, fonte) in JAVA {
        std::fs::write(pacote.join(arquivo), fonte).map_err(|e| e.to_string())?;
        javac.arg(format!("java/br/aether/runtime/{arquivo}"));
    }
    rodar(&mut javac, "O javac")?;
    let mut compiladas = Vec::new();
    let relativa = "br/aether/runtime";
    for entrada in std::fs::read_dir(classes.join(relativa)).map_err(|e| e.to_string())? {
        let nome = entrada.map_err(|e| e.to_string())?.file_name();
        compiladas.push(format!("classes/{relativa}/{}", nome.to_string_lossy()));
    }
    // O d8 pelo jar, sem o `.bat`: ele herdaria um `JAVA_HOME` que pode apontar para o nada.
    rodar(
        Command::new(&f.java)
            .arg("-cp")
            .arg(&f.d8)
            .args(["com.android.tools.r8.D8", "--release", "--min-api"])
            .arg(ANDROID_MINIMO.to_string())
            .arg("--lib")
            .arg(&f.android_jar)
            .args(["--output", "."])
            .args(&compiladas)
            .current_dir(montagem),
        "O d8",
    )
}

/// A chave de teste do usuário; o Android Studio cria a mesma na primeira vez.
fn chave(f: &Ferramentas) -> Result<PathBuf, String> {
    let casa = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or("Não sei onde fica a sua pasta de usuário.")?;
    let chave = Path::new(&casa).join(".android/debug.keystore");
    if !chave.is_file() {
        std::fs::create_dir_all(chave.parent().expect("tem pasta")).map_err(|e| e.to_string())?;
        rodar(
            Command::new(&f.keytool)
                .args(["-genkeypair", "-keyalg", "RSA", "-keysize", "2048"])
                .args([
                    "-validity",
                    "10000",
                    "-dname",
                    "CN=Android Debug,O=Android,C=US",
                ])
                .args(["-storepass", SENHA_DE_TESTE, "-keypass", SENHA_DE_TESTE])
                .args(["-alias", APELIDO_DE_TESTE, "-keystore"])
                .arg(&chave),
            "A criação da chave de teste",
        )?;
    }
    Ok(chave)
}

/// Compila e fecha o APK. `diga` recebe uma linha por passo.
pub fn montar(app: &App, f: &Ferramentas, diga: &dyn Fn(&str)) -> Result<PathBuf, String> {
    // Antes de compilar: imagem ruim não pode custar minutos de espera.
    let icone = match &app.icone {
        Some(caminho) => {
            diga(&format!("Ícone: {}", caminho.display()));
            Icone::do_arquivo(caminho)?
        }
        None => {
            diga("Ícone: a inicial do nome. Para usar o seu: Projeto → Ícone do app…");
            Icone::da_inicial(&app.rotulo, app.cor)
        }
    };
    diga("1/4 Compilando para Android (a primeira vez demora alguns minutos)…");
    let biblioteca = compilar(app, f)?;

    diga("2/4 Empacotando…");
    let montagem = app.pasta.join("apk/montagem");
    if montagem.exists() {
        std::fs::remove_dir_all(&montagem).map_err(|e| e.to_string())?;
    }
    let dentro = format!("lib/{ABI}/lib{BIBLIOTECA}.so");
    std::fs::create_dir_all(montagem.join("lib").join(ABI)).map_err(|e| e.to_string())?;
    std::fs::copy(&biblioteca, montagem.join(&dentro))
        .map_err(|erro| format!("Não achei {}: {erro}", biblioteca.display()))?;
    let permissoes = permissoes(&codigo(&app.pasta.join("src")));
    if !permissoes.is_empty() {
        diga(&format!(
            "Permissões que o app usa: {}",
            permissoes.join(", ")
        ));
    }
    std::fs::write(
        montagem.join("AndroidManifest.xml"),
        manifesto(app, &permissoes),
    )
    .map_err(|e| e.to_string())?;
    compilar_java(&montagem, f)?;
    icone.escrever(&montagem.join("res"))?;
    rodar(
        Command::new(&f.aapt2)
            .args(["compile", "--dir", "res", "-o", "res.zip"])
            .current_dir(&montagem),
        "O aapt2",
    )?;
    rodar(
        Command::new(&f.aapt2)
            .args([
                "link",
                "-o",
                "base.apk",
                "--manifest",
                "AndroidManifest.xml",
                "-I",
            ])
            .arg(&f.android_jar)
            .arg("res.zip")
            .current_dir(&montagem),
        "O aapt2",
    )?;
    // Caminho relativo: é ele que vira o caminho dentro do pacote.
    rodar(
        Command::new(&f.aapt)
            .args(["add", "base.apk", &dentro, "classes.dex"])
            .current_dir(&montagem),
        "O aapt",
    )?;

    diga("3/4 Alinhando…");
    rodar(
        Command::new(&f.zipalign)
            .args(["-f", "-p", "4", "base.apk", "alinhado.apk"])
            .current_dir(&montagem),
        "O zipalign",
    )?;

    diga("4/4 Assinando com a chave de teste…");
    let saida = app.apk();
    let mut assinador = Command::new(&f.apksigner);
    match &f.java_home {
        Some(home) => assinador.env("JAVA_HOME", home),
        None => assinador.env_remove("JAVA_HOME"),
    };
    rodar(
        assinador
            // Sem isto o Java novo despeja quatro linhas de aviso na Saída.
            .arg("-J-enable-native-access=ALL-UNNAMED")
            .arg("sign")
            .arg("--ks")
            .arg(chave(f)?)
            .args(["--ks-pass", &format!("pass:{SENHA_DE_TESTE}")])
            .args(["--key-pass", &format!("pass:{SENHA_DE_TESTE}")])
            // O `.idsig` da v4 só serve para instalar aos pedaços e só atrapalha na pasta.
            .args(["--v4-signing-enabled", "false"])
            .args(["--ks-key-alias", APELIDO_DE_TESTE, "--out"])
            .arg(&saida)
            .arg("alinhado.apk")
            .current_dir(&montagem),
        "O apksigner",
    )?;
    let _ = std::fs::remove_dir_all(&montagem);
    Ok(saida)
}

#[derive(Debug, PartialEq)]
enum Aparelho {
    Nenhum,
    SemPermissao,
    Pronto(String),
}

/// Lê a resposta de `adb devices`: o primeiro aparelho pronto, ou por que não há.
fn aparelho(lista: &str) -> Aparelho {
    let mut sem_permissao = false;
    for linha in lista.lines().skip(1) {
        match linha.split_whitespace().collect::<Vec<_>>().as_slice() {
            [serie, "device", ..] => return Aparelho::Pronto(serie.to_string()),
            [_, "unauthorized", ..] => sem_permissao = true,
            _ => {}
        }
    }
    if sem_permissao {
        Aparelho::SemPermissao
    } else {
        Aparelho::Nenhum
    }
}

/// Instala no celular ligado por USB e abre o app.
pub fn instalar(app: &App, f: &Ferramentas, diga: &dyn Fn(&str)) -> Result<(), String> {
    let lista = Command::new(&f.adb)
        .arg("devices")
        .output()
        .map_err(|erro| format!("Não consegui falar com o adb: {erro}"))?;
    let serie = match aparelho(&String::from_utf8_lossy(&lista.stdout)) {
        Aparelho::Pronto(serie) => serie,
        Aparelho::SemPermissao => {
            return Err(
                "O celular está ligado, mas falta autorizar: desbloqueie a tela e \
                        toque em Permitir no aviso de depuração USB."
                    .into(),
            );
        }
        Aparelho::Nenhum => {
            return Err(
                "Nenhum celular encontrado. Ligue o cabo USB, ative a Depuração USB \
                        nas Opções do desenvolvedor e toque em Permitir no aparelho."
                    .into(),
            );
        }
    };
    let adb = || {
        let mut comando = Command::new(&f.adb);
        comando.args(["-s", &serie]);
        comando
    };
    let abi = adb()
        .args(["shell", "getprop", "ro.product.cpu.abilist"])
        .output()
        .map_err(|e| e.to_string())?;
    if !String::from_utf8_lossy(&abi.stdout).contains(ABI) {
        return Err("Este aparelho é de 32 bits; o APK é só para 64 bits.".into());
    }
    diga("Instalando no celular…");
    rodar(adb().args(["install", "-r"]).arg(app.apk()), "A instalação")?;
    diga("Abrindo o app…");
    rodar(
        adb()
            .args(["shell", "am", "start", "-n"])
            .arg(format!("{}/android.app.NativeActivity", app.pacote)),
        "A abertura do app",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_nome_do_app_vira_rotulo_e_identificador_validos() {
        assert_eq!(rotulo("minha_loja"), "Minha loja");
        assert_eq!(pacote("minha_loja"), "br.aether.minha_loja");
        assert_eq!(pacote("2048 & Cia"), "br.aether.app_2048cia");
        assert_eq!(pacote(""), "br.aether.app_");
    }

    #[test]
    fn o_nome_embaixo_do_icone_e_o_do_projeto() {
        let manifesto = "rotulo = \"Aurora Café \\\"da Praça\\\"\"\n";
        assert_eq!(
            texto_do_manifesto(manifesto, "rotulo").as_deref(),
            Some("Aurora Café \"da Praça\"")
        );
        assert_eq!(texto_do_manifesto("cor = \"#000000\"\n", "rotulo"), None);
        assert_eq!(rotulo("Aurora Café"), "Aurora Café");
    }

    #[test]
    fn a_pasta_relativa_vira_caminho_inteiro() {
        let relativa = PathBuf::from(format!("alvo-relativo-{}", std::process::id()));
        std::fs::create_dir_all(&relativa).unwrap();
        std::fs::write(
            relativa.join("Cargo.toml"),
            format!("[package]\nname = \"x\"\n[[example]]\nname = \"{BIBLIOTECA}\"\n"),
        )
        .unwrap();
        let app = App::ler(&relativa);
        let _ = std::fs::remove_dir_all(&relativa);
        assert!(app.expect("app lido").apk().is_absolute());
    }

    #[test]
    fn a_permissao_vem_do_que_o_codigo_chama() {
        assert!(permissoes("app.message(\"oi\");").is_empty());
        assert_eq!(
            permissoes("app.pedir_localizacao(\"Onde\");\napp.vibrar(80);"),
            ["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION", "VIBRATE"]
        );
        let base = std::env::temp_dir().join(format!("aether-perm-{}", std::process::id()));
        std::fs::create_dir_all(base.join("telas")).unwrap();
        std::fs::write(base.join("handlers.rs"), "// app.vibrar(1);\nfn a() {}\n").unwrap();
        std::fs::write(base.join("telas/b.rs"), "app.pedir_localizacao(\"x\");\n").unwrap();
        let lido = permissoes(&codigo(&base));
        assert_eq!(lido, ["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn o_manifesto_aponta_a_biblioteca_e_escapa_o_nome() {
        let app = App {
            pasta: PathBuf::new(),
            nome: "x".into(),
            rotulo: "Pão & <Cia>".into(),
            pacote: "br.aether.x".into(),
            icone: None,
            cor: COR_PADRAO,
        };
        let texto = manifesto(&app, &["VIBRATE"]);
        assert!(texto.contains("android:name=\"br.aether.runtime.AetherActivity\""));
        assert!(texto.contains("android:authorities=\"br.aether.x.arquivos\""));
        assert!(texto.contains("android.permission.VIBRATE"));
        assert!(!texto.contains("LOCATION"), "só o que o app usa");
        assert!(texto.contains("android:value=\"aether_app\""));
        assert!(texto.contains("Pão &amp; &lt;Cia&gt;"));
        assert!(texto.contains("package=\"br.aether.x\""));
        assert!(texto.contains("android:icon=\"@mipmap/icone\""));
    }

    #[test]
    fn a_cor_do_icone_vem_do_manifesto_do_app() {
        let texto = "[package.metadata.aether]\ncor = \"#0a80ff\"\n";
        assert_eq!(cor(texto), Some([10, 128, 255]));
        // Uma biblioteca chamada `cor` não é a cor.
        assert_eq!(cor("cor = \"1.0\"\n"), None);
        assert_eq!(cor("cor = \"#fff\"\n"), None);
    }

    #[test]
    fn o_adb_diz_se_ha_celular_e_se_falta_permitir() {
        let pronto = "List of devices attached\nR58M123 device\n";
        assert_eq!(aparelho(pronto), Aparelho::Pronto("R58M123".into()));
        let pedindo = "List of devices attached\nR58M123\tunauthorized\n";
        assert_eq!(aparelho(pedindo), Aparelho::SemPermissao);
        assert_eq!(aparelho("List of devices attached\n\n"), Aparelho::Nenhum);
    }

    #[test]
    fn app_antigo_ou_com_banco_e_recusado_com_o_motivo() {
        let pasta = std::env::temp_dir().join(format!("aether-apk-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let escrever = |texto: &str| std::fs::write(pasta.join("Cargo.toml"), texto).unwrap();
        escrever("[package]\nname = \"loja\"\n");
        assert!(
            App::ler(&pasta)
                .unwrap_err()
                .contains("gere o projeto de novo")
        );
        escrever("[dependencies]\naether-data = { path = \"x\" }\n");
        assert!(App::ler(&pasta).unwrap_err().contains("banco ou internet"));
        escrever("[package]\nname = \"loja\"\n\n[[example]]\nname = \"aether_app\"\n");
        let app = App::ler(&pasta).unwrap();
        assert_eq!((app.nome.as_str(), app.rotulo.as_str()), ("loja", "Loja"));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
