use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::Hash;
use std::io;
use std::path::Path;

use super::{DictionaryError, PinyinDictionary, SortOrder, source, validate_pinyin_code};
use source::{DictionarySource, SourceMode};

/// Details of a batch import that may affect the resulting vocabulary.
#[derive(Debug, Default)]
pub struct PinyinImportReport {
    pub skipped_rows: usize,
    pub generation_tables: usize,
}

struct Table<'a, S> {
    file: &'a str,
    source: DictionarySource<S>,
    imports: Vec<String>,
}

impl PinyinDictionary {
    /// Compile selected Rime tables into one self-contained dictionary.
    /// References resolve only against selected files. A bare filename can match
    /// a subdirectory reference if it is unique among the selected files.
    pub fn compile_tables(path: &Path, files: &[(&str, &str)]) -> io::Result<PinyinImportReport> {
        let invalid = |error| io::Error::new(io::ErrorKind::InvalidData, error);
        let (mut source, report) = merge_tables(files, validate_pinyin_code).map_err(invalid)?;
        let yaml = if files.len() == 1 && report.skipped_rows == 0 && report.generation_tables == 0
        {
            Cow::Borrowed(files[0].1)
        } else {
            Cow::Owned(standalone_yaml(&mut source).map_err(io::Error::other)?)
        };
        Self::publish_source(path, source, &yaml)?;
        Ok(report)
    }
}

pub(in crate::dict) fn merge_tables<'a, S: From<&'a str> + Clone + Eq + Hash>(
    files: &[(&str, &'a str)],
    validate_code: fn(&str) -> Result<(), &'static str>,
) -> Result<(DictionarySource<S>, PinyinImportReport), DictionaryError> {
    if files.len() > 256 {
        return Err(DictionaryError::header(
            "select at most 256 dictionary files",
        ));
    }
    let mut report = PinyinImportReport::default();
    let mut tables: Vec<Table<'_, S>> = Vec::with_capacity(files.len());
    let mut by_path = HashMap::new();
    for &(file, yaml) in files {
        let id = file
            .strip_suffix(".dict.yaml")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                DictionaryError::header(format!("{file}: expected a .dict.yaml file"))
            })?;
        if by_path.insert(id, tables.len()).is_some() {
            return Err(DictionaryError::header(format!(
                "duplicate dictionary file {file}"
            )));
        }
        let (source, imports) = source::parse_source(yaml, validate_code, SourceMode::Batch)
            .map_err(|error| error.in_file(file))?;
        report.skipped_rows += imports.skipped;
        report.generation_tables += usize::from(imports.has_generation_rules);
        tables.push(Table {
            file,
            source,
            imports: imports.tables,
        });
    }

    let mut referenced = vec![false; tables.len()];
    let mut dependencies = Vec::with_capacity(tables.len());
    for table in &tables {
        let mut imports = Vec::new();
        for reference in &table.imports {
            let index =
                resolve_table(&by_path, reference).map_err(|error| error.in_file(table.file))?;
            referenced[index] = true;
            imports.push(index);
        }
        dependencies.push(imports);
    }
    let mut order = Vec::with_capacity(tables.len());
    let mut visited = vec![Visit::New; tables.len()];
    // Walk primary dictionaries before independent tables, even when users pick
    // the files in several rounds. Preserve each primary's import_tables order.
    for index in (0..tables.len())
        .filter(|&index| !referenced[index] && !dependencies[index].is_empty())
        .chain(
            (0..tables.len()).filter(|&index| !referenced[index] && dependencies[index].is_empty()),
        )
        .chain(0..tables.len())
    {
        visit(index, &dependencies, &tables, &mut visited, &mut order)?;
    }

    let Some((&first, rest)) = order.split_first() else {
        return Err(DictionaryError::header(
            "select at least one dictionary file",
        ));
    };
    let mut merged = std::mem::take(&mut tables[first].source.entries);
    if !rest.is_empty() {
        for &index in rest {
            merged.append(&mut tables[index].source.entries);
        }
        let mut seen = HashSet::with_capacity(merged.len());
        merged.retain(|entry| seen.insert((entry.text.clone(), entry.code.clone())));
    }
    let primary = tables.swap_remove(first).source;
    Ok((
        DictionarySource {
            entries: merged,
            ..primary
        },
        report,
    ))
}

fn resolve_table(
    by_path: &HashMap<&str, usize>,
    reference: &str,
) -> Result<usize, DictionaryError> {
    if let Some(&index) = by_path.get(reference) {
        return Ok(index);
    }
    let basename = reference.rsplit('/').next().unwrap_or(reference);
    let mut matches = by_path
        .iter()
        .filter(|(path, _)| path.rsplit('/').next() == Some(basename))
        .map(|(_, &index)| index);
    if let Some(index) = matches.next() {
        if matches.next().is_none() {
            return Ok(index);
        }
        return Err(DictionaryError::header(format!(
            "ambiguous import_tables reference {reference}"
        )));
    }
    Err(DictionaryError::header(format!(
        "missing import_tables file {reference}.dict.yaml"
    )))
}

#[derive(Clone, Copy)]
enum Visit {
    New,
    Active,
    Done,
}

fn visit<S>(
    index: usize,
    dependencies: &[Vec<usize>],
    tables: &[Table<'_, S>],
    visited: &mut [Visit],
    order: &mut Vec<usize>,
) -> Result<(), DictionaryError> {
    match visited[index] {
        Visit::Done => return Ok(()),
        Visit::Active => {
            return Err(DictionaryError::header("circular import_tables reference")
                .in_file(tables[index].file));
        }
        Visit::New => {}
    }
    visited[index] = Visit::Active;
    order.push(index);
    for &import in &dependencies[index] {
        visit(import, dependencies, tables, visited, order)?;
    }
    visited[index] = Visit::Done;
    Ok(())
}

fn standalone_yaml(source: &mut DictionarySource<&str>) -> Result<String, serde_yaml_ng::Error> {
    #[derive(serde::Serialize)]
    struct Header<'a> {
        name: &'a str,
        version: &'a str,
        sort: &'static str,
    }
    let mut yaml = serde_yaml_ng::to_string(&Header {
        name: &source.name,
        version: &source.version,
        sort: match source.sort_order {
            SortOrder::Original => "original",
            SortOrder::ByWeight => "by_weight",
        },
    })?;
    yaml.push_str("...\n# no comment\n");
    let header_lines = yaml.lines().count();
    for (index, entry) in source.entries.iter_mut().enumerate() {
        entry.source_index = header_lines + index + 1;
        writeln!(yaml, "{}\t{}\t{:e}", entry.text, entry.code, entry.weight)
            .expect("writing into a String cannot fail");
    }
    Ok(yaml)
}
