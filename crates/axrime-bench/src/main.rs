use std::collections::{BTreeMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use axrime_core::{
    BigramModel, Candidate, EmojiDictionary, Engine, EnglishDictionary, KeyEvent,
    PersonalDictionary, PinyinDictionary, PinyinLayout, Session, SpellingAlgebra,
};

const PAGE_SIZE: usize = 5;
const DEFAULT_REPEATS: usize = 1_000;
const USAGE: &str = "Usage: axrime-bench [--bigram MODEL.tsv] [--personal FILE.yaml] [--emoji EMOJI.tsv] [--pages N] [--mixed | --english DICT | --flypy | --layout LAYOUT | --speller-algebra SCHEMA.yaml] DICTIONARY CASES.tsv [REPEATS]";

struct Case<'a> {
    id: &'a str,
    group: &'a str,
    keys: &'a str,
    expected: &'a str,
    expected_end: usize,
    previous_word: Option<&'a str>,
}

impl Case<'_> {
    fn new_session(&self, engine: &Engine) -> Session {
        let mut session = engine.new_session();
        session.set_previous_word(self.previous_word);
        session
    }
}

fn parse_cases(source: &str) -> Result<Vec<Case<'_>>, String> {
    let mut lines = source.lines();
    let (has_previous_word, has_expected_end) = match lines.next() {
        Some("id\tgroup\tkeys\texpected") => (false, false),
        Some("id\tgroup\tkeys\tprevious_word\texpected") => (true, false),
        Some("id\tgroup\tkeys\texpected\texpected_end") => (false, true),
        Some("id\tgroup\tkeys\tprevious_word\texpected\texpected_end") => (true, true),
        _ => {
            return Err(
                "expected TSV header id, group, keys, optional previous_word, expected, optional expected_end".into(),
            );
        }
    };
    let mut cases = Vec::new();
    let mut ids = HashSet::new();
    for (index, line) in lines.enumerate() {
        let line_number = index + 2;
        let columns: Vec<_> = line.split('\t').collect();
        let expected_column = 3 + usize::from(has_previous_word);
        if columns.len() != expected_column + 1 + usize::from(has_expected_end) {
            return Err(format!(
                "line {line_number}: TSV fields do not match the header"
            ));
        }
        let (id, group, keys) = (columns[0], columns[1], columns[2]);
        let expected = columns[expected_column];
        let previous_word = if has_previous_word { columns[3] } else { "" };
        if [id, group, keys, expected]
            .iter()
            .any(|field| field.trim().is_empty())
        {
            return Err(format!("line {line_number}: empty field"));
        }
        if previous_word != previous_word.trim() {
            return Err(format!(
                "line {line_number}: previous_word has surrounding whitespace"
            ));
        }
        if !ids.insert(id) {
            return Err(format!("line {line_number}: duplicate case ID {id:?}"));
        }
        if keys.starts_with('\'')
            || keys.contains("''")
            || !keys
                .bytes()
                .all(|key| key.is_ascii_lowercase() || key == b'\'')
        {
            return Err(format!("line {line_number}: invalid pinyin keystrokes"));
        }
        let expected_end = if has_expected_end {
            columns[expected_column + 1]
                .parse::<usize>()
                .ok()
                .filter(|end| (1..=keys.len()).contains(end))
                .ok_or_else(|| {
                    format!(
                        "line {line_number}: expected_end must be in 1..={}",
                        keys.len()
                    )
                })?
        } else {
            keys.len()
        };
        cases.push(Case {
            id,
            group,
            keys,
            expected,
            expected_end,
            previous_word: (!previous_word.is_empty()).then_some(previous_word),
        });
    }
    if cases.is_empty() {
        return Err("expected at least one evaluation case".into());
    }
    Ok(cases)
}

fn candidate_rank(candidates: &[Candidate], case: &Case<'_>) -> Option<usize> {
    candidates
        .iter()
        .position(|candidate| {
            candidate.text.as_ref() == case.expected
                && candidate.input_range == (0..case.expected_end)
        })
        .map(|index| index + 1)
}

#[derive(Default)]
struct Accuracy {
    cases: usize,
    hits: usize,
    top1: usize,
    top5: usize,
    reciprocal_rank: f64,
}

impl Accuracy {
    fn record(&mut self, rank: Option<usize>) {
        self.cases += 1;
        self.hits += usize::from(rank.is_some());
        if let Some(rank) = rank.filter(|&rank| rank <= PAGE_SIZE) {
            self.top1 += usize::from(rank == 1);
            self.top5 += 1;
            self.reciprocal_rank += 1.0 / rank as f64;
        }
    }

    fn print(&self, group: &str, pages: usize) {
        println!(
            "quality\t{group}\tcases={}\ttop1={}\ttop5={}\tmrr_at_5={:.4}",
            self.cases,
            self.top1,
            self.top5,
            self.reciprocal_rank / self.cases as f64,
        );
        if pages > 1 {
            println!(
                "coverage\t{group}\tcases={}\thits={}\tpages={pages}",
                self.cases, self.hits
            );
        }
    }
}

fn rank_across_pages(session: &mut Session, case: &Case<'_>, pages: usize) -> Option<usize> {
    for page_index in 0..pages {
        let page = session.view().page?;
        if let Some(rank) = candidate_rank(page.candidates, case) {
            return Some(page_index * PAGE_SIZE + rank);
        }
        if page.is_last || page_index + 1 == pages {
            break;
        }
        session.process_key(KeyEvent::PageDown);
    }
    None
}

fn report_accuracy(engine: &Engine, cases: &[Case<'_>], pages: usize) {
    let mut overall = Accuracy::default();
    let mut groups = BTreeMap::<&str, Accuracy>::new();
    for case in cases {
        let mut session = case.new_session(engine);
        for key in case.keys.chars() {
            session.process_key(KeyEvent::Char(key));
        }
        let rank = rank_across_pages(&mut session, case, pages);
        overall.record(rank);
        groups.entry(case.group).or_default().record(rank);
        let rank = rank.map_or_else(|| "miss".into(), |rank| rank.to_string());
        println!("case\t{}\t{}\t{rank}", case.id, case.group);
    }
    overall.print("overall", pages);
    for (group, accuracy) in groups {
        accuracy.print(&format!("group:{group}"), pages);
    }
}

fn percentile(sorted: &[Duration], percent: f64) -> f64 {
    let index = (sorted.len() as f64 * percent / 100.0).ceil() as usize - 1;
    sorted[index].as_secs_f64() * 1_000_000.0
}

fn report_latency(
    engine: &Engine,
    cases: &[Case<'_>],
    repeats: usize,
) -> Result<(), Box<dyn Error>> {
    let keys: usize = cases.iter().map(|case| case.keys.len()).sum();
    let sample_count = keys.checked_mul(repeats).ok_or("sample count overflow")?;
    let mut samples = Vec::new();
    samples.try_reserve_exact(sample_count)?;
    for _ in 0..repeats {
        for case in cases {
            let mut session = case.new_session(engine);
            for key in case.keys.chars() {
                let start = Instant::now();
                black_box(session.process_key(KeyEvent::Char(key)));
                black_box(session.view());
                samples.push(start.elapsed());
            }
        }
    }
    samples.sort_unstable();
    println!(
        "key_latency_us\tsamples={}\tp50={:.3}\tp95={:.3}\tp99={:.3}",
        samples.len(),
        percentile(&samples, 50.0),
        percentile(&samples, 95.0),
        percentile(&samples, 99.0),
    );
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let mut bigram_path = None;
    let mut mixed = false;
    let mut english = None;
    let mut emoji = None;
    let mut layout = None;
    let mut algebra_path = None;
    let mut personal_path = None;
    let mut pages = None;
    let dictionary_path = loop {
        let arg = args.next().ok_or(USAGE)?;
        if arg == "--bigram" && bigram_path.is_none() {
            bigram_path = Some(args.next().ok_or(USAGE)?);
        } else if arg == "--mixed" && !mixed {
            mixed = true;
        } else if arg == "--english" && english.is_none() {
            english = Some(args.next().ok_or(USAGE)?);
        } else if arg == "--emoji" && emoji.is_none() {
            emoji = Some(args.next().ok_or(USAGE)?);
        } else if arg == "--flypy" && layout.is_none() {
            layout = Some(PinyinLayout::Flypy);
        } else if arg == "--layout" && layout.is_none() {
            let value = args.next().ok_or(USAGE)?;
            layout = Some(value.to_str().ok_or(USAGE)?.parse()?);
        } else if arg == "--speller-algebra" && algebra_path.is_none() {
            algebra_path = Some(args.next().ok_or(USAGE)?);
        } else if arg == "--personal" && personal_path.is_none() {
            personal_path = Some(args.next().ok_or(USAGE)?);
        } else if arg == "--pages" && pages.is_none() {
            let value = args.next().ok_or(USAGE)?;
            pages = Some(
                value
                    .to_str()
                    .and_then(|value| value.parse::<usize>().ok())
                    .filter(|&value| value > 0)
                    .ok_or("PAGES must be a positive integer")?,
            );
        } else {
            break arg;
        }
    };
    if [
        layout.is_some(),
        mixed,
        algebra_path.is_some(),
        english.is_some(),
    ]
    .into_iter()
    .filter(|&enabled| enabled)
    .count()
        > 1
    {
        return Err(USAGE.into());
    }
    let cases_path = args.next().ok_or(USAGE)?;
    let repeats = match args.next() {
        Some(arg) => arg
            .to_str()
            .and_then(|arg| arg.parse().ok())
            .filter(|&n| n > 0)
            .ok_or("REPEATS must be a positive integer")?,
        None => DEFAULT_REPEATS,
    };
    if args.next().is_some() {
        return Err(USAGE.into());
    }

    let cases_path = Path::new(&cases_path);
    let dictionary_path = Path::new(&dictionary_path);
    let read_source = |path: &Path| {
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let cases_source = read_source(cases_path)?;
    let cases =
        parse_cases(&cases_source).map_err(|error| format!("{}: {error}", cases_path.display()))?;
    let bigram_path = bigram_path.as_deref().map(Path::new);
    let bigram = if let Some(path) = bigram_path {
        let source = read_source(path)?;
        Some(BigramModel::parse(&source).map_err(|error| format!("{}: {error}", path.display()))?)
    } else {
        None
    };
    let start = Instant::now();
    let dictionary = PinyinDictionary::load(dictionary_path)
        .map_err(|error| format!("{}: {error}", dictionary_path.display()))?;
    let (dictionary, mode) = if let Some(path) = algebra_path.as_deref().map(Path::new) {
        let algebra = SpellingAlgebra::from_schema_yaml(&read_source(path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        (dictionary.with_spelling_algebra(algebra), "algebra")
    } else if let Some(layout) = layout {
        (dictionary, layout.as_str())
    } else {
        (dictionary, "pinyin")
    };
    let engine = match bigram {
        Some(model) => Engine::new_pinyin_with_bigram(dictionary, PAGE_SIZE, model)?,
        None => Engine::new_pinyin(dictionary, PAGE_SIZE)?,
    };
    let engine = if let Some(layout) = layout {
        engine.with_pinyin_layout(layout)
    } else if let Some(english) = english {
        mixed = true;
        engine.with_english_dictionary(EnglishDictionary::load(Path::new(&english))?)
    } else if mixed {
        engine.with_mixed_input()
    } else {
        engine
    };
    let personal_path = personal_path.as_deref().map(Path::new);
    let engine = if let Some(path) = emoji.as_deref().map(Path::new) {
        let dictionary =
            EmojiDictionary::load(path).map_err(|error| format!("{}: {error}", path.display()))?;
        engine.with_emoji_dictionary(dictionary)
    } else {
        engine
    };
    let engine = if let Some(path) = personal_path {
        let personal = PersonalDictionary::parse(&read_source(path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        engine.with_personal_dictionary(personal)?
    } else {
        engine
    };
    let dictionary_load_ms = start.elapsed().as_secs_f64() * 1_000.0;
    let dictionary_bytes = fs::metadata(dictionary_path)?.len();
    let pages = pages.unwrap_or(1);
    println!(
        "engine=axrime\tversion={}\tmode={mode}\tpage_size={PAGE_SIZE}\trepeats={repeats}\tbigram={bigram_path:?}\tmixed={mixed}",
        env!("CARGO_PKG_VERSION"),
    );
    println!(
        "dictionary={dictionary_path:?}\tcases={cases_path:?}\tdictionary_bytes={dictionary_bytes}\tdictionary_load_ms={dictionary_load_ms:.3}\tpersonal={personal_path:?}",
    );
    report_accuracy(&engine, &cases, pages);
    report_latency(&engine, &cases, repeats)?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("axrime-bench: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use axrime_core::MatchKind;

    use super::*;

    #[test]
    fn a_partial_match_does_not_get_credit_or_free_up_a_rank() {
        let case = Case {
            id: "coverage",
            group: "test",
            keys: "abc",
            expected: "甲",
            expected_end: 3,
            previous_word: None,
        };
        let partial = Candidate {
            text: "甲".into(),
            code: "a".into(),
            input_range: 0..1,
            match_kind: MatchKind::Partial,
        };
        let full = Candidate {
            text: "甲".into(),
            code: "abc".into(),
            input_range: 0..3,
            match_kind: MatchKind::Exact,
        };
        assert_eq!(candidate_rank(std::slice::from_ref(&partial), &case), None);
        assert_eq!(candidate_rank(&[partial, full], &case), Some(2));
    }
}
