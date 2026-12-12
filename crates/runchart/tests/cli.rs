//! Runs the `runchart` binary on files written for the tests.
#![cfg(feature = "cli")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory of its own for one test, under the system's temporary one.
fn workdir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("runchart-cli-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// One trial and one judgement of the lens `review` a unit, a minute apart.
/// `group_of` gives the unit's group, `good` its verdict.
fn records(
    units: usize,
    group_of: impl Fn(usize) -> &'static str,
    good: impl Fn(usize) -> bool,
) -> String {
    let mut text = String::new();
    for unit in 0..units {
        let at = format!(
            "2026-12-{:02}T{:02}:{:02}:00Z",
            1 + unit / 1440,
            unit / 60 % 24,
            unit % 60
        );
        let verdict = if good(unit) { "good" } else { "bad" };
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}","conditions":{{"group":"{}"}},"cost":{}}}"#,
            group_of(unit),
            1.0 + (unit % 3) as f64 * 0.1
        )
        .unwrap();
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"{verdict}","at":"{at}"}}"#
        )
        .unwrap();
    }
    text
}

fn runchart(args: &[&str], files: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_runchart"))
        .args(args)
        .args(files)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

const DEFINITIONS: &str = r#"
v = 1

[[metric]]
id = "review-pass"
version = 1
kind = "rate"
lens = "review"

[[metric]]
id = "cost"
version = 1
kind = "value"
of = "cost"

[[chart]]
metric = "review-pass"
reference = { first = 0 }
p0 = 0.2
p1 = 0.4

[[chart]]
metric = "cost"
reference = { first = 20 }

[[experiment]]
name = "new-prompt"
condition = "group"
reference = "control"
other = "treatment"
metric = "review-pass"
needed = 30
"#;

fn two_groups(unit: usize) -> &'static str {
    if unit.is_multiple_of(2) {
        "control"
    } else {
        "treatment"
    }
}

#[test]
fn report_prints_each_metric_for_the_whole_and_for_a_slice() {
    let dir = workdir("report");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let whole = runchart(&["report"], &[&file]);
    assert_eq!(whole.status.code(), Some(0), "{}", stderr(&whole));
    let text = stdout(&whole);
    assert!(text.contains("slice: whole"), "{text}");
    assert!(text.contains("review v1: 32/40"), "{text}");
    assert!(text.contains("cost v1: n 40"), "{text}");
    let part = runchart(&["report", "--where", "group=control"], &[&file]);
    assert!(
        stdout(&part).contains("slice: group=control"),
        "{}",
        stdout(&part)
    );
    assert!(stdout(&part).contains("units 20"), "{}", stdout(&part));
}

#[test]
fn unread_lines_are_reported_and_the_exit_code_says_so() {
    let dir = workdir("unread");
    let mut text = records(3, two_groups, |_| true);
    text.push_str("{\"v\":2,\"kind\":\"trial\"}\nnot json\n");
    let file = write(&dir, "records.jsonl", &text);
    let output = runchart(&["report"], &[&file]);
    assert_eq!(output.status.code(), Some(3));
    assert!(
        stdout(&output).contains("6 lines read, 2 unread"),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("records.jsonl:7: not read: version 2"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("2 lines were not read"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_file_gives_no_result() {
    let output = runchart(&["report", "/nonexistent/records.jsonl"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no such file"),
        "{}",
        stderr(&output)
    );
    assert!(stdout(&output).is_empty());
}

#[test]
fn chart_says_in_words_when_nothing_calls_for_action() {
    let dir = workdir("chart-in-control");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("review-pass v1: in control. Nothing calls for action."),
        "{text}"
    );
    assert!(
        text.contains("cost v1: in control. Nothing calls for action."),
        "{text}"
    );
}

#[test]
fn chart_names_the_point_of_a_signal() {
    let dir = workdir("chart-signal");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit < 30),
    );
    let output = runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    let text = stdout(&output);
    assert!(text.contains("review-pass v1: SIGNAL at point"), "{text}");
    assert!(
        text.contains("the CUSUM statistic rose above its limit"),
        "{text}"
    );
}

#[test]
fn chart_says_when_a_series_is_too_short() {
    let dir = workdir("chart-short");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let file = write(&dir, "records.jsonl", &records(5, two_groups, |_| true));
    let output = runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    let text = stdout(&output);
    assert!(
        text.contains("cost v1: too short to chart: it has 5 points and needs 21"),
        "{text}"
    );
}

#[test]
fn compare_gives_no_verdict_below_the_count_and_one_at_it() {
    let dir = workdir("compare");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    // The treatment group is always good, the control group good half the time.
    let good = |unit: usize| unit % 2 == 1 || unit.is_multiple_of(4);
    let below = write(&dir, "below.jsonl", &records(40, two_groups, good));
    let output = runchart(
        &["compare", "--definitions", definitions.to_str().unwrap()],
        &[&below],
    );
    let text = stdout(&output);
    assert!(
        text.contains("experiment new-prompt on review-pass v1"),
        "{text}"
    );
    assert!(
        text.contains("no verdict yet: control needs 10 more, treatment needs 10 more"),
        "{text}"
    );
    assert!(!text.contains("verdict:"), "{text}");
    let at = write(&dir, "at.jsonl", &records(60, two_groups, good));
    let output = runchart(
        &["compare", "--definitions", definitions.to_str().unwrap()],
        &[&at],
    );
    let text = stdout(&output);
    assert!(text.contains("verdict: an effect"), "{text}");
    assert!(text.contains("groups assigned by the experiment"), "{text}");
}

#[test]
fn compare_by_a_condition_gives_figures_and_no_verdict() {
    let dir = workdir("compare-by");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 2 == 1),
    );
    let output = runchart(
        &[
            "compare",
            "--by",
            "group",
            "--reference",
            "control",
            "--other",
            "treatment",
            "--metric",
            "review",
            "--cost",
            "cost",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("groups split after the fact"), "{text}");
    assert!(
        text.contains("difference (treatment - control): +1.000"),
        "{text}"
    );
    assert!(
        text.contains("median cost (treatment / control): "),
        "{text}"
    );
    assert!(!text.contains("verdict"), "{text}");
}

#[test]
fn json_output_is_one_document_with_a_version() {
    let dir = workdir("json");
    let file = write(&dir, "records.jsonl", &records(10, two_groups, |_| true));
    let output = runchart(&["report", "--json"], &[&file]);
    let text = stdout(&output);
    assert!(
        text.trim_start().starts_with('{') && text.trim_end().ends_with('}'),
        "{text}"
    );
    assert!(text.contains("\"v\": 1"), "{text}");
    assert!(text.contains("\"command\": \"report\""), "{text}");
    assert!(text.contains("\"standing\": \"cannot_tell\""), "{text}");
}

#[test]
fn arguments_not_of_the_form_exit_with_2() {
    let output = runchart(&["report"], &[]);
    assert_eq!(output.status.code(), Some(2));
}
