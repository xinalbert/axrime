use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn replay(dictionary: impl AsRef<Path>, options: &[&str], keys: &str) -> String {
    let config = tempfile::tempdir().unwrap();
    replay_with_config(
        dictionary,
        options,
        keys,
        &config.path().join("config.yaml"),
    )
}

fn replay_with_config(
    dictionary: impl AsRef<Path>,
    options: &[&str],
    keys: &str,
    config_path: &Path,
) -> String {
    let dictionary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../axrime-core/tests/fixtures")
        .join(dictionary);
    let mut child = Command::new(env!("CARGO_BIN_EXE_axrime"))
        .env("AXRIME_CONFIG_FILE", config_path)
        .args(options)
        .arg(dictionary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the axrime CLI");

    child
        .stdin
        .take()
        .expect("open the CLI input pipe")
        .write_all(keys.as_bytes())
        .expect("send the acceptance key sequence");

    let output = child.wait_with_output().expect("collect the CLI output");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("CLI output is UTF-8")
}

#[test]
fn cli_setting_controls_paging_and_flag_overrides_it() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.yaml");
    let output = Command::new(env!("CARGO_BIN_EXE_axrime"))
        .env("AXRIME_CONFIG_FILE", &config)
        .args(["config", "set", "input.candidate_count", "2"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);

    let replay =
        |options: &[&str], keys| replay_with_config("mini_table.dict.yaml", options, keys, &config);
    let configured = replay(&[], "a <PageDown> 1\n");
    assert!(configured.contains("page=1 last=false\n>1. 甲 [a]\n 2. 乙 [a]\n"));
    assert!(configured.contains("page=2 last=true\n>1. 丙 [ab]\ncommit=丙\n"));
    let overridden = replay(&["--page-size", "3"], "a 3\n");
    assert!(overridden.contains("page=1 last=true\n>1. 甲 [a]\n 2. 乙 [a]\n 3. 丙 [ab]"));
    assert!(overridden.ends_with("commit=丙\npreedit=\"\" caret=0\n"));
}

#[test]
fn pinyin_selects_the_contextual_first_candidate() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    let dictionary = fixtures.join("pinyin-smoke-v1.dict.yaml");
    let model = fixtures.join("pinyin-context-v1.bigram.tsv");
    let stdout = replay(
        dictionary,
        &[
            "--pinyin",
            "--bigram",
            model.to_str().unwrap(),
            "--previous-word",
            "历史",
        ],
        "shiji 1\n",
    );
    assert!(stdout.contains(">1. 世纪 [shi ji]\n"), "{stdout}");
    assert!(
        stdout.ends_with("commit=世纪\npreedit=\"\" caret=0\n"),
        "{stdout}"
    );
}

#[test]
fn selects_a_completion_on_the_second_page_and_clears_preedit() {
    let stdout = replay(
        "mini_table.dict.yaml",
        &["--page-size", "2"],
        "a\n<PageDown>\n1\n",
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "preedit=\"a\" caret=1",
            "page=1 last=false",
            ">1. 甲 [a]",
            " 2. 乙 [a]",
            "preedit=\"a\" caret=1",
            "page=2 last=true",
            ">1. 丙 [ab]",
            "commit=丙",
            "preedit=\"\" caret=0",
        ]
    );
}

#[test]
fn pinyin_replays_utility_input_through_commit() {
    let stdout = replay(
        "mini_pinyin.dict.yaml",
        &["--pinyin"],
        "nl <Space> v123.45 <Space> v=0.1+0.2 <Space> u+03B2 <Space> v=(2+3)*4 <Enter> ni 1\n",
    );
    let commits: Vec<_> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("commit="))
        .collect();
    assert!(commits[0].starts_with("农历"), "{stdout}");
    assert_eq!(
        commits[1..],
        ["壹佰贰拾叁元肆角伍分", "0.3", "β", "v=(2+3)*4", "你"]
    );
    assert!(stdout.contains("\n>β [u+03B2]\n"), "{stdout}");
    assert!(!stdout.contains("unhandled="), "{stdout}");
}

#[test]
fn pinyin_replays_punctuation_with_and_without_composition() {
    let stdout = replay(
        "mini_pinyin.dict.yaml",
        &["--pinyin"],
        "nihao, < xi'an > ? ^ _\n",
    );
    let commits: Vec<_> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("commit="))
        .collect();
    assert_eq!(commits, ["你好，", "《", "西安》", "？", "……", "——"]);
    assert!(!stdout.contains("unhandled="), "{stdout}");
    assert!(!stdout.contains("unknown key"), "{stdout}");
    assert!(stdout.ends_with("commit=——\npreedit=\"\" caret=0\n"));
}

#[test]
fn pinyin_keeps_ambiguous_paths_until_an_explicit_separator() {
    let stdout = replay(
        "mini_pinyin.dict.yaml",
        &["--pinyin"],
        "xian\n2\nxi'an\n1\n",
    );
    assert!(
        stdout.contains(concat!(
            "preedit=\"xian\" caret=4\n",
            "page=1 last=true\n",
            ">1. 先 [xian]\n",
            " 2. 西安 [xi an]\n",
            " 3. 西 [xi]\n",
            "commit=西安\n",
            "preedit=\"\" caret=0\n",
        )),
        "{stdout}"
    );
    assert!(
        stdout.ends_with(concat!(
            "preedit=\"xi'an\" caret=5\n",
            "page=1 last=true\n",
            ">1. 西安 [xi an]\n",
            " 2. 西 [xi]\n",
            "commit=西安\n",
            "preedit=\"\" caret=0\n",
        )),
        "{stdout}"
    );
}

#[test]
fn pinyin_composes_a_sentence_and_commits_confirmed_parts_together() {
    let stdout = replay("mini_pinyin.dict.yaml", &["--pinyin"], "nihao\n2\n1\n");
    assert!(
        stdout.ends_with(concat!(
            "preedit=\"nihao\" caret=5\n",
            "page=1 last=false\n",
            ">1. 你好 [ni hao]\n",
            " 2. 你 [ni]\n",
            " 3. 妮 [ni]\n",
            " 4. 你號 [ni hao]\n",
            " 5. 妮好 [ni hao]\n",
            "preedit=\"你hao\" caret=6\n",
            "page=1 last=true\n",
            ">1. 好 [hao]\n",
            " 2. 號 [hao]\n",
            "commit=你好\n",
            "preedit=\"\" caret=0\n",
        )),
        "{stdout}"
    );
    assert_eq!(stdout.matches("commit=").count(), 1, "{stdout}");
}
