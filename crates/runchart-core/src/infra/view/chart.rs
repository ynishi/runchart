//! The views of `chart`: a rate chart, a chart of a rate over periods and a value chart, with their baseline, signals, episodes and events, as text and as JSON.
//!
//! Every moment is written at the offset of the report's slice
//! ([`time::format`]); a p chart reads its periods at that same offset.

use super::*;

pub(super) fn point_text(point: &SignalPoint, offset: UtcOffset) -> String {
    format!(
        "point {} looked at (unit {}, {})",
        point.number,
        point.unit,
        time::format(point.at, offset)
    )
}

pub(super) fn too_short_text(have: usize, need: usize) -> String {
    format!("too short to chart: it has {have} points and needs {need}")
}

/// The state of a chart whose reference holds too few points, with how to
/// change it where the chart came from.
pub(super) fn reference_too_short_text(have: usize, need: usize, origin: ChartOrigin) -> String {
    format!(
        "the reference period holds {have} points and needs {need}; {}",
        origin.change(REFERENCE_SETTINGS)
    )
}

pub(super) fn design_text(design: &CusumDesign) -> String {
    format!(
        "p0 {:.3}, p1 {:.3}, k {:.4} (used {:.4}), h {:.3}, average run to a false signal {:.1} (target {:.1})",
        design.p0,
        design.p1,
        design.k,
        design.k_used,
        design.h,
        design.arl0_reached,
        design.arl0_target
    )
}

/// The limits of an XmR chart. On the log scale the limit of the range is a
/// factor between two values that follow each other, and is printed as one
/// (`×3.000`); on the linear scale it is an amount of the value.
pub(super) fn limits_text(limits: &XmrLimits, scale: Scale) -> String {
    let held = if limits.lower_held_at_zero {
        " (held at 0: a value cannot be negative)"
    } else {
        ""
    };
    let factor = match scale {
        Scale::Linear => "",
        Scale::Log => "×",
    };
    format!(
        "centre {}, limits {}{held} to {}, limit of the range {factor}{}",
        amount_text(limits.centre),
        amount_text(limits.lower),
        amount_text(limits.upper),
        amount_text(limits.range_upper)
    )
}

/// The scale of an XmR chart in words, with what was left out.
pub(super) fn scale_text(chart: &ValueChart) -> String {
    match chart.scale {
        Scale::Linear => String::new(),
        Scale::Log => format!(
            " on the log scale (limits given back on the values' own scale; {} values of 0 left out)",
            chart.left_out_at_zero
        ),
    }
}

/// The note of a chart on the linear scale whose series reads within chance
/// on the log scale ([`LogScaleReading`]): the reading in the domain's
/// words, and how to ask for the log scale where the chart came from.
/// Nothing for a chart without the reading.
pub(super) fn log_scale_text(reading: Option<&LogScaleReading>, origin: ChartOrigin) -> String {
    reading.map_or_else(String::new, |reading| {
        format!(
            "\n    note: {}; to chart it on the log scale, give {}",
            reading.words(),
            origin.name(Setting::LogScale)
        )
    })
}

/// How a rate chart names its end state in a signal.
pub(super) const RATE_AT_END: &str = "in a signal";

/// How a value chart names its end state in a signal, in its own words: a
/// point to look at, never a signal.
pub(super) const VALUE_AT_END: &str = "a point to look at";

/// The line of the signals of a chart that goes on after each: how many,
/// the latest, and the state at the end in the chart's own words
/// (`in_signal`, with `rule_text` for the rule); a rate chart in control at
/// the end adds its statistic there (`end_statistic`).
pub(super) fn signals_text<R: Copy>(
    signals: &Signals<R>,
    rule_text: fn(R) -> &'static str,
    in_signal: &str,
    end_statistic: Option<f64>,
    point: fn(&SignalPoint, UtcOffset) -> String,
    offset: UtcOffset,
) -> String {
    let latest = signals.latest.as_ref().map_or_else(String::new, |raised| {
        format!(", latest at {}", point(&raised.point, offset))
    });
    let at_end = match (&signals.at_end, end_statistic) {
        (AtEnd::InControl, None) => "in control".to_owned(),
        (AtEnd::InControl, Some(statistic)) => format!("in control, statistic {statistic:.3}"),
        (AtEnd::InSignal(raised), _) => format!(
            "{in_signal} at {}: {}",
            point(&raised.point, offset),
            rule_text(raised.rule)
        ),
    };
    format!(
        "\n    signals: {}{latest}; at the end: {at_end}",
        signals.count
    )
}

/// A span of time: `from <first> to <last>`, each moment at `offset`.
pub(super) fn range_text(range: TimeRange, offset: UtcOffset) -> String {
    format!(
        "from {} to {}",
        time::format(range.first(), offset),
        time::format(range.last(), offset)
    )
}

/// The default baseline as it was fitted, when it was shortened to half the
/// series (and not refused); `None` otherwise.
pub(super) fn shortened(fitted: Option<DefaultBaseline>) -> Option<DefaultBaseline> {
    fitted.filter(|fitted| fitted.shortened() && !fitted.refused())
}

/// How the count of a default baseline was chosen, in words after its
/// count: ` (a tenth of the series)`; nothing for a baseline the user gave.
pub(super) fn chosen_text(fitted: Option<DefaultBaseline>) -> String {
    fitted.map_or_else(String::new, |fitted| {
        let how = match fitted.chosen() {
            Chosen::Tenth => "a tenth of the series".to_owned(),
            Chosen::Least => format!("a tenth of the series, at least {}", fitted.count()),
            Chosen::Most => format!("a tenth of the series, at most {}", fitted.count()),
            Chosen::Fixed => "the default".to_owned(),
        };
        format!(" ({how})")
    })
}

/// The line of the baseline of a chart: the window it covers (with how a
/// default count was chosen) and the centre it gave, and, for a default
/// baseline shortened to half the series, by how much, why, and how to fix
/// it; then, for a default baseline of a CUSUM far from the rest of the
/// series, a line that says so (`rate_of` names the rate) and how to give a
/// baseline. How to fix it is named where the chart came from.
pub(super) fn baseline_text(
    (points, noun): (usize, &str),
    range: Option<TimeRange>,
    centre: &str,
    fitted: Option<DefaultBaseline>,
    origin: ChartOrigin,
    rate_of: &str,
    offset: UtcOffset,
) -> String {
    let chosen = chosen_text(fitted);
    let window = match range {
        Some(range) => format!("{points} {noun}{chosen}, {}", range_text(range, offset)),
        None => format!("no {noun}{chosen}"),
    };
    let give = origin.name(Setting::Baseline);
    let note = shortened(fitted).map_or_else(String::new, |fitted| {
        format!(
            "; shortened from {} to {}: the series has {} {noun}; fix it with {give}",
            fitted.count(),
            fitted.used(),
            fitted.series()
        )
    });
    let far = fitted
        .and_then(|fitted| fitted.far())
        .map_or_else(String::new, |far| {
            format!(
                "\n    the default baseline is far from the rest of the series: the {rate_of} after it, {:.3}, lies outside the 99% interval of the baseline's, [{:.3}, {:.3}]; give a baseline with {give}",
                far.rest(),
                far.interval().lower,
                far.interval().upper
            )
        });
    format!("\n    baseline: {window}; centre {centre}{note}{far}")
}

/// What a default baseline adds to the state of a chart too short for it:
/// the floor half the series did not reach, and how to give a baseline
/// where the chart came from.
pub(super) fn refused_text(
    fitted: Option<DefaultBaseline>,
    noun: &str,
    origin: ChartOrigin,
) -> String {
    match fitted {
        Some(fitted) if fitted.refused() => format!(
            "; the default baseline is half the series and needs at least {} {noun}: give one with {}",
            fitted.floor(),
            origin.name(Setting::Baseline)
        ),
        _ => String::new(),
    }
}

/// The line of the count of signals read against chance.
pub(super) fn chance_text(false_signals: &FalseSignals) -> String {
    format!(
        "\n    false signals expected by chance at the average run length reached: {:.3} in {} points looked at, at most {} at 99%; {} counted: {}",
        false_signals.expected(),
        false_signals.points(),
        false_signals.at_most(),
        false_signals.count(),
        chance_words(false_signals.reading())
    )
}

/// The line of one side's design and statistic. The upper side keeps the
/// wording of a chart that watched one side only.
pub(super) fn side_text(side: &SideChart) -> String {
    let name = match side.design.side {
        Side::Upper => "Bernoulli CUSUM of the rate of failure",
        Side::Lower => "lower Bernoulli CUSUM (a fall of the rate of failure, p1 below p0)",
    };
    format!(
        "\n    {name}: {}; statistic {:.3}",
        design_text(&side.design),
        side.statistic
    )
}

/// The line of a side's own signals, for a chart that watches both.
pub(super) fn side_signals_text(side: &SideChart) -> String {
    let signals = side.signals.as_ref().map_or(0, |signals| signals.count);
    let end = side.end_statistic.map_or_else(String::new, |statistic| {
        format!(", statistic at the end {statistic:.3}")
    });
    let chance = side
        .false_signals
        .as_ref()
        .map_or_else(String::new, |found| {
            format!(
                ", {:.3} expected by chance (at most {}): {}",
                found.expected(),
                found.at_most(),
                chance_words(found.reading())
            )
        });
    format!(
        "\n    {} side: signals {signals}{end}{chance}",
        side.design.side.name()
    )
}

pub(super) fn rate_chart_text(chart: &RateChart, origin: ChartOrigin, offset: UtcOffset) -> String {
    let state = match chart.state() {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at(),
            chart.reference_points()
        ),
        RateState::Signal { point, rule } => {
            format!("SIGNAL at {}: {}", point_text(point, offset), rule.words())
        }
        RateState::TooShort { have, need } => format!(
            "{}{}",
            too_short_text(*have, *need),
            refused_text(chart.default_baseline(), "points", origin)
        ),
        RateState::ReferenceTooShort { have, need } => {
            reference_too_short_text(*have, *need, origin)
        }
    };
    let mut text = state;
    let mut end_statistic = None;
    if let Some(sides) = chart.sides() {
        for (_, side) in sides.sides() {
            text.push_str(&side_text(side));
        }
        match sides {
            Watch::Both { upper, lower } => {
                if upper.signals.is_some() {
                    text.push_str(&side_signals_text(upper));
                    text.push_str(&side_signals_text(lower));
                }
            }
            Watch::Upper(side) | Watch::Lower(side) => end_statistic = side.end_statistic,
        }
        let p0 = sides.first().design.p0;
        text.push_str(&baseline_text(
            (chart.reference_points(), "points"),
            chart.reference_range(),
            &format!("p0 {p0:.3} (the rate of failure)"),
            chart.default_baseline(),
            origin,
            "rate of failure",
            offset,
        ));
    }
    if let Some(false_signals) = chart.false_signals() {
        text.push_str(&chance_text(false_signals));
    }
    match chart.signals() {
        Some(signals) => format!(
            "{text}{}",
            signals_text(
                signals,
                RateRule::words,
                RATE_AT_END,
                end_statistic,
                point_text,
                offset
            )
        ),
        None => text,
    }
}

/// A point of a p chart: a period.
pub(super) fn period_point_text(point: &SignalPoint, offset: UtcOffset) -> String {
    format!(
        "period {} looked at (its last unit {}, {})",
        point.number,
        point.unit,
        time::format(point.at, offset)
    )
}

pub(super) fn standing_words(standing: PeriodStanding) -> &'static str {
    match standing {
        PeriodStanding::Reference => "reference",
        PeriodStanding::NotJudged => "not judged (too few units)",
        PeriodStanding::Within => "within",
        PeriodStanding::Above => "SIGNAL above its upper limit",
        PeriodStanding::Below => "SIGNAL below its lower limit",
    }
}

pub(super) fn period_row_text(row: &PeriodRow) -> String {
    let limits = row.limits.map_or_else(
        || "limits -".to_owned(),
        |limits| format!("limits [{:.3}, {:.3}]", limits.lower(), limits.upper()),
    );
    format!(
        "\n    {}: {}/{}  rate {:.3}  {limits}: {}",
        row.key,
        row.good,
        row.units,
        row.rate(),
        standing_words(row.standing)
    )
}

/// The rule of the limits of a p chart, as the line of its period says it:
/// that of the limits used, or, while none were used (the chart has no
/// centre), that of the limits asked for; `auto` then says that the limits
/// are chosen once the reference is drawn.
pub(super) fn period_limits_rule(used: Option<&LimitsUsed>, asked: LimitsChoice) -> String {
    const LANEY: &str =
        "Laney's p′ limits of a period of n units p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]";
    const BINOMIAL: &str =
        "limits of a period of n units p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1]";
    match used.map(LimitsUsed::spread) {
        Some(Spread::Laney { .. }) => LANEY.to_owned(),
        Some(Spread::Binomial) => BINOMIAL.to_owned(),
        None => match asked {
            LimitsChoice::Laney => LANEY.to_owned(),
            LimitsChoice::Binomial => BINOMIAL.to_owned(),
            LimitsChoice::Auto => format!(
                "limits chosen by auto once the reference is drawn (laney from {LANEY_AUTO_PERIODS} judged reference periods, binomial below)"
            ),
        },
    }
}

/// The line of the limits a p chart took: the scale of Laney's limits, why
/// auto chose, or that binomial limits were asked for; each with the count
/// of judged reference periods the JSON gives.
pub(super) fn limits_used_text(used: Option<&LimitsUsed>) -> String {
    let Some(used) = used else {
        return String::new();
    };
    let auto = used.asked() == LimitsChoice::Auto;
    match used.spread() {
        Spread::Laney { scale } => {
            let why = if auto {
                format!(
                    "; chosen by auto: the reference holds {} judged periods, {LANEY_AUTO_PERIODS} or more",
                    used.judged()
                )
            } else {
                String::new()
            };
            format!(
                "\n    limits: laney, scale s {scale:.3} from {} judged reference periods{why}",
                used.judged()
            )
        }
        Spread::Binomial if auto => format!(
            "\n    limits: binomial, chosen by auto: the reference holds {} judged periods, and laney takes {LANEY_AUTO_PERIODS} or more",
            used.judged()
        ),
        Spread::Binomial => format!(
            "\n    limits: binomial, asked; {} judged reference periods",
            used.judged()
        ),
    }
}

/// A p chart as text. Its moments are written at `offset`, the slice's,
/// which is the offset the chart read its periods at (`chart.offset`).
pub(super) fn period_chart_text(chart: &PChart, origin: ChartOrigin, offset: UtcOffset) -> String {
    let period = chart.spec.period().name();
    let state = match &chart.state {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} periods looked at after a reference of {})",
            chart.looked_at, chart.reference_periods
        ),
        RateState::Signal { point, rule } => {
            format!(
                "SIGNAL at {}: {}",
                period_point_text(point, offset),
                rule.words()
            )
        }
        RateState::TooShort { have, need } => format!(
            "too short to chart: it has {have} periods and needs {need}{}",
            refused_text(chart.default_baseline, "periods", origin)
        ),
        RateState::ReferenceTooShort { have, need } => format!(
            "the reference periods hold {have} units and need {need}; {}",
            origin.change(PERIOD_REFERENCE_SETTINGS)
        ),
    };
    let used = chart.limits_used.as_ref();
    let mut text = format!(
        "{state}\n    p chart of the share judged good by {period} (read at {}): {}; a period of fewer than {} units is not judged{}",
        chart.offset,
        period_limits_rule(used, chart.spec.limits()),
        chart.spec.min_units(),
        limits_used_text(used)
    );
    let centre = chart.centre.map_or_else(
        || "-".to_owned(),
        |centre| format!("{centre:.3} (the share judged good)"),
    );
    text.push_str(&baseline_text(
        (chart.reference_periods, "periods"),
        chart.reference_range,
        &format!("{centre}, over {} units", chart.reference_units),
        chart.default_baseline,
        origin,
        "share judged good",
        offset,
    ));
    for row in &chart.rows {
        text.push_str(&period_row_text(row));
    }
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}",
            signals_text(
                signals,
                RateRule::words,
                RATE_AT_END,
                None,
                period_point_text,
                offset
            )
        ),
        None => text,
    }
}

pub(super) fn value_chart_text(
    chart: &ValueChart,
    origin: ChartOrigin,
    offset: UtcOffset,
) -> String {
    let state = match &chart.state {
        ValueState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at, chart.reference_points
        ),
        ValueState::LookAt { point, rule } => format!(
            "a point to look at, not a call to act: {}: {}",
            point_text(point, offset),
            rule.words()
        ),
        ValueState::TooShort { have, need } => format!(
            "{}{}",
            too_short_text(*have, *need),
            refused_text(chart.default_baseline, "points", origin)
        ),
        ValueState::ReferenceTooShort { have, need } => {
            reference_too_short_text(*have, *need, origin)
        }
    };
    let text = match &chart.limits {
        Some(limits) => format!(
            "{state}\n    XmR{}: {}{}",
            scale_text(chart),
            limits_text(limits, chart.scale),
            baseline_text(
                (chart.reference_points, "points"),
                chart.reference_range,
                &amount_text(limits.centre),
                chart.default_baseline,
                origin,
                "mean",
                offset,
            )
        ),
        None => state,
    };
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}{}",
            signals_text(
                signals,
                ValueRule::words,
                VALUE_AT_END,
                None,
                point_text,
                offset
            ),
            log_scale_text(chart.log_scale.as_ref(), origin)
        ),
        None => text,
    }
}

/// An event in words: its name, its moment (at `offset`), and its scope and
/// note when it has them.
pub(super) fn event_text(event: &Event, offset: UtcOffset) -> String {
    let mut text = format!("{} ({}", event.name, time::format(event.at, offset));
    if let Some(scope) = &event.scope {
        text.push_str(&format!(", only {scope}"));
    }
    if let Some(note) = &event.note {
        text.push_str(&format!(": {note}"));
    }
    text.push(')');
    text
}

/// A list of events on one line, or `none`.
pub(super) fn events_text(events: &[Event], offset: UtcOffset) -> String {
    if events.is_empty() {
        return "none".to_owned();
    }
    events
        .iter()
        .map(|event| event_text(event, offset))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The lines of the events of a chart: those in its series and, when it
/// signalled, those before its first signal.
pub(super) fn row_events_text(
    row: &Drawn,
    events: &RowEvents,
    distance: Distance,
    offset: UtcOffset,
) -> String {
    let mut text = format!(
        "    events in the series: {}\n",
        events_text(&events.in_series, offset)
    );
    // A value chart names its signals points to look at, here too.
    let first = match &row.chart {
        Ok(Chart::Rate(chart)) if matches!(chart.state(), RateState::Signal { .. }) => {
            Some("signal")
        }
        Ok(Chart::Period(PChart {
            state: RateState::Signal { .. },
            ..
        })) => Some("signal"),
        Ok(Chart::Value(ValueChart {
            state: ValueState::LookAt { .. },
            ..
        })) => Some("point to look at"),
        _ => None,
    };
    if let Some(first) = first {
        text.push_str(&format!(
            "    events within {distance} before the first {first}: {}\n",
            events_text(&events.before_first, offset)
        ));
    }
    text
}

pub(super) fn chart_row_text(row: &Drawn, offset: UtcOffset) -> String {
    let body = match &row.chart {
        Ok(Chart::Rate(chart)) => rate_chart_text(chart, row.origin, offset),
        Ok(Chart::Period(chart)) => period_chart_text(chart, row.origin, offset),
        Ok(Chart::Value(chart)) => value_chart_text(chart, row.origin, offset),
        Err(error) => format!("cannot be charted: {}", error.words(row.origin)),
    };
    format!("{}: {body}\n    ({})\n", row.key, counts_text(row.counts))
}

/// The words a chart names its signals with: a rate's `signal`, a value's
/// `point to look at` (never a signal), one and many.
pub(super) const RATE_WORDS: (&str, &str) = ("signal", "signals");

pub(super) const VALUE_WORDS: (&str, &str) = ("point to look at", "points to look at");

/// The events listed under one signal or episode of a listing: within the
/// distance before it.
pub(super) type Beside<'a> = Option<(&'a [Vec<Event>], Distance)>;

/// The line of the events before one signal or episode of a listing, or
/// nothing when no events were given.
pub(super) fn beside_text(beside: Beside<'_>, index: usize, offset: UtcOffset) -> String {
    match beside {
        Some((lists, distance)) => {
            let found = lists.get(index).map_or(&[][..], Vec::as_slice);
            format!(
                "      events within {distance} before it: {}\n",
                events_text(found, offset)
            )
        }
        None => String::new(),
    }
}

/// How a listing names its points and its signals.
pub(super) struct ListingWords {
    /// One signal and many: `signal`/`signals`, or `point to look at`.
    pub(super) names: (&'static str, &'static str),
    /// A point of the chart: a point looked at, or a period; its moment
    /// written at the offset given.
    pub(super) point: fn(&SignalPoint, UtcOffset) -> String,
    /// What lies between two signals: `points` or `periods`.
    pub(super) between: &'static str,
}

/// The list of a chart's signals, one a line, then its episodes, one a
/// line, in the chart's own words, each with the events before it when
/// events were given.
pub(super) fn listing_text<R: Copy>(
    signals: &Signals<R>,
    episodes: &[Episode<R>],
    gap: usize,
    rule_text: fn(R) -> &'static str,
    words: &ListingWords,
    (before_signals, before_episodes): (Beside<'_>, Beside<'_>),
    offset: UtcOffset,
) -> String {
    let (one, many) = words.names;
    let mut text = String::new();
    for (index, raised) in signals.list.iter().enumerate() {
        text.push_str(&format!(
            "    {one} {}: {}: {}\n",
            index + 1,
            (words.point)(&raised.point, offset),
            rule_text(raised.rule)
        ));
        text.push_str(&beside_text(before_signals, index, offset));
    }
    text.push_str(&format!(
        "    episodes of {many} fewer than {gap} {} apart: {}\n",
        words.between,
        episodes.len()
    ));
    for (index, episode) in episodes.iter().enumerate() {
        text.push_str(&format!(
            "    episode {}: from {} to {}, {} {many}\n",
            index + 1,
            (words.point)(&episode.first.point, offset),
            (words.point)(&episode.last.point, offset),
            episode.count
        ));
        text.push_str(&beside_text(before_episodes, index, offset));
    }
    text
}

pub(super) const RATE_LISTING: ListingWords = ListingWords {
    names: RATE_WORDS,
    point: point_text,
    between: "points",
};

pub(super) const PERIOD_LISTING: ListingWords = ListingWords {
    names: RATE_WORDS,
    point: period_point_text,
    between: "periods",
};

pub(super) const VALUE_LISTING: ListingWords = ListingWords {
    names: VALUE_WORDS,
    point: point_text,
    between: "points",
};

/// The listing of one row, when its chart was drawn.
pub(super) fn row_listing_text(
    row: &Drawn,
    episodes: Option<&Episodes>,
    gap: usize,
    events: Option<(&RowEvents, Distance)>,
    offset: UtcOffset,
) -> String {
    let beside = (
        events.map(|(found, distance)| (found.before_signals.as_slice(), distance)),
        events.map(|(found, distance)| (found.before_episodes.as_slice(), distance)),
    );
    match (&row.chart, episodes) {
        (Ok(Chart::Rate(chart)), Some(Episodes::Rate(found))) => {
            chart.signals().map_or_else(String::new, |signals| {
                listing_text(
                    signals,
                    found,
                    gap,
                    RateRule::words,
                    &RATE_LISTING,
                    beside,
                    offset,
                )
            })
        }
        (Ok(Chart::Period(chart)), Some(Episodes::Rate(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(
                    signals,
                    found,
                    gap,
                    RateRule::words,
                    &PERIOD_LISTING,
                    beside,
                    offset,
                )
            })
        }
        (Ok(Chart::Value(chart)), Some(Episodes::Value(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(
                    signals,
                    found,
                    gap,
                    ValueRule::words,
                    &VALUE_LISTING,
                    beside,
                    offset,
                )
            })
        }
        _ => String::new(),
    }
}

/// A chart report as text. Every chart has a line of its own with its state.
/// With the listing (`--signals`), each drawn chart is followed by every
/// signal and its episodes. With events (`--events`), each chart is
/// followed by the events in its series and those before its first signal,
/// and each signal and episode of the listing by the events before it.
/// Every moment is written at the offset of the slice.
#[must_use]
pub fn chart_text(report: &ChartReport) -> String {
    let offset = report.slice.offset();
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no chart is defined\n");
    }
    for (index, row) in report.rows.iter().enumerate() {
        text.push_str(&chart_row_text(row, offset));
        let events = report
            .events
            .as_ref()
            .and_then(|events| events.rows.get(index).map(|found| (found, events.distance)));
        if let Some((found, distance)) = events {
            text.push_str(&row_events_text(row, found, distance, offset));
        }
        if let Some(listing) = &report.listing {
            let episodes = listing.episodes.get(index).and_then(Option::as_ref);
            text.push_str(&row_listing_text(
                row,
                episodes,
                listing.gap,
                events,
                offset,
            ));
        }
    }
    text
}

#[derive(Serialize)]
pub(super) struct ChartRowDto<'a> {
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) counts: CountsDto,
    #[serde(flatten)]
    pub(super) chart: DrawnDto,
    /// The events beside the chart, with `--events` only; added to version
    /// 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) events: Option<RowEventsDto<'a>>,
}

/// The events of one chart.
#[derive(Serialize)]
pub(super) struct RowEventsDto<'a> {
    /// How far before a signal an event is listed, as `7d`, `12h`, `30m`.
    pub(super) distance: String,
    pub(super) in_series: Vec<EventDto<'a>>,
    pub(super) before_first: Vec<EventDto<'a>>,
    /// One list a signal of the chart, in its order.
    pub(super) before_signals: Vec<Vec<EventDto<'a>>>,
    /// One list an episode of the listing, in its order; empty without
    /// `--signals`.
    pub(super) before_episodes: Vec<Vec<EventDto<'a>>>,
}

#[derive(Serialize)]
pub(super) struct EventDto<'a> {
    pub(super) name: &'a str,
    pub(super) at: String,
    pub(super) note: Option<&'a str>,
    pub(super) scope: Option<ScopeDto<'a>>,
}

#[derive(Serialize)]
pub(super) struct ScopeDto<'a> {
    pub(super) key: &'a str,
    pub(super) value: &'a str,
}

/// The window of a chart's baseline and the centre it gave; added to
/// version 1.
#[derive(Serialize)]
pub(super) struct BaselineDto {
    /// The reference points (for a p chart: periods).
    pub(super) points: usize,
    /// The first and last moment of the reference; null for none.
    pub(super) first: Option<String>,
    pub(super) last: Option<String>,
    /// `p0` of a CUSUM (a rate of failure), the centre line of XmR, the
    /// pooled share judged good of a p chart; null when there is none.
    pub(super) centre: Option<f64>,
    /// The count a default baseline asked for, when it was shortened to
    /// half the series (`points` is the count it took); left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) shortened_from: Option<usize>,
    /// How the count of a default baseline was chosen; left out for a
    /// baseline the user gave. Added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) chosen: Option<ChosenDto>,
    /// The centre of a default baseline of a CUSUM far from the rest of the
    /// series; left out otherwise (always for XmR and a p chart). Added to
    /// version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) far_from_rest: Option<FarDto>,
}

/// How the count of a default baseline was chosen.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ChosenDto {
    /// A tenth of the series.
    Tenth,
    /// A tenth was below the least count of the method: the least.
    TenthBelowLeast,
    /// A tenth was above the most count of the method: the most.
    TenthAboveMost,
    /// The fixed count of the method.
    Fixed,
}

/// The rate after a default baseline, outside the 99% Wilson interval of
/// the baseline's rate (of failure for a CUSUM, judged good for a p chart).
#[derive(Serialize)]
pub(super) struct FarDto {
    pub(super) rest: f64,
    pub(super) interval: [f64; 2],
}

/// The limits a p chart took; added to version 1.
#[derive(Serialize)]
pub(super) struct LimitsUsedDto {
    /// `binomial` or `laney`.
    pub(super) limits: &'static str,
    /// `auto` when the chart chose, `asked` when the definition named them.
    pub(super) chosen_by: &'static str,
    /// The judged reference periods (of at least `min_units` units).
    pub(super) judged_periods: usize,
    /// The scale `σz` of Laney's limits; left out for the binomial.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) scale: Option<f64>,
}

/// The count of signals read against chance; added to version 1.
#[derive(Serialize)]
pub(super) struct FalseSignalsDto {
    pub(super) points: usize,
    pub(super) expected: f64,
    pub(super) at_most: u64,
    pub(super) count: usize,
    pub(super) reading: ChanceDto,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ChanceDto {
    Within,
    Above,
}

/// One side of a rate chart; added to version 1.
#[derive(Serialize)]
pub(super) struct SideDto {
    pub(super) design: DesignDto,
    pub(super) statistic: f64,
    pub(super) signals: Option<usize>,
    pub(super) end_statistic: Option<f64>,
    pub(super) false_signals: Option<FalseSignalsDto>,
}

#[derive(Serialize)]
pub(super) struct PChartDto {
    pub(super) method: MethodDto,
    #[serde(flatten)]
    pub(super) state: RateStateDto,
    pub(super) period: &'static str,
    pub(super) utc_offset: String,
    pub(super) min_units: u64,
    pub(super) reference_units: u64,
    pub(super) baseline: BaselineDto,
    /// The limits taken; null while the chart has no centre. Added to
    /// version 1.
    pub(super) limits_used: Option<LimitsUsedDto>,
    pub(super) looked_at: usize,
    pub(super) periods: Vec<PeriodDto>,
    pub(super) signals: Option<SignalsDto<RateRuleDto, RateAtEndDto>>,
    /// Every signal, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) signal_list: Option<Vec<RaisedDto<RateRuleDto>>>,
    /// The episodes of the signals, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) episodes: Option<EpisodesDto<RateRuleDto>>,
}

#[derive(Serialize)]
pub(super) struct PeriodDto {
    pub(super) key: String,
    pub(super) units: u64,
    pub(super) good: u64,
    pub(super) rate: f64,
    pub(super) limits: Option<[f64; 2]>,
    pub(super) standing: PeriodStandingDto,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PeriodStandingDto {
    Reference,
    NotJudged,
    Within,
    Above,
    Below,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum DrawnDto {
    Chart(Box<ChartDto>),
    Cannot(CannotChartDto),
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum CannotChartDto {
    CannotChart { reason: String },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum ChartDto {
    Rate(RateChartDto),
    /// The p chart of a rate over periods; added to version 1.
    Period(PChartDto),
    Value(ValueChartDto),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum MethodDto {
    BernoulliCusum,
    PChart,
    Xmr,
}

/// A rate chart. `statistic`, `design` and `signals.end_statistic` are of
/// the first side watched (the upper side when it is watched), so a chart of
/// one side reads as before; `sides` holds every side.
#[derive(Serialize)]
pub(super) struct RateChartDto {
    pub(super) method: MethodDto,
    #[serde(flatten)]
    pub(super) state: RateStateDto,
    pub(super) reference_points: usize,
    pub(super) looked_at: usize,
    pub(super) statistic: f64,
    pub(super) design: Option<DesignDto>,
    /// Each side watched, the upper side first; added to version 1.
    pub(super) sides: Vec<SideDto>,
    pub(super) baseline: BaselineDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) false_signals: Option<FalseSignalsDto>,
    pub(super) signals: Option<SignalsDto<RateRuleDto, RateAtEndDto>>,
    /// Every signal, with `--signals` only; added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) signal_list: Option<Vec<RaisedDto<RateRuleDto>>>,
    /// The episodes of the signals, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) episodes: Option<EpisodesDto<RateRuleDto>>,
}

/// The episodes of a chart's signals (of a value: points to look at).
#[derive(Serialize)]
pub(super) struct EpisodesDto<R> {
    pub(super) gap: usize,
    pub(super) items: Vec<EpisodeDto<R>>,
}

#[derive(Serialize)]
pub(super) struct EpisodeDto<R> {
    pub(super) first: RaisedDto<R>,
    pub(super) last: RaisedDto<R>,
    pub(super) count: usize,
}

/// The signals of a chart that goes on after each; added to version 1. The
/// end state `E` is the chart's own: [`RateAtEndDto`] or [`ValueAtEndDto`].
#[derive(Serialize)]
pub(super) struct SignalsDto<R, E> {
    pub(super) count: usize,
    pub(super) latest: Option<RaisedDto<R>>,
    pub(super) at_end: E,
    /// The CUSUM statistic at the last point; rate charts only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) end_statistic: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct RaisedDto<R> {
    pub(super) point: PointDto,
    pub(super) rule: R,
}

/// The end state of a rate chart.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum RateAtEndDto {
    InControl,
    Signal { point: PointDto, rule: RateRuleDto },
}

/// The end state of a value chart: a point to look at, never a signal.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum ValueAtEndDto {
    InControl,
    LookAt { point: PointDto, rule: ValueRuleDto },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ScaleDto {
    Linear,
    Log,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum RateStateDto {
    InControl,
    Signal { point: PointDto, rule: RateRuleDto },
    TooShort { have: usize, need: usize },
    ReferenceTooShort { have: usize, need: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RateRuleDto {
    AboveLimit,
    /// Added to version 1, with the two rules of a p chart.
    LowerAboveLimit,
    PeriodAbove,
    PeriodBelow,
}

#[derive(Serialize)]
pub(super) struct DesignDto {
    /// `upper` or `lower`; added to version 1.
    pub(super) side: &'static str,
    pub(super) p0: f64,
    pub(super) p1: f64,
    pub(super) k: f64,
    pub(super) k_used: f64,
    pub(super) h: f64,
    pub(super) arl0_target: f64,
    pub(super) arl0_reached: f64,
}

#[derive(Serialize)]
pub(super) struct ValueChartDto {
    pub(super) method: MethodDto,
    #[serde(flatten)]
    pub(super) state: ValueStateDto,
    pub(super) reference_points: usize,
    pub(super) baseline: BaselineDto,
    pub(super) looked_at: usize,
    pub(super) limits: Option<LimitsDto>,
    pub(super) scale: ScaleDto,
    pub(super) left_out_at_zero: usize,
    pub(super) signals: Option<SignalsDto<ValueRuleDto, ValueAtEndDto>>,
    /// The counts of the chart and of the same series on the log scale,
    /// each read against chance, when the first is above and the second
    /// within; added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) log_scale: Option<LogScaleDto>,
    /// Every point to look at, with `--signals` only; added to version 1.
    /// A value chart never says signal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) points_to_look_at: Option<Vec<RaisedDto<ValueRuleDto>>>,
    /// The episodes of the points to look at, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) episodes: Option<EpisodesDto<ValueRuleDto>>,
}

/// The reading of a chart on the linear scale against the log scale
/// ([`LogScaleReading`]).
#[derive(Serialize)]
pub(super) struct LogScaleDto {
    /// The points to look at of the chart, read against chance.
    pub(super) linear: FalseSignalsDto,
    /// Those of the same series on the log scale.
    pub(super) log: FalseSignalsDto,
    pub(super) left_out_at_zero: usize,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum ValueStateDto {
    InControl,
    LookAt { point: PointDto, rule: ValueRuleDto },
    TooShort { have: usize, need: usize },
    ReferenceTooShort { have: usize, need: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ValueRuleDto {
    BeyondLimits,
    RangeAboveLimit,
    RunOnOneSide,
}

#[derive(Serialize)]
pub(super) struct LimitsDto {
    pub(super) centre: f64,
    pub(super) mean_range: f64,
    pub(super) lower: f64,
    /// The lower limit as computed, which may be below 0; added to version 1.
    pub(super) lower_computed: f64,
    pub(super) upper: f64,
    pub(super) range_upper: f64,
    pub(super) lower_held_at_zero: bool,
}

#[derive(Serialize)]
pub(super) struct PointDto {
    pub(super) number: usize,
    pub(super) unit: String,
    pub(super) at: String,
}

pub(super) fn point_dto(point: &SignalPoint, offset: UtcOffset) -> PointDto {
    PointDto {
        number: point.number,
        unit: point.unit.as_str().to_owned(),
        at: time::format(point.at, offset),
    }
}

pub(super) fn rate_rule_dto(rule: RateRule) -> RateRuleDto {
    match rule {
        RateRule::AboveLimit => RateRuleDto::AboveLimit,
        RateRule::LowerAboveLimit => RateRuleDto::LowerAboveLimit,
        RateRule::PeriodAbove => RateRuleDto::PeriodAbove,
        RateRule::PeriodBelow => RateRuleDto::PeriodBelow,
    }
}

pub(super) fn baseline_dto(
    points: usize,
    range: Option<TimeRange>,
    centre: Option<f64>,
    fitted: Option<DefaultBaseline>,
    offset: UtcOffset,
) -> BaselineDto {
    BaselineDto {
        points,
        first: range.map(|range| time::format(range.first(), offset)),
        last: range.map(|range| time::format(range.last(), offset)),
        centre,
        shortened_from: shortened(fitted).map(|fitted| fitted.count()),
        chosen: fitted.map(|fitted| match fitted.chosen() {
            Chosen::Tenth => ChosenDto::Tenth,
            Chosen::Least => ChosenDto::TenthBelowLeast,
            Chosen::Most => ChosenDto::TenthAboveMost,
            Chosen::Fixed => ChosenDto::Fixed,
        }),
        far_from_rest: fitted.and_then(|fitted| fitted.far()).map(|far| FarDto {
            rest: far.rest(),
            interval: [far.interval().lower, far.interval().upper],
        }),
    }
}

pub(super) fn limits_used_dto(used: &LimitsUsed) -> LimitsUsedDto {
    let (limits, scale) = match used.spread() {
        Spread::Binomial => ("binomial", None),
        Spread::Laney { scale } => ("laney", Some(scale)),
    };
    LimitsUsedDto {
        limits,
        chosen_by: match used.asked() {
            LimitsChoice::Auto => "auto",
            LimitsChoice::Binomial | LimitsChoice::Laney => "asked",
        },
        judged_periods: used.judged(),
        scale,
    }
}

pub(super) fn false_signals_dto(found: &FalseSignals) -> FalseSignalsDto {
    FalseSignalsDto {
        points: found.points(),
        expected: found.expected(),
        at_most: found.at_most(),
        count: found.count(),
        reading: match found.reading() {
            crate::domain::chart::ChanceReading::Within => ChanceDto::Within,
            crate::domain::chart::ChanceReading::Above => ChanceDto::Above,
        },
    }
}

pub(super) fn side_dto(side: &SideChart) -> SideDto {
    SideDto {
        design: design_dto(&side.design),
        statistic: side.statistic,
        signals: side.signals.as_ref().map(|signals| signals.count),
        end_statistic: side.end_statistic,
        false_signals: side.false_signals.as_ref().map(false_signals_dto),
    }
}

pub(super) fn period_standing_dto(standing: PeriodStanding) -> PeriodStandingDto {
    match standing {
        PeriodStanding::Reference => PeriodStandingDto::Reference,
        PeriodStanding::NotJudged => PeriodStandingDto::NotJudged,
        PeriodStanding::Within => PeriodStandingDto::Within,
        PeriodStanding::Above => PeriodStandingDto::Above,
        PeriodStanding::Below => PeriodStandingDto::Below,
    }
}

pub(super) fn rate_state_dto(state: &RateState, offset: UtcOffset) -> RateStateDto {
    match state {
        RateState::InControl => RateStateDto::InControl,
        RateState::Signal { point, rule } => RateStateDto::Signal {
            point: point_dto(point, offset),
            rule: rate_rule_dto(*rule),
        },
        RateState::TooShort { have, need } => RateStateDto::TooShort {
            have: *have,
            need: *need,
        },
        RateState::ReferenceTooShort { have, need } => RateStateDto::ReferenceTooShort {
            have: *have,
            need: *need,
        },
    }
}

/// A p chart as JSON. Its moments are written at `offset`, the slice's,
/// which is the offset the chart read its periods at (`utc_offset`).
pub(super) fn period_chart_dto(chart: &PChart, offset: UtcOffset) -> PChartDto {
    PChartDto {
        method: MethodDto::PChart,
        state: rate_state_dto(&chart.state, offset),
        period: chart.spec.period().name(),
        utc_offset: chart.offset.to_string(),
        min_units: chart.spec.min_units(),
        reference_units: chart.reference_units,
        baseline: baseline_dto(
            chart.reference_periods,
            chart.reference_range,
            chart.centre,
            chart.default_baseline,
            offset,
        ),
        limits_used: chart.limits_used.as_ref().map(limits_used_dto),
        looked_at: chart.looked_at,
        periods: chart
            .rows
            .iter()
            .map(|row| PeriodDto {
                key: row.key.clone(),
                units: row.units,
                good: row.good,
                rate: row.rate(),
                limits: row.limits.map(|limits| [limits.lower(), limits.upper()]),
                standing: period_standing_dto(row.standing),
            })
            .collect(),
        signals: chart
            .signals
            .as_ref()
            .map(|signals| signals_dto(signals, rate_rule_dto, rate_at_end_dto, None, offset)),
        signal_list: None,
        episodes: None,
    }
}

pub(super) fn row_events_dto(
    events: &RowEvents,
    distance: Distance,
    offset: UtcOffset,
) -> RowEventsDto<'_> {
    fn list(found: &[Event], offset: UtcOffset) -> Vec<EventDto<'_>> {
        found.iter().map(|event| event_dto(event, offset)).collect()
    }
    RowEventsDto {
        distance: distance.to_string(),
        in_series: list(&events.in_series, offset),
        before_first: list(&events.before_first, offset),
        before_signals: events
            .before_signals
            .iter()
            .map(|found| list(found, offset))
            .collect(),
        before_episodes: events
            .before_episodes
            .iter()
            .map(|found| list(found, offset))
            .collect(),
    }
}

pub(super) fn value_rule_dto(rule: ValueRule) -> ValueRuleDto {
    match rule {
        ValueRule::BeyondLimits => ValueRuleDto::BeyondLimits,
        ValueRule::RangeAboveLimit => ValueRuleDto::RangeAboveLimit,
        ValueRule::RunOnOneSide => ValueRuleDto::RunOnOneSide,
    }
}

pub(super) fn design_dto(design: &CusumDesign) -> DesignDto {
    DesignDto {
        side: design.side.name(),
        p0: design.p0,
        p1: design.p1,
        k: design.k,
        k_used: design.k_used,
        h: design.h,
        arl0_target: design.arl0_target,
        arl0_reached: design.arl0_reached,
    }
}

pub(super) fn limits_dto(limits: &XmrLimits) -> LimitsDto {
    LimitsDto {
        centre: limits.centre,
        mean_range: limits.mean_range,
        lower: limits.lower,
        lower_computed: limits.lower_computed,
        upper: limits.upper,
        range_upper: limits.range_upper,
        lower_held_at_zero: limits.lower_held_at_zero,
    }
}

/// The signals of a chart: `rule_dto` names a rule, `at_end` makes the
/// chart's own end state from the signal it is in (`None`: in control).
pub(super) fn signals_dto<R: Copy, D, E>(
    signals: &Signals<R>,
    rule_dto: fn(R) -> D,
    at_end: fn(Option<RaisedDto<D>>) -> E,
    end_statistic: Option<f64>,
    offset: UtcOffset,
) -> SignalsDto<D, E> {
    let raised_dto = |raised: &Raised<R>| RaisedDto {
        point: point_dto(&raised.point, offset),
        rule: rule_dto(raised.rule),
    };
    SignalsDto {
        count: signals.count,
        latest: signals.latest.as_ref().map(raised_dto),
        at_end: at_end(match &signals.at_end {
            AtEnd::InControl => None,
            AtEnd::InSignal(raised) => Some(raised_dto(raised)),
        }),
        end_statistic,
    }
}

pub(super) fn rate_at_end_dto(raised: Option<RaisedDto<RateRuleDto>>) -> RateAtEndDto {
    match raised {
        None => RateAtEndDto::InControl,
        Some(RaisedDto { point, rule }) => RateAtEndDto::Signal { point, rule },
    }
}

pub(super) fn value_at_end_dto(raised: Option<RaisedDto<ValueRuleDto>>) -> ValueAtEndDto {
    match raised {
        None => ValueAtEndDto::InControl,
        Some(RaisedDto { point, rule }) => ValueAtEndDto::LookAt { point, rule },
    }
}

pub(super) fn scale_dto(scale: Scale) -> ScaleDto {
    match scale {
        Scale::Linear => ScaleDto::Linear,
        Scale::Log => ScaleDto::Log,
    }
}

pub(super) fn rate_chart_dto(chart: &RateChart, offset: UtcOffset) -> RateChartDto {
    let first = chart.sides().map(Watch::first);
    RateChartDto {
        method: MethodDto::BernoulliCusum,
        state: rate_state_dto(chart.state(), offset),
        reference_points: chart.reference_points(),
        looked_at: chart.looked_at(),
        statistic: first.map_or(0.0, |side| side.statistic),
        design: chart.design().map(design_dto),
        sides: chart
            .sides()
            .map(|sides| {
                sides
                    .sides()
                    .into_iter()
                    .map(|(_, side)| side_dto(side))
                    .collect()
            })
            .unwrap_or_default(),
        baseline: baseline_dto(
            chart.reference_points(),
            chart.reference_range(),
            chart.design().map(|design| design.p0),
            chart.default_baseline(),
            offset,
        ),
        false_signals: chart.false_signals().map(false_signals_dto),
        signals: rate_signals_dto(chart, offset),
        signal_list: None,
        episodes: None,
    }
}

pub(super) fn raised_dto<R: Copy, D>(
    raised: &Raised<R>,
    rule_dto: fn(R) -> D,
    offset: UtcOffset,
) -> RaisedDto<D> {
    RaisedDto {
        point: point_dto(&raised.point, offset),
        rule: rule_dto(raised.rule),
    }
}

/// The list of a chart's signals and their episodes.
pub(super) fn listing_dtos<R: Copy, D>(
    signals: &Signals<R>,
    episodes: &[Episode<R>],
    gap: usize,
    rule_dto: fn(R) -> D,
    offset: UtcOffset,
) -> (Vec<RaisedDto<D>>, EpisodesDto<D>) {
    let list = signals
        .list
        .iter()
        .map(|raised| raised_dto(raised, rule_dto, offset))
        .collect();
    let items = episodes
        .iter()
        .map(|episode| EpisodeDto {
            first: raised_dto(&episode.first, rule_dto, offset),
            last: raised_dto(&episode.last, rule_dto, offset),
            count: episode.count,
        })
        .collect();
    (list, EpisodesDto { gap, items })
}

/// The signals of a rate chart, with the statistic at the end of a chart
/// that watches one side.
pub(super) fn rate_signals_dto(
    chart: &RateChart,
    offset: UtcOffset,
) -> Option<SignalsDto<RateRuleDto, RateAtEndDto>> {
    let end = match chart.sides() {
        Some(Watch::Upper(side) | Watch::Lower(side)) => side.end_statistic,
        Some(Watch::Both { .. }) | None => None,
    };
    let signals = chart.signals()?;
    Some(signals_dto(
        signals,
        rate_rule_dto,
        rate_at_end_dto,
        end,
        offset,
    ))
}

pub(super) fn value_chart_dto(chart: &ValueChart, offset: UtcOffset) -> ValueChartDto {
    let state = match &chart.state {
        ValueState::InControl => ValueStateDto::InControl,
        ValueState::LookAt { point, rule } => ValueStateDto::LookAt {
            point: point_dto(point, offset),
            rule: value_rule_dto(*rule),
        },
        ValueState::TooShort { have, need } => ValueStateDto::TooShort {
            have: *have,
            need: *need,
        },
        ValueState::ReferenceTooShort { have, need } => ValueStateDto::ReferenceTooShort {
            have: *have,
            need: *need,
        },
    };
    ValueChartDto {
        method: MethodDto::Xmr,
        state,
        reference_points: chart.reference_points,
        baseline: baseline_dto(
            chart.reference_points,
            chart.reference_range,
            chart.limits.map(|limits| limits.centre),
            chart.default_baseline,
            offset,
        ),
        looked_at: chart.looked_at,
        limits: chart.limits.as_ref().map(limits_dto),
        scale: scale_dto(chart.scale),
        left_out_at_zero: chart.left_out_at_zero,
        signals: chart
            .signals
            .as_ref()
            .map(|signals| signals_dto(signals, value_rule_dto, value_at_end_dto, None, offset)),
        log_scale: chart.log_scale.as_ref().map(|reading| LogScaleDto {
            linear: false_signals_dto(&reading.linear),
            log: false_signals_dto(&reading.log),
            left_out_at_zero: reading.left_out_at_zero,
        }),
        points_to_look_at: None,
        episodes: None,
    }
}

pub(super) fn chart_row_dto<'a>(
    row: &'a Drawn,
    listing: Option<(Option<&Episodes>, usize)>,
    events: Option<(&'a RowEvents, Distance)>,
    offset: UtcOffset,
) -> ChartRowDto<'a> {
    let chart = match &row.chart {
        Ok(Chart::Rate(chart)) => {
            let mut dto = rate_chart_dto(chart, offset);
            if let (Some((Some(Episodes::Rate(found)), gap)), Some(signals)) =
                (listing, chart.signals())
            {
                let (list, episodes) = listing_dtos(signals, found, gap, rate_rule_dto, offset);
                dto.signal_list = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Rate(dto)))
        }
        Ok(Chart::Period(chart)) => {
            let mut dto = period_chart_dto(chart, offset);
            if let (Some((Some(Episodes::Rate(found)), gap)), Some(signals)) =
                (listing, &chart.signals)
            {
                let (list, episodes) = listing_dtos(signals, found, gap, rate_rule_dto, offset);
                dto.signal_list = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Period(dto)))
        }
        Ok(Chart::Value(chart)) => {
            let mut dto = value_chart_dto(chart, offset);
            if let (Some((Some(Episodes::Value(found)), gap)), Some(signals)) =
                (listing, &chart.signals)
            {
                let (list, episodes) = listing_dtos(signals, found, gap, value_rule_dto, offset);
                dto.points_to_look_at = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Value(dto)))
        }
        Err(error) => DrawnDto::Cannot(CannotChartDto::CannotChart {
            reason: error.words(row.origin),
        }),
    };
    ChartRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        chart,
        events: events.map(|(found, distance)| row_events_dto(found, distance, offset)),
    }
}

/// A chart report as one JSON document. Every moment is written at the
/// offset of the slice.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn chart_json(report: &ChartReport) -> Result<String, serde_json::Error> {
    let offset = report.slice.offset();
    let rows: Vec<ChartRowDto<'_>> = report
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let listing = report.listing.as_ref().map(|listing| {
                let episodes = listing.episodes.get(index).and_then(Option::as_ref);
                (episodes, listing.gap)
            });
            let events = report
                .events
                .as_ref()
                .and_then(|events| events.rows.get(index).map(|found| (found, events.distance)));
            chart_row_dto(row, listing, events, offset)
        })
        .collect();
    document("chart", &report.slice, &report.input, rows)
}
