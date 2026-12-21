use std::fmt;
use std::sync::Arc;

use crate::{Session, TableDictionary};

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
    dictionary: Arc<TableDictionary>,
    page_size: usize,
}

impl Engine {
    /// Use a page size of 1 through 9 so each candidate has a number key.
    pub fn new(dictionary: TableDictionary, page_size: usize) -> Result<Self, InvalidPageSize> {
        if !(1..=9).contains(&page_size) {
            return Err(InvalidPageSize(page_size));
        }
        Ok(Self {
            dictionary: Arc::new(dictionary),
            page_size,
        })
    }

    pub fn new_session(&self) -> Session {
        Session::new(Arc::clone(&self.dictionary), self.page_size)
    }
}
