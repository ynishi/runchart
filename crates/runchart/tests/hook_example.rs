//! Runs the example hook `examples/hooks/record.py` on the sample hook inputs
//! in `examples/hooks/samples/` and reads what it wrote with the `runchart`
//! binary: every line it writes is read.
#![cfg(feature = "cli")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SAMPLES: [&str; 7] = [
    "post-tool-use.json",
    "post-tool-use-failure.json",
    "subagent-stop-pass.json",
    "subagent-stop-reject.json",
    "user-prompt-submit.json",
    "interrupt.json",
    "unknown-event.json",
];

/// The workspace root: two levels above this package.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

fn python_is_there() -> bool {
    Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Runs the hook in `dir` with `input` on standard input, writing to `records`.
fn hook(dir: &Path, records: &Path, input: &[u8]) -> Output {
    let mut child = Command::new("python3")
        .arg(root().join("examples/hooks/record.py"))
        .env("RUNCHART_RECORDS", records)
        .env_remove("RUNCHART_HOOK_DUMP")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn assert_quiet_success(output: &Output, what: &str) {
    assert_eq!(output.status.code(), Some(0), "{what}: {output:?}");
    assert!(output.stdout.is_empty(), "{what} printed: {output:?}");
}

#[test]
fn a_sub_agent_that_stops_again_is_one_unit_with_a_trial_a_stop() {
    if !python_is_there() {
        eprintln!("python3 is not on the PATH; the example hook is not run");
        return;
    }
    let dir = std::env::temp_dir().join(format!("runchart-hook-again-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let records = dir.join("records.jsonl");
    let errors = dir.join("records.jsonl.errors");
    let _ = std::fs::remove_file(&records);
    let _ = std::fs::remove_file(&errors);

    // The agent ends its task with a verdict, then is sent two further
    // messages and stops after each: three stops of one agent id.
    for sample in [
        "subagent-stop-pass.json",
        "subagent-stop-again.json",
        "subagent-stop-again.json",
    ] {
        let input = std::fs::read(root().join("examples/hooks/samples").join(sample)).unwrap();
        assert_quiet_success(&hook(&dir, &records, &input), sample);
    }
    assert!(!errors.exists(), "{:?}", std::fs::read_to_string(&errors));

    // Three trials with three ids, all of the one unit.
    let written = std::fs::read_to_string(&records).unwrap();
    let trials: Vec<serde_json::Value> = written
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|record| record["kind"] == "trial")
        .collect();
    assert_eq!(trials.len(), 3, "{written}");
    let ids: std::collections::BTreeSet<&str> = trials
        .iter()
        .map(|trial| trial["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3, "{written}");
    for trial in &trials {
        assert_eq!(trial["unit"], "agent-0001", "{written}");
        assert!(
            trial["id"].as_str().unwrap().starts_with("agent-0001@"),
            "{written}"
        );
    }

    // Every line is read, and the agent is counted once.
    let report = Command::new(env!("CARGO_BIN_EXE_runchart"))
        .arg("report")
        .arg(&records)
        .output()
        .unwrap();
    let text = String::from_utf8(report.stdout.clone()).unwrap();
    assert_eq!(report.status.code(), Some(0), "{report:?}");
    assert!(text.contains("input: 4 lines read, 0 unread"), "{text}");
    assert!(text.contains("review v1: 1/1"), "{text}");
}

#[test]
fn the_example_hook_writes_records_that_are_all_read() {
    if !python_is_there() {
        eprintln!("python3 is not on the PATH; the example hook is not run");
        return;
    }
    let dir = std::env::temp_dir().join(format!("runchart-hook-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let records = dir.join("records.jsonl");
    let errors = dir.join("records.jsonl.errors");
    let _ = std::fs::remove_file(&records);
    let _ = std::fs::remove_file(&errors);

    for sample in SAMPLES {
        let input = std::fs::read(root().join("examples/hooks/samples").join(sample)).unwrap();
        assert_quiet_success(&hook(&dir, &records, &input), sample);
    }
    assert!(
        !errors.exists(),
        "the samples left errors: {:?}",
        std::fs::read_to_string(&errors)
    );

    let report = Command::new(env!("CARGO_BIN_EXE_runchart"))
        .arg("report")
        .arg(&records)
        .output()
        .unwrap();
    let text = String::from_utf8(report.stdout.clone()).unwrap();
    assert_eq!(report.status.code(), Some(0), "{report:?}");
    assert!(text.contains("input: 10 lines read, 0 unread"), "{text}");
    assert!(text.contains("tool-ok v1: 1/2"), "{text}");
    assert!(text.contains("review v1: 1/2"), "{text}");
    assert!(text.contains("uninterrupted v1: 0/1"), "{text}");

    // An input that is not JSON is written to the side file, and the hook
    // still exits 0 without a word.
    assert_quiet_success(&hook(&dir, &records, b"not json\n"), "not json");
    let written = std::fs::read_to_string(&errors).unwrap();
    assert_eq!(written.lines().count(), 1, "{written}");
}
