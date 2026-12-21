use std::fmt;

use serde::Deserialize;

use super::{Entry, SortOrder};

#[derive(Debug)]
pub struct DictionaryError {
    pub line: Option<usize>,
    message: String,
}

impl DictionaryError {
    fn header(message: impl Into<String>) -> Self {
        Self {
            line: None,
            message: message.into(),
        }
    }

    fn row(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            message: message.into(),
        }
    }
}

impl fmt::Display for DictionaryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            return write!(formatter, "line {line}: {}", self.message);
        }
        write!(formatter, "dictionary header: {}", self.message)
    }
}

impl std::error::Error for DictionaryError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    name: String,
    version: String,
    #[serde(default)]
    sort: SortOrder,
    columns: Option<Vec<Column>>,
    #[serde(default)]
    use_preset_vocabulary: bool,
    #[serde(default)]
    import_tables: Vec<String>,
    vocabulary: Option<String>,
    encoder: Option<serde_yaml_ng::Value>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Column {
    Text,
    Code,
    Weight,
}

struct Columns {
    text: usize,
    code: usize,
    weight: Option<usize>,
}

impl Columns {
    fn parse(columns: &[Column]) -> Result<Self, DictionaryError> {
        for (index, column) in columns.iter().enumerate() {
            if columns[..index].contains(column) {
                return Err(DictionaryError::header("duplicate field in columns"));
            }
        }
        let position = |column| columns.iter().position(|item| *item == column);
        Ok(Self {
            text: position(Column::Text)
                .ok_or_else(|| DictionaryError::header("columns must include text"))?,
            code: position(Column::Code)
                .ok_or_else(|| DictionaryError::header("columns must include code"))?,
            weight: position(Column::Weight),
        })
    }
}

#[derive(Debug)]
pub(super) struct DictionarySource {
    pub name: String,
    pub version: String,
    pub sort_order: SortOrder,
    pub entries: Vec<Entry>,
}

pub(super) fn parse(
    source: &str,
    validate_code: fn(&str) -> Result<(), &'static str>,
) -> Result<DictionarySource, DictionaryError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (header_end, header_lines) = header_end(source)?;
    let header: Header = serde_yaml_ng::from_str(&source[..header_end]).map_err(|error| {
        DictionaryError::header(format!("invalid or unsupported YAML: {error}"))
    })?;
    if header.name.trim().is_empty() || header.version.trim().is_empty() {
        return Err(DictionaryError::header("name and version must be nonempty"));
    }
    if header.use_preset_vocabulary || header.vocabulary.is_some() {
        return Err(DictionaryError::header("preset vocabulary is unsupported"));
    }
    if !header.import_tables.is_empty() {
        return Err(DictionaryError::header("import_tables is unsupported"));
    }
    if header.encoder.is_some() {
        return Err(DictionaryError::header("encoder rules are unsupported"));
    }

    let default_columns = &[Column::Text, Column::Code, Column::Weight];
    let columns = Columns::parse(header.columns.as_deref().unwrap_or(default_columns))?;
    let mut entries = Vec::new();
    let mut comments_enabled = true;
    for (row, line) in source[header_end..].lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if comments_enabled && line.starts_with('#') {
            comments_enabled = line.trim_end() != "# no comment";
            continue;
        }
        entries.push(parse_entry(
            line,
            header_lines + row + 1,
            &columns,
            validate_code,
        )?);
    }
    Ok(DictionarySource {
        name: header.name,
        version: header.version,
        sort_order: header.sort,
        entries,
    })
}

fn header_end(source: &str) -> Result<(usize, usize), DictionaryError> {
    let mut offset = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        offset += line.len();
        if line.trim_end() == "..." {
            return Ok((offset, index + 1));
        }
    }
    Err(DictionaryError::header("expected a line containing '...'"))
}

fn parse_entry(
    line: &str,
    line_number: usize,
    columns: &Columns,
    validate_code: fn(&str) -> Result<(), &'static str>,
) -> Result<Entry, DictionaryError> {
    let mut text = "";
    let mut code = "";
    let mut weight = "";
    for (index, field) in line.split('\t').enumerate() {
        if index == columns.text {
            text = field;
        } else if index == columns.code {
            code = field;
        } else if Some(index) == columns.weight {
            weight = field.trim();
        }
    }
    if text.trim().is_empty() {
        return Err(DictionaryError::row(line_number, "missing entry text"));
    }
    if code.is_empty() {
        return Err(DictionaryError::row(line_number, "missing explicit code"));
    }
    validate_code(code).map_err(|message| DictionaryError::row(line_number, message))?;
    let weight = if weight.is_empty() {
        0.0
    } else {
        weight
            .parse::<f64>()
            .ok()
            .filter(|weight| weight.is_finite())
            .ok_or_else(|| DictionaryError::row(line_number, "weight must be a finite number"))?
    };
    Ok(Entry {
        text: text.into(),
        code: code.into(),
        // Normalize signed zero so both spellings of zero use the source order.
        weight: if weight == 0.0 { 0.0 } else { weight },
        source_index: line_number,
    })
}
