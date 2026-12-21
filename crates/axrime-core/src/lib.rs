//! Rust input method engine with independent sessions over a shared dictionary.

#![forbid(unsafe_code)]

mod bigram;
mod candidate;
mod dict;
mod engine;
mod key_event;
mod menu;
mod session;
mod spelling;
mod translator;

pub use bigram::{BigramFormatError, BigramModel};
pub use candidate::{Candidate, MatchKind};
pub use dict::{DictionaryError, PinyinDictionary, TableDictionary};
pub use engine::{Engine, InvalidPageSize};
pub use key_event::{KeyEvent, KeyOutcome};
pub use menu::CandidatePage;
pub use session::{Session, SessionView};
