#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    #[error("nome de conta inválido: {0}")]
    InvalidName(String),
    #[error("quantia inválida: {0}")]
    InvalidAsset(String),
    #[error("chave inválida: {0}")]
    InvalidKey(String),
    #[error("falha ao assinar: {0}")]
    Signing(String),
    #[error("endpoint recusado: {0}")]
    Endpoint(String),
    #[error("erro de rede: {0}")]
    Network(String),
    #[error("a rede respondeu com erro: {0}")]
    Chain(String),
    #[error("resposta inesperada: {0}")]
    Decode(String),
    #[error("a rede não é a esperada: esperado {expected}, recebido {got}")]
    ChainMismatch { expected: String, got: String },
    #[error("cofre de chaves: {0}")]
    Keychain(String),
    #[error("transação inválida: {0}")]
    InvalidTransaction(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
