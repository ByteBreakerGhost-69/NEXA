//! M0.2 spike: compiles the same NEXA programs through Cranelift and LLVM, runs
//! them, and compares results, timings, and what survives of the metadata.
//!
//! Run from this directory: `cargo run --release`

mod clift;
mod llvm;
mod lower;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use nexa::{Options, line_column, parse};

const TARGET: &str = "x86_64-pc-windows-gnu";

/// What a program must produce: a value as bits, or an error code over a source text.
enum Expected {
    Bits(i64),
    Trap(i64, &'static str),
}
use Expected::{Bits, Trap};

fn truth(value: bool) -> Expected {
    Bits(i64::from(value))
}

const MINIMUM: &str = "fn min() -> I64 { -9223372036854775807 - 1 }\n";

/// Programs about the points where a backend could silently change NEXA semantics.
fn semantic_programs() -> Vec<(&'static str, String, Expected)> {
    let with_min = |main: &str| format!("module t;\n{MINIMUM}{main}");
    vec![
        (
            "minimum / -1 overflows",
            with_min("fn d(a: I64, b: I64) -> I64 { a / b }\nfn main() -> I64 { d(min(), -1) }"),
            Trap(lower::OVERFLOW, "a / b"),
        ),
        (
            "minimum % -1 is 0",
            with_min("fn r(a: I64, b: I64) -> I64 { a % b }\nfn main() -> I64 { r(min(), -1) }"),
            Bits(0),
        ),
        (
            "% by zero",
            with_min("fn r(a: I64, b: I64) -> I64 { a % b }\nfn main() -> I64 { r(5, 0) }"),
            Trap(lower::ZERO_DIVISOR, "a % b"),
        ),
        (
            "negating minimum overflows",
            with_min("fn main() -> I64 { -min() }"),
            Trap(lower::OVERFLOW, "-min()"),
        ),
        (
            "product overflow",
            with_min("fn main() -> I64 { min() * 2 }"),
            Trap(lower::OVERFLOW, "min() * 2"),
        ),
        (
            "unused overflow is still reported",
            "module t;\nfn main() -> I64 { let x = 9223372036854775807; x + 1; 7 }".into(),
            Trap(lower::OVERFLOW, "x + 1"),
        ),
        (
            "first error wins, left to right",
            "module t;\nfn z() -> I64 { 0 }\nfn main() -> I64 { 1 / z() + (9223372036854775807 + 1) }"
                .into(),
            Trap(lower::ZERO_DIVISOR, "1 / z()"),
        ),
        (
            "and, or stop early",
            "module t;\nfn bad() -> Bool { 1 / 0 == 1 }\n\
             fn main() -> Bool { (false and bad()) or (true or bad()) }"
                .into(),
            truth(true),
        ),
        (
            "NaN is not equal to itself",
            "module t;\nfn nan(z: F64) -> F64 { z / z }\n\
             fn main() -> Bool { let n = nan(0.0); n != n and not (n == n) and not (n < 1.0) }"
                .into(),
            truth(true),
        ),
        (
            "negative zero is kept",
            "module t;\nfn f(x: F64) -> F64 { -x }\nfn main() -> F64 { f(0.0) + -0.0 }".into(),
            Bits((-0.0f64).to_bits() as i64),
        ),
        (
            "float sums are not reordered",
            "module t;\nfn f(a: F64, b: F64) -> F64 { (a + b) - a }\n\
             fn main() -> F64 { f(10000000000000000.0, 1.0) }"
                .into(),
            // 1e16 + 1 rounds to 1e16. Reordering the sum would give 1.
            Bits(0.0f64.to_bits() as i64),
        ),
    ]
}

/// The F64 program below, in Rust. Each call needs the result of the one before, so
/// a backend cannot compute the answer in advance.
fn tree(depth: i64, x: f64) -> f64 {
    if depth > 0 {
        return tree(depth - 1, tree(depth - 1, x + 1.0));
    }
    (0..20).fold(x, |x, _| 0.5 * (x + 2.0 / x))
}

/// Programs that take measurable time.
fn heavy_programs() -> Vec<(&'static str, String, Expected)> {
    vec![
        (
            "calls: fib(35)",
            "module t;\nfn fib(n: I64) -> I64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\n\
             fn main() -> I64 { fib(35) }"
                .into(),
            Bits(9_227_465),
        ),
        (
            "checked integer loops",
            "module t;\nfn main() -> I64 {\n\
             for a in 1..1000 { for b in a..1000 { for c in b..1000 {\n\
             if a * a + b * b == c * c and a + b + c == 1000 { return a * b * c; } else { };\n\
             } } }\n0 }"
                .into(),
            Bits(31_875_000),
        ),
        (
            "F64 arithmetic",
            "module t;\nfn root(n: I64, x: F64) -> F64 { if n == 0 { x } else { root(n - 1, 0.5 * (x + 2.0 / x)) } }\n\
             fn tree(d: I64, x: F64) -> F64 { if d == 0 { root(20, x) } else { tree(d - 1, tree(d - 1, x + 1.0)) } }\n\
             fn main() -> F64 { tree(20, 1.0) }"
                .into(),
            Bits(tree(20, 1.0).to_bits() as i64),
        ),
    ]
}

/// Reads one scalar from a pretty-printed oracle. Not a JSON parser.
fn field<'t>(json: &'t str, key: &str) -> Option<&'t str> {
    let marker = format!("\"{key}\": ");
    let rest = &json[json.find(&marker)? + marker.len()..];
    Some(rest.lines().next()?.trim_end_matches(',').trim_matches('"'))
}

struct Tools {
    work: PathBuf,
    opt: PathBuf,
    llc: PathBuf,
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("the tool starts");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command:?}\n{text}");
    String::from_utf8(output.stdout).unwrap()
}

impl Tools {
    fn find() -> Self {
        let root = run(Command::new("rustc").args(["--print", "sysroot"]));
        let bin = Path::new(root.trim()).join(format!("lib/rustlib/{TARGET}/bin"));
        let work = PathBuf::from("target/spike");
        std::fs::create_dir_all(&work).unwrap();
        Tools {
            work,
            opt: bin.join("opt.exe"),
            llc: bin.join("llc.exe"),
        }
    }

    fn cranelift(&self, source: &str) -> (PathBuf, Duration, [usize; 2]) {
        let module = parse(source.as_bytes(), &Options::default()).expect("valid source");
        let functions = lower::functions(&module);
        let start = Instant::now();
        let output = clift::compile(&functions, TARGET);
        let time = start.elapsed();
        let path = self.work.join("cranelift.o");
        std::fs::write(&path, output.object).unwrap();
        (path, time, output.locations)
    }

    /// Returns the object, the time, and two pairs of counts before and after
    /// optimization: distinct source places, and instructions with `!nexa`.
    fn llvm(&self, source: &str, level: &str, export: bool) -> (PathBuf, Duration, [usize; 4]) {
        let module = parse(source.as_bytes(), &Options::default()).expect("valid source");
        let functions = lower::functions(&module);
        let [ir, optimized, object] =
            ["llvm.ll", "llvm.opt.ll", "llvm.o"].map(|n| self.work.join(n));
        let start = Instant::now();
        let text = llvm::emit(&functions, source.as_bytes(), TARGET, export);
        std::fs::write(&ir, &text).unwrap();
        run(Command::new(&self.opt)
            .args([level, "-S", "-o"])
            .args([&optimized, &ir]));
        run(Command::new(&self.llc)
            .args([level, "-filetype=obj", "-o"])
            .args([&object, &optimized]));
        let time = start.elapsed();
        let after = std::fs::read_to_string(&optimized).unwrap();
        let custom = |text: &str| text.lines().filter(|l| l.contains(", !nexa")).count();
        let places = |text: &str| {
            let lines = text.lines().filter_map(|l| l.split_once("!DILocation("));
            let places = lines.map(|(_, l)| l.split(", scope").next().unwrap().to_string());
            places.collect::<BTreeSet<_>>().len()
        };
        let kept = [places(&text), places(&after), custom(&text), custom(&after)];
        (object, time, kept)
    }

    fn execute(&self, object: &Path) -> String {
        let program = self.work.join("program.exe");
        run(Command::new("rustc")
            .args(["--edition=2024", "-O", "host/host.rs", "-o"])
            .arg(&program)
            .arg(format!("-Clink-arg={}", object.display())));
        run(&mut Command::new(&program))
    }
}

/// Compares a program's output with the expectation and returns its run time.
fn check(name: &str, backend: &str, source: &str, expected: &Expected, output: &str) -> Duration {
    let words: Vec<&str> = output.split_whitespace().collect();
    let number = |i: usize| words[i].parse::<i64>().unwrap();
    match expected {
        Bits(bits) => {
            assert_eq!(words[0], "value", "{name}, {backend}: {output}");
            assert_eq!(number(1), *bits, "{name}, {backend}");
            Duration::from_nanos(number(2) as u64)
        }
        Trap(code, text) => {
            assert_eq!(words[0], "trap", "{name}, {backend}: {output}");
            assert_eq!(number(1), *code, "{name}, {backend}");
            let found = &source[number(2) as usize..number(3) as usize];
            assert_eq!(found, *text, "{name}, {backend}");
            Duration::ZERO
        }
    }
}

/// Runs the MVP vectors that execute, and compares them with their sidecars.
fn check_corpus(tools: &Tools) -> usize {
    let root = Path::new("../..");
    let mut count = 0;
    for entry in std::fs::read_dir(root.join("test-vectors/expected")).unwrap() {
        let oracle = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let Some(result) = field(&oracle, "program_result") else {
            continue;
        };
        let id = field(&oracle, "vector_id").unwrap();
        let source = std::fs::read_to_string(root.join(field(&oracle, "input").unwrap())).unwrap();
        let objects = [
            tools.cranelift(&source).0,
            tools.llvm(&source, "-O2", false).0,
        ];
        for object in objects {
            let output = tools.execute(&object);
            let words: Vec<&str> = output.split_whitespace().collect();
            if result == "null" {
                let code = match field(&oracle, "expected_diagnostic_code").unwrap() {
                    "NEXA-ARITH-0001" => "1",
                    _ => "2",
                };
                assert_eq!(words[..2], ["trap", code], "{id}");
                let place = |i: usize| line_column(source.as_bytes(), words[i].parse().unwrap());
                let number = |key| field(&oracle, key).unwrap().parse::<usize>().unwrap();
                assert_eq!(place(2), (number("line"), number("column")), "{id}");
                assert_eq!(place(3), (number("end_line"), number("end_column")), "{id}");
            } else {
                let bits = if result == "true" { "1" } else { result };
                assert_eq!(words[..2], ["value", bits], "{id}");
            }
        }
        count += 1;
    }
    count
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn main() {
    let tools = Tools::find();
    println!(
        "MVP execution vectors matching on both backends: {}",
        check_corpus(&tools)
    );

    println!("\nSemantic edge cases, same result on Cranelift, LLVM -O0, and LLVM -O2:");
    for (name, source, expected) in semantic_programs() {
        let output = tools.execute(&tools.cranelift(&source).0);
        check(name, "Cranelift", &source, &expected, &output);
        for level in ["-O0", "-O2"] {
            let output = tools.execute(&tools.llvm(&source, level, false).0);
            check(name, level, &source, &expected, &output);
        }
        println!("  ok  {name}");
    }

    let (_, source, _) = &heavy_programs()[0];
    let same = |build: &dyn Fn() -> PathBuf| {
        let [first, second] = [(); 2].map(|()| std::fs::read(build()).unwrap());
        if first == second {
            "identical"
        } else {
            "different"
        }
    };
    println!("\nObject files of two builds of one source:");
    println!("  Cranelift: {}", same(&|| tools.cranelift(source).0));
    println!(
        "  LLVM -O2: {}",
        same(&|| tools.llvm(source, "-O2", false).0)
    );

    println!("\nRun time in ms, best of 3:");
    println!("  {:24}{:>10}{:>10}", "program", "Cranelift", "LLVM -O2");
    for (name, source, expected) in heavy_programs() {
        let output = tools.execute(&tools.cranelift(&source).0);
        let cranelift = check(name, "Cranelift", &source, &expected, &output);
        let output = tools.execute(&tools.llvm(&source, "-O2", false).0);
        let llvm = check(name, "LLVM", &source, &expected, &output);
        let (cranelift, llvm) = (milliseconds(cranelift), milliseconds(llvm));
        println!("  {name:24}{cranelift:>10.1}{llvm:>10.1}");
    }

    println!("\nCompile time in ms, source tree to object file, median of 5:");
    println!(
        "  {:>9}{:>11}{:>10}{:>10}",
        "functions", "Cranelift", "LLVM -O0", "LLVM -O2"
    );
    for copies in [1, 300, 3000] {
        // All functions are exported, as in a library, so none can be removed.
        let mut source = String::from("module t;\n");
        for i in 0..copies {
            source += &format!(
                "fn f{i}(a: I64, x: F64) -> I64 {{ for i in 0..a {{ if i * i > a + {i} {{ return i; }} else {{ }}; }} \
                 if x * 2.0 < 1.0 and a != 3 {{ a * {i} - a / 7 }} else {{ a % 5 + 1 }} }}\n"
            );
        }
        source += "fn main() -> I64 { 0 }";
        let median = |measure: &dyn Fn() -> Duration| {
            let mut times: Vec<_> = (0..5).map(|_| measure()).collect();
            times.sort();
            milliseconds(times[2])
        };
        let cranelift = median(&|| tools.cranelift(&source).1);
        let o0 = median(&|| tools.llvm(&source, "-O0", true).1);
        let o2 = median(&|| tools.llvm(&source, "-O2", true).1);
        println!("  {copies:>9}{cranelift:>11.1}{o0:>10.1}{o2:>10.1}");
        if copies == 300 {
            println!("\nDistinct source places kept on the 300-function program:");
            let [given, kept] = tools.cranelift(&source).2;
            println!("  Cranelift: {kept} of {given} reach machine code");
            let [given, kept, custom, custom_kept] = tools.llvm(&source, "-O2", true).2;
            println!("  LLVM: {kept} of {given} remain in the IR after -O2");
            println!(
                "  LLVM: {custom_kept} of {custom} instructions keep custom metadata after -O2\n"
            );
        }
    }
}
