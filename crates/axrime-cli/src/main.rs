use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use axrime_core::{Engine, KeyEvent, KeyOutcome, Session, TableDictionary};

const USAGE: &str = "Usage: axrime [--page-size 1-9] DICTIONARY

Enter lowercase codes or digits, and use <Space>, <Backspace>, <Esc>,
<Up>, <Down>, <PageUp> and <PageDown> for special keys. Separate tokens
with whitespace. End input to exit.";

fn arguments(args: impl IntoIterator<Item = OsString>) -> Result<Option<(PathBuf, usize)>, String> {
    let mut args = args.into_iter();
    let mut page_size = 5;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some("--page-size") => {
                page_size = args
                    .next()
                    .and_then(|arg| arg.to_str()?.parse().ok())
                    .ok_or("--page-size requires a number between 1 and 9")?;
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err("expected a single dictionary path".into()),
        }
    }
    let path = path.ok_or("expected a .dict.yaml path")?;
    Ok(Some((path, page_size)))
}

fn render_key(session: &mut Session, key: KeyEvent, output: &mut impl Write) -> io::Result<()> {
    match session.process_key(key) {
        KeyOutcome::Commit(text) => writeln!(output, "commit={text}")?,
        KeyOutcome::Unhandled => writeln!(output, "unhandled={key:?}")?,
        KeyOutcome::Handled => {}
    }
    let view = session.view();
    writeln!(
        output,
        "preedit={:?} caret={}",
        view.preedit, view.caret_byte
    )?;
    if let Some(page) = view.page {
        writeln!(output, "page={} last={}", page.number + 1, page.is_last)?;
        for (index, candidate) in page.candidates.iter().enumerate() {
            let marker = if index == page.selected_index {
                '>'
            } else {
                ' '
            };
            writeln!(
                output,
                "{marker}{}. {} [{}]",
                index + 1,
                candidate.text,
                candidate.code
            )?;
        }
    }
    Ok(())
}

fn run_session(
    session: &mut Session,
    input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    for line in input.lines() {
        for token in line?.split_whitespace() {
            let special = match token {
                "<Space>" => KeyEvent::Space,
                "<Backspace>" => KeyEvent::Backspace,
                "<Esc>" => KeyEvent::Escape,
                "<Up>" => KeyEvent::Up,
                "<Down>" => KeyEvent::Down,
                "<PageUp>" => KeyEvent::PageUp,
                "<PageDown>" => KeyEvent::PageDown,
                _ if token.starts_with('<') => {
                    writeln!(output, "unknown key {token:?}")?;
                    continue;
                }
                _ => {
                    for ch in token.chars() {
                        render_key(session, KeyEvent::Char(ch), &mut output)?;
                    }
                    continue;
                }
            };
            render_key(session, special, &mut output)?;
        }
        output.flush()?;
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let Some((path, page_size)) = arguments(env::args_os().skip(1))? else {
        println!("{USAGE}");
        return Ok(());
    };
    let source =
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let dictionary =
        TableDictionary::parse(&source).map_err(|error| format!("{}: {error}", path.display()))?;
    let engine = Engine::new(dictionary, page_size)?;
    let stdin = io::stdin();
    if stdin.is_terminal() {
        eprintln!("{USAGE}");
    }
    run_session(&mut engine.new_session(), stdin.lock(), io::stdout().lock())?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("axrime: {error}");
            ExitCode::FAILURE
        }
    }
}
