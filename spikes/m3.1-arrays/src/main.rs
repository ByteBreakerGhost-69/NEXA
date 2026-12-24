//! ADR-008 spike: how should NEXA store arrays, missing values, and matrices?
//!
//! Every comparison first checks that all candidates give the same answer, and then
//! reports the shortest of several runs. Run: cargo run --release

mod array;
mod matrix;
mod missing;

use std::hint::black_box;
use std::time::Instant;

/// Shortest time in ms over at least five runs and 0.3 seconds. Other programs can
/// only make a run longer, so the shortest one says most about the work itself.
/// Inputs and outputs are hidden from the optimizer.
pub fn time<T>(mut work: impl FnMut() -> T) -> f64 {
    let begin = Instant::now();
    let (mut best, mut runs) = (f64::INFINITY, 0);
    while runs < 5 || begin.elapsed().as_millis() < 300 {
        let start = Instant::now();
        black_box(work());
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        runs += 1;
    }
    best
}

/// SplitMix64, as numbers from 0 to 1.
pub struct Random(pub u64);

impl Random {
    pub fn number(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// An array element as the M2 interpreter stores any value.
#[derive(Clone)]
#[allow(dead_code)]
enum Boxed {
    Bool(bool),
    I64(i64),
    F64(f64),
    String(std::sync::Arc<str>),
}

fn element_storage() {
    let n = 1_000_000;
    let mut random = Random(1);
    let plain: Vec<f64> = (0..n).map(|_| random.number()).collect();
    let boxed: Vec<Boxed> = plain.iter().map(|x| Boxed::F64(*x)).collect();
    let number = |b: &Boxed| match b {
        Boxed::F64(x) => *x,
        _ => panic!("ill-typed"),
    };
    let doubled: Vec<f64> = plain.iter().map(|x| x * 2.0).collect();
    let doubled_boxed: Vec<Boxed> = boxed.iter().map(|b| Boxed::F64(number(b) * 2.0)).collect();
    assert!(doubled_boxed.iter().map(number).eq(doubled.iter().copied()));

    println!("1. Element storage, {n} F64 values");
    println!(
        "   {:<26}{:>12}{:>12}{:>12}",
        "", "bytes each", "sum ms", "times 2 ms"
    );
    println!(
        "   {:<26}{:>12}{:>12.2}{:>12.2}",
        "typed buffer",
        size_of::<f64>(),
        time(|| black_box(&plain).iter().sum::<f64>()),
        time(|| black_box(&plain)
            .iter()
            .map(|x| x * 2.0)
            .collect::<Vec<_>>())
    );
    println!(
        "   {:<26}{:>12}{:>12.2}{:>12.2}\n",
        "list of tagged values",
        size_of::<Boxed>(),
        time(|| black_box(&boxed).iter().map(number).sum::<f64>()),
        time(|| {
            let doubled = black_box(&boxed)
                .iter()
                .map(|b| Boxed::F64(number(b) * 2.0));
            doubled.collect::<Vec<_>>()
        })
    );
}

/// Rolling mean over a series: each window as a copy, or as a view of the series.
fn slices() {
    let n = 1_000_000;
    let mut random = Random(4);
    let series: Vec<f64> = (0..n).map(|_| random.number()).collect();
    let items: Vec<_> = series.iter().map(|x| Some(*x)).collect();
    let array = array::Array::new(&items);
    println!("4. Slices: mean of every window of a series with {n} values");
    println!("   {:<26}{:>12}{:>12}", "window", "copy ms", "slice ms");
    for window in [4, 20, 250] {
        let mean = |w: &[f64]| w.iter().sum::<f64>() / w.len() as f64;
        let copied = || -> f64 {
            let windows = black_box(&series).windows(window);
            windows.map(|w| mean(&black_box(w.to_vec()))).sum()
        };
        let viewed = || -> f64 {
            let starts = 0..=array.len() - window;
            let mean = |i| black_box(array.slice(i, i + window)).sum().0 / window as f64;
            starts.map(mean).sum()
        };
        assert_eq!(copied(), viewed());
        println!(
            "   {window:<26}{:>12.2}{:>12.2}",
            time(copied),
            time(viewed)
        );
    }
}

fn main() {
    println!("Shortest of several runs.\n");
    element_storage();
    missing::compare();
    matrix::compare();
    slices();
}
