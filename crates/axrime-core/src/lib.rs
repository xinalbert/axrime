//! Rust input method engine with independent sessions over a shared dictionary.

#![deny(unsafe_code)]

mod auxiliary;
mod bigram;
mod candidate;
mod dict;
mod engine;
mod hangul;
mod japanese;
mod key_event;
mod learning;
mod menu;
mod personal_dictionary;
mod punctuation;
mod rime_user_dictionary;
mod session;
mod spelling;
mod translator;
mod zhuyin_tones;

pub use auxiliary::AuxiliaryCodes;
pub use bigram::{BigramFormatError, BigramModel};
pub use candidate::{Candidate, MatchKind};
pub use dict::{
    DictionaryError, EnglishDictionary, GermanDictionary, JapaneseDictionary, PinyinDictionary,
    PinyinImportReport, TableDictionary,
};
pub use engine::{Engine, InvalidPageSize};
pub use key_event::{KeyEvent, KeyOutcome};
pub use learning::{LearnedEntry, LearnedFrequencies, LearningError, RimeLearningImport};
pub use menu::CandidatePage;
pub use personal_dictionary::{PersonalDictionary, PersonalDictionaryError, RimePersonalImport};
pub use session::{Session, SessionView};
pub use spelling::{PinyinLayout, SpellingAlgebra, SpellingAlgebraError};
pub use translator::emoji::EmojiDictionary;
pub use zhuyin_tones::ZhuyinTones;
