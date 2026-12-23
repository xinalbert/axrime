use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Exact,
    Completion,
    EnglishExact,
    EnglishCompletion,
    /// Exact shape code in a session that also offers phonetic candidates.
    ShapeExact,
    /// Shape-code completion in a session that also offers phonetic candidates.
    ShapeCompletion,
    /// A dictionary word covering the beginning of the unconfirmed input.
    Partial,
    /// A candidate composed from multiple dictionary entries.
    Sentence,
    /// A full match after correcting one spelling error in a pinyin syllable.
    Correction,
    /// A full or partial reading from abbreviated or unfinished pinyin syllables.
    Fuzzy,
    /// A dictionary match using a schema's fuzzy spelling rule.
    FuzzySpelling,
    /// A dictionary match using a schema's abbreviation rule.
    Abbreviation,
    /// Raw input offered as a candidate when the dictionary has no reading.
    Literal,
    /// A date, time or symbol produced by a full shortcut code.
    Shortcut,
    /// A shortcut menu entry that opens a symbol group.
    ShortcutCategory,
    /// A conversion result whose composition uses the digit keys.
    Utility,
    /// An emoji suggested after a matching keyword.
    Emoji,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: Arc<str>,
    pub code: Arc<str>,
    /// Byte range in the session's raw input. A completion consumes only the typed prefix.
    pub input_range: Range<usize>,
    pub match_kind: MatchKind,
}
