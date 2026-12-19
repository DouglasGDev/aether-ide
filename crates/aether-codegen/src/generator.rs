// Code generator — transforms DesignDocument into compilable Rust source.
// Phase 2: will implement IR → Rust code mapping.

use aether_core::DesignDocument;

pub struct GeneratedCode {
    pub screen_rs: String,
    pub cargo_toml: String,
}

pub fn generate_screen(_doc: &DesignDocument) -> GeneratedCode {
    // Phase 2: implement full codegen
    GeneratedCode {
        screen_rs: String::new(),
        cargo_toml: String::new(),
    }
}
