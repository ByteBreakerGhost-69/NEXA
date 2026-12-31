//! Type, name, and literal rules of PRD 04 section 4.1.

use nexa::hir::{Expr, ExprKind, Program, StatementKind, Type};
use nexa::{Code, Diagnostic, Location, Options, check, parse};

#[track_caller]
fn analyze(source: &str) -> Result<Program, Box<Diagnostic>> {
    match parse(source.as_bytes(), &Options::default()) {
        Ok(module) => check(&module),
        Err(d) => panic!("syntax error: {}\n{source}", d.message),
    }
}

#[track_caller]
fn accept(source: &str) -> Program {
    match analyze(source) {
        Ok(program) => program,
        Err(d) => panic!("{}\n{source}", d.message),
    }
}

/// Checks the code and the source text at the reported place. `at` may mark the
/// place as `before|place` when the text alone is ambiguous.
#[track_caller]
fn reject(source: &str, code: Code, at: &str) {
    let d = match analyze(source) {
        Err(d) => d,
        Ok(_) => panic!("accepted:\n{source}"),
    };
    let Location::Span(span) = d.location else {
        panic!("no span: {d:?}")
    };
    let (before, place) = at.split_once('|').unwrap_or(("", at));
    let found = (d.code, &source[span.start..span.end]);
    assert_eq!(found, (code, place), "{}\n{source}", d.message);
    assert!(
        source[..span.start].ends_with(before),
        "wrong place:\n{source}"
    );
}

/// A module with helpers of every type, around the body of an I64 function.
fn body(body: &str) -> String {
    format!(
        "module t;\n\
         fn unit() -> Unit {{ }}\n\
         fn real(r: F64) -> F64 {{ r }}\n\
         fn two(p: I64, q: Bool) -> I64 {{ p }}\n\
         fn f(a: I64, x: F64, b: Bool, s: String) -> I64 {{ {body} }}"
    )
}

#[track_caller]
fn rejects(code: Code, cases: &[(&str, &str)]) {
    for (text, at) in cases {
        reject(&body(text), code, at);
    }
}

#[track_caller]
fn tail(text: &str) -> Expr {
    let mut program = accept(&body(text));
    let last = program.functions.pop().unwrap();
    *last.body.tail.expect("a tail expression")
}

#[test]
fn well_typed_constructs_are_accepted() {
    for text in [
        "let c: I64 = a * 2 - -a % 3; c / 1",
        "let y = x * 2.0 / -x; if y >= 1.0 or not b { a } else { 0 }",
        "if s == \"q\" and b != true and x != 1.5 and a == 3 { 1 } else { 2 }",
        "for i in a..a + 2 { if b { return i; } else { }; unit(); real(1.0); } 0",
        "let u = unit(); two(two(1, b), x < 2.0)",
        "return a; a",
        "let n = if b { 1.0 } else { x }; let m: F64 = n; 7",
        "1; s; b; a",
    ] {
        accept(&body(text));
    }
    accept("module t; fn f() -> Unit { return; } fn g() -> Unit { f() }");
    accept(
        "module t; fn even(n: I64) -> Bool { if n == 0 { true } else { odd(n - 1) } } fn odd(n: I64) -> Bool { not even(n) }",
    );
    accept("module t;");
}

#[test]
fn type_mismatches_are_reported_where_they_occur() {
    let mismatch = Code::TypeMismatch;
    rejects(
        mismatch,
        &[
            // Operands: the first that does not fit.
            ("a + x", "+ |x"),
            ("real(x + a); 0", "+ |a"),
            ("b + a", "{ |b"),
            ("s + s", "{ |s"),
            ("x % x", "{ |x"),
            ("a % x", "% |x"),
            ("-b", "-|b"),
            ("two(1, not a)", "not |a"),
            ("two(1, a and b)", "(1, |a"),
            ("two(1, b or a)", "or |a"),
            ("two(1, a == x)", "== |x"),
            ("two(1, a == (x))", "(x)"),
            ("two(1, b < b)", "(1, |b"),
            ("two(1, s < s)", "(1, |s"),
            ("two(1, unit() == unit())", "unit()"),
            // Places that require a type.
            ("let y: F64 = a; a", "= |a"),
            ("let y: Bool = s; a", "= |s"),
            ("return b; a", "return |b"),
            ("return; a", "return;"),
            ("for i in b..a { } a", "in |b"),
            ("for i in a..s { } a", "..|s"),
            ("real(a); a", "real(|a"),
            ("b", "{ |b"),
            ("s", "{ |s"),
            ("a;", "; |}"),
            ("", "}"),
            ("return a;", "; |}"),
            // Calls and blocks.
            ("two(a)", "two(a)"),
            ("two(a, b, b)", "two(a, b, b)"),
            ("if a { 1 } else { 2 }", "if |a"),
            ("if b { 1 } else { b }", "else { |b"),
            ("if b { 1 } else { x }", "else { |x"),
            ("if b { 1 } else { }", "else { |}"),
            ("if b { } else { 1 }", "else { |1"),
            ("if b { return 1; } else { 2 }", "else { |2"),
            ("for i in 0..1 { i } a", "{ |i"),
            ("for i in 0 { } a", "in |0"),
            // An `if` without `else` is a statement and has no value.
            ("if b { 1 }", "{ |1"),
            ("if b { }", " |}"),
            ("if a { } a", "if |a"),
            ("if b { 1 } else { 2 } a", "if b { 1 } else { 2 }"),
        ],
    );
}

#[test]
fn f64_where_i64_is_required_is_its_own_error() {
    rejects(
        Code::LossyConversion,
        &[
            ("let c: I64 = x; a", "= |x"),
            ("return x; a", "return |x"),
            ("x", "{ |x"),
            ("two(x, b)", "two(|x"),
            ("for i in x..a { } a", "in |x"),
            ("for i in 0..1.5 { } a", "1.5"),
        ],
    );
}

#[test]
fn names_follow_the_scope_rules() {
    accept(&body(
        "let c = a; if b { let c = 1.0; let a = c; } else { }; for c in 0..c { let c = b; } c",
    ));
    accept("module t; fn f(f: I64) -> I64 { let g = f; g } fn g() -> I64 { f(1) }");
    rejects(
        Code::UnknownName,
        &[
            ("c", "c"),
            ("let c = c; a", "= |c"),
            ("c; let c = 1; a", "{ |c"),
            ("if b { let c = 1; } else { }; c", "; |c"),
            ("for i in 0..1 { } i", "} |i"),
            ("for i in 0..i { } a", "..|i"),
            ("g()", "g"),
            ("a()", "a"),
            ("two", "two"),
        ],
    );
    rejects(
        Code::DuplicateDeclaration,
        &[
            ("let c = 1; let c = 2; a", "1; let |c"),
            ("let a = 1; a", "let |a"),
            ("let c = 1; if b { } else { }; let c = b; a", "}; let |c"),
        ],
    );
    let repeated = "module t; fn f(a: I64, a: I64) -> I64 { a }";
    reject(repeated, Code::DuplicateDeclaration, "I64, |a");
    let d = analyze(repeated).unwrap_err();
    assert_eq!(&repeated[..d.related[0].0.start], "module t; fn f(");
}

#[test]
fn imports_cannot_be_resolved() {
    let source = "module t; use a.b.c as d; fn f() -> I64 { true }";
    reject(source, Code::UnknownName, "a.b.c");
}

#[test]
fn literals_must_fit_their_type() {
    assert_eq!(
        tail("9_223_372_036_854_775_807").kind,
        ExprKind::I64(i64::MAX)
    );
    assert_eq!(tail("-9223372036854775808").kind, ExprKind::I64(i64::MIN));
    assert_eq!(tail("0000000000000000000000001").kind, ExprKind::I64(1));
    assert!(matches!(tail("-1").kind, ExprKind::Negate(_)));
    let huge = "9".repeat(400);
    let huge_float = format!("{huge}.0");
    rejects(
        Code::LiteralOutOfRange,
        &[
            ("9223372036854775808", "9223372036854775808"),
            ("-(9223372036854775808)", "(9223372036854775808)"),
            ("0 - 9223372036854775808", "9223372036854775808"),
            ("-9223372036854775809", "9223372036854775809"),
            (&huge, &huge),
            (&format!("real({huge_float}); 0"), &huge_float),
        ],
    );
}

#[test]
fn literal_values_are_exact() {
    let first_argument = |text: &str| {
        let mut program = accept(&body(text));
        let mut last = program.functions.pop().unwrap();
        let StatementKind::Expression(value) = last.body.statements.remove(0).kind else {
            panic!("no expression statement")
        };
        value.kind
    };
    // 0.1 is the nearest F64, and 2^53 + 1 is a tie that rounds to even.
    assert_eq!(first_argument("0.1; 0"), ExprKind::F64(0.1));
    assert_eq!(
        first_argument("9007199254740993.0; 0"),
        ExprKind::F64(9007199254740992.0)
    );
    assert_eq!(first_argument("1_0.2_5; 0"), ExprKind::F64(10.25));
    let text = "\"a\\n\\t\\r\\\\\\\"é//\"; 0";
    assert_eq!(
        first_argument(text),
        ExprKind::String("a\n\t\r\\\"é//".into())
    );
}

#[test]
fn every_expression_has_the_right_type() {
    assert_eq!(tail("if b { a } else { 1 }").ty, Type::I64);
    let program = accept("module t; fn f() -> Bool { 1.5 * 2.0 <= 3.0 }");
    let tail = program.functions[0].body.tail.as_ref().unwrap();
    let ExprKind::Compare(_, product, _) = &tail.kind else {
        panic!("{tail:?}")
    };
    assert_eq!((&tail.ty, &product.ty), (&Type::Bool, &Type::F64));
}

#[test]
fn names_resolve_to_the_innermost_declaration() {
    let program = accept(&body("let c = 1; if b { let c = 2; c } else { c }"));
    let f = program.functions.last().unwrap();
    let names: Vec<_> = f.locals.iter().map(|l| &*l.name).collect();
    assert_eq!(names, ["a", "x", "b", "s", "c", "c"]);
    assert_eq!(f.parameter_count, 4);
    let ExprKind::If(_, then_block, else_block) = &f.body.tail.as_ref().unwrap().kind else {
        panic!()
    };
    let local = |tail: &Option<Box<Expr>>| match tail.as_ref().unwrap().kind {
        ExprKind::Local(read) => read.local.0,
        _ => panic!(),
    };
    assert_eq!((local(&then_block.tail), local(&else_block.tail)), (5, 4));
}

#[test]
fn errors_come_in_the_documented_order() {
    // A duplicate function wins over an import, and an import over a type error.
    let twice = "module t; use m; fn f() -> I64 { true } fn f() -> I64 { 1 }";
    let d = parse(twice.as_bytes(), &Options::default()).unwrap_err();
    assert_eq!(d.code, Code::DuplicateDeclaration);
    let import = "module t; fn f() -> I64 { true } use m;";
    reject(import, Code::UnknownName, "m");
    let first = "module t; fn f() -> I64 { true } fn g() -> I64 { h() }";
    reject(first, Code::TypeMismatch, "true");
}

/// Runs on a 1 MiB stack, the size of the main thread on Windows.
#[test]
fn the_default_limits_also_protect_the_checker() {
    let run = || {
        let deep = |n, open: &str, close: &str| format!("{}a{}", open.repeat(n), close.repeat(n));
        for text in [
            deep(62, "two(", ", b)"),
            deep(63, "if b { ", " } else { a }"),
            format!("a{}", " + a".repeat(255)),
            format!("{}{} a", "for i in 0..1 { ".repeat(62), " }".repeat(62)),
            format!("{}{} 0", "if b { ".repeat(62), " }".repeat(62)),
            deep(63, "[", "][0]"),
            deep(31, "match Some(", ") { Some(k) => k, _ => 0 }"),
            deep(31, "match Some(1) { Some(k) => ", ", _ => 0 }"),
            format!("[a]{}[0]", "[0..1]".repeat(253)),
            deep(36, "0 + 1 * -if true or b and 1 < 2 { ", " } else { a }"),
        ] {
            let program = accept(&body(&text));
            assert!(program.to_json().ends_with('}'));
        }
    };
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}
