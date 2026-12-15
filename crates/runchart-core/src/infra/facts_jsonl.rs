//! The records file, version 1: JSON Lines, one record a line.
//!
//! Every line carries its version (`"v":1`) and its kind. A trial:
//!
//! ```text
//! {"v":1,"kind":"trial","id":"t-17","unit":"task-9","cell":"implement",
//!  "run":"agent-3f2a","at":"2026-12-12T09:30:15Z",
//!  "conditions":{"model":"m-large","group":"control"},
//!  "cost":0.42,"duration":{"absent":"the run was interrupted"}}
//! ```
//!
//! A judgement, of a unit of work (`"unit"`) or of one trial (`"trial"`):
//!
//! ```text
//! {"v":1,"kind":"judgement","lens":"review","unit":"task-9",
//!  "verdict":"good","at":"2026-12-12T10:02:00Z"}
//! ```
//!
//! (Each record is one line in the file; the trial is wrapped here to fit.)
//!
//! A trial may carry other measured values by name, and a bad verdict its
//! reason:
//!
//! ```text
//! {"v":1,"kind":"trial", ..., "values":{"queue_wait":12.5,"brief_size":{"absent":"not kept"}}}
//! {"v":1,"kind":"judgement", ..., "verdict":"bad","reason":"spec"}
//! ```
//!
//! A trial may name the case it is an instance of, so that the same piece
//! of work done under two conditions can be paired (the method `paired`):
//!
//! ```text
//! {"v":1,"kind":"trial", ..., "case":"fix-login-bug"}
//! ```
//!
//! - `run`, `conditions`, `cost`, `duration`, `values` and `case` may be left
//!   out of a trial. A value left out is absent with the reason "not
//!   recorded"; a value that could not be measured is written
//!   `{"absent":"<why>"}`. Neither is 0.
//! - Each entry of `values` is a number at or above 0 or `{"absent":"<why>"}`;
//!   its name is a value name, and not `cost` or `duration`, which are keys of
//!   their own, nor `@trials` or `@judgements`, the names of the counts
//!   runchart makes itself; any other name, one starting with `@` too, is a
//!   named value. A name a trial does not carry is not measured for it.
//! - `reason` may be given on a judgement with the verdict `"bad"` only.
//! - `duration` is in seconds; `at` is RFC 3339.
//! - `verdict` is `"good"` or `"bad"`.
//!
//! `values`, `reason` and `case` were added to version 1 as optional keys: a
//! file without them reads as before.
//!
//! # The ids
//!
//! This is the one statement of what an id has to be; a tool that writes
//! records follows it.
//!
//! - A trial id is unique over all the files given to one command, not only
//!   within one file: two files that overlap are read as one input.
//! - The same trial written again (a line equal to an earlier trial in every
//!   key, such as an event delivered twice) is ignored with a notice: it is
//!   an unread line `the same trial again`, and no figure changes.
//! - Another trial under an id already read is not read: the first trial of
//!   the id stands, and the later line is an unread line `another trial with
//!   the id of line N`, naming the line of the first (and its file, when it
//!   is another). Judgements naming that id count for the trial that stands.
//!   What the later line holds (its unit, cell, time, conditions, cost and
//!   values) is in no figure, so fix the writer.
//! - Either way the command exits with 3, as for any unread line, and the
//!   summary of the input counts the repeats and the conflicts apart from
//!   the other unread lines.
//! - A unit id is shared on purpose: every trial of one piece of work (a run
//!   and its runs again) carries the unit's id, and the unit is what a rate
//!   counts. A judgement carries no id and is never left out: several
//!   judgements of one unit are meant, and which stands is the rule of the
//!   metric.
//! - When the source has no id of its own, make one that is stable for the
//!   event: the source's id of the event, or a digest of what identifies it
//!   (the session, the moment, the step). A counter that starts again in each
//!   process or file gives two trials one id, and the second is not read.
//!
//! ```text
//! file ──► line ──► JSON ──► version and kind ──► DTO ──► trial / judgement
//!            │         │            │               │
//!            └─────────┴────────────┴───────────────┴──► unread: file, line, reason
//! ```
//!
//! Invariants:
//!
//! - a line that cannot be read is reported with its file, its line number
//!   and the reason, and the others are still read;
//! - each trial read is handed over with its file and line
//!   ([`ReadTrial`]), so that the use case reports a second trial of an id at
//!   its line; the adapter itself does not look at the ids;
//! - a line of another version is reported as unread, not guessed at;
//! - a key the form does not have makes its line unread;
//! - an entry of `values` that is not a number or an absence, and a `reason`
//!   on a good verdict, make their line unread with the reason;
//! - a condition whose key starts with `@` makes its line unread: that mark
//!   is kept for the keys derived from the time of a trial (`@day`,
//!   `@week`, `@month`, `@hour`, `@weekday`), so a derived key never
//!   collides with a recorded one;
//! - an empty line is neither read nor unread.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::time;
use crate::app::ports::{FactSource, Facts, Origin, ReadTrial, SourceError, Unread};
use crate::domain::fact::{
    AbsentReason, Amount, CaseId, Cell, ConditionKey, Conditions, Judgement, Lens, Measure, Reason,
    RunKey, Subject, Trial, TrialId, UnitId, ValueName, Verdict,
};
use crate::domain::metric::{ValueOf, ValueOfError};
use crate::domain::period::{DERIVED_MARK, DerivedKey};

/// The version of the form this adapter reads.
pub const VERSION: u64 = 1;

/// Records files of version 1, read one after another.
#[derive(Debug, Clone)]
pub struct JsonlFacts {
    paths: Vec<PathBuf>,
}

impl JsonlFacts {
    /// The files to read, in order.
    #[must_use]
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self { paths }
    }
}

impl FactSource for JsonlFacts {
    fn facts(&self) -> Result<Facts, SourceError> {
        let mut facts = Facts::default();
        for path in &self.paths {
            let text = super::read(path)?;
            read_text(&path.display().to_string(), &text, &mut facts);
        }
        Ok(facts)
    }
}

enum Record {
    Trial(Box<Trial>),
    Judgement(Judgement),
}

fn read_text(source: &str, text: &str, facts: &mut Facts) {
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match read_line(line) {
            Ok(Record::Trial(trial)) => {
                facts.trials.push(ReadTrial {
                    trial: *trial,
                    origin: Origin {
                        source: source.to_owned(),
                        line: index + 1,
                    },
                });
                facts.lines_read += 1;
            }
            Ok(Record::Judgement(judgement)) => {
                facts.judgements.push(judgement);
                facts.lines_read += 1;
            }
            Err(reason) => facts.unread.push(Unread {
                source: source.to_owned(),
                line: index + 1,
                reason,
                kind: None,
            }),
        }
    }
}

fn read_line(line: &str) -> Result<Record, String> {
    let value: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("not JSON: {error}"))?;
    let serde_json::Value::Object(mut fields) = value else {
        return Err("not a JSON object".to_owned());
    };
    match fields
        .remove("v")
        .as_ref()
        .and_then(serde_json::Value::as_u64)
    {
        Some(VERSION) => {}
        Some(other) => return Err(format!("version {other}; this reads version {VERSION}")),
        None => return Err("no version (\"v\")".to_owned()),
    }
    let kind = fields.remove("kind");
    let rest = serde_json::Value::Object(fields);
    match kind.as_ref().and_then(serde_json::Value::as_str) {
        Some("trial") => serde_json::from_value::<TrialDto>(rest)
            .map_err(|error| error.to_string())?
            .into_trial()
            .map(|trial| Record::Trial(Box::new(trial))),
        Some("judgement") => serde_json::from_value::<JudgementDto>(rest)
            .map_err(|error| error.to_string())?
            .into_judgement()
            .map(Record::Judgement),
        Some(other) => Err(format!("unknown kind {other:?}")),
        None => Err("no kind (\"kind\")".to_owned()),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum MeasureDto {
    Value(f64),
    Absent { absent: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrialDto {
    id: String,
    unit: String,
    cell: String,
    #[serde(default)]
    run: Option<String>,
    at: String,
    #[serde(default)]
    conditions: BTreeMap<String, String>,
    #[serde(default)]
    cost: Option<MeasureDto>,
    #[serde(default)]
    duration: Option<MeasureDto>,
    #[serde(default)]
    values: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    case: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JudgementDto {
    lens: String,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    trial: Option<String>,
    verdict: String,
    at: String,
    #[serde(default)]
    reason: Option<String>,
}

fn moment(text: &str) -> Result<crate::domain::fact::Timestamp, String> {
    time::parse(text).ok_or_else(|| format!("\"at\" is not an RFC 3339 moment: {text:?}"))
}

fn measure(dto: Option<MeasureDto>) -> Result<Measure<Amount>, String> {
    let absent = |reason: &str| {
        AbsentReason::new(reason)
            .map(Measure::Absent)
            .map_err(|error| error.to_string())
    };
    match dto {
        Some(MeasureDto::Value(value)) => Amount::new(value)
            .map(Measure::Present)
            .map_err(|error| error.to_string()),
        Some(MeasureDto::Absent { absent: reason }) => absent(&reason),
        None => absent("not recorded"),
    }
}

/// Reads one entry of `values`: a number, or `{"absent":"<why>"}`.
fn named_value(
    name: String,
    value: serde_json::Value,
) -> Result<(ValueName, Measure<Amount>), String> {
    // The checks run in this order: a reserved name, the form, the name.
    // `@judgements` without a lens is refused as needing one: it is the name
    // of a count all the same.
    let value_name = match ValueOf::from_name(&name, None) {
        Ok(ValueOf::Named(value_name)) => Ok(value_name),
        Ok(ValueOf::Cost | ValueOf::Duration) => {
            return Err(format!(
                "\"values\" holds {name:?}, which is a key of the trial of its own"
            ));
        }
        Ok(ValueOf::Trials | ValueOf::Judgements(_)) | Err(ValueOfError::NeedsLens) => {
            return Err(format!(
                "\"values\" holds {name:?}, the name of a count runchart makes (@trials, @judgements); rename the value"
            ));
        }
        Err(error) => Err(error.to_string()),
    };
    let not_of_the_form = || format!("\"values\".{name:?} is a number or {{\"absent\":\"<why>\"}}");
    let dto = serde_json::from_value::<MeasureDto>(value).map_err(|_| not_of_the_form())?;
    let measure = measure(Some(dto)).map_err(|error| format!("\"values\".{name:?}: {error}"))?;
    Ok((value_name?, measure))
}

impl TrialDto {
    fn into_trial(self) -> Result<Trial, String> {
        let text = |error: crate::domain::fact::TextError| error.to_string();
        let mut conditions = Conditions::new();
        for (key, value) in self.conditions {
            let key = ConditionKey::new(key).map_err(text)?;
            if key.is_derived() {
                return Err(format!(
                    "the condition {:?} starts with {DERIVED_MARK}, which marks a key derived from the time of a trial ({}); rename the condition",
                    key.as_str(),
                    DerivedKey::listed(&DerivedKey::ALL, "and")
                ));
            }
            conditions.insert(key, value);
        }
        let values = self
            .values
            .into_iter()
            .map(|(name, value)| named_value(name, value))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        Ok(Trial {
            id: TrialId::new(self.id).map_err(text)?,
            unit: UnitId::new(self.unit).map_err(text)?,
            cell: Cell::new(self.cell).map_err(text)?,
            run: self.run.map(RunKey::new).transpose().map_err(text)?,
            at: moment(&self.at)?,
            conditions,
            cost: measure(self.cost)?,
            duration: measure(self.duration)?,
            values,
            case: self.case.map(CaseId::new).transpose().map_err(text)?,
        })
    }
}

impl JudgementDto {
    fn into_judgement(self) -> Result<Judgement, String> {
        let text = |error: crate::domain::fact::TextError| error.to_string();
        let subject = match (self.unit, self.trial) {
            (Some(unit), None) => Subject::Unit(UnitId::new(unit).map_err(text)?),
            (None, Some(trial)) => Subject::Trial(TrialId::new(trial).map_err(text)?),
            (Some(_), Some(_)) => {
                return Err("a judgement is of a unit or of a trial, not both".to_owned());
            }
            (None, None) => return Err("no \"unit\" and no \"trial\"".to_owned()),
        };
        let verdict = match self.verdict.as_str() {
            "good" => Verdict::Good,
            "bad" => Verdict::Bad,
            other => return Err(format!("\"verdict\" is \"good\" or \"bad\", not {other:?}")),
        };
        let reason = match (self.reason, verdict) {
            (None, _) => None,
            (Some(reason), Verdict::Bad) => Some(Reason::new(reason).map_err(text)?),
            (Some(_), Verdict::Good) => {
                return Err("a \"reason\" is given with the verdict \"bad\" only".to_owned());
            }
        };
        Ok(Judgement {
            lens: Lens::new(self.lens).map_err(text)?,
            subject,
            verdict,
            at: moment(&self.at)?,
            reason,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn read(text: &str) -> Facts {
        let mut facts = Facts::default();
        read_text("records.jsonl", text, &mut facts);
        facts
    }

    const TRIAL: &str = r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"implement","run":"r1","at":"2026-12-12T09:30:15Z","conditions":{"model":"m"},"cost":0.42,"duration":{"absent":"interrupted"}}"#;
    const JUDGEMENT: &str = r#"{"v":1,"kind":"judgement","lens":"review","unit":"u1","verdict":"good","at":"2026-12-12T10:02:00Z"}"#;

    #[test]
    fn a_trial_and_a_judgement_are_read() {
        let facts = read(&format!("{TRIAL}\n\n{JUDGEMENT}\n"));
        assert_eq!((facts.lines_read, facts.unread.len()), (2, 0));
        let trial = &facts.trials[0].trial;
        assert_eq!(trial.id.as_str(), "t1");
        assert_eq!(trial.cost, Measure::Present(Amount::new(0.42).unwrap()));
        assert!(matches!(&trial.duration, Measure::Absent(why) if why.as_str() == "interrupted"));
        assert_eq!(facts.judgements[0].verdict, Verdict::Good);
    }

    #[test]
    fn a_value_left_out_is_absent_and_not_0() {
        let facts = read(
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z"}"#,
        );
        let cost = &facts.trials[0].trial.cost;
        assert!(matches!(cost, Measure::Absent(why) if why.as_str() == "not recorded"));
    }

    #[test]
    fn a_line_that_cannot_be_read_is_reported_with_its_number_and_reason() {
        let text = [
            "not json",
            r#"{"v":2,"kind":"trial"}"#,
            r#"{"kind":"trial"}"#,
            r#"{"v":1,"kind":"note"}"#,
            r#"{"v":1,"kind":"judgement","lens":"review","unit":"u1","verdict":"fine","at":"2026-12-12T10:02:00Z"}"#,
            r#"{"v":1,"kind":"judgement","lens":"review","unit":"u1","verdict":"good","at":"2026-12-12T10:02:00Z","extra":1}"#,
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"yesterday"}"#,
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","cost":-1}"#,
            JUDGEMENT,
        ]
        .join("\n");
        let facts = read(&text);
        assert_eq!(facts.lines_read, 1);
        let lines: Vec<usize> = facts.unread.iter().map(|unread| unread.line).collect();
        assert_eq!(lines, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(facts.unread[1].reason.contains("version 2"));
        assert!(facts.unread[4].reason.contains("fine"));
        assert!(
            facts
                .unread
                .iter()
                .all(|unread| unread.source == "records.jsonl")
        );
    }

    #[test]
    fn named_values_and_the_reason_of_a_bad_verdict_are_read() {
        let text = [
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"wait":12.5,"size":{"absent":"not kept"}}}"#,
            r#"{"v":1,"kind":"judgement","lens":"review","unit":"u1","verdict":"bad","reason":"spec","at":"2026-12-12T10:02:00Z"}"#,
        ]
        .join("\n");
        let facts = read(&text);
        assert_eq!((facts.lines_read, facts.unread.len()), (2, 0));
        let values = &facts.trials[0].trial.values;
        assert_eq!(
            values.get(&ValueName::new("wait").unwrap()),
            Some(&Measure::Present(Amount::new(12.5).unwrap()))
        );
        assert!(matches!(
            values.get(&ValueName::new("size").unwrap()),
            Some(Measure::Absent(why)) if why.as_str() == "not kept"
        ));
        assert_eq!(
            facts.judgements[0].reason.as_ref().map(Reason::as_str),
            Some("spec")
        );
        // A file without them reads as before.
        let before = read(&format!("{TRIAL}\n{JUDGEMENT}"));
        assert!(before.trials[0].trial.values.is_empty());
        assert_eq!(before.judgements[0].reason, None);
    }

    #[test]
    fn a_bad_value_or_a_reason_on_a_good_verdict_is_unread_with_why() {
        let text = [
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"wait":"long"}}"#,
            r#"{"v":1,"kind":"trial","id":"t2","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"wait":-1}}"#,
            r#"{"v":1,"kind":"trial","id":"t3","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"cost":1}}"#,
            r#"{"v":1,"kind":"judgement","lens":"review","unit":"u1","verdict":"good","reason":"spec","at":"2026-12-12T10:02:00Z"}"#,
        ]
        .join("\n");
        let facts = read(&text);
        assert_eq!(facts.lines_read, 0);
        let reasons: Vec<&str> = facts.unread.iter().map(|u| u.reason.as_str()).collect();
        assert!(reasons[0].contains("\"wait\""), "{reasons:?}");
        assert!(reasons[1].contains("\"wait\""), "{reasons:?}");
        assert!(reasons[2].contains("\"cost\""), "{reasons:?}");
        assert!(reasons[3].contains("reason"), "{reasons:?}");
    }

    #[test]
    fn a_condition_that_starts_with_the_mark_of_a_derived_key_is_unread() {
        let facts = read(
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","conditions":{"@month":"2026-12"}}"#,
        );
        assert_eq!((facts.lines_read, facts.unread.len()), (0, 1));
        assert!(
            facts.unread[0].reason.contains("\"@month\""),
            "{}",
            facts.unread[0].reason
        );
    }

    #[test]
    fn each_trial_comes_with_its_file_and_line_and_the_ids_are_not_looked_at() {
        let facts = read(&format!("{TRIAL}\n{JUDGEMENT}\n\n{TRIAL}\n"));
        // The adapter hands both over; the use case decides on the id.
        assert_eq!(facts.trials.len(), 2);
        let lines: Vec<(&str, usize)> = facts
            .trials
            .iter()
            .map(|read| (read.origin.source.as_str(), read.origin.line))
            .collect();
        assert_eq!(lines, [("records.jsonl", 1), ("records.jsonl", 4)]);
    }

    #[test]
    fn a_case_is_read_and_a_file_without_it_reads_as_before() {
        let facts = read(
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","case":"fix-login"}"#,
        );
        assert_eq!(
            facts.trials[0].trial.case.as_ref().map(CaseId::as_str),
            Some("fix-login")
        );
        assert_eq!(read(TRIAL).trials[0].trial.case, None);
        let empty = read(
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","case":""}"#,
        );
        assert_eq!(empty.unread.len(), 1);
        assert!(
            empty.unread[0].reason.contains("a case"),
            "{:?}",
            empty.unread
        );
    }

    #[test]
    fn a_value_named_as_a_count_is_unread_and_another_name_with_the_mark_is_read() {
        let text = [
            r#"{"v":1,"kind":"trial","id":"t1","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"@trials":3}}"#,
            r#"{"v":1,"kind":"trial","id":"t2","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"@judgements":3}}"#,
            r#"{"v":1,"kind":"trial","id":"t3","unit":"u1","cell":"c","at":"2026-12-12T09:30:15Z","values":{"@runs":3}}"#,
        ]
        .join("\n");
        let facts = read(&text);
        assert_eq!((facts.lines_read, facts.unread.len()), (1, 2));
        for (unread, name) in facts.unread.iter().zip(["\"@trials\"", "\"@judgements\""]) {
            assert!(
                unread.reason.contains(name) && unread.reason.contains("a count"),
                "{}",
                unread.reason
            );
        }
        // Only the two exact names are reserved: `@runs` is a named value.
        let values = &facts.trials[0].trial.values;
        assert_eq!(
            values.get(&ValueName::new("@runs").unwrap()),
            Some(&Measure::Present(Amount::new(3.0).unwrap()))
        );
    }

    #[test]
    fn a_missing_file_is_told_from_an_unreadable_one() {
        let missing = JsonlFacts::new(vec![PathBuf::from("/nonexistent/records.jsonl")]);
        assert!(matches!(missing.facts(), Err(SourceError::NotFound { .. })));
        // A directory is there and cannot be read as a file.
        let directory = JsonlFacts::new(vec![std::env::temp_dir()]);
        assert!(matches!(
            directory.facts(),
            Err(SourceError::Unreadable { .. })
        ));
    }
}
