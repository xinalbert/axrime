pub(crate) struct ExportEntry<'a> {
    pub(crate) line: usize,
    pub(crate) text: &'a str,
    pub(crate) code: String,
    pub(crate) count: u32,
}

pub(crate) fn export_rows(
    source: &str,
) -> Option<impl Iterator<Item = Result<ExportEntry<'_>, usize>>> {
    let mut lines = source.trim_start_matches('\u{feff}').lines().enumerate();
    let (_, header) = lines.find(|(_, line)| !line.trim().is_empty())?;
    if header.trim() != "# Rime user dictionary export" {
        return None;
    }
    Some(
        lines
            .filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'))
            .map(|(index, line)| parse_entry(line, index + 1).ok_or(index + 1)),
    )
}

fn parse_entry(source: &str, line: usize) -> Option<ExportEntry<'_>> {
    let mut columns = source.split('\t');
    let text = columns.next()?;
    let code = columns.next()?;
    let count = columns.next()?.parse().ok()?;
    if columns.next().is_some() {
        return None;
    }
    Some(ExportEntry {
        line,
        text,
        code: code.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
        count,
    })
}
