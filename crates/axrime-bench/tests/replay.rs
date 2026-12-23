use std::path::Path;
use std::process::Command;

#[test]
fn reports_each_case_once_and_samples_every_keystroke() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    let output = Command::new(env!("CARGO_BIN_EXE_axrime-bench"))
        .arg(fixtures.join("pinyin-smoke-v1.dict.yaml"))
        .arg(fixtures.join("pinyin-smoke-v1.tsv"))
        .arg("1")
        .output()
        .expect("run the benchmark");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("case\t"))
            .count(),
        9,
        "{stdout}"
    );
    for expected in [
        "quality\toverall\tcases=9\ttop1=6\ttop5=8\tmrr_at_5=0.7593",
        "case\ttyped-zhong\tclean\t1",
        "case\ttranspose-zhong\tcorrection\t1",
        "case\textra-final-key\tcorrection\t1",
        "quality\tgroup:correction\tcases=2\ttop1=2\ttop5=2\tmrr_at_5=1.0000",
    ] {
        assert!(stdout.lines().any(|line| line == expected), "{stdout}");
    }
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("key_latency_us\tsamples=51\t")),
        "{stdout}"
    );
}

#[test]
fn compares_clean_and_corrected_multi_syllable_inputs() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    let output = Command::new(env!("CARGO_BIN_EXE_axrime-bench"))
        .arg(fixtures.join("pinyin-smoke-v1.dict.yaml"))
        .arg(fixtures.join("pinyin-correction-v1.tsv"))
        .arg("1")
        .output()
        .expect("run multi-syllable correction benchmark");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "quality\tgroup:clean\tcases=4\ttop1=4\ttop5=4\tmrr_at_5=1.0000",
        "quality\tgroup:correction\tcases=5\ttop1=5\ttop5=5\tmrr_at_5=1.0000",
        "quality\tgroup:out-of-scope\tcases=2\ttop1=0\ttop5=0\tmrr_at_5=0.0000",
    ] {
        assert!(stdout.lines().any(|line| line == expected), "{stdout}");
    }
}

#[test]
fn compares_the_same_context_cases_with_and_without_the_bigram_model() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    for (use_model, lab_rank, history_rank) in [(false, 4, 2), (true, 1, 1)] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_axrime-bench"));
        if use_model {
            command
                .arg("--bigram")
                .arg(fixtures.join("pinyin-context-v1.bigram.tsv"));
        }
        let result = command
            .arg(fixtures.join("pinyin-smoke-v1.dict.yaml"))
            .arg(fixtures.join("pinyin-context-v1.tsv"))
            .arg("1")
            .output()
            .expect("run contextual benchmark");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let stdout = String::from_utf8(result.stdout).unwrap();
        for expected in [
            format!("case\tshiji-lab\tcontext\t{lab_rank}"),
            format!("case\tshiji-history\tcontext\t{history_rank}"),
            "case\tshiji-without-context\tfallback\t1".into(),
            "case\tshiji-unknown-context\tfallback\t1".into(),
        ] {
            assert!(stdout.lines().any(|line| line == expected), "{stdout}");
        }
    }
}

#[test]
fn compares_sentence_quality_with_and_without_word_transitions() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    for (use_model, top1, mrr) in [(false, 0, "0.0000"), (true, 4, "1.0000")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_axrime-bench"));
        if use_model {
            command
                .arg("--bigram")
                .arg(fixtures.join("pinyin-sentence-v1.bigram.tsv"));
        }
        let output = command
            .arg(fixtures.join("pinyin-sentence-v1.dict.yaml"))
            .arg(fixtures.join("pinyin-sentence-v1.tsv"))
            .arg("1")
            .output()
            .expect("run sentence benchmark");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let expected =
            format!("quality\toverall\tcases=4\ttop1={top1}\ttop5={top1}\tmrr_at_5={mrr}");
        assert!(stdout.lines().any(|line| line == expected), "{stdout}");
    }
}

#[test]
fn reports_personal_words_and_partial_matches_across_pages() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures");
    let output = Command::new(env!("CARGO_BIN_EXE_axrime-bench"))
        .arg("--personal")
        .arg(fixtures.join("pinyin-personal-v1.personal.yaml"))
        .args(["--pages", "2", "--speller-algebra"])
        .arg(fixtures.join("pinyin-personal-abbrev-v1.schema.yaml"))
        .arg(fixtures.join("pinyin-personal-v1.dict.yaml"))
        .arg(fixtures.join("pinyin-personal-abbrev-v1.tsv"))
        .arg("1")
        .output()
        .expect("run personal dictionary benchmark");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "case\tname-schema-initials\tinitials\t3",
        "case\tname-schema-prefix\tpartial\t10",
        "quality\toverall\tcases=2\ttop1=0\ttop5=1\tmrr_at_5=0.1667",
        "coverage\toverall\tcases=2\thits=2\tpages=2",
    ] {
        assert!(stdout.lines().any(|line| line == expected), "{stdout}");
    }
}
