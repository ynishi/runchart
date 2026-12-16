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
        stderr(&output).contains("1 line not read: version 2; this reads version 1 (at "),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("records.jsonl:7)\n"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).ends_with("2 lines were not read\n"),
        "{}",
        stderr(&output)
    );
}

/// The records of `records(3, …)` (6 lines), then `bad` lines of a version
/// not read and `garbled` lines that are not JSON, taking turns.
fn with_unread(bad: usize, garbled: usize) -> String {
    let mut text = records(3, two_groups, |_| true);
    for index in 0..bad.max(garbled) {
        if index < bad {
            text.push_str("{\"v\":2,\"kind\":\"trial\"}\n");
        }
        if index < garbled {
            text.push_str("[1]\n");
        }
    }
    text
}

#[test]
fn unread_lines_are_counted_by_reason_with_the_first_three_and_all_on_asking() {
    let dir = workdir("unread-by-reason");
    // Lines 7, 9, 11, 12 and 13 are of version 2; 8 and 10 are not an object.
    let file = write(&dir, "records.jsonl", &with_unread(5, 2));
    for command in [
        vec!["report"],
        vec!["report", "--by", "group"],
        vec!["chart"],
        vec!["compare"],
        vec!["analyse"],
    ] {
        let output = runchart(&command, &[&file]);
        assert_eq!(
            output.status.code(),
            Some(3),
            "{command:?}: {}",
            stderr(&output)
        );
        let notice = stderr(&output);
        let lines: Vec<&str> = notice.lines().collect();
        assert_eq!(lines.len(), 3, "{command:?}: {notice}");
        assert!(
            lines[0].starts_with("5 lines not read: version 2; this reads version 1 (at "),
            "{notice}"
        );
        for at in [
            "records.jsonl:7, ",
            "records.jsonl:9, ",
            "records.jsonl:11 and 2 more)",
        ] {
            assert!(lines[0].contains(at), "{at}: {notice}");
        }
        assert!(!lines[0].contains("records.jsonl:13"), "{notice}");
        assert!(
            lines[1].starts_with("2 lines not read: not a JSON object (at "),
            "{notice}"
        );
        assert!(lines[1].ends_with("records.jsonl:10)"), "{notice}");
        assert_eq!(
            lines[2], "7 lines were not read; --unread all lists every line",
            "{notice}"
        );
    }
    // Every line, as one a line, and the same exit code.
    let all = runchart(&["report", "--unread", "all"], &[&file]);
    assert_eq!(all.status.code(), Some(3), "{}", stderr(&all));
    let notice = stderr(&all);
    assert_eq!(notice.lines().count(), 8, "{notice}");
    assert!(
        notice.contains("records.jsonl:13: not read: version 2; this reads version 1\n"),
        "{notice}"
    );
    assert!(
        notice.contains("records.jsonl:8: not read: not a JSON object\n"),
        "{notice}"
    );
    assert!(notice.ends_with("\n7 lines were not read\n"), "{notice}");
    // The JSON lists every line whatever the option: the notice is text.
    let json = runchart(&["report", "--json"], &[&file]);
    assert_eq!(json.status.code(), Some(3));
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(
        json["input"]["unread"].as_array().unwrap().len(),
        7,
        "{json}"
    );
    let bad = runchart(&["report", "--unread", "some"], &[&file]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn a_metric_with_no_counted_unit_is_left_out_of_the_text_and_kept_in_the_json() {
    let dir = workdir("left-out");
    // The records give a cost and no duration.
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    // The closing line gives the counts of the metric left out: every one
    // of its 40 units lacks the value.
    let closing = "metrics left out, no unit of the slice counted: duration v1 (units 40: counted 0, no judgement 0, absent value 40) (--json gives them)\n";
    for command in [
        vec!["report"],
        vec!["report", "--by", "group"],
        vec!["report", "--by", "group", "--compact"],
    ] {
        let output = runchart(&command, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let text = stdout(&output);
        let before = text
            .strip_suffix(closing)
            .unwrap_or_else(|| panic!("{command:?}: {text}"));
        assert!(!before.contains("duration"), "{command:?}: {text}");
        assert!(before.contains("cost v1"), "{command:?}: {text}");
        assert!(
            before.contains("\nunits of the slice: 40\n"),
            "{command:?}: {text}"
        );
    }
    let json = runchart(&["report", "--json"], &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let duration = json["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["metric"] == "duration")
        .unwrap()
        .clone();
    assert_eq!(duration["counts"]["counted"], 0, "{json}");
    assert_eq!(duration["counts"]["selected"], 40, "{json}");
    let json = runchart(&["report", "--json", "--by", "group"], &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let durations = json["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["metric"] == "duration")
        .count();
    assert_eq!(durations, 2, "{json}");
}

#[test]
fn a_slice_no_metric_counts_says_how_many_units_it_holds() {
    let dir = workdir("units-of-slice");
    // Two units of the cell `plan` with no judgement, cost or duration, and
    // one of `implement` that is judged and has a cost.
    let text = concat!(
        r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"plan","at":"2026-12-01T00:00:00Z","conditions":{"group":"a"}}"#,
        "\n",
        r#"{"v":1,"kind":"trial","id":"t2","unit":"u2","cell":"plan","at":"2026-12-01T00:01:00Z","conditions":{"group":"b"}}"#,
        "\n",
        r#"{"v":1,"kind":"trial","id":"t3","unit":"u3","cell":"implement","at":"2026-12-01T00:02:00Z","cost":1.0}"#,
        "\n",
        r#"{"v":1,"kind":"judgement","lens":"review","unit":"u3","verdict":"good","at":"2026-12-01T00:03:00Z"}"#,
        "\n",
    );
    let file = write(&dir, "records.jsonl", text);
    let closing = concat!(
        "metrics left out, no unit of the slice counted: ",
        "review v1 (units 2: counted 0, no judgement 2, absent value 0), ",
        "cost v1 (units 2: counted 0, no judgement 0, absent value 2), ",
        "duration v1 (units 2: counted 0, no judgement 0, absent value 2) ",
        "(--json gives them)\n"
    );
    // The slice holds two units and no metric counts one: the report says
    // both, and for each metric what its units lack.
    for command in [
        vec!["report", "--cell", "plan"],
        vec!["report", "--cell", "plan", "--by", "group"],
        vec!["report", "--cell", "plan", "--by", "group", "--compact"],
    ] {
        let output = runchart(&command, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let text = stdout(&output);
        assert!(
            text.contains("\nunits of the slice: 2\n"),
            "{command:?}: {text}"
        );
        assert!(text.ends_with(closing), "{command:?}: {text}");
    }
    // A cell no trial has: the slice holds none, and the metrics are named
    // with no counts.
    let none = "\nunits of the slice: 0 (the slice selects no unit)\n";
    let text = stdout(&runchart(&["report", "--cell", "pln"], &[&file]));
    assert!(text.contains(none), "{text}");
    assert!(
        text.ends_with(
            "metrics left out, no unit of the slice counted: review v1, cost v1, duration v1 (--json gives them)\n"
        ),
        "{text}"
    );
    // By a key such a slice has no group: after the line of the units
    // comes the heading of the split and nothing else, no row, no closing
    // line, and not that no metric is defined.
    for command in [
        vec!["report", "--cell", "pln", "--by", "group"],
        vec!["report", "--cell", "pln", "--by", "group", "--compact"],
    ] {
        let text = stdout(&runchart(&command, &[&file]));
        let rest = text
            .split_once(none)
            .unwrap_or_else(|| panic!("{command:?}: {text}"))
            .1;
        assert!(rest.starts_with("by group ("), "{command:?}: {text}");
        assert_eq!(rest.lines().count(), 1, "{command:?}: {text}");
    }
    // The whole holds three, one of them counted.
    let whole = stdout(&runchart(&["report"], &[&file]));
    assert!(whole.contains("\nunits of the slice: 3\n"), "{whole}");
    assert!(whole.contains("review v1: 1/1  "), "{whole}");
    // The JSON states the units beside the slice.
    for (cell, units) in [("plan", 2), ("pln", 0)] {
        for extra in [&[][..], &["--by", "group"][..]] {
            let mut args = vec!["report", "--json", "--cell", cell];
            args.extend_from_slice(extra);
            let json: serde_json::Value =
                serde_json::from_str(&stdout(&runchart(&args, &[&file]))).unwrap();
            assert_eq!(json["units"], units, "{args:?}: {json}");
        }
    }
    // The other commands keep their documents as they were.
    let json: serde_json::Value = serde_json::from_str(&stdout(&runchart(
        &[
            "analyse", "--json", "--method", "wilson", "--metric", "review",
        ],
        &[&file],
    )))
    .unwrap();
    assert!(json.get("units").is_none(), "{json}");
}

#[test]
fn report_by_compact_prints_a_row_a_group_with_the_figures_of_the_long_form() {
    let dir = workdir("report-by-compact");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let long = stdout(&runchart(&["report", "--by", "group"], &[&file]));
    let output = runchart(&["report", "--by", "group", "--compact"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let compact = stdout(&output);
    let table: Vec<&str> = compact
        .split_once("says nothing about cause)\n")
        .unwrap()
        .1
        .lines()
        .collect();
    // Two lines of headings, a row a group, the counts, the metric left out
    // (the units of the slice are stated before the heading of the split).
    assert_eq!(table.len(), 6, "{compact}");
    assert!(
        table[0].contains("review v1") && table[0].contains("cost v1"),
        "{compact}"
    );
    for group in ["control", "treatment"] {
        let heading = format!("group = {group}");
        let row = table
            .iter()
            .find(|line| line.starts_with(&heading))
            .unwrap_or_else(|| panic!("{group}: {compact}"));
        let cells: Vec<&str> = row[heading.len()..]
            .split("  ")
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect();
        assert_eq!(cells.len(), 7, "{compact}");
        // The figures of the long form, word for word.
        let rate = long
            .lines()
            .find(|line| line.starts_with(&format!("review v1, {heading}: ")))
            .unwrap();
        assert!(
            rate.contains(&format!(
                "{}  rate {}  95% {}",
                cells[0], cells[1], cells[2]
            )),
            "{rate} against {compact}"
        );
        let cost = long
            .lines()
            .find(|line| line.starts_with(&format!("cost v1, {heading}: ")))
            .unwrap();
        assert!(
            cost.contains(&format!("n {}  median {}", cells[3], cells[4])),
            "{cost} against {compact}"
        );
        assert!(cost.contains(&format!("sum {}", cells[6])), "{cost}");
        assert!(cost.contains(&format!("p90 {}", cells[5])), "{cost}");
        assert_eq!(cells[0], "16/20", "{compact}");
    }
    assert_eq!(
        table[4],
        "over every group: review v1 units 40: counted 40, no judgement 0, absent value 0; \
         cost v1 units 40: counted 40, no judgement 0, absent value 0",
        "{compact}"
    );
    // A table is for text; with --json, and without --by, it is refused.
    let json = runchart(
        &["report", "--by", "group", "--compact", "--json"],
        &[&file],
    );
    assert_eq!(json.status.code(), Some(2));
    let alone = runchart(&["report", "--compact"], &[&file]);
    assert_eq!(alone.status.code(), Some(2));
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
    assert!(
        text.contains("\n    signals: 0; at the end: in control\n"),
        "{text}"
    );
    // The rate chart adds its statistic at the end: each failure is followed
    // by four successes, which bring it back to 0.
    assert!(
        text.contains("\n    signals: 0; at the end: in control, statistic 0.000\n"),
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
    // The chart goes on after its first signal and says what it saw.
    let line = text
        .lines()
        .find(|line| line.starts_with("    signals: "))
        .unwrap_or_else(|| panic!("no line of the signals: {text}"));
    assert!(line.contains(", latest at point "), "{line}");
    assert!(line.contains("; at the end: "), "{line}");
    let json = runchart(
        &[
            "chart",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let rate = &json["rows"][0];
    assert_eq!(rate["metric"], "review-pass", "{json}");
    // The first signal is kept where version 1 has it.
    assert_eq!(rate["state"], "signal", "{json}");
    assert_eq!(rate["rule"], "above_limit", "{json}");
    let signals = &rate["signals"];
    assert!(signals["count"].as_u64().unwrap() >= 1, "{json}");
    assert_eq!(signals["latest"]["rule"], "above_limit", "{json}");
    // The state at the end is a field of its own, in the words of a rate.
    let at_end = signals["at_end"]["state"].as_str().unwrap();
    assert!(matches!(at_end, "signal" | "in_control"), "{json}");
    assert!(signals["end_statistic"].is_number(), "{json}");
    // The chart of the value says no signal anywhere: in control here.
    let value = &json["rows"][1];
    assert_eq!(value["metric"], "cost", "{json}");
    assert_eq!(value["state"], "in_control", "{json}");
    assert_eq!(value["signals"]["at_end"]["state"], "in_control", "{json}");
    assert!(value["signals"].get("end_statistic").is_none(), "{json}");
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
        text.contains("difference (treatment - control): +100.0pt  95% ["),
        "{text}"
    );
    assert!(
        text.contains("median cost (treatment / control): "),
        "{text}"
    );
    // The change of the mean is given beside the ratio of the medians.
    assert!(
        text.contains("change of the mean cost (treatment against control): "),
        "{text}"
    );
    // No verdict line: the new line of the cost's units names "a verdict".
    assert!(!text.contains("verdict:"), "{text}");
    // Every unit has a verdict and a cost: all twenty of each group.
    assert!(
        text.contains("    cost over the units with both a verdict and the cost: control 20 of 20 judged and 20 carrying the cost; treatment 20 of 20 judged and 20 carrying the cost\n"),
        "{text}"
    );
    let json = runchart(
        &[
            "compare",
            "--json",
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
    let json = stdout(&json);
    assert!(json.contains("\"cost_ratio\": "), "{json}");
    assert!(json.contains("\"cost_mean_change\": "), "{json}");
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["rows"][0]["cost_units"]["other"]["with_both"], 20);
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

/// The definitions above, with analyses of the three shapes the methods of
/// this crate's own files read.
fn with_analyses() -> String {
    format!(
        r#"{DEFINITIONS}
[[analysis]]
metric = "review-pass"
method = "wilson"

[[analysis]]
metric = "review-pass"
method = "window-rule"
n = 10

[[analysis]]
metric = "review-pass"
method = "by-factor"
keys = ["group"]

[[analysis]]
experiment = "new-prompt"
method = "newcombe"
"#
    )
}

#[test]
fn analyse_runs_the_analyses_of_the_definitions() {
    let dir = workdir("analyse");
    let definitions = write(&dir, "definitions.toml", &with_analyses());
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &["analyse", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    // 32/40: the interval holds the baseline.
    assert!(text.contains("review-pass v1 wilson: "), "{text}");
    assert!(text.contains("(cannot_tell)"), "{text}");
    // The latest ten: 8 good of 10, not below 0.8.
    assert!(text.contains("review-pass v1 window-rule: "), "{text}");
    assert!(text.contains("(within)"), "{text}");
    assert!(text.contains("review-pass v1 by-factor"), "{text}");
    assert!(text.contains("    group = control:\n"), "{text}");
    assert!(text.contains("    group = treatment:\n"), "{text}");
    assert!(
        text.contains("note: the groups were split after the fact"),
        "{text}"
    );
    assert!(
        text.contains("review-pass v1 newcombe (experiment new-prompt), by group: treatment against control (groups assigned by the experiment)"),
        "{text}"
    );
    let json = runchart(
        &[
            "analyse",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let json = stdout(&json);
    assert!(json.contains("\"command\": \"analyse\""), "{json}");
    assert!(json.contains("\"method\": \"wilson\""), "{json}");
    assert!(json.contains("\"code\": \"within\""), "{json}");
}

#[test]
fn analyse_runs_bayes_and_utility_from_the_definitions() {
    let dir = workdir("analyse-bayes-utility");
    // The keys of these two methods are in the docs of their modules;
    // `value_metric` names the value metric whose change enters the utility.
    let definitions = write(
        &dir,
        "definitions.toml",
        &format!(
            r#"{DEFINITIONS}
[[analysis]]
metric = "review-pass"
method = "bayes"

[[analysis]]
experiment = "new-prompt"
method = "utility"
value_metric = "cost"
lambda = 0.1
"#
        ),
    );
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &["analyse", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("review-pass v1 bayes"), "{text}");
    assert!(
        text.contains(
            "review-pass v1 utility (experiment new-prompt), by group: treatment against control"
        ),
        "{text}"
    );
    let json = runchart(
        &[
            "analyse",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let json = stdout(&json);
    assert!(json.contains("\"method\": \"bayes\""), "{json}");
    assert!(json.contains("\"method\": \"utility\""), "{json}");
    assert!(json.contains("\"assignment\": \"experiment\""), "{json}");
}

#[test]
fn analyse_runs_one_method_ad_hoc_and_refuses_an_unknown_one() {
    let dir = workdir("analyse-ad-hoc");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 2 == 1),
    );
    let output = runchart(
        &[
            "analyse",
            "--method",
            "window-rule",
            "--metric",
            "review",
            "--param",
            "n=4",
            "--param",
            "rule=none-bad",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("review v1 window-rule: "), "{text}");
    assert!(text.contains("(some_bad)"), "{text}");
    let groups = runchart(
        &[
            "analyse",
            "--method",
            "newcombe",
            "--metric",
            "review",
            "--by",
            "group",
            "--reference",
            "control",
            "--other",
            "treatment",
        ],
        &[&file],
    );
    let text = stdout(&groups);
    assert!(text.contains("(groups split after the fact)"), "{text}");
    assert!(text.contains("other minus reference: +100.0pt"), "{text}");
    let unknown = runchart(
        &["analyse", "--method", "no-such", "--metric", "review"],
        &[&file],
    );
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains("no method named \"no-such\""),
        "{}",
        stderr(&unknown)
    );
}

#[test]
fn methods_lists_every_method_with_its_shape() {
    let output = runchart(&["methods"], &[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    for name in [
        "wilson",
        "cusum",
        "window-rule",
        "by-factor",
        "by-reason",
        "bayes",
        "utility",
    ] {
        assert!(
            text.lines()
                .any(|line| line.starts_with(&format!("{name} "))),
            "{name}: {text}"
        );
    }
    assert!(text.contains("a rate metric"), "{text}");
    // The line of `xmr` names its key for the baseline and what stands in
    // for it when the key is left out.
    let xmr = text
        .lines()
        .find(|line| line.starts_with("xmr "))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        xmr.contains("reference = { first = N } sets the baseline; without it, the first tenth of the series, at least 20 and at most 100 points, or half a shorter series"),
        "{xmr}"
    );
}

#[test]
fn a_small_value_in_a_finding_is_printed_as_report_prints_it() {
    let dir = workdir("small-values");
    // Two units, of the groups a and b, that cost 0.0004 and 0.004.
    let text = records_of(2, |index| {
        (["a", "b"][index], true, Some([0.0004, 0.004][index]))
    });
    let file = write(&dir, "records.jsonl", &text);
    let analyse = |extra: &[&str]| {
        let mut args = vec!["analyse", "--metric", "cost"];
        args.extend(extra);
        stdout(&runchart(&args, &[&file]))
    };
    // The two costs read apart, where both read 0.000.
    let by_group = analyse(&["--method", "value-by-factor"]);
    assert!(
        by_group.contains("    group = a:\n        count: 1\n        median: 0.000400\n"),
        "{by_group}"
    );
    assert!(
        by_group.contains("    group = b:\n        count: 1\n        median: 0.00400\n"),
        "{by_group}"
    );
    // The figures of the summary are those `report` prints.
    let summary = analyse(&["--method", "summary"]);
    for figure in ["median: 0.00220", "max: 0.00400", "sum: 0.00440"] {
        assert!(summary.contains(figure), "{figure}: {summary}");
    }
    let report = stdout(&runchart(&["report"], &[&file]));
    for figure in ["0.00220", "0.00400", "0.00440"] {
        assert!(report.contains(figure), "{figure}: {report}");
    }
    // The JSON names the unit, and the number is as it was.
    let json = analyse(&["--method", "summary", "--json"]);
    assert!(json.contains("\"unit\": \"amount\""), "{json}");
    assert!(json.contains("0.004"), "{json}");
}

#[test]
fn logit_names_the_level_that_separates_the_units_and_fits_when_none_does() {
    let dir = workdir("logit-separation");
    let logit = |file: &Path| {
        stdout(&runchart(
            &[
                "analyse",
                "--method",
                "logit",
                "--metric",
                "review",
                "--param",
                r#"variables=[{name="treatment",condition="group",equals="treatment"}]"#,
            ],
            &[file],
        ))
    };
    // Every unit of the treatment group (the odd ones) is good; half of the
    // control group is.
    let separated = write(
        &dir,
        "separated.jsonl",
        &records(40, two_groups, |unit| unit % 2 == 1 || unit % 4 == 0),
    );
    let text = logit(&separated);
    assert!(
        text.contains(
            "separation by treatment: all 20 units with group = treatment are good (30 good and 10 bad units fitted)"
        ),
        "{text}"
    );
    assert!(!text.contains("odds ratio"), "{text}");
    // One bad unit in the treatment group: a fit, with its odds ratio.
    let fitted = write(
        &dir,
        "fitted.jsonl",
        &records(40, two_groups, |unit| {
            unit != 1 && (unit % 2 == 1 || unit % 4 == 0)
        }),
    );
    let text = logit(&fitted);
    assert!(
        text.contains("    treatment:\n        odds ratio: "),
        "{text}"
    );
    assert!(!text.contains("separation"), "{text}");
}

#[test]
fn a_named_value_is_a_value_metric_and_its_absence_is_counted() {
    let dir = workdir("named-values");
    let text = [
        r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"implement","at":"2026-12-01T00:00:00Z","values":{"queue_wait":2.0}}"#,
        r#"{"v":1,"kind":"trial","id":"t2","unit":"u2","cell":"implement","at":"2026-12-01T00:01:00Z","values":{"queue_wait":{"absent":"lost"}}}"#,
        r#"{"v":1,"kind":"trial","id":"t3","unit":"u3","cell":"implement","at":"2026-12-01T00:02:00Z"}"#,
    ]
    .join("\n");
    let file = write(&dir, "records.jsonl", &text);
    let output = runchart(&["report"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    assert!(
        report.contains(
            "queue_wait v1: n 1  median 2.000  max 2.000  sum 2.000  mean 2.000  p90 2.000  (units 3: counted 1, no judgement 0, absent value 2)"
        ),
        "{report}"
    );
    let bad = write(
        &dir,
        "bad.jsonl",
        r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"implement","at":"2026-12-01T00:00:00Z","values":{"queue_wait":"long"}}"#,
    );
    let output = runchart(&["report"], &[&bad]);
    assert_eq!(output.status.code(), Some(3));
    assert!(
        stderr(&output).contains("\"queue_wait\""),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_bad_units_are_broken_down_by_reason() {
    let dir = workdir("reasons");
    let mut text = String::new();
    for (unit, verdict, reason) in [
        (0, "bad", Some("spec")),
        (1, "bad", Some("spec")),
        (2, "bad", None),
        (3, "good", None),
    ] {
        let at = format!("2026-12-01T00:0{unit}:00Z");
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}"}}"#
        )
        .unwrap();
        let reason = reason.map_or_else(String::new, |reason| format!(r#","reason":"{reason}""#));
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"{verdict}"{reason},"at":"{at}"}}"#
        )
        .unwrap();
    }
    let file = write(&dir, "records.jsonl", &text);
    let output = runchart(
        &["analyse", "--method", "by-reason", "--metric", "review"],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("review v1 by-reason"), "{text}");
    assert!(text.contains("    bad: 3/4\n"), "{text}");
    assert!(text.contains("    spec:\n        units: 2\n"), "{text}");
    assert!(
        text.contains("    no reason recorded:\n        units: 1\n"),
        "{text}"
    );
}

#[test]
fn a_cost_comes_from_token_usage_and_a_price_table() {
    let dir = workdir("usage");
    let records = [
        r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"implement","run":"r1","at":"2026-12-01T00:00:00Z"}"#,
        r#"{"v":1,"kind":"trial","id":"t2","unit":"u2","cell":"implement","run":"r2","at":"2026-12-01T00:01:00Z"}"#,
    ]
    .join("\n");
    let file = write(&dir, "records.jsonl", &records);
    let usage = write(
        &dir,
        "usage.jsonl",
        &[
            r#"{"v":1,"run":"r1","model":"m-large","input":1000000}"#,
            r#"{"v":1,"run":"r2","model":"m-unknown","output":10}"#,
        ]
        .join("\n"),
    );
    let prices = write(
        &dir,
        "prices.json",
        r#"{"v":1,"cache_write_multiplier":1.25,"models":{"m-large":{"input":3.0,"output":15.0,"cache_read":0.3}}}"#,
    );
    let output = runchart(
        &[
            "report",
            "--usage",
            usage.to_str().unwrap(),
            "--prices",
            prices.to_str().unwrap(),
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("cost v1: n 1  median 3.000"), "{text}");
    assert!(
        text.contains(
            "no cost for the run r2: the price table holds no price for the model m-unknown"
        ),
        "{text}"
    );
    let alone = runchart(&["report", "--usage", usage.to_str().unwrap()], &[&file]);
    assert_eq!(alone.status.code(), Some(2));
    assert!(stderr(&alone).contains("--prices"), "{}", stderr(&alone));
    let both = runchart(
        &[
            "report",
            "--costs",
            usage.to_str().unwrap(),
            "--usage",
            usage.to_str().unwrap(),
            "--prices",
            prices.to_str().unwrap(),
        ],
        &[&file],
    );
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn report_by_a_condition_gives_every_metric_for_each_group() {
    let dir = workdir("report-by");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(&["report", "--by", "group"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "by group (groups split after the fact: a difference here says nothing about cause)"
        ),
        "{text}"
    );
    // The bad units are 0, 5, 10, ..., 35: four of each group.
    assert!(text.contains("review v1, group = control: 16/20"), "{text}");
    assert!(
        text.contains("review v1, group = treatment: 16/20"),
        "{text}"
    );
    assert!(text.contains("cost v1, group = control: n 20"), "{text}");
    let json = runchart(&["report", "--json", "--by", "group"], &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    // Three metrics (review, cost, duration), two groups.
    assert_eq!(json["rows"].as_array().unwrap().len(), 6, "{json}");
    assert_eq!(json["by"]["assignment"], "after_the_fact", "{json}");
    // Both groups have 20 units: with --min-units 25 both are folded.
    let folded = runchart(&["report", "--by", "group", "--min-units", "25"], &[&file]);
    let text = stdout(&folded);
    assert!(
        text.contains("review v1, group: other (2 values): 32/40"),
        "{text}"
    );
    let alone = runchart(&["report", "--min-units", "2"], &[&file]);
    assert_eq!(alone.status.code(), Some(2));
}

#[test]
fn since_and_until_select_the_units_by_their_time() {
    let dir = workdir("since-until");
    // Unit n at 2026-12-01T00:nn:00Z.
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &[
            "report",
            "--since",
            "2026-12-01T00:10:00Z",
            "--until",
            "2026-12-01T00:30:00Z",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    // Units 10 to 29: 10, 15, 20 and 25 are bad.
    assert!(text.contains("review v1: 16/20"), "{text}");
    assert!(
        text.contains("slice: since=2026-12-01T00:10:00Z, until=2026-12-01T00:30:00Z"),
        "{text}"
    );
    // A date is the start of that day at the offset: 2026-11-30T15:00Z,
    // written back as the date that was given.
    let dated = runchart(
        &["report", "--since", "2026-12-01", "--utc-offset", "+09:00"],
        &[&file],
    );
    let text = stdout(&dated);
    assert!(text.contains("review v1: 32/40"), "{text}");
    assert!(
        text.contains("slice: since=2026-12-01T00:00:00+09:00, utc offset=+09:00"),
        "{text}"
    );
    let bad = runchart(&["report", "--since", "tomorrow"], &[&file]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(stderr(&bad).contains("--since takes"), "{}", stderr(&bad));
    let backwards = runchart(
        &["report", "--since", "2026-12-02", "--until", "2026-12-01"],
        &[&file],
    );
    assert_eq!(backwards.status.code(), Some(1));
}

/// Three units on 2026-11-30 at 20:00 UTC (two good), four on 2026-12-02
/// (all good).
fn two_months() -> String {
    let mut text = String::new();
    for (unit, (day, good)) in [
        ("2026-11-30", true),
        ("2026-11-30", true),
        ("2026-11-30", false),
        ("2026-12-02", true),
        ("2026-12-02", true),
        ("2026-12-02", true),
        ("2026-12-02", true),
    ]
    .into_iter()
    .enumerate()
    {
        let at = format!("{day}T20:00:0{unit}Z");
        let verdict = if good { "good" } else { "bad" };
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}","cost":1.0}}"#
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

/// Eight units, all judged good: three on a Monday (two at 09h, one at
/// 23h), one on a Wednesday at 09h, four on a Sunday at 14h (UTC).
fn a_week_of_work() -> String {
    let mut text = String::new();
    for (unit, at) in [
        "2026-12-14T09:10:00Z",
        "2026-12-14T09:50:00Z",
        "2026-12-14T23:30:00Z",
        "2026-12-16T09:00:00Z",
        "2026-12-20T14:00:00Z",
        "2026-12-20T14:30:00Z",
        "2026-12-20T14:40:00Z",
        "2026-12-20T14:50:00Z",
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}"}}"#
        )
        .unwrap();
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"good","at":"{at}"}}"#
        )
        .unwrap();
    }
    text
}

#[test]
fn the_days_are_rows_in_the_order_of_the_date() {
    // Three days, the middle one with the most units and the first with
    // the fewest: by count the order would be 02, 03, 01.
    let mut text = String::new();
    for (unit, day) in [1, 2, 2, 2, 3, 3].into_iter().enumerate() {
        let at = format!("2026-12-{day:02}T10:{unit:02}:00Z");
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}","conditions":{{"model":"m{day}"}}}}"#
        )
        .unwrap();
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"good","at":"{at}"}}"#
        )
        .unwrap();
    }
    let dir = workdir("days-in-order");
    let file = write(&dir, "records.jsonl", &text);

    let output = runchart(&["report", "--by", "@day"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let by_day = stdout(&output);
    assert!(
        in_order(
            &by_day,
            &[
                "review v1, @day = 2026-12-01: 1/1",
                "review v1, @day = 2026-12-02: 3/3",
                "review v1, @day = 2026-12-03: 2/2",
            ]
        ),
        "{by_day}"
    );
    let by_factor = stdout(&runchart(
        &[
            "analyse",
            "--method",
            "by-factor",
            "--metric",
            "review",
            "--param",
            r#"keys=["@day"]"#,
        ],
        &[&file],
    ));
    assert!(
        in_order(
            &by_factor,
            &[
                "@day = 2026-12-01:",
                "@day = 2026-12-02:",
                "@day = 2026-12-03:",
            ]
        ),
        "{by_factor}"
    );
    // A recorded condition keeps its order: most units first.
    let by_model = stdout(&runchart(&["report", "--by", "model"], &[&file]));
    assert!(
        in_order(
            &by_model,
            &[
                "review v1, model = m2: 3/3",
                "review v1, model = m3: 2/2",
                "review v1, model = m1: 1/1",
            ]
        ),
        "{by_model}"
    );
}

/// Whether the texts are found in this order, each after the one before.
fn in_order(text: &str, wanted: &[&str]) -> bool {
    let mut from = 0;
    wanted.iter().all(|part| match text[from..].find(part) {
        Some(at) => {
            from += at + part.len();
            true
        }
        None => false,
    })
}

#[test]
fn the_hour_and_the_weekday_are_keys_shown_in_clock_and_week_order() {
    let dir = workdir("hour-weekday");
    let file = write(&dir, "records.jsonl", &a_week_of_work());

    // By count the order would be Sunday (4), Monday (3), Wednesday (1).
    let output = runchart(&["report", "--by", "@weekday"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        in_order(
            &text,
            &[
                "review v1, @weekday = Monday: 3/3",
                "review v1, @weekday = Wednesday: 1/1",
                "review v1, @weekday = Sunday: 4/4",
            ]
        ),
        "{text}"
    );
    // By count the order would be 14 (4), 09 (3), 23 (1).
    let text = stdout(&runchart(&["report", "--by", "@hour"], &[&file]));
    assert!(
        in_order(
            &text,
            &[
                "review v1, @hour = 09: 3/3",
                "review v1, @hour = 14: 4/4",
                "review v1, @hour = 23: 1/1",
            ]
        ),
        "{text}"
    );
    // At +09:00 the Monday evening is Tuesday morning, at 08h.
    let shifted = stdout(&runchart(
        &["report", "--by", "@weekday", "--utc-offset", "+09:00"],
        &[&file],
    ));
    assert!(
        in_order(
            &shifted,
            &[
                "@weekday = Monday: 2/2",
                "@weekday = Tuesday: 1/1",
                "@weekday = Wednesday: 1/1",
                "@weekday = Sunday: 4/4",
            ]
        ),
        "{shifted}"
    );
    // The keys select as the other derived keys do.
    let monday = stdout(&runchart(
        &["report", "--where", "@weekday=Monday"],
        &[&file],
    ));
    assert!(monday.contains("review v1: 3/3  "), "{monday}");
    let morning = stdout(&runchart(&["report", "--where", "@hour=09"], &[&file]));
    assert!(morning.contains("review v1: 3/3  "), "{morning}");
    // A method takes them as a factor, in the same order.
    let by_factor = stdout(&runchart(
        &[
            "analyse",
            "--method",
            "by-factor",
            "--metric",
            "review",
            "--param",
            r#"keys=["@weekday"]"#,
        ],
        &[&file],
    ));
    assert!(
        in_order(
            &by_factor,
            &[
                "@weekday = Monday:",
                "@weekday = Wednesday:",
                "@weekday = Sunday:"
            ]
        ),
        "{by_factor}"
    );

    // An hour or a weekday recurs: it is no period to chart a rate over.
    let chart = runchart(
        &["chart", "--metric", "review", "--param", "period=@hour"],
        &[&file],
    );
    assert_ne!(chart.status.code(), Some(0), "{}", stdout(&chart));
    assert!(
        stderr(&chart).contains("\"@day\", \"@week\" or \"@month\""),
        "{}",
        stderr(&chart)
    );
}

#[test]
fn where_value_selects_units_by_a_value_and_counts_those_without_it() {
    let dir = workdir("where-value");
    let mut text = String::new();
    // u0 costs 1, u1 costs 3 over two trials, u2 costs 5, u3 has no cost.
    for (trial, unit, cost) in [
        (0, 0, Some("1.0")),
        (1, 1, Some("1.0")),
        (2, 1, Some("2.0")),
        (3, 2, Some("5.0")),
        (4, 3, None),
    ] {
        let cost = cost.map_or_else(String::new, |cost| format!(r#","cost":{cost}"#));
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{trial}","unit":"u{unit}","cell":"implement","at":"2026-12-01T00:0{trial}:00Z"{cost}}}"#
        )
        .unwrap();
    }
    let file = write(&dir, "records.jsonl", &text);

    let output = runchart(&["report", "--where-value", "cost>=3"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    assert!(report.starts_with("slice: value cost>=3\n"), "{report}");
    assert!(
        report.contains("units with no value cost to compare, left out by value cost>=3: 1\n"),
        "{report}"
    );
    // The unit of two trials is compared by their sum.
    assert!(report.contains("cost v1: n 2  median 4.000  "), "{report}");

    // Two comparisons both hold; every unit has a count of trials.
    let both = stdout(&runchart(
        &[
            "report",
            "--where-value",
            "cost<5",
            "--where-value",
            "@trials>=2",
        ],
        &[&file],
    ));
    assert!(
        both.starts_with("slice: value cost<5, value @trials>=2\n"),
        "{both}"
    );
    assert!(both.contains("cost v1: n 1  median 3.000  "), "{both}");
    // The other commands take the option and name it in their slice.
    let by = stdout(&runchart(
        &["report", "--by", "@day", "--where-value", "cost>1"],
        &[&file],
    ));
    assert!(by.starts_with("slice: value cost>1\n"), "{by}");
    assert!(
        by.contains("units with no value cost to compare, left out by value cost>1: 1\n"),
        "{by}"
    );

    // Every command states the units left out, and the JSON carries them.
    let chart = stdout(&runchart(
        &["chart", "--metric", "cost", "--where-value", "cost>=3"],
        &[&file],
    ));
    assert!(
        chart.starts_with("slice: value cost>=3\n")
            && chart
                .contains("units with no value cost to compare, left out by value cost>=3: 1\n"),
        "{chart}"
    );
    let json = stdout(&runchart(
        &["report", "--json", "--where-value", "cost>=3"],
        &[&file],
    ));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["slice"], "value cost>=3", "{json}");
    assert_eq!(
        json["input"]["units_without_value"],
        serde_json::json!([{"value": "cost", "comparison": "value cost>=3", "units": 1}]),
        "{json}"
    );
    // Without a comparison the key is left out.
    let plain = stdout(&runchart(&["report", "--json"], &[&file]));
    let plain: serde_json::Value = serde_json::from_str(&plain).unwrap();
    assert!(
        plain["input"].get("units_without_value").is_none(),
        "{plain}"
    );

    let bad = runchart(&["report", "--where-value", "cost=3"], &[&file]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        stderr(&bad).contains("--where-value takes NAME>=N, NAME>N, NAME<=N or NAME<N"),
        "{}",
        stderr(&bad)
    );
}

#[test]
fn the_help_of_where_value_names_a_value_that_cannot_be_misread_and_the_four_comparisons() {
    // Every command that takes a slice shows the option the same way, in
    // the long help and the short one.
    let commands = ["report", "chart", "compare", "analyse", "agree"];
    for (command, flag) in commands
        .into_iter()
        .flat_map(|command| [(command, "--help"), (command, "-h")])
    {
        let output = runchart(&[command, flag], &[]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let help = stdout(&output);
        // The name of the value, between the brackets the help adds, holds
        // no bracket of its own.
        assert!(help.contains("--where-value <BOUND>"), "{command}: {help}");
        assert!(!help.contains("<NAME>=N>"), "{command}: {help}");
        // The text of the option, whatever the width it was wrapped at.
        let text: String = help
            .split_once("--where-value <BOUND>")
            .unwrap()
            .1
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            text.contains("NAME>=N, NAME>N, NAME<=N or NAME<N"),
            "{command}: {help}"
        );
        assert!(text.contains("'cost>=10'"), "{command}: {help}");
    }
}

#[test]
fn compare_by_month_compares_two_periods_as_two_groups() {
    let dir = workdir("compare-month");
    let file = write(&dir, "records.jsonl", &two_months());
    let by_month = [
        "compare",
        "--by",
        "@month",
        "--reference",
        "2026-11",
        "--other",
        "2026-12",
        "--metric",
        "review",
    ];
    let output = runchart(&by_month, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("by @month: 2026-12 against 2026-11"),
        "{text}"
    );
    assert!(text.contains("groups split after the fact"), "{text}");
    assert!(text.contains("    2026-11: 2/3"), "{text}");
    assert!(text.contains("    2026-12: 4/4"), "{text}");
    // At +09:00 the evening of 11-30 is in December.
    let mut shifted = by_month.to_vec();
    shifted.extend(["--utc-offset", "+09:00"]);
    let text = stdout(&runchart(&shifted, &[&file]));
    assert!(text.contains("    2026-11: 0/0"), "{text}");
    assert!(text.contains("    2026-12: 6/7"), "{text}");
    // An unknown derived key is refused with the keys there are.
    let unknown = runchart(&["report", "--by", "@year"], &[&file]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains("@day, @week, @month, @hour and @weekday"),
        "{}",
        stderr(&unknown)
    );
    // A record with a condition that starts with @ is unread.
    let marked = write(
        &dir,
        "marked.jsonl",
        r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"implement","at":"2026-12-01T00:00:00Z","conditions":{"@month":"2026-01"}}"#,
    );
    let output = runchart(&["report"], &[&marked]);
    assert_eq!(output.status.code(), Some(3));
    assert!(
        stderr(&output).contains("\"@month\""),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_window_split_at_a_date_compares_the_units_before_with_those_from_it_on() {
    let dir = workdir("window-split");
    let file = write(&dir, "records.jsonl", &two_months());
    let split = |extra: &[&str]| {
        let mut args = vec![
            "analyse",
            "--method",
            "window-compare",
            "--metric",
            "review",
        ];
        args.extend(extra);
        runchart(&args, &[&file])
    };
    let output = split(&["--param", "split=2026-12-01"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("    from 2026-12-01T00:00:00Z:\n        good: 4/4\n"),
        "{text}"
    );
    assert!(
        text.contains("    before 2026-12-01T00:00:00Z:\n        good: 2/3\n"),
        "{text}"
    );
    let difference = |text: &str| -> Option<String> {
        text.lines()
            .find(|line| line.contains("latest minus before"))
            .map(str::to_owned)
    };
    assert!(difference(&text).is_some(), "{text}");
    // `compare --split-at` of the same moment reads the same two rates, 4/4
    // against 2/3, and prints their difference as the same figure in the
    // same unit: a third, in points.
    let compared = runchart(
        &["compare", "--split-at", "2026-12-01", "--metric", "review"],
        &[&file],
    );
    assert_eq!(compared.status.code(), Some(0), "{}", stderr(&compared));
    let compared = stdout(&compared);
    let of_compare = compared
        .lines()
        .find_map(|line| line.strip_prefix("    difference (from it on - before): "))
        .and_then(|rest| rest.split_once("  95% ["))
        .map(|(figure, _)| figure.to_owned());
    let of_window = difference(&text)
        .and_then(|line| line.split_once(": ").map(|(_, figure)| figure.to_owned()));
    assert_eq!(of_compare.as_deref(), Some("+33.3pt"), "{compared}");
    assert_eq!(of_compare, of_window, "{compared}\n{text}");
    // The ends of the interval are in points too.
    assert!(
        compared.lines().any(|line| {
            line.starts_with("    difference (from it on - before): +33.3pt  95% [")
                && line.matches("pt").count() == 3
                && line.ends_with("pt]")
        }),
        "{compared}"
    );
    // Each JSON names the unit of its figure: `compare` gives the
    // difference as a proportion, as it gives the rates, and the finding
    // gives it in points.
    let json: serde_json::Value = serde_json::from_str(&stdout(&runchart(
        &[
            "compare",
            "--json",
            "--split-at",
            "2026-12-01",
            "--metric",
            "review",
        ],
        &[&file],
    )))
    .unwrap();
    let of_compare = &json["rows"][0]["difference"];
    assert_eq!(of_compare["unit"], "proportion", "{json}");
    let proportion = of_compare["value"].as_f64().unwrap();
    assert!((proportion - 1.0 / 3.0).abs() < 1e-9, "{json}");
    let json: serde_json::Value =
        serde_json::from_str(&stdout(&split(&["--param", "split=2026-12-01", "--json"]))).unwrap();
    let of_window = json["rows"][0]["figures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|figure| figure["label"] == "latest minus before")
        .unwrap_or_else(|| panic!("{json}"));
    assert_eq!(of_window["unit"], "points", "{json}");
    let points = of_window["value"].as_f64().unwrap();
    assert!((points - proportion * 100.0).abs() < 1e-9, "{json}");
    // At +09:00 the date starts in the afternoon of 11-30 in UTC: every
    // unit is from it on, and nothing is compared.
    let shifted = stdout(&split(&[
        "--param",
        "split=2026-12-01",
        "--utc-offset",
        "+09:00",
    ]));
    assert!(shifted.contains("too few: 0 of the 1 needed"), "{shifted}");
    assert!(
        shifted.contains("no unit before 2026-12-01T00:00:00+09:00"),
        "{shifted}"
    );
    assert_eq!(difference(&shifted), None, "{shifted}");
    // The same points in each window give the same figure, whether they are
    // parted by a moment or by a count worked out by hand with --until: the
    // first four units, two on each side.
    let until = ["--until", "2026-12-02T20:00:04Z"];
    let mut by_moment = until.to_vec();
    by_moment.extend(["--param", "split=2026-11-30T20:00:02Z"]);
    let mut by_count = until.to_vec();
    by_count.extend(["--param", "n=2"]);
    let (by_moment, by_count) = (stdout(&split(&by_moment)), stdout(&split(&by_count)));
    assert!(by_moment.contains("good: 1/2"), "{by_moment}");
    assert!(difference(&by_moment).is_some(), "{by_moment}");
    assert_eq!(difference(&by_moment), difference(&by_count));
    // A unit is placed by the moment of its point: one tried before the
    // date and judged after it is on the side from the date on.
    let mut late = two_months();
    late.push_str(concat!(
        r#"{"v":1,"kind":"trial","id":"t7","unit":"u7","cell":"implement","at":"2026-11-30T21:00:00Z"}"#,
        "\n",
        r#"{"v":1,"kind":"judgement","lens":"review","unit":"u7","verdict":"good","at":"2026-12-03T00:00:00Z"}"#,
        "\n",
    ));
    let late_file = write(&dir, "late.jsonl", &late);
    let judged_late = stdout(&runchart(
        &[
            "analyse",
            "--method",
            "window-compare",
            "--metric",
            "review",
            "--param",
            "split=2026-12-01",
        ],
        &[&late_file],
    ));
    assert!(
        judged_late.contains("    from 2026-12-01T00:00:00Z:\n        good: 5/5\n"),
        "{judged_late}"
    );
    assert!(
        judged_late.contains("    before 2026-12-01T00:00:00Z:\n        good: 2/3\n"),
        "{judged_late}"
    );
    // A count beside the moment is refused.
    let both = split(&["--param", "split=2026-12-01", "--param", "n=3"]);
    assert_eq!(both.status.code(), Some(1), "{}", stderr(&both));
    assert!(
        stderr(&both).contains("a moment with no \"n\" beside it"),
        "{}",
        stderr(&both)
    );
}

#[test]
fn by_factor_cuts_a_value_into_the_ranges_of_its_cut_points() {
    let dir = workdir("by-factor-bins");
    // Seven units: costs 1 to 6 and one with no cost; the unit of cost 5 is
    // bad.
    let text = records_of(7, |index| {
        let cost = (index < 6).then_some(index as f64 + 1.0);
        ("a", index != 4, cost)
    });
    let file = write(&dir, "records.jsonl", &text);
    let by_factor = |bins: &str| {
        runchart(
            &[
                "analyse",
                "--method",
                "by-factor",
                "--metric",
                "review",
                "--param",
                "keys=[]",
                "--param",
                bins,
            ],
            &[&file],
        )
    };
    let output = by_factor("bins={cost=[2,4]}");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    // A cost at a cut point is in the range above it, and the rows add up
    // to the seven units.
    for part in [
        "    cost < 2:\n        good: 1/1\n",
        "    cost >= 2 and < 4:\n        good: 2/2\n",
        "    cost >= 4:\n        good: 2/3\n",
        "    cost: not recorded:\n        good: 1/1\n",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(text.contains("cost: highest minus lowest"), "{text}");
    assert!(
        text.contains("note: the groups were split after the fact"),
        "{text}"
    );
    // The units of a range are those the slice by its bounds selects.
    let sliced = stdout(&runchart(
        &[
            "analyse",
            "--method",
            "wilson",
            "--metric",
            "review",
            "--where-value",
            "cost>=4",
        ],
        &[&file],
    ));
    assert!(sliced.contains("2/3"), "{sliced}");
    // Cut points that do not rise are refused.
    let refused = by_factor("bins={cost=[4,2]}");
    assert_eq!(refused.status.code(), Some(1), "{}", stderr(&refused));
    assert!(
        stderr(&refused).contains("each above the one before"),
        "{}",
        stderr(&refused)
    );
}

#[test]
fn analyse_compact_prints_a_finding_and_each_part_on_one_line() {
    let dir = workdir("analyse-compact");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let args = [
        "analyse",
        "--method",
        "by-factor",
        "--metric",
        "review",
        "--param",
        r#"keys=["group"]"#,
    ];
    let full = stdout(&runchart(&args, &[&file]));
    assert!(
        full.contains("    group = control:\n        good: 16/20\n"),
        "{full}"
    );
    let mut compact_args = args.to_vec();
    compact_args.push("--compact");
    let output = runchart(&compact_args, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let compact = stdout(&output);
    assert!(
        compact.contains("review v1 by-factor: units 40, group: highest minus lowest +0.0pt\n"),
        "{compact}"
    );
    assert!(
        compact.contains("\n    group = control: good 16/20, rate 0.800, interval 95% ["),
        "{compact}"
    );
    assert!(compact.lines().count() < full.lines().count(), "{compact}");
    let mut with_json = compact_args.clone();
    with_json.push("--json");
    let both = runchart(&with_json, &[&file]);
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn chart_signals_lists_every_signal_and_its_episodes() {
    let dir = workdir("chart-signals");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit < 30),
    );
    let plain = runchart(
        &[
            "chart",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let plain = stdout(&plain);
    assert!(!plain.contains("signal_list"), "{plain}");
    assert!(!plain.contains("episodes"), "{plain}");
    let args = [
        "chart",
        "--signals",
        "--definitions",
        definitions.to_str().unwrap(),
    ];
    let output = runchart(&args, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    let listed = text
        .lines()
        .filter(|line| line.starts_with("    signal ") && line.contains(": point "))
        .count();
    assert!(listed >= 1, "{text}");
    assert!(
        text.contains("    episodes of signals fewer than 20 points apart: "),
        "{text}"
    );
    // The chart of the value lists points to look at: none here.
    assert!(
        text.contains("    episodes of points to look at fewer than 20 points apart: 0\n"),
        "{text}"
    );
    let mut with_json = args.to_vec();
    with_json.push("--json");
    let json = runchart(&with_json, &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let rate = &json["rows"][0];
    let count = rate["signals"]["count"].as_u64().unwrap();
    assert_eq!(rate["signal_list"].as_array().unwrap().len() as u64, count);
    assert_eq!(listed as u64, count);
    let in_episodes: u64 = rate["episodes"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|episode| episode["count"].as_u64().unwrap())
        .sum();
    assert_eq!(in_episodes, count);
    assert_eq!(rate["episodes"]["gap"], 20);
    let value = &json["rows"][1];
    assert!(value["points_to_look_at"].is_array(), "{json}");
    assert!(value.get("signal_list").is_none(), "{json}");
    let gap = runchart(&["chart", "--episode-gap", "5"], &[&file]);
    assert_eq!(gap.status.code(), Some(2));
}

#[test]
fn a_table_is_a_parameter_on_the_command_line() {
    let dir = workdir("param-table");
    let file = write(
        &dir,
        "records.jsonl",
        &records(40, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &[
            "analyse",
            "--method",
            "xmr",
            "--metric",
            "cost",
            "--param",
            "reference={first=100}",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    // Forty points and a reference of 100: too few, and it ran.
    assert!(
        text.contains("cost v1 xmr: too few: 40 of the 101 needed"),
        "{text}"
    );
    let output = runchart(
        &[
            "analyse",
            "--method",
            "xmr",
            "--metric",
            "cost",
            "--param",
            "reference={first=10}",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("    reference points: 10\n"));
    // With no reference the method takes the default baseline, the one
    // `chart --metric` takes: of 40 points the 20 a tenth is held at, which
    // is half the series. The finding says where the baseline came from.
    let output = runchart(
        &["analyse", "--method", "xmr", "--metric", "cost"],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("    reference points: 20\n"), "{text}");
    assert!(
        text.contains(
            "    note: no reference was given: the baseline is the first 20 points (a tenth of the series, at least 20); give reference = { first = N } to fix it\n"
        ),
        "{text}"
    );
    let chart = stdout(&runchart(&["chart", "--metric", "cost"], &[&file]));
    assert!(
        chart.contains("\n    baseline: 20 points (a tenth of the series, at least 20), "),
        "{chart}"
    );
}

/// The output without its line `input:`, which counts the lines read.
fn figures_of(output: &Output) -> Vec<String> {
    stdout(output)
        .lines()
        .filter(|line| !line.starts_with("input: "))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_repeated_trial_is_ignored_with_a_notice_and_the_figures_are_those_of_the_clean_file() {
    let dir = workdir("repeated-trial");
    let clean_text = records(3, two_groups, |unit| unit != 1);
    let clean = write(&dir, "clean.jsonl", &clean_text);
    // The first line, the trial t0, written again at the end: line 7.
    let first_line = clean_text.lines().next().unwrap();
    let repeated = write(
        &dir,
        "records.jsonl",
        &format!("{clean_text}{first_line}\n"),
    );
    let before = runchart(&["report"], &[&clean]);
    assert_eq!(before.status.code(), Some(0), "{}", stderr(&before));
    let output = runchart(&["report"], &[&repeated]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(figures_of(&output), figures_of(&before));
    assert!(
        stdout(&output).contains(
            "input: 6 lines read, 1 unread (of them 1 the same trial again, 0 another trial under a used id)"
        ),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output).starts_with("1 line not read: the same trial again; it is ignored (at "),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("records.jsonl:7 (the trial t0 of line 1))\n"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).ends_with(
            "\n1 line was not read (of them 1 the same trial again, 0 another trial under a used id)\n"
        ),
        "{}",
        stderr(&output)
    );
    let json = runchart(&["report", "--json"], &[&repeated]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["input"]["repeated_trials"], 1, "{json}");
    assert!(json["input"].get("conflicting_trials").is_none(), "{json}");
}

#[test]
fn another_trial_under_a_used_id_is_not_read_and_names_the_line_of_the_first() {
    let dir = workdir("conflicting-trial");
    let clean_text = records(3, two_groups, |unit| unit != 1);
    let clean = write(&dir, "clean.jsonl", &clean_text);
    // The id t0 of line 1, on a trial of another unit with another cost.
    let conflict = r#"{"v":1,"kind":"trial","id":"t0","unit":"u9","cell":"implement","at":"2026-12-01T05:00:00Z","cost":9.0}"#;
    let file = write(&dir, "records.jsonl", &format!("{clean_text}{conflict}\n"));
    let before = runchart(&["report"], &[&clean]);
    let output = runchart(&["report"], &[&file]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    // The first stands: the same figures, u9 and its cost read nowhere.
    assert_eq!(figures_of(&output), figures_of(&before));
    assert!(
        stdout(&output)
            .contains("(of them 0 the same trial again, 1 another trial under a used id)"),
        "{}",
        stdout(&output)
    );
    assert!(
        stderr(&output)
            .starts_with("1 line not read: another trial with the id of an earlier one; "),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("records.jsonl:7 (the id t0 of line 1))\n"),
        "{}",
        stderr(&output)
    );
    // Every line keeps its full reason, with the id, under `--unread all`.
    let all = runchart(&["report", "--unread", "all"], &[&file]);
    assert!(
        stderr(&all)
            .contains("records.jsonl:7: not read: another trial with the id of line 1 (t0)"),
        "{}",
        stderr(&all)
    );
}

#[test]
fn the_lines_that_reuse_different_ids_are_one_entry_of_the_notice() {
    let dir = workdir("conflicting-trials-many");
    // Four units: the trials t0 to t3 on the lines 1, 3, 5 and 7.
    let clean_text = records(4, two_groups, |unit| unit != 1);
    let clean = write(&dir, "clean.jsonl", &clean_text);
    // Four more lines, each another trial under one of the ids t0 to t3.
    let mut text = clean_text;
    for id in 0..4 {
        text.push_str(&format!(
            r#"{{"v":1,"kind":"trial","id":"t{id}","unit":"u9{id}","cell":"implement","at":"2026-12-01T05:00:00Z"}}"#
        ));
        text.push('\n');
    }
    let file = write(&dir, "records.jsonl", &text);
    let before = runchart(&["report"], &[&clean]);
    let output = runchart(&["report"], &[&file]);
    // The exit code and the figures are as for one such line.
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(figures_of(&output), figures_of(&before));
    let notice = stderr(&output);
    // One entry for the four lines, then the closing count: two lines.
    assert_eq!(notice.lines().count(), 2, "{notice}");
    assert!(
        notice.starts_with("4 lines not read: another trial with the id of an earlier one; "),
        "{notice}"
    );
    // The first three are named, each with its own id and first line.
    for id in 0..3 {
        assert!(
            notice.contains(&format!(
                "records.jsonl:{} (the id t{id} of line {})",
                9 + id,
                1 + 2 * id
            )),
            "{notice}"
        );
    }
    assert!(notice.contains(" and 1 more)\n"), "{notice}");
    assert!(
        notice.ends_with("; --unread all lists every line\n"),
        "{notice}"
    );
    // The JSON gives every line its reason and the kind it is counted by.
    let json = runchart(&["report", "--json"], &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let unread = json["input"]["unread"].as_array().unwrap();
    assert_eq!(unread.len(), 4, "{json}");
    let kinds: std::collections::BTreeSet<&str> = unread
        .iter()
        .map(|line| line["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.len(), 1, "{json}");
    let reasons: std::collections::BTreeSet<&str> = unread
        .iter()
        .map(|line| line["reason"].as_str().unwrap())
        .collect();
    assert_eq!(reasons.len(), 4, "{json}");
}

/// Twelve cases done in both groups: both good in c0 to c3, better in
/// treatment in c4 to c9, both bad in c10 and c11.
fn paired_records(with_case: bool) -> String {
    let mut text = String::new();
    for case in 0..12 {
        for (group, good) in [("control", case < 4), ("treatment", case < 10)] {
            let unit = format!("{group}-{case}");
            let at = format!(
                "2026-12-01T{:02}:{:02}:00Z",
                case,
                usize::from(group == "treatment")
            );
            let case_key = if with_case {
                format!(r#","case":"c{case}""#)
            } else {
                String::new()
            };
            writeln!(
                text,
                r#"{{"v":1,"kind":"trial","id":"t-{unit}","unit":"{unit}","cell":"implement","at":"{at}","conditions":{{"group":"{group}"}}{case_key}}}"#
            )
            .unwrap();
            let verdict = if good { "good" } else { "bad" };
            writeln!(
                text,
                r#"{{"v":1,"kind":"judgement","lens":"review","unit":"{unit}","verdict":"{verdict}","at":"{at}"}}"#
            )
            .unwrap();
        }
    }
    text
}

#[test]
fn analyse_paired_pairs_two_groups_split_by_hand_by_their_cases() {
    let dir = workdir("paired");
    let file = write(&dir, "records.jsonl", &paired_records(true));
    let args = [
        "analyse",
        "--method",
        "paired",
        "--metric",
        "review",
        "--by",
        "group",
        "--reference",
        "control",
        "--other",
        "treatment",
        "--param",
        "min_discordant=5",
    ];
    let output = runchart(&args, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "review v1 paired, by group: treatment against control (groups split after the fact)\n"
        ),
        "{text}"
    );
    for line in [
        "    pairs: 12\n",
        "    both good: 4\n",
        "    both bad: 2\n",
        "    better in the other group: 6\n",
        "    worse in the other group: 0\n",
        "    reference rate: 0.333\n",
        "    other rate: 0.833\n",
        // 6 better of 12: +50 points; by method 10, 17.4 to 69.4 points.
        "    other minus reference: +50.0pt\n",
        "    interval: 95% [+17.4pt, +69.4pt]\n",
        // 0 and 6 discordant: 2 / 64 = 0.03125 (the fourth decimal of an
        // exact tie is left to the rounding of the printer).
        "    sign test p value: 0.031",
        "    note: the units are paired by the case of each unit's latest trial",
        "    note: the groups were split after the fact",
    ] {
        assert!(text.contains(line), "{line:?} in {text}");
    }
    // Split by hand: no conclusion.
    assert!(!text.contains("(better)"), "{text}");
    // A records file without a case reads as before, and paired says so.
    let without = write(&dir, "without.jsonl", &paired_records(false));
    let output = runchart(&args, &[&without]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("review v1 paired, by group: treatment against control (groups split after the fact): no case is recorded"),
        "{}",
        stdout(&output)
    );
}

/// Fifty units judged by review and tests: both good 20, review good and
/// tests bad 5, review bad and tests good 10, both bad 15.
fn two_lenses() -> String {
    let mut text = String::new();
    let mut unit = 0;
    for (count, review, tests) in [
        (20, "good", "good"),
        (5, "good", "bad"),
        (10, "bad", "good"),
        (15, "bad", "bad"),
    ] {
        for _ in 0..count {
            let at = format!("2026-12-01T{:02}:{:02}:00Z", unit / 60, unit % 60);
            writeln!(
                text,
                r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}"}}"#
            )
            .unwrap();
            for (lens, verdict) in [("review", review), ("tests", tests)] {
                writeln!(
                    text,
                    r#"{{"v":1,"kind":"judgement","lens":"{lens}","unit":"u{unit}","verdict":"{verdict}","at":"{at}"}}"#
                )
                .unwrap();
            }
            unit += 1;
        }
    }
    text
}

#[test]
fn agree_gives_the_table_the_agreement_and_kappa_of_two_lenses() {
    let dir = workdir("agree");
    let file = write(&dir, "records.jsonl", &two_lenses());
    let output = runchart(&["agree", "--lens", "review", "--lens", "tests"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    for line in [
        "lenses review and tests agreement\n",
        "    units judged by both: 50\n",
        "    first good second bad: 5\n",
        "    observed agreement: 0.700\n",
        "    agreement interval: 95% [0.562, 0.809]\n",
        // p_o 0.7, p_e 0.5: kappa 0.4, and 0.4 -/+ 1.96 x 0.1270, the
        // standard error of Fleiss, Cohen and Everitt (1969) computed by hand
        // (see the test of kappa in the module agreement).
        "    kappa: 0.400\n",
        "    kappa interval: 95% [0.151, 0.649]\n",
        "    first: review:\n        good: 25/50\n",
        "    second: tests:\n        good: 30/50\n",
        "    (units 50: counted 50, no judgement 0, absent value 0)\n",
    ] {
        assert!(text.contains(line), "{line:?} in {text}");
    }
    let json = runchart(
        &[
            "agree",
            "--json",
            "--lens",
            "review",
            "--lens",
            "tests",
            "--param",
            "min_units=60",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["command"], "agree", "{json}");
    assert_eq!(json["rows"][0]["lenses"]["second"], "tests", "{json}");
    assert_eq!(json["rows"][0]["evidence"]["state"], "too_few", "{json}");
    let one = runchart(&["agree", "--lens", "review"], &[&file]);
    assert_eq!(one.status.code(), Some(1));
    assert!(
        stderr(&one).contains("--lens is given twice"),
        "{}",
        stderr(&one)
    );
}

/// Records of two cells: four calls that no lens judges, and three tasks of
/// which `review` judges two and `tests` one.
fn two_cells() -> String {
    let mut text = String::new();
    for unit in 0..4 {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"c{unit}","unit":"call-{unit}","cell":"call","at":"2026-12-01T00:0{unit}:00Z"}}"#
        )
        .unwrap();
    }
    for unit in 0..3 {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"k{unit}","unit":"task-{unit}","cell":"task","at":"2026-12-01T01:0{unit}:00Z"}}"#
        )
        .unwrap();
    }
    for (lens, unit, verdict) in [
        ("review", 0, "good"),
        ("review", 1, "bad"),
        ("tests", 0, "good"),
    ] {
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"{lens}","unit":"task-{unit}","verdict":"{verdict}","at":"2026-12-01T02:0{unit}:00Z"}}"#
        )
        .unwrap();
    }
    text
}

#[test]
fn the_units_of_a_cell_a_lens_never_judges_are_named_by_analyse_and_agree() {
    let dir = workdir("never-judged");
    let file = write(&dir, "records.jsonl", &two_cells());
    let analyse = ["analyse", "--method", "wilson", "--metric", "review"];

    // Seven units, two judged: of the five with no judgement, four are the
    // calls, a cell review judges no unit of, and they are most of the slice.
    let output = runchart(&analyse, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "    (units 7: counted 2, no judgement 5, absent value 0)\n    of the 5 with no judgement, 4 are units of a cell where the lens of the metric judges no unit: call 4\n    most units of the slice are in such cells: give --cell to read the cell that is judged\n"
        ),
        "{text}"
    );
    let compact = runchart(
        &[
            "analyse",
            "--compact",
            "--method",
            "wilson",
            "--metric",
            "review",
        ],
        &[&file],
    );
    assert!(
        stdout(&compact).contains("of the 5 with no judgement, 4 are units of a cell"),
        "{}",
        stdout(&compact)
    );
    let json = runchart(
        &[
            "analyse", "--json", "--method", "wilson", "--metric", "review",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(
        json["rows"][0]["never_judged_cells"],
        serde_json::json!([{"cell": "call", "units": 4}]),
        "{json}"
    );
    assert_eq!(json["rows"][0]["counts"]["no_judgement"], 5, "{json}");

    // With --cell the output is as before: no line, no key.
    let narrowed = runchart(
        &[
            "analyse", "--cell", "task", "--method", "wilson", "--metric", "review",
        ],
        &[&file],
    );
    let text = stdout(&narrowed);
    assert!(
        text.contains("    (units 3: counted 2, no judgement 1, absent value 0)\n"),
        "{text}"
    );
    assert!(!text.contains("judges no unit"), "{text}");
    let narrowed = runchart(
        &[
            "analyse", "--json", "--cell", "task", "--method", "wilson", "--metric", "review",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&narrowed)).unwrap();
    assert!(
        json["rows"][0].get("never_judged_cells").is_none(),
        "{json}"
    );

    // `agree`: one unit judged by both; the calls are judged by neither lens.
    let output = runchart(&["agree", "--lens", "review", "--lens", "tests"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "    (units 7: counted 1, no judgement 6, absent value 0)\n    of the 6 with no judgement, 4 are units of a cell where one of the two lenses judges no unit: call 4\n    most units of the slice are in such cells: give --cell to read the cell that is judged\n"
        ),
        "{text}"
    );
    let narrowed = runchart(
        &[
            "agree", "--cell", "task", "--lens", "review", "--lens", "tests",
        ],
        &[&file],
    );
    assert!(
        !stdout(&narrowed).contains("judges no unit"),
        "{}",
        stdout(&narrowed)
    );
}

#[test]
fn small_costs_that_differ_do_not_print_alike() {
    let dir = workdir("small-costs");
    let mut text = String::new();
    for (unit, cost) in [(0, "0.0004"), (1, "0.0004"), (2, "0.004")] {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"2026-12-01T00:0{unit}:00Z","cost":{cost}}}"#
        )
        .unwrap();
    }
    let file = write(&dir, "records.jsonl", &text);
    let output = runchart(&["report"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    // The median is 0.0004 and the largest 0.004: three significant figures
    // each, where three decimals printed both as 0.000.
    assert!(
        report.contains("cost v1: n 3  median 0.000400  max 0.00400  sum 0.00480  "),
        "{report}"
    );
}

#[test]
fn analyse_rounds_counts_the_units_by_the_round_of_their_first_good_verdict() {
    let dir = workdir("rounds");
    let mut text = String::new();
    // u0 good at once, u1 at the second round, u2 bad twice, u3 not judged.
    for (unit, verdicts) in [
        (0, ["good"].as_slice()),
        (1, ["bad", "good"].as_slice()),
        (2, ["bad", "bad"].as_slice()),
        (3, [].as_slice()),
    ] {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"2026-12-01T00:0{unit}:00Z"}}"#
        )
        .unwrap();
        for (round, verdict) in verdicts.iter().enumerate() {
            writeln!(
                text,
                r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"{verdict}","at":"2026-12-01T01:0{unit}:{round:02}Z"}}"#
            )
            .unwrap();
        }
    }
    let file = write(&dir, "records.jsonl", &text);
    let output = runchart(
        &[
            "analyse", "--method", "rounds", "--metric", "review", "--param", "max=2",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    for line in [
        "    units: 4\n",
        "    units judged: 3\n",
        // 1, 2 and one never: the median is 2.
        "    median round: 2.000\n",
        "    passed by round: 1/3\n",
        "    round 1:\n        units: 1\n",
        "    round 2:\n        units: 1\n",
        "    later than round 2:\n        units: 0\n",
        "    never passed:\n        units: 1\n",
        "    no judgement:\n        units: 1\n",
    ] {
        assert!(text.contains(line), "{line:?} in {text}");
    }
}

#[test]
fn a_value_metric_counts_the_trials_of_a_unit() {
    let dir = workdir("trials-count");
    let mut text = String::new();
    // u0 ran twice, u1 once, u2 three times; u1's cost is not recorded.
    for (id, unit) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 2), (5, 2)] {
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{id}","unit":"u{unit}","cell":"implement","at":"2026-12-01T00:0{id}:00Z"}}"#
        )
        .unwrap();
    }
    let file = write(&dir, "records.jsonl", &text);
    let definitions = write(
        &dir,
        "definitions.toml",
        "v = 1\n\n[[metric]]\nid = \"trials\"\nversion = 1\nkind = \"value\"\nof = \"@trials\"\n",
    );
    let definitions = definitions.to_str().unwrap();
    let output = runchart(&["report", "--definitions", definitions], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // 1, 2 and 3: p90 at 2 x 0.9 = 1.8, between 2 and 3: 2.8. No unit is
    // absent, though no cost is recorded.
    assert!(
        stdout(&output).contains(
            "trials v1: n 3  median 2.000  max 3.000  sum 6.000  mean 2.000  p90 2.800  (units 3: counted 3, no judgement 0, absent value 0)"
        ),
        "{}",
        stdout(&output)
    );
    let output = runchart(
        &[
            "analyse",
            "--definitions",
            definitions,
            "--method",
            "distribution",
            "--metric",
            "trials",
            "--param",
            "max=2",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    for line in [
        "    value 1:\n        units: 1\n",
        "    value 2:\n        units: 1\n",
        "    above 2:\n        units: 1\n",
    ] {
        assert!(text.contains(line), "{line:?} in {text}");
    }
}

#[test]
fn a_reason_selects_its_units_and_by_reason_breaks_it_down_by_a_condition() {
    let dir = workdir("reason-slice");
    let mut text = String::new();
    // spec: u0 and u2 (control), u1 (treatment); env: u3; good: u4; bad
    // without a reason: u5.
    for (unit, group, verdict, reason) in [
        (0, "control", "bad", Some("spec")),
        (1, "treatment", "bad", Some("spec")),
        (2, "control", "bad", Some("spec")),
        (3, "treatment", "bad", Some("env")),
        (4, "control", "good", None),
        (5, "control", "bad", None),
    ] {
        let at = format!("2026-12-01T00:0{unit}:00Z");
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{unit}","unit":"u{unit}","cell":"implement","at":"{at}","conditions":{{"group":"{group}"}},"cost":1.0}}"#
        )
        .unwrap();
        let reason = reason.map_or_else(String::new, |reason| format!(r#","reason":"{reason}""#));
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{unit}","verdict":"{verdict}"{reason},"at":"{at}"}}"#
        )
        .unwrap();
    }
    let file = write(&dir, "records.jsonl", &text);

    let output = runchart(&["report", "--reason", "review=spec"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    assert!(report.contains("slice: reason review=spec\n"), "{report}");
    assert!(report.contains("review v1: 0/3  "), "{report}");
    assert!(report.contains("cost v1: n 3  "), "{report}");
    assert!(
        !report.contains("no unit of the slice was judged so"),
        "{report}"
    );
    // No record carries a duration: that metric alone is left out and named.
    assert!(
        report.ends_with(
            "metrics left out, no unit of the slice counted: duration v1 (units 3: counted 0, no judgement 0, absent value 3) (--json gives them)\n"
        ),
        "{report}"
    );
    assert!(report.contains("\nunits of the slice: 3\n"), "{report}");

    let output = runchart(&["report", "--judged", "review=good"], &[&file]);
    assert!(
        stdout(&output).contains("review v1: 1/1  "),
        "{}",
        stdout(&output)
    );

    // A reason no judgement holds selects nothing and says so.
    let output = runchart(&["report", "--reason", "review=typo"], &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    assert!(
        report.contains("no unit of the slice was judged so: reason review=typo\n"),
        "{report}"
    );
    // Every metric rests on no unit: each is left out of the text and named,
    // and the report says that the slice holds none.
    assert!(!report.contains("(units 0: "), "{report}");
    assert!(
        report.contains("\nunits of the slice: 0 (the slice selects no unit)\n"),
        "{report}"
    );
    assert!(
        report.ends_with(
            "metrics left out, no unit of the slice counted: review v1, cost v1, duration v1 (--json gives them)\n"
        ),
        "{report}"
    );

    // The units of the reason are those by-reason counts under it.
    let by_reason = [
        "analyse",
        "--method",
        "by-reason",
        "--metric",
        "review",
        "--param",
        r#"keys=["group"]"#,
    ];
    let output = runchart(&by_reason, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("    bad: 5/6\n"), "{text}");
    assert!(text.contains("    spec:\n        units: 3\n"), "{text}");
    assert!(
        text.contains("    spec, group = control:\n        units: 2\n"),
        "{text}"
    );
    assert!(
        text.contains("    spec, group = treatment:\n        units: 1\n"),
        "{text}"
    );
    assert!(
        text.contains("    env, group = treatment:\n        units: 1\n"),
        "{text}"
    );
    let mut sliced = by_reason.to_vec();
    sliced.extend(["--reason", "review=spec"]);
    let sliced = stdout(&runchart(&sliced, &[&file]));
    assert!(sliced.contains("    bad: 3/3\n"), "{sliced}");
    assert!(sliced.contains("    spec:\n        units: 3\n"), "{sliced}");

    // A value not of the form is refused, naming the flag.
    let output = runchart(&["report", "--judged", "review=maybe"], &[&file]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("--judged"), "{}", stderr(&output));
    let output = runchart(&["report", "--reason", "review"], &[&file]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("--reason"), "{}", stderr(&output));
}

/// One trial and one judgement of the lens `review` a unit, a minute apart
/// from 2026-12-01T00:00Z: `unit` gives the unit's group, its verdict and
/// its cost (`None`: the trial carries no cost).
fn records_of(units: usize, unit: impl Fn(usize) -> (&'static str, bool, Option<f64>)) -> String {
    let mut text = String::new();
    for index in 0..units {
        let at = format!(
            "2026-12-{:02}T{:02}:{:02}:00Z",
            1 + index / 1440,
            index / 60 % 24,
            index % 60
        );
        let (group, good, cost) = unit(index);
        let cost = cost.map_or_else(String::new, |cost| format!(r#","cost":{cost}"#));
        let verdict = if good { "good" } else { "bad" };
        writeln!(
            text,
            r#"{{"v":1,"kind":"trial","id":"t{index}","unit":"u{index}","cell":"implement","at":"{at}","conditions":{{"group":"{group}"}}{cost}}}"#
        )
        .unwrap();
        writeln!(
            text,
            r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{index}","verdict":"{verdict}","at":"{at}"}}"#
        )
        .unwrap();
    }
    text
}

/// The definitions above, with `utility` on the experiment, needing 10
/// units with both in each group.
fn with_utility() -> String {
    format!(
        r#"{DEFINITIONS}
[[analysis]]
experiment = "new-prompt"
method = "utility"
value_metric = "cost"
needed = 10
"#
    )
}

/// Eighty units, the groups alternating: control (even units) costs 2 and
/// treatment (odd units) 1; in each group one unit in five is bad (units 0,
/// 10, 20, ... of control and 1, 11, 21, ... of treatment). `costed` says
/// whether a unit of treatment carries its cost.
fn costed_groups(costed: impl Fn(usize, bool) -> bool) -> String {
    records_of(80, |unit| {
        if unit.is_multiple_of(2) {
            ("control", unit % 10 != 0, Some(2.0))
        } else {
            let good = unit % 10 != 1;
            ("treatment", good, costed(unit, good).then_some(1.0))
        }
    })
}

#[test]
fn utility_with_bad_units_that_carry_no_cost_gives_no_conclusion_and_names_the_count() {
    let dir = workdir("utility-left-out");
    let definitions = write(&dir, "definitions.toml", &with_utility());
    // Every bad unit of treatment (8 of its 40) never ran: no cost.
    let file = write(&dir, "records.jsonl", &costed_groups(|_, good| good));
    let output = runchart(
        &["analyse", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("not representative: every bad unit of the group treatment (8)"),
        "{text}"
    );
    assert!(
        text.contains("        units left out for the value: 8\n"),
        "{text}"
    );
    assert!(text.contains("        bad among them: 8\n"), "{text}");
    for code in ["(adopt)", "(do_not_adopt)", "(no_clear_difference)"] {
        assert!(!text.contains(code), "{text}");
    }
    // The cost lines of compare apply the same rule.
    let compare = runchart(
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
    let text = stdout(&compare);
    assert!(
        text.contains("    units judged left out for want of the cost: control 0 units, 0 of them bad; treatment 8 units, 8 of them bad\n"),
        "{text}"
    );
    assert!(
        text.contains("the change of the cost does not stand for the group: every bad unit of the group treatment (8)"),
        "{text}"
    );
    let json = runchart(
        &[
            "analyse",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let utility = json["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["method"] == "utility")
        .unwrap();
    assert_eq!(utility["evidence"]["state"], "unrepresentative", "{json}");
    assert!(utility["conclusion"].is_null(), "{json}");
}

#[test]
fn utility_with_a_cost_missing_evenly_over_good_and_bad_units_still_concludes() {
    let dir = workdir("utility-even");
    let definitions = write(&dir, "definitions.toml", &with_utility());
    // Units 71 to 79 of treatment carry no cost: 71 bad and 73 to 79 good,
    // one in five bad as in the whole group, so its rate stays 0.8.
    let file = write(&dir, "records.jsonl", &costed_groups(|unit, _| unit < 71));
    let output = runchart(
        &["analyse", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("not representative"), "{text}");
    assert!(
        text.contains("        units left out for the value: 5\n"),
        "{text}"
    );
    assert!(text.contains("        bad among them: 1\n"), "{text}");
    assert!(
        ["(adopt)", "(do_not_adopt)", "(no_clear_difference)"]
            .iter()
            .any(|code| text.contains(code)),
        "{text}"
    );
}

#[test]
fn an_experiment_on_a_derived_period_is_refused_at_reading_the_definitions() {
    let dir = workdir("experiment-week");
    let definitions = write(
        &dir,
        "definitions.toml",
        &DEFINITIONS.replace("condition = \"group\"", "condition = \"@week\""),
    );
    let file = write(&dir, "records.jsonl", &records(10, two_groups, |_| true));
    let output = runchart(
        &["compare", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("splits its groups by @week, a period of time"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("compare --by @week"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_experiment_whose_groups_do_not_overlap_in_time_prints_the_note_and_no_effect() {
    let dir = workdir("experiment-apart");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    // Control is units 0 to 39, treatment 40 to 79: one after the other.
    // Treatment is always good and control half the time: assigned groups
    // would read as an effect.
    let file = write(
        &dir,
        "records.jsonl",
        &records(
            80,
            |unit| if unit < 40 { "control" } else { "treatment" },
            |unit| unit >= 40 || unit.is_multiple_of(2),
        ),
    );
    let output = runchart(
        &["compare", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("experiment new-prompt on review-pass v1"),
        "{text}"
    );
    assert!(
        text.contains("the groups of the experiment do not overlap in time"),
        "{text}"
    );
    assert!(
        text.contains("    control: from 2026-12-01T00:00:00Z to 2026-12-01T00:39:00Z; treatment: from 2026-12-01T00:40:00Z to 2026-12-01T01:19:00Z\n"),
        "{text}"
    );
    assert!(
        text.contains("note: the two groups do not overlap in time"),
        "{text}"
    );
    assert!(!text.contains("verdict:"), "{text}");
    assert!(!text.contains("an effect"), "{text}");
    let json = runchart(
        &[
            "compare",
            "--json",
            "--definitions",
            definitions.to_str().unwrap(),
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["rows"][0]["assignment"], "apart_in_time", "{json}");
    assert_eq!(json["rows"][0]["state"], "not_judged", "{json}");
}

#[test]
fn chart_draws_a_metric_named_on_the_command_line_as_the_same_chart_in_a_file() {
    let dir = workdir("chart-metric");
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit % 5 != 0),
    );
    let named = runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--param",
            "p1=0.4",
            "--baseline-first",
            "30",
        ],
        &[&file],
    );
    assert_eq!(named.status.code(), Some(0), "{}", stderr(&named));
    let text = stdout(&named);
    // The baseline: the first thirty units, one bad in five.
    assert!(
        text.contains("\n    baseline: 30 points, from 2026-12-01T00:00:00Z to 2026-12-01T00:29:00Z; centre p0 0.200 (the rate of failure)\n"),
        "{text}"
    );
    assert!(
        text.contains("review v1: in control. Nothing calls for action."),
        "{text}"
    );
    let definitions = write(
        &dir,
        "definitions.toml",
        r#"
v = 1

[[metric]]
id = "review"
version = 1
kind = "rate"
lens = "review"

[[chart]]
metric = "review"
reference = { first = 30 }
p1 = 0.4
"#,
    );
    let defined = runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    );
    assert_eq!(stdout(&defined), text);
    // A value takes XmR, with the first 20 points as its baseline: a tenth
    // of 60 is 6, held at the least of 20.
    let value = stdout(&runchart(&["chart", "--metric", "cost"], &[&file]));
    assert!(
        value.contains(
            "\n    baseline: 20 points (a tenth of the series, at least 20), from 2026-12-01T00:00:00Z to 2026-12-01T00:19:00Z; centre "
        ),
        "{value}"
    );
    // A key the chart does not read is refused with its name.
    let typo = runchart(
        &["chart", "--metric", "review", "--param", "p2=0.4"],
        &[&file],
    );
    assert_eq!(typo.status.code(), Some(1));
    assert!(stderr(&typo).contains("\"p2\""), "{}", stderr(&typo));
}

#[test]
fn a_cusum_of_both_sides_signals_below_where_the_series_improves_and_not_above() {
    let dir = workdir("chart-both-sides");
    // One unit in five bad for 200 units, then none.
    let file = write(
        &dir,
        "records.jsonl",
        &records(400, two_groups, |unit| unit >= 200 || unit % 5 != 0),
    );
    let args = [
        "chart",
        "--metric",
        "review",
        "--param",
        "side=both",
        "--param",
        "p0=0.2",
        "--param",
        "p1=0.4",
        "--param",
        "p1_lower=0.1",
        "--baseline-first",
        "0",
    ];
    let output = runchart(&args, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("review v1: SIGNAL at point 2"), "{text}");
    assert!(text.contains("the rate of failure fell"), "{text}");
    assert!(text.contains("\n    upper side: signals 0"), "{text}");
    assert!(
        text.contains("\n    false signals expected by chance at the average run length reached: "),
        "{text}"
    );
    let mut with_json = args.to_vec();
    with_json.push("--json");
    let json: serde_json::Value =
        serde_json::from_str(&stdout(&runchart(&with_json, &[&file]))).unwrap();
    let row = &json["rows"][0];
    assert_eq!(row["rule"], "lower_above_limit", "{json}");
    let number = row["point"]["number"].as_u64().unwrap();
    assert!(number > 200 && number <= 250, "{json}");
    assert_eq!(row["sides"][0]["signals"], 0, "{json}");
}

#[test]
fn a_cusum_in_control_prints_its_count_and_the_count_expected_and_reads_as_in_control() {
    let dir = workdir("chart-expected");
    let file = write(
        &dir,
        "records.jsonl",
        &records(1000, two_groups, |unit| unit % 5 != 0),
    );
    let output = runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--param",
            "p0=0.2",
            "--param",
            "p1=0.4",
            "--baseline-first",
            "0",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("review v1: in control. Nothing calls for action."),
        "{text}"
    );
    assert!(
        text.contains("in 1000 points looked at, at most "),
        "{text}"
    );
    assert!(
        text.contains("; 0 counted: within what chance gives\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    signals: 0; at the end: in control"),
        "{text}"
    );
}

/// Units of the lens `review` on the days from 2026-12-01: for each day
/// `(good, units)`, that many units a second apart from midnight, the good
/// ones first.
fn daily_records(days: &[(usize, usize)]) -> String {
    let mut text = String::new();
    for (day, (good, units)) in days.iter().enumerate() {
        for index in 0..*units {
            let at = format!(
                "2026-12-{:02}T{:02}:{:02}:{:02}Z",
                1 + day,
                index / 3600,
                index / 60 % 60,
                index % 60
            );
            let verdict = if index < *good { "good" } else { "bad" };
            writeln!(
                text,
                r#"{{"v":1,"kind":"trial","id":"t{day}-{index}","unit":"u{day}-{index}","cell":"implement","at":"{at}"}}"#
            )
            .unwrap();
            writeln!(
                text,
                r#"{{"v":1,"kind":"judgement","lens":"review","unit":"u{day}-{index}","verdict":"{verdict}","at":"{at}"}}"#
            )
            .unwrap();
        }
    }
    text
}

#[test]
fn a_p_chart_gives_each_period_its_own_limits_and_signals_only_beyond_them() {
    let dir = workdir("chart-p");
    // Two days of 80 good in 100 (the centre, 0.8), then 2 good in 4 (0.5,
    // within 0.8 ± 3 sqrt(0.16 / 4) = 0.2 to 1), 1925 in 2500 (0.77, below
    // 0.8 - 3 sqrt(0.16 / 2500) = 0.776) and 70 in 100 (within 0.68 to
    // 0.92).
    let file = write(
        &dir,
        "records.jsonl",
        &daily_records(&[(80, 100), (80, 100), (2, 4), (1925, 2500), (70, 100)]),
    );
    let output = runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--param",
            "period=@day",
            "--param",
            "min_units=1",
            "--baseline-first",
            "2",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("review v1: SIGNAL at period 2 looked at"),
        "{text}"
    );
    assert!(
        text.contains("\n    baseline: 2 periods, from 2026-12-01T00:00:00Z to 2026-12-02T00:01:39Z; centre 0.800 (the share judged good), over 200 units\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    2026-12-03: 2/4  rate 0.500  limits [0.200, 1.000]: within\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    2026-12-04: 1925/2500  rate 0.770  limits [0.776, 0.824]: SIGNAL below its lower limit\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    2026-12-05: 70/100  rate 0.700  limits [0.680, 0.920]: within\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    signals: 1, latest at period 2 looked at"),
        "{text}"
    );
    // With the default minimum of 20 units a day of 0 good in 19 is not
    // judged, though it lies far below its own lower limit (0.8 - 3
    // sqrt(0.16 / 19) = 0.525): the chart stays in control, with no signal.
    let small = write(
        &dir,
        "small.jsonl",
        &daily_records(&[(80, 100), (80, 100), (0, 19), (80, 100)]),
    );
    let daily = [
        "chart",
        "--metric",
        "review",
        "--param",
        "period=@day",
        "--baseline-first",
        "2",
    ];
    let default = stdout(&runchart(&daily, &[&small]));
    assert!(
        default.contains(
            "\n    2026-12-03: 0/19  rate 0.000  limits [0.525, 1.000]: not judged (too few units)\n"
        ),
        "{default}"
    );
    assert!(
        default.contains("review v1: in control. Nothing calls for action."),
        "{default}"
    );
    assert!(
        default.contains("\n    signals: 0; at the end: in control"),
        "{default}"
    );
    // Judged (a minimum of 1), the same day is a signal below its limit.
    let mut judged = daily.to_vec();
    judged.extend(["--param", "min_units=1"]);
    let judged = stdout(&runchart(&judged, &[&small]));
    assert!(
        judged.contains("\n    2026-12-03: 0/19  rate 0.000  limits [0.525, 1.000]: SIGNAL below its lower limit\n"),
        "{judged}"
    );
    // A baseline of two days with every unit good has no variation: refused.
    let all_good = write(
        &dir,
        "all-good.jsonl",
        &daily_records(&[(100, 100), (100, 100), (99, 100)]),
    );
    let output = runchart(&daily, &[&all_good]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("review v1: cannot be charted: the baseline has no variation"),
        "{text}"
    );
    assert!(text.contains("a longer baseline"), "{text}");
    // It names the options, as the chart came from the command line.
    assert!(
        text.contains("is needed; change it with --baseline-first or --baseline-until\n"),
        "{text}"
    );
    assert!(!text.contains("SIGNAL"), "{text}");
}

#[test]
fn a_baseline_until_a_moment_is_the_units_before_it_as_until_reads_it() {
    let dir = workdir("chart-baseline-until");
    let file = write(
        &dir,
        "records.jsonl",
        &records(1200, two_groups, |unit| unit % 5 != 0),
    );
    let chart_with = |baseline: &[&str]| {
        let mut args = vec!["chart", "--metric", "review", "--param", "p1=0.4"];
        args.extend_from_slice(baseline);
        let output = runchart(&args, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };
    // The unit at 00:30 is exactly at the moment: it is looked at, and the
    // baseline is the thirty units before it, as --baseline-first 30.
    let until = chart_with(&["--baseline-until", "2026-12-01T00:30:00Z"]);
    assert!(
        until.contains(
            "\n    baseline: 30 points, from 2026-12-01T00:00:00Z to 2026-12-01T00:29:00Z; "
        ),
        "{until}"
    );
    assert_eq!(until, chart_with(&["--baseline-first", "30"]));
    // A date at +09:00 starts at 15:00 UTC of the day before, inside a UTC
    // day: the baseline is the 900 units before 2026-12-01T15:00:00Z.
    let dated = chart_with(&["--utc-offset", "+09:00", "--baseline-until", "2026-12-02"]);
    assert!(
        dated.contains(
            "\n    baseline: 900 points, from 2026-12-01T09:00:00+09:00 to 2026-12-01T23:59:00+09:00; "
        ),
        "{dated}"
    );
    assert_eq!(
        dated,
        chart_with(&["--utc-offset", "+09:00", "--baseline-first", "900"])
    );
    // The units --until of the same date selects are the same 900.
    let selected = stdout(&runchart(
        &["report", "--until", "2026-12-02", "--utc-offset", "+09:00"],
        &[&file],
    ));
    assert!(selected.contains("review v1: 720/900"), "{selected}");
}

#[test]
fn a_default_baseline_of_a_short_series_is_half_of_it_and_says_so() {
    let dir = workdir("chart-default-baseline");
    let one_in_five = |unit: usize| !unit.is_multiple_of(5);
    // 74 points: a tenth is 7, held at the least of 100 points, which takes
    // half, 37.
    let short = write(&dir, "short.jsonl", &records(74, two_groups, one_in_five));
    let output = runchart(&["chart", "--metric", "review"], &[&short]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("\n    baseline: 37 points (a tenth of the series, at least 100), from 2026-12-01T00:00:00Z to 2026-12-01T00:36:00Z; centre p0 0.216 (the rate of failure); shortened from 100 to 37: the series has 74 points; fix it with --baseline-first or --baseline-until\n"),
        "{text}"
    );
    assert!(!text.contains("too short"), "{text}");
    let json = runchart(&["chart", "--json", "--metric", "review"], &[&short]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["rows"][0]["baseline"]["points"], 37, "{json}");
    assert_eq!(json["rows"][0]["baseline"]["shortened_from"], 100, "{json}");
    assert_eq!(
        json["rows"][0]["baseline"]["chosen"], "tenth_below_least",
        "{json}"
    );
    // 230 points: a tenth is 23, held at 100; the first 100, not
    // shortened. The chart is the one of --baseline-first 100 but for the
    // words that say how the count was chosen, which a baseline given by
    // hand does not have.
    let long = write(&dir, "long.jsonl", &records(230, two_groups, one_in_five));
    let default = stdout(&runchart(&["chart", "--metric", "review"], &[&long]));
    assert!(!default.contains("shortened"), "{default}");
    let chosen = " (a tenth of the series, at least 100)";
    assert!(
        default.contains(&format!("\n    baseline: 100 points{chosen}, from ")),
        "{default}"
    );
    let given = stdout(&runchart(
        &["chart", "--metric", "review", "--baseline-first", "100"],
        &[&long],
    ));
    assert!(!given.contains("a tenth"), "{given}");
    assert_eq!(default.replace(chosen, ""), given);
    // 3000 points: a tenth, 300, as it is.
    let tenth = write(&dir, "tenth.jsonl", &records(3000, two_groups, one_in_five));
    let text = stdout(&runchart(&["chart", "--metric", "review"], &[&tenth]));
    assert!(
        text.contains("\n    baseline: 300 points (a tenth of the series), from 2026-12-01T00:00:00Z to 2026-12-01T04:59:00Z; "),
        "{text}"
    );
    let json = runchart(&["chart", "--json", "--metric", "review"], &[&tenth]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["rows"][0]["baseline"]["points"], 300, "{json}");
    assert_eq!(json["rows"][0]["baseline"]["chosen"], "tenth", "{json}");
    assert!(json["rows"][0]["baseline"].get("shortened_from").is_none());
    // 12000 points: a tenth is 1200, held at the most of 1000.
    let most = write(
        &dir,
        "most.jsonl",
        &records(12_000, two_groups, one_in_five),
    );
    let text = stdout(&runchart(&["chart", "--metric", "review"], &[&most]));
    assert!(
        text.contains("\n    baseline: 1000 points (a tenth of the series, at most 1000), from "),
        "{text}"
    );
    // A baseline given by hand: no key of how it was chosen.
    let json = runchart(
        &[
            "chart",
            "--json",
            "--metric",
            "review",
            "--baseline-first",
            "300",
        ],
        &[&tenth],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert!(
        json["rows"][0]["baseline"].get("chosen").is_none(),
        "{json}"
    );
    // 30 points: half is 15, under the 20 points p0 needs. Too short, with
    // the way to give a baseline.
    let few = write(&dir, "few.jsonl", &records(30, two_groups, one_in_five));
    let text = stdout(&runchart(&["chart", "--metric", "review"], &[&few]));
    assert!(
        text.contains("review v1: too short to chart: it has 30 points and needs 40; the default baseline is half the series and needs at least 20 points: give one with --baseline-first or --baseline-until"),
        "{text}"
    );
    // A chart of a definitions file declares its baseline: never shortened.
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let defined = stdout(&runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&short],
    ));
    assert!(!defined.contains("shortened"), "{defined}");
}

#[test]
fn a_default_baseline_far_from_the_rest_of_the_series_says_so_and_one_given_by_hand_is_left_alone()
{
    let dir = workdir("chart-default-far");
    // 1000 points: the default baseline is a tenth, the first 100, one
    // failure in five (20 of 100, whose 99% Wilson interval is [0.117,
    // 0.320]); the 900 after it fail one in two.
    let file = write(
        &dir,
        "records.jsonl",
        &records(1000, two_groups, |unit| {
            if unit < 100 {
                !unit.is_multiple_of(5)
            } else {
                !unit.is_multiple_of(2)
            }
        }),
    );
    let text = stdout(&runchart(&["chart", "--metric", "review"], &[&file]));
    assert!(
        text.contains("\n    baseline: 100 points (a tenth of the series), from 2026-12-01T00:00:00Z to 2026-12-01T01:39:00Z; centre p0 0.200 (the rate of failure)\n    the default baseline is far from the rest of the series: the rate of failure after it, 0.500, lies outside the 99% interval of the baseline's, [0.117, 0.320]; give a baseline with --baseline-first or --baseline-until\n"),
        "{text}"
    );
    let json = runchart(&["chart", "--json", "--metric", "review"], &[&file]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let far = &json["rows"][0]["baseline"]["far_from_rest"];
    assert_eq!(far["rest"], 0.5, "{json}");
    assert!(far["interval"][0].as_f64().unwrap() < 0.2, "{json}");
    // The same baseline given by hand is left alone: no note, no key.
    let given = stdout(&runchart(
        &["chart", "--metric", "review", "--baseline-first", "100"],
        &[&file],
    ));
    assert!(!given.contains("far from the rest"), "{given}");
    assert!(
        given.contains("\n    baseline: 100 points, from 2026-12-01T00:00:00Z to 2026-12-01T01:39:00Z; centre p0 0.200 (the rate of failure)\n"),
        "{given}"
    );
    let json = runchart(
        &[
            "chart",
            "--json",
            "--metric",
            "review",
            "--baseline-first",
            "100",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert!(
        json["rows"][0]["baseline"].get("far_from_rest").is_none(),
        "{json}"
    );
}

#[test]
fn a_reference_too_short_names_the_options_or_the_keys_where_the_chart_came_from() {
    let dir = workdir("chart-origin");
    // Two days of 10 and 9 units: 19 units in the reference, which needs 20.
    let file = write(
        &dir,
        "records.jsonl",
        &daily_records(&[(8, 10), (7, 9), (80, 100)]),
    );
    // No definitions file: the chart comes from the command line, and the
    // refusal names its options.
    let output = runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--param",
            "period=@day",
            "--baseline-first",
            "2",
        ],
        &[&file],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let daily = stdout(&output);
    assert!(
        daily.contains("review v1: the reference periods hold 19 units and need 20; change it with --baseline-first or --baseline-until, or --param period=\n"),
        "{daily}"
    );
    assert!(!daily.contains("in the definition"), "{daily}");
    // The same chart in a definitions file names its keys.
    let definitions = write(
        &dir,
        "definitions.toml",
        r#"
v = 1

[[metric]]
id = "review"
version = 1
kind = "rate"
lens = "review"

[[chart]]
metric = "review"
reference = { first = 2 }
period = "@day"
"#,
    );
    let defined = stdout(&runchart(
        &["chart", "--definitions", definitions.to_str().unwrap()],
        &[&file],
    ));
    assert!(
        defined.contains("review v1: the reference periods hold 19 units and need 20; change \"reference\", or \"period\" of the chart in the definitions file\n"),
        "{defined}"
    );
    // A CUSUM whose declared reference can never hold the 20 points p0
    // needs: refused before drawing, in the words of each origin.
    let cusum = write(
        &dir,
        "cusum.jsonl",
        &records(60, two_groups, |unit| unit % 5 != 0),
    );
    let named = runchart(
        &["chart", "--metric", "review", "--baseline-first", "5"],
        &[&cusum],
    );
    assert_eq!(named.status.code(), Some(1));
    assert!(
        stderr(&named).contains("needs a reference period of at least 20 points; change it with --baseline-first or --baseline-until"),
        "{}",
        stderr(&named)
    );
    let short = write(
        &dir,
        "short.toml",
        r#"
v = 1

[[metric]]
id = "review"
version = 1
kind = "rate"
lens = "review"

[[chart]]
metric = "review"
reference = { first = 5 }
side = "upper"
"#,
    );
    let refused = runchart(
        &["chart", "--definitions", short.to_str().unwrap()],
        &[&cusum],
    );
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        stderr(&refused).contains("needs a reference period of at least 20 points; change \"reference\" of the chart in the definitions file"),
        "{}",
        stderr(&refused)
    );
    // A reference until a moment that holds four points of the CUSUM.
    let until = stdout(&runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--baseline-until",
            "2026-12-01T00:04:00Z",
        ],
        &[&cusum],
    ));
    assert!(
        until.contains("review v1: the reference period holds 4 points and needs 20; change it with --baseline-first or --baseline-until\n"),
        "{until}"
    );
}

/// Sixteen days of 2000 units: eight reference days whose rates go 0.84,
/// 0.76, 0.85, 0.75 twice (the centre 0.8), then eight days at 0.84, 0.76,
/// 0.85, 0.75, 0.83, 0.77, 0.84, 0.76.
///
/// Worked by hand: the binomial sigma of a day is sqrt(0.8 x 0.2 / 2000) =
/// 0.0089443, so the binomial limits are 0.8 ± 0.0268, [0.773, 0.827],
/// and every day looked at (at least 0.03 from the centre) is beyond them.
/// The z of the reference days are ±4.4721 (0.04 off) and ±5.5902 (0.05
/// off), alternating in sign: the moving ranges 8.9443, 10.0623, 11.1803,
/// 10.0623, 8.9443, 10.0623, 11.1803 have the mean 10.0623, and the scale
/// is 10.0623 / 1.128 = 8.920. Laney's limits are 0.8 ± 3 x 8.920 x
/// 0.0089443 = 0.8 ± 0.2394, [0.561, 1.000]: no day looked at is beyond
/// them.
fn overdispersed_days() -> Vec<(usize, usize)> {
    [
        1680, 1520, 1700, 1500, 1680, 1520, 1700, 1500, 1680, 1520, 1700, 1500, 1660, 1540, 1680,
        1520,
    ]
    .into_iter()
    .map(|good| (good, 2000))
    .collect()
}

#[test]
fn laney_limits_hold_periods_of_thousands_of_units_that_the_binomial_limits_flag() {
    let dir = workdir("chart-laney");
    let file = write(&dir, "records.jsonl", &daily_records(&overdispersed_days()));
    let chart = |extra: &[&str]| {
        let mut args = vec!["chart", "--metric", "review", "--param", "period=@day"];
        args.extend_from_slice(extra);
        let output = runchart(&args, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };
    // Binomial, asked for: every one of the eight days signals, and the
    // chart says the limits were asked for, with the count of judged
    // reference periods the JSON gives.
    let binomial = chart(&["--param", "limits=binomial", "--baseline-first", "8"]);
    assert!(
        binomial.contains("\n    signals: 8, latest at period 8 looked at"),
        "{binomial}"
    );
    assert!(
        binomial.contains(
            "2026-12-09: 1680/2000  rate 0.840  limits [0.773, 0.827]: SIGNAL above its upper limit"
        ),
        "{binomial}"
    );
    assert!(
        binomial.contains("\n    limits: binomial, asked; 8 judged reference periods\n"),
        "{binomial}"
    );
    assert!(
        binomial.contains(
            ": limits of a period of n units p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1];"
        ),
        "{binomial}"
    );
    // Auto with eight judged reference periods takes Laney's: no signal.
    let auto = chart(&["--baseline-first", "8"]);
    assert!(
        auto.contains("review v1: in control. Nothing calls for action. (8 periods looked at after a reference of 8)"),
        "{auto}"
    );
    assert!(
        auto.contains(": Laney's p′ limits of a period of n units p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]; a period of fewer than 20 units is not judged\n    limits: laney, scale s 8.920 from 8 judged reference periods; chosen by auto: the reference holds 8 judged periods, 6 or more\n"),
        "{auto}"
    );
    assert!(
        auto.contains("2026-12-09: 1680/2000  rate 0.840  limits [0.561, 1.000]: within"),
        "{auto}"
    );
    assert!(
        auto.contains("\n    signals: 0; at the end: in control"),
        "{auto}"
    );
    // Laney asked for says so, without the reason of auto.
    let laney = chart(&["--param", "limits=laney", "--baseline-first", "8"]);
    assert!(
        laney.contains("\n    limits: laney, scale s 8.920 from 8 judged reference periods\n"),
        "{laney}"
    );
    // The JSON states the limits and the scale.
    let json = runchart(
        &[
            "chart",
            "--json",
            "--metric",
            "review",
            "--param",
            "period=@day",
            "--baseline-first",
            "8",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let used = &json["rows"][0]["limits_used"];
    assert_eq!(used["limits"], "laney", "{json}");
    assert_eq!(used["chosen_by"], "auto", "{json}");
    assert_eq!(used["judged_periods"], 8, "{json}");
    let scale = used["scale"].as_f64().unwrap();
    assert!((scale - 8.920).abs() < 0.001, "{json}");
    // Auto with four judged reference periods, fewer than six: binomial,
    // and it says why.
    let four = chart(&["--baseline-first", "4"]);
    assert!(
        four.contains("\n    limits: binomial, chosen by auto: the reference holds 4 judged periods, and laney takes 6 or more\n"),
        "{four}"
    );
    // Laney asked of one reference period: refused, with what to change.
    let one = chart(&["--param", "limits=laney", "--baseline-first", "1"]);
    assert!(
        one.contains("review v1: cannot be charted: Laney's limits need at least 2 reference periods of at least min_units units each, and the baseline holds 1; change it with --baseline-first or --baseline-until, or --param min_units=, or --param limits=\n"),
        "{one}"
    );
    // A scale of 0: every reference day at the centre.
    let flat = write(
        &dir,
        "flat.jsonl",
        &daily_records(&[(80, 100), (80, 100), (70, 100)]),
    );
    let output = runchart(
        &[
            "chart",
            "--metric",
            "review",
            "--param",
            "period=@day",
            "--param",
            "limits=laney",
            "--baseline-first",
            "2",
        ],
        &[&flat],
    );
    let text = stdout(&output);
    assert!(
        text.contains("review v1: cannot be charted: the scale of Laney's limits is 0"),
        "{text}"
    );
    assert!(
        text.contains(
            "; change it with --baseline-first or --baseline-until, or --param limits=\n"
        ),
        "{text}"
    );
}

const EVENTS: &str = r#"
v = 1

[[event]]
name = "rule-change"
at = "2026-12-01T00:20:00Z"
note = "the review asks for tests"
"#;

#[test]
fn a_chart_shows_the_event_beside_the_signal_after_it() {
    let dir = workdir("chart-events");
    let definitions = write(&dir, "definitions.toml", DEFINITIONS);
    let events = write(&dir, "events.toml", EVENTS);
    // Twenty good units, then forty bad: the rate chart signals within a
    // few units of the event at unit 20.
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit < 20),
    );
    let args = [
        "chart",
        "--definitions",
        definitions.to_str().unwrap(),
        "--events",
        events.to_str().unwrap(),
    ];
    let output = runchart(&args, &[&file]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    let event = "rule-change (2026-12-01T00:20:00Z: the review asks for tests)";
    assert!(text.contains("review-pass v1: SIGNAL at point"), "{text}");
    assert!(
        text.contains(&format!(
            "    events within 7d before the first signal: {event}\n"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("    events in the series: {event}\n")),
        "{text}"
    );
    // With --signals each signal lists the events before it.
    let mut listed = args.to_vec();
    listed.push("--signals");
    let text = stdout(&runchart(&listed, &[&file]));
    assert!(
        text.contains(&format!("      events within 7d before it: {event}\n")),
        "{text}"
    );
    let mut json = args.to_vec();
    json.push("--json");
    let json: serde_json::Value =
        serde_json::from_str(&stdout(&runchart(&json, &[&file]))).unwrap();
    assert_eq!(
        json["rows"][0]["events"]["before_first"][0]["name"], "rule-change",
        "{json}"
    );
    assert_eq!(json["rows"][0]["events"]["distance"], "7d", "{json}");
}

/// The figures of the rate in a line of `report`: `g/t  rate r  95% [a, b]`.
fn report_figures(output: &Output) -> String {
    let text = stdout(output);
    let line = text
        .lines()
        .find(|line| line.starts_with("review v1: "))
        .unwrap_or_else(|| panic!("no line of review: {text}"));
    let figures = line.trim_start_matches("review v1: ");
    figures.split("  baseline").next().unwrap().to_owned()
}

#[test]
fn compare_around_an_event_gives_the_figures_of_the_same_split_by_dates() {
    let dir = workdir("compare-around");
    let events = write(&dir, "events.toml", EVENTS);
    let file = write(
        &dir,
        "records.jsonl",
        &records(60, two_groups, |unit| unit < 20 || unit % 3 == 0),
    );
    let around = runchart(
        &[
            "compare",
            "--around",
            "rule-change",
            "--events",
            events.to_str().unwrap(),
            "--metric",
            "review",
        ],
        &[&file],
    );
    assert_eq!(around.status.code(), Some(0), "{}", stderr(&around));
    let text = stdout(&around);
    assert!(
        text.contains("records split after the fact at a moment, not an experiment"),
        "{text}"
    );
    assert!(!text.contains("effect"), "{text}");
    assert!(!text.contains("verdict"), "{text}");
    let moment = "2026-12-01T00:20:00Z";
    let before = report_figures(&runchart(&["report", "--until", moment], &[&file]));
    let after = report_figures(&runchart(&["report", "--since", moment], &[&file]));
    assert!(
        text.contains(&format!(
            "    before: {before}  (20 units, from 2026-12-01T00:00:00Z to 2026-12-01T00:19:00Z)\n"
        )),
        "{text}\n{before}"
    );
    assert!(
        text.contains(&format!("    from it on: {after}  (40 units, ")),
        "{text}\n{after}"
    );
    // The same moment written as it is gives the same figures.
    let dated = runchart(
        &["compare", "--split-at", moment, "--metric", "review"],
        &[&file],
    );
    let figure_lines = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("    "))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(figure_lines(&stdout(&dated)), figure_lines(&text));
    let json = runchart(
        &[
            "compare",
            "--json",
            "--around",
            "rule-change",
            "--events",
            events.to_str().unwrap(),
            "--metric",
            "review",
        ],
        &[&file],
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let row = &json["rows"][0];
    assert_eq!(row["point"]["kind"], "event", "{json}");
    assert_eq!(row["point"]["name"], "rule-change", "{json}");
    assert_eq!(row["assignment"], "after_the_fact", "{json}");
    assert_eq!(row["before"]["estimate"]["total"], 20, "{json}");
    // An event the file does not hold is refused.
    let unknown = runchart(
        &[
            "compare",
            "--around",
            "none",
            "--events",
            events.to_str().unwrap(),
            "--metric",
            "review",
        ],
        &[&file],
    );
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains("no event named none"),
        "{}",
        stderr(&unknown)
    );
}

const MORE_EVENTS: &str = r#"
v = 1

[[event]]
name = "new-day"
at = "2026-12-02"

[[event]]
name = "rule-change"
at = "2026-12-01T00:20:00Z"

[[event]]
name = "control-only"
at = "2026-12-01T00:20:00Z"
scope = { group = "control" }
"#;

#[test]
fn compare_around_reads_a_date_at_the_offset_several_events_and_a_scope() {
    let dir = workdir("compare-around-more");
    let events = write(&dir, "events.toml", MORE_EVENTS);
    let file = write(
        &dir,
        "records.jsonl",
        &records(1200, two_groups, |unit| unit < 20 || unit % 3 == 0),
    );
    let around = |names: &[&str], extra: &[&str]| {
        let mut args = vec!["compare", "--events", events.to_str().unwrap()];
        for name in names {
            args.extend(["--around", *name]);
        }
        args.extend(["--metric", "review"]);
        args.extend_from_slice(extra);
        let output = runchart(&args, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        output
    };
    // (a) An event written as a date is read at --utc-offset: at +09:00,
    // 2026-12-02 starts at 2026-12-01T15:00:00Z, inside a UTC day. Its
    // sides are --until and --since of the same date at the same offset.
    let offset = ["--utc-offset", "+09:00"];
    let text = stdout(&around(&["new-day"], &offset));
    let mut until = vec!["report", "--until", "2026-12-02"];
    until.extend(offset);
    let mut since = vec!["report", "--since", "2026-12-02"];
    since.extend(offset);
    let before = report_figures(&runchart(&until, &[&file]));
    let after = report_figures(&runchart(&since, &[&file]));
    assert!(
        text.contains(&format!(
            "    before: {before}  (900 units, from 2026-12-01T09:00:00+09:00 to 2026-12-01T23:59:00+09:00)\n"
        )),
        "{text}\n{before}"
    );
    assert!(
        text.contains(&format!(
            "    from it on: {after}  (300 units, from 2026-12-02T00:00:00+09:00 to "
        )),
        "{text}\n{after}"
    );
    // A moment given as a date is named as that date, at the offset it was
    // read at, in the text and in the JSON; with no offset it is in UTC.
    let split_at = |extra: &[&str]| {
        let mut args = vec!["compare", "--split-at", "2026-12-02", "--metric", "review"];
        args.extend_from_slice(extra);
        let output = runchart(&args, &[&file]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };
    let at_offset = split_at(&offset);
    assert!(
        at_offset.contains(
            "before/after the moment 2026-12-02T00:00:00+09:00 on review v1: the units from 2026-12-02T00:00:00+09:00 on against the units before it"
        ),
        "{at_offset}"
    );
    // No moment of the output is left in UTC.
    assert!(!at_offset.contains(":00Z"), "{at_offset}");
    assert!(
        split_at(&[]).contains(
            "before/after the moment 2026-12-02T00:00:00Z on review v1: the units from 2026-12-02T00:00:00Z on"
        ),
        "{}",
        split_at(&[])
    );
    let json: serde_json::Value =
        serde_json::from_str(&split_at(&["--utc-offset", "+09:00", "--json"])).unwrap();
    let row = &json["rows"][0];
    assert_eq!(row["point"]["at"], "2026-12-02T00:00:00+09:00", "{json}");
    assert_eq!(
        row["before"]["first"], "2026-12-01T09:00:00+09:00",
        "{json}"
    );
    assert_eq!(row["after"]["first"], "2026-12-02T00:00:00+09:00", "{json}");
    // (b) Two names give two readings, in the order given.
    let json = stdout(&around(&["rule-change", "new-day"], &["--json"]));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let rows = json["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{json}");
    assert_eq!(rows[0]["point"]["name"], "rule-change", "{json}");
    assert_eq!(rows[1]["point"]["name"], "new-day", "{json}");
    assert_eq!(rows[0]["before"]["estimate"]["total"], 20, "{json}");
    // (c) An event with a scope reads only the units of its scope on both
    // sides: the control units before and from 00:20, as --where of the
    // scope with --until and --since of the moment select them.
    let scoped = stdout(&around(&["control-only"], &[]));
    let moment = "2026-12-01T00:20:00Z";
    let before = report_figures(&runchart(
        &["report", "--where", "group=control", "--until", moment],
        &[&file],
    ));
    let after = report_figures(&runchart(
        &["report", "--where", "group=control", "--since", moment],
        &[&file],
    ));
    assert!(
        scoped.contains(&format!(
            "    before: {before}  (10 units, from 2026-12-01T00:00:00Z to 2026-12-01T00:18:00Z)\n"
        )),
        "{scoped}\n{before}"
    );
    assert!(
        scoped.contains(&format!("    from it on: {after}  (590 units, ")),
        "{scoped}\n{after}"
    );
    assert!(scoped.contains("only group=control"), "{scoped}");
}
