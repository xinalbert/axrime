use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Exact,
    Completion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: Arc<str>,
    pub code: Arc<str>,
    /// Byte range consumed in the raw input. For a completion it covers the typed prefix.
    pub input_range: Range<usize>,
    pub match_kind: MatchKind,
}
