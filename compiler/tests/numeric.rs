//! Numeric functions and linear algebra (M4). `tools/numeric_check.py` measures how
//! accurate they are.

use nexa::{Code, Location, Options, RunLimits, Stage, check, execute, execute_typed, parse};

fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         unit Meter;\n\
         currency USD;\n\
         fn m() -> Matrix<F64, 3, 2> {{ Matrix(columns = [[1.0, 1.0, 1.0], [1.0, 2.0, 4.0]]) }}\n\
         fn any(r: I64, c: I64) -> Matrix<F64> {{ Matrix(columns = repeat(repeat(1.0, r), c)) }}\n\
         fn square(n: I64) -> Matrix<F64> {{\n\
           var a = any(n, n);\n\
           for i in 0..n {{ a[i, i] = to_f64(n + 1); }}\n\
           a\n\
         }}\n\
         fn nan() -> F64 {{ 0.0 / 0.0 }}\n\
         fn main() -> {of} {{ {body} }}"
    )
}

#[track_caller]
fn gives(cases: &[(&str, &str, &str)]) {
    for (of, body, expected) in cases {
        let source = main_of(of, body);
        let result = execute_typed(source.as_bytes(), &Options::default());
        let (value, ty) = result.unwrap_or_else(|d| panic!("{body}\n{d:?}"));
        assert_eq!(value.show(&ty, 100), *expected, "{body}");
    }
}

#[track_caller]
fn fails(code: Code, stage: Stage, cases: &[(&str, &str, &str)]) {
    for (body, at, message) in cases {
        let source = main_of("I64", &format!("{body}; 0"));
        let d = execute(source.as_bytes(), &Options::default()).expect_err(body);
        assert_eq!((d.code, d.stage), (code, stage), "{body}: {}", d.message);
        let Location::Span(span) = d.location else {
            panic!("no span")
        };
        assert_eq!(&source[span.start..span.end], *at, "{body}");
        assert!(d.message.contains(message), "{body}: {}", d.message);
    }
}

#[test]
fn functions_work_on_numbers_and_arrays() {
    gives(&[
        ("F64", "sqrt(2.0)", "1.4142135623730951"),
        ("F64", "sqrt(-1.0)", "NaN"),
        ("F64", "log(0.0)", "-inf"),
        ("F64", "log(exp(1.0))", "1.0"),
        ("F64", "power(1.05, 10.0)", "1.628894626777442"),
        ("Array<F64>", "log([1.0, exp(2.0)])", "[0.0, 2.0]"),
        (
            "Array<Option<F64>>",
            "sqrt([Some(4.0), None])",
            "[Some(2.0), None]",
        ),
        ("Option<F64>", "exp(Some(0.0))", "Some(1.0)"),
        ("Option<F64>", "exp(Some(0.0) + None)", "None"),
        (
            "Array<F64>",
            "power([1.0, 2.0, 3.0], 2.0)",
            "[1.0, 4.0, 9.0]",
        ),
        (
            "Matrix<F64, 3, 2>",
            "log(m() * 0.0 + 1.0)",
            "Matrix(columns = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]]) (3 x 2)",
        ),
        ("I64", "abs(-5)", "5"),
        ("Array<I64>", "abs([-5, 5])", "[5, 5]"),
        (
            "Array<Option<I64>>",
            "abs([Some(-5), None])",
            "[Some(5), None]",
        ),
        ("F64", "abs(-0.0)", "0.0"),
        // A tie goes to the even number.
        (
            "Array<F64>",
            "round([0.5, 1.5, 2.5, -0.5, -1.4])",
            "[0.0, 2.0, 2.0, -0.0, -1.0]",
        ),
        ("Array<F64>", "floor([1.5, -1.5])", "[1.0, -2.0]"),
        ("Array<F64>", "ceiling([1.5, -1.5])", "[2.0, -1.0]"),
        ("Bool", "is_nan(nan()) and not is_nan(1.0)", "true"),
        // Units stay where the function keeps the size of a number.
        ("Quantity<F64, Meter>", "abs(Meter(-2.0))", "2.0 Meter"),
        ("Currency<USD>", "round(USD(2.6))", "3.0 USD"),
        (
            "Array<I64>",
            "let a = [-1, 2]; let b = abs(a); a",
            "[-1, 2]",
        ),
    ]);
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("log(Meter(2.0))", "Meter(2.0)", "divide by the unit first"),
            ("sqrt(2)", "2", "Expected F64, found I64"),
            ("power(2.0, 2)", "2", "Expected F64"),
            ("abs(true)", "true", "I64, F64"),
            ("is_nan([1.0])", "[1.0]", "a single F64"),
            ("round(1)", "1", "Expected F64"),
        ],
    );
    fails(
        Code::ArithmeticOverflow,
        Stage::Run,
        &[(
            "abs([1, -9223372036854775808])",
            "abs([1, -9223372036854775808])",
            "at index 1",
        )],
    );
}

#[test]
fn conversions_are_exact_or_errors() {
    gives(&[
        ("Array<F64>", "to_f64([1, 2])", "[1.0, 2.0]"),
        (
            "Array<Option<F64>>",
            "to_f64([Some(1), None])",
            "[Some(1.0), None]",
        ),
        ("Option<I64>", "to_i64(Some(3.0))", "Some(3)"),
        ("Array<I64>", "to_i64(round([2.7, -0.2]))", "[3, 0]"),
        (
            "I64",
            "to_i64(-9223372036854775808.0)",
            "-9223372036854775808",
        ),
        (
            "Array<Quantity<I64, Meter>>",
            "to_i64([2.0] * Meter(1.0))",
            "[2 Meter]",
        ),
        ("Array<F64>", "let e: Array<I64> = []; to_f64(e)", "[]"),
    ]);
    fails(
        Code::ValueOutOfRange,
        Stage::Run,
        &[
            ("to_i64(2.5)", "to_i64(2.5)", "2.5 is not a whole number"),
            ("to_i64(nan())", "to_i64(nan())", "NaN"),
            (
                "to_i64([1.0, 9223372036854775808.0])",
                "to_i64([1.0, 9223372036854775808.0])",
                "at index 1",
            ),
            (
                "to_f64([1, 9007199254740993])",
                "to_f64([1, 9007199254740993])",
                "at index 1",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("to_i64(1)", "1", "Expected F64"),
            ("to_i64(USD(1.0))", "USD(1.0)", "not an amount of money"),
            ("to_f64(1.0)", "1.0", "Expected I64"),
        ],
    );
}

#[test]
fn linear_algebra_solves_or_says_why_not() {
    gives(&[
        (
            "Matrix<F64, 2, 3>",
            "transpose(m())",
            "Matrix(columns = [[1.0, 1.0], [1.0, 2.0], [1.0, 4.0]]) (2 x 3)",
        ),
        (
            "Array<F64, 3>",
            "multiply(m(), [1.0, 2.0])",
            "[3.0, 5.0, 9.0]",
        ),
        // Exact data gives back the coefficients.
        (
            "Option<Array<F64>>",
            "match least_squares(m(), [3.0, 5.0, 9.0]) { Some(b) => Some(round(b * 1000000000.0) / 1000000000.0), None => None }",
            "Some([1.0, 2.0])",
        ),
        // One variable is a copy of another.
        (
            "Option<Array<F64>>",
            "least_squares(any(3, 2), [1.0, 2.0, 3.0])",
            "None",
        ),
        // More variables than observations.
        (
            "Option<Array<F64>>",
            "least_squares(any(1, 2), [1.0])",
            "None",
        ),
        (
            "Option<Array<F64>>",
            "least_squares(any(2, 1) * 0.0, [1.0, 2.0])",
            "None",
        ),
        (
            "Option<Array<F64>>",
            "least_squares(any(2, 1) * nan(), [1.0, 2.0])",
            "Some([NaN])",
        ),
        (
            "Option<Matrix<F64>>",
            "inverse(Matrix(columns = [[0.0, 4.0], [2.0, 0.0]]))",
            "Some(Matrix(columns = [[0.0, 0.5], [0.25, -0.0]]) (2 x 2))",
        ),
        ("Option<Matrix<F64>>", "inverse(any(2, 2))", "None"),
        (
            "Bool",
            "let a = square(20); match inverse(a) { Some(b) => { let e = multiply(a, b); abs(e[3, 3] - 1.0) < 0.0000000000001 and abs(e[3, 4]) < 0.0000000000001 }, None => false }",
            "true",
        ),
    ]);
    fails(
        Code::ShapeMismatch,
        Stage::TypeCheck,
        &[
            ("inverse(m())", "m()", "not one of size 3 x 2"),
            (
                "least_squares(m(), [1.0])",
                "[1.0]",
                "3 rows, and the array has the length 1",
            ),
            (
                "multiply(m(), [1.0])",
                "[1.0]",
                "2 columns, the second 1 rows",
            ),
        ],
    );
    fails(
        Code::ShapeMismatch,
        Stage::Run,
        &[
            ("inverse(any(2, 3))", "inverse(any(2, 3))", "2 x 3"),
            (
                "least_squares(any(2, 1), [1.0])",
                "least_squares(any(2, 1), [1.0])",
                "2 rows",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("transpose([1.0])", "[1.0]", "a matrix"),
            ("least_squares(m(), m())", "m()", "Expected Array<F64>"),
            (
                "multiply(m(), [Some(1.0)])",
                "[Some(1.0)]",
                "a matrix or an array of F64",
            ),
        ],
    );
}

#[test]
fn numeric_work_is_bounded() {
    for body in [
        "log(repeat(1.0, 600000)); 0",
        "inverse(square(100)); 0",
        "least_squares(any(1000, 20), repeat(1.0, 1000)); 0",
    ] {
        let options = Options {
            run_limits: RunLimits {
                max_loop_iterations: 800_000,
                ..RunLimits::default()
            },
            ..Options::default()
        };
        let source = main_of("I64", body);
        let d = execute(source.as_bytes(), &options).unwrap_err();
        assert_eq!(
            d.limit.expect("a limit").name,
            "max_loop_iterations",
            "{body}"
        );
    }
}

/// NUM-002 and IR-003: what the checker knows about numbers reaches the typed form.
#[test]
fn numeric_metadata_survives_lowering() {
    let source = main_of("Quantity<F64, Meter>", "Meter(1.0) + abs(Meter(-2.0))");
    let module = parse(source.as_bytes(), &Options::default()).unwrap();
    let json = check(&module).unwrap().to_json();
    assert!(json.contains("\"numeric_mode\":\"strict\""));
    let start = source.rfind("Meter(1.0) +").unwrap();
    let span = format!("\"span\":[{start},{}]", source.len() - 2);
    let sum = "\"kind\":\"Add\",\"id\":";
    let node = json.split(sum).find(|part| part.contains(&span));
    let node = node.expect("the sum keeps its place in the source");
    assert!(node.contains("\"type\":\"Quantity<F64, Meter>\""));
    assert!(json.contains("\"type\":\"Matrix<F64, 3, 2>\""));
}

/// NUM-004: every numeric function states its precision, evidence, and limitations.
#[test]
fn every_numeric_function_is_documented() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../NUMERIC_FUNCTIONS.json");
    let registry = std::fs::read_to_string(path).unwrap();
    let other = [
        "length",
        "push",
        "repeat",
        "present",
        "count_missing",
        "fill_missing",
        "value_or",
        "Date",
        "Matrix",
        "column",
        "row_count",
        "column_count",
        "is_nan",
        "transpose",
        "Probability",
        "ExchangeRate",
    ];
    for builtin in nexa::hir::Builtin::ALL {
        let entry = format!("\"name\": \"{}\"", builtin.name());
        let expected = usize::from(!other.contains(&builtin.name()));
        assert_eq!(registry.matches(&entry).count(), expected, "{entry}");
    }
}
