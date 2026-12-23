use std::sync::Arc;

use axrime_core::{
    Engine, KeyEvent, KeyOutcome, MatchKind, PersonalDictionary, PinyinDictionary, PinyinLayout,
    Session, SpellingAlgebra,
};

const SMOKE: &str = include_str!("../../../benchmarks/fixtures/pinyin-smoke-v1.dict.yaml");
const SPELLING_QUALITY: &str = include_str!("fixtures/spelling_quality.schema.yaml");
const SPELLING_WORDS: &str = include_str!("fixtures/spelling_quality.dict.yaml");

fn engine(source: &str, page_size: usize) -> Engine {
    Engine::new_pinyin(PinyinDictionary::parse(source).unwrap(), page_size).unwrap()
}

fn type_code(session: &mut Session, keys: &str) {
    for key in keys.chars() {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Handled
        );
    }
}

fn spelling_quality_engine() -> Engine {
    let algebra = SpellingAlgebra::from_schema_yaml(SPELLING_QUALITY).unwrap();
    let dictionary = PinyinDictionary::parse(SPELLING_WORDS)
        .unwrap()
        .with_spelling_algebra(algebra);
    Engine::new_pinyin(dictionary, 2).unwrap()
}

#[test]
fn schema_spelling_quality_orders_words_before_paging() {
    let mut session = spelling_quality_engine().new_session();
    for keys in ["nihao", "ndhao"] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!((view.preedit, view.caret_byte), (keys, keys.len()));
        let page = view.page.unwrap();
        for (candidate, text, code, kind) in [
            (
                &page.candidates[0],
                "丽好",
                "li hao",
                MatchKind::FuzzySpelling,
            ),
            (&page.candidates[1], "你好", "ni hao", MatchKind::Exact),
        ] {
            assert_eq!(
                (candidate.text.as_ref(), candidate.code.as_ref()),
                (text, code)
            );
            assert_eq!(
                (candidate.input_range.clone(), candidate.match_kind),
                (0..keys.len(), kind)
            );
        }
        assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
        let page = session.view().page.unwrap();
        assert_eq!(page.number, 1);
        assert_eq!(page.candidates[0].text.as_ref(), "李好");
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit("李好".into())
        );
    }
}

#[test]
fn schema_abbreviations_support_partial_selection_and_sentence_scoring() {
    let mut session = spelling_quality_engine().new_session();
    for (keys, text, kind) in [
        ("n", "恩", MatchKind::Exact),
        ("n'h", "恩横", MatchKind::Exact),
        ("z'h", "忠好", MatchKind::Abbreviation),
        ("z'nihao", "忠丽好", MatchKind::Sentence),
    ] {
        type_code(&mut session, keys);
        let view = session.view();
        let candidate = &view.page.unwrap().candidates[0];
        assert_eq!(candidate.text.as_ref(), text);
        assert_eq!(
            (candidate.input_range.clone(), candidate.match_kind),
            (0..keys.len(), kind)
        );
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(text.into())
        );
    }
    type_code(&mut session, "n");
    assert_eq!(session.view().page.unwrap().candidates.len(), 1);
    session.reset();
    type_code(&mut session, "z'h");
    let view = session.view();
    assert_eq!(view.page.unwrap().candidates[1].input_range, 0..2);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "忠h");
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 2..3);
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "忠");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "z'");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("z'".into())
    );
}

#[test]
fn schema_corrections_rank_and_commit_words_and_sentences() {
    let schema = SPELLING_QUALITY.replacen(
        "translator:",
        concat!(
            "    - 'derive/([aeiou])ng$/$1gn/correction'\n",
            "    - 'derive/ong$/on/correction'\n",
            "    - 'derive/^zhong$/n/correction'\n",
            "translator:"
        ),
        1,
    );
    let words =
        format!("{SPELLING_WORDS}中\tzhong\t24000\n中好\tzhong hao\t24000\n恩好\tn hao\t5\n");
    let dictionary = PinyinDictionary::parse(&words)
        .unwrap()
        .with_spelling_algebra(SpellingAlgebra::from_schema_yaml(&schema).unwrap());
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    session.set_learning(Some(Arc::default()));
    for (keys, text, code, second) in [
        ("zhogn", "中", "zhong", "忠"),
        ("zhogn'hao", "中好", "zhong hao", "忠好"),
        ("ni'zhogn", "丽中", "li zhong", "丽"),
        ("zhon", "中", "zhong", "忠"),
        ("n", "中", "zhong", "恩"),
        ("nhao", "中好", "zhong hao", "恩好"),
    ] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!((view.preedit, view.caret_byte), (keys, keys.len()));
        let page = view.page.unwrap();
        let candidate = &page.candidates[0];
        assert_eq!(candidate.text.as_ref(), text, "{keys}");
        assert_eq!(candidate.code.as_ref(), code, "{keys}");
        assert_eq!(candidate.input_range, 0..keys.len());
        assert_eq!(candidate.match_kind, MatchKind::Correction);
        assert_eq!(page.candidates[1].text.as_ref(), second, "{keys}");
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(text.into())
        );
        assert!(session.take_selected_candidates().is_empty());
    }

    type_code(&mut session, "zhong");
    let candidate = &session.view().page.unwrap().candidates[0];
    assert_eq!(candidate.text.as_ref(), "中");
    assert_eq!(candidate.match_kind, MatchKind::Exact);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("中".into())
    );
    assert_eq!(session.take_selected_candidates()[0].code.as_ref(), "zhong");

    type_code(&mut session, "zhogn");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("zhogn".into())
    );
}

#[test]
fn approximate_personal_words_follow_full_system_matches() {
    let mut personal = PersonalDictionary::default();
    personal.insert("李浩", "li hao").unwrap();
    let engine = spelling_quality_engine()
        .with_personal_dictionary(personal)
        .unwrap();
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::default()));
    type_code(&mut session, "nihao");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "丽好"
    );
    session.process_key(KeyEvent::PageDown);
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[1].text.as_ref(), "李浩");
    assert_eq!(page.candidates[1].match_kind, MatchKind::FuzzySpelling);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("李浩".into())
    );
    assert!(session.take_selected_candidates().is_empty());
    type_code(&mut session, "lihao");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "李浩"
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("李浩".into())
    );
    assert_eq!(
        session.take_selected_candidates()[0].code.as_ref(),
        "li hao"
    );
}

#[test]
fn projected_spelling_keeps_raw_ranges_and_learns_canonical_personal_codes() {
    let rules = SpellingAlgebra::from_schema_yaml(
        "speller:\n  algebra:\n    - 'xform/^hao$/hc/'\n    - 'xform/^de$/dt/'\n",
    )
    .unwrap();
    let dictionary = PinyinDictionary::parse(SMOKE)
        .unwrap()
        .with_spelling_algebra(rules);
    let personal =
        PersonalDictionary::parse("version: 1\nentries: [{text: 你的, code: ni de}]\n").unwrap();
    let engine = Engine::new_pinyin(dictionary, 5)
        .unwrap()
        .with_personal_dictionary(personal)
        .unwrap();
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::default()));

    type_code(&mut session, "ni'h");
    assert!(session.view().page.unwrap().candidates.iter().any(
        |candidate| candidate.text.as_ref() == "你好"
            && candidate.input_range == (0..4)
            && candidate.match_kind == MatchKind::Fuzzy
    ));
    session.reset();
    type_code(&mut session, "ni'dt");
    let view = session.view();
    assert_eq!((view.preedit, view.caret_byte), ("ni'dt", 5));
    let candidate = &view.page.unwrap().candidates[0];
    assert_eq!(candidate.code.as_ref(), "ni de");
    assert_eq!(candidate.input_range, 0..5);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你的".into())
    );
    assert_eq!(session.take_selected_candidates()[0].code.as_ref(), "ni de");
}

#[test]
fn flypy_maps_keys_to_full_pinyin_and_keeps_raw_input_for_enter() {
    let source = format!(
        "{SMOKE}吃\tchi\t50\n国\tguo\t50\n绿\tlv\t50\n略\tlve\t50\n居\tju\t50\n昂\tang\t50\n恩\ten\t80\n恩\tn\t10\n哦\to\t50\n爱\tai\t50\n三\tsan\t70\n"
    );
    let mut session = engine(&source, 5)
        .with_pinyin_layout(PinyinLayout::Flypy)
        .new_session();
    for (keys, text, code) in [
        ("ii", "吃", "chi"),
        ("go", "国", "guo"),
        ("lv", "绿", "lv"),
        ("lt", "略", "lve"),
        ("ju", "居", "ju"),
        ("jv", "居", "ju"),
        ("vs", "中", "zhong"),
        ("ah", "昂", "ang"),
        ("en", "恩", "en"),
        ("ef", "恩", "en"),
        ("n", "恩", "n"),
        ("oo", "哦", "o"),
        ("ai", "爱", "ai"),
        ("ad", "爱", "ai"),
        ("sj", "三", "san"),
        ("xm", "先", "xian"),
        ("xiaj", "西安", "xi an"),
        ("xi'an", "西安", "xi an"),
    ] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!((view.preedit, view.caret_byte), (keys, keys.len()));
        let candidate = &view.page.unwrap().candidates[0];
        assert_eq!(candidate.text.as_ref(), text, "{keys}");
        assert_eq!(candidate.code.as_ref(), code, "{keys}");
        assert_eq!(candidate.input_range, 0..keys.len());
        assert_eq!(candidate.match_kind, MatchKind::Exact);
        assert_eq!(
            session.process_key(KeyEvent::Enter),
            KeyOutcome::Commit(keys.into())
        );
    }

    type_code(&mut session, "nih");
    let page = session.view().page.unwrap();
    assert!(
        page.candidates
            .iter()
            .any(|candidate| candidate.text.as_ref() == "你好"
                && candidate.input_range == (0..3)
                && candidate.match_kind == MatchKind::Fuzzy)
    );
    session.reset();
    type_code(&mut session, "zq");
    assert_eq!(
        session.view().page.unwrap().candidates[0].match_kind,
        MatchKind::Literal
    );
}

#[test]
fn flypy_keeps_page_order_and_learns_canonical_codes_after_segmented_selection() {
    let engine = engine(SMOKE, 2).with_pinyin_layout(PinyinLayout::Flypy);
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::default()));
    type_code(&mut session, "uiji");
    let first = session.view().page.unwrap();
    assert_eq!(
        first
            .candidates
            .iter()
            .map(|c| c.text.as_ref())
            .collect::<Vec<_>>(),
        ["实际", "世纪"]
    );
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let second = session.view().page.unwrap();
    assert_eq!(second.number, 1);
    assert_eq!(second.candidates[0].text.as_ref(), "时机");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("时机".into())
    );
    assert_eq!(
        session.take_selected_candidates()[0].code.as_ref(),
        "shi ji"
    );

    type_code(&mut session, "ni'hc");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "你好");
    assert_eq!(page.candidates[1].text.as_ref(), "你");
    assert_eq!(page.candidates[1].input_range, 0..3);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    let view = session.view();
    assert_eq!((view.preedit, view.caret_byte), ("你hc", 5));
    assert_eq!(view.page.unwrap().candidates[0].input_range, 3..5);
    for remaining in ["你h", "你", "ni'"] {
        assert_eq!(
            session.process_key(KeyEvent::Backspace),
            KeyOutcome::Handled
        );
        assert_eq!(session.view().preedit, remaining);
    }
    type_code(&mut session, "hc");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );
    let (text, code) = session.take_personal_phrase().unwrap();
    assert_eq!((text.as_str(), code.as_str()), ("你好", "ni hao"));

    let mut personal = PersonalDictionary::default();
    assert!(personal.insert(&text, &code).unwrap());
    let mut session = engine
        .with_personal_dictionary(personal)
        .unwrap()
        .new_session();
    type_code(&mut session, "nihc");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].match_kind, MatchKind::Exact);
    assert_eq!(page.candidates[0].code.as_ref(), "ni hao");
    assert_eq!(page.candidates[0].input_range, 0..4);
}
