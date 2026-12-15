//! Tests of every use case, with the fixtures they share.

use super::*;
use crate::app::ports::{Costs, Facts, ReadTrial};
use crate::domain::estimate::Standing;
use crate::domain::fact::tests::{judgement, trial};
use crate::domain::fact::{AbsentReason, Timestamp};
use crate::domain::metric::Figure;
use crate::domain::period::UtcOffset;

struct Given(Facts);

impl FactSource for Given {
    fn facts(&self) -> Result<Facts, SourceError> {
        Ok(self.0.clone())
    }
}

struct GivenCosts(Costs);

impl CostSource for GivenCosts {
    fn costs(&self) -> Result<Costs, SourceError> {
        Ok(self.0.clone())
    }
}

/// Units of a group, each at the moment of its index within the group:
/// two groups made this way overlap in time, as assigned groups do.
fn grouped(group: &str, good: usize, total: usize, facts: &mut Facts) {
    let key = ConditionKey::new("group").unwrap();
    for index in 0..total {
        let unit = format!("{group}-{index}");
        let at = index as i64;
        let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
        one.conditions.insert(key.clone(), group.to_owned());
        add_trial(facts, one);
        facts
            .judgements
            .push(judgement("review", &unit, index < good, at));
    }
}

/// A trial with where it was read.
fn read_at(trial: Trial, origin: Origin) -> ReadTrial {
    ReadTrial { trial, origin }
}

/// Hands a trial over as read on the next line of `records.jsonl`.
fn add_trial(facts: &mut Facts, trial: Trial) {
    let line = facts.trials.len() + 1;
    facts.trials.push(read_at(trial, at("records.jsonl", line)));
}

/// Trials as read on the lines of `records.jsonl`, one a line from 1.
fn read_in_order(trials: Vec<Trial>) -> Vec<ReadTrial> {
    let mut facts = Facts::default();
    for trial in trials {
        add_trial(&mut facts, trial);
    }
    facts.trials
}

fn input_of_two_groups() -> Input {
    let mut facts = Facts::default();
    grouped("control", 48, 80, &mut facts);
    grouped("treatment", 56, 70, &mut facts);
    load(&Given(facts), None).unwrap()
}

fn split(cost: Option<&str>) -> Split {
    Split {
        condition: ConditionKey::new("group").unwrap(),
        reference: "control".to_owned(),
        other: "treatment".to_owned(),
        cost: cost.map(|id| MetricId::new(id).unwrap()),
    }
}

fn absent() -> Measure<Amount> {
    Measure::Absent(AbsentReason::new("not recorded").unwrap())
}

fn joined(trials: Vec<Trial>, costs: &[(&str, f64)]) -> Input {
    let facts = Facts {
        trials: read_in_order(trials),
        ..Facts::default()
    };
    let costs = Costs {
        by_run: costs
            .iter()
            .map(|(run, cost)| (RunKey::new(*run).unwrap(), Amount::new(*cost).unwrap()))
            .collect(),
        ..Costs::default()
    };
    load(&Given(facts), Some(&GivenCosts(costs))).unwrap()
}

fn of_run(id: &str, unit: &str, at: i64, run: &str, cost: Measure<Amount>) -> Trial {
    let mut one = trial(id, unit, "implement", at);
    one.run = Some(RunKey::new(run).unwrap());
    one.cost = cost;
    one
}

#[test]
fn a_report_has_a_row_for_each_metric_with_its_counts() {
    let input = input_of_two_groups();
    let defined = definitions(None, &input.records).unwrap();
    let rows = report(&input, &defined, &Slice::whole()).rows;
    assert_eq!(rows.len(), 3);
    let Figure::Rate {
        estimate, standing, ..
    } = rows[0].figure
    else {
        panic!("a rate first");
    };
    assert_eq!((estimate.good, estimate.total), (104, 150));
    assert_eq!(standing, Standing::Below);
    assert_eq!(rows[0].counts.selected, 150);
}

#[test]
fn the_counts_of_the_parts_add_up_to_the_whole() {
    let input = input_of_two_groups();
    let defined = definitions(None, &input.records).unwrap();
    let key = ConditionKey::new("group").unwrap();
    let part = |value: &str| {
        let slice = Slice::whole().with_condition(key.clone(), value);
        report(&input, &defined, &slice).rows[0].counts.counted
    };
    let whole = report(&input, &defined, &Slice::whole()).rows[0]
        .counts
        .counted;
    assert_eq!(part("control") + part("treatment"), whole);
}

#[test]
fn groups_split_after_the_fact_get_figures_and_no_verdict() {
    let input = input_of_two_groups();
    let defined = definitions(None, &input.records).unwrap();
    let metric = MetricId::new("review").unwrap();
    let without = split(None);
    let compared = compare_groups(&input, &defined, &Slice::whole(), &without, &metric).unwrap();
    let row = &compared.rows[0];
    assert_eq!(row.kind, CompareKind::AfterTheFact);
    assert!((row.comparison.difference().unwrap().value - 0.2).abs() < 1e-9);
    assert_eq!(row.comparison.cost_ratio(), None);
    let with = split(Some("cost"));
    let compared = compare_groups(&input, &defined, &Slice::whole(), &with, &metric).unwrap();
    assert_eq!(compared.rows[0].comparison.cost_ratio(), Some(1.0));
}

#[test]
fn the_metrics_of_a_comparison_are_checked() {
    let input = input_of_two_groups();
    let defined = definitions(None, &input.records).unwrap();
    let whole = Slice::whole();
    let review = MetricId::new("review").unwrap();
    let cost = MetricId::new("cost").unwrap();
    assert!(matches!(
        compare_groups(&input, &defined, &whole, &split(None), &cost),
        Err(UseCaseError::NotARate(_))
    ));
    assert!(matches!(
        compare_groups(&input, &defined, &whole, &split(Some("review")), &review),
        Err(UseCaseError::NotAValue(_))
    ));
    assert!(matches!(
        compare_groups(&input, &defined, &whole, &split(Some("missing")), &review),
        Err(UseCaseError::UnknownMetric(_))
    ));
}

#[test]
fn a_slice_that_fixes_the_condition_of_the_split_is_refused() {
    let input = input_of_two_groups();
    let defined = definitions(None, &input.records).unwrap();
    let slice = Slice::whole().with_condition(ConditionKey::new("group").unwrap(), "control");
    let metric = MetricId::new("review").unwrap();
    assert!(matches!(
        compare_groups(&input, &defined, &slice, &split(None), &metric),
        Err(UseCaseError::SplitInSlice(_))
    ));
}

#[test]
fn an_experiment_is_judged_only_at_its_count() {
    let input = input_of_two_groups();
    let defaults = Definitions::defaults_for(&input.records);
    let declare = |needed| {
        let experiment = Experiment::new(
            ExperimentName::new("prompt").unwrap(),
            ConditionKey::new("group").unwrap(),
            "control",
            "treatment",
            MetricId::new("review").unwrap(),
            needed,
        )
        .unwrap();
        Definitions::new(
            defaults.metrics().to_vec(),
            Vec::new(),
            vec![experiment],
            Vec::new(),
        )
        .unwrap()
    };
    let whole = Slice::whole();
    let below = compare_experiments(&input, &declare(75), &whole, None).unwrap();
    assert!(matches!(
        below.rows[0].kind,
        CompareKind::Experiment {
            state: ExperimentState::Collecting {
                missing_other: 5,
                ..
            },
            ..
        }
    ));
    let at = compare_experiments(&input, &declare(70), &whole, Some("prompt")).unwrap();
    assert!(matches!(
        at.rows[0].kind,
        CompareKind::Experiment {
            state: ExperimentState::Judged(_),
            ..
        }
    ));
    assert!(matches!(
        compare_experiments(&input, &declare(70), &whole, Some("other")),
        Err(UseCaseError::UnknownExperiment(_))
    ));
}

#[test]
fn a_cost_is_joined_by_the_run_key_and_the_rest_is_unattributed() {
    let mut without_run = trial("t2", "u2", "implement", 2);
    without_run.cost = absent();
    let input = joined(
        vec![of_run("t1", "u1", 1, "r1", absent()), without_run],
        &[("r1", 2.5), ("r9", 4.0)],
    );
    let trials = input.records.trials();
    assert_eq!(trials[0].cost, Measure::Present(Amount::new(2.5).unwrap()));
    assert!(matches!(trials[1].cost, Measure::Absent(_)));
    assert_eq!(input.summary.unattributed.len(), 1);
    assert_eq!(
        input.summary.unattributed[0].run,
        RunKey::new("r9").unwrap()
    );
}

#[test]
fn the_cost_of_a_run_with_several_trials_is_counted_once() {
    let input = joined(
        vec![
            of_run("t1", "u1", 1, "r1", absent()),
            of_run("t2", "u1", 2, "r1", absent()),
        ],
        &[("r1", 5.0)],
    );
    let trials = input.records.trials();
    assert_eq!(trials[0].cost, Measure::Present(Amount::new(5.0).unwrap()));
    assert_eq!(
        trials[1].cost,
        Measure::Carried(TrialId::new("t1").unwrap())
    );
    let defined = definitions(None, &input.records).unwrap();
    let cost = defined.metric(&MetricId::new("cost").unwrap()).unwrap();
    let series = cost.value_series(&input.records, &Slice::whole()).unwrap();
    assert_eq!(series.counts().counted, 1);
    assert!((series.points()[0].value.get() - 5.0).abs() < 1e-12);
}

#[test]
fn a_cost_of_the_records_stands_over_the_cost_of_the_run() {
    let own = Measure::Present(Amount::new(3.0).unwrap());
    let input = joined(
        vec![
            of_run("t1", "u1", 1, "r1", absent()),
            of_run("t2", "u1", 2, "r1", own.clone()),
        ],
        &[("r1", 5.0)],
    );
    let trials = input.records.trials();
    assert!(matches!(trials[0].cost, Measure::Absent(_)));
    assert_eq!(trials[1].cost, own);
    assert!(input.summary.unattributed.is_empty());
}

#[test]
fn a_run_without_a_price_is_listed_and_its_trials_say_why() {
    let facts = Facts {
        trials: read_in_order(vec![of_run("t1", "u1", 1, "r1", absent())]),
        ..Facts::default()
    };
    let costs = Costs {
        unpriced: vec![Unpriced {
            run: RunKey::new("r1").unwrap(),
            reason: "the model m-x is not in the price table".to_owned(),
        }],
        ..Costs::default()
    };
    let input = load(&Given(facts), Some(&GivenCosts(costs))).unwrap();
    assert_eq!(input.summary.unpriced.len(), 1);
    assert!(matches!(
        &input.records.trials()[0].cost,
        Measure::Absent(why) if why.as_str().contains("m-x")
    ));
}

fn with_analyses(input: &Input, analyses: Vec<AnalysisDefinition>) -> Definitions {
    let defaults = Definitions::defaults_for(&input.records);
    let experiment = Experiment::new(
        ExperimentName::new("prompt").unwrap(),
        ConditionKey::new("group").unwrap(),
        "control",
        "treatment",
        MetricId::new("review").unwrap(),
        50,
    )
    .unwrap();
    Definitions::new(
        defaults.metrics().to_vec(),
        Vec::new(),
        vec![experiment],
        analyses,
    )
    .unwrap()
}

fn defined(target: Target, method: &str) -> AnalysisDefinition {
    AnalysisDefinition::new(target, method, BTreeMap::new()).unwrap()
}

#[test]
fn analyse_runs_every_defined_analysis_in_order() {
    let input = input_of_two_groups();
    let review = Target::Metric(MetricId::new("review").unwrap());
    let prompt = Target::Experiment(ExperimentName::new("prompt").unwrap());
    let definitions = with_analyses(
        &input,
        vec![
            defined(review.clone(), "wilson"),
            defined(review, "by-factor"),
            defined(prompt, "newcombe"),
        ],
    );
    let report = analyse(&input, &definitions, &Slice::whole()).unwrap();
    let methods: Vec<&str> = report.rows.iter().map(|row| row.finding.method()).collect();
    assert_eq!(methods, ["wilson", "by-factor", "newcombe"]);
    assert_eq!(report.rows[0].counts.counted, 150);
    let groups = report.rows[2].groups.as_ref().unwrap();
    assert!(groups.assigned);
    assert_eq!(groups.split.other, "treatment");
    assert_eq!(report.rows[2].counts.counted, 150);
    // Assigned groups carry no note that they say nothing about cause.
    assert!(report.rows[2].finding.notes().is_empty());
}

#[test]
fn one_method_runs_ad_hoc_on_a_metric_or_on_groups_split_by_hand() {
    let input = input_of_two_groups();
    let definitions = definitions(None, &input.records).unwrap();
    let whole = Slice::whole();
    let review = MetricId::new("review").unwrap();
    let given = BTreeMap::from([("n".to_owned(), Param::Number(10.0))]);
    let report = analyse_one(
        &input,
        &definitions,
        &whole,
        "window-rule",
        given,
        &review,
        None,
    )
    .unwrap();
    assert_eq!(report.rows[0].finding.method(), "window-rule");
    let by_hand = split(None);
    let report = analyse_one(
        &input,
        &definitions,
        &whole,
        "newcombe",
        BTreeMap::new(),
        &review,
        Some(&by_hand),
    )
    .unwrap();
    assert!(!report.rows[0].groups.as_ref().unwrap().assigned);
    assert!(!report.rows[0].finding.notes().is_empty());
    let one = |method: &str, metric: &MetricId, split: Option<&Split>| {
        analyse_one(
            &input,
            &definitions,
            &whole,
            method,
            BTreeMap::new(),
            metric,
            split,
        )
    };
    assert!(matches!(
        one("newcombe", &review, None),
        Err(UseCaseError::NeedsGroups(_))
    ));
    assert!(matches!(
        one("wilson", &review, Some(&by_hand)),
        Err(UseCaseError::NotGroups(_))
    ));
    assert!(matches!(
        one("wilson", &MetricId::new("cost").unwrap(), None),
        Err(UseCaseError::WrongShape { .. })
    ));
    assert!(matches!(
        one("no-such", &review, None),
        Err(UseCaseError::Params(_))
    ));
}

/// The two groups, and five units with no group: 155 units in all.
fn input_with_ungrouped() -> Input {
    let mut facts = Facts::default();
    grouped("control", 48, 80, &mut facts);
    grouped("treatment", 56, 70, &mut facts);
    for index in 0..5 {
        let unit = format!("none-{index}");
        let at = facts.trials.len() as i64;
        let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
        one.cost = Measure::Present(Amount::new(2.0).unwrap());
        add_trial(&mut facts, one);
        facts.judgements.push(judgement("review", &unit, true, at));
    }
    load(&Given(facts), None).unwrap()
}

#[test]
fn report_by_gives_every_metric_for_each_group_and_the_rows_add_up() {
    let input = input_with_ungrouped();
    let defined = definitions(None, &input.records).unwrap();
    let key = ConditionKey::new("group").unwrap();
    let by = report_by(&input, &defined, &Slice::whole(), &key, 1).unwrap();
    assert_eq!(
        by.groups,
        [
            Group::Value("control".to_owned()),
            Group::Value("treatment".to_owned()),
            Group::NotRecorded
        ]
    );
    assert_eq!(by.rows.len(), defined.metrics().len() * 3);
    let whole = report(&input, &defined, &Slice::whole());
    for (index, row) in whole.rows.iter().enumerate() {
        let parts = &by.rows[index * 3..index * 3 + 3];
        assert!(parts.iter().all(|part| part.measurement.key == row.key));
        let selected: u64 = parts.iter().map(|p| p.measurement.counts.selected).sum();
        assert_eq!(selected, row.counts.selected, "{}", row.key);
        let counted: u64 = parts.iter().map(|p| p.measurement.counts.counted).sum();
        assert_eq!(counted, row.counts.counted, "{}", row.key);
    }
    // The cost: 80 x 1 + 70 x 1 + 5 x 2 = 160, the sum of the whole.
    let sum_of = |figure: &Figure| match figure {
        Figure::Value(summary) => summary.sum.unwrap(),
        Figure::Rate { .. } => panic!("a value"),
    };
    let cost_rows: Vec<&ByRow> = by
        .rows
        .iter()
        .filter(|row| row.measurement.key.metric.as_str() == "cost")
        .collect();
    let parts: f64 = cost_rows
        .iter()
        .map(|row| sum_of(&row.measurement.figure))
        .sum();
    let cost = whole
        .rows
        .iter()
        .find(|row| row.key.metric.as_str() == "cost")
        .unwrap();
    assert!((parts - 160.0).abs() < 1e-9);
    assert!((sum_of(&cost.figure) - 160.0).abs() < 1e-9);
    // With min_units 75 the treatment group is folded.
    let folded = report_by(&input, &defined, &Slice::whole(), &key, 75).unwrap();
    assert_eq!(folded.groups.len(), 3);
    assert!(matches!(folded.groups[2], Group::Folded(ref values) if values.len() == 1));
    // A slice that fixes the key is refused.
    let fixed = Slice::whole().with_condition(key.clone(), "control");
    assert!(matches!(
        report_by(&input, &defined, &fixed, &key, 1),
        Err(UseCaseError::SplitInSlice(_))
    ));
}

/// 2026-11-30T20:00:00Z.
const NOV_30_20H: i64 = 1_796_068_800_000;
const DAY: i64 = 86_400_000;

#[test]
fn two_months_are_compared_as_two_groups_and_follow_the_offset() {
    let mut facts = Facts::default();
    // Three units on 11-30 (two good), four on 12-02 (all good), UTC.
    for (index, (at, good)) in [
        (NOV_30_20H, true),
        (NOV_30_20H, true),
        (NOV_30_20H, false),
        (NOV_30_20H + 2 * DAY, true),
        (NOV_30_20H + 2 * DAY, true),
        (NOV_30_20H + 2 * DAY, true),
        (NOV_30_20H + 2 * DAY, true),
    ]
    .into_iter()
    .enumerate()
    {
        let unit = format!("u{index}");
        let one = trial(&format!("t{index}"), &unit, "implement", at);
        add_trial(&mut facts, one);
        facts.judgements.push(judgement("review", &unit, good, at));
    }
    let input = load(&Given(facts), None).unwrap();
    let defined = definitions(None, &input.records).unwrap();
    let months = Split {
        condition: ConditionKey::new("@month").unwrap(),
        reference: "2026-11".to_owned(),
        other: "2026-12".to_owned(),
        cost: None,
    };
    let review = MetricId::new("review").unwrap();
    let utc = compare_groups(&input, &defined, &Slice::whole(), &months, &review).unwrap();
    let row = &utc.rows[0];
    assert_eq!(row.kind, CompareKind::AfterTheFact);
    assert_eq!(
        (
            row.comparison.reference().good,
            row.comparison.reference().total
        ),
        (2, 3)
    );
    assert_eq!(row.comparison.other().total, 4);
    // At +09:00 the evening of 11-30 is in December.
    let tokyo = Slice::whole().with_offset(UtcOffset::from_minutes(540).unwrap());
    let shifted = compare_groups(&input, &defined, &tokyo, &months, &review).unwrap();
    assert_eq!(shifted.rows[0].comparison.reference().total, 0);
    assert_eq!(shifted.rows[0].comparison.other().total, 7);
    // A period from a date: since 12-01 keeps the four units of 12-02.
    let since = Slice::whole()
        .within(Some(Timestamp::from_millis(NOV_30_20H + DAY)), None)
        .unwrap();
    assert_eq!(report(&input, &defined, &since).rows[0].counts.selected, 4);
}

#[test]
fn compare_and_utility_read_the_cost_over_the_same_units() {
    let key = ConditionKey::new("group").unwrap();
    let mut facts = Facts::default();
    // Four units judged in each group; the control group has two more
    // units with a cost of 100 and no verdict.
    for (group, costs, judged) in [
        ("control", [1.0, 2.0, 3.0, 4.0, 100.0, 100.0].as_slice(), 4),
        ("treatment", [2.0, 4.0, 6.0, 8.0].as_slice(), 4),
    ] {
        for (index, cost) in costs.iter().enumerate() {
            let unit = format!("{group}-{index}");
            let at = facts.trials.len() as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.conditions.insert(key.clone(), group.to_owned());
            one.cost = Measure::Present(Amount::new(*cost).unwrap());
            add_trial(&mut facts, one);
            if index < judged {
                facts.judgements.push(judgement("review", &unit, true, at));
            }
        }
    }
    let input = load(&Given(facts), None).unwrap();
    let defined = definitions(None, &input.records).unwrap();
    let review = MetricId::new("review").unwrap();
    let compared = compare_groups(
        &input,
        &defined,
        &Slice::whole(),
        &split(Some("cost")),
        &review,
    )
    .unwrap();
    let comparison = &compared.rows[0].comparison;
    // Medians 2.5 and 5 over the units with both; over every unit with
    // a cost the control median would be 3.5.
    assert_eq!(comparison.cost_ratio(), Some(2.0));
    let (reference, other) = comparison.cost_units().unwrap();
    assert_eq!(
        (reference.judged, reference.carrying, reference.with_both),
        (4, 6, 4)
    );
    assert_eq!(other.with_both, 4);
    let given = BTreeMap::from([("value_metric".to_owned(), Param::Text("cost".to_owned()))]);
    let utility = analyse_one(
        &input,
        &defined,
        &Slice::whole(),
        "utility",
        given,
        &review,
        Some(&split(None)),
    )
    .unwrap();
    let figure = |label: &str| {
        utility.rows[0]
            .finding
            .figures()
            .iter()
            .find(|figure| figure.label == label)
            .unwrap()
            .quantity
            .clone()
    };
    assert_eq!(
        figure("ratio of medians"),
        crate::domain::analysis::Quantity::scalar(2.0, crate::domain::analysis::Unit::Ratio)
    );
    let crate::domain::analysis::Quantity::Scalar { value, .. } = figure("change of the mean")
    else {
        panic!("a number");
    };
    assert!((value - comparison.cost_mean_change().unwrap()).abs() < 1e-9);
}

#[test]
fn chart_with_signals_gives_the_episodes_of_each_chart() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
    use crate::domain::definitions::{ChartDefinition, ChartMethod};
    use crate::domain::fact::Rate;
    let mut facts = Facts::default();
    grouped("control", 20, 60, &mut facts);
    let input = load(&Given(facts), None).unwrap();
    let defaults = Definitions::defaults_for(&input.records);
    let spec = CusumSpec::new(
        ReferenceRate::Declared(Rate::new(0.2).unwrap()),
        Rate::new(0.4).unwrap(),
        370.0,
    )
    .unwrap();
    let charted = Definitions::new(
        defaults.metrics().to_vec(),
        vec![ChartDefinition {
            metric: MetricId::new("review").unwrap(),
            reference: ReferencePeriod::First(0),
            method: ChartMethod::BernoulliCusum(spec),
            origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
        }],
        Vec::new(),
        Vec::new(),
    )
    .unwrap();
    assert_eq!(chart(&input, &charted, &Slice::whole()).listing, None);
    let listed = chart_with_signals(&input, &charted, &Slice::whole(), 20);
    let listing = listed.listing.unwrap();
    assert_eq!(listing.gap, 20);
    let Some(Episodes::Rate(found)) = &listing.episodes[0] else {
        panic!("the episodes of a rate chart");
    };
    let Ok(Chart::Rate(drawn)) = &listed.rows[0].chart else {
        panic!("a rate chart");
    };
    let count = drawn.signals().unwrap().count;
    assert!(count >= 2);
    assert_eq!(
        found.iter().map(|episode| episode.count).sum::<usize>(),
        count
    );
}

#[test]
fn a_chart_named_on_the_command_line_is_the_chart_a_definition_gives() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod};
    use crate::domain::definitions::{ChartDefinition, ChartMethod};
    use crate::domain::fact::Rate;
    let mut facts = Facts::default();
    grouped("control", 20, 60, &mut facts);
    let input = load(&Given(facts), None).unwrap();
    let defaults = Definitions::defaults_for(&input.records);
    let review = MetricId::new("review").unwrap();
    let spec =
        CusumSpec::from_definition(Some(Rate::new(0.2).unwrap()), Rate::new(0.4).unwrap(), None)
            .unwrap();
    let defined = Definitions::new(
        defaults.metrics().to_vec(),
        vec![ChartDefinition {
            metric: review.clone(),
            reference: ReferencePeriod::First(0),
            method: ChartMethod::BernoulliCusum(spec),
            origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
        }],
        Vec::new(),
        Vec::new(),
    )
    .unwrap();
    let given = BTreeMap::from([
        ("p0".to_owned(), Param::Number(0.2)),
        ("p1".to_owned(), Param::Number(0.4)),
    ]);
    let mut named = chart_of_metric(
        &input,
        &defaults,
        &Slice::whole(),
        &review,
        Some(ReferencePeriod::First(0)),
        given,
    )
    .unwrap();
    // The same report, but for where the chart came from.
    for row in &mut named.rows {
        assert_eq!(row.origin, crate::domain::chart::ChartOrigin::CommandLine);
        row.origin = crate::domain::chart::ChartOrigin::DefinitionsFile;
    }
    assert_eq!(named, chart(&input, &defined, &Slice::whole()));
    // Without a baseline, the default of a CUSUM, a tenth of these 60
    // held at the least of 100 points, shortened to half of them: 30,
    // above the 20 p0 needs.
    let plain = chart_of_metric(
        &input,
        &defaults,
        &Slice::whole(),
        &review,
        None,
        BTreeMap::new(),
    )
    .unwrap();
    let Ok(Chart::Rate(drawn)) = &plain.rows[0].chart else {
        panic!("a rate chart");
    };
    assert_eq!((drawn.reference_points(), drawn.looked_at()), (30, 30));
    let fitted = drawn.default_baseline().unwrap();
    assert_eq!(
        (fitted.count(), fitted.used(), fitted.series()),
        (100, 30, 60)
    );
    assert!(matches!(
        chart_of_metric(
            &input,
            &defaults,
            &Slice::whole(),
            &MetricId::new("missing").unwrap(),
            None,
            BTreeMap::new()
        ),
        Err(UseCaseError::UnknownMetric(_))
    ));
}

/// Four units of `control` on the first day, then four of `treatment`
/// on the second: the groups do not overlap in time.
fn input_one_group_after_the_other() -> Input {
    let key = ConditionKey::new("group").unwrap();
    let mut facts = Facts::default();
    for (group, day, good) in [
        ("control", 0, [true, true, false, false]),
        ("treatment", 1, [true, true, true, false]),
    ] {
        for (index, good) in good.into_iter().enumerate() {
            let unit = format!("{group}-{index}");
            let at = day * DAY + index as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.conditions.insert(key.clone(), group.to_owned());
            add_trial(&mut facts, one);
            facts.judgements.push(judgement("review", &unit, good, at));
        }
    }
    load(&Given(facts), None).unwrap()
}

#[test]
fn an_experiment_whose_groups_do_not_overlap_in_time_gets_no_verdict() {
    let input = input_one_group_after_the_other();
    let defaults = Definitions::defaults_for(&input.records);
    let experiment = Experiment::new(
        ExperimentName::new("prompt").unwrap(),
        ConditionKey::new("group").unwrap(),
        "control",
        "treatment",
        MetricId::new("review").unwrap(),
        1,
    )
    .unwrap();
    let review = Target::Experiment(ExperimentName::new("prompt").unwrap());
    let defined = Definitions::new(
        defaults.metrics().to_vec(),
        Vec::new(),
        vec![experiment],
        vec![defined(review, "newcombe")],
    )
    .unwrap();
    let compared = compare_experiments(&input, &defined, &Slice::whole(), None).unwrap();
    let CompareKind::ApartInTime {
        reference, other, ..
    } = &compared.rows[0].kind
    else {
        panic!("apart in time, not {:?}", compared.rows[0].kind);
    };
    assert_eq!(reference.last(), Timestamp::from_millis(3));
    assert_eq!(other.first(), Timestamp::from_millis(DAY));
    // An analysis of the experiment reads its groups as not assigned and
    // says why.
    let report = analyse(&input, &defined, &Slice::whole()).unwrap();
    let row = &report.rows[0];
    assert!(!row.groups.as_ref().unwrap().assigned);
    assert!(row.finding.notes().iter().any(|note| note == APART_IN_TIME));
}

#[test]
fn a_split_at_an_event_gives_the_figures_of_the_same_split_by_dates() {
    use crate::domain::event::{EventName, Events};
    let input = input_one_group_after_the_other();
    let defined = definitions(None, &input.records).unwrap();
    let review = MetricId::new("review").unwrap();
    let moment = Timestamp::from_millis(DAY);
    let events = Events::new(vec![Event {
        at: moment,
        name: EventName::new("new-prompt").unwrap(),
        note: None,
        scope: None,
    }])
    .unwrap();
    let points = split_points(&events, &["new-prompt".to_owned()]).unwrap();
    let around =
        compare_before_after(&input, &defined, &Slice::whole(), &points, &review, None).unwrap();
    let row = &around.rows[0];
    // Before: the four of the first day, 2 good; from the event on: the
    // four of the second day, 3 good.
    let before = report(
        &input,
        &defined,
        &Slice::whole().within(None, Some(moment)).unwrap(),
    );
    let after = report(
        &input,
        &defined,
        &Slice::whole().within(Some(moment), None).unwrap(),
    );
    let estimate = |report: &Report| match report.rows[0].figure {
        crate::domain::metric::Figure::Rate { estimate, .. } => estimate,
        crate::domain::metric::Figure::Value(_) => panic!("a rate"),
    };
    assert_eq!(row.comparison.reference(), &estimate(&before));
    assert_eq!(row.comparison.other(), &estimate(&after));
    assert_eq!(
        (row.comparison.reference().good, row.comparison.other().good),
        (2, 3)
    );
    // The same moment given as it is gives the same comparison.
    let dated = compare_before_after(
        &input,
        &defined,
        &Slice::whole(),
        &[SplitPoint::Moment(moment)],
        &review,
        None,
    )
    .unwrap();
    assert_eq!(dated.rows[0].comparison, row.comparison);
    assert_eq!(row.before.unwrap().last(), Timestamp::from_millis(3));
    assert!(matches!(
        split_points(&events, &["none".to_owned()]),
        Err(UseCaseError::UnknownEvent(_))
    ));
}

#[test]
fn the_events_of_a_chart_are_those_in_its_series_and_before_its_signals() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
    use crate::domain::definitions::{ChartDefinition, ChartMethod};
    use crate::domain::event::{EventName, Events};
    use crate::domain::fact::Rate;
    // Twenty good units, then forty bad: the chart signals soon after
    // the event at the twentieth unit.
    let mut facts = Facts::default();
    grouped("control", 20, 60, &mut facts);
    let input = load(&Given(facts), None).unwrap();
    let defaults = Definitions::defaults_for(&input.records);
    let spec = CusumSpec::new(
        ReferenceRate::Declared(Rate::new(0.2).unwrap()),
        Rate::new(0.4).unwrap(),
        370.0,
    )
    .unwrap();
    let charted = Definitions::new(
        defaults.metrics().to_vec(),
        vec![ChartDefinition {
            metric: MetricId::new("review").unwrap(),
            reference: ReferencePeriod::First(0),
            method: ChartMethod::BernoulliCusum(spec),
            origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
        }],
        Vec::new(),
        Vec::new(),
    )
    .unwrap();
    let event = |name: &str, at: i64| Event {
        at: Timestamp::from_millis(at),
        name: EventName::new(name).unwrap(),
        note: None,
        scope: None,
    };
    let events = Events::new(vec![event("change", 20), event("later", 1_000_000)]).unwrap();
    let distance = Distance::from_millis(10).unwrap();
    let report = with_events(
        with_signals(chart(&input, &charted, &Slice::whole()), 20),
        &events,
        distance,
    );
    let found = report.events.unwrap();
    let row = &found.rows[0];
    // The series spans 0 to 59: "later" is outside it.
    let names: Vec<&str> = row.in_series.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["change"]);
    // The first signal comes within 10 points of the change.
    assert_eq!(row.before_first.len(), 1);
    let Ok(Chart::Rate(drawn)) = &report.rows[0].chart else {
        panic!("a rate chart");
    };
    assert_eq!(row.before_signals.len(), drawn.signals().unwrap().count);
    assert!(!row.before_episodes.is_empty());
}

fn at(source: &str, line: usize) -> Origin {
    Origin {
        source: source.to_owned(),
        line,
    }
}

#[test]
fn a_second_trial_of_an_id_is_an_unread_line_and_the_first_stands() {
    let mut conflict = trial("t1", "u2", "c", 2);
    conflict.cost = Measure::Present(Amount::new(9.0).unwrap());
    let facts = Facts {
        trials: vec![
            read_at(trial("t1", "u1", "c", 1), at("a.jsonl", 1)),
            read_at(trial("t2", "u3", "c", 3), at("a.jsonl", 2)),
            read_at(trial("t1", "u1", "c", 1), at("a.jsonl", 5)),
            read_at(conflict, at("b.jsonl", 1)),
        ],
        judgements: vec![judgement("review", "u1", true, 4)],
        lines_read: 5,
        unread: Vec::new(),
    };
    let input = load(&Given(facts), None).unwrap();
    let ids: Vec<&str> = input
        .records
        .trials()
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(ids, ["t1", "t2"]);
    assert_eq!(input.records.trials()[0].unit.as_str(), "u1");
    let summary = &input.summary;
    assert_eq!((summary.lines_read, summary.unread.len()), (3, 2));
    assert_eq!(
        (summary.repeated_trials, summary.conflicting_trials),
        (1, 1)
    );
    assert_eq!(
        (summary.unread[0].source.as_str(), summary.unread[0].line),
        ("a.jsonl", 5)
    );
    assert!(
        summary.unread[0]
            .reason
            .starts_with("the same trial again (the trial t1 of line 1)"),
        "{}",
        summary.unread[0].reason
    );
    assert_eq!(
        (summary.unread[1].source.as_str(), summary.unread[1].line),
        ("b.jsonl", 1)
    );
    assert!(
        summary.unread[1]
            .reason
            .starts_with("another trial with the id of line 1 of a.jsonl (t1)"),
        "{}",
        summary.unread[1].reason
    );
    // A judgement naming t1 counts for the trial that stands.
    assert!(
        summary.unread[1]
            .reason
            .contains("judgements naming t1 count for the trial that stands"),
        "{}",
        summary.unread[1].reason
    );
    // The kind of each holds neither the id nor a line; they are its detail.
    let kinds: Vec<(&str, &str)> = summary
        .unread
        .iter()
        .map(|unread| {
            let kind = unread.kind.as_ref().unwrap();
            (kind.name.as_str(), kind.detail.as_str())
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (SAME_TRIAL_AGAIN, "the trial t1 of line 1"),
            (OTHER_TRIAL_UNDER_THE_ID, "the id t1 of line 1 of a.jsonl"),
        ]
    );
    assert!(
        !OTHER_TRIAL_UNDER_THE_ID.contains("t1") && !SAME_TRIAL_AGAIN.contains("t1"),
        "{}",
        summary.unread[1].reason
    );
}

#[test]
fn a_trial_left_out_for_its_id_takes_no_cost_of_its_run() {
    // A repeat of t1, then another trial under t1 of the same run that is
    // earlier than the first: were it read, it would take the cost of the
    // run and the first would be carried by it.
    let first = of_run("t1", "u1", 5, "r1", absent());
    let again = first.clone();
    let earlier = of_run("t1", "u9", 1, "r1", absent());
    let facts = Facts {
        trials: read_in_order(vec![first, again, earlier]),
        ..Facts::default()
    };
    let costs = Costs {
        by_run: BTreeMap::from([(RunKey::new("r1").unwrap(), Amount::new(4.0).unwrap())]),
        ..Costs::default()
    };
    let input = load(&Given(facts), Some(&GivenCosts(costs))).unwrap();
    let trials = input.records.trials();
    assert_eq!(trials.len(), 1);
    assert_eq!(trials[0].cost, Measure::Present(Amount::new(4.0).unwrap()));
    assert!(input.summary.unattributed.is_empty());
    // The trial left out is reported at its own line.
    assert_eq!(input.summary.unread[1].source, "records.jsonl");
    assert_eq!(input.summary.unread[1].line, 3);
}

#[test]
fn agree_compares_two_lenses_over_the_units_of_the_slice() {
    let mut facts = Facts::default();
    // Four units: review and tests agree on u0 and u1, differ on u2; u3
    // is judged by review only.
    for (index, (review, tests)) in [
        (true, Some(true)),
        (false, Some(false)),
        (true, Some(false)),
        (true, None),
    ]
    .into_iter()
    .enumerate()
    {
        let unit = format!("u{index}");
        let at = index as i64 * 10;
        let one = trial(&format!("t{index}"), &unit, "implement", at);
        add_trial(&mut facts, one);
        facts
            .judgements
            .push(judgement("review", &unit, review, at));
        if let Some(tests) = tests {
            facts.judgements.push(judgement("tests", &unit, tests, at));
        }
    }
    let input = load(&Given(facts), None).unwrap();
    let (review, tests) = (Lens::new("review").unwrap(), Lens::new("tests").unwrap());
    let given = BTreeMap::from([("min_units".to_owned(), Param::Number(1.0))]);
    let report = agree(&input, &Slice::whole(), "agreement", given, &review, &tests).unwrap();
    assert_eq!(report.finding.method(), "agreement");
    assert_eq!(
        (
            report.counts.selected,
            report.counts.counted,
            report.counts.no_judgement
        ),
        (4, 3, 1)
    );
    assert_eq!(report.first, review);
    assert!(matches!(
        agree(
            &input,
            &Slice::whole(),
            "wilson",
            BTreeMap::new(),
            &review,
            &tests
        ),
        Err(UseCaseError::NotLenses(_))
    ));
    let definitions = definitions(None, &input.records).unwrap();
    assert!(matches!(
        analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "agreement",
            BTreeMap::new(),
            &MetricId::new("review").unwrap(),
            None,
        ),
        Err(UseCaseError::NeedsLenses(_))
    ));
}

#[test]
fn a_group_analysis_reads_the_case_of_each_unit_and_a_rate_analysis_its_rounds() {
    let key = ConditionKey::new("group").unwrap();
    let mut facts = Facts::default();
    // Twelve cases in both groups: control bad and treatment good in
    // every one of them.
    for index in 0..12 {
        for (group, good) in [("control", false), ("treatment", true)] {
            let unit = format!("{group}-{index}");
            let at = facts.trials.len() as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.conditions.insert(key.clone(), group.to_owned());
            one.case = Some(crate::domain::fact::CaseId::new(format!("c{index}")).unwrap());
            add_trial(&mut facts, one);
            facts.judgements.push(judgement("review", &unit, good, at));
        }
    }
    let input = load(&Given(facts), None).unwrap();
    let definitions = definitions(None, &input.records).unwrap();
    let review = MetricId::new("review").unwrap();
    let report = analyse_one(
        &input,
        &definitions,
        &Slice::whole(),
        "paired",
        BTreeMap::new(),
        &review,
        Some(&split(None)),
    )
    .unwrap();
    let finding = &report.rows[0].finding;
    let pairs = finding
        .figures()
        .iter()
        .find(|f| f.label == "pairs")
        .unwrap();
    assert_eq!(pairs.quantity, crate::domain::analysis::Quantity::Count(12));
    // Split by hand: no conclusion.
    assert!(finding.conclusion().is_none());
    let rounds = analyse_one(
        &input,
        &definitions,
        &Slice::whole(),
        "rounds",
        BTreeMap::new(),
        &review,
        None,
    )
    .unwrap();
    let round_1 = &rounds.rows[0].finding.parts()[0];
    assert_eq!(round_1.heading, "round 1");
    assert_eq!(
        round_1.figures[0].quantity,
        crate::domain::analysis::Quantity::Count(12)
    );
}
