use axrime_core::{
    Engine, KeyEvent, KeyOutcome, PersonalDictionary, PinyinDictionary, PinyinLayout, Session,
};

const PHONETIC: &str = "---
name: input_schemes
version: \"1\"
...
你\tni\t100
好\thao\t90
你好\tni hao\t200
行\txing\t80
昂\tang\t60
居\tju\t80
决\tjue\t85
登\tdeng\t70
扽\tden\t50
嗲\tdia\t55
恁\tnen\t50
娘\tniang\t70
";

fn phonetic(layout: PinyinLayout) -> Engine {
    Engine::new_pinyin(PinyinDictionary::parse(PHONETIC).unwrap(), 5)
        .unwrap()
        .with_pinyin_layout(layout)
}

fn type_keys(session: &mut Session, keys: &str) {
    for key in keys.chars() {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Handled
        );
    }
}

fn assert_spelling(engine: &Engine, keys: &str, text: &str, code: &str) {
    let mut session = engine.new_session();
    type_keys(&mut session, keys);
    let view = session.view();
    assert_eq!(view.preedit, keys);
    let candidate = &view.page.unwrap().candidates[0];
    assert_eq!(candidate.text.as_ref(), text, "{keys}");
    assert_eq!(candidate.code.as_ref(), code, "{keys}");
    assert_eq!(candidate.input_range, 0..keys.len(), "{keys}");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit(text.into())
    );
}

#[test]
fn personal_words_complete_the_last_syllable_in_double_pinyin_and_zhuyin() {
    for (layout, input) in [
        (PinyinLayout::Flypy, "nih"),
        (PinyinLayout::Ziranma, "nih"),
        (PinyinLayout::Microsoft, "nih"),
        (PinyinLayout::Sogou, "nih"),
        (PinyinLayout::Abc, "nih"),
        (PinyinLayout::Xiaolang, "nih"),
        (PinyinLayout::Shoudao, "nih"),
        (PinyinLayout::Jiajia, "nih"),
        (PinyinLayout::Ziguang, "nih"),
        (PinyinLayout::Zhuyin, "su3c"),
    ] {
        let mut personal = PersonalDictionary::default();
        personal.insert("拟好", "ni hao").unwrap();
        let mut session = phonetic(layout)
            .with_personal_dictionary(personal)
            .unwrap()
            .new_session();
        type_keys(&mut session, input);
        let view = session.view();
        if layout == PinyinLayout::Zhuyin {
            assert_eq!(view.preedit, "ㄋㄧˇㄏ");
        } else {
            assert_eq!(view.preedit, input);
        }
        let page = view.page.unwrap();
        assert_eq!(page.candidates[0].text.as_ref(), "你", "{layout:?}");
        let completed = &page.candidates[1];
        assert_eq!(completed.text.as_ref(), "拟好", "{layout:?}");
        assert_eq!(completed.code.as_ref(), "ni hao");
        assert_eq!(completed.input_range, 0..input.len());
        assert!(
            page.candidates
                .iter()
                .any(|word| word.text.as_ref() == "你好")
        );
        assert_eq!(
            session.process_key(KeyEvent::SelectCandidate(1)),
            KeyOutcome::Commit("拟好".into())
        );
        assert!(session.view().preedit.is_empty());
    }
}

#[test]
fn nine_layouts_share_phonetic_words_and_preserve_raw_coverage() {
    for (layout, hello, ang) in [
        (PinyinLayout::Flypy, "nihc", "ah"),
        (PinyinLayout::Ziranma, "nihk", "ah"),
        (PinyinLayout::Microsoft, "nihk", "oh"),
        (PinyinLayout::Sogou, "nihk", "oh"),
        (PinyinLayout::Abc, "nihk", "oh"),
        (PinyinLayout::Xiaolang, "nihs", "ah"),
        (PinyinLayout::Shoudao, "nihd", "ay"),
        (PinyinLayout::Jiajia, "nihd", "ag"),
        (PinyinLayout::Ziguang, "nihq", "os"),
    ] {
        let engine = phonetic(layout);
        assert_eq!(layout.as_str().parse(), Ok(layout));
        assert_spelling(&engine, hello, "你好", "ni hao");
        assert_spelling(&engine, ang, "昂", "ang");

        let mut session = engine.new_session();
        type_keys(&mut session, &hello[..hello.len() - 1]);
        assert!(
            session
                .view()
                .page
                .unwrap()
                .candidates
                .iter()
                .any(|candidate| candidate.text.as_ref() == "你好"
                    && candidate.input_range.end == hello.len() - 1)
        );
        type_keys(&mut session, &hello[hello.len() - 1..]);
        let part = session
            .view()
            .page
            .unwrap()
            .candidates
            .iter()
            .position(|candidate| candidate.text.as_ref() == "你")
            .unwrap();
        assert_eq!(
            session.process_key(KeyEvent::SelectCandidate(part)),
            KeyOutcome::Handled
        );
        assert_eq!(session.view().preedit, format!("你{}", &hello[2..]));
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit("你好".into())
        );
    }
}

#[test]
fn semicolon_is_a_final_only_after_a_compatible_initial() {
    for layout in [
        PinyinLayout::Microsoft,
        PinyinLayout::Sogou,
        PinyinLayout::Ziguang,
    ] {
        let engine = phonetic(layout);
        assert_spelling(&engine, "x;", "行", "xing");
        let mut session = engine.new_session();
        type_keys(&mut session, "x");
        assert!(session.accepts_char(';'));
        assert!(!session.accepts_punctuation(';'));
        type_keys(&mut session, ";");
        assert_eq!(
            session.process_key(KeyEvent::Backspace),
            KeyOutcome::Handled
        );
        assert_eq!(session.view().preedit, "x");
        session.reset();
        type_keys(&mut session, "ni");
        assert!(session.accepts_punctuation(';'));
        assert_eq!(
            session.process_key(KeyEvent::Char(';')),
            KeyOutcome::Commit("你；".into())
        );
    }
}

#[test]
fn layouts_keep_distinct_umlaut_aliases_and_shared_keys() {
    assert_spelling(&phonetic(PinyinLayout::Microsoft), "jy", "居", "ju");
    assert_spelling(&phonetic(PinyinLayout::Microsoft), "jv", "决", "jue");
    assert_spelling(&phonetic(PinyinLayout::Xiaolang), "jx", "居", "ju");
    let mut session = phonetic(PinyinLayout::Xiaolang).new_session();
    type_keys(&mut session, "nm");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "娘");
    assert_eq!(page.candidates[1].text.as_ref(), "恁");
}

const WUBI: &str = "---
name: shape_test
version: \"1\"
...
開發\tgant\t100
一\tggll\t90
你\tni\t80
擬\tni\t70
例\tnih\t60
擬長\tnihao\t1000
";

#[test]
fn wubi_mixed_input_orders_exact_phonetic_and_completion_without_cross_learning() {
    use std::sync::Arc;

    use axrime_core::{LearnedFrequencies, MatchKind, TableDictionary};

    let engine = phonetic(PinyinLayout::Full).with_wubi(TableDictionary::parse(WUBI).unwrap());
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::new(LearnedFrequencies::default())));
    type_keys(&mut session, "ni");
    let page = session.view().page.unwrap();
    let first = &page.candidates[0];
    assert_eq!(first.text.as_ref(), "你");
    assert_eq!(first.match_kind, MatchKind::ShapeExact);
    assert_eq!(page.candidates[1].text.as_ref(), "擬");
    assert_eq!(
        page.candidates.last().unwrap().match_kind,
        MatchKind::ShapeCompletion
    );
    assert_eq!(
        page.candidates
            .iter()
            .filter(|candidate| candidate.text.as_ref() == "你")
            .count(),
        1
    );
    assert!(session.selected_dictionary_candidate().is_none());
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你".into())
    );
    assert!(session.take_selected_candidates().is_empty());

    type_keys(&mut session, "gant");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("開發".into())
    );
    type_keys(&mut session, "nihao");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "你好");
    assert!(page.candidates.iter().all(|candidate| !matches!(
        candidate.match_kind,
        MatchKind::ShapeExact | MatchKind::ShapeCompletion
    )));
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );
    assert_eq!(
        session.take_selected_candidates()[0].code.as_ref(),
        "ni hao"
    );
}

#[test]
fn trigger_auxiliary_filters_before_paging_and_keeps_normal_spelling_keys() {
    use axrime_core::{AuxiliaryCodes, TableDictionary};

    let source = format!("{PHONETIC}開發\tkai fa\t100\n開法\tkai fa\t90\n開篇\tkai fa\t80\n");
    let dictionary = PinyinDictionary::parse(&source).unwrap();
    let table =
        TableDictionary::parse("---\nname: aux_test\nversion: \"1\"\n...\n開篇\thz\t10\n").unwrap();
    let engine = Engine::new_pinyin(dictionary, 2)
        .unwrap()
        .with_auxiliary_codes(AuxiliaryCodes::new(&table));
    let mut session = engine.new_session();
    type_keys(&mut session, "kaifa");
    assert_ne!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "開篇"
    );
    type_keys(&mut session, ";hz");
    let view = session.view();
    assert_eq!(view.preedit, "kaifa;hz");
    assert_eq!(view.caret_byte, 8);
    assert_eq!(view.page.unwrap().candidates.len(), 1);
    assert_eq!(view.page.unwrap().candidates[0].input_range, 0..5);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("開篇".into())
    );

    type_keys(&mut session, "kaifa;zz");
    assert!(session.view().page.is_none());
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "kaifa;");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "開發"
    );
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "kaifa");
    type_keys(&mut session, ";");
    assert_eq!(session.process_key(KeyEvent::Escape), KeyOutcome::Handled);
    assert_eq!(session.view().preedit, "kaifa");

    let engine = engine.with_pinyin_layout(PinyinLayout::Microsoft);
    assert_spelling(&engine, "x;", "行", "xing");
    let mut session = engine.new_session();
    type_keys(&mut session, "nihk;");
    assert_eq!(session.view().preedit, "nihk;");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );
}

#[test]
fn daqian_tones_preedit_selection_and_paging() {
    use axrime_core::ZhuyinTones;

    let dictionary = format!("{PHONETIC}媽\tma\t300\n麻\tma\t200\n馬\tma\t150\n骂\tma\t100\n");
    let engine = Engine::new_pinyin(PinyinDictionary::parse(&dictionary).unwrap(), 2)
        .unwrap()
        .with_pinyin_layout(PinyinLayout::Zhuyin)
        .with_zhuyin_tones(ZhuyinTones::parse("媽\tma1\n麻\tma2\n馬\tma3\n骂\tma4\n").unwrap());
    assert!(ZhuyinTones::parse("馬\tma9").is_err());
    let mut session = engine.new_session();
    type_keys(&mut session, "a8");
    assert_eq!(session.view().preedit, "ㄇㄚ");
    let page = session.view().page.unwrap();
    assert!(!page.uses_number_keys());
    assert_eq!(page.candidates[0].text.as_ref(), "媽");
    type_keys(&mut session, "3");
    let view = session.view();
    assert_eq!(view.preedit, "ㄇㄚˇ");
    assert_eq!(view.caret_byte, "ㄇㄚˇ".len());
    let top = &view.page.unwrap().candidates[0];
    assert_eq!(top.text.as_ref(), "馬");
    assert_eq!(top.input_range, 0..3);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(session.view().page.unwrap().number, 1);
    assert_eq!(session.process_key(KeyEvent::PageUp), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("馬".into())
    );

    type_keys(&mut session, "a8");
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(session.view().preedit, "ㄇㄚˉ");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("媽".into())
    );

    type_keys(&mut session, "su3cl3");
    assert_eq!(session.view().preedit, "ㄋㄧˇㄏㄠˇ");
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 0..6);
    assert_eq!(
        session.process_key(KeyEvent::SelectCandidate(1)),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你ㄏㄠˇ");
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 3..6);
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("你好".into())
    );

    for (keys, preedit, text) in [
        ("1", "ㄅ", "ㄅ"),
        ("fu,", "ㄑㄧㄝ", "ㄑㄧㄝ"),
        ("vm,", "ㄒㄩㄝ", "ㄒㄩㄝ"),
        ("8;", "ㄚㄤ", "ㄚㄤ"),
        ("-", "ㄦ", "ㄦ"),
    ] {
        type_keys(&mut session, keys);
        assert_eq!(session.view().preedit, preedit);
        assert_eq!(session.commit_preedit(), KeyOutcome::Commit(text.into()));
    }
}

#[test]
fn direct_auxiliary_uses_syllables_from_both_word_lists() {
    use axrime_core::{AuxiliaryCodes, TableDictionary};

    let system = PinyinDictionary::parse("name: system\nversion: 1\n...\n我\two\t50\n").unwrap();
    let table = TableDictionary::parse("name: auxiliary\nversion: 1\n...\n拟\trf\n").unwrap();
    let mut personal = PersonalDictionary::default();
    personal.insert("拟", "ni").unwrap();
    let engine = Engine::new_pinyin(system, 5)
        .unwrap()
        .with_pinyin_layout(PinyinLayout::Flypy)
        .with_personal_dictionary(personal)
        .unwrap()
        .with_direct_auxiliary_codes(AuxiliaryCodes::new(&table));
    assert_spelling(&engine, "nirf/wo", "拟我", "ni wo");
}

#[test]
fn direct_auxiliary_checks_characters_in_phrases_and_sentences() {
    use axrime_core::{AuxiliaryCodes, MatchKind, TableDictionary};

    let dictionary = format!(
        "{PHONETIC}妮\tni\t180\n妮好\tni hao\t400\n妮你好\tni ni hao\t500\n你妮\tni ni\t200\n你让\tni rang\t250\n你让崔\tni rang cui\t1000\n"
    );
    let table = TableDictionary::parse(
        "---\nname: direct_aux\nversion: \"1\"\n...\n你\trf\n妮\tnx\n好\tvb\n",
    )
    .unwrap();
    let engine = Engine::new_pinyin(PinyinDictionary::parse(&dictionary).unwrap(), 5)
        .unwrap()
        .with_pinyin_layout(PinyinLayout::Flypy)
        .with_direct_auxiliary_codes(AuxiliaryCodes::new(&table));
    assert_spelling(&engine, "nihc", "妮好", "ni hao");
    assert_spelling(&engine, "nirhc", "你好", "ni hao");
    assert_spelling(&engine, "ninhcv", "妮好", "ni hao");
    assert_spelling(&engine, "nirf/hc", "你好", "ni hao");
    assert_spelling(&engine, "nirf/hcv", "你好", "ni hao");
    let mut collision = engine.new_session();
    type_keys(&mut collision, "nirhcv");
    let page = collision.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "你让崔");
    assert_eq!(page.candidates[1].text.as_ref(), "你好");
    assert_eq!(page.candidates[1].input_range, 0..6);
    let mut session = engine.new_session();
    type_keys(&mut session, "nirf/hcr");
    let page = session.view().page.unwrap();
    let index = page
        .candidates
        .iter()
        .position(|candidate| candidate.text.as_ref() == "你" && candidate.input_range == (0..5))
        .unwrap();
    assert_eq!(
        session.process_key(KeyEvent::SelectCandidate(index)),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你hcr");
    assert_eq!(
        session.view().page.unwrap().candidates[0].input_range.start,
        5
    );

    let mut session = engine.new_session();
    type_keys(&mut session, "nirf/nirf/");
    let view = session.view();
    assert!(view.page.unwrap().candidates.iter().any(|candidate| {
        candidate.text.as_ref() == "你你"
            && candidate.match_kind == MatchKind::Sentence
            && candidate.input_range == (0..10)
    }));
    assert!(
        !session
            .view()
            .page
            .unwrap()
            .candidates
            .iter()
            .any(|candidate| { candidate.text.contains('妮') })
    );
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "nirf/nirf");
}
