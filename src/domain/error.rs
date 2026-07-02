/// Errors raised inside the domain and its adapters.
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("invalid version '{0}': {1}")]
    InvalidVersion(String, String),
    #[error("git error: {0}")]
    Git(String),
    #[error("render error: {0}")]
    Render(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("configuration error: {0}")]
    Config(String),
}
