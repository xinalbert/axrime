use axrime_core::{Engine, KeyEvent, KeyOutcome, Session};

fn step(session: &mut Session, key: KeyEvent, committed: &str, preedit: &str) {
    let outcome = session.process_key(key);
    assert_eq!(
        outcome,
        if committed.is_empty() {
            KeyOutcome::Handled
        } else {
            KeyOutcome::Commit(committed.into())
        },
        "{key:?}"
    );
    let view = session.view();
    assert_eq!(view.preedit, preedit, "{key:?}");
    assert_eq!(view.caret_byte, preedit.len());
    assert!(view.page.is_none());
}

#[test]
fn emits_previous_syllable_and_keeps_the_next_preedit() {
    let mut session = Engine::new_korean(5).unwrap().new_session();
    for (key, commit, preedit) in [
        ('g', "", "ㅎ"),
        ('k', "", "하"),
        ('s', "", "한"),
        ('r', "한", "ㄱ"),
        ('m', "", "그"),
        ('f', "", "글"),
    ] {
        step(&mut session, KeyEvent::Char(key), commit, preedit);
    }
    step(&mut session, KeyEvent::Space, "글 ", "");
}

#[test]
fn splits_compound_finals_and_undoes_compound_vowels_by_key() {
    let mut session = Engine::new_korean(5).unwrap().new_session();
    for (key, commit, preedit) in [
        ('r', "", "ㄱ"),
        ('k', "", "가"),
        ('r', "", "각"),
        ('t', "", "갃"),
        ('k', "각", "사"),
    ] {
        step(&mut session, KeyEvent::Char(key), commit, preedit);
    }
    step(&mut session, KeyEvent::Backspace, "", "ㅅ");
    step(&mut session, KeyEvent::Backspace, "", "");
    for (key, preedit) in [('r', "ㄱ"), ('h', "고"), ('k', "과")] {
        step(&mut session, KeyEvent::Char(key), "", preedit);
    }
    step(&mut session, KeyEvent::Backspace, "", "고");
    step(&mut session, KeyEvent::Char(','), "고,", "");
    step(&mut session, KeyEvent::Char('R'), "", "ㄲ");
    step(&mut session, KeyEvent::Char('k'), "", "까");
    step(&mut session, KeyEvent::Escape, "", "");
    assert_eq!(
        session.process_key(KeyEvent::Char('!')),
        KeyOutcome::Unhandled
    );
}

#[test]
fn sensitive_input_clears_hangul_and_passes_through() {
    let mut session = Engine::new_korean(5).unwrap().new_session();
    step(&mut session, KeyEvent::Char('r'), "", "ㄱ");
    session.set_sensitive(true);
    assert!(session.view().preedit.is_empty());
    assert_eq!(
        session.process_key(KeyEvent::Char('r')),
        KeyOutcome::Unhandled
    );
    session.set_sensitive(false);
    step(&mut session, KeyEvent::Char('k'), "", "ㅏ");
    assert_eq!(session.commit_preedit(), KeyOutcome::Commit("ㅏ".into()));
}
