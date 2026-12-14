//! The use cases of `chart`: the defined charts or the chart of one metric, with the list of signals, the episodes and the events near them.

use super::*;

/// The episodes of the signals of one chart, in the chart's own kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Episodes {
    /// Of a rate chart.
    Rate(Vec<Episode<RateRule>>),
    /// Of a value chart: of points to look at.
    Value(Vec<Episode<ValueRule>>),
}

/// The list of every chart's signals, asked for with `--signals`.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    /// Two signals are in one episode when fewer points than this lie
    /// between them.
    pub gap: usize,
    /// One entry a row of the report, in its order: the episodes of the
    /// chart, `None` for a chart that was not drawn.
    pub episodes: Vec<Option<Episodes>>,
}

/// The events of one chart: those in its series and those before its
/// signals.
#[derive(Debug, Clone, PartialEq)]
pub struct RowEvents {
    /// The events within the span of the chart's series.
    pub in_series: Vec<Event>,
    /// The events within the distance before the chart's first signal;
    /// empty without a signal.
    pub before_first: Vec<Event>,
    /// For each signal of the chart's list, in its order, the events within
    /// the distance before it.
    pub before_signals: Vec<Vec<Event>>,
    /// For each episode of the listing, in its order, the events within the
    /// distance before its first signal; empty without a listing.
    pub before_episodes: Vec<Vec<Event>>,
}

/// The events of every chart of a report, asked for with `--events`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartEvents {
    /// How far before a signal an event is listed beside it.
    pub distance: Distance,
    /// One entry a row of the report, in its order.
    pub rows: Vec<RowEvents>,
}

/// The result of `chart`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartReport {
    /// The slice the charts are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// One row a chart, in the order defined.
    pub rows: Vec<Drawn>,
    /// The list of the signals with their episodes, when asked for.
    pub listing: Option<Listing>,
    /// The events beside the charts, when an events file was given.
    pub events: Option<ChartEvents>,
}

/// Each defined chart over the slice.
#[must_use]
pub fn chart(input: &Input, definitions: &Definitions, slice: &Slice) -> ChartReport {
    ChartReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: definitions
            .charts()
            .map(|(chart, metric)| chart.draw(metric, &input.records, slice))
            .collect(),
        listing: None,
        events: None,
    }
}

/// The chart of one metric named on the command line, without a
/// definitions file: the default chart of its kind, with what the
/// parameters set ([`ChartDefinition::for_metric`]) and the baseline given,
/// or the default baseline ([`ChartDefinition::default_reference`]). It is
/// drawn by the code that draws a defined chart, so the same chart written
/// in a definitions file gives the same report.
///
/// # Errors
///
/// The metric is not defined, or the chart could not be built from the
/// parameters.
pub fn chart_of_metric(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    metric: &MetricId,
    baseline: Option<ReferencePeriod>,
    given: BTreeMap<String, Param>,
) -> Result<ChartReport, UseCaseError> {
    let found = definitions
        .metric(metric)
        .ok_or_else(|| UseCaseError::UnknownMetric(metric.clone()))?;
    let reference = baseline.unwrap_or_else(|| ChartDefinition::default_reference(found, &given));
    let chart = ChartDefinition::for_metric(found, reference, given)?;
    Ok(ChartReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: vec![chart.draw(found, &input.records, slice)],
        listing: None,
        events: None,
    })
}

/// Each defined chart over the slice, with the list of its signals and
/// their episodes: two signals are in one episode when fewer than `gap`
/// points looked at lie between them.
#[must_use]
pub fn chart_with_signals(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    gap: usize,
) -> ChartReport {
    with_signals(chart(input, definitions, slice), gap)
}

/// A chart report with the list of every chart's signals and their
/// episodes, computed by the domain with the gap asked for.
#[must_use]
pub fn with_signals(mut report: ChartReport, gap: usize) -> ChartReport {
    let found = report
        .rows
        .iter()
        .map(|row| match &row.chart {
            Ok(Chart::Rate(chart)) => chart
                .signals()
                .map(|signals| Episodes::Rate(episodes(&signals.list, gap))),
            Ok(Chart::Period(chart)) => chart
                .signals
                .as_ref()
                .map(|signals| Episodes::Rate(episodes(&signals.list, gap))),
            Ok(Chart::Value(chart)) => chart
                .signals
                .as_ref()
                .map(|signals| Episodes::Value(episodes(&signals.list, gap))),
            Err(_) => None,
        })
        .collect();
    report.listing = Some(Listing {
        gap,
        episodes: found,
    });
    report
}

/// The moments of a chart's signals, in the order of its list.
pub(super) fn signal_moments(chart: &Chart) -> Vec<Timestamp> {
    match chart {
        Chart::Rate(chart) => chart
            .signals()
            .into_iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
        Chart::Period(chart) => chart
            .signals
            .iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
        Chart::Value(chart) => chart
            .signals
            .iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
    }
}

/// The moments of the first signal of each episode of a listing.
pub(super) fn episode_moments(episodes: Option<&Episodes>) -> Vec<Timestamp> {
    match episodes {
        Some(Episodes::Rate(found)) => found.iter().map(|e| e.first.point.at).collect(),
        Some(Episodes::Value(found)) => found.iter().map(|e| e.first.point.at).collect(),
        None => Vec::new(),
    }
}

/// A chart report with the events beside each chart: the events in its
/// series, and for its first signal, each signal and each episode of the
/// listing (when there is one), the events within `distance` before it, as
/// [`Events::before`] finds them. Call it after [`with_signals`] for the
/// episodes to have their events.
#[must_use]
pub fn with_events(mut report: ChartReport, events: &Events, distance: Distance) -> ChartReport {
    let owned = |found: Vec<&Event>| found.into_iter().cloned().collect::<Vec<Event>>();
    let rows = report
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let in_series = row
                .range
                .map(|range| owned(events.within(range)))
                .unwrap_or_default();
            let signals = row.chart.as_ref().map(signal_moments).unwrap_or_default();
            let before = |at: &Timestamp| owned(events.before(*at, distance));
            let listed = report
                .listing
                .as_ref()
                .and_then(|listing| listing.episodes.get(index))
                .and_then(Option::as_ref);
            RowEvents {
                in_series,
                before_first: signals.first().map(before).unwrap_or_default(),
                before_signals: signals.iter().map(before).collect(),
                before_episodes: episode_moments(listed).iter().map(before).collect(),
            }
        })
        .collect();
    report.events = Some(ChartEvents { distance, rows });
    report
}
