//! A seeded generator of random numbers, so that an analysis that draws
//! gives the same figures for the same records and seed on every machine.
//!
//! The algorithm is fixed and is part of the output's contract: changing it
//! changes the figures of every analysis that draws.
//!
//! ```text
//! seed (u64) ──SplitMix64, 4 outputs──► state of xoshiro256** (4 × u64)
//!                                            │ next_u64
//!                                            ▼
//! uniform  the upper 53 bits / 2^53, in [0, 1)
//! normal   Box–Muller: two uniforms, the cosine branch only
//! gamma    Marsaglia–Tsang (2000) for shape >= 1; below 1, a draw of
//!          shape + 1 times u^(1 / shape)
//! beta     x / (x + y) of two gamma draws, x first
//! index    rejection of the low zone of 2^64, then the remainder
//! ```
//!
//! SplitMix64 and xoshiro256** are those of Blackman and Vigna
//! (<https://prng.di.unimi.it/>); the tests pin their published outputs.
//! Integer arithmetic is wrapping and the floating point operations are
//! those of IEEE 754, so the sequence does not depend on the machine.
//!
//! Invariants:
//!
//! - the same seed gives the same sequence of draws;
//! - a draw never panics: a parameter outside a distribution's domain gives
//!   `None`.

/// The increment of SplitMix64.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// `2^-53`: the step between two uniform draws.
const STEP: f64 = 1.0 / 9_007_199_254_740_992.0;

/// The most rejections a gamma draw allows before it gives up. The
/// acceptance rate of Marsaglia–Tsang is above 95%, so this is never reached
/// in practice; it keeps every draw finite in time.
const MOST_TRIES: u32 = 10_000;

/// One step of SplitMix64: moves the state and gives one output.
fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GOLDEN);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A seeded generator: xoshiro256** seeded by SplitMix64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generator {
    state: [u64; 4],
}

impl Generator {
    /// The generator of a seed: the four words of its state are the first
    /// four outputs of SplitMix64 started at the seed. They are never all 0.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut mix = seed;
        let mut state = [0; 4];
        for word in &mut state {
            *word = split_mix(&mut mix);
        }
        Self { state }
    }

    /// The next 64 bits of xoshiro256**.
    pub fn next_u64(&mut self) -> u64 {
        let [s0, s1, s2, s3] = self.state;
        let result = s1.wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s1 << 17;
        let s2 = s2 ^ s0;
        let s3 = s3 ^ s1;
        let s1 = s1 ^ s2;
        let s0 = s0 ^ s3;
        let s2 = s2 ^ t;
        let s3 = s3.rotate_left(45);
        self.state = [s0, s1, s2, s3];
        result
    }

    /// A uniform draw in `[0, 1)`: the upper 53 bits of [`Generator::next_u64`]
    /// times `2^-53`.
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * STEP
    }

    /// A uniform draw in `(0, 1]`, for a logarithm.
    fn uniform_above_zero(&mut self) -> f64 {
        1.0 - self.uniform()
    }

    /// A standard normal draw by Box–Muller: `sqrt(-2 ln u1) cos(2π u2)`,
    /// with `u1` in `(0, 1]` drawn first. The sine branch is not kept, so
    /// every normal draw takes exactly two uniforms.
    pub fn normal(&mut self) -> f64 {
        let radius = (-2.0 * self.uniform_above_zero().ln()).sqrt();
        let angle = std::f64::consts::TAU * self.uniform();
        radius * angle.cos()
    }

    /// A draw of a gamma distribution of the shape and scale 1.
    ///
    /// Marsaglia and Tsang (2000), ACM Transactions on Mathematical Software
    /// 26(3): 363-372. Below shape 1 the draw is one of shape + 1 times
    /// `u^(1 / shape)`, as they give. `None` when the shape is not a finite
    /// number above 0.
    pub fn gamma(&mut self, shape: f64) -> Option<f64> {
        if !shape.is_finite() || shape <= 0.0 {
            return None;
        }
        if shape < 1.0 {
            let boosted = self.gamma(shape + 1.0)?;
            let factor = self.uniform_above_zero().powf(1.0 / shape);
            return Some(boosted * factor);
        }
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / (9.0 * d).sqrt();
        for _ in 0..MOST_TRIES {
            let x = self.normal();
            let v = 1.0 + c * x;
            if v <= 0.0 {
                continue;
            }
            let v = v * v * v;
            let u = self.uniform();
            let squared = x * x;
            if u < 1.0 - 0.0331 * squared * squared
                || u.ln() < 0.5 * squared + d * (1.0 - v + v.ln())
            {
                return Some(d * v);
            }
        }
        None
    }

    /// A draw of Beta(a, b): `x / (x + y)` with `x` of gamma(a), drawn
    /// first, and `y` of gamma(b). `None` when a parameter is not a finite
    /// number above 0, or both gamma draws are 0.
    pub fn beta(&mut self, a: f64, b: f64) -> Option<f64> {
        let x = self.gamma(a)?;
        let y = self.gamma(b)?;
        let sum = x + y;
        (sum > 0.0 && sum.is_finite()).then(|| x / sum)
    }

    /// A uniform index below `n`, without bias: a draw of 64 bits in the
    /// lowest `2^64 mod n` values is drawn again, and the remainder of the
    /// draw by `n` is the index. `None` when `n` is 0.
    pub fn index(&mut self, n: usize) -> Option<usize> {
        let n = u64::try_from(n).ok().filter(|n| *n > 0)?;
        let zone = n.wrapping_neg() % n;
        loop {
            let draw = self.next_u64();
            if draw >= zone {
                return usize::try_from(draw % n).ok();
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn split_mix_gives_its_published_outputs_from_seed_0() {
        let mut state = 0;
        let outputs: Vec<u64> = (0..4).map(|_| split_mix(&mut state)).collect();
        assert_eq!(
            outputs,
            [
                0xe220_a839_7b1d_cdaf_u64,
                0x6e78_9e6a_a1b9_65f4,
                0x06c4_5d18_8009_454f,
                0xf88b_b8a8_724c_81ec,
            ]
        );
    }

    #[test]
    fn xoshiro_gives_its_published_outputs_from_the_state_1_2_3_4() {
        let mut generator = Generator {
            state: [1, 2, 3, 4],
        };
        let outputs: Vec<u64> = (0..6).map(|_| generator.next_u64()).collect();
        assert_eq!(
            outputs,
            [
                11_520_u64,
                0,
                1_509_978_240,
                1_215_971_899_390_074_240,
                1_216_172_134_540_287_360,
                607_988_272_756_665_600,
            ]
        );
    }

    #[test]
    fn the_first_outputs_of_seed_0_are_fixed() {
        // The state is the four SplitMix64 outputs above; these follow from
        // the xoshiro256** step applied to it.
        let mut generator = Generator::new(0);
        let outputs: Vec<u64> = (0..4).map(|_| generator.next_u64()).collect();
        assert_eq!(
            outputs,
            [
                0x99ec_5f36_cb75_f2b4_u64,
                0xbf6e_1f78_4956_452a,
                0x1a5f_849d_4933_e6e0,
                0x6aa5_94f1_262d_2d2c,
            ]
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_draws_and_another_seed_others() {
        let draws = |seed| {
            let mut generator = Generator::new(seed);
            (0..20)
                .map(|_| generator.beta(2.0, 3.0).unwrap())
                .collect::<Vec<f64>>()
        };
        assert_eq!(draws(7), draws(7));
        assert_ne!(draws(7), draws(8));
    }

    fn mean_and_variance(values: &[f64]) -> (f64, f64) {
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
        (mean, variance)
    }

    #[test]
    fn the_draws_have_the_moments_of_their_distributions() {
        const N: usize = 100_000;
        let mut generator = Generator::new(42);
        let uniform: Vec<f64> = (0..N).map(|_| generator.uniform()).collect();
        assert!(uniform.iter().all(|u| (0.0..1.0).contains(u)));
        let (mean, variance) = mean_and_variance(&uniform);
        assert!((mean - 0.5).abs() < 0.005, "{mean}");
        assert!((variance - 1.0 / 12.0).abs() < 0.002, "{variance}");

        let normal: Vec<f64> = (0..N).map(|_| generator.normal()).collect();
        let (mean, variance) = mean_and_variance(&normal);
        assert!(mean.abs() < 0.02, "{mean}");
        assert!((variance - 1.0).abs() < 0.03, "{variance}");

        for shape in [0.3, 1.0, 2.5, 40.0] {
            let gamma: Vec<f64> = (0..N).map(|_| generator.gamma(shape).unwrap()).collect();
            let (mean, variance) = mean_and_variance(&gamma);
            assert!((mean / shape - 1.0).abs() < 0.03, "{shape}: {mean}");
            assert!((variance / shape - 1.0).abs() < 0.06, "{variance}");
        }

        let beta: Vec<f64> = (0..N).map(|_| generator.beta(2.0, 5.0).unwrap()).collect();
        let (mean, variance) = mean_and_variance(&beta);
        assert!((mean - 2.0 / 7.0).abs() < 0.005, "{mean}");
        // a b / ((a + b)^2 (a + b + 1)) = 10 / 392.
        assert!((variance - 10.0 / 392.0).abs() < 0.001, "{variance}");
    }

    #[test]
    fn an_index_is_below_n_and_spread_evenly() {
        let mut generator = Generator::new(3);
        let mut counts = [0_u32; 7];
        for _ in 0..70_000 {
            let index = generator.index(7).unwrap();
            *counts.get_mut(index).unwrap() += 1;
        }
        assert!(counts.iter().all(|count| (9_300..10_700).contains(count)));
        assert_eq!(generator.index(0), None);
        assert_eq!(generator.index(1), Some(0));
    }

    #[test]
    fn a_draw_refuses_parameters_outside_its_domain() {
        let mut generator = Generator::new(0);
        assert_eq!(generator.gamma(0.0), None);
        assert_eq!(generator.gamma(-1.0), None);
        assert_eq!(generator.gamma(f64::NAN), None);
        assert_eq!(generator.beta(1.0, 0.0), None);
    }
}
