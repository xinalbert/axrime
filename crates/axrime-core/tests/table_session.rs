use axrime_core::{Engine, KeyEvent, KeyOutcome, MatchKind, Session, TableDictionary};

const MINI_TABLE: &str = include_str!("fixtures/mini_table.dict.yaml");

fn engine(page_size: usize) -> Engine {
    Engine::new(TableDictionary::parse(MINI_TABLE).unwrap(), page_size).unwrap()
}

#[test]
fn config_refresh_waits_until_the_next_composition() {
    let mut session = engine(5).new_session();
    session.process_key_with_page_size(KeyEvent::Char('a'), || Some(2));
    assert_eq!(session.page_size(), 2);
    assert_eq!(session.view().page.unwrap().candidates.len(), 2);

    session.process_key_with_page_size(KeyEvent::PageDown, || panic!("already composing"));
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "丙"
    );
    assert_eq!(
        session.process_key_with_page_size(KeyEvent::Char('1'), || Some(1)),
        KeyOutcome::Commit("丙".to_owned())
    );
    assert!(session.view().preedit.is_empty());

    session.process_key_with_page_size(KeyEvent::Char('a'), || Some(1));
    assert_eq!(session.view().page.unwrap().candidates.len(), 1);
    session.process_key(KeyEvent::Escape);
    session.process_key_with_page_size(KeyEvent::Char('a'), || None);
    assert_eq!(session.page_size(), 1);
}

fn page_text(session: &Session) -> Vec<&str> {
    session
        .view()
        .page
        .expect("active candidate page")
        .candidates
        .iter()
        .map(|candidate| candidate.text.as_ref())
        .collect()
}

#[test]
fn ranks_and_deduplicates_before_paging_then_commits_a_page_candidate() {
    let mut session = engine(2).new_session();
    assert_eq!(
        session.process_key(KeyEvent::Char('a')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "a");
    assert_eq!(session.view().caret_byte, 1);
    assert_eq!(page_text(&session), ["甲", "乙"]);
    let first = session.view().page.unwrap();
    assert_eq!(first.number, 0);
    assert!(!first.is_last);
    assert_eq!(first.candidates[0].match_kind, MatchKind::Exact);

    session.process_key(KeyEvent::PageDown);
    assert_eq!(page_text(&session), ["丙"]);
    let last = session.view().page.unwrap();
    assert_eq!(last.number, 1);
    assert!(last.is_last);
    assert_eq!(last.candidates[0].match_kind, MatchKind::Completion);
    assert_eq!(last.candidates[0].input_range, 0..1);
    assert_eq!(last.candidates[0].code.as_ref(), "ab");

    session.process_key(KeyEvent::PageDown);
    assert_eq!(session.view().page.unwrap().number, 1);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "a");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("丙".into())
    );
    assert_eq!(session.view().preedit, "");
    assert_eq!(session.view().caret_byte, 0);
    assert!(session.view().page.is_none());
}

#[test]
fn edit_resets_paging_and_space_commits_highlighted_candidate() {
    let mut session = engine(2).new_session();
    session.process_key(KeyEvent::Char('a'));
    session.process_key(KeyEvent::PageDown);
    session.process_key(KeyEvent::PageUp);
    assert_eq!(session.view().page.unwrap().number, 0);
    session.process_key(KeyEvent::PageDown);
    session.process_key(KeyEvent::Char('b'));
    assert_eq!(page_text(&session), ["丙"]);
    assert_eq!(session.view().page.unwrap().number, 0);
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 0..2);
    session.process_key(KeyEvent::Backspace);
    assert_eq!(page_text(&session), ["甲", "乙"]);
    session.process_key(KeyEvent::Down);
    assert_eq!(session.view().page.unwrap().selected_index, 1);
    session.process_key(KeyEvent::Down);
    assert_eq!(session.view().page.unwrap().number, 1);
    session.process_key(KeyEvent::Up);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("乙".into())
    );
    assert_eq!(session.view().preedit, "");
}

#[test]
fn minus_and_equals_page_without_intercepting_single_page_punctuation() {
    let mut session = engine(2).new_session();
    for key in ['-', '='] {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Unhandled
        );
    }
    session.process_key(KeyEvent::Char('z'));
    for key in ['-', '='] {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Unhandled
        );
    }
    assert_eq!(session.view().preedit, "z");
    session.process_key(KeyEvent::Escape);

    session.process_key(KeyEvent::Char('a'));
    assert_eq!(
        session.process_key(KeyEvent::Char('-')),
        KeyOutcome::Handled
    );
    assert_eq!(page_text(&session), ["甲", "乙"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('=')),
        KeyOutcome::Handled
    );
    assert_eq!(page_text(&session), ["丙"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('=')),
        KeyOutcome::Handled
    );
    assert_eq!(page_text(&session), ["丙"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('-')),
        KeyOutcome::Handled
    );
    assert_eq!(page_text(&session), ["甲", "乙"]);
    assert_eq!(session.view().preedit, "a");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("乙".into())
    );
}

#[test]
fn composition_is_per_session_and_unhandled_keys_preserve_it() {
    let engine = engine(2);
    let mut first = engine.new_session();
    let mut second = engine.new_session();
    first.process_key(KeyEvent::Char('a'));
    second.process_key(KeyEvent::Char('z'));
    assert_eq!(
        second.process_key(KeyEvent::Char('!')),
        KeyOutcome::Unhandled
    );
    assert_eq!(second.view().preedit, "z");
    assert_eq!(page_text(&second), ["丁"]);
    assert_eq!(first.process_key(KeyEvent::Escape), KeyOutcome::Handled);
    assert!(first.view().page.is_none());
    assert_eq!(first.process_key(KeyEvent::Space), KeyOutcome::Unhandled);
    assert_eq!(second.view().preedit, "z");
    assert_eq!(
        second.process_key(KeyEvent::Space),
        KeyOutcome::Commit("丁".into())
    );
}

#[test]
fn unknown_code_can_be_committed_or_erased() {
    let mut session = engine(2).new_session();
    session.process_key(KeyEvent::Char('x'));
    assert_eq!(session.view().preedit, "x");
    assert!(session.view().page.is_none());
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Unhandled
    );
    assert_eq!(
        session.process_key(KeyEvent::Char(' ')),
        KeyOutcome::Commit("x".into())
    );
    session.process_key(KeyEvent::Char('x'));
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Unhandled
    );
}

#[test]
fn reads_reordered_columns_and_breaks_weight_ties_by_source_order() {
    let source = "\u{feff}---\r\nname: reordered\r\nversion: 0.2\r\ncolumns: [code, weight, text]\r\n...\r\n# comment\r\naa\t3\t丙\r\nab\t3\t丁\r\nac\t-0\t甲\r\nad\t0\t乙";
    let dictionary = TableDictionary::parse(source).unwrap();
    assert_eq!(dictionary.name(), "reordered");
    assert_eq!(dictionary.version(), "0.2");
    let mut session = Engine::new(dictionary, 9).unwrap().new_session();
    session.process_key(KeyEvent::Char('a'));
    assert_eq!(page_text(&session), ["丙", "丁", "甲", "乙"]);
    assert!(session.view().page.unwrap().is_last);
}

#[test]
fn original_sort_and_optional_weight_column() {
    let source = "name: original\nversion: '1'\nsort: original\n...\n甲\ta\t1\n乙\ta\t100\n丁\tab\t5\n丙\taa\t40\n";
    let dictionary = TableDictionary::parse(source).unwrap();
    let mut session = Engine::new(dictionary, 4).unwrap().new_session();
    session.process_key(KeyEvent::Char('a'));
    assert_eq!(page_text(&session), ["甲", "乙", "丁", "丙"]);

    let source = "name: no_weights\nversion: '1'\ncolumns: [code, text]\n...\na\t甲\n";
    assert!(TableDictionary::parse(source).is_ok());
}

#[test]
fn rejects_unsupported_headers_and_reports_bad_row_lines() {
    let header = "---\nname: example\nversion: '1'\n";
    for (source, message) in [
        (header.to_owned(), "expected a line containing '...'"),
        (
            format!("{header}import_tables: [other]\n...\n"),
            "import_tables",
        ),
        (
            format!("{header}use_preset_vocabulary: true\n...\n"),
            "preset vocabulary",
        ),
        (
            format!("{header}encoder: {{rules: []}}\n...\n"),
            "encoder rules",
        ),
        (
            format!("{header}columns: [text, text, code]\n...\n"),
            "duplicate field",
        ),
        (format!("{header}columns: [text]\n...\n"), "include code"),
    ] {
        let error = TableDictionary::parse(&source).unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
    for (row, message) in [
        ("甲", "missing explicit code"),
        ("甲\ta\tNaN", "finite number"),
        ("甲\tA", "only a–z"),
    ] {
        let error =
            TableDictionary::parse(&format!("{header}...\n# comment\n{row}\n")).unwrap_err();
        assert_eq!(error.line, Some(6));
        assert!(error.to_string().contains(message), "{error}");
    }
    for size in [0, 10, usize::MAX] {
        assert!(Engine::new(TableDictionary::parse(MINI_TABLE).unwrap(), size).is_err());
    }
}
