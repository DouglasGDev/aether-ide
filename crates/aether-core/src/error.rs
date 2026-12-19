use thiserror::Error;

#[derive(Debug, Error)]
pub enum AetherError {
    #[error("invalid document: {0}")]
    InvalidDocument(String),

    #[error("component not found: {0}")]
    ComponentNotFound(String),

    #[error("invalid property: {0}")]
    InvalidProperty(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("codegen error: {0}")]
    Codegen(String),

    #[error("runtime error: {0}")]
    Runtime(String),
}

impl From<ron::Error> for AetherError {
    fn from(e: ron::Error) -> Self {
        AetherError::Serialization(e.to_string())
    }
}

impl From<ron::error::SpannedError> for AetherError {
    fn from(e: ron::error::SpannedError) -> Self {
        AetherError::Serialization(e.to_string())
    }
}
