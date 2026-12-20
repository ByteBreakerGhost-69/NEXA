//! Runs a compiled program. Prints `value BITS NANOSECONDS`, or `trap CODE START END`.

unsafe extern "C" {
    fn nexa_main() -> i64;
}

#[unsafe(no_mangle)]
extern "C" fn nexa_trap(code: i64, start: i64, end: i64) -> ! {
    println!("trap {code} {start} {end}");
    std::process::exit(0)
}

fn main() {
    // The best of three runs reduces noise from the rest of the system.
    let mut best = u128::MAX;
    let mut bits = 0;
    for _ in 0..3 {
        let start = std::time::Instant::now();
        bits = std::hint::black_box(unsafe { nexa_main() });
        best = best.min(start.elapsed().as_nanos());
    }
    println!("value {bits} {best}");
}
