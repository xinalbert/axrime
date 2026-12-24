use std::fmt;
use std::sync::Arc;

use crate::{
    AuxiliaryCodes, BigramModel, EmojiDictionary, EnglishDictionary, GermanDictionary,
    JapaneseDictionary, PersonalDictionary, PersonalDictionaryError, PinyinDictionary,
    PinyinLayout, Session, TableDictionary, ZhuyinTones,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPageSize(usize);

impl fmt::Display for InvalidPageSize {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "page size must be between 1 and 9, got {}",
            self.0
        )
    }
}

impl std::error::Error for InvalidPageSize {}

pub struct Engine {
    pub(crate) dictionary: Arc<EngineDictionary>,
    pub(crate) personal: Option<Arc<PinyinDictionary>>,
    pub(crate) mixed_input: bool,
    pub(crate) english: Option<Arc<EnglishDictionary>>,
    pub(crate) emoji: Option<Arc<EmojiDictionary>>,
    pub(crate) wubi: Option<Arc<TableDictionary>>,
    pub(crate) pinyin_layout: PinyinLayout,
    pub(crate) page_size: usize,
    pub(crate) zhuyin_tones: Option<Arc<ZhuyinTones>>,
    pub(crate) direct_auxiliary: bool,
    pub(crate) auxiliary: Option<Arc<AuxiliaryCodes>>,
}

pub(crate) enum EngineDictionary {
    Table(TableDictionary),
    German(GermanDictionary),
    Korean,
    Japanese(Option<JapaneseDictionary>),
    Pinyin {
        dictionary: Box<PinyinDictionary>,
        bigram: Option<Box<BigramModel>>,
    },
}

impl Engine {
    /// Use a page size of 1 through 9 so each candidate has a number key.
    pub fn new(dictionary: TableDictionary, page_size: usize) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(EngineDictionary::Table(dictionary), page_size)
    }

    /// Type Latin text directly, with optional German word completions.
    pub fn new_german(
        dictionary: GermanDictionary,
        page_size: usize,
    ) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(EngineDictionary::German(dictionary), page_size)
    }

    /// Compose modern Hangul with the standard two-set keyboard.
    pub fn new_korean(page_size: usize) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(EngineDictionary::Korean, page_size)
    }

    /// Compose kana with romaji, optionally offering word-level kanji conversion.
    pub fn new_japanese(
        dictionary: Option<JapaneseDictionary>,
        page_size: usize,
    ) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(EngineDictionary::Japanese(dictionary), page_size)
    }

    /// Create a full-pinyin engine with the same candidate paging as a table engine.
    pub fn new_pinyin(
        dictionary: PinyinDictionary,
        page_size: usize,
    ) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(
            EngineDictionary::Pinyin {
                dictionary: Box::new(dictionary),
                bigram: None,
            },
            page_size,
        )
    }

    /// Share a read-only bigram model across full-pinyin sessions.
    pub fn new_pinyin_with_bigram(
        dictionary: PinyinDictionary,
        page_size: usize,
        bigram: BigramModel,
    ) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(
            EngineDictionary::Pinyin {
                dictionary: Box::new(dictionary),
                bigram: Some(Box::new(bigram)),
            },
            page_size,
        )
    }

    fn from_dictionary(
        dictionary: EngineDictionary,
        page_size: usize,
    ) -> Result<Self, InvalidPageSize> {
        validate_page_size(page_size)?;
        Ok(Self {
            dictionary: Arc::new(dictionary),
            personal: None,
            mixed_input: false,
            english: None,
            emoji: None,
            wubi: None,
            auxiliary: None,
            direct_auxiliary: false,
            zhuyin_tones: None,
            pinyin_layout: PinyinLayout::Full,
            page_size,
        })
    }

    /// Add personal words to the phonetic dictionary lookup.
    pub fn with_personal_dictionary(
        mut self,
        dictionary: PersonalDictionary,
    ) -> Result<Self, PersonalDictionaryError> {
        if matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. }) {
            self.personal = PinyinDictionary::from_personal(&dictionary.validate()?).map(Arc::new);
        }
        Ok(self)
    }

    /// Offer a mixed candidate when full-pinyin input includes a known English term.
    pub fn with_mixed_input(mut self) -> Self {
        self.mixed_input = true;
        self
    }

    /// Offer English candidates from a separate table alongside full pinyin.
    pub fn with_english_dictionary(mut self, dictionary: EnglishDictionary) -> Self {
        self.english = Some(Arc::new(dictionary));
        self.with_mixed_input()
    }

    /// Add keyword suggestions to phonetic candidate menus.
    pub fn with_emoji_dictionary(mut self, dictionary: EmojiDictionary) -> Self {
        self.emoji = Some(Arc::new(dictionary));
        self
    }

    /// Look up up to four-letter Wubi codes alongside phonetic candidates.
    pub fn with_wubi(mut self, dictionary: TableDictionary) -> Self {
        self.wubi = Some(Arc::new(dictionary));
        self
    }

    /// Filter phonetic candidates by code after the semicolon trigger.
    pub fn with_auxiliary_codes(mut self, codes: AuxiliaryCodes) -> Self {
        self.auxiliary = (!codes.is_empty()).then(|| Arc::new(codes));
        self
    }

    /// Enable direct auxiliary spelling in double pinyin. Full pinyin uses the semicolon trigger.
    pub fn with_direct_auxiliary_codes(self, codes: AuxiliaryCodes) -> Self {
        let mut engine = self.with_auxiliary_codes(codes);
        engine.direct_auxiliary = true;
        engine
    }

    /// Use tone readings to rank candidates when a Zhuyin tone is supplied.
    pub fn with_zhuyin_tones(mut self, tones: ZhuyinTones) -> Self {
        self.zhuyin_tones = Some(Arc::new(tones));
        self
    }

    /// Choose a spelling layout for new pinyin sessions using this engine.
    pub fn with_pinyin_layout(mut self, layout: PinyinLayout) -> Self {
        self.pinyin_layout = layout;
        self
    }

    pub fn new_session(&self) -> Session {
        Session::new(self)
    }
}

pub(crate) fn validate_page_size(page_size: usize) -> Result<(), InvalidPageSize> {
    if (1..=9).contains(&page_size) {
        Ok(())
    } else {
        Err(InvalidPageSize(page_size))
    }
}
