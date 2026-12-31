//! Execution rules of PRD 03: order, arithmetic, limits, and outcomes.

use nexa::{Code, Diagnostic, Location, Options, RunLimits, Stage, Value, execute};

#[track_caller]
fn run(source: &str) -> Value {
    match execute(source.as_bytes(), &Options::default()) {
        Ok(value) => value,
        Err(d) => panic!("{}\n{source}", d.message),
    }
}

/// Runs an expression of a type, with helpers that hide constants from the checker.
fn module(of: &str, expression: &str) -> String {
    format!(
        "module t;\n\
         fn min() -> I64 {{ -9223372036854775808 }}\n\
         fn max() -> I64 {{ 9223372036854775807 }}\n\
         fn zero() -> I64 {{ 0 }}\n\
         fn zero_f() -> F64 {{ 0.0 }}\n\
         fn main() -> {of} {{ {expression} }}"
    )
}

#[track_caller]
fn fail_with(source: &str, run_limits: RunLimits) -> (Box<Diagnostic>, &str) {
    let options = Options {
        run_limits,
        ..Options::default()
    };
    let d = match execute(source.as_bytes(), &options) {
        Err(d) => d,
        Ok(value) => panic!("got {value:?}\n{source}"),
    };
    let Location::Span(span) = d.location else {
        panic!("no span: {d:?}")
    };
    let place = &source[span.start..span.end];
    (d, place)
}

#[track_caller]
fn assert_error(expression: &str, code: Code, at: &str) {
    let source = module("I64", expression);
    let (d, place) = fail_with(&source, RunLimits::default());
    assert_eq!(
        (d.code, d.stage, place),
        (code, Stage::Run, at),
        "{expression}"
    );
}

#[test]
fn integer_arithmetic_is_exact_or_an_error() {
    for (expression, expected) in [
        ("7 / 2", 3),
        ("-7 / 2", -3),
        ("7 / -2", -3),
        ("-7 / -2", 3),
        ("7 % 2", 1),
        ("-7 % 2", -1),
        ("7 % -2", 1),
        ("-7 % -2", -1),
        ("min() % -1", 0),
        ("min() / 1", i64::MIN),
        ("max() + 0 * 5 - 1 + 1", i64::MAX),
        ("min() + max()", -1),
        ("2 + 3 * 4 - 10 / 5", 12),
        ("-max() - 1", i64::MIN),
    ] {
        assert_eq!(
            run(&module("I64", expression)),
            Value::I64(expected),
            "{expression}"
        );
    }
    let overflow = Code::ArithmeticOverflow;
    for (expression, at) in [
        ("max() + 1", "max() + 1"),
        ("min() - 1", "min() - 1"),
        ("max() * 2", "max() * 2"),
        ("-min()", "-min()"),
        ("min() / -1", "min() / -1"),
        ("1 + (2 + max())", "(2 + max())"),
        ("max() + 1 - 1", "max() + 1"),
    ] {
        assert_error(expression, overflow, at);
    }
    assert_error("1 / zero()", Code::DivisionByZero, "1 / zero()");
    assert_error("min() % zero()", Code::DivisionByZero, "min() % zero()");
}

#[test]
fn f64_follows_ieee_754() {
    let huge = format!("1{}.0", "0".repeat(308));
    for expression in [
        "1.0 / zero_f() == 2.0 / zero_f()",
        "1.0 / -zero_f() < 0.0",
        "-zero_f() == 0.0",
        "0.1 + 0.2 != 0.3",
        "(10000000000000000.0 + 1.0) - 10000000000000000.0 == 0.0",
        "9007199254740993.0 == 9007199254740992.0",
        &format!("{huge} * 10.0 == 1.0 / zero_f()"),
        &format!("1.0 / {huge} / {huge} == 0.0"),
        "let n = zero_f() / zero_f(); n != n and not (n == n)",
        "let n = zero_f() / zero_f(); not (n < n or n <= n or n > n or n >= n)",
        "let n = zero_f() / zero_f(); n != 1.0 and not (1.0 >= n)",
    ] {
        assert_eq!(
            run(&module("Bool", expression)),
            Value::Bool(true),
            "{expression}"
        );
    }
    let Value::F64(zero) = run(&module("F64", "-zero_f() + -0.0")) else {
        panic!()
    };
    assert!(zero == 0.0 && zero.is_sign_negative());
}

#[test]
fn evaluation_goes_from_left_to_right_and_stops_at_the_first_error() {
    let overflow = Code::ArithmeticOverflow;
    let zero = Code::DivisionByZero;
    assert_error("1 / zero() + (max() + 1)", zero, "1 / zero()");
    assert_error("(max() + 1) + 1 / zero()", overflow, "(max() + 1)");
    assert_error(
        "let a = max() + 1; let b = 1 / zero(); 1",
        overflow,
        "max() + 1",
    );
    assert_error("for i in 1 / zero()..max() + 1 { } 1", zero, "1 / zero()");
    assert_error(
        "if 1 / zero() == 1 { max() + 1 } else { 2 }",
        zero,
        "1 / zero()",
    );
    assert_error("return max() + 1; 1 / zero()", overflow, "max() + 1");
    // Arguments come before the call and its body.
    let source = "module t; fn f(a: I64, b: I64) -> I64 { 1 / 0 } fn main() -> I64 { f(9223372036854775807 + 1, 2 % 0) }";
    let (d, place) = fail_with(source, RunLimits::default());
    assert_eq!((d.code, place), (overflow, "9223372036854775807 + 1"));
    // Discarded values are still computed.
    assert_error("max() + 1; 7", overflow, "max() + 1");
    assert_error("let unused = 1 / zero(); 7", zero, "1 / zero()");
}

#[test]
fn logic_and_branches_skip_what_they_do_not_need() {
    for expression in [
        "not (false and 1 / zero() == 1)",
        "true or 1 / zero() == 1",
        "if true { true } else { 1 / zero() == 1 }",
        "return true; 1 / zero() == 1",
    ] {
        assert_eq!(
            run(&module("Bool", expression)),
            Value::Bool(true),
            "{expression}"
        );
    }
}

#[test]
fn loops_bind_each_value_and_evaluate_bounds_once() {
    for (expression, expected) in [
        (
            "for i in 3..9 { if i * i > 20 { return i; } else { }; } 0",
            5,
        ),
        ("for i in 3..3 { return 1; } 0", 0),
        ("for i in 5..-5 { return 1; } 0", 0),
        ("for i in min()..0 { return i; } 0", i64::MIN),
        (
            "for i in max() - 1..max() { if i == max() - 1 { return 1; } else { }; } 0",
            1,
        ),
        (
            "for i in 0..3 { for j in i..3 { if i + j == 3 { return i * 10 + j; } else { }; } } 0",
            12,
        ),
        (
            "let i = 7; for i in 0..i { if i == 6 { return 60; } else { }; } i",
            60,
        ),
    ] {
        assert_eq!(
            run(&module("I64", expression)),
            Value::I64(expected),
            "{expression}"
        );
    }
}

#[test]
fn calls_have_their_own_variables() {
    let source = "module t;\n\
        fn fact(n: I64) -> I64 { let m = n; if n < 2 { 1 } else { let r = fact(n - 1); m * r } }\n\
        fn main() -> I64 { let m = 5; fact(20) / fact(18) + m }";
    assert_eq!(run(source), Value::I64(385));
    let mutual = "module t;\n\
        fn even(n: I64) -> Bool { if n == 0 { true } else { odd(n - 1) } }\n\
        fn odd(n: I64) -> Bool { if n == 0 { false } else { even(n - 1) } }\n\
        fn main() -> Bool { even(1001) }";
    assert_eq!(run(mutual), Value::Bool(false));
}

#[test]
fn values_of_every_type_can_be_returned() {
    assert_eq!(run("module t; fn main() -> Unit { }"), Value::Unit);
    let text = run("module t; fn main() -> String { let s = \"a\\n\"; s }");
    assert_eq!(text, Value::String("a\n".into()));
    let equal = "module t; fn main() -> Bool { \"\\t\" == \"\t\" and \"é\" != \"e\u{301}\" }";
    assert_eq!(run(equal), Value::Bool(true));
    for (value, json) in [
        (Value::Unit, "{\"type\":\"Unit\"}"),
        (Value::F64(-0.0), "{\"type\":\"F64\",\"value\":\"-0.0\"}"),
        (Value::F64(f64::NAN), "{\"type\":\"F64\",\"value\":\"NaN\"}"),
        (
            Value::I64(i64::MIN),
            "{\"type\":\"I64\",\"value\":\"-9223372036854775808\"}",
        ),
        (text, "{\"type\":\"String\",\"value\":\"a\\n\"}"),
    ] {
        assert_eq!(value.to_json(&value.ty()), json);
    }
}

#[test]
fn a_program_needs_a_main_without_parameters() {
    let d = execute(b"module t; fn f() -> I64 { 1 }", &Options::default()).unwrap_err();
    assert_eq!(d.code, Code::UnknownName);
    assert!(matches!(d.location, Location::Unavailable(_)));
    let source = "module t; fn main(a: I64) -> I64 { a }";
    let (d, place) = fail_with(source, RunLimits::default());
    assert_eq!((d.code, place), (Code::TypeMismatch, "main"));
}

#[test]
fn errors_of_earlier_stages_prevent_execution() {
    let d = execute(
        b"module t; fn main() -> I64 { 1 / 0 + true }",
        &Options::default(),
    );
    assert_eq!(d.unwrap_err().stage, Stage::TypeCheck);
}

#[test]
fn each_limit_allows_its_value_and_rejects_one_more() {
    let base = RunLimits::default();
    type Set = fn(&mut RunLimits, u64);
    let calls = "module t; fn f(n: I64) -> I64 { if n == 0 { 0 } else { f(n - 1) } } fn main() -> I64 { f(3); f(1) }";
    let loops = "module t; fn main() -> I64 { for i in 0..3 { for j in 0..2 { } } 0 }";
    // The elements of `repeat`, `+`, `sum`, `==`, and `-` count, and so does the loop.
    let work = "module t; fn main() -> I64 { let a = repeat(1, 3) + [1, 2, 3]; sum(a); a == a; for x in -a { } 0 }";
    // Two arrays of three elements exist at the same time. The loop's array takes the
    // place of `a`, which is not used again.
    let bytes = "module t; fn main() -> I64 { let a = [1, 2, 3]; let b = push([4, 5], 6); a[0]; for i in 0..9 { [1, 2]; } 0 }";
    let cases: [(&str, u64, Set, &str, &str); 7] = [
        (
            "max_loop_iterations",
            18,
            |l, v| l.max_loop_iterations = v,
            work,
            "for x in -a { }",
        ),
        (
            "max_data_bytes",
            2 * (64 + 24),
            |l, v| l.max_data_bytes = v,
            bytes,
            "push([4, 5], 6)",
        ),
        ("max_calls", 6, |l, v| l.max_calls = v, calls, "f(n - 1)"),
        (
            "max_call_depth",
            4,
            |l, v| l.max_call_depth = v,
            calls,
            "f(n - 1)",
        ),
        // Two for `main`, then a call, block, `if`, and block for each call of `f`.
        (
            "max_evaluation_depth",
            18,
            |l, v| l.max_evaluation_depth = v,
            calls,
            "n",
        ),
        (
            "max_variables",
            4,
            |l, v| l.max_variables = v,
            calls,
            "f(n - 1)",
        ),
        (
            "max_loop_iterations",
            9,
            |l, v| l.max_loop_iterations = v,
            loops,
            "for j in 0..2 { }",
        ),
    ];
    for (name, needed, set, source, at) in cases {
        let (mut enough, mut short) = (base, base);
        set(&mut enough, needed);
        set(&mut short, needed - 1);
        let options = Options {
            run_limits: enough,
            ..Options::default()
        };
        let result = execute(source.as_bytes(), &options);
        assert_eq!(result, Ok(Value::I64(0)), "{name}");
        let (d, place) = fail_with(source, short);
        let limit = d.limit.unwrap();
        assert_eq!((limit.name, limit.configured), (name, needed - 1));
        assert_eq!((d.code, place), (Code::ResourceLimit, at), "{name}");
    }
}

/// Endless recursion in the shapes that use the most stack per evaluation. An
/// overflow would end the whole test process.
#[test]
fn the_reserved_stack_is_large_enough() {
    for body in [
        "f()",
        "1 + f()",
        "-f()",
        "if f() == 1 { 1 } else { 2 }",
        "if true { f() } else { 0 }",
        "let a = f(); a",
        "return f(); 1",
        "f(); 1",
        "for i in 0..1 { return f(); } 0",
        "for i in 0..1 { for j in 0..1 { for k in 0..1 { f(); } } } 0",
        "for i in f()..1 { } 0",
        "g(1, f())",
        "if true and f() == 1 { 1 } else { 0 }",
        "if f() == 1 { } 0",
        "for i in [f()] { } 0",
        "for i in [0] { return f(); } 0",
        "[0][f()]",
        "[f()][0]",
        "length([0, 1][0..f()])",
        "var a = [0]; a[f()] = 1; 0",
        "sum(repeat(0, f()))",
        "sum([1] * f())",
        "R(a = f()).a",
        "match Some(f()) { Some(a) => a, None => 0 }",
        "match Some(1) { Some(a) => f(), None => 0 }",
        "var r = R(a = 1); r.a = f(); 0",
        "match o(f()) { Some(a) => a, None => 0 }",
        "sum(-[f()])",
        "if [1] == [f()] { 1 } else { 0 }",
    ] {
        let source = format!(
            "module t; record R {{ a: I64 }} fn o(a: I64) -> Option<I64> {{ Some(Some(a)? + 1) }} fn g(a: I64, b: I64) -> I64 {{ b }} fn f() -> I64 {{ {body} }} fn main() -> I64 {{ f() }}"
        );
        let limits = RunLimits {
            max_call_depth: u64::MAX,
            ..RunLimits::default()
        };
        let (d, _) = fail_with(&source, limits);
        assert_eq!(d.limit.unwrap().name, "max_evaluation_depth", "{body}");
        // Under the default limits, the same program ends at the call depth.
        let (d, _) = fail_with(&source, RunLimits::default());
        assert_eq!(d.limit.unwrap().name, "max_call_depth", "{body}");
    }
}

#[test]
fn an_impossible_stack_is_a_diagnostic() {
    let options = Options {
        run_limits: RunLimits {
            max_evaluation_depth: u64::MAX,
            ..RunLimits::default()
        },
        ..Options::default()
    };
    let d = execute(b"module t; fn main() -> I64 { 1 }", &options).unwrap_err();
    assert_eq!(
        (d.code, d.stage),
        (Code::ResourceLimit, Stage::Configuration)
    );
}

#[test]
fn running_twice_gives_the_same_outcome() {
    let source = module("F64", "1.0 / 3.0 + zero_f() / zero_f()");
    let json = || run(&source).to_json(&nexa::hir::Type::I64);
    assert_eq!(json(), json());
}

#[test]
fn another_thread_can_stop_a_run() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let stop = AtomicBool::new(false);
    let options = Options {
        cancel: Some(&stop),
        run_limits: RunLimits {
            max_loop_iterations: u64::MAX,
            ..RunLimits::default()
        },
        ..Options::default()
    };
    let source = b"module t; fn main() -> Unit { for i in 0..9223372036854775807 { } }";
    let d = std::thread::scope(|scope| {
        let run = scope.spawn(|| execute(source, &options));
        std::thread::sleep(std::time::Duration::from_millis(50));
        stop.store(true, Ordering::Relaxed);
        run.join().unwrap().unwrap_err()
    });
    assert_eq!((d.code, d.limit), (Code::ResourceLimit, None));
}

#[test]
fn the_host_can_choose_the_function_to_run() {
    let options = Options {
        entry: "other",
        ..Options::default()
    };
    let source = b"module t; fn main() -> I64 { 1 } fn other() -> I64 { 2 }";
    assert_eq!(execute(source, &options), Ok(Value::I64(2)));
}
