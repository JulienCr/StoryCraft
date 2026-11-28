//! What a note operation can refuse.

#[derive(Debug, thiserror::Error)]
pub enum AnnotationError {
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, AnnotationError>;

pub(crate) fn invalid<T>(msg: impl Into<String>) -> Result<T> {
    Err(AnnotationError::Invalid(msg.into()))
}
