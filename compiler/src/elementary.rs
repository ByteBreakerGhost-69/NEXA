//! `exp`, `log`, and `power`, computed with pairs of `F64` and rounded once at the
//! end. The standard library leaves these to the platform, whose results differ in
//! the last digit from system to system.

/// The unevaluated sum of two numbers, the second one tiny beside the first. Holds
/// about 32 decimal digits.
#[derive(Clone, Copy)]
struct Pair(f64, f64);

/// The exact sum of two numbers.
fn sum(a: f64, b: f64) -> Pair {
    let s = a + b;
    let part = s - a;
    Pair(s, (a - (s - part)) + (b - part))
}

/// The exact product of two numbers whose size is far from the limits of `F64`.
fn product(a: f64, b: f64) -> Pair {
    let split = |x: f64| {
        let t = 134_217_729.0 * x;
        let high = t - (t - x);
        (high, x - high)
    };
    let p = a * b;
    let ((a1, a2), (b1, b2)) = (split(a), split(b));
    Pair(p, ((a1 * b1 - p) + a1 * b2 + a2 * b1) + a2 * b2)
}

impl Pair {
    fn add(self, other: Pair) -> Pair {
        let Pair(high, low) = sum(self.0, other.0);
        let Pair(low, lowest) = {
            let rest = sum(self.1, other.1);
            Pair(low + rest.0, rest.1)
        };
        let Pair(high, low) = sum(high, low);
        sum(high, low + lowest)
    }

    fn multiply(self, other: Pair) -> Pair {
        let Pair(high, low) = product(self.0, other.0);
        sum(high, low + (self.0 * other.1 + self.1 * other.0))
    }

    fn divide(self, other: Pair) -> Pair {
        let first = self.0 / other.0;
        let rest = self.add(other.multiply(Pair(-first, 0.0)));
        let second = rest.0 / other.0;
        let rest = rest.add(other.multiply(Pair(-second, 0.0)));
        sum(first, second).add(Pair(rest.0 / other.0, 0.0))
    }
}

/// The natural logarithm of 2.
const LN_2: Pair = Pair(std::f64::consts::LN_2, 2.319_046_813_846_299_6e-17);

/// The logarithm of a positive, finite number.
fn log_pair(x: f64) -> Pair {
    // x = m * 2^k, with m between 0.7 and 1.42.
    let (scaled, shift) = match x < f64::MIN_POSITIVE {
        true => (x * 2.0_f64.powi(54), -54),
        false => (x, 0),
    };
    let bits = scaled.to_bits();
    let mut k = (bits >> 52) as i64 - 1023 + shift;
    let mut m = f64::from_bits(bits & ((1 << 52) - 1) | 1023 << 52);
    if m > std::f64::consts::SQRT_2 {
        m /= 2.0;
        k += 1;
    }
    // log m = 2 (s + s^3/3 + s^5/5 + ...) for s = (m - 1) / (m + 1).
    let s = Pair(m - 1.0, 0.0).divide(sum(m, 1.0));
    let square = s.multiply(s);
    let mut series = Pair(0.0, 0.0);
    for n in (0..25).rev() {
        let term = Pair(1.0, 0.0).divide(Pair(f64::from(2 * n + 1), 0.0));
        series = series.multiply(square).add(term);
    }
    let twice = s.multiply(series).multiply(Pair(2.0, 0.0));
    LN_2.multiply(Pair(k as f64, 0.0)).add(twice)
}

/// `e` to the power of a number of ordinary size.
fn exp_pair(x: Pair) -> f64 {
    if x.0 > 709.8 {
        return f64::INFINITY;
    }
    if x.0 < -745.2 {
        return 0.0;
    }
    // x = k log 2 + 64 r, with r below 0.006.
    let k = (x.0 / LN_2.0).round();
    let r = x.add(LN_2.multiply(Pair(-k, 0.0)));
    let r = Pair(r.0 / 64.0, r.1 / 64.0);
    let mut series = Pair(1.0, 0.0);
    for n in (1..=14).rev() {
        let term = r.divide(Pair(f64::from(n), 0.0));
        series = series.multiply(term).add(Pair(1.0, 0.0));
    }
    for _ in 0..6 {
        series = series.multiply(series);
    }
    // Two steps reach the smallest and largest numbers.
    let k = k as i32;
    let half = k / 2;
    (series.0 + series.1) * 2.0_f64.powi(half) * 2.0_f64.powi(k - half)
}

pub(crate) fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    exp_pair(Pair(x, 0.0))
}

/// The natural logarithm: NaN below zero, and minus infinity at zero.
pub(crate) fn log(x: f64) -> f64 {
    if x.is_nan() || x == f64::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    let result = log_pair(x);
    result.0 + result.1
}

/// `x` to the power `y`, with the special cases of IEEE 754 `pow`.
pub(crate) fn power(x: f64, y: f64) -> f64 {
    if y == 0.0 || x == 1.0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let whole = y.trunc() == y;
    let odd = whole && y.abs() < 9_007_199_254_740_992.0 && y % 2.0 != 0.0;
    let sign = if odd && x.is_sign_negative() {
        -1.0
    } else {
        1.0
    };
    let size = x.abs();
    if size == 1.0 && y.is_infinite() {
        return 1.0;
    }
    if size == 0.0 || size.is_infinite() || y.is_infinite() {
        let grows = (size > 1.0) == (y > 0.0);
        return sign * if grows { f64::INFINITY } else { 0.0 };
    }
    if x < 0.0 && !whole {
        return f64::NAN;
    }
    // Beyond this size, every power of a number other than 1 is infinite or zero.
    let y = y.clamp(-1e20, 1e20);
    sign * exp_pair(log_pair(size).multiply(Pair(y, 0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_special_results() {
        let (inf, nan) = (f64::INFINITY, f64::NAN);
        assert_eq!(
            (exp(0.0), exp(-inf), exp(inf), exp(1000.0)),
            (1.0, 0.0, inf, inf)
        );
        assert_eq!((exp(1.0), exp(-1000.0)), (std::f64::consts::E, 0.0));
        assert_eq!(
            (log(1.0), log(0.0), log(-0.0), log(inf)),
            (0.0, -inf, -inf, inf)
        );
        assert!(log(-1.0).is_nan() && log(nan).is_nan() && exp(nan).is_nan());
        assert_eq!(log(2.0), std::f64::consts::LN_2);
        assert_eq!(log(10.0), std::f64::consts::LN_10);
        for k in -1074..1024 {
            let x = 2.0_f64.powi(k / 2) * 2.0_f64.powi(k - k / 2);
            assert_eq!(power(2.0, f64::from(k)), x, "2^{k}");
        }
        for (x, y, expected) in [
            (3.0, 5.0, 243.0),
            (-3.0, 3.0, -27.0),
            (-2.0, 2.0, 4.0),
            (10.0, 22.0, 1e22),
            (4.0, 0.5, 2.0),
            (0.0, 3.0, 0.0),
            (0.0, -2.0, inf),
            (-0.0, -3.0, -inf),
            (-inf, 3.0, -inf),
            (inf, -1.0, 0.0),
            (-1.0, inf, 1.0),
            (0.5, inf, 0.0),
            (0.5, -inf, inf),
            (nan, 0.0, 1.0),
            (1.0, nan, 1.0),
            (1.0 + f64::EPSILON, 1e300, inf),
            (1.0 - f64::EPSILON, 1e300, 0.0),
        ] {
            assert_eq!(power(x, y), expected, "{x}^{y}");
        }
        assert!(power(-2.0, 0.5).is_nan() && power(2.0, nan).is_nan());
        assert!(power(-0.0, 3.0).is_sign_negative());
    }
}
