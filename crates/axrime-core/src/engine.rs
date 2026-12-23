use std::fmt;
use std::sync::Arc;

use crate::{
    BigramModel, PersonalDictionary, PersonalDictionaryError, PinyinDictionary, PinyinLayout,
    Session, TableDictionary,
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
    personal: Option<Arc<PinyinDictionary>>,
    mixed_input: bool,
    pinyin_layout: PinyinLayout,
    page_size: usize,
}

pub(crate) enum EngineDictionary {
    Table(TableDictionary),
    Pinyin {
        dictionary: PinyinDictionary,
        bigram: Option<Box<BigramModel>>,
    },
}

impl Engine {
    /// Use a page size of 1 through 9 so each candidate has a number key.
    pub fn new(dictionary: TableDictionary, page_size: usize) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(EngineDictionary::Table(dictionary), page_size)
    }

    /// Create a full-pinyin engine with the same candidate paging as a table engine.
    pub fn new_pinyin(
        dictionary: PinyinDictionary,
        page_size: usize,
    ) -> Result<Self, InvalidPageSize> {
        Self::from_dictionary(
            EngineDictionary::Pinyin {
                dictionary,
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
                dictionary,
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
            pinyin_layout: PinyinLayout::Full,
            page_size,
        })
    }

    /// Add personal exact pinyin matches ahead of the system candidates.
    pub fn with_personal_dictionary(
        mut self,
        dictionary: PersonalDictionary,
    ) -> Result<Self, PersonalDictionaryError> {
        if let EngineDictionary::Pinyin {
            dictionary: system, ..
        } = self.dictionary.as_ref()
        {
            self.personal = PinyinDictionary::from_personal(&dictionary.validate()?)
                .map(|personal| Arc::new(system.project_personal(personal)));
        }
        Ok(self)
    }

    /// Offer a mixed candidate when full-pinyin input includes a known English term.
    pub fn with_mixed_input(mut self) -> Self {
        self.mixed_input = true;
        self
    }

    /// Choose a spelling layout for new pinyin sessions using this engine.
    pub fn with_pinyin_layout(mut self, layout: PinyinLayout) -> Self {
        self.pinyin_layout = layout;
        self
    }

    pub fn new_session(&self) -> Session {
        Session::new(
            Arc::clone(&self.dictionary),
            self.personal.clone(),
            self.mixed_input,
            self.pinyin_layout,
            self.page_size,
        )
    }
}

pub(crate) fn validate_page_size(page_size: usize) -> Result<(), InvalidPageSize> {
    if (1..=9).contains(&page_size) {
        Ok(())
    } else {
        Err(InvalidPageSize(page_size))
    }
}
