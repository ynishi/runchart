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
        text.contains("difference (treatment - control): +1.000"),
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
    // A date is the start of that day at the offset: 2026-11-30T15:00Z.
    let dated = runchart(
        &["report", "--since", "2026-12-01", "--utc-offset", "+09:00"],
        &[&file],
    );
    let text = stdout(&dated);
    assert!(text.contains("review v1: 32/40"), "{text}");
    assert!(
        text.contains("slice: since=2026-11-30T15:00:00Z, utc offset=+09:00"),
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
        stderr(&unknown).contains("@day, @week and @month"),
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
    assert!(!report.contains("no unit of the slice"), "{report}");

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
    assert!(report.contains("(units 0: "), "{report}");
    assert!(
        report.contains("no unit of the slice was judged so: reason review=typo\n"),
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
