//! Runs the example hook `examples/hooks/record.py` on the sample hook inputs
//! in `examples/hooks/samples/` and reads what it wrote with the `runchart`
//! binary: every line it writes is read.
#![cfg(feature = "cli")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SAMPLES: [&str; 8] = [
    "post-tool-use.json",
    "post-tool-use-failure.json",
    "subagent-start.json",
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
        // No start was noted for the agent: no stop has a duration, and
        // the hook leaves no side file of starts.
        assert!(trial.get("duration").is_none(), "{written}");
    }
    assert!(!dir.join("records.jsonl.starts").exists());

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

/// The trials among the lines of a records file.
fn trials_of(written: &str) -> Vec<serde_json::Value> {
    written
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|record| record["kind"] == "trial")
        .collect()
}

#[test]
fn a_sub_agent_whose_start_was_noted_has_a_duration_on_the_stop_that_follows_it() {
    if !python_is_there() {
        eprintln!("python3 is not on the PATH; the example hook is not run");
        return;
    }
    let dir = std::env::temp_dir().join(format!("runchart-hook-start-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let feed = |records: &Path, samples: &[&str]| {
        for suffix in ["", ".errors", ".starts"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", records.display()));
        }
        for sample in samples {
            let input = std::fs::read(root().join("examples/hooks/samples").join(sample)).unwrap();
            assert_quiet_success(&hook(&dir, records, &input), sample);
        }
        let errors = format!("{}.errors", records.display());
        assert!(
            !Path::new(&errors).exists(),
            "{:?}",
            std::fs::read_to_string(&errors)
        );
        std::fs::read_to_string(records).unwrap()
    };

    // The start of an agent, its stop, and a second stop after a further
    // message with no start between them.
    let records = dir.join("records.jsonl");
    let written = feed(
        &records,
        &[
            "subagent-start.json",
            "subagent-stop-pass.json",
            "subagent-stop-again.json",
        ],
    );
    let trials = trials_of(&written);
    assert_eq!(trials.len(), 2, "{written}");
    // The stop that follows the start carries the seconds since it.
    let duration = trials[0]["duration"]
        .as_f64()
        .unwrap_or_else(|| panic!("no duration: {written}"));
    assert!((0.0..600.0).contains(&duration), "{written}");
    // The stop that follows a stop has none: when the further message
    // reached the agent is not known.
    assert!(trials[1].get("duration").is_none(), "{written}");
    // The side file notes the start and the stop of the agent, each with
    // the agent and one time and nothing else.
    let noted = std::fs::read_to_string(dir.join("records.jsonl.starts")).unwrap();
    let noted: Vec<serde_json::Value> = noted
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(noted.len(), 2, "{noted:?}");
    for (line, what) in noted.iter().zip(["start", "stop"]) {
        let keys: Vec<&String> = line.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["agent", what], "{noted:?}");
        assert_eq!(line["agent"], "agent-0001", "{noted:?}");
        assert!(line[what].is_number(), "{noted:?}");
    }

    // An agent that started and stopped once: `report` on its cell counts
    // the unit, by its duration.
    let once = dir.join("once.jsonl");
    let written = feed(&once, &["subagent-start.json", "subagent-stop-pass.json"]);
    assert!(trials_of(&written)[0]["duration"].is_number(), "{written}");
    let report = Command::new(env!("CARGO_BIN_EXE_runchart"))
        .args(["report", "--cell", "reviewer"])
        .arg(&once)
        .output()
        .unwrap();
    let text = String::from_utf8(report.stdout.clone()).unwrap();
    assert_eq!(report.status.code(), Some(0), "{report:?}");
    assert!(text.contains("units of the slice: 1\n"), "{text}");
    let duration = text
        .lines()
        .find(|line| line.starts_with("duration v1: n 1  "))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(duration.contains("(units 1: counted 1, "), "{text}");

    // A side file that cannot be read as text: the stop is still written,
    // with no duration and no line of errors.
    let broken = dir.join("broken.jsonl");
    for suffix in ["", ".errors"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", broken.display()));
    }
    std::fs::write(format!("{}.starts", broken.display()), [0xff, 0xfe, b'\n']).unwrap();
    let input =
        std::fs::read(root().join("examples/hooks/samples/subagent-stop-pass.json")).unwrap();
    assert_quiet_success(&hook(&dir, &broken, &input), "a broken side file");
    let written = std::fs::read_to_string(&broken).unwrap();
    let trials = trials_of(&written);
    assert_eq!(trials.len(), 1, "{written}");
    assert!(trials[0].get("duration").is_none(), "{written}");
    assert!(!Path::new(&format!("{}.errors", broken.display())).exists());
}

#[test]
fn the_reason_of_a_failed_tool_call_is_a_kind_of_a_fixed_list_and_no_part_of_the_error() {
    if !python_is_there() {
        eprintln!("python3 is not on the PATH; the example hook is not run");
        return;
    }
    let dir = std::env::temp_dir().join(format!("runchart-hook-kinds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let records = dir.join("records.jsonl");
    let errors = dir.join("records.jsonl.errors");
    let _ = std::fs::remove_file(&records);
    let _ = std::fs::remove_file(&errors);

    // Errors that begin with a path, a host or an address of the machine
    // they ran on, and the kind each is to get. Only the first line is
    // read: the second line of the third holds words of another kind.
    let cases = [
        (
            "/work/someone/project/secret-name.txt: Permission denied",
            "denied",
        ),
        ("/var/data/private-dir/report.csv not found", "not-found"),
        (
            "Exit code 2\n/opt/tools/bin/build: permission denied, not found",
            "exit-code",
        ),
        ("connect ECONNREFUSED 192.0.2.7:8443", "network"),
        ("Request to host.internal.example timed out", "timeout"),
        ("D:\\Shared\\someone\\big.bin is too large", "too-large"),
        ("Rate limited by the service at 192.0.2.7", "rate-limit"),
        ("Invalid value for /etc/private-dir/thing", "invalid-input"),
        ("something odd happened in /srv/app/private-dir", "error"),
    ];
    for (index, (error, _)) in cases.iter().enumerate() {
        let input = serde_json::json!({
            "hook_event_name": "PostToolUseFailure",
            "session_id": "session-0001",
            "tool_name": "Bash",
            "tool_use_id": format!("call-{index}"),
            "error": error,
            "is_interrupt": false,
        });
        assert_quiet_success(&hook(&dir, &records, input.to_string().as_bytes()), error);
    }
    // An interrupted call, and a failure with no error text.
    for (ident, interrupted) in [("call-interrupted", true), ("call-silent", false)] {
        let input = serde_json::json!({
            "hook_event_name": "PostToolUseFailure",
            "tool_name": "Bash",
            "tool_use_id": ident,
            "is_interrupt": interrupted,
        });
        assert_quiet_success(&hook(&dir, &records, input.to_string().as_bytes()), ident);
    }
    // An interrupt of a prompt, whose reason is a text of the runtime.
    let input = std::fs::read(root().join("examples/hooks/samples/interrupt.json")).unwrap();
    assert_quiet_success(&hook(&dir, &records, &input), "interrupt");
    assert!(!errors.exists(), "{:?}", std::fs::read_to_string(&errors));

    let written = std::fs::read_to_string(&records).unwrap();
    let reason_of = |unit: &str| -> String {
        written
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|record| record["kind"] == "judgement" && record["unit"] == unit)
            .unwrap_or_else(|| panic!("{unit}: {written}"))["reason"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    for (index, (error, kind)) in cases.iter().enumerate() {
        assert_eq!(reason_of(&format!("call-{index}")), *kind, "{error}");
    }
    assert_eq!(reason_of("call-interrupted"), "interrupted");
    assert_eq!(reason_of("call-silent"), "error");
    assert_eq!(reason_of("prompt-0002"), "interrupted");
    // Every reason is a word of the list the doc of the hook gives.
    let listed = [
        "interrupted",
        "timeout",
        "rate-limit",
        "network",
        "denied",
        "too-large",
        "not-found",
        "invalid-input",
        "exit-code",
        "error",
    ];
    for line in written.lines() {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        if let Some(reason) = record.get("reason").and_then(|reason| reason.as_str()) {
            assert!(listed.contains(&reason), "{line}");
        }
    }
    // Nothing of the texts is in the records: no path, host, address or
    // word of the runtime's reason.
    for part in [
        "someone",
        "secret-name",
        "private-dir",
        "192.0.2",
        "internal.example",
        "/work",
        "/var",
        "/opt",
        "/srv",
        "Shared",
        "cancelled",
    ] {
        assert!(!written.contains(part), "{part}: {written}");
    }

    // The records are read, and `by-reason` lists the kinds.
    let listing = Command::new(env!("CARGO_BIN_EXE_runchart"))
        .args(["analyse", "--method", "by-reason", "--metric", "tool-ok"])
        .arg(&records)
        .output()
        .unwrap();
    let text = String::from_utf8(listing.stdout.clone()).unwrap();
    assert_eq!(listing.status.code(), Some(0), "{listing:?}");
    for kind in ["invalid-input", "rate-limit", "not-found", "exit-code"] {
        assert!(text.contains(kind), "{kind}: {text}");
    }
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
