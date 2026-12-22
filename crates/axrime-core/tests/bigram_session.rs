use axrime_core::{
    BigramModel, Engine, KeyEvent, KeyOutcome, MatchKind, PinyinDictionary, Session,
};

fn engine() -> Engine {
    let dictionary = PinyinDictionary::parse(concat!(
        "name: context\nversion: 1\n...\n",
        "实际\tshi ji\t90\n世纪\tshi ji\t80\n试剂\tshi ji\t10\n",
        "世\tshi\t20\n实验\tshi yan\t100\n",
    ))
    .unwrap();
    let model = BigramModel::parse(concat!(
        "previous\tnext\tcount\n",
        "实验\t试剂\t30\n实验\t世\t999\n",
        "历史\t世纪\t40\n历史\t实际\t20\n历史\t试剂\t20\n",
    ))
    .unwrap();
    Engine::new_pinyin_with_bigram(dictionary, 5, model).unwrap()
}

fn type_code(session: &mut Session, code: &str) {
    for key in code.chars() {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Handled
        );
    }
}

fn texts(session: &Session) -> Vec<&str> {
    session
        .view()
        .page
        .unwrap()
        .candidates
        .iter()
        .map(|candidate| candidate.text.as_ref())
        .collect()
}

#[test]
fn context_has_a_session_scope_and_preserves_visible_keys_until_the_next_lookup() {
    let engine = engine();
    let mut lab = engine.new_session();
    let mut other = engine.new_session();
    lab.set_previous_word(Some("实验"));
    other.set_previous_word(Some("无关"));
    type_code(&mut lab, "shiji");
    type_code(&mut other, "shiji");
    assert_eq!(texts(&lab), ["试剂", "实际", "世纪", "世"]);
    assert_eq!(texts(&other), ["实际", "世纪", "试剂", "世"]);

    lab.set_previous_word(None);
    assert_eq!(texts(&lab)[0], "试剂");
    assert_eq!(lab.process_key(KeyEvent::Backspace), KeyOutcome::Handled);
    type_code(&mut lab, "i");
    assert_eq!(texts(&lab), texts(&other));

    other.process_key(KeyEvent::Escape);
    other.set_previous_word(Some("历史"));
    type_code(&mut other, "shiji");
    assert_eq!(texts(&other), ["世纪", "实际", "试剂", "世"]);
}

#[test]
fn a_confirmed_word_supplies_context_for_the_remaining_pinyin() {
    let mut session = engine().new_session();
    session.set_previous_word(Some("无关"));
    type_code(&mut session, "shiyan'shiji");
    let page = session.view().page.unwrap();
    let index = page
        .candidates
        .iter()
        .position(|candidate| candidate.text.as_ref() == "实验")
        .unwrap();
    let key = char::from_digit(index as u32 + 1, 10).unwrap();
    assert_eq!(
        session.process_key(KeyEvent::Char(key)),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "实验shiji");
    assert_eq!(texts(&session)[0], "试剂");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("实验试剂".into())
    );
}

#[test]
fn sensitive_sessions_ignore_both_external_and_confirmed_context() {
    let mut session = engine().new_session();
    session.set_previous_word(Some("实验"));
    session.set_sensitive(true);
    session.set_previous_word(Some("历史"));
    type_code(&mut session, "shiji");
    assert_eq!(texts(&session)[0], "实际");
    session.process_key(KeyEvent::Escape);

    type_code(&mut session, "shiyan'shiji");
    let index = texts(&session)
        .iter()
        .position(|text| *text == "实验")
        .unwrap();
    let key = char::from_digit(index as u32 + 1, 10).unwrap();
    assert_eq!(
        session.process_key(KeyEvent::Char(key)),
        KeyOutcome::Handled
    );
    assert_eq!(texts(&session)[0], "实际");

    session.set_sensitive(false);
    type_code(&mut session, "shiji");
    assert_eq!(texts(&session)[0], "实际");
}

#[test]
fn sentence_scoring_uses_the_last_word_at_each_boundary() {
    let source = include_str!("../../../benchmarks/fixtures/pinyin-sentence-v1.dict.yaml");
    let model = BigramModel::parse(include_str!(
        "../../../benchmarks/fixtures/pinyin-sentence-v1.bigram.tsv"
    ))
    .unwrap();
    let baseline = Engine::new_pinyin(PinyinDictionary::parse(source).unwrap(), 5).unwrap();
    let contextual =
        Engine::new_pinyin_with_bigram(PinyinDictionary::parse(source).unwrap(), 5, model).unwrap();
    for (engine, previous_word, expected) in [
        (&baseline, None, "实际变化"),
        (&contextual, None, "试剂变化"),
        (&contextual, Some("无关"), "试剂变化"),
        (&contextual, Some("实验"), "试剂变化"),
        (&contextual, Some("历史"), "世纪变花"),
    ] {
        let mut session = engine.new_session();
        session.set_previous_word(previous_word);
        let code = "shiji'bianhua";
        type_code(&mut session, code);
        let first = &session.view().page.unwrap().candidates[0];
        assert_eq!(first.match_kind, MatchKind::Sentence);
        assert_eq!(first.input_range, 0..code.len());
        assert_eq!(first.code.as_ref(), "shi ji bian hua");
        assert_eq!(first.text.as_ref(), expected);
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit(expected.into())
        );
        assert_eq!(session.view().preedit, "");
        assert!(session.view().page.is_none());
    }
}

#[test]
fn rejects_duplicate_bigrams_and_nonpositive_counts_with_line_numbers() {
    for row in ["实验\t试剂\t1", "实验\t药品\t0", "实验\t药品\t-1"] {
        let model = format!("previous\tnext\tcount\n实验\t试剂\t30\n{row}\n");
        assert_eq!(BigramModel::parse(&model).unwrap_err().line, 3);
    }
}
