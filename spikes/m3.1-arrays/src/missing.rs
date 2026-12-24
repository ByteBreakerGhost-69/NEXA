//! Three ways to mark missing F64 values, all of which must keep NaN apart.

use std::hint::black_box;

use crate::{Random, time};

/// R's method: one particular NaN means "missing".
const MARKER: u64 = 0x7ff0_0000_0000_07a2;

fn marker() -> f64 {
    f64::from_bits(MARKER)
}

/// Arithmetic may set the quiet bit, so only the low word is compared, as in R.
fn is_marker(x: f64) -> bool {
    x.is_nan() && x.to_bits() as u32 == MARKER as u32
}

/// A typed buffer and one bit per element, set when the value is present.
#[derive(Clone)]
pub struct Masked {
    values: Vec<f64>,
    present: Vec<u64>,
}

impl Masked {
    fn new(items: &[Option<f64>]) -> Self {
        let mut present = vec![0u64; items.len().div_ceil(64)];
        for (i, item) in items.iter().enumerate() {
            present[i / 64] |= u64::from(item.is_some()) << (i % 64);
        }
        // Missing places hold 0.0, so equal arrays have equal bytes.
        let values = items.iter().map(|x| x.unwrap_or(0.0)).collect();
        Masked { values, present }
    }

    fn items(&self) -> Vec<Option<f64>> {
        let present = |i: usize| self.present[i / 64] >> (i % 64) & 1 == 1;
        let items = self.values.iter().enumerate();
        items.map(|(i, x)| present(i).then_some(*x)).collect()
    }

    /// Sum and count of the present values, in order.
    fn sum(&self) -> (f64, usize) {
        let (mut sum, mut count) = (0.0, 0);
        for (values, &word) in self.values.chunks(64).zip(&self.present) {
            count += word.count_ones() as usize;
            if word.count_ones() as usize == values.len() {
                values.iter().for_each(|x| sum += x);
                continue;
            }
            let mut left = word;
            while left != 0 {
                sum += values[left.trailing_zeros() as usize];
                left &= left - 1;
            }
        }
        (sum, count)
    }

    /// Missing where either side is missing.
    fn add(&self, other: &Self) -> Self {
        let words = self.present.iter().zip(&other.present);
        let present: Vec<u64> = words.map(|(a, b)| a & b).collect();
        let pairs = self.values.iter().zip(&other.values);
        let mut values: Vec<f64> = pairs.map(|(a, b)| a + b).collect();
        // Clear what missing places now hold, only where there are any.
        for (values, &word) in values.chunks_mut(64).zip(&present) {
            if word.count_ones() as usize != values.len() {
                for (i, x) in values.iter_mut().enumerate() {
                    *x = if word >> i & 1 == 1 { *x } else { 0.0 };
                }
            }
        }
        Masked { values, present }
    }
}

fn option_sum(items: &[Option<f64>]) -> (f64, usize) {
    let present = items.iter().flatten();
    present.fold((0.0, 0), |(sum, count), x| (sum + x, count + 1))
}

/// A plain loop. The same with `map` and `collect` took about 30 times as long here,
/// which says something about that code and nothing about optional elements.
fn option_add(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(a.len());
    for (a, b) in a.iter().zip(b) {
        out.push(match (a, b) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        });
    }
    out
}

fn marked(items: &[Option<f64>]) -> Vec<f64> {
    items.iter().map(|x| x.unwrap_or(marker())).collect()
}

fn marked_sum(items: &[f64]) -> (f64, usize) {
    let present = items.iter().filter(|x| !is_marker(**x));
    present.fold((0.0, 0), |(sum, count), x| (sum + x, count + 1))
}

/// Checks both sides. Relying on NaN arithmetic instead is unsafe: see `nan_order`.
fn marked_add(a: &[f64], b: &[f64]) -> Vec<f64> {
    let add = |(a, b): (&f64, &f64)| match is_marker(*a) || is_marker(*b) {
        true => marker(),
        false => a + b,
    };
    a.iter().zip(b).map(add).collect()
}

fn unmarked(items: &[f64]) -> Vec<Option<f64>> {
    let item = |x: &f64| (!is_marker(*x)).then_some(*x);
    items.iter().map(item).collect()
}

/// Equality that treats every NaN as the same value.
fn same(a: &[Option<f64>], b: &[Option<f64>]) -> bool {
    let equal = |(a, b): (&Option<f64>, &Option<f64>)| match (a, b) {
        (Some(a), Some(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
        (None, None) => true,
        _ => false,
    };
    a.len() == b.len() && a.iter().zip(b).all(equal)
}

/// What the processor makes of "missing + NaN" when nothing checks for the marker.
fn nan_order() -> (bool, bool) {
    let (missing, nan) = (black_box(marker()), black_box(f64::NAN));
    (is_marker(missing + nan), is_marker(nan + missing))
}

pub fn compare() {
    let n = 1_000_000;
    println!("2. Missing values, {n} elements");
    println!(
        "   {:<26}{:>12}{:>9}{:>12}{:>12}",
        "", "bytes each", "missing", "sum ms", "add ms"
    );
    for percent in [0, 1, 30] {
        let mut random = Random(2 + percent);
        let mut items = || -> Vec<Option<f64>> {
            let mut item =
                || (random.number() >= percent as f64 / 100.0).then_some(random.number());
            (0..n).map(|_| item()).collect()
        };
        let (a, b) = (items(), items());
        let (ma, mb) = (Masked::new(&a), Masked::new(&b));
        let (sa, sb) = (marked(&a), marked(&b));

        let expected = option_add(&a, &b);
        assert!(same(&ma.add(&mb).items(), &expected));
        assert!(same(&unmarked(&marked_add(&sa, &sb)), &expected));
        assert_eq!(ma.sum(), option_sum(&a));
        assert_eq!(marked_sum(&sa), option_sum(&a));

        let row = |name: &str, bytes: f64, sum: f64, add: f64| {
            println!("   {name:<26}{bytes:>12.3}{percent:>8}%{sum:>12.2}{add:>12.2}");
        };
        row(
            "buffer and bitmap",
            8.125,
            time(|| black_box(&ma).sum()),
            time(|| black_box(&ma).add(black_box(&mb))),
        );
        row(
            "marker NaN, as in R",
            8.0,
            time(|| marked_sum(black_box(&sa))),
            time(|| marked_add(black_box(&sa), black_box(&sb))),
        );
        row(
            "optional elements",
            size_of::<Option<f64>>() as f64,
            time(|| option_sum(black_box(&a))),
            time(|| option_add(black_box(&a), black_box(&b))),
        );
    }
    let (left, right) = nan_order();
    let text = |missing| if missing { "missing" } else { "NaN" };
    println!("   Unchecked marker arithmetic on this processor:");
    println!(
        "   missing + NaN = {}, NaN + missing = {}\n",
        text(left),
        text(right)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAN: f64 = f64::NAN;

    #[test]
    fn missing_and_nan_stay_apart() {
        let a = [Some(1.0), None, Some(NAN), None, Some(-0.0)];
        let b = [Some(2.0), Some(NAN), Some(1.0), None, Some(-0.0)];
        let expected = [Some(3.0), None, Some(NAN), None, Some(-0.0)];
        assert!(same(
            &Masked::new(&a).add(&Masked::new(&b)).items(),
            &expected
        ));
        assert!(same(&option_add(&a, &b), &expected));
        let marked = marked_add(&marked(&a), &marked(&b));
        assert!(same(&unmarked(&marked), &expected));
    }

    #[test]
    fn a_computed_nan_is_not_missing() {
        let zero = black_box(0.0);
        assert!(!is_marker(zero / zero) && is_marker(marker()));
        let (sum, count) = Masked::new(&[Some(zero / zero), None]).sum();
        assert!(sum.is_nan() && count == 1);
    }

    #[test]
    fn lengths_around_a_word_work() {
        for n in [0, 1, 63, 64, 65, 128, 129] {
            for step in [1, 2, 7] {
                let item = |i: usize| i.is_multiple_of(step).then_some(i as f64);
                let items: Vec<_> = (0..n).map(item).collect();
                let masked = Masked::new(&items);
                assert!(same(&masked.items(), &items), "{n} {step}");
                assert_eq!(masked.sum(), option_sum(&items), "{n} {step}");
                let twice = masked.add(&masked);
                assert!(same(&twice.items(), &option_add(&items, &items)));
            }
        }
    }

    #[test]
    fn equal_results_have_equal_bytes() {
        // The hidden operand under a missing place must not show in the result.
        let sum = |hidden: f64| {
            let a = Masked::new(&[None, Some(1.0)]);
            let b = Masked::new(&[Some(hidden), Some(2.0)]);
            let sum = a.add(&b);
            sum.values.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
        };
        assert_eq!(sum(5.0), sum(NAN));
    }
}
