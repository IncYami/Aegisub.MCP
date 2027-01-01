use std::fmt;

#[derive(Debug)]
pub struct SubtitleError(pub(crate) String);

impl fmt::Display for SubtitleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SubtitleError {}

pub(crate) type Result<T> = std::result::Result<T, SubtitleError>;

pub(crate) fn error(message: impl Into<String>) -> SubtitleError {
    SubtitleError(message.into())
}
