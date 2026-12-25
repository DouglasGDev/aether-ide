//! O app de demonstração do repositório precisa continuar abrindo e gerando.

use aether_codegen::{CodegenConfig, generate_project};
use aether_core::{AppProject, DesignDocument, ThemeMode};
use std::path::Path;

#[test]
fn a_vitrine_abre_e_vira_app_com_o_tema_dela() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/vitrine");
    let ler = |arquivo: &str| std::fs::read_to_string(pasta.join(arquivo)).unwrap();
    let projeto = AppProject::from_ron(&ler("vitrine.aetherproj")).unwrap();
    let telas: Vec<(String, DesignDocument)> = projeto
        .screens
        .iter()
        .map(|tela| {
            let doc = DesignDocument::from_ron(&ler(&tela.file)).unwrap();
            (tela.name.clone(), doc)
        })
        .collect();
    for (nome, doc) in &telas {
        doc.validate().unwrap();
        assert_eq!(doc.mode, ThemeMode::Dark, "{nome}");
        assert!(!doc.theme.is_empty(), "{nome}: o tema viaja com a tela");
    }
    let telas: Vec<(&str, &DesignDocument)> = telas.iter().map(|(n, d)| (n.as_str(), d)).collect();
    let arquivos = generate_project(
        &projeto,
        &telas,
        &CodegenConfig {
            project_name: "vitrine_app".into(),
            runtime_path: "../../../crates/aether-runtime".into(),
        },
    )
    .unwrap();
    let modulos = arquivos
        .iter()
        .filter(|a| a.path.starts_with("src/screens/") && !a.path.ends_with("mod.rs"))
        .count();
    assert_eq!(modulos, 4, "um módulo por tela");
    // Só para rodar o app à mão: `VITRINE_DESTINO=pasta cargo test -p aether-codegen`.
    if let Ok(destino) = std::env::var("VITRINE_DESTINO") {
        for arquivo in &arquivos {
            let caminho = Path::new(&destino).join(&arquivo.path);
            std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            std::fs::write(caminho, &arquivo.content).unwrap();
        }
    }
}

#[test]
fn o_cafe_abre_e_vira_app_com_o_tema_dele() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cafe");
    let ler = |arquivo: &str| std::fs::read_to_string(pasta.join(arquivo)).unwrap();
    let projeto = AppProject::from_ron(&ler("cafe.aetherproj")).unwrap();
    let telas: Vec<(String, DesignDocument)> = projeto
        .screens
        .iter()
        .map(|tela| {
            let doc = DesignDocument::from_ron(&ler(&tela.file)).unwrap();
            doc.validate().unwrap();
            assert_eq!(doc.mode, ThemeMode::Light, "{}", tela.name);
            (tela.name.clone(), doc)
        })
        .collect();
    let telas: Vec<(&str, &DesignDocument)> = telas.iter().map(|(n, d)| (n.as_str(), d)).collect();
    let arquivos = generate_project(
        &projeto,
        &telas,
        &CodegenConfig {
            project_name: "cafe_app".into(),
            runtime_path: "../../../crates/aether-runtime".into(),
        },
    )
    .unwrap();
    let modulos = arquivos
        .iter()
        .filter(|a| a.path.starts_with("src/screens/") && !a.path.ends_with("mod.rs"))
        .count();
    assert_eq!(modulos, 4, "um módulo por tela");
}
