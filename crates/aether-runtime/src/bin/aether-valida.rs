//! `aether-valida <arquivo.aetherproj | arquivo.aether> [mais arquivos...]`
//!
//! Abre o app desenhado, clica em cada ação declarada e confere se ela foi para a
//! tela prometida, mexeu o registro prometido e deixou a letra legível — sem janela,
//! sem GPU e sem tocar no mouse do usuário. Sai com código diferente de zero quando
//! algo bloqueia, é o que o `rodar.bat validar` usa como porteira.

use std::process::ExitCode;

use aether_runtime::validar;

fn main() -> ExitCode {
    let arquivos: Vec<String> = std::env::args().skip(1).collect();
    if arquivos.is_empty() {
        eprintln!("uso: aether-valida <arquivo.aetherproj|arquivo.aether> [...]");
        return ExitCode::from(2);
    }
    let bloqueada = validar::conferir_todos(&arquivos);
    if bloqueada {
        eprintln!("a validação encontrou bloqueios.");
        return ExitCode::FAILURE;
    }
    println!("validação ok: as ações levam aonde o desenho manda.");
    ExitCode::SUCCESS
}
