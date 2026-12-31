//! Records, enums, `Option`, `Result`, `match`, and `?`: Preview 1, slice 2.

use nexa::{Code, Diagnostic, Location, Options, RunLimits, Stage, Value, execute, format};

/// A module with types of each kind, around the body of `main`.
fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         record P {{ name: String, x: F64, all: Array<I64> }}\n\
         record Q {{ p: P, n: Option<I64> }}\n\
         enum E {{ A, B(I64), C(String, P) }}\n\
         fn p(n: I64) -> P {{ P(name = \"p\", x = 1.5, all = [n]) }}\n\
         fn half(n: I64) -> Result<I64, E> {{ if n % 2 == 0 {{ Ok(n / 2) }} else {{ Err(E.B(n)) }} }}\n\
         fn quarter(n: I64) -> Result<I64, E> {{ let h = half(n)?; half(h) }}\n\
         fn first(a: Array<I64>) -> Option<I64> {{ if length(a) == 0 {{ None }} else {{ Some(a[0]) }} }}\n\
         fn twice(a: Array<I64>) -> Option<I64> {{ Some(first(a)? * 2) }}\n\
         fn code(e: E) -> I64 {{ match e {{ A => 0, B(n) => n, C(_, p) => p.all[0] }} }}\n\
         fn main() -> {of} {{ {body} }}"
    )
}

fn json(value: &Value) -> String {
    value.to_json(&value.ty())
}

fn outcome(source: &str) -> Result<Value, Box<Diagnostic>> {
    execute(source.as_bytes(), &Options::default())
}

#[track_caller]
fn gives(of: &str, cases: &[(&str, &str)]) {
    for (body, expected) in cases {
        let value = outcome(&main_of(of, body)).unwrap_or_else(|d| panic!("{body}\n{d:?}"));
        assert_eq!(value.show(&value.ty(), 100), *expected, "{body}");
        assert_eq!(value.ty().to_string(), of, "{body}");
    }
}

/// The text before `|` in `at` only selects the place.
#[track_caller]
fn fails(code: Code, cases: &[(&str, &str)]) {
    for (body, at) in cases {
        fails_in(&main_of("I64", body), code, at);
    }
}

#[track_caller]
fn fails_in(source: &str, code: Code, at: &str) {
    let d = outcome(source).expect_err(source);
    assert_eq!(d.code, code, "{}\n{source}", d.message);
    let Location::Span(span) = d.location else {
        panic!("no span")
    };
    let (before, place) = at.split_once('|').unwrap_or(("", at));
    assert_eq!(&source[span.start..span.end], place, "{source}");
    assert!(source[..span.start].ends_with(before), "{source}");
}

#[test]
fn records_hold_named_values() {
    gives(
        "I64",
        &[
            ("p(3).all[0]", "3"),
            (
                "let a = p(3); if a.name == \"p\" and a.x > 1.0 { 1 } else { 2 }",
                "1",
            ),
        ],
    );
    gives(
        "P",
        &[
            ("p(1)", "P(name = \"p\", x = 1.5, all = [1])"),
            // Fields may come in any order, and are evaluated in the order written.
            (
                "var n = 0; P(all = [if true { n = 1; n } else { 0 }], x = 0.5, name = if n == 1 { \"later\" } else { \"earlier\" })",
                "P(name = \"later\", x = 0.5, all = [1])",
            ),
            (
                "var a = p(1); a.x = a.x * 2.0; a",
                "P(name = \"p\", x = 3.0, all = [1])",
            ),
            // The copy that a change makes has the other fields of the original.
            (
                "let a = p(1); var b = a; b.x = 9.0; if a.x < 2.0 { b } else { a }",
                "P(name = \"p\", x = 9.0, all = [1])",
            ),
            // Changing one record leaves the others alone.
            (
                "let a = p(1); var b = a; b.x = 9.0; a",
                "P(name = \"p\", x = 1.5, all = [1])",
            ),
            (
                "let a = p(1); var b = a; b.all = push(b.all, 2); a",
                "P(name = \"p\", x = 1.5, all = [1])",
            ),
            (
                "let a = p(1); var b = a; b.all = push(b.all, 2); b",
                "P(name = \"p\", x = 1.5, all = [1, 2])",
            ),
            (
                "let q = Q(n = None, p = p(4)); q.p",
                "P(name = \"p\", x = 1.5, all = [4])",
            ),
            (
                "var a = [p(1), p(2)]; a[0] = p(3); let b = a; a[0] = p(4); b[0]",
                "P(name = \"p\", x = 1.5, all = [3])",
            ),
        ],
    );
    gives(
        "Bool",
        &[
            ("p(1) == p(1)", "true"),
            ("p(1) == p(2)", "false"),
            ("p(1) != p(2)", "true"),
            (
                "let nan = 0.0 / 0.0; var a = p(1); a.x = nan; a == a",
                "false",
            ),
            ("[p(1)] == [p(1)]", "true"),
        ],
    );
}

#[test]
fn cases_are_matched() {
    gives(
        "I64",
        &[
            ("code(E.A) + code(E.B(5)) + code(E.C(\"\", p(7)))", "12"),
            ("match first([4]) { Some(n) => n, None => 0 }", "4"),
            ("match first([]) { Some(n) => n, None => 0 }", "0"),
            ("match E.B(2) { A => 1, _ => 3 }", "3"),
            ("match E.B(2) { _ => 3 }", "3"),
            // An arm has its own names, and an outer variable can change in it.
            (
                "var n = 1; match Some(5) { Some(n) => { n; } , None => { } } n",
                "1",
            ),
            (
                "var n = 1; match Some(5) { Some(k) => { n = k; }, None => { } } n",
                "5",
            ),
            (
                "for i in 0..3 { match Some(i) { Some(k) => { if k == 2 { return 20; } }, None => { } } } 0",
                "20",
            ),
            (
                "match Some(Some(1)) { Some(inner) => match inner { Some(n) => n, None => 2 }, None => 3 }",
                "1",
            ),
            // The value is evaluated once, before the arms.
            (
                "var a = [1]; match Some(a) { Some(b) => { a = push(a, 2); length(a) * 10 + length(b) }, None => 0 }",
                "21",
            ),
        ],
    );
    gives(
        "Bool",
        &[
            ("Some(1) == Some(1)", "true"),
            ("Some(1) == None", "false"),
            ("first([]) == None", "true"),
            ("E.B(1) == E.B(2)", "false"),
            ("E.A != E.B(0)", "true"),
        ],
    );
}

#[test]
fn failures_travel_as_values() {
    gives(
        "Result<I64, E>",
        &[
            ("quarter(12)", "Ok(3)"),
            ("quarter(6)", "Err(E.B(3))"),
            ("quarter(5)", "Err(E.B(5))"),
            ("let a = half(4)? + half(8)?; Ok(a)", "Ok(6)"),
            (
                "let a = [half(4)?, half(5)?, 1 / 0]; Ok(a[0])",
                "Err(E.B(5))",
            ),
        ],
    );
    gives(
        "Option<I64>",
        &[
            ("twice([4])", "Some(8)"),
            ("twice([])", "None"),
            ("None", "None"),
            ("if true { None } else { Some(1) }", "None"),
            ("return Some(1); None", "Some(1)"),
            ("var a = Some(1); a = None; a", "None"),
        ],
    );
    gives("Option<Option<I64>>", &[("Some(None)", "Some(None)")]);
    gives(
        "Array<Option<I64>>",
        &[
            ("[None, Some(2)]", "[None, Some(2)]"),
            ("push([Some(1)], None)", "[Some(1), None]"),
        ],
    );
    gives(
        "Q",
        &[(
            "Q(p = p(1), n = Some(2))",
            "Q(p = P(name = \"p\", x = 1.5, all = [1]), n = Some(2))",
        )],
    );
}

#[test]
fn values_have_a_json_form() {
    for (of, body, expected) in [
        (
            "Q",
            "Q(p = p(1), n = None)",
            "{\"type\":\"Q\",\"value\":{\"p\":{\"name\":\"p\",\"x\":\"1.5\",\"all\":[\"1\"]},\"n\":{\"case\":\"None\",\"values\":[]}}}",
        ),
        (
            "Result<I64, E>",
            "half(3)",
            "{\"type\":\"Result<I64, E>\",\"value\":{\"case\":\"Err\",\"values\":[{\"case\":\"B\",\"values\":[\"3\"]}]}}",
        ),
    ] {
        assert_eq!(json(&outcome(&main_of(of, body)).unwrap()), expected);
    }
}

#[test]
fn a_match_must_fit_its_type() {
    fails(
        Code::MatchCoverage,
        &[
            ("match E.A { A => 1 }", "match E.A { A => 1 }"),
            (
                "match Some(1) { Some(n) => n }",
                "match Some(1) { Some(n) => n }",
            ),
            ("match E.A { A => 1, A => 2, _ => 3 }", "1, |A"),
            ("match E.A { _ => 1, A => 2 }", "1, |A"),
            ("match Some(1) { Some(n) => n, None => 0, _ => 1 }", "_"),
        ],
    );
    fails(
        Code::UnknownName,
        &[
            ("match E.A { a => 1, _ => 2 }", "{ |a"),
            ("match E.A { Some(_) => 1, _ => 2 }", "Some"),
            ("match Some(1) { A => 1, _ => 2 }", "{ |A"),
            ("match Some(1) { Some(n) => 1, None => n }", "=> |n"),
        ],
    );
    fails(
        Code::TypeMismatch,
        &[
            ("match 1 { _ => 1 }", "match |1"),
            ("match E.A { B => 1, _ => 2 }", "{ |B"),
            ("match E.A { A(_) => 1, _ => 2 }", "A(_)"),
            ("match E.B(1) { B(a, b) => 1, _ => 2 }", "B(a, b)"),
            ("match E.A { A => 1, _ => true }", "true"),
            ("match E.A { A => 1, _ => { } }", "{ |}"),
            ("match E.A { _ => 1 } 2", "match E.A { _ => 1 }"),
        ],
    );
    fails(
        Code::DuplicateDeclaration,
        &[("match E.A { C(a, a) => 1, _ => 2 }", ", |a")],
    );
    fails(
        Code::ImmutableAssignment,
        &[(
            "match Some(1) { Some(a) => { a = 2; a }, None => 1 }",
            "{ |a",
        )],
    );
}

#[test]
fn records_and_cases_must_fit_their_types() {
    let whole = "P(name = \"\", x = 1.0)";
    fails(
        Code::TypeMismatch,
        &[
            (&format!("{whole}; 1"), whole),
            ("P(name = \"\", x = 1, all = []); 1", "x = |1"),
            ("P(1); 1", "{ |P"),
            ("E(1); 1", "{ |E"),
            ("P.x; 1", "{ |P"),
            ("E.B; 1", "E.B"),
            ("E.A(1); 1", "E.A(1)"),
            ("E.B(true); 1", "true"),
            ("p(1).x(2); 1", ".|x"),
            ("1.5.x; 1", "1.5"),
            ("first([])", "first([])"),
            ("first([]) + 1", "first([]) + 1"),
            ("let a: Option<I64> = 1; 1", "= |1"),
            ("let a: Option<F64> = Some(1); 1", "(|1"),
            ("let a: I64 = None; 1", "None"),
            ("Some(); 1", "Some()"),
            ("Some; 1", "Some"),
            ("None(1); 1", "None(1)"),
            ("p(1) < p(2); 1", "{ |p(1)"),
            ("half(1)?", "half(1)?"),
            ("first([1])?", "first([1])?"),
            ("1?", "{ |1"),
            ("var a = p(1); a.x = true; 1", "true"),
            ("var a = 1; a.x = 2; 1", "; |a"),
            ("half(n = 1); 1", "n"),
            ("let a: Option<Unit> = None; 1", "Unit"),
            ("let a: Option<I64, I64> = None; 1", "Option<I64, I64>"),
            ("let a: P<I64> = p(1); 1", "P<I64>"),
        ],
    );
    fails(
        Code::UnknownName,
        &[
            ("p(1).y; 1", ".|y"),
            ("E.D; 1", ".|D"),
            ("P(y = 1); 1", "(|y"),
            ("R(y = 1); 1", "{ |R"),
            ("let a: R = 1; 1", "R"),
            ("var a = p(1); a.y = 1; 1", ".|y"),
        ],
    );
    fails(
        Code::DuplicateDeclaration,
        &[("P(x = 1.0, x = 2.0); 1", ", |x")],
    );
    fails(
        Code::UndeterminedType,
        &[
            ("None; 1", "None"),
            ("Ok(1); 1", "Ok(1)"),
            ("let a = Err(1); 1", "Err(1)"),
        ],
    );
    fails(
        Code::ImmutableAssignment,
        &[("let a = p(1); a.x = 2.0; 1", "; |a")],
    );
    let mixed = "module t; fn f() -> Result<I64, String> { Err(\"\") } fn main() -> Result<I64, Bool> { Ok(f()?) }";
    fails_in(mixed, Code::TypeMismatch, "(|f()");
}

#[test]
fn definitions_are_checked() {
    let main = "fn main() -> I64 { 1 }";
    for (definitions, code, at) in [
        ("record R { r: R }", Code::TypeMismatch, ": |R"),
        (
            "record R { r: Array<Option<R>> }",
            Code::TypeMismatch,
            "<|R",
        ),
        (
            "record R { s: S } enum S { A(R) }",
            Code::TypeMismatch,
            "(|R",
        ),
        (
            "record R { a: I64, a: F64 }",
            Code::DuplicateDeclaration,
            ", |a",
        ),
        ("enum E { A, B, A }", Code::DuplicateDeclaration, "B, |A"),
        (
            "record R { a: I64 } enum R { A }",
            Code::DuplicateDeclaration,
            "enum |R",
        ),
        (
            "record main { a: I64 }",
            Code::DuplicateDeclaration,
            "fn |main",
        ),
        (
            "record Option { a: I64 }",
            Code::DuplicateDeclaration,
            "Option",
        ),
        ("record R { a: Unit }", Code::TypeMismatch, "Unit"),
        ("record R { a: S }", Code::UnknownName, "S"),
        ("fn f(r: R) -> I64 { 1 }", Code::UnknownName, "R"),
    ] {
        fails_in(&format!("module t; {definitions} {main}"), code, at);
    }
    // Later definitions can be used.
    let source =
        "module t; record R { s: S } record S { n: I64 } fn main() -> I64 { R(s = S(n = 5)).s.n }";
    assert_eq!(outcome(source), Ok(Value::I64(5)));
}

/// Types that use each other twice at every level would describe values of 2^60 parts.
#[test]
fn types_and_shared_values_stay_bounded() {
    let mut definitions = String::from("record R0 { n: I64 } ");
    for i in 1..60 {
        definitions += &format!("record R{i} {{ a: R{0}, b: R{0} }} ", i - 1);
    }
    let source = format!("module t; {definitions} fn main() -> I64 {{ 1 }}");
    let d = outcome(&source).unwrap_err();
    assert_eq!(
        (d.stage, d.limit.unwrap().name),
        (Stage::TypeCheck, "max_type_size")
    );

    let chain: String = (0..70)
        .map(|i| format!("record R{i} {{ a: R{} }} ", i + 1))
        .collect();
    let source = format!("module t; {chain} record R70 {{ n: I64 }} fn main() -> I64 {{ 1 }}");
    let d = outcome(&source).unwrap_err();
    assert_eq!(d.limit.unwrap().name, "max_type_depth");

    // Ten small arrays describe 10^10 numbers. Comparing or printing them must stop.
    let build = "let a = repeat(1, 100); let b = repeat(a, 100); let c = repeat(b, 100); let d = repeat(c, 100); let e = repeat(d, 100);";
    for (of, tail) in [
        ("Bool", "e == e"),
        ("Array<Array<Array<Array<Array<I64>>>>>", "e"),
    ] {
        let source = format!("module t; fn main() -> {of} {{ {build} {tail} }}");
        let options = Options {
            run_limits: RunLimits {
                max_loop_iterations: 1_000_000,
                ..RunLimits::default()
            },
            ..Options::default()
        };
        let d = execute(source.as_bytes(), &options).unwrap_err();
        assert_eq!(d.limit.unwrap().name, "max_loop_iterations", "{tail}");
    }
}

#[test]
fn records_count_toward_the_memory_limit() {
    let source = "module t; record R { a: I64, b: I64 } fn main() -> I64 { var all: Array<R> = []; for i in 0..100000 { all = push(all, R(a = i, b = i)); } length(all) }";
    assert_eq!(outcome(source), Ok(Value::I64(100_000)));
    let options = Options {
        run_limits: RunLimits {
            max_data_bytes: 10_000_000,
            ..RunLimits::default()
        },
        ..Options::default()
    };
    let d = execute(source.as_bytes(), &options).unwrap_err();
    assert_eq!(d.limit.unwrap().name, "max_data_bytes");
}

#[test]
fn definitions_and_matches_have_a_standard_layout() {
    for (messy, neat) in [
        (
            "record R{a:I64,b:Array<F64>}",
            "record R { a: I64, b: Array<F64> }\n",
        ),
        (
            "record R{a:I64,b:F64,}",
            "record R {\n  a: I64,\n  b: F64,\n}\n",
        ),
        ("enum E{A,B(I64,F64)}", "enum E { A, B(I64, F64) }\n"),
        (
            "enum E{\n// first\nA,\nB}",
            "enum E {\n  // first\n  A,\n  B\n}\n",
        ),
        (
            "fn f()->I64{match a.b ?{Some ( x )=>x ?.y,None=>{1},_=>P(a=1,b=- x)}}",
            "fn f() -> I64 {\n  match a.b? {\n    Some(x) => x?.y,\n    None => {\n      1\n    },\n    _ => P(a = 1, b = -x)\n  }\n}\n",
        ),
        (
            "fn f()->I64{let a=match b{A=>1,B=>2,};match a{_=>{}}a}",
            "fn f() -> I64 {\n  let a = match b {\n    A => 1,\n    B => 2,\n  };\n  match a {\n    _ => {},\n  }\n  a\n}\n",
        ),
    ] {
        let source = format!("module t; {messy}");
        let expected = format!("module t;\n\n{neat}").replace("_ => {},\n", "_ => {}\n");
        let once = format(source.as_bytes(), &Options::default())
            .unwrap_or_else(|d| panic!("{messy}: {d:?}"));
        assert_eq!(once, expected);
        assert_eq!(
            format(once.as_bytes(), &Options::default()).unwrap(),
            expected
        );
    }
}
