//! O que o app pede ao aparelho (câmera, galeria, localização, vibração, compartilhar e
//! link) e o que volta. O handler só anota o pedido no [`App`](crate::App); quem atende é o
//! laço da janela, depois dele. No Android a ponte é a atividade Java que vai no APK; no
//! computador só o link funciona, e o resto avisa que é do celular.

/// Um pedido anotado por um handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pedido {
    /// Abrir a câmera; a foto vai para o componente nomeado.
    Foto(String),
    /// Escolher uma foto que já está no aparelho.
    Galeria(String),
    Localizacao(String),
    Vibrar(u32),
    Compartilhar(String),
    AbrirLink(String),
}

/// O que o aparelho devolve a um pedido que esperava resposta.
#[derive(Debug, Clone, PartialEq)]
pub enum Resposta {
    Foto {
        destino: String,
        caminho: String,
    },
    Local {
        destino: String,
        latitude: f64,
        longitude: f64,
    },
    /// A pessoa desistiu: nada muda na tela.
    Nada,
    Erro(String),
}

/// Lê uma linha da atividade Java: os campos vêm separados por tabulação.
#[cfg(any(target_os = "android", test))]
pub(crate) fn ler(linha: &str) -> Option<Resposta> {
    let campos: Vec<&str> = linha.split('\t').collect();
    Some(match campos.as_slice() {
        ["foto", destino, caminho] => Resposta::Foto {
            destino: destino.to_string(),
            caminho: caminho.to_string(),
        },
        ["local", destino, latitude, longitude] => Resposta::Local {
            destino: destino.to_string(),
            latitude: latitude.parse().ok()?,
            longitude: longitude.parse().ok()?,
        },
        ["nada"] => Resposta::Nada,
        ["erro", aviso] => Resposta::Erro(aviso.to_string()),
        _ => return None,
    })
}

/// Atende um pedido. `Ok(true)`: a resposta vem depois. `Ok(false)`: já está feito.
/// `Err`: não deu, e o texto é o aviso para a tela.
#[cfg(target_os = "android")]
pub(crate) fn atender(pedido: &Pedido) -> Result<bool, String> {
    crate::android::atender(pedido)
}

#[cfg(not(target_os = "android"))]
pub(crate) fn atender(pedido: &Pedido) -> Result<bool, String> {
    match pedido {
        Pedido::Foto(_) => Err("A câmera só existe no celular.".into()),
        Pedido::Galeria(_) => Err("Escolher foto só funciona no celular.".into()),
        Pedido::Localizacao(_) => Err("A localização só funciona no celular.".into()),
        Pedido::Vibrar(_) => Err("Vibrar só funciona no celular.".into()),
        Pedido::Compartilhar(_) => Err("Compartilhar só funciona no celular.".into()),
        Pedido::AbrirLink(endereco) => abrir_no_navegador(endereco).map(|()| false),
    }
}

/// No computador só endereços da internet: o resto abriria programas pela mão do app.
#[cfg(not(target_os = "android"))]
fn abrir_no_navegador(endereco: &str) -> Result<(), String> {
    if !(endereco.starts_with("https://") || endereco.starts_with("http://")) {
        return Err(format!("No computador só abro links http: {endereco}"));
    }
    let (programa, antes): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    std::process::Command::new(programa)
        .args(antes)
        .arg(endereco)
        .spawn()
        .map(|_| ())
        .map_err(|erro| format!("Não consegui abrir o navegador: {erro}"))
}

/// A próxima resposta que já chegou. No computador nada fica esperando.
pub(crate) fn proxima_resposta() -> Option<Resposta> {
    #[cfg(target_os = "android")]
    {
        crate::android::proxima_resposta()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_linhas_da_atividade_viram_respostas() {
        assert_eq!(
            ler("foto\tImagem1\t/data/x.jpg"),
            Some(Resposta::Foto {
                destino: "Imagem1".into(),
                caminho: "/data/x.jpg".into()
            })
        );
        assert_eq!(
            ler("local\tOnde\t-23.5\t-46.25"),
            Some(Resposta::Local {
                destino: "Onde".into(),
                latitude: -23.5,
                longitude: -46.25
            })
        );
        assert_eq!(ler("nada"), Some(Resposta::Nada));
        assert_eq!(
            ler("erro\tSem câmera."),
            Some(Resposta::Erro("Sem câmera.".into()))
        );
        assert_eq!(ler("local\tOnde\tx\ty"), None);
        assert_eq!(ler("outra coisa"), None);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn no_computador_o_que_e_do_celular_avisa() {
        let aviso = atender(&Pedido::Foto("Foto".into())).unwrap_err();
        assert!(aviso.contains("celular"));
        assert!(atender(&Pedido::AbrirLink("file:///c:/x.exe".into())).is_err());
    }
}
