//! What every use case starts from: the errors of a use case, the input loaded through the ports with its account, the costs joined to the trials, and the definitions.

use super::*;

/// Why a use case could not give a result.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum UseCaseError {
    /// An input could not be used.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// Two trials of the records have one id. [`load`] keeps the first trial
    /// of an id and reports the others as unread lines, so only records put
    /// together another way get here.
    #[error(transparent)]
    Records(#[from] DuplicateTrial),
    /// No experiment of that name is defined.
    #[error("no experiment named {0} is defined")]
    UnknownExperiment(String),
    /// No metric of that id is defined.
    #[error("no metric {0} is defined")]
    UnknownMetric(MetricId),
    /// The metric is a value; two groups are compared on a rate.
    #[error("the metric {0} is a value; two groups are compared on a rate")]
    NotARate(MetricId),
    /// The metric is a rate; the ratio of two groups is of a value.
    #[error("the metric {0} is a rate; the ratio of the costs is of a value")]
    NotAValue(MetricId),
    /// The slice already fixes the condition that splits the groups.
    #[error("the slice already fixes {0}, the condition that splits the groups")]
    SplitInSlice(ConditionKey),
    /// Two series of different definitions were to be compared.
    #[error(transparent)]
    Compare(#[from] DifferentDefinitions),
    /// An experiment was to judge a comparison that is not its own.
    #[error(transparent)]
    Experiment(#[from] ExperimentError),
    /// A method given by name does not exist, or its parameters are not what
    /// it takes.
    #[error(transparent)]
    Params(#[from] ParamError),
    /// The method reads another kind of metric than the one named.
    #[error("the method {method} reads {shape}, and the metric {metric} is not one")]
    WrongShape {
        /// The method.
        method: String,
        /// The metric named.
        metric: MetricId,
        /// What the method reads.
        shape: Shape,
    },
    /// The method compares two groups, and none were given.
    #[error(
        "the method {0} compares two groups: give the condition that splits them and the value of each group"
    )]
    NeedsGroups(String),
    /// The method does not compare two groups, and two were given.
    #[error("the method {0} does not compare two groups: leave out the condition that splits them")]
    NotGroups(String),
    /// The method reads two lenses, and a metric was given.
    #[error(
        "the method {0} reads two lenses over the units both judged: give the two lenses (the command agree) instead of a metric"
    )]
    NeedsLenses(String),
    /// Two lenses were given to a method that does not read them.
    #[error(
        "the method {0} does not read two lenses: name a method of that shape (`runchart methods` lists them)"
    )]
    NotLenses(String),
    /// A chart named on the command line could not be built.
    #[error(transparent)]
    Chart(#[from] ChartParamsError),
    /// No event of that name is in the events given.
    #[error("no event named {0} is in the events file")]
    UnknownEvent(String),
    /// The moment a before/after reading splits at is outside the period of
    /// the slice, so one side would be empty by construction.
    #[error("the moment to split at is outside the period of the slice: {0}")]
    SplitOutside(#[from] PeriodError),
}

/// A cost that reached no trial.
#[derive(Debug, Clone, PartialEq)]
pub struct UnattributedCost {
    /// The run key no trial has.
    pub run: RunKey,
    /// The cost.
    pub amount: Amount,
}

/// What was read and what was not.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputSummary {
    /// Lines read into a trial, a judgement or a cost.
    pub lines_read: usize,
    /// Lines that were not read, a second trial of an id among them.
    pub unread: Vec<Unread>,
    /// Of the lines not read, those that repeat an earlier trial exactly:
    /// harmless, no figure changes.
    pub repeated_trials: usize,
    /// Of the lines not read, those that carry another trial under the id of
    /// an earlier one: what they held is in no figure.
    pub conflicting_trials: usize,
    /// Costs that reached no trial.
    pub unattributed: Vec<UnattributedCost>,
    /// Runs the source of costs could give no cost for, each with why.
    pub unpriced: Vec<Unpriced>,
    /// The units the slice of a result left out for want of a value: for
    /// each comparison of a value of the slice, how many units have no such
    /// value ([`Slice::without_value`]). Empty as the input is loaded; the
    /// account of a result ([`Input::account`]) fills it for its slice.
    pub without_value: Vec<(ValueBound, u64)>,
}

/// The records, with the account of how they were read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Input {
    /// The records.
    pub records: Records,
    /// What was read and what was not.
    pub summary: InputSummary,
}

impl Input {
    /// The account a result over `slice` carries: what was read and what
    /// was not, and the units the slice left out for want of a value it
    /// compares. Every use case takes its account here, so every command
    /// states those units.
    #[must_use]
    pub fn account(&self, slice: &Slice) -> InputSummary {
        InputSummary {
            without_value: slice.without_value(&self.records),
            ..self.summary.clone()
        }
    }
}

/// Reads the facts and, when a source of costs is given, joins each cost to
/// the trials with its run key.
///
/// The first trial of an id stands. A later trial of the same id is left out
/// by [`Records::keeping_first`] before any cost is joined, so it takes no
/// cost and moves none, and it becomes an unread line at its file and line:
/// `the same trial again` when it repeats the first exactly, `another trial
/// with the id of line N` otherwise (with the file of the first when it is
/// another). The summary counts the two apart
/// ([`InputSummary::repeated_trials`], [`InputSummary::conflicting_trials`]);
/// the rules of an id are stated in the doc of the records file adapter.
///
/// The cost of a run is counted once: the earliest trial of the run takes it,
/// and the run's other trials are marked as carried by that trial. When a
/// trial of the run already has a cost of its own in the records, the records
/// stand and the run's cost from the source is not used. A trial no cost
/// reaches stays absent with its reason, and a cost no trial takes is listed
/// as unattributed. A run the source could give no cost for is listed with
/// why, and a trial of it whose cost is absent takes that why as the reason.
///
/// # Errors
///
/// A source could not be used.
pub fn load(facts: &dyn FactSource, costs: Option<&dyn CostSource>) -> Result<Input, UseCaseError> {
    let facts = facts.facts()?;
    // Each trial goes in with where it was read, and a trial left out comes
    // back with its own origin and that of the first trial of its id.
    let trials = facts
        .trials
        .into_iter()
        .map(|read| (read.trial, read.origin))
        .collect();
    let (kept, rejected) = Records::keeping_first(trials, facts.judgements);
    let mut summary = InputSummary {
        lines_read: facts.lines_read.saturating_sub(rejected.len()),
        unread: facts.unread,
        ..InputSummary::default()
    };
    for one in &rejected {
        match one.seen {
            SeenAgain::SameTrial => summary.repeated_trials += 1,
            SeenAgain::OtherTrial => summary.conflicting_trials += 1,
        }
        summary.unread.push(rejected_line(one));
    }
    let (mut trials, judgements) = kept.into_parts();
    if let Some(costs) = costs {
        let costs = costs.costs()?;
        summary.lines_read += costs.lines_read;
        summary.unread.extend(costs.unread);
        summary.unattributed = join_costs(&mut trials, costs.by_run);
        mark_unpriced(&mut trials, &costs.unpriced);
        summary.unpriced = costs.unpriced;
    }
    Ok(Input {
        records: Records::new(trials, judgements)?,
        summary,
    })
}

/// The kind of the unread line of a trial that repeats an earlier one: the
/// same for every such line, whatever its id.
pub const SAME_TRIAL_AGAIN: &str = "the same trial again; it is ignored";

/// The kind of the unread line of another trial under a used id: the same
/// for every such line, whatever its id.
pub const OTHER_TRIAL_UNDER_THE_ID: &str = "another trial with the id of an earlier one; the earlier trial stands and this one is not read, and judgements naming the id count for the trial that stands: give each trial its own id";

/// The unread line of a trial left out for its id: where it was read, and
/// why, naming where the first trial of the id was read. Its kind holds
/// neither the id nor a line, so the lines of one fault are counted
/// together; the id and the line of the first trial are its detail.
pub(super) fn rejected_line(rejected: &RejectedTrial<Origin>) -> Unread {
    let (at, first) = (&rejected.at, &rejected.first);
    let of_first = if first.source == at.source {
        format!("line {}", first.line)
    } else {
        format!("line {} of {}", first.line, first.source)
    };
    let (reason, name, detail) = match rejected.seen {
        SeenAgain::SameTrial => (
            format!(
                "the same trial again (the trial {} of {of_first}); it is ignored",
                rejected.id
            ),
            SAME_TRIAL_AGAIN,
            format!("the trial {} of {of_first}", rejected.id),
        ),
        SeenAgain::OtherTrial => (
            format!(
                "another trial with the id of {of_first} ({id}); the trial of {of_first} stands and this one is not read, and judgements naming {id} count for the trial that stands: give each trial its own id",
                id = rejected.id
            ),
            OTHER_TRIAL_UNDER_THE_ID,
            format!("the id {} of {of_first}", rejected.id),
        ),
    };
    Unread {
        source: at.source.clone(),
        line: at.line,
        reason,
        kind: Some(UnreadKind {
            name: name.to_owned(),
            detail,
        }),
    }
}

/// A trial of a run without a cost, whose own cost is absent, is absent for
/// the reason the source gave.
pub(super) fn mark_unpriced(trials: &mut [Trial], unpriced: &[Unpriced]) {
    let why: BTreeMap<&RunKey, &str> = unpriced
        .iter()
        .map(|run| (&run.run, run.reason.as_str()))
        .collect();
    for trial in trials {
        let Some(reason) = trial.run.as_ref().and_then(|run| why.get(run)).copied() else {
            continue;
        };
        if matches!(trial.cost, Measure::Absent(_))
            && let Ok(reason) = AbsentReason::new(reason)
        {
            trial.cost = Measure::Absent(reason);
        }
    }
}

pub(super) fn join_costs(
    trials: &mut [Trial],
    mut by_run: BTreeMap<RunKey, Amount>,
) -> Vec<UnattributedCost> {
    let mut order: Vec<usize> = (0..trials.len()).collect();
    order.sort_by_key(|index| trials.get(*index).map(|trial| trial.at));
    let mut of_run: BTreeMap<RunKey, Vec<usize>> = BTreeMap::new();
    for index in order {
        if let Some(run) = trials.get(index).and_then(|trial| trial.run.clone()) {
            of_run.entry(run).or_default().push(index);
        }
    }
    for (run, indexes) in of_run {
        let Some(amount) = by_run.remove(&run) else {
            continue;
        };
        let has_its_own = indexes.iter().any(|index| {
            trials
                .get(*index)
                .is_some_and(|trial| matches!(trial.cost, Measure::Present(_)))
        });
        if has_its_own {
            continue;
        }
        let mut carrier: Option<TrialId> = None;
        for index in indexes {
            let Some(trial) = trials.get_mut(index) else {
                continue;
            };
            trial.cost = match &carrier {
                None => {
                    carrier = Some(trial.id.clone());
                    Measure::Present(amount)
                }
                Some(carrier) => Measure::Carried(carrier.clone()),
            };
        }
    }
    by_run
        .into_iter()
        .map(|(run, amount)| UnattributedCost { run, amount })
        .collect()
}

/// The definitions of a source, or the defaults for these records when no
/// source is given ([`Definitions::defaults_for`]).
///
/// # Errors
///
/// The source could not be used.
pub fn definitions(
    source: Option<&dyn DefinitionSource>,
    records: &Records,
) -> Result<Definitions, UseCaseError> {
    match source {
        Some(source) => Ok(source.definitions()?),
        None => Ok(Definitions::defaults_for(records)),
    }
}
