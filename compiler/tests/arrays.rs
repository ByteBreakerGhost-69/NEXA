//! Variables that change and arrays: PRD 02 to 04 for Preview 1, slice 1.

use nexa::{Code, Diagnostic, Location, Options, RunLimits, Stage, Value, execute, format};

fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         fn one() -> I64 {{ 1 }}\n\
         fn grow(a: Array<I64>) -> Array<I64> {{ push(a, 9) }}\n\
         fn first(a: Array<I64>, b: Array<I64>) -> I64 {{ a[0] }}\n\
         fn main() -> {of} {{ {body} }}"
    )
}

fn outcome(source: &str) -> Result<Value, Box<Diagnostic>> {
    execute(source.as_bytes(), &Options::default())
}

/// Runs a body and compares the value of its JSON form.
#[track_caller]
fn gives(of: &str, cases: &[(&str, &str)]) {
    for (body, expected) in cases {
        let value = outcome(&main_of(of, body)).unwrap_or_else(|d| panic!("{body}\n{d:?}"));
        let expected = format!("{{\"type\":\"{of}\",\"value\":{expected}}}");
        assert_eq!(
            value.to_json(&value.ty()).replace('"', ""),
            expected.replace('"', ""),
            "{body}"
        );
    }
}

/// The text before `|` in `at` only selects the place.
#[track_caller]
fn fails(code: Code, stage: Stage, cases: &[(&str, &str)]) {
    for (body, at) in cases {
        let source = main_of("I64", body);
        let d = outcome(&source).expect_err(body);
        assert_eq!((d.code, d.stage), (code, stage), "{body}: {}", d.message);
        let Location::Span(span) = d.location else {
            panic!("no span")
        };
        let (before, place) = at.split_once('|').unwrap_or(("", at));
        assert_eq!(&source[span.start..span.end], place, "{body}");
        assert!(source[..span.start].ends_with(before), "{body}");
    }
}

#[test]
fn variables_change_only_where_they_are() {
    gives(
        "I64",
        &[
            ("var n = 1; n = n + 1; n = n * 5; n", "10"),
            ("var s = 0; for i in 0..5 { s = s + i; } s", "10"),
            ("var s = 0; for x in [3, 4] { s = s * 10 + x; } s", "34"),
            (
                "var n = 1; if n == 1 { n = 2; } if n == 1 { n = 3; } n",
                "2",
            ),
            ("var n = 1; if false { n = 2; } else { n = 3; } n", "3"),
            // An inner variable of the same name is another variable.
            ("var n = 1; if true { var n = 5; n = 6; } n", "1"),
            // The bounds and the array of a loop are evaluated once.
            (
                "var n = 3; var k = 0; for i in 0..n { n = 9; k = k + 1; } k",
                "3",
            ),
            (
                "var a = [1, 2]; var k = 0; for x in a { a = push(a, x); k = k + 1; } k",
                "2",
            ),
            (
                "var a = [1, 2]; for x in a { a[1] = 7; if x == 7 { return 0; } } a[1]",
                "7",
            ),
            // Reads happen from left to right, also around an assignment.
            ("var n = 1; n + if true { n = 5; n } else { 0 } + n", "11"),
            (
                "var a = [1]; let b = [a[0], if true { a[0] = 5; a[0] } else { 0 }, a[0]]; b[0] * 100 + b[1] * 10 + b[2]",
                "155",
            ),
            (
                "var a = [1]; first(a, if true { a[0] = 5; a } else { a })",
                "1",
            ),
            ("var a = [1]; a[if true { a = [7, 8]; 0 } else { 0 }]", "1"),
            (
                "var a = [1, 1]; sum(a + if true { a[0] = 9; a } else { a })",
                "12",
            ),
            // The index of an assignment comes before its value.
            (
                "var i = 0; var a = [0, 0]; a[i] = if true { i = 1; 5 } else { 0 }; a[0]",
                "5",
            ),
            (
                "var a = [0, 0]; a[0] = if true { a = [1, 2]; 5 } else { 0 }; a[0] * 10 + a[1]",
                "52",
            ),
        ],
    );
}

#[test]
fn changing_an_array_never_changes_another() {
    gives(
        "Array<I64>",
        &[
            ("let a = [1, 2]; var b = a; b[0] = 9; a", "[1,2]"),
            ("let a = [1, 2]; var b = a; b[0] = 9; b", "[9,2]"),
            ("var a = [1, 2]; let b = a; a[0] = 9; b", "[1,2]"),
            (
                "let a = [1, 2]; let b = push(a, 3); let c = push(a, 4); a + (b + c)[0..2]",
                "[3,6]",
            ),
            ("let a = [1, 2]; let b = grow(a); a", "[1,2]"),
            (
                "let a = [1, 2, 3, 4]; var b = a[1..3]; b[0] = 9; a",
                "[1,2,3,4]",
            ),
            (
                "var a = [1, 2, 3, 4]; let b = a[1..3]; a[1] = 9; b",
                "[2,3]",
            ),
            (
                "let a = [1, 2, 3, 4]; let b = push(a[1..3], 9); a",
                "[1,2,3,4]",
            ),
            ("let a = [1, 2, 3, 4]; push(a[1..3], 9)", "[2,3,9]"),
            ("push([1, 2, 3, 4][1..3], 9)", "[2,3,9]"),
            ("let a = [1, 2]; let b = a * 2; a", "[1,2]"),
            ("let a = [1, 2]; let b = -a; a", "[1,2]"),
            (
                "let a = [1, 2]; for i in 0..3 { var b = a; b[0] = i; } a",
                "[1,2]",
            ),
            (
                "let rows = [[1], [2]]; var r = rows[0]; r[0] = 9; rows[0]",
                "[1]",
            ),
            (
                "let r = [1]; var rows = repeat(r, 2); rows[0] = [5]; rows[1]",
                "[1]",
            ),
        ],
    );
}

#[test]
fn arrays_are_built_indexed_and_cut() {
    gives(
        "Array<I64>",
        &[
            ("[]", "[]"),
            ("let a: Array<I64> = []; push(a, 1)", "[1]"),
            ("push([], 1)", "[1]"),
            ("if one() == 1 { [] } else { [1] }", "[]"),
            ("var a = [1]; a = []; a", "[]"),
            ("return []; [1]", "[]"),
            ("grow([])", "[9]"),
            ("let a = [1, 2, 3]; a[1..3]", "[2,3]"),
            ("let a = [1, 2, 3]; a[3..3]", "[]"),
            ("let a = [1, 2, 3]; a[1..3][1..2]", "[3]"),
            ("repeat(7, 3)", "[7,7,7]"),
            ("repeat(7, 0)", "[]"),
        ],
    );
    gives(
        "Array<Bool>",
        &[(
            "var a = [true, false]; a[1] = true; push(a, false)",
            "[true,true,false]",
        )],
    );
    gives(
        "Array<String>",
        &[(
            "var a = [\"x\", \"y\"]; a[0] = \"z\"; push(a[0..1], \"w\")",
            "[z,w]",
        )],
    );
    gives(
        "Array<Array<I64>>",
        &[
            ("[[], [1, 2]]", "[[],[1,2]]"),
            (
                "var a = [[1]]; a[0] = push(a[0], 2); push(a, [])",
                "[[1,2],[]]",
            ),
            ("repeat([], 2)", "[[],[]]"),
        ],
    );
    gives(
        "I64",
        &[
            ("length([1, 2, 3])", "3"),
            ("[[1, 2], [3]][1][0]", "3"),
            ("let a = [4, 5]; a[length(a) - 1]", "5"),
        ],
    );
}

#[test]
fn arithmetic_works_element_by_element() {
    gives(
        "Array<I64>",
        &[
            ("[1, 2] + [10, 20]", "[11,22]"),
            ("[10, 20] - [1, 2] * 3", "[7,14]"),
            ("[7, -7] / 2", "[3,-3]"),
            ("7 % [2, 4]", "[1,3]"),
            ("[-7, 7] % [2, -2]", "[-1,1]"),
            ("let a = [1, 2]; a + a", "[2,4]"),
            ("let a = [1, 2, 3]; a[1..3] - a[0..2]", "[1,1]"),
            ("-[1, -2]", "[-1,2]"),
            ("let e: Array<I64> = []; e + e", "[]"),
            ("let e: Array<I64> = []; e / 0", "[]"),
        ],
    );
    gives(
        "Array<F64>",
        &[
            ("1.0 / [2.0, 0.0]", "[0.5,inf]"),
            ("[1.0, 2.0] - 0.5", "[0.5,1.5]"),
            ("0.5 - [1.0, 2.0]", "[-0.5,-1.5]"),
            ("-[0.0]", "[-0.0]"),
        ],
    );
    gives(
        "F64",
        &[
            ("sum([0.1, 0.2, 0.3])", "0.6000000000000001"),
            // The order matters: from the right, the result would be 1.0.
            (
                "sum([1.0, 10000000000000000.0, -10000000000000000.0])",
                "0.0",
            ),
            ("let e: Array<F64> = []; sum(e)", "0.0"),
            ("sum([-0.0])", "0.0"),
            ("to_f64(9007199254740992)", "9007199254740992.0"),
            ("to_f64(-9223372036854775808)", "-9.223372036854776e18"),
        ],
    );
    gives(
        "I64",
        &[
            ("sum([1, 2, 3])", "6"),
            ("let e: Array<I64> = []; sum(e)", "0"),
        ],
    );
}

#[test]
fn arrays_are_equal_when_their_elements_are() {
    gives(
        "Bool",
        &[
            ("[1, 2] == [1, 2]", "true"),
            ("[1, 2] == [1, 3]", "false"),
            ("[1, 2] != [1]", "true"),
            ("let a = [0, 1, 2]; a[1..3] == [1, 2]", "true"),
            ("[[1], []] == [[1], []]", "true"),
            ("[1] == []", "false"),
            ("let a = [0.0 / 0.0]; a == a", "false"),
            ("[0.0] == [-0.0]", "true"),
            ("[\"a\"] == [\"a\"]", "true"),
        ],
    );
}

#[test]
fn a_function_of_the_module_replaces_a_built_in_one() {
    let source = "module t; fn sum(a: I64, b: I64) -> I64 { a + b } fn main() -> I64 { sum(1, 2) }";
    assert_eq!(outcome(source), Ok(Value::I64(3)));
}

#[test]
fn run_time_errors_name_the_place() {
    fails(
        Code::IndexOutOfRange,
        Stage::Run,
        &[
            ("let a = [1]; a[1]", "a[|1"),
            ("let a = [1]; a[-one()]", "-one()"),
            ("[1][5]", "[|5"),
            ("let e: Array<I64> = []; e[0]", "e[|0"),
            ("let a = [1, 2]; a[0..1][1]", "][|1"),
            ("var a = [1]; a[1] = 2; 0", "a[|1"),
            // The value is evaluated before the index is checked.
            (
                "var a = [1]; a[1] = if true { a = [1, 2]; 3 } else { 0 }; a[2]",
                "a[|2",
            ),
            ("let a = [1, 2]; length(a[1..3])", "a[1..3]"),
            ("let a = [1, 2]; length(a[2..1])", "a[2..1]"),
            ("let a = [1, 2]; length(a[-1..1])", "a[-1..1]"),
        ],
    );
    fails(
        Code::ShapeMismatch,
        Stage::Run,
        &[("sum([1, 2] + grow([1, 2]))", "[1, 2] + grow([1, 2])")],
    );
    fails(
        Code::ShapeMismatch,
        Stage::TypeCheck,
        &[("sum([1, 2] + [1])", "+ |[1]"), ("sum([1] - [])", "[]")],
    );
    fails(
        Code::ArithmeticOverflow,
        Stage::Run,
        &[
            (
                "sum([1, 9223372036854775807])",
                "sum([1, 9223372036854775807])",
            ),
            (
                "sum(-[0, -9223372036854775808])",
                "-[0, -9223372036854775808]",
            ),
            (
                "sum([1, 9223372036854775807] * 2)",
                "[1, 9223372036854775807] * 2",
            ),
        ],
    );
    fails(
        Code::DivisionByZero,
        Stage::Run,
        &[("sum([1, 2] / [1, 0])", "[1, 2] / [1, 0]")],
    );
    fails(
        Code::ValueOutOfRange,
        Stage::Run,
        &[
            ("to_f64(9007199254740993); 0", "to_f64(9007199254740993)"),
            (
                "to_f64(9223372036854775807); 0",
                "to_f64(9223372036854775807)",
            ),
            ("sum(repeat(1, -1))", "repeat(1, -1)"),
        ],
    );
    let message = |body| outcome(&main_of("I64", body)).unwrap_err().message;
    assert_eq!(
        message("sum([1, 2] / [1, 0])"),
        "Integer division by zero at index 1"
    );
    assert_eq!(
        message("[1, 2][7]"),
        "Index 7 is outside an array of length 2"
    );
    assert_eq!(
        message("sum(grow([1]) + [1])"),
        "The arrays have different lengths, 2 and 1"
    );
}

#[test]
fn wrong_types_are_rejected() {
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("[1.0, 2]; 0", ", |2"),
            ("[1, true][0]", "true"),
            ("let a: Array<F64> = [1]; 0", "[|1"),
            ("let a: Array<F64> = 1.0; 0", "= |1.0"),
            ("let a: Array<I64, I64> = []; 0", ", |I64"),
            ("let a: Array = []; 0", "Array"),
            ("let a: Array<Unit> = []; 0", "Unit"),
            ("let a: Array<3> = []; 0", "3"),
            ("let a: Array<F64 / F64> = []; 0", "F64 / F64"),
            ("[if true { }  else { }][0]", "if true { }  else { }"),
            ("1[0]", "{ |1"),
            ("[1][true]", "true"),
            ("[1][\"\"]", "\"\""),
            ("[1][0..true][0]", "true"),
            ("sum([1, 2] * 2.0)", "2.0"),
            ("sum([1, 2] + [1.0])", "[1.0]"),
            ("sum([true])", "[true]"),
            ("sum([[1]])", "[[1]]"),
            ("sum(1)", "(|1"),
            ("sum([1], [2])", "sum([1], [2])"),
            ("length(\"abc\")", "\"abc\""),
            ("[true] + [true]; 0", "{ |[true]"),
            ("[[1]] + [[1]]; 0", "{ |[[1]]"),
            ("[1.0] % [1.0]; 0", "{ |[1.0]"),
            ("[1] < [2]; 0", "{ |[1]"),
            ("[1] == 1; 0", "== |1"),
            ("push([1], true)[0]", "true"),
            ("push(1, 1); 0", "(|1"),
            ("repeat(1, 2.0); 0", "2.0"),
            ("[1] + true; 0", "true"),
            ("to_f64(1.0); 0", "1.0"),
            ("var a = [1]; a[0] = \"\"; 0", "\"\""),
            ("var a = 1; a[0] = 2; 0", "; |a"),
            ("var a = 1; a = true; 0", "true"),
            ("grow(1); 0", "(|1"),
        ],
    );
    fails(
        Code::LossyConversion,
        Stage::TypeCheck,
        &[
            ("[1, 2.0][0]", "2.0"),
            ("var a = [1]; a[0] = 2.0; 0", "2.0"),
            ("grow([1.0]); 0", "1.0"),
            ("var a = 1; a = 2.0; 0", "2.0"),
        ],
    );
    fails(
        Code::UndeterminedType,
        Stage::TypeCheck,
        &[
            ("let a = []; 0", "[]"),
            ("length([])", "[]"),
            ("[] == [1]; 0", "[]"),
            ("[[], []]; 0", "[|[]"),
            ("for x in [] { } 0", "[]"),
        ],
    );
    fails(
        Code::UnknownName,
        Stage::NameResolution,
        &[
            ("let a: Arrays<I64> = 1; 0", "Arrays"),
            ("a = 1; 0", "a"),
            ("a[0] = 1; 0", "a"),
        ],
    );
}

#[test]
fn only_var_variables_change() {
    fails(
        Code::ImmutableAssignment,
        Stage::TypeCheck,
        &[
            ("let n = 1; n = 2; n", "; |n"),
            ("let a = [1]; a[0] = 2; 0", "; |a"),
            ("for i in 0..2 { i = 5; } 0", "{ |i"),
            ("for x in [1] { x = 5; } 0", "{ |x"),
            ("var n = 1; if true { let n = 2; n = 3; } n", "2; |n"),
        ],
    );
    let source = "module t; fn f(a: I64) -> I64 { a = 1; a } fn main() -> I64 { f(1) }";
    let d = outcome(source).unwrap_err();
    assert_eq!(d.code, Code::ImmutableAssignment);
    let (declared, _) = d.related[0];
    assert_eq!(&source[declared.start..declared.end], "a");
    assert_eq!(declared.start, 15);
}

/// The memory limit counts what exists at the same time, not what ever existed.
#[test]
fn array_memory_is_released_and_bounded() {
    let limits = |bytes| Options {
        run_limits: RunLimits {
            max_data_bytes: bytes,
            ..RunLimits::default()
        },
        ..Options::default()
    };
    let steady = main_of(
        "I64",
        "var a = repeat(0, 1000); for i in 0..1000 { a = a + 1; a = push(a[1..1000], i); let b = a; } a[0]",
    );
    // Each round drops one element and adds 1 to the others: a[0] starts as the
    // value that round 0 added, and grows once in each of the 999 rounds after it.
    let value = execute(steady.as_bytes(), &limits(3 * 8 * 1100));
    assert_eq!(value, Ok(Value::I64(999)));
    for body in [
        "length(repeat(0, 9000000000000000000))",
        "var a = [0]; for i in 0..100 { a = a + 0; for x in a { a = push(a, x); } } 0",
        "var a = [[0]]; for i in 0..100000 { a = push(a, []); } 0",
        "length(repeat(true, 100000))",
    ] {
        let options = Options {
            run_limits: RunLimits {
                max_loop_iterations: u64::MAX,
                ..limits(100_000).run_limits
            },
            ..Options::default()
        };
        let d = execute(main_of("I64", body).as_bytes(), &options).expect_err(body);
        assert_eq!(d.limit.expect("a limit").name, "max_data_bytes", "{body}");
    }
}

#[test]
fn arrays_have_a_standard_layout() {
    for (messy, neat) in [
        (
            "let a:Array < Array<I64> >=[ [1,2] ,[ ] ] ;",
            "  let a: Array<Array<I64>> = [[1, 2], []];\n",
        ),
        (
            "var a : Array<F64>= [-1.0];",
            "  var a: Array<F64> = [-1.0];\n",
        ),
        (
            "a [ i+1 ]=- b [0 .. n-1 ] [ 0 ];",
            "  a[i + 1] = -b[0..n - 1][0];\n",
        ),
        ("[1] ; - [1][0];", "  [1];\n  -[1][0];\n"),
        // A trailing comma asks for several lines, and the source chooses the rows.
        (
            "f([1,2,\n3 ,4 , ]);",
            "  f([\n    1, 2,\n    3, 4,\n  ]);\n",
        ),
        ("let a = [1,\n2];", "  let a = [1, 2];\n"),
        (
            "let a = [ // first\n1, // one\n\n 2,\n// last\n];",
            "  let a = [ // first\n    1, // one\n\n    2,\n    // last\n  ];\n",
        ),
        (
            "if a{b=1;}for x in a{c;}if a{1}else{2}",
            "  if a {\n    b = 1;\n  }\n  for x in a {\n    c;\n  }\n  if a { 1 } else { 2 }\n",
        ),
        (
            "if a{}else{}\nlet b = 1;",
            "  if a {} else {}\n  let b = 1;\n",
        ),
        (
            "let a = if b { [1,] } else { [2] };",
            "  let a = if b {\n    [\n      1,\n    ]\n  } else {\n    [2]\n  };\n",
        ),
    ] {
        let expected = format!("module t;\n\nfn f() -> Unit {{\n{neat}}}\n");
        let source = format!("module t; fn f() -> Unit {{ {messy} }}");
        let once = format(source.as_bytes(), &Options::default()).expect(messy);
        assert_eq!(once, expected);
        let twice = format(once.as_bytes(), &Options::default()).expect(messy);
        assert_eq!(twice, expected);
    }
}
