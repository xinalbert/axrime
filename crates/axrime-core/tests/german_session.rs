use axrime_core::{Engine, GermanDictionary, KeyEvent, KeyOutcome, MatchKind, Session};

fn session() -> Session {
    let dictionary = GermanDictionary::parse(concat!(
        "name: german\nversion: 1\n...\n",
        "Straße\tstraße\t90\nStraße\tstrasse\t85\nStraßen\tstraßen\t70\n",
        "Grüße\tgrüße\t90\nGrüße\tgruesse\t85\n",
    ))
    .unwrap();
    Engine::new_german(dictionary, 1).unwrap().new_session()
}

fn type_word(session: &mut Session, word: &str) {
    for ch in word.chars() {
        assert_eq!(session.process_key(KeyEvent::Char(ch)), KeyOutcome::Handled);
    }
}

#[test]
fn completes_german_words_with_original_byte_ranges_and_pages() {
    let mut session = session();
    type_word(&mut session, "Straẞe");
    let view = session.view();
    assert_eq!(view.preedit, "Straẞe");
    assert_eq!(view.caret_byte, "Straẞe".len());
    let page = view.page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "Straße");
    assert_eq!(page.candidates[0].input_range, 0.."Straẞe".len());
    assert_eq!(page.candidates[0].match_kind, MatchKind::Exact);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "Straßen"
    );
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("Straßen".into())
    );
    assert!(session.view().preedit.is_empty());
    type_word(&mut session, "grues");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("Grüße".into())
    );
}

#[test]
fn keeps_literal_typing_and_punctuation_and_disables_suggestions_in_sensitive_fields() {
    let mut session = session();
    type_word(&mut session, "Str");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("Str ".into())
    );
    type_word(&mut session, "Grü");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "Gr");
    assert_eq!(
        session.process_key(KeyEvent::Char(',')),
        KeyOutcome::Commit("Gr,".into())
    );
    type_word(&mut session, "xyz");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("xyz1".into())
    );
    session.set_sensitive(true);
    assert_eq!(
        session.process_key(KeyEvent::Char('ü')),
        KeyOutcome::Unhandled
    );
    assert!(session.view().preedit.is_empty());
}
