//! Special functions the analyses need, written with the standard library
//! alone: the log of the gamma function, the regularised incomplete beta
//! function and its inverse, and the distribution function of the standard
//! normal distribution and its inverse.
//!
//! ```text
//! ln_gamma        Lanczos (g = 7, 9 terms), reflection below 1/2
//! beta_cdf        continued fraction, modified Lentz (Numerical Recipes 6.4)
//! beta_quantile   bisection on beta_cdf
//! normal_cdf      the regularised incomplete gamma function Q(1/2, x²/2):
//!                 series below a + 1, continued fraction above (NR 6.2)
//! normal_quantile Acklam's rational approximation, refined by Halley steps
//! ```
//!
//! Invariants:
//!
//! - an argument outside the domain of a function gives `None`; no function
//!   panics, and none returns a number that is not finite in place of an
//!   answer (a series or a fraction that does not converge gives `None`);
//! - a probability returned lies in `[0, 1]`, and an inverse is exact at the
//!   ends (`beta_quantile(0, ..) == 0`, `beta_quantile(1, ..) == 1`).

use std::f64::consts::{PI, TAU};

/// The parameter `g` of the Lanczos approximation.
const LANCZOS_G: f64 = 7.0;

/// The coefficients of the Lanczos approximation for `g = 7` and 9 terms,
/// as published; written with the digits of the source.
#[allow(clippy::excessive_precision)]
const LANCZOS: [f64; 9] = [
    0.99999999999980993,
    676.5203681218851,
    -1259.1392167224028,
    771.32342877765313,
    -176.61502916214059,
    12.507343278686905,
    -0.13857109526572012,
    9.9843695780195716e-6,
    1.5056327351493116e-7,
];

/// A number below which a denominator of a continued fraction is moved away
/// from 0 (the modified Lentz method).
const TINY: f64 = 1e-300;

/// The relative change at which a series or a continued fraction stops.
const EPSILON: f64 = 1e-15;

/// The most terms a series or a continued fraction may take. A beta function
/// with parameters near a million needs a few thousand.
const MAX_TERMS: u32 = 200_000;

/// The most halvings of the bisection of [`beta_quantile`].
const BISECTIONS: u32 = 300;

/// The log of the gamma function, `ln Γ(x)`, for `x > 0`.
///
/// `None` when `x` is not a finite number above 0. Accurate to about 15
/// significant digits.
#[must_use]
pub(super) fn ln_gamma(x: f64) -> Option<f64> {
    if !x.is_finite() || x <= 0.0 {
        return None;
    }
    if x < 0.5 {
        // Γ(x) Γ(1 - x) = π / sin(πx), and sin(πx) > 0 for 0 < x < 1/2.
        let sine = (PI * x).sin();
        if sine <= 0.0 {
            return None;
        }
        return Some((PI / sine).ln() - ln_gamma(1.0 - x)?);
    }
    let shifted = x - 1.0;
    let mut sum = 0.0;
    for (index, coefficient) in LANCZOS.iter().enumerate() {
        sum += if index == 0 {
            *coefficient
        } else {
            coefficient / (shifted + index as f64)
        };
    }
    let t = shifted + LANCZOS_G + 0.5;
    let value = 0.5 * TAU.ln() + (shifted + 0.5) * t.ln() - t + sum.ln();
    value.is_finite().then_some(value)
}

/// The log of the beta function, `ln B(a, b)`.
fn ln_beta(a: f64, b: f64) -> Option<f64> {
    let value = ln_gamma(a)? + ln_gamma(b)? - ln_gamma(a + b)?;
    value.is_finite().then_some(value)
}

/// Whether `a` and `b` are parameters of a beta distribution.
fn beta_parameters(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0
}

/// A denominator of a continued fraction, moved away from 0.
fn away_from_zero(value: f64) -> f64 {
    if value.abs() < TINY { TINY } else { value }
}

/// The continued fraction of the incomplete beta function (Numerical
/// Recipes, `betacf`), evaluated by the modified Lentz method. It converges
/// fast for `x < (a + 1) / (a + b + 2)`.
fn beta_fraction(x: f64, a: f64, b: f64) -> Option<f64> {
    let sum = a + b;
    let up = a + 1.0;
    let down = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 / away_from_zero(1.0 - sum * x / up);
    let mut h = d;
    for m in 1..=MAX_TERMS {
        let m = f64::from(m);
        let twice = 2.0 * m;
        let even = m * (b - m) * x / ((down + twice) * (a + twice));
        d = 1.0 / away_from_zero(1.0 + even * d);
        c = away_from_zero(1.0 + even / c);
        h *= d * c;
        let odd = -(a + m) * (sum + m) * x / ((a + twice) * (up + twice));
        d = 1.0 / away_from_zero(1.0 + odd * d);
        c = away_from_zero(1.0 + odd / c);
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() < EPSILON {
            return h.is_finite().then_some(h);
        }
    }
    None
}

/// The regularised incomplete beta function `I_x(a, b)`: the probability
/// that a Beta(a, b) variable is at or below `x`.
///
/// `None` when `a` or `b` is not a finite number above 0, when `x` is
/// outside `[0, 1]`, or when the continued fraction does not converge.
#[must_use]
pub(super) fn beta_cdf(x: f64, a: f64, b: f64) -> Option<f64> {
    if !beta_parameters(a, b) || !(0.0..=1.0).contains(&x) {
        return None;
    }
    if x == 0.0 {
        return Some(0.0);
    }
    if x == 1.0 {
        return Some(1.0);
    }
    let front = (a * x.ln() + b * (-x).ln_1p() - ln_beta(a, b)?).exp();
    let value = if x < (a + 1.0) / (a + b + 2.0) {
        front * beta_fraction(x, a, b)? / a
    } else {
        1.0 - front * beta_fraction(1.0 - x, b, a)? / b
    };
    value.is_finite().then(|| value.clamp(0.0, 1.0))
}

/// The inverse of [`beta_cdf`] in `x`: the `p` quantile of Beta(a, b).
///
/// Found by bisection on `[0, 1]`, so it is monotone in `p` as far as
/// [`beta_cdf`] is, and exact at the ends: 0 for `p = 0` and 1 for `p = 1`.
/// The bisection stops when the bracket is narrower than `1e-15` of its upper
/// end. `None` when the parameters are not those of a beta distribution, when
/// `p` is outside `[0, 1]`, or when [`beta_cdf`] fails.
#[must_use]
pub(super) fn beta_quantile(p: f64, a: f64, b: f64) -> Option<f64> {
    if !beta_parameters(a, b) || !(0.0..=1.0).contains(&p) {
        return None;
    }
    if p == 0.0 {
        return Some(0.0);
    }
    if p == 1.0 {
        return Some(1.0);
    }
    let mut low = 0.0_f64;
    let mut high = 1.0_f64;
    for _ in 0..BISECTIONS {
        let middle = 0.5 * (low + high);
        if middle <= low || middle >= high || high - low <= 1e-15 * high {
            break;
        }
        if beta_cdf(middle, a, b)? < p {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(0.5 * (low + high))
}

/// The regularised upper incomplete gamma function `Q(a, x)`, for `a > 0`
/// and `x >= 0`: the series of `P = 1 - Q` below `a + 1`, the continued
/// fraction of `Q` above (Numerical Recipes, `gser` and `gcf`).
fn gamma_q(a: f64, x: f64) -> Option<f64> {
    if !a.is_finite() || a <= 0.0 || !x.is_finite() || x < 0.0 {
        return None;
    }
    if x == 0.0 {
        return Some(1.0);
    }
    let front = (a * x.ln() - x - ln_gamma(a)?).exp();
    if x < a + 1.0 {
        let mut step = a;
        let mut term = 1.0 / a;
        let mut sum = term;
        for _ in 0..MAX_TERMS {
            step += 1.0;
            term *= x / step;
            sum += term;
            if term.abs() < sum.abs() * EPSILON {
                let value = 1.0 - sum * front;
                return value.is_finite().then(|| value.clamp(0.0, 1.0));
            }
        }
        None
    } else {
        let mut b = x + 1.0 - a;
        let mut c = 1.0 / TINY;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..=MAX_TERMS {
            let i = f64::from(i);
            let an = -i * (i - a);
            b += 2.0;
            d = 1.0 / away_from_zero(an * d + b);
            c = away_from_zero(b + an / c);
            let delta = d * c;
            h *= delta;
            if (delta - 1.0).abs() < EPSILON {
                let value = front * h;
                return value.is_finite().then(|| value.clamp(0.0, 1.0));
            }
        }
        None
    }
}

/// The distribution function of the standard normal distribution: the
/// probability that a standard normal variable is at or below `x`.
///
/// `None` when `x` is not a number. The tail below `x < 0` is computed
/// directly, so a small probability keeps its digits.
#[must_use]
pub(super) fn normal_cdf(x: f64) -> Option<f64> {
    if x.is_nan() {
        return None;
    }
    if x >= 40.0 {
        return Some(1.0);
    }
    if x <= -40.0 {
        return Some(0.0);
    }
    // P(Z > |x|) = erfc(|x| / √2) / 2 = Q(1/2, x² / 2) / 2.
    let tail = 0.5 * gamma_q(0.5, 0.5 * x * x)?;
    Some(if x >= 0.0 { 1.0 - tail } else { tail })
}

/// Acklam's rational approximation of the normal quantile, for
/// `0 < p <= 1/2`. Its relative error is below `1.2e-9`.
#[allow(clippy::excessive_precision)]
fn acklam_lower(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969683028665376e1,
        2.209460984245205e2,
        -2.759285104469687e2,
        1.38357751867269e2,
        -3.066479806614716e1,
        2.506628277459239,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e1,
        1.615858368580409e2,
        -1.556989798598866e2,
        6.680131188771972e1,
        -1.328068155288572e1,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-3,
        -3.223964580411365e-1,
        -2.400758277161838,
        -2.549732539343734,
        4.374664141464968,
        2.938163982698783,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-3,
        3.224671290700398e-1,
        2.445134137142996,
        3.754408661907416,
    ];
    const LOW: f64 = 0.02425;
    let horner = |coefficients: &[f64], at: f64| {
        coefficients
            .iter()
            .fold(0.0, |sum, coefficient| sum * at + coefficient)
    };
    if p < LOW {
        let q = (-2.0 * p.ln()).sqrt();
        horner(&C, q) / (horner(&D, q) * q + 1.0)
    } else {
        let q = p - 0.5;
        let r = q * q;
        horner(&A, r) * q / (horner(&B, r) * r + 1.0)
    }
}

/// The quantile of the standard normal distribution for `0 < p <= 1/2`.
fn normal_quantile_lower(p: f64) -> Option<f64> {
    let mut x = acklam_lower(p);
    // Halley steps on the accurate distribution function. Beyond |x| = 37
    // the density underflows and the approximation is kept as it is.
    for _ in 0..3 {
        if !x.is_finite() || x.abs() >= 37.0 {
            break;
        }
        let error = normal_cdf(x)? - p;
        let u = error * TAU.sqrt() * (0.5 * x * x).exp();
        x -= u / (1.0 + 0.5 * x * u);
    }
    x.is_finite().then_some(x)
}

/// The quantile of the standard normal distribution: the `x` with
/// `normal_cdf(x) == p`.
///
/// `None` when `p` is not strictly between 0 and 1. The upper half is taken
/// by symmetry from the lower, so that `normal_quantile(1 - p)` is exactly
/// `-normal_quantile(p)` for `p <= 1/2`.
#[must_use]
pub(super) fn normal_quantile(p: f64) -> Option<f64> {
    if p.is_nan() || p <= 0.0 || p >= 1.0 {
        return None;
    }
    if p > 0.5 {
        normal_quantile_lower(1.0 - p).map(|x| -x)
    } else {
        normal_quantile_lower(p)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// Asserts that a value was given and is within the tolerance.
    fn check(actual: Option<f64>, expected: f64, tolerance: f64) {
        let actual = actual.unwrap();
        let error = (actual - expected).abs();
        assert!(error <= tolerance, "{actual} against {expected}");
    }

    #[test]
    fn ln_gamma_matches_factorials_and_the_half() {
        check(ln_gamma(1.0), 0.0, 1e-14);
        check(ln_gamma(2.0), 0.0, 1e-14);
        // ln Γ(1/2) = ln √π.
        check(ln_gamma(0.5), PI.sqrt().ln(), 1e-13);
        // ln 9! and ln 100!.
        check(ln_gamma(10.0), 362_880.0_f64.ln(), 1e-12);
        check(ln_gamma(101.0), 363.73937555556347, 1e-9);
        // Γ(x + 1) = x Γ(x) below 1/2, through the reflection.
        let x = 0.2_f64;
        let below = x.ln() + ln_gamma(x).unwrap();
        check(ln_gamma(x + 1.0), below, 1e-13);
    }

    #[test]
    fn ln_gamma_refuses_what_is_outside_its_domain() {
        assert_eq!(ln_gamma(0.0), None);
        assert_eq!(ln_gamma(-1.5), None);
        assert_eq!(ln_gamma(f64::NAN), None);
        assert_eq!(ln_gamma(f64::INFINITY), None);
    }

    #[test]
    fn beta_cdf_matches_closed_forms() {
        // Integer parameters: I_x(a, b) = P(Binomial(a + b - 1, x) >= a).
        check(beta_cdf(0.8, 6.0, 1.0), 0.262144, 1e-12);
        check(beta_cdf(0.8, 4.0, 2.0), 0.73728, 1e-12);
        check(beta_cdf(0.8, 9.0, 1.0), 0.134217728, 1e-12);
        // Beta(a, 1): x^a; Beta(1, b): 1 - (1 - x)^b, with parameters that
        // are not whole.
        check(beta_cdf(0.3, 2.5, 1.0), 0.3_f64.powf(2.5), 1e-12);
        check(beta_cdf(0.2, 1.0, 3.7), 1.0 - 0.8_f64.powf(3.7), 1e-12);
        // Symmetry, with large parameters.
        check(beta_cdf(0.5, 3.0, 3.0), 0.5, 1e-12);
        check(beta_cdf(0.5, 500.5, 500.5), 0.5, 1e-9);
        // Large parameters on one side.
        let none_of_1001 = 1.0 - 0.999_f64.powi(1001);
        check(beta_cdf(0.001, 1.0, 1001.0), none_of_1001, 1e-10);
        // P(Binomial(1001, 0.8) < 801), summed term by term.
        check(beta_cdf(0.8, 801.0, 201.0), 0.5126063633244111, 1e-8);
        // P(Binomial(264, 0.3) >= 82), summed exactly.
        check(beta_cdf(0.3, 82.0, 183.0), 0.37565629490014074, 1e-9);
    }

    #[test]
    fn beta_cdf_is_0_and_1_at_the_ends_and_refuses_bad_arguments() {
        assert_eq!(beta_cdf(0.0, 2.0, 3.0), Some(0.0));
        assert_eq!(beta_cdf(1.0, 2.0, 3.0), Some(1.0));
        assert_eq!(beta_cdf(-0.1, 2.0, 3.0), None);
        assert_eq!(beta_cdf(1.1, 2.0, 3.0), None);
        assert_eq!(beta_cdf(f64::NAN, 2.0, 3.0), None);
        assert_eq!(beta_cdf(0.5, 0.0, 3.0), None);
        assert_eq!(beta_cdf(0.5, 2.0, -1.0), None);
        assert_eq!(beta_cdf(0.5, f64::INFINITY, 1.0), None);
    }

    #[test]
    fn beta_quantile_matches_closed_forms_and_inverts_the_cdf() {
        // Beta(1, n + 1) and Beta(n + 1, 1): the posteriors of 0/n and n/n.
        for n in [0.0_f64, 10.0, 1000.0] {
            for p in [0.025, 0.5, 0.975_f64] {
                let root = 1.0 / (n + 1.0);
                let none = 1.0 - (1.0 - p).powf(root);
                check(beta_quantile(p, 1.0, n + 1.0), none, 1e-12);
                check(beta_quantile(p, n + 1.0, 1.0), p.powf(root), 1e-12);
            }
        }
        for (a, b) in [(4.0, 2.0), (82.0, 183.0), (0.5, 0.5), (801.0, 201.0)] {
            for p in [0.001, 0.025, 0.3, 0.5, 0.975, 0.999] {
                let x = beta_quantile(p, a, b).unwrap();
                check(beta_cdf(x, a, b), p, 1e-9);
            }
        }
    }

    #[test]
    fn beta_quantile_is_exact_at_the_ends_and_monotone() {
        assert_eq!(beta_quantile(0.0, 3.0, 5.0), Some(0.0));
        assert_eq!(beta_quantile(1.0, 3.0, 5.0), Some(1.0));
        assert_eq!(beta_quantile(1.5, 3.0, 5.0), None);
        assert_eq!(beta_quantile(0.5, 0.0, 5.0), None);
        let mut previous = 0.0;
        for step in 1..100 {
            let x = beta_quantile(f64::from(step) / 100.0, 3.0, 5.0).unwrap();
            assert!(x >= previous);
            previous = x;
        }
    }

    #[test]
    fn normal_cdf_matches_published_values() {
        check(normal_cdf(0.0), 0.5, 1e-15);
        check(normal_cdf(1.96), 0.9750021048517795, 1e-14);
        check(normal_cdf(-1.0), 0.15865525393145707, 1e-14);
        // A tail keeps its relative precision.
        let tail = normal_cdf(-5.0).map(|tail| tail / 2.866515718791939e-7);
        check(tail, 1.0, 1e-10);
        assert_eq!(normal_cdf(f64::INFINITY), Some(1.0));
        assert_eq!(normal_cdf(f64::NEG_INFINITY), Some(0.0));
        assert_eq!(normal_cdf(f64::NAN), None);
    }

    #[test]
    fn normal_quantile_inverts_the_cdf() {
        // The 97.5% point of the standard normal distribution.
        let z = 1.959_963_984_540_054;
        check(normal_quantile(0.975), z, 1e-12);
        check(normal_quantile(0.025), -z, 1e-12);
        check(normal_quantile(0.5), 0.0, 1e-15);
        for p in [1e-12, 1e-6, 0.01, 0.2, 0.7, 0.99] {
            let x = normal_quantile(p).unwrap();
            check(normal_cdf(x).map(|q| q / p), 1.0, 1e-9);
        }
        assert_eq!(normal_quantile(0.0), None);
        assert_eq!(normal_quantile(1.0), None);
        assert_eq!(normal_quantile(f64::NAN), None);
    }
}
