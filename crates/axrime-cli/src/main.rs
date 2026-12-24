use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use axrime_config::{DEFAULT_CANDIDATE_COUNT, Settings, SettingsStore};
use axrime_core::{
    AuxiliaryCodes, BigramModel, EmojiDictionary, Engine, KeyEvent, KeyOutcome, PinyinDictionary,
    PinyinLayout, Session, SpellingAlgebra, TableDictionary, ZhuyinTones,
};

const USAGE: &str = "Usage: axrime [--pinyin | --flypy | --layout LAYOUT | --speller-algebra SCHEMA.yaml] [--emoji EMOJI.tsv] [--bigram MODEL.tsv [--previous-word WORD]] [--wubi TABLE.dict.yaml] [--aux TABLE.dict.yaml | --direct-aux TABLE.dict.yaml] [--tones READINGS.tsv] [--page-size 1-9] DICTIONARY
       axrime dictionary compile SOURCE.dict.yaml OUTPUT.axdict
       axrime dictionary export DICTIONARY.axdict
       axrime config <get|path|schema|validate|set input.candidate_count COUNT>
       axrime settings <open|serve> [--assets DIST_DIR]

Enter lowercase codes or digits, and use <Space>, <Enter>, <Backspace>, <Esc>,
<Up>, <Down>, <PageUp> and <PageDown> for special keys. Separate tokens
with whitespace. Use <KP1> through <KP9> to select in Zhuyin. In pinyin mode, punctuation is converted and ' separates
syllables during composition. End input to exit.";

struct Arguments {
    path: PathBuf,
    page_size: Option<usize>,
    pinyin: Option<PinyinLayout>,
    algebra: Option<PathBuf>,
    emoji: Option<PathBuf>,
    wubi: Option<PathBuf>,
    auxiliary: Option<PathBuf>,
    direct_auxiliary: bool,
    tones: Option<PathBuf>,
    bigram: Option<PathBuf>,
    previous_word: Option<String>,
}

fn arguments(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, String> {
    let mut args = args.into_iter();
    let mut page_size = None;
    let mut path = None;
    let mut pinyin = false;
    let mut layout = None;
    let mut algebra = None;
    let mut emoji = None;
    let mut wubi = None;
    let mut auxiliary = None;
    let mut direct_auxiliary = false;
    let mut tones = None;
    let mut bigram = None;
    let mut previous_word = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some("--pinyin") => pinyin = true,
            Some("--flypy") if layout.is_none() => layout = Some(PinyinLayout::Flypy),
            Some("--layout") if layout.is_none() => {
                let value = args.next().ok_or("--layout requires a layout name")?;
                layout = Some(value.to_str().ok_or("--layout requires UTF-8")?.parse()?);
            }
            Some("--speller-algebra") if algebra.is_none() => {
                algebra = Some(
                    args.next()
                        .ok_or("--speller-algebra requires a schema path")?
                        .into(),
                );
            }
            Some("--wubi") if wubi.is_none() => {
                wubi = Some(args.next().ok_or("--wubi requires a table path")?.into());
            }
            Some("--emoji") if emoji.is_none() => {
                emoji = Some(args.next().ok_or("--emoji requires a TSV path")?.into());
            }
            Some("--aux" | "--direct-aux") if auxiliary.is_none() => {
                direct_auxiliary = arg == "--direct-aux";
                auxiliary = Some(args.next().ok_or("--aux requires a table path")?.into());
            }
            Some("--tones") if tones.is_none() => {
                tones = Some(args.next().ok_or("--tones requires a TSV path")?.into());
            }
            Some("--bigram") => {
                bigram = Some(args.next().ok_or("--bigram requires a model path")?.into());
            }
            Some("--previous-word") => {
                previous_word = Some(
                    args.next()
                        .and_then(|arg| arg.into_string().ok())
                        .filter(|word| !word.trim().is_empty())
                        .ok_or("--previous-word requires a UTF-8 word")?,
                );
            }
            Some("--page-size") => {
                page_size = Some(
                    args.next()
                        .and_then(|arg| arg.to_str()?.parse().ok())
                        .ok_or("--page-size requires a number between 1 and 9")?,
                );
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err("expected a single dictionary path".into()),
        }
    }
    let path = path.ok_or("expected a .dict.yaml or .axdict path")?;
    let pinyin = match (pinyin, layout, algebra.is_some()) {
        (true, Some(_), _) | (true, _, true) | (_, Some(_), true) => {
            return Err("choose one of --pinyin, --layout, --flypy or --speller-algebra".into());
        }
        (true, None, false) | (false, None, true) => Some(PinyinLayout::Full),
        (false, Some(layout), false) => Some(layout),
        (false, None, false) => path
            .extension()
            .is_some_and(|extension| extension == "axdict")
            .then_some(PinyinLayout::Full),
    };
    if bigram.is_some() && pinyin.is_none() {
        return Err("--bigram requires a phonetic layout".into());
    }
    if emoji.is_some() && pinyin.is_none() {
        return Err("--emoji requires a phonetic layout".into());
    }
    if wubi.is_some() && pinyin.is_none() {
        return Err("--wubi requires a phonetic layout for mixed input".into());
    }
    if auxiliary.is_some() && pinyin.is_none() {
        return Err("--aux requires a phonetic layout".into());
    }
    if tones.is_some() && pinyin != Some(PinyinLayout::Zhuyin) {
        return Err("--tones requires --layout zhuyin".into());
    }
    if pinyin == Some(PinyinLayout::Zhuyin) && (wubi.is_some() || auxiliary.is_some()) {
        return Err("choose --wubi or --aux with full pinyin or double pinyin".into());
    }
    if previous_word.is_some() && bigram.is_none() {
        return Err("--previous-word requires --bigram".into());
    }
    Ok(Some(Arguments {
        path,
        page_size,
        pinyin,
        algebra,
        emoji,
        wubi,
        auxiliary,
        direct_auxiliary,
        tones,
        bigram,
        previous_word,
    }))
}

fn render_key(
    session: &mut Session,
    settings: Option<&SettingsStore>,
    key: KeyEvent,
    output: &mut impl Write,
) -> io::Result<()> {
    match session
        .process_key_with_page_size(key, || settings.and_then(SettingsStore::candidate_count))
    {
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
            let label = if page.uses_number_keys() {
                format!("{}. ", index + 1)
            } else {
                String::new()
            };
            writeln!(
                output,
                "{marker}{label}{} [{}]",
                candidate.text, candidate.code
            )?;
        }
    }
    Ok(())
}

fn run_session(
    session: &mut Session,
    settings: Option<&SettingsStore>,
    input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    for line in input.lines() {
        for token in line?.split_whitespace() {
            let special = match token {
                "<Space>" => KeyEvent::Space,
                "<Enter>" => KeyEvent::Enter,
                "<Backspace>" => KeyEvent::Backspace,
                "<Esc>" => KeyEvent::Escape,
                "<Up>" => KeyEvent::Up,
                "<Down>" => KeyEvent::Down,
                "<PageUp>" => KeyEvent::PageUp,
                "<PageDown>" => KeyEvent::PageDown,
                _ if matches!(token.as_bytes(), [b'<', b'K', b'P', b'0'..=b'9', b'>']) => {
                    KeyEvent::KeypadDigit(token.as_bytes()[3] - b'0')
                }
                _ if token.len() > 1 && token.starts_with('<') => {
                    writeln!(output, "unknown key {token:?}")?;
                    continue;
                }
                _ => {
                    for ch in token.chars() {
                        render_key(session, settings, KeyEvent::Char(ch), &mut output)?;
                    }
                    continue;
                }
            };
            render_key(session, settings, special, &mut output)?;
        }
        output.flush()?;
    }
    Ok(())
}

fn config_command(args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    let args = args
        .iter()
        .map(|arg| arg.to_str().ok_or("config arguments must be UTF-8"))
        .collect::<Result<Vec<_>, _>>()?;
    match args.as_slice() {
        ["get"] => print!("{}", SettingsStore::for_user()?.read()?.to_yaml()?),
        ["path"] => println!("{}", SettingsStore::for_user()?.path().display()),
        ["schema"] => println!("{}", serde_json::to_string_pretty(&Settings::schema())?),
        ["validate"] => {
            SettingsStore::for_user()?.read()?;
            println!("ok");
        }
        ["set", "input.candidate_count", count] => {
            let settings = SettingsStore::for_user()?.set_candidate_count(count.parse()?, None)?;
            print!("{}", settings.to_yaml()?);
        }
        _ => {
            return Err(
                "usage: axrime config <get|path|schema|validate|set input.candidate_count COUNT>"
                    .into(),
            );
        }
    }
    Ok(())
}

fn settings_command(args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    let (command, assets) = match args.as_slice() {
        [command] => (command, Path::new("apps/settings/dist")),
        [command, option, path] if option == "--assets" => (command, Path::new(path)),
        _ => return Err("usage: axrime settings <open|serve> [--assets DIST_DIR]".into()),
    };
    let store = SettingsStore::for_user()?;
    if command == "open" {
        return Ok(axrime_settings::open_browser(store, assets)?);
    }
    if command != "serve" {
        return Err("usage: axrime settings <open|serve> [--assets DIST_DIR]".into());
    }
    axrime_settings::serve(store, assets, |url| {
        let mut output = io::stdout().lock();
        writeln!(output, "{url}")?;
        output.flush()?;
        eprintln!(
            "Open this URL in a browser. Choose Done or press Ctrl+C to stop the settings server."
        );
        Ok(())
    })?;
    Ok(())
}

fn dictionary_command(args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    match args.as_slice() {
        [command, source, output] if command == "compile" => {
            let source = Path::new(source);
            let output = Path::new(output);
            if output.extension().is_none_or(|extension| extension != "axdict") {
                return Err("expected a .axdict output path".into());
            }
            let yaml = fs::read_to_string(source)
                .map_err(|error| format!("{}: {error}", source.display()))?;
            PinyinDictionary::compile_yaml(output, &yaml)
                .map_err(|error| format!("{}: {error}", output.display()))?;
        }
        [command, source] if command == "export" => {
            let path = Path::new(source);
            let yaml = PinyinDictionary::compiled_yaml(path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            io::stdout().lock().write_all(yaml.as_bytes())?;
        }
        _ => return Err("usage: axrime dictionary <compile SOURCE.dict.yaml OUTPUT.axdict | export DICTIONARY.axdict>".into()),
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "dictionary") {
        return dictionary_command(args.skip(1).collect());
    }
    if args.peek().is_some_and(|arg| arg == "config") {
        return config_command(args.skip(1).collect());
    }
    if args.peek().is_some_and(|arg| arg == "settings") {
        return settings_command(args.skip(1).collect());
    }
    let Some(Arguments {
        path,
        page_size,
        pinyin,
        algebra,
        emoji,
        wubi,
        auxiliary,
        direct_auxiliary,
        tones,
        bigram,
        previous_word,
    }) = arguments(args)?
    else {
        println!("{USAGE}");
        return Ok(());
    };
    let settings = if page_size.is_none() {
        SettingsStore::for_user().ok()
    } else {
        None
    };
    let page_size = page_size.unwrap_or(DEFAULT_CANDIDATE_COUNT);
    let engine = if let Some(layout) = pinyin {
        let dictionary = PinyinDictionary::load(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let dictionary = if let Some(path) = algebra {
            let schema = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let algebra = SpellingAlgebra::from_schema_yaml(&schema)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            dictionary.with_spelling_algebra(algebra)
        } else {
            dictionary
        };
        let engine = if let Some(path) = bigram {
            let model_source = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let model = BigramModel::parse(&model_source)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            Engine::new_pinyin_with_bigram(dictionary, page_size, model)?
        } else {
            Engine::new_pinyin(dictionary, page_size)?
        };
        engine.with_pinyin_layout(layout)
    } else {
        let source =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let dictionary = TableDictionary::parse(&source)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Engine::new(dictionary, page_size)?
    };
    let load_table = |path: &Path| -> Result<TableDictionary, String> {
        let source =
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        TableDictionary::parse(&source).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut engine = engine;
    if let Some(path) = emoji {
        let dictionary =
            EmojiDictionary::load(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        engine = engine.with_emoji_dictionary(dictionary);
    }
    if let Some(path) = wubi {
        engine = engine.with_wubi(load_table(&path)?);
    }
    if let Some(path) = auxiliary {
        let codes = AuxiliaryCodes::new(&load_table(&path)?);
        engine = if direct_auxiliary {
            engine.with_direct_auxiliary_codes(codes)
        } else {
            engine.with_auxiliary_codes(codes)
        };
    }
    if let Some(path) = tones {
        let source =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        engine = engine.with_zhuyin_tones(
            ZhuyinTones::parse(&source).map_err(|error| format!("{}: {error}", path.display()))?,
        );
    }
    let stdin = io::stdin();
    if stdin.is_terminal() {
        eprintln!("{USAGE}");
    }
    let mut session = engine.new_session();
    session.set_previous_word(previous_word.as_deref());
    run_session(
        &mut session,
        settings.as_ref(),
        stdin.lock(),
        io::stdout().lock(),
    )?;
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
