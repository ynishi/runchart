//! The signals a chart counts as it goes on after each, and their episodes:
//! the part every method shares. The rules are in the doc of
//! [`crate::domain::chart`].

use crate::domain::fact::{Timestamp, UnitId};
use crate::domain::metric::Point;

/// The rule that raised a signal on a rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateRule {
    /// The CUSUM statistic of the upper side rose above its limit: the rate
    /// of failure rose.
    AboveLimit,
    /// The CUSUM statistic of the lower side rose above its limit: the rate
    /// of failure fell.
    LowerAboveLimit,
    /// The share judged good in a period of a p chart rose above its upper
    /// limit.
    PeriodAbove,
    /// The share judged good in a period of a p chart fell below its lower
    /// limit.
    PeriodBelow,
}

impl RateRule {
    /// The rule in words: the one wording every view and analysis prints.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::AboveLimit => "the CUSUM statistic rose above its limit",
            Self::LowerAboveLimit => {
                "the lower CUSUM statistic rose above its limit: the rate of failure fell"
            }
            Self::PeriodAbove => "the share judged good in a period rose above its upper limit",
            Self::PeriodBelow => "the share judged good in a period fell below its lower limit",
        }
    }
}

/// The rule that raised a signal on a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueRule {
    /// A value outside the limits.
    BeyondLimits,
    /// A move from one value to the next above the limit of the range.
    RangeAboveLimit,
    /// [`RUN_LENGTH`](super::RUN_LENGTH) values in a row on one side of the
    /// centre line.
    RunOnOneSide,
}

impl ValueRule {
    /// The rule in words: the one wording every view and analysis prints.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::BeyondLimits => "a value outside the limits",
            Self::RangeAboveLimit => "a move between two values above the limit of the range",
            Self::RunOnOneSide => "a run of values on one side of the centre line",
        }
    }
}

/// The point a signal rose at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalPoint {
    /// Which of the points looked at, counted from 1 (for a p chart: which
    /// of the periods looked at).
    pub number: usize,
    /// The unit of work (for a p chart: the last unit of the period).
    pub unit: UnitId,
    /// Its moment.
    pub at: Timestamp,
}

impl SignalPoint {
    /// The point of the `index`th point looked at, counted from 0.
    pub(super) fn of<T>(index: usize, point: &Point<T>) -> Self {
        Self {
            number: index + 1,
            unit: point.unit.clone(),
            at: point.at,
        }
    }
}

/// One signal: where it rose and by which rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised<R> {
    /// Where it rose.
    pub point: SignalPoint,
    /// By which rule.
    pub rule: R,
}

/// The state of a chart at the end of its series: whether its last point
/// leaves it in a signal. "In control" is said, as for the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtEnd<R> {
    /// The last point raised no signal.
    InControl,
    /// The last point raised a signal, or ends a run that is still going on.
    InSignal(Raised<R>),
}

/// What a chart saw over every point looked at, going on after each signal.
/// The first signal stays in the chart's state; these are the rest a reader
/// needs to read a long series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signals<R> {
    /// How many signals there were: the length of [`Signals::list`].
    pub count: usize,
    /// The latest signal; `None` when there was none.
    pub latest: Option<Raised<R>>,
    /// The state at the end of the series.
    pub at_end: AtEnd<R>,
    /// Every signal, in the order of the points.
    pub list: Vec<Raised<R>>,
}

/// The points looked at between two signals below which they belong to one
/// episode, when nothing else is declared.
pub const DEFAULT_EPISODE_GAP: usize = 20;

/// Signals close to each other: the first, the last, and how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode<R> {
    /// The first signal of the episode.
    pub first: Raised<R>,
    /// The last signal of the episode; the first when it holds one.
    pub last: Raised<R>,
    /// How many signals it holds.
    pub count: usize,
}

/// The episodes of a list of signals in the order of their points: two
/// signals that follow each other belong to one episode when fewer than
/// `gap` points looked at lie between them. A gap of 0 makes each signal an
/// episode of its own. The counts of the episodes add up to the signals.
#[must_use]
pub fn episodes<R: Clone>(list: &[Raised<R>], gap: usize) -> Vec<Episode<R>> {
    let mut found: Vec<Episode<R>> = Vec::new();
    for raised in list {
        let joins = found.last().is_some_and(|episode| {
            let between = raised
                .point
                .number
                .saturating_sub(episode.last.point.number)
                .saturating_sub(1);
            between < gap
        });
        match found.last_mut() {
            Some(episode) if joins => {
                episode.last = raised.clone();
                episode.count += 1;
            }
            _ => found.push(Episode {
                first: raised.clone(),
                last: raised.clone(),
                count: 1,
            }),
        }
    }
    found
}

/// Counts the signals of a chart point by point, keeping the first.
pub(super) struct Tally<R> {
    first: Option<Raised<R>>,
    list: Vec<Raised<R>>,
    at_end: AtEnd<R>,
}

impl<R: Clone> Tally<R> {
    pub(super) fn new() -> Self {
        Self {
            first: None,
            list: Vec::new(),
            at_end: AtEnd::InControl,
        }
    }

    /// One point: the signal it raised, if any, and the state it leaves the
    /// chart in.
    pub(super) fn point(&mut self, raised: Option<Raised<R>>, at_end: AtEnd<R>) {
        self.at_end = at_end;
        if let Some(raised) = raised {
            if self.first.is_none() {
                self.first = Some(raised.clone());
            }
            self.list.push(raised);
        }
    }

    /// The first signal, and every signal with the state at the end.
    pub(super) fn signals(self) -> (Option<Raised<R>>, Signals<R>) {
        (
            self.first,
            Signals {
                count: self.list.len(),
                latest: self.list.last().cloned(),
                at_end: self.at_end,
                list: self.list,
            },
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn raised_at(number: usize) -> Raised<ValueRule> {
        Raised {
            point: SignalPoint {
                number,
                unit: UnitId::new(format!("u{number}")).unwrap(),
                at: Timestamp::from_millis(number as i64),
            },
            rule: ValueRule::BeyondLimits,
        }
    }

    #[test]
    fn signals_with_fewer_points_than_the_gap_between_them_are_one_episode() {
        // Between 1 and 3 lies one point, between 3 and 10 six, between 10
        // and 12 one. With a gap of 2: [1, 3], [10, 12]. With a gap of 7:
        // one episode. With a gap of 0: each its own.
        let list: Vec<_> = [1, 3, 10, 12].into_iter().map(raised_at).collect();
        let two = episodes(&list, 2);
        let spans: Vec<(usize, usize, usize)> = two
            .iter()
            .map(|e| (e.first.point.number, e.last.point.number, e.count))
            .collect();
        assert_eq!(spans, [(1, 3, 2), (10, 12, 2)]);
        assert_eq!(episodes(&list, 7).len(), 1);
        assert_eq!(episodes(&list, 6).len(), 2);
        assert_eq!(episodes(&list, 0).len(), 4);
        let total: usize = episodes(&list, 2).iter().map(|e| e.count).sum();
        assert_eq!(total, list.len());
        assert!(episodes::<ValueRule>(&[], 20).is_empty());
    }
}
