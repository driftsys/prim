//! Engine error types — part of the public contract.

/// An error returned by [`crate::format`] when a source cannot be formatted.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// The source could not be parsed as its format. The string carries the
    /// underlying parser's message (including location, when available).
    #[error("{0}")]
    Parse(String),
    /// The formatted Markdown would say something else than the source.
    #[error("not formatted, because the result would change the meaning of the file")]
    MeaningChanged,
    /// Repeated runs of the Markdown formatter do not reach a stable result.
    #[error("not formatted, because the result would not be stable")]
    Unstable,
}
