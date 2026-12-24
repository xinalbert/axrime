use axrime_core::{Engine, JapaneseDictionary, KeyEvent, KeyOutcome, Session};

fn type_word(session: &mut Session, word: &str) {
    for ch in word.chars() {
        assert_eq!(session.process_key(KeyEvent::Char(ch)), KeyOutcome::Handled);
        let view = session.view();
        assert_eq!(view.caret_byte, view.preedit.len());
    }
}

#[test]
fn romaji_preedit_preserves_pending_keys_and_commits_kana() {
    let mut session = Engine::new_japanese(None, 5).unwrap().new_session();
    for (input, preedit) in [
        ("ko", "こ"),
        ("n", "こn"),
        ("n", "こん"),
        ("ichiha", "こんにちは"),
    ] {
        type_word(&mut session, input);
        assert_eq!(session.view().preedit, preedit);
    }
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("こんにちは".into())
    );
    type_word(&mut session, "MAT");
    assert_eq!(session.view().preedit, "まT");
    type_word(&mut session, "cha");
    assert_eq!(session.view().preedit, "まっちゃ");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "まっch");
    session.reset();
    type_word(&mut session, "hon'ya");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("ほんや".into())
    );
    type_word(&mut session, "nihon");
    assert_eq!(
        session.commit_preedit(),
        KeyOutcome::Commit("にほん".into())
    );
    type_word(&mut session, "kan'n");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("かんん".into())
    );
}

#[test]
fn opens_word_conversion_and_preserves_raw_byte_ranges_across_pages() {
    let dictionary = JapaneseDictionary::parse(concat!(
        "name: test\nversion: 1\n...\n",
        "日本\tにほん\t4\n二本\tにほん\t3\n日本語\tにほんご\t6\nにほん\tにほん\t1\n",
    ))
    .unwrap();
    let mut session = Engine::new_japanese(Some(dictionary), 1)
        .unwrap()
        .new_session();
    type_word(&mut session, "nihon");
    assert_eq!(session.view().preedit, "にほn");
    assert!(session.view().page.is_none());
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    for (number, text) in ["日本", "二本", "にほん", "ニホン"].into_iter().enumerate() {
        let view = session.view();
        assert_eq!(view.preedit, "にほん");
        assert_eq!(view.caret_byte, "にほん".len());
        let page = view.page.unwrap();
        assert_eq!(page.number, number);
        assert_eq!(page.is_last, number == 3);
        assert_eq!(page.candidates[0].text.as_ref(), text);
        assert_eq!(page.candidates[0].input_range, 0.."nihon".len());
        if !page.is_last {
            assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
        }
    }
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(session.view().page.unwrap().number, 0);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("日本".into())
    );
    assert!(session.take_selected_candidates().is_empty());
    assert!(session.view().preedit.is_empty());
}

#[test]
fn edits_conversion_and_works_with_katakana_or_sensitive_input() {
    let mut session = Engine::new_japanese(None, 5).unwrap().new_session();
    type_word(&mut session, "ko-hi-");
    assert_eq!(session.view().preedit, "こーひー");
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("コーヒー".into())
    );
    type_word(&mut session, "kan");
    session.process_key(KeyEvent::Space);
    assert_eq!(session.process_key(KeyEvent::Escape), KeyOutcome::Handled);
    assert_eq!(session.view().preedit, "かn");
    assert!(session.view().page.is_none());
    session.process_key(KeyEvent::Space);
    assert_eq!(
        session.process_key(KeyEvent::Char('k')),
        KeyOutcome::Commit("かん".into())
    );
    assert_eq!(session.view().preedit, "k");
    session.set_sensitive(true);
    assert!(session.view().preedit.is_empty());
    assert!(!session.accepts_char('a'));
    assert_eq!(
        session.process_key(KeyEvent::Char('a')),
        KeyOutcome::Unhandled
    );
}

#[test]
fn bundled_dictionary_converts_japanese_readings() {
    let dictionary = JapaneseDictionary::parse(include_str!(
        "../../../assets/dictionaries/japanese/japanese.dict.yaml"
    ))
    .unwrap();
    let engine = Engine::new_japanese(Some(dictionary), 5).unwrap();
    for (keys, expected) in [
        ("nihongo", "日本語"),
        ("kanji", "漢字"),
        ("toukyou", "東京"),
        ("benkyou", "勉強"),
        ("kensaku", "検索"),
        ("ren'shuu", "練習"),
    ] {
        let mut session = engine.new_session();
        type_word(&mut session, keys);
        assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
        assert_eq!(
            session.view().page.unwrap().candidates[0].text.as_ref(),
            expected
        );
        assert_eq!(
            session.process_key(KeyEvent::Enter),
            KeyOutcome::Commit(expected.into())
        );
    }
}
