//! O Aurora Café para baixar (`docs/modelos/aurora-cafe.zip`) é o mesmo de `examples/cafe`.
//!
//! Depois de mudar o exemplo, refaça o arquivo:
//! `AETHER_MODELO=1 cargo test -p aether-codegen --test modelo`

use std::path::{Path, PathBuf};

/// Arquivo do exemplo e o lugar dele dentro do `.zip`. O código vai já na pasta do app,
/// que é onde a IDE o procura.
const ARQUIVOS: [(&str, &str); 8] = [
    ("README.md", "LEIA-ME.txt"),
    ("cafe.aetherproj", "cafe.aetherproj"),
    ("inicio.aether", "inicio.aether"),
    ("cardapio.aether", "cardapio.aether"),
    ("loja.aether", "loja.aether"),
    ("sobre.aether", "sobre.aether"),
    ("icone.png", "icone.png"),
    ("handlers.rs", "aurora_cafe_app/src/handlers.rs"),
];

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// O conteúdo de um arquivo do exemplo; o texto sai com o mesmo fim de linha em
/// qualquer checkout, para o `.zip` não mudar de um computador para outro.
fn conteudo(arquivo: &str) -> Vec<u8> {
    let bytes = std::fs::read(raiz().join("examples/cafe").join(arquivo)).unwrap();
    if arquivo.ends_with(".png") {
        return bytes;
    }
    String::from_utf8(bytes)
        .unwrap()
        .replace("\r\n", "\n")
        .into_bytes()
}

fn crc32(dados: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in dados {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

fn u16le(saida: &mut Vec<u8>, valores: &[u16]) {
    for v in valores {
        saida.extend_from_slice(&v.to_le_bytes());
    }
}

fn u32le(saida: &mut Vec<u8>, valores: &[u32]) {
    for v in valores {
        saida.extend_from_slice(&v.to_le_bytes());
    }
}

/// Um `.zip` comum, com data fixa, tudo dentro da pasta `aurora-cafe/`.
fn zipar() -> Vec<u8> {
    const DATA: u16 = (46 << 9) | (1 << 5) | 1; // 01/01/2026
    let mut zip = Vec::new();
    let mut indice = Vec::new();
    for (origem, destino) in ARQUIVOS {
        let nome = format!("aurora-cafe/{destino}");
        let dados = conteudo(origem);
        let comprimido = miniz_oxide::deflate::compress_to_vec(&dados, 9);
        let inicio = zip.len() as u32;
        let medidas = [crc32(&dados), comprimido.len() as u32, dados.len() as u32];

        u32le(&mut zip, &[0x0403_4b50]);
        u16le(&mut zip, &[20, 0, 8, 0, DATA]);
        u32le(&mut zip, &medidas);
        u16le(&mut zip, &[nome.len() as u16, 0]);
        zip.extend_from_slice(nome.as_bytes());
        zip.extend_from_slice(&comprimido);

        u32le(&mut indice, &[0x0201_4b50]);
        u16le(&mut indice, &[20, 20, 0, 8, 0, DATA]);
        u32le(&mut indice, &medidas);
        u16le(&mut indice, &[nome.len() as u16, 0, 0, 0, 0]);
        u32le(&mut indice, &[0, inicio]);
        indice.extend_from_slice(nome.as_bytes());
    }
    let (onde, tamanho) = (zip.len() as u32, indice.len() as u32);
    zip.extend(indice);
    u32le(&mut zip, &[0x0605_4b50]);
    let total = ARQUIVOS.len() as u16;
    u16le(&mut zip, &[0, 0, total, total]);
    u32le(&mut zip, &[tamanho, onde]);
    u16le(&mut zip, &[0]);
    zip
}

#[test]
fn o_modelo_para_baixar_esta_em_dia_com_o_exemplo() {
    let destino = raiz().join("docs/modelos/aurora-cafe.zip");
    let novo = zipar();
    if std::env::var_os("AETHER_MODELO").is_some() {
        std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
        std::fs::write(&destino, &novo).unwrap();
    }
    assert!(
        std::fs::read(&destino).is_ok_and(|atual| atual == novo),
        "refaça com AETHER_MODELO=1 cargo test -p aether-codegen --test modelo"
    );
}

/// Quem copia o modelo confia que a lista da tela e a tabela do código dizem o mesmo.
#[test]
fn o_cardapio_da_tela_e_o_do_codigo_sao_o_mesmo() {
    let tela = String::from_utf8(conteudo("cardapio.aether")).unwrap();
    let codigo = String::from_utf8(conteudo("handlers.rs")).unwrap();
    let mut conferidos = 0;
    for lista in tela.split("\"items\": String(\"").skip(1) {
        let texto = &lista[..lista.find("\")").unwrap()];
        for item in texto.split("\\n") {
            let (nome, preco) = item.split_once(" · R$ ").unwrap();
            let centavos: u32 = preco.replace(',', "").parse().unwrap();
            let linha = format!("(\"{nome}\", {centavos})");
            assert!(codigo.contains(&linha), "falta {linha} no handlers.rs");
            conferidos += 1;
        }
    }
    assert_eq!(conferidos, 11);
}
