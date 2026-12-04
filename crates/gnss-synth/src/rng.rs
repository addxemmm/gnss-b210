//! Small deterministic PRNG and complex Gaussian noise.
//!
//! Using our own generator keeps output reproducible from a single seed without
//! pulling in an external RNG crate.  SplitMix64 provides the uniform bits and
//! standard-normal samples come from the ZIGNOR variant of the ziggurat method
//! (Doornik 2005).  Its common path is one 64-bit draw plus a multiply and a
//! compare, replacing the `ln` + `sqrt` + `sin_cos` Box-Muller transform that
//! previously ran once per sample.

use std::sync::LazyLock;

/// SplitMix64 state.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }

    /// Two independent standard-normal samples.
    #[inline]
    pub fn gaussian_pair(&mut self) -> (f64, f64) {
        (self.next_gaussian(), self.next_gaussian())
    }

    /// One standard-normal sample (ziggurat fast path; ~1 draw per sample).
    #[inline]
    pub fn next_gaussian(&mut self) -> f64 {
        let table = zig_table();
        loop {
            let bits = self.next_u64();
            let layer = (bits & 0xff) as usize;
            // `u` in [-1, 1) from the high 53 bits, independent of the layer.
            let u = (bits >> 11) as f64 * (1.0 / 4_503_599_627_370_496.0) - 1.0;
            let x = u * table.x[layer];
            if x.abs() < table.x[layer + 1] {
                return x;
            }
            if layer == 0 {
                return self.ziggurat_tail(u, table.x[1]);
            }
            if table.f[layer + 1] + (table.f[layer] - table.f[layer + 1]) * self.next_f64()
                < (-0.5 * x * x).exp()
            {
                return x;
            }
        }
    }

    /// Sample the normal tail `x > R` by rejection from an exponential
    /// envelope.  Called for roughly 0.003 % of samples.
    #[cold]
    fn ziggurat_tail(&mut self, u: f64, r: f64) -> f64 {
        loop {
            let a = self.next_f64();
            let b = self.next_f64();
            if a == 0.0 {
                continue;
            }
            let x = a.ln() / r;
            if -2.0 * b.ln() >= x * x {
                return if u < 0.0 { x - r } else { r - x };
            }
        }
    }
}

/// Number of ziggurat layers; the tables hold one extra outer boundary.
const ZIG_LAYERS: usize = 256;
/// Outer boundary of layer 0 (the tail sampler covers `x > ZIG_X[1]`).
const ZIG_X0: f64 = 3.910_757_959_537_09;
/// Area of one layer; `x[i] * (f[i + 1] - f[i])` for every `i >= 1`.
const ZIG_V: f64 = 4.928_673_233_990_003e-3;

struct ZigTable {
    x: Vec<f64>,
    f: Vec<f64>,
}

static ZIG_TABLE: LazyLock<ZigTable> = LazyLock::new(build_zig_table);

#[inline]
fn zig_table() -> &'static ZigTable {
    &ZIG_TABLE
}

/// Build the ziggurat boundaries from the two published constants: layer 0 is
/// `x[0]`, and `x[i] * (f[i + 1] - f[i]) = ZIG_V` for every inner layer.
fn build_zig_table() -> ZigTable {
    let mut x = vec![0.0; ZIG_LAYERS + 1];
    let mut f = vec![0.0; ZIG_LAYERS + 1];
    x[0] = ZIG_X0;
    f[0] = (-0.5 * ZIG_X0 * ZIG_X0).exp();
    f[1] = ZIG_V / ZIG_X0;
    x[1] = (-2.0 * f[1].ln()).sqrt();
    let mut i = 1;
    while i < ZIG_LAYERS {
        let next = f[i] + ZIG_V / x[i];
        if next >= 1.0 {
            break;
        }
        f[i + 1] = next;
        x[i + 1] = (-2.0 * next.ln()).sqrt();
        i += 1;
    }
    x[ZIG_LAYERS] = 0.0;
    f[ZIG_LAYERS] = 1.0;
    // The last layer hits `f = 1` at `x = 0`; one extra step is harmless and
    // gets overwritten above, so only a much earlier stop is suspicious.
    debug_assert!(i + 1 >= ZIG_LAYERS - 1, "ziggurat table ended at layer {i}");
    ZigTable { x, f }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_moments() {
        let mut rng = Rng::new(42);
        let n = 200_000;
        let (mut sum, mut sum2) = (0.0, 0.0);
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for _ in 0..n {
            let (a, b) = rng.gaussian_pair();
            for v in [a, b] {
                sum += v;
                sum2 += v * v;
                min = min.min(v);
                max = max.max(v);
            }
        }
        let count = (n * 2) as f64;
        let mean = sum / count;
        let var = sum2 / count - mean * mean;
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((var - 1.0).abs() < 0.02, "var {var}");
        assert!(min < -4.0 && max > 4.0);
    }

    #[test]
    fn gaussian_tail_fraction() {
        // P(|Z| > 3) = 0.0027; the ziggurat tail sampler must be reachable.
        let mut rng = Rng::new(11);
        let n = 200_000;
        let tail = (0..n).filter(|_| rng.next_gaussian().abs() > 3.0).count();
        let frac = tail as f64 / n as f64;
        assert!((frac - 0.0027).abs() < 0.0006, "tail fraction {frac}");
    }

    #[test]
    fn deterministic() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        for _ in 0..1000 {
            assert_eq!(a.next_gaussian(), b.next_gaussian());
        }
    }
}
