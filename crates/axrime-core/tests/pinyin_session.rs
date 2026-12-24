use axrime_core::{
    BigramModel, Engine, KeyEvent, KeyOutcome, LearnedFrequencies, MatchKind, PersonalDictionary,
    PinyinDictionary, Session,
};

const PINYIN: &str = include_str!("fixtures/mini_pinyin.dict.yaml");
const CORRECTION: &str = concat!(
    "name: correction\nversion: 1\n...\n",
    "中\tzhong\t80\n重\tzhong\t30\n你\tni\t50\n好\thao\t50\n",
);
const FUZZY: &str = concat!(
    "name: fuzzy\nversion: 1\n...\n",
    "我\two\t80\n无\twu\t20\n不知道\tbu zhi dao\t100\n",
);
const NAMES: &str = concat!(
    "name: names\nversion: 1\n...\n",
    "张\tzhang\t100\n章\tzhang\t50\n一\tyi\t100\n易\tyi\t50\n诺\tnuo\t100\n张一诺\tzhang yi nuo\t100\n",
);
const SHORTCUTS: &str = concat!(
    "name: shortcuts\nversion: 1\n...\n",
    "皮\tpi\t20\n批\tpi\t10\nπ\tpi\t1\n摄氏度\tshe shi du\t20\n你\tni\t20\n",
);
const EMOJI: &str = concat!(
    "name: emoji\nversion: 1\n...\n",
    "大小\tda xiao\t100\n大笑\tda xiao\t80\n打消\tda xiao\t60\n",
    "开心\tkai xin\t60\n开新\tkai xin\t50\n😊\tkai xin\t1\n",
    "大\tda\t100\n猫咪\tmao mi\t50\n",
);

fn new_session(source: &str) -> Session {
    let dictionary = PinyinDictionary::parse(source).unwrap();
    Engine::new_pinyin(dictionary, 5).unwrap().new_session()
}

#[test]
fn emoji_follow_the_full_keyword_without_replacing_the_first_choice() {
    let mut session = new_session(EMOJI);
    session.set_learning(Some(std::sync::Arc::default()));
    type_code(&mut session, "daxiao");
    let page = session.view().page.unwrap();
    let texts: Vec<_> = page
        .candidates
        .iter()
        .map(|item| item.text.as_ref())
        .collect();
    assert_eq!(texts, ["大小", "大笑", "🤣", "😂", "打消"]);
    assert_eq!(page.candidates[2].match_kind, MatchKind::Emoji);
    assert_eq!(page.candidates[2].input_range, 0..6);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("大小".into())
    );

    type_code(&mut session, "daxiao");
    assert_eq!(
        session.process_key(KeyEvent::Char('3')),
        KeyOutcome::Commit("🤣".into())
    );
    assert!(session.take_selected_candidates().is_empty());
    assert_eq!(session.view().preedit, "");

    type_code(&mut session, "kaixin");
    let page = session.view().page.unwrap();
    let texts: Vec<_> = page
        .candidates
        .iter()
        .map(|item| item.text.as_ref())
        .collect();
    assert_eq!(&texts[..4], ["开心", "😄", "开新", "😊"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("😄".into())
    );

    type_code(&mut session, "daxiao");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("daxiao".into())
    );
    session.set_sensitive(true);
    type_code(&mut session, "daxiao");
    assert!(
        session
            .view()
            .page
            .unwrap()
            .candidates
            .iter()
            .all(|item| item.match_kind != MatchKind::Emoji)
    );
}

#[test]
fn emoji_candidate_can_be_selected_on_the_next_page() {
    let dictionary = PinyinDictionary::parse(EMOJI).unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    type_code(&mut session, "daxiao");
    session.process_key(KeyEvent::PageDown);
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "🤣");
    assert_eq!(page.candidates[1].text.as_ref(), "😂");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("😂".into())
    );
}

#[test]
fn time_keyword_suggests_a_clock_after_the_word() {
    let mut session = new_session(concat!(
        "name: clock\nversion: 1\n...\n",
        "时间\tshi jian\t100\n事件\tshi jian\t80\n实践\tshi jian\t60\n",
    ));
    type_code(&mut session, "shijian");
    let view = session.view();
    assert_eq!(view.preedit, "shijian");
    let page = view.page.unwrap();
    let texts: Vec<_> = page
        .candidates
        .iter()
        .map(|candidate| candidate.text.as_ref())
        .collect();
    assert_eq!(texts, ["时间", "🕒", "事件", "实践"]);
    assert_eq!(page.candidates[1].match_kind, MatchKind::Emoji);
    assert_eq!(page.candidates[1].input_range, 0.."shijian".len());
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("🕒".into())
    );
    assert_eq!(session.view().preedit, "");
}

#[test]
fn utility_modes_keep_digits_as_input_and_commit_the_displayed_result() {
    let mut session = new_session(SHORTCUTS);
    session.set_learning(Some(std::sync::Arc::default()));
    for (code, key, expected) in [
        ("v123.45", KeyEvent::Space, "壹佰贰拾叁元肆角伍分"),
        (
            "v-100010001.05",
            KeyEvent::Space,
            "负壹亿零壹万零壹元零伍分",
        ),
        ("v0", KeyEvent::Space, "零元整"),
        ("v.05", KeyEvent::Space, "伍分"),
        ("v=0.1+0.2", KeyEvent::Space, "0.3"),
        ("v=(2+3)*4", KeyEvent::SelectCandidate(0), "20"),
        ("v=10%-3+12/3/2", KeyEvent::Space, "3"),
        ("u+03B2", KeyEvent::Space, "β"),
        ("u+1F600", KeyEvent::SelectCandidate(0), "😀"),
    ] {
        for ch in code.chars() {
            assert!(session.accepts_char(ch), "{code} {ch}");
            assert_eq!(session.process_key(KeyEvent::Char(ch)), KeyOutcome::Handled);
        }
        let view = session.view();
        assert_eq!(view.preedit, code);
        assert_eq!(view.caret_byte, code.len());
        let page = view.page.unwrap();
        assert!(!page.uses_number_keys());
        assert_eq!(page.candidates.len(), 1);
        assert_eq!(page.candidates[0].match_kind, MatchKind::Utility);
        assert_eq!(page.candidates[0].input_range, 0..code.len());
        assert_eq!(page.candidates[0].text.as_ref(), expected);
        assert_eq!(
            session.process_key(key),
            KeyOutcome::Commit(expected.into())
        );
        assert!(session.take_selected_candidates().is_empty());
        assert_eq!(session.view().preedit, "");
    }
}

#[test]
fn utility_input_can_be_edited_canceled_or_committed_verbatim() {
    let mut session = new_session(SHORTCUTS);
    for code in [
        "v1.234",
        "v10000000000000000",
        "v=2+",
        "v=1/0",
        "v=1%0",
        "v=(2+3",
        "v=79228162514264337593543950335+1",
        "u+110000",
        "u+D800",
        "u+0000",
    ] {
        type_code(&mut session, code);
        assert!(session.view().page.is_none(), "{code}");
        assert_eq!(
            session.process_key(KeyEvent::Enter),
            KeyOutcome::Commit(code.into())
        );
    }
    type_code(&mut session, "v=1/0");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    type_code(&mut session, "2");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "0.5"
    );
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("v=1/2".into())
    );

    type_code(&mut session, "u+");
    assert!(!session.accepts_char('g'));
    assert_eq!(
        session.process_key(KeyEvent::Char('g')),
        KeyOutcome::Unhandled
    );
    assert_eq!(session.process_key(KeyEvent::Escape), KeyOutcome::Handled);
    type_code(&mut session, "v=");
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    type_code(&mut session, "help");
    assert!(session.view().page.unwrap().uses_number_keys());
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "vsx");

    session.set_sensitive(true);
    type_code(&mut session, "v");
    assert!(!session.accepts_char('='));
    assert_eq!(
        session.process_key(KeyEvent::Char('=')),
        KeyOutcome::Unhandled
    );
}

#[test]
fn symbol_shortcuts_preserve_the_first_dictionary_match_and_skip_learning() {
    let mut session = new_session(SHORTCUTS);
    session.set_learning(Some(std::sync::Arc::default()));

    type_code(&mut session, "pi");
    let page = session.view().page.unwrap();
    let texts: Vec<_> = page
        .candidates
        .iter()
        .map(|item| item.text.as_ref())
        .collect();
    assert_eq!(texts, ["皮", "π", "Π", "批"]);
    assert_eq!(page.candidates[1].match_kind, MatchKind::Shortcut);
    assert_eq!(page.candidates[1].input_range, 0..2);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("π".into())
    );
    assert!(session.take_selected_candidates().is_empty());
    assert_eq!(session.view().preedit, "");

    for (code, key, expected) in [
        ("beta", KeyEvent::Space, "β"),
        ("beta", KeyEvent::Char('2'), "Β"),
        ("gamma", KeyEvent::Char('2'), "Γ"),
        ("gamma", KeyEvent::Enter, "gamma"),
        ("sheshidu", KeyEvent::Space, "摄氏度"),
        ("sheshidu", KeyEvent::Char('2'), "℃"),
        ("sheshidu", KeyEvent::Char('3'), "°C"),
        ("celsius", KeyEvent::Space, "℃"),
        ("huashidu", KeyEvent::Space, "℉"),
        ("fahrenheit", KeyEvent::Char('2'), "°F"),
    ] {
        type_code(&mut session, code);
        assert_eq!(session.view().preedit, code);
        assert_eq!(
            session.process_key(key),
            KeyOutcome::Commit(expected.into())
        );
    }
}

#[test]
fn symbol_help_opens_groups_and_pages_without_committing_its_labels() {
    let mut session = new_session(SHORTCUTS);
    type_code(&mut session, "vhelp");
    let help = session.view().page.unwrap();
    assert_eq!(help.candidates[0].text.as_ref(), "vsx 数学");
    assert_eq!(help.candidates[1].text.as_ref(), "vdw 单位");
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(session.view().preedit, "vsx");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "±");
    assert_eq!(page.candidates[4].text.as_ref(), "≈");
    assert_eq!(
        session.process_key(KeyEvent::Char('=')),
        KeyOutcome::Handled
    );
    assert_eq!(
        session.view().page.unwrap().candidates[4].text.as_ref(),
        "∑"
    );
    assert_eq!(
        session.process_key(KeyEvent::Char('5')),
        KeyOutcome::Commit("∑".into())
    );
    assert!(session.view().page.is_none());

    type_code(&mut session, "vhelp");
    session.process_key(KeyEvent::PageDown);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "vxld");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("Β".into())
    );
    type_code(&mut session, "vhelp");
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("vhelp".into())
    );
    type_code(&mut session, "vhelp");
    assert_eq!(
        session.process_key(KeyEvent::Char(',')),
        KeyOutcome::Commit("vhelp，".into())
    );
    assert!(session.view().page.is_none());
}

#[test]
fn date_shortcut_can_be_paged_and_committed_from_the_visible_candidates() {
    let engine = Engine::new_pinyin(PinyinDictionary::parse(SHORTCUTS).unwrap(), 2).unwrap();
    let mut session = engine.new_session();
    session.set_learning(Some(std::sync::Arc::default()));

    type_code(&mut session, "rq");
    assert_eq!(session.view().preedit, "rq");
    let page = session.view().page.unwrap();
    let date = page.candidates[0].text.to_string();
    assert_eq!(date.len(), 10);
    assert_eq!(page.candidates[1].text.as_ref(), date.replace('-', "/"));
    assert_eq!(
        session.process_key(KeyEvent::Char('=')),
        KeyOutcome::Handled
    );
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        date.replace('-', ".")
    );
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit(date.replace('-', ""))
    );
    assert!(session.take_selected_candidates().is_empty());

    type_code(&mut session, "nirq");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "你");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你rq");
    assert_eq!(
        session.view().page.unwrap().candidates[0].match_kind,
        MatchKind::Literal
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你rq".into())
    );
}

#[test]
fn learning_uses_completed_dictionary_selections_and_preserves_visible_pages() {
    use std::sync::Arc;

    let source = concat!(
        "name: learning\nversion: 1\n...\n",
        "实际\tshi ji\t100\n试剂\tshi ji\t40\n世纪\tshi ji\t30\n",
        "你\tni\t30\n好\thao\t30\n中\tzhong\t30\n",
    );
    let engine = Engine::new_pinyin(PinyinDictionary::parse(source).unwrap(), 2).unwrap();
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::default()));
    type_code(&mut session, "shiji");
    assert_eq!(session.view().preedit, "shiji");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "实际"
    );
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("世纪".into())
    );
    let mut frequencies = LearnedFrequencies::default();
    frequencies.record(&session.take_selected_candidates());
    assert!(session.take_selected_candidates().is_empty());
    assert_eq!(frequencies.count("世纪", "shi ji"), 1);

    let mut restarted = engine.new_session();
    type_code(&mut restarted, "shiji");
    let backup = frequencies.to_yaml().unwrap();
    let restored = LearnedFrequencies::parse(&backup).unwrap();
    restarted.set_learning(Some(Arc::new(restored)));
    assert_eq!(
        restarted.view().page.unwrap().candidates[0].text.as_ref(),
        "实际"
    );
    restarted.process_key(KeyEvent::Escape);
    assert!(restarted.take_selected_candidates().is_empty());
    type_code(&mut restarted, "shiji");
    assert_eq!(
        restarted.view().page.unwrap().candidates[0].text.as_ref(),
        "世纪"
    );

    restarted.set_sensitive(true);
    assert_eq!(restarted.view().preedit, "");
    type_code(&mut restarted, "shiji");
    assert_eq!(
        restarted.process_key(KeyEvent::Space),
        KeyOutcome::Commit("实际".into())
    );
    assert!(restarted.take_selected_candidates().is_empty());
    restarted.set_sensitive(false);

    type_code(&mut restarted, "zhogn");
    assert_eq!(
        restarted.process_key(KeyEvent::Space),
        KeyOutcome::Commit("中".into())
    );
    assert!(restarted.take_selected_candidates().is_empty());

    type_code(&mut restarted, "nihao");
    let page = restarted.view().page.unwrap();
    let partial = page
        .candidates
        .iter()
        .position(|candidate| candidate.text.as_ref() == "你")
        .unwrap();
    let partial_key = KeyEvent::Char(char::from_digit(partial as u32 + 1, 10).unwrap());
    assert_eq!(restarted.process_key(partial_key), KeyOutcome::Handled);
    assert!(restarted.take_selected_candidates().is_empty());
    assert_eq!(
        restarted.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("你hao".into())
    );
    assert!(restarted.take_selected_candidates().is_empty());
    type_code(&mut restarted, "nihao");
    assert_eq!(restarted.process_key(partial_key), KeyOutcome::Handled);
    assert_eq!(
        restarted.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );
    frequencies.record(&restarted.take_selected_candidates());
    assert_eq!(frequencies.count("你", "ni"), 1);
    assert_eq!(frequencies.count("好", "hao"), 1);
}

#[test]
fn learns_a_name_after_one_segmented_commit() {
    use std::sync::Arc;

    let engine = Engine::new_pinyin(PinyinDictionary::parse(NAMES).unwrap(), 2).unwrap();
    let mut session = engine.new_session();
    session.set_learning(Some(Arc::default()));
    fn select_segments(session: &mut Session) {
        type_code(session, "zhangyinuo");
        assert_eq!(
            session.view().page.unwrap().candidates[0].text.as_ref(),
            "张一诺"
        );
        for expected in ["章yinuo", "章易nuo"] {
            session.process_key(KeyEvent::PageDown);
            assert_eq!(
                session.process_key(KeyEvent::Char('1')),
                KeyOutcome::Handled
            );
            assert_eq!(session.view().preedit, expected);
            assert!(session.take_selected_candidates().is_empty());
            assert!(session.take_personal_phrase().is_none());
        }
    }

    for (enabled, sensitive) in [(false, false), (true, true)] {
        let mut private = engine.new_session();
        private.set_learning(enabled.then(Arc::default));
        private.set_sensitive(sensitive);
        select_segments(&mut private);
        assert_eq!(
            private.process_key(KeyEvent::Space),
            KeyOutcome::Commit("章易诺".into())
        );
        assert!(private.take_selected_candidates().is_empty());
        assert!(private.take_personal_phrase().is_none());
    }

    select_segments(&mut session);
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("章易nuo".into())
    );
    assert!(session.take_personal_phrase().is_none());
    select_segments(&mut session);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("章易诺".into())
    );
    assert_eq!(session.take_selected_candidates().len(), 3);
    let (text, code) = session.take_personal_phrase().unwrap();
    assert_eq!((text.as_str(), code.as_str()), ("章易诺", "zhang yi nuo"));
    assert!(session.take_personal_phrase().is_none());
    let mut personal = PersonalDictionary::default();
    assert!(personal.insert(&text, &code).unwrap());
    let restored = PersonalDictionary::parse(&personal.to_yaml().unwrap()).unwrap();
    let engine = engine.with_personal_dictionary(restored).unwrap();
    let mut restarted = engine.new_session();
    restarted.set_learning(Some(Arc::default()));
    for spelling in ["zhangyinuo", "zhang'yi'nuo"] {
        type_code(&mut restarted, spelling);
        let candidates = restarted.view().page.unwrap().candidates;
        assert_eq!(candidates[0].text.as_ref(), "章易诺");
        assert_eq!(candidates[0].input_range, 0..spelling.len());
        assert_eq!(candidates[1].text.as_ref(), "张一诺");
        assert_eq!(
            restarted.process_key(KeyEvent::Space),
            KeyOutcome::Commit("章易诺".into())
        );
        let selected = restarted.take_selected_candidates();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].code.as_ref(), "zhang yi nuo");
        assert!(restarted.take_personal_phrase().is_none());
    }

    type_code(&mut restarted, "zhangy'inuo");
    assert!(
        restarted
            .view()
            .page
            .unwrap()
            .candidates
            .iter()
            .all(|c| c.match_kind != MatchKind::Exact || c.text.as_ref() != "章易诺")
    );
    restarted.reset();
    restarted.set_learning(None);
    type_code(&mut restarted, "zhangyinuo");
    assert_eq!(
        restarted.process_key(KeyEvent::Space),
        KeyOutcome::Commit("章易诺".into())
    );
    assert!(restarted.take_selected_candidates().is_empty());
    assert!(restarted.take_personal_phrase().is_none());
}

#[test]
fn deleting_a_candidate_refreshes_the_unconfirmed_suffix() {
    use std::sync::Arc;

    let mut session = new_session(PINYIN);
    let mut personal = PersonalDictionary::default();
    personal.insert("妮", "ni").unwrap();
    personal.insert("浩", "hao").unwrap();
    session.set_personal_dictionary(PinyinDictionary::from_personal(&personal).map(Arc::new));

    type_code(&mut session, "nihao");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你hao");
    let selected = session.selected_dictionary_candidate().unwrap();
    assert_eq!(selected.text.as_ref(), "浩");
    assert_eq!(selected.input_range, 2..5);
    assert!(personal.remove(&selected.text, &selected.code));
    session.refresh_user_candidates(
        PinyinDictionary::from_personal(&personal).map(Arc::new),
        None,
    );
    assert_eq!(session.view().preedit, "你hao");
    assert_eq!(session.view().caret_byte, 6);
    assert_eq!(
        session
            .selected_dictionary_candidate()
            .unwrap()
            .text
            .as_ref(),
        "好"
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );

    session.set_sensitive(true);
    type_code(&mut session, "ni");
    assert!(session.selected_dictionary_candidate().is_none());
}

fn type_code(session: &mut Session, code: &str) {
    for key in code.chars() {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Handled
        );
    }
}

fn codes(session: &Session) -> Vec<&str> {
    session
        .view()
        .page
        .expect("pinyin candidates")
        .candidates
        .iter()
        .map(|candidate| candidate.code.as_ref())
        .collect()
}

#[test]
fn personal_pinyin_matches_are_selectable_without_removing_system_words() {
    let dictionary = PersonalDictionary::parse(
        "version: 1\nentries:\n- {text: 星河, code: xing he}\n- {text: 你好, code: ni hao}\n",
    )
    .unwrap();
    let mut session = Engine::new_pinyin(PinyinDictionary::parse(PINYIN).unwrap(), 5)
        .unwrap()
        .with_personal_dictionary(dictionary)
        .unwrap()
        .new_session();
    type_code(&mut session, "xinghe");
    let view = session.view();
    assert_eq!(view.preedit, "xinghe");
    assert_eq!(view.caret_byte, 6);
    let candidates = view.page.unwrap().candidates;
    assert_eq!(candidates[0].text.as_ref(), "星河");
    assert_eq!(candidates[0].input_range, 0..6);
    assert_eq!(candidates[1].text.as_ref(), "西");
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("星河".into())
    );
    assert!(session.view().preedit.is_empty());

    type_code(&mut session, "nihao");
    assert_eq!(
        session
            .view()
            .page
            .unwrap()
            .candidates
            .iter()
            .filter(|candidate| candidate.text.as_ref() == "你好")
            .count(),
        1
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好".into())
    );
}

#[test]
fn personal_names_match_full_pinyin_and_initials() {
    let system = concat!(
        "name: names\nversion: 1\n...\n",
        "只剩下\tzhi sheng xia\t100\n注释新\tzhu shi xin\t50\n",
        "是\tshi\t20\n心\txin\t20\n朱\tzhu\t20\n",
    );
    let personal =
        PersonalDictionary::parse("version: 1\nentries:\n- {text: 朱时新, code: zhu shi xin}\n")
            .unwrap();
    let mut session = Engine::new_pinyin(PinyinDictionary::parse(system).unwrap(), 1)
        .unwrap()
        .with_personal_dictionary(personal)
        .unwrap()
        .new_session();

    for input in ["zhushixin", "zsx", "zhsx", "zhushx", "zshixin", "z's'x"] {
        type_code(&mut session, input);
        let view = session.view();
        assert_eq!(view.preedit, input);
        assert_eq!(view.caret_byte, input.len());
        let candidate = &view.page.unwrap().candidates[0];
        assert_eq!(candidate.text.as_ref(), "朱时新", "{input}");
        assert_eq!(candidate.code.as_ref(), "zhu shi xin");
        assert_eq!(candidate.input_range, 0..input.len());
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit("朱时新".into())
        );
        assert!(session.view().preedit.is_empty());
    }

    type_code(&mut session, "zsx");
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("只剩下".into())
    );
    type_code(&mut session, "zhu");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("朱".into())
    );
}

#[test]
fn personal_words_participate_in_correction_segmentation_and_mixed_sentences() {
    let system = "name: shared\nversion: 1\n...\n我\two\t100\n欧\tou\t90\n";
    let mut personal = PersonalDictionary::default();
    personal.insert("章易若", "zhang yi ruo").unwrap();
    let engine = Engine::new_pinyin(PinyinDictionary::parse(system).unwrap(), 1)
        .unwrap()
        .with_mixed_input()
        .with_personal_dictionary(personal)
        .unwrap();
    let mut session = engine.new_session();

    for (input, text, kind) in [
        ("zhagnyiruo", "章易若", MatchKind::Correction),
        ("zhangyiruo'", "章易若", MatchKind::Exact),
        ("wozhangyiruo", "我章易若", MatchKind::Sentence),
        ("zhangyiruowo", "章易若我", MatchKind::Sentence),
        ("zhangyiruo'python'", "章易若 Python", MatchKind::Sentence),
        ("python'zhangyiruo", "Python 章易若", MatchKind::Sentence),
    ] {
        type_code(&mut session, input);
        let view = session.view();
        assert_eq!(view.preedit, input);
        let first = &view.page.unwrap().candidates[0];
        assert_eq!(first.text.as_ref(), text, "{input}");
        assert_eq!(first.input_range, 0..input.len());
        assert_eq!(first.match_kind, kind);
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(text.into())
        );
    }

    type_code(&mut session, "zhangyiruo'ou");
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let part = &session.view().page.unwrap().candidates[0];
    assert_eq!(part.text.as_ref(), "章易若");
    assert_eq!(part.code.as_ref(), "zhang yi ruo");
    assert_eq!(part.input_range, 0..11);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    let view = session.view();
    assert_eq!(view.preedit, "章易若ou");
    assert_eq!(view.caret_byte, "章易若ou".len());
    assert_eq!(view.page.unwrap().candidates[0].input_range, 11..13);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("章易若欧".into())
    );
}

#[test]
fn reloading_the_engine_updates_english_and_personal_syllable_ids_between_compositions() {
    use axrime_core::EnglishDictionary;
    use std::sync::Arc;

    let make_engine = |entries: &str, english: &str| {
        let dictionary =
            PinyinDictionary::parse(&format!("name: reload\nversion: 1\n...\n{entries}")).unwrap();
        let source = format!("name: reload_en\nversion: 1\n...\n{english}\tdictionary\t100\n");
        let english =
            EnglishDictionary::parse_tables(&[("reload_en.dict.yaml", source.as_str())]).unwrap();
        Engine::new_pinyin(dictionary, 5)
            .unwrap()
            .with_english_dictionary(english)
    };
    let first = make_engine("谁\tshui\t100\n", "Old dictionary");
    let updated = make_engine("我\two\t100\n中\tzhong\t100\n", "New dictionary");
    let mut personal = PersonalDictionary::default();
    personal.insert("钟", "zhong").unwrap();
    let mut session = first.new_session();
    session.set_personal_dictionary(PinyinDictionary::from_personal(&personal).map(Arc::new));

    type_code(&mut session, "dictionary");
    session.set_dictionary_from(&updated);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("Old dictionary".into())
    );
    session.set_dictionary_from(&updated);
    type_code(&mut session, "dictionary");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("New dictionary".into())
    );
    type_code(&mut session, "wozhong");
    let candidates = session.view().page.unwrap().candidates;
    let index = candidates
        .iter()
        .position(|word| word.text.as_ref() == "我钟")
        .unwrap();
    assert_eq!(
        session.process_key(KeyEvent::SelectCandidate(index)),
        KeyOutcome::Commit("我钟".into())
    );
}

#[test]
fn personal_single_syllable_words_appear_in_full_pinyin_completion() {
    let system = "name: syllable\nversion: 1\n...\n中\tzhong\t100\n";
    let mut personal = PersonalDictionary::default();
    personal.insert("钟", "zhong").unwrap();
    let mut session = Engine::new_pinyin(PinyinDictionary::parse(system).unwrap(), 5)
        .unwrap()
        .with_personal_dictionary(personal)
        .unwrap()
        .new_session();
    type_code(&mut session, "zho");
    let view = session.view();
    assert_eq!(view.preedit, "zho");
    let page = view.page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "钟");
    assert_eq!(page.candidates[0].code.as_ref(), "zhong");
    assert_eq!(page.candidates[0].input_range, 0..3);
    assert_eq!(page.candidates[1].text.as_ref(), "中");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("钟".into())
    );
}

#[test]
fn personal_dictionary_accepts_large_vocabularies_and_long_phrases() {
    use std::fmt::Write;

    let mut source = String::from("version: 1\nentries:\n");
    for index in 0..1_001 {
        writeln!(&mut source, "- {{text: 自定义词{index}, code: ci}}").unwrap();
    }
    let phrase = "星".repeat(61);
    let code = ["ni"; 33].join(" ");
    writeln!(&mut source, "- {{text: {phrase}, code: {code}}}").unwrap();
    let personal = PersonalDictionary::parse(&source).unwrap();
    let mut session = Engine::new_pinyin(PinyinDictionary::parse(PINYIN).unwrap(), 5)
        .unwrap()
        .with_personal_dictionary(personal)
        .unwrap()
        .new_session();
    let input = code.replace(' ', "");
    type_code(&mut session, &input);
    let view = session.view();
    assert_eq!(view.preedit, input);
    let candidate = &view.page.unwrap().candidates[0];
    assert_eq!(candidate.text.as_ref(), phrase);
    assert_eq!(candidate.input_range, 0..input.len());
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit(phrase)
    );
}

#[test]
fn mixed_pinyin_commits_a_full_sentence_and_preserves_pure_pinyin_pages() {
    let source = concat!(
        "name: mixed\nversion: 1\n...\n",
        "我用\two yong\t50\n分析\tfen xi\t40\n数据\tshu ju\t30\n工具\tgong ju\t30\n",
        "你\tni\t30\n你好\tni hao\t50\n拟好\tni hao\t20\n",
        "马\tma\t100\n刺\tci\t50\n迷\tmi\t50\n",
    );
    let engine = Engine::new_pinyin(PinyinDictionary::parse(source).unwrap(), 1).unwrap();
    let mut baseline = engine.new_session();
    let mut session = engine.with_mixed_input().new_session();
    for key in "nihao"
        .chars()
        .map(KeyEvent::Char)
        .chain([KeyEvent::PageDown])
    {
        assert_eq!(session.process_key(key), baseline.process_key(key));
        let view = session.view();
        let expected = baseline.view();
        assert_eq!(view.preedit, expected.preedit);
        assert_eq!(
            view.page.map(|page| page.candidates),
            expected.page.map(|page| page.candidates)
        );
    }
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        baseline.process_key(KeyEvent::Char('1'))
    );

    for (code, text) in [
        ("python", "Python"),
        ("hello", "hello"),
        ("woyongpythonfenxishuju", "我用 Python 分析数据"),
        ("wo'yong'python'fenxi'shuju", "我用 Python 分析数据"),
        ("woyong'foobar'fenxishuju", "我用 foobar 分析数据"),
        ("woyong'foobartest'", "我用 foobartest"),
    ] {
        type_code(&mut session, code);
        let view = session.view();
        assert_eq!(view.preedit, code);
        let candidate = &view.page.unwrap().candidates[0];
        assert_eq!(candidate.input_range, 0..code.len(), "{code}");
        assert_eq!(candidate.match_kind, MatchKind::Sentence);
        assert_eq!(candidate.text.as_ref(), text);
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(text.into())
        );
        assert!(session.view().preedit.is_empty());
    }
}

#[test]
fn independent_english_tables_share_the_full_pinyin_menu() {
    use axrime_core::EnglishDictionary;

    let chinese = PinyinDictionary::parse(concat!(
        "name: cn\nversion: 1\n...\n",
        "马\tma\t10\n刺\tci\t10\n迷\tmi\t10\n你\tni\t10\n马刺迷你\tma ci mi ni\t10\n",
        "你好\tni hao\t30\n我用\two yong\t20\n工具\tgong ju\t20\n",
    ))
    .unwrap();
    let english = EnglishDictionary::parse_tables(&[
        ("english.dict.yaml", "name: en\nversion: 1\nimport_tables: [terms/base, terms/extra]\n...\n"),
        ("terms/base.dict.yaml", "name: base\nversion: 1\n...\nNotebook\tNoteBook\n"),
        ("terms/extra.dict.yaml", "name: extra\nversion: 1\n...\nMac mini\tMacmini\nMac mini Pro\tMacminiPro\nNǐ hǎo\tNihao\nKubernetes\tK8s\n"),
    ]).unwrap();
    let mut session = Engine::new_pinyin(chinese, 1)
        .unwrap()
        .with_english_dictionary(english)
        .new_session();
    session.set_learning(Some(std::sync::Arc::default()));
    type_code(&mut session, "macmini");
    let view = session.view();
    assert_eq!(view.preedit, "macmini");
    let page = view.page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "Mac mini");
    assert_eq!(page.candidates[0].match_kind, MatchKind::EnglishExact);
    assert_eq!(page.candidates[0].input_range, 0..7);
    session.process_key(KeyEvent::PageDown);
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "Mac mini Pro"
    );
    session.process_key(KeyEvent::PageUp);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("Mac mini".into())
    );
    assert!(session.take_selected_candidates().is_empty());

    type_code(&mut session, "nihao");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "你好"
    );
    session.process_key(KeyEvent::PageDown);
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "Nǐ hǎo"
    );
    session.process_key(KeyEvent::Escape);
    for (code, text) in [
        ("macmin", "Mac mini"),
        ("notebook", "Notebook"),
        ("woyong'macmini'gongju", "我用 Mac mini 工具"),
    ] {
        type_code(&mut session, code);
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(text.into())
        );
    }
}

#[test]
fn keeps_ambiguous_paths_and_honors_an_explicit_separator() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "xian");
    assert_eq!(codes(&session), ["xian", "xi an", "xi"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("西安".into())
    );
    assert!(session.view().page.is_none());

    type_code(&mut session, "xi'an");
    let view = session.view();
    assert_eq!(view.preedit, "xi'an");
    assert_eq!(view.caret_byte, 5);
    let candidates = view.page.unwrap().candidates;
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].code.as_ref(), "xi an");
    assert_eq!(candidates[0].input_range, 0..5);
    assert_eq!(candidates[0].match_kind, MatchKind::Exact);
    assert_eq!(candidates[1].code.as_ref(), "xi");
    assert_eq!(candidates[1].input_range, 0..3);
    assert_eq!(candidates[1].match_kind, MatchKind::Partial);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("西安".into())
    );
    assert_eq!(session.view().preedit, "");
}

#[test]
fn pinyin_commits_chinese_punctuation_and_clears_preedit() {
    let mut session = new_session(PINYIN);
    for (key, expected) in [
        (',', "，"),
        ('.', "。"),
        ('\\', "、"),
        (';', "；"),
        (':', "："),
        ('?', "？"),
        ('!', "！"),
        ('(', "（"),
        (')', "）"),
        ('[', "【"),
        (']', "】"),
        ('{', "「"),
        ('}', "」"),
        ('<', "《"),
        ('>', "》"),
        ('^', "……"),
        ('_', "——"),
        ('|', "·"),
        ('"', "“"),
        ('"', "”"),
        ('\'', "‘"),
        ('\'', "’"),
    ] {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Commit(expected.into())
        );
        assert!(session.view().page.is_none());
    }
    for key in ['/', '-', '=', '+', '@', '%', '0', '。'] {
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Unhandled
        );
    }
    for (code, key, expected) in [
        ("nihao", ',', "你好，"),
        ("qqqq", '.', "qqqq。"),
        ("niqqqq", '!', "niqqqq！"),
    ] {
        type_code(&mut session, code);
        assert_eq!(
            session.process_key(KeyEvent::Char(key)),
            KeyOutcome::Commit(expected.into())
        );
        assert!(session.view().preedit.is_empty());
        assert!(session.view().page.is_none());
    }
}

#[test]
fn punctuation_uses_the_highlighted_complete_candidate_and_keeps_confirmed_segments() {
    let mut session = new_session(PINYIN);
    session.set_learning(Some(std::sync::Arc::default()));
    type_code(&mut session, "ni");
    session.process_key(KeyEvent::Down);
    assert_eq!(
        session.process_key(KeyEvent::Char('?')),
        KeyOutcome::Commit("妮？".into())
    );
    type_code(&mut session, "nihao");
    let page = session.view().page.unwrap();
    let partial = page
        .candidates
        .iter()
        .position(|candidate| candidate.text.as_ref() == "你")
        .unwrap();
    let digit = char::from_digit(partial as u32 + 1, 10).unwrap();
    assert_eq!(
        session.process_key(KeyEvent::Char(digit)),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你hao");
    assert_eq!(
        session.process_key(KeyEvent::Char('.')),
        KeyOutcome::Commit("你好。".into())
    );
    assert!(session.take_selected_candidates().is_empty());
}

#[test]
fn quotation_state_is_local_and_clears_on_client_reset() {
    let mut first = new_session(PINYIN);
    let mut second = new_session(PINYIN);
    let quote = KeyEvent::Char('"');
    assert_eq!(first.process_key(quote), KeyOutcome::Commit("“".into()));
    assert_eq!(second.process_key(quote), KeyOutcome::Commit("“".into()));
    first.reset();
    assert_eq!(first.process_key(quote), KeyOutcome::Commit("“".into()));
    type_code(&mut second, "nihao");
    assert_eq!(
        second.process_key(quote),
        KeyOutcome::Commit("你好”".into())
    );
    first.set_sensitive(true);
    assert_eq!(first.process_key(quote), KeyOutcome::Unhandled);
    first.set_sensitive(false);
    assert_eq!(first.process_key(quote), KeyOutcome::Commit("“".into()));
}

#[test]
fn keeps_both_changan_paths_and_edits_the_separator() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "changan");
    assert_eq!(codes(&session), ["chang an", "chan gan", "cha"]);
    session.process_key(KeyEvent::Escape);
    assert_eq!(
        session.process_key(KeyEvent::Char('\'')),
        KeyOutcome::Commit("‘".into())
    );

    type_code(&mut session, "chan'");
    assert_eq!(
        session.process_key(KeyEvent::Char('\'')),
        KeyOutcome::Unhandled
    );
    assert_eq!(codes(&session), ["cha"]);
    type_code(&mut session, "gan");
    assert_eq!(codes(&session), ["chan gan", "cha"]);
    for _ in 0..4 {
        session.process_key(KeyEvent::Backspace);
    }
    assert_eq!(session.view().preedit, "chan");
    type_code(&mut session, "gan");
    assert_eq!(codes(&session), ["chang an", "chan gan", "cha"]);
}

#[test]
fn keeps_phrase_order_and_separates_prefix_syllables() {
    let source = concat!(
        "name: phrase_prefix\nversion: 1\nsort: original\n...\n",
        "西岸\txi an\t5\n西巷\txi ang\t100\n西安\txi an\t20\n",
        "西\txi\t200\n西岸边\txi an bian\t50\n先\txian\t20\n",
        "西岸高\txi ang gao\t900\n西安站\txi an zhan\t800\n",
    );
    let mut session = new_session(source);
    type_code(&mut session, "xi'an");
    let candidates = session.view().page.unwrap().candidates;
    let texts: Vec<_> = candidates
        .iter()
        .map(|candidate| candidate.text.as_ref())
        .collect();
    assert_eq!(texts, ["西岸", "西安", "西岸边", "西"]);
    assert_eq!(candidates[1].input_range, 0..5);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("西安".into())
    );

    for (code, text) in [("xi'ang", "西巷"), ("xi'anbian", "西岸边")] {
        type_code(&mut session, code);
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit(text.into())
        );
    }
}

#[test]
fn offers_phrase_extensions_after_clean_and_corrected_pinyin() {
    let dictionary = PinyinDictionary::parse(concat!(
        "name: phrase_extensions\nversion: 1\n...\n",
        "我不知道\two bu zhi dao\t100\n",
        "我不知道为什么\two bu zhi dao wei shen me\t10\n",
        "我不知道你\two bu zhi dao ni\t20\n",
        "我不知道你\two bu zhi dao ni i\t5\n",
    ))
    .unwrap();
    let engine = Engine::new_pinyin(dictionary, 2).unwrap();

    for (keys, kind) in [
        ("wobuzhidao", MatchKind::Exact),
        ("wobuzhidoa", MatchKind::Correction),
    ] {
        let mut session = engine.new_session();
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!(view.preedit, keys);
        let candidates = view.page.unwrap().candidates;
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].text.as_ref(), "我不知道");
        assert_eq!(candidates[0].match_kind, kind);
        assert_eq!(candidates[1].text.as_ref(), "我不知道你");
        assert_eq!(candidates[1].match_kind, MatchKind::Completion);
        assert_eq!(candidates[1].input_range, 0..keys.len());

        assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
        let candidate = &session.view().page.unwrap().candidates[0];
        assert_eq!(candidate.text.as_ref(), "我不知道为什么");
        assert_eq!(candidate.input_range, 0..keys.len());
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit("我不知道为什么".into())
        );
        assert!(session.view().page.is_none());
    }
}

#[test]
fn validates_pinyin_dictionary_codes() {
    for code in [" xi", "xi ", "xi  an", "xi'an", "xi1"] {
        let source = format!("name: bad\nversion: 1\n...\n西安\t{code}\n");
        let error = PinyinDictionary::parse(&source).unwrap_err();
        assert_eq!(error.line, Some(4));
    }
}

#[test]
fn keeps_a_selectable_prefix_when_the_suffix_is_unknown() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "xi'z");
    let candidates = session.view().page.unwrap().candidates;
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].match_kind, MatchKind::Partial);
    assert_eq!(candidates[0].input_range, 0..3);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "西z");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "z");
    assert_eq!(page.candidates[0].input_range, 3..4);
    assert_eq!(page.candidates[0].match_kind, MatchKind::Literal);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("西z".into())
    );
}

#[test]
fn fuzzy_syllables_create_selectable_full_candidates() {
    let dictionary = PinyinDictionary::parse(FUZZY).unwrap();
    let mut session = Engine::new_pinyin(dictionary, 1).unwrap().new_session();
    session.set_learning(Some(std::sync::Arc::default()));
    type_code(&mut session, "wbzdw");
    let view = session.view();
    assert_eq!(view.preedit, "wbzdw");
    assert_eq!(view.caret_byte, 5);
    let page = view.page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "我不知道我");
    assert_eq!(page.candidates[0].code.as_ref(), "wo bu zhi dao wo");
    assert_eq!(page.candidates[0].input_range, 0..5);
    assert_eq!(page.candidates[0].match_kind, MatchKind::Fuzzy);
    assert!(!page.is_last);
    session.process_key(KeyEvent::PageDown);
    assert_eq!(session.view().page.unwrap().number, 1);
    session.process_key(KeyEvent::PageUp);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("我不知道我".into())
    );
    assert!(session.take_selected_candidates().is_empty());

    for (keys, expected) in [
        ("bzhd", "不知道"),
        ("buzhida", "不知道"),
        ("w'b'z'd'w", "我不知道我"),
    ] {
        type_code(&mut session, keys);
        let candidate = &session.view().page.unwrap().candidates[0];
        assert_eq!(candidate.text.as_ref(), expected, "{keys}");
        assert_eq!(candidate.input_range, 0..keys.len());
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(expected.into())
        );
    }
}

#[test]
fn completes_the_last_pinyin_syllable_before_trying_correction() {
    let mut session = new_session(concat!(
        "name: completion\nversion: 1\n...\n",
        "名\tming\t100\n命\tming\t80\n明\tming\t50\n令\tling\t90\n",
        "命令\tming ling\t200\n名列\tming lie\t50\n名字\tming zi\t250\n",
        "中\tzhong\t100\n中国\tzhong guo\t200\n",
    ));
    session.set_learning(Some(std::sync::Arc::default()));
    for keys in ["mingl", "ming'l"] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!(view.preedit, keys);
        let page = view.page.unwrap();
        let texts: Vec<_> = page
            .candidates
            .iter()
            .map(|item| item.text.as_ref())
            .collect();
        assert_eq!(texts, ["命令", "名列", "名", "命", "明"]);
        assert_eq!(page.candidates[0].input_range, 0..keys.len());
        assert_eq!(page.candidates[0].match_kind, MatchKind::Fuzzy);
        assert_eq!(page.candidates[2].input_range, 0..keys.len() - 1);
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit("命令".into())
        );
        assert!(session.take_selected_candidates().is_empty());
    }

    type_code(&mut session, "mingling");
    assert_eq!(
        session.view().page.unwrap().candidates[0].match_kind,
        MatchKind::Exact
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("命令".into())
    );

    type_code(&mut session, "zhongg");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "中");
    assert_eq!(page.candidates[0].match_kind, MatchKind::Correction);
    session.process_key(KeyEvent::Escape);
    type_code(&mut session, "zhong'g");
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "中国"
    );
}

#[test]
fn keeps_literal_candidate_and_fuzzy_prefix_when_there_is_no_full_match() {
    let mut session = new_session(FUZZY);
    type_code(&mut session, "wqq");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "wqq");
    assert_eq!(page.candidates[0].match_kind, MatchKind::Literal);
    assert_eq!(page.candidates[1].text.as_ref(), "我");
    assert_eq!(page.candidates[1].input_range, 0..1);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "我qq");
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 1..3);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("我qq".into())
    );

    type_code(&mut session, "qqq");
    assert_eq!(session.view().page.unwrap().candidates.len(), 1);
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("qqq".into())
    );
    assert!(session.view().page.is_none());
}

#[test]
fn commits_preedit_with_confirmed_segments_without_selecting_a_candidate() {
    let mut session = new_session(PINYIN);
    assert_eq!(session.process_key(KeyEvent::Enter), KeyOutcome::Unhandled);
    type_code(&mut session, "ni'haoshijie");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "你haoshijie");
    assert!(session.view().page.is_some());
    assert_eq!(
        session.process_key(KeyEvent::Enter),
        KeyOutcome::Commit("你haoshijie".into())
    );
    assert_eq!(session.view().preedit, "");
    assert!(session.view().page.is_none());
}

#[test]
fn composes_a_sentence_using_the_best_complete_word_path() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "nihaoshijie");
    let candidates = session.view().page.unwrap().candidates;
    assert_eq!(candidates[0].match_kind, MatchKind::Sentence);
    assert_eq!(candidates[0].text.as_ref(), "你好世界");
    assert_eq!(candidates[0].code.as_ref(), "ni hao shi jie");
    assert_eq!(candidates[0].input_range, 0..11);
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好世界".into())
    );
    assert_eq!(session.view().preedit, "");
}

#[test]
fn prefers_a_phrase_to_a_path_scored_higher_by_extra_word_boundaries() {
    let source = concat!(
        "name: sentence_weights\nversion: 1\n...\n",
        "你\tni\t1000\n好\thao\t1000\n世界\tshi jie\t1000\n事\tshi\t50\n节\tjie\t50\n",
    );
    let mut session = new_session(source);
    type_code(&mut session, "nihaoshijie");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你好世界".into())
    );
}

#[test]
fn pages_distinct_sentences_and_preserves_the_leading_partial_choices() {
    let source = concat!(
        "name: sentence_menu\nversion: 1\n...\n",
        "你好\tni hao\t500\n你\tni\t900\n妮\tni\t400\n好\thao\t800\n",
        "号\thao\t400\n世界\tshi jie\t600\n世\tshi\t130\n界\tjie\t130\n",
    );
    let dictionary = PinyinDictionary::parse(source).unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    type_code(&mut session, "ni'haoshijie");
    let first_page = session.view().page.unwrap().candidates.to_vec();
    assert_eq!(first_page[0].text.as_ref(), "你好世界");
    assert_eq!(first_page[0].match_kind, MatchKind::Sentence);
    assert_eq!(first_page[1].text.as_ref(), "你好");
    assert_eq!(first_page[1].match_kind, MatchKind::Partial);
    assert_eq!(first_page[1].input_range, 0..6);

    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let view = session.view();
    assert_eq!(view.preedit, "ni'haoshijie");
    assert_eq!(view.caret_byte, 12);
    let second_page = view.page.unwrap().candidates;
    assert_eq!(second_page[0].text.as_ref(), "你");
    assert_eq!(second_page[0].input_range, 0..3);
    assert_eq!(second_page[1].text.as_ref(), "你号世界");
    assert_eq!(second_page[1].match_kind, MatchKind::Sentence);
    assert_eq!(second_page[1].code.as_ref(), "ni hao shi jie");
    assert_eq!(second_page[1].input_range, 0..12);

    assert_eq!(session.process_key(KeyEvent::PageUp), KeyOutcome::Handled);
    assert_eq!(session.view().page.unwrap().candidates, first_page);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("你号世界".into())
    );
    assert_eq!(session.view().preedit, "");
}

#[test]
fn pages_composed_sentences_after_full_words_and_partial_choices() {
    let source = include_str!("../../../benchmarks/fixtures/pinyin-phrase-sentence-v1.dict.yaml");
    let counts = include_str!("../../../benchmarks/fixtures/pinyin-phrase-sentence-v1.bigram.tsv");
    let dictionary = PinyinDictionary::parse(source).unwrap();
    let model = BigramModel::parse(counts).unwrap();
    let engine = Engine::new_pinyin_with_bigram(dictionary, 2, model).unwrap();
    let mut session = engine.new_session();
    session.set_previous_word(Some("训练"));
    let input = "shu'ju'mo'xing";
    type_code(&mut session, input);
    let first_page = session.view().page.unwrap().candidates.to_vec();
    assert_eq!(first_page[0].text.as_ref(), "数据模型");
    assert_eq!(first_page[0].match_kind, MatchKind::Exact);
    assert_eq!(first_page[1].text.as_ref(), "数剧模型");
    assert_eq!(first_page[1].match_kind, MatchKind::Exact);

    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let second_page = session.view().page.unwrap().candidates;
    assert_eq!(second_page[0].text.as_ref(), "数据");
    assert_eq!(second_page[0].input_range, 0..7);
    assert_eq!(second_page[0].match_kind, MatchKind::Partial);
    assert_eq!(second_page[1].text.as_ref(), "数");
    assert_eq!(second_page[1].input_range, 0..4);

    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let view = session.view();
    assert_eq!(view.preedit, input);
    assert_eq!(view.caret_byte, input.len());
    let page = view.page.unwrap();
    assert!(page.is_last);
    assert_eq!(page.candidates.len(), 1);
    assert_eq!(page.candidates[0].text.as_ref(), "数据模形");
    assert_eq!(page.candidates[0].code.as_ref(), "shu ju mo xing");
    assert_eq!(page.candidates[0].match_kind, MatchKind::Sentence);
    assert_eq!(page.candidates[0].input_range, 0..input.len());

    assert_eq!(session.process_key(KeyEvent::PageUp), KeyOutcome::Handled);
    assert_eq!(session.process_key(KeyEvent::PageUp), KeyOutcome::Handled);
    assert_eq!(session.view().page.unwrap().candidates, first_page);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("数据模形".into())
    );
    assert_eq!(session.view().preedit, "");
    assert!(session.view().page.is_none());
}

#[test]
fn sentence_replacement_preserves_ties_and_complete_codes() {
    let mut session = new_session(concat!(
        "name: sentence_replacement\nversion: 1\n...\n",
        "你\tni\t100\n妮\tni\t80\n尼\tni\t60\n泥\tni\t10\n拟\tni\t1\n",
        "好\thao\t100\n号\thao\t80\n",
    ));
    type_code(&mut session, "nihao");
    let mut sentences = Vec::new();
    loop {
        let page = session.view().page.unwrap();
        for item in page.candidates {
            if item.match_kind == MatchKind::Sentence {
                assert_eq!(item.code.as_ref(), "ni hao");
                assert_eq!(item.input_range, 0..5);
                sentences.push(item.text.to_string());
            }
        }
        if page.is_last {
            break;
        }
        assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    }
    assert_eq!(sentences, ["你好", "妮好", "你号", "妮号", "尼好"]);
}

#[test]
fn exact_text_duplicates_do_not_fill_the_sentence_search_limit() {
    let source = concat!(
        "name: sentence_dedup\nversion: 1\n...\n",
        "你\tni\t100\n号\thao\t50\n好\thao\t80\n豪\thao\t80\n",
        "浩\thao\t80\n郝\thao\t80\n毫\thao\t80\n",
        "你好\tni hao\t100\n你豪\tni hao\t100\n你浩\tni hao\t100\n",
        "你郝\tni hao\t100\n你毫\tni hao\t100\n",
    );
    let mut session = new_session(source);
    type_code(&mut session, "nihao");
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let page = session.view().page.unwrap();
    assert!(page.is_last);
    assert_eq!(page.candidates.len(), 2);
    assert_eq!(page.candidates[1].text.as_ref(), "你号");
    assert_eq!(page.candidates[1].match_kind, MatchKind::Sentence);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("你号".into())
    );
}

#[test]
fn confirms_multiple_prefixes_and_keeps_raw_ranges_and_preedit_caret_distinct() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "ni'haoshijie");
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Handled
    );
    let view = session.view();
    assert_eq!(view.preedit, "你haoshijie");
    assert_eq!(view.page.unwrap().candidates[1].text.as_ref(), "好事");
    assert_eq!(view.page.unwrap().candidates[2].input_range, 3..6);
    assert_eq!(
        session.process_key(KeyEvent::Char('3')),
        KeyOutcome::Handled
    );
    let view = session.view();
    assert_eq!(view.preedit, "你好shijie");
    assert_eq!(view.caret_byte, 12);
    assert_eq!(view.page.unwrap().candidates[0].input_range, 6..12);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("你好世界".into())
    );
    assert_eq!(session.view().preedit, "");
    assert!(session.view().page.is_none());
}

#[test]
fn backspace_reopens_a_confirmed_word_after_editing_its_suffix() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "niha");
    assert_eq!(session.process_key(KeyEvent::Space), KeyOutcome::Handled);
    assert_eq!(session.view().preedit, "你ha");
    for _ in 0..2 {
        assert_eq!(
            session.process_key(KeyEvent::Backspace),
            KeyOutcome::Handled
        );
    }
    assert_eq!(session.view().preedit, "你");
    assert!(session.view().page.is_none());
    assert_eq!(
        session.process_key(KeyEvent::Backspace),
        KeyOutcome::Handled
    );
    assert_eq!(session.view().preedit, "ni");
    assert_eq!(codes(&session), ["ni", "ni"]);
    assert_eq!(
        session.process_key(KeyEvent::Char('2')),
        KeyOutcome::Commit("妮".into())
    );
}

#[test]
fn keeps_identical_text_when_the_choices_consume_different_codes() {
    let source = "name: same_text\nversion: 1\n...\n西\txi\t20\n西\txi an\t10\n";
    let mut session = new_session(source);
    type_code(&mut session, "xian");
    let candidates = session.view().page.unwrap().candidates;
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].text, candidates[1].text);
    assert_eq!(candidates[0].input_range, 0..4);
    assert_eq!(candidates[1].input_range, 0..2);
}

#[test]
fn corrects_one_extra_letter_or_adjacent_swap_and_consumes_the_raw_input() {
    let mut session = new_session(CORRECTION);
    for keys in ["zhogn", "zhongg", "zhxong"] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!(view.preedit, keys);
        assert_eq!(view.caret_byte, keys.len());
        let candidates = view.page.expect("corrected candidates").candidates;
        assert_eq!(candidates[0].text.as_ref(), "中");
        assert_eq!(candidates[0].code.as_ref(), "zhong");
        assert_eq!(candidates[0].match_kind, MatchKind::Correction);
        assert_eq!(candidates[0].input_range, 0..keys.len());
        assert_eq!(candidates[1].text.as_ref(), "重");
        assert_eq!(candidates[1].input_range, 0..keys.len());
        if keys == "zhongg" {
            assert_eq!(candidates[2].match_kind, MatchKind::Partial);
            assert_eq!(candidates[2].input_range, 0..5);
        }
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit("中".into())
        );
        assert_eq!(session.view().preedit, "");
        assert!(session.view().page.is_none());
    }
}

#[test]
fn preserves_clean_words_and_sentences_and_bounds_correction() {
    let source = format!("{CORRECTION}众\tzhon\t900\n甲\tniha\t999\n");
    let mut session = new_session(&source);
    for (keys, text, kind) in [
        ("zhong", "中", MatchKind::Exact),
        ("nihao", "你好", MatchKind::Sentence),
    ] {
        type_code(&mut session, keys);
        let candidates = session.view().page.unwrap().candidates;
        assert_eq!(candidates[0].text.as_ref(), text);
        assert_eq!(candidates[0].match_kind, kind);
        assert!(
            candidates
                .iter()
                .all(|c| c.match_kind != MatchKind::Correction)
        );
        session.process_key(KeyEvent::Escape);
    }

    for keys in ["zhoongg", "zho'ng"] {
        type_code(&mut session, keys);
        let page = session.view().page.unwrap();
        assert_eq!(page.candidates[0].match_kind, MatchKind::Literal, "{keys}");
        assert!(
            page.candidates
                .iter()
                .all(|candidate| candidate.match_kind != MatchKind::Correction)
        );
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit(keys.into())
        );
    }
}

#[test]
fn corrects_single_typos_in_phrases_and_sentences() {
    let mut session = new_session(PINYIN);
    for (keys, text, code) in [
        ("hsijie", "世界", "shi jie"),
        ("shijei", "世界", "shi jie"),
        ("shii'jie", "世界", "shi jie"),
        ("shi'jiee", "世界", "shi jie"),
        ("nihaoshijei", "你好世界", "ni hao shi jie"),
        ("ni'haoshijiee", "你好世界", "ni hao shi jie"),
    ] {
        type_code(&mut session, keys);
        let view = session.view();
        assert_eq!(view.preedit, keys);
        assert_eq!(view.caret_byte, keys.len());
        let candidates = view.page.expect(keys).candidates;
        assert_eq!(candidates[0].text.as_ref(), text, "{keys}");
        assert_eq!(candidates[0].code.as_ref(), code, "{keys}");
        assert_eq!(candidates[0].match_kind, MatchKind::Correction, "{keys}");
        assert_eq!(candidates[0].input_range, 0..keys.len(), "{keys}");
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit(text.into())
        );
        assert_eq!(session.view().preedit, "");
        assert!(session.view().page.is_none());
    }
}

#[test]
fn keeps_correction_within_one_syllable_per_input() {
    let mut session = new_session(PINYIN);
    type_code(&mut session, "in'haoshijei");
    assert_eq!(
        session.view().page.unwrap().candidates[0].match_kind,
        MatchKind::Literal
    );
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("in'haoshijei".into())
    );

    let split_syllable = "shi'ji'e";
    type_code(&mut session, split_syllable);
    let candidates = session.view().page.unwrap().candidates;
    assert!(candidates.iter().all(|candidate| {
        candidate.input_range.end < split_syllable.len()
            && candidate.match_kind == MatchKind::Partial
    }));
}

#[test]
fn pages_corrected_candidates_after_confirming_a_prefix() {
    let dictionary = PinyinDictionary::parse(CORRECTION).unwrap();
    let mut session = Engine::new_pinyin(dictionary, 1).unwrap().new_session();
    type_code(&mut session, "ni'zhongg");
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates[0].text.as_ref(), "你中");
    assert_eq!(page.candidates[0].input_range, 0..9);
    assert_eq!(page.candidates[0].match_kind, MatchKind::Correction);
    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    assert_eq!(session.view().page.unwrap().candidates[0].input_range, 0..3);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Handled
    );
    let view = session.view();
    assert_eq!(view.preedit, "你zhongg");
    assert_eq!(view.caret_byte, 9);
    let page = view.page.unwrap();
    assert_eq!(page.number, 0);
    assert_eq!(page.candidates[0].input_range, 3..9);
    assert_eq!(page.candidates[0].text.as_ref(), "中");

    assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
    let page = session.view().page.unwrap();
    assert_eq!(page.number, 1);
    assert_eq!(page.candidates[0].text.as_ref(), "重");
    assert_eq!(page.candidates[0].input_range, 3..9);
    assert_eq!(
        session.process_key(KeyEvent::Char('1')),
        KeyOutcome::Commit("你重".into())
    );
    assert_eq!(session.view().preedit, "");
}
