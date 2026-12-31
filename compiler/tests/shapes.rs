//! Sizes in types and matrices (TYPE-005): Preview 1, slice 5.

use nexa::{Code, Location, Options, RunLimits, Stage, execute, execute_typed};

fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         fn some(n: I64) -> Array<F64> {{ repeat(1.0, n) }}\n\
         fn m() -> Matrix<F64, 3, 2> {{ Matrix(columns = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]) }}\n\
         fn any(r: I64, c: I64) -> Matrix<F64> {{ Matrix(columns = repeat(some(r), c)) }}\n\
         fn three(x: Array<F64, 3>) -> F64 {{ sum(x) }}\n\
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
        let (before, place) = at.split_once('|').unwrap_or(("", at));
        assert_eq!(&source[span.start..span.end], place, "{body}");
        assert!(source[..span.start].ends_with(before), "{body}");
        assert!(d.message.contains(message), "{body}: {}", d.message);
    }
}

#[test]
fn sizes_are_known_forgotten_and_checked() {
    gives(&[
        ("F64", "three([1.0, 2.0, 3.0])", "6.0"),
        ("F64", "three(some(3))", "3.0"),
        ("F64", "three(some(3) + [1.0, 2.0, 3.0])", "9.0"),
        ("Array<F64>", "let x: Array<F64> = [1.0]; x", "[1.0]"),
        // A `var` can change its length, unless its type states one.
        (
            "Array<F64>",
            "var x = [1.0]; x = [1.0, 2.0]; x",
            "[1.0, 2.0]",
        ),
        (
            "Array<F64, 2>",
            "var x: Array<F64, 2> = [1.0, 2.0]; x = [3.0, 4.0]; x",
            "[3.0, 4.0]",
        ),
        (
            "Array<F64>",
            "if true { [1.0] } else { [1.0, 2.0] }",
            "[1.0]",
        ),
        (
            "Array<F64>",
            "match Some(1) { Some(_) => [1.0], None => [1.0, 2.0] }",
            "[1.0]",
        ),
        (
            "Array<Array<F64>>",
            "[[1.0], [1.0, 2.0]]",
            "[[1.0], [1.0, 2.0]]",
        ),
        (
            "Array<Array<F64>>",
            "var a = [[1.0]]; a[0] = []; push(a, [2.0, 3.0])",
            "[[], [2.0, 3.0]]",
        ),
        (
            "Array<Array<F64>>",
            "push([[1.0]], [2.0, 3.0])",
            "[[1.0], [2.0, 3.0]]",
        ),
        (
            "Option<Array<F64>>",
            "let x = Some([1.0]); x",
            "Some([1.0])",
        ),
        ("Bool", "[1.0] == [1.0, 2.0]", "false"),
        ("F64", "three([1.0, 2.0, 3.0, 4.0][1..4])", "9.0"),
        ("F64", "three(repeat(2.0, 3))", "6.0"),
        ("Array<I64, 0>", "[]", "[]"),
        // The sizes of one value say nothing about the sizes of its neighbors.
        (
            "Array<Array<F64>>",
            "if false { [[1.0, 2.0]] } else { [some(3)] }",
            "[[1.0, 1.0, 1.0]]",
        ),
        (
            "Array<Array<F64>>",
            "match Some(1) { None => [[1.0, 2.0]], Some(_) => [some(1)] }",
            "[[1.0]]",
        ),
        ("Bool", "[[1.0, 2.0]] == [some(3)]", "false"),
        (
            "Array<Array<Array<F64>>>",
            "push([[[1.0]]], [some(2)])",
            "[[[1.0]], [[1.0, 1.0]]]",
        ),
        ("Array<F64>", "value_or(Some([1.0]), [1.0, 2.0])", "[1.0]"),
        (
            "Array<Array<F64>>",
            "value_or(Some([[1.0]]), [some(2)])",
            "[[1.0]]",
        ),
        (
            "Array<Array<F64>>",
            "fill_missing([None, Some([1.0])], some(2))",
            "[[1.0, 1.0], [1.0]]",
        ),
    ]);
    fails(
        Code::ShapeMismatch,
        Stage::TypeCheck,
        &[
            (
                "three([1.0, 2.0])",
                "[1.0, 2.0]",
                "the sizes 3 and 2 differ",
            ),
            (
                "[1.0, 2.0] + [1.0]",
                "+ |[1.0]",
                "The lengths of the arrays differ: 2 and 1",
            ),
            (
                "let x: Array<F64, 1> = [1.0, 2.0]",
                "= |[1.0, 2.0]",
                "sizes 1 and 2",
            ),
            (
                "var x: Array<F64, 1> = [1.0]; x = push(x, 2.0); x = [1.0, 2.0]",
                "= |[1.0, 2.0]",
                "sizes 1 and 2",
            ),
            ("three(some(9)[0..2])", "some(9)[0..2]", "sizes 3 and 2"),
            (
                "let x: Array<Array<F64, 2>> = [[1.0]]",
                "[|[1.0]",
                "sizes 2 and 1",
            ),
        ],
    );
    fails(
        Code::ShapeMismatch,
        Stage::Run,
        &[
            (
                "three(some(4))",
                "some(4)",
                "Expected Array<F64, 3>, found an array of length 4",
            ),
            ("let x: Array<F64, 2> = some(1)", "some(1)", "length 1"),
            (
                "var x: Array<F64, 1> = [1.0]; x = push(x, 2.0)",
                "push(x, 2.0)",
                "length 2",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            (
                "let a: Array<Array<F64>> = []; let x: Array<Array<F64, 2>> = a",
                "= |a",
                "known only when the program runs",
            ),
            (
                "let x: Array<F64, 1, 2> = []",
                "Array<F64, 1, 2>",
                "perhaps a length",
            ),
            ("let x: Array<F64, F64> = []", ", |F64", "whole number"),
            (
                "let x: Matrix<I64> = 1",
                "I64",
                "F64 and perhaps rows and columns",
            ),
            (
                "let x: Matrix<F64, 1, 2, 3> = 1",
                "Matrix<F64, 1, 2, 3>",
                "rows and columns",
            ),
        ],
    );
}

#[test]
fn matrices_are_built_and_read() {
    gives(&[
        (
            "Matrix<F64>",
            "m()",
            "Matrix(columns = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]) (3 x 2)",
        ),
        ("F64", "m()[2, 1]", "6.0"),
        ("F64", "let a = m(); a[0, 1] * 10.0 + a[1, 0]", "42.0"),
        ("Array<F64, 3>", "column(m(), 1)", "[4.0, 5.0, 6.0]"),
        ("I64", "row_count(m()) * 10 + column_count(m())", "32"),
        (
            "Matrix<F64>",
            "var a = m(); let b = a; a[0, 0] = 9.0; b",
            "Matrix(columns = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]) (3 x 2)",
        ),
        (
            "Matrix<F64>",
            "var a = m(); a[2, 1] = 9.0; a",
            "Matrix(columns = [[1.0, 2.0, 3.0], [4.0, 5.0, 9.0]]) (3 x 2)",
        ),
        // Changing a column leaves the matrix alone.
        (
            "F64",
            "let a = m(); var c = column(a, 0); c[0] = 9.0; a[0, 0]",
            "1.0",
        ),
        (
            "Matrix<F64, 0, 0>",
            "Matrix(columns = [])",
            "Matrix(columns = []) (0 x 0)",
        ),
        (
            "Matrix<F64, 0, 2>",
            "Matrix(columns = [[], []])",
            "Matrix(columns = [[], []]) (0 x 2)",
        ),
        (
            "Bool",
            "m() == m() and m() != any(3, 2) and any(2, 3) != any(3, 2)",
            "true",
        ),
        (
            "Array<Matrix<F64>>",
            "[any(1, 1), any(1, 2)]",
            "[Matrix(columns = [[1.0]]) (1 x 1), Matrix(columns = [[1.0], [1.0]]) (1 x 2)]",
        ),
        (
            "Array<F64>",
            "let x: Matrix<F64, 3, 2> = Matrix(columns = [[1.0, 1.0, 1.0], [2.0, 4.0, 9.0]]); let price = column(x, 1); price - sum(price) / to_f64(row_count(x))",
            "[-3.0, -1.0, 4.0]",
        ),
    ]);
    fails(
        Code::IndexOutOfRange,
        Stage::Run,
        &[
            (
                "m()[3, 0]",
                "[|3",
                "There is no row 3 in a matrix with 3 rows",
            ),
            ("m()[0, 2]", ", |2", "no column 2"),
            ("m()[-1, 0]", "-1", "no row -1"),
            ("var a = m(); a[0, 2] = 1.0", ", |2", "no column 2"),
            ("column(m(), 2)", ", |2", "no column 2"),
        ],
    );
    fails(
        Code::ShapeMismatch,
        Stage::TypeCheck,
        &[(
            "Matrix(columns = [[1.0, 2.0], [1.0]])",
            ", |[1.0]",
            "different lengths, 2 and 1",
        )],
    );
    fails(
        Code::ShapeMismatch,
        Stage::Run,
        &[
            (
                "Matrix(columns = [some(2), some(1)])",
                "Matrix(columns = [some(2), some(1)])",
                "Column 1 has the length 1",
            ),
            (
                "let x: Matrix<F64, 2, 2> = any(2, 3)",
                "any(2, 3)",
                "found a matrix of size 2 x 3",
            ),
        ],
    );
}

#[test]
fn matrix_arithmetic_checks_sizes() {
    gives(&[
        (
            "Matrix<F64>",
            "m() * 2.0 - m()",
            "Matrix(columns = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]) (3 x 2)",
        ),
        (
            "Matrix<F64>",
            "1.0 / any(1, 2)",
            "Matrix(columns = [[1.0], [1.0]]) (1 x 2)",
        ),
        (
            "Matrix<F64, 1, 1>",
            "-any(1, 1)",
            "Matrix(columns = [[-1.0]]) (1 x 1)",
        ),
        (
            "Matrix<F64>",
            "multiply(m(), Matrix(columns = [[1.0, 10.0]]))",
            "Matrix(columns = [[41.0, 52.0, 63.0]]) (3 x 1)",
        ),
        (
            "Matrix<F64, 2, 2>",
            "multiply(any(2, 3), m())",
            "Matrix(columns = [[6.0, 6.0], [15.0, 15.0]]) (2 x 2)",
        ),
        // With no inner index, every cell is an empty sum.
        (
            "Matrix<F64>",
            "multiply(Matrix(columns = [[], []]), any(2, 1))",
            "Matrix(columns = [[]]) (0 x 1)",
        ),
        (
            "F64",
            "let a = any(2, 2); let b = a + a; a[0, 0] + b[1, 1]",
            "3.0",
        ),
    ]);
    fails(
        Code::ShapeMismatch,
        Stage::TypeCheck,
        &[
            (
                "m() + Matrix(columns = [[1.0, 2.0, 3.0]])",
                "Matrix(columns = [[1.0, 2.0, 3.0]])",
                "numbers of columns differ: 2 and 1",
            ),
            (
                "multiply(m(), m())",
                ", |m()",
                "the first matrix has 2 columns, the second 3 rows",
            ),
            (
                "let x: Matrix<F64, 2, 2> = m()",
                "m()",
                "sizes 2 and 3 differ",
            ),
        ],
    );
    fails(
        Code::ShapeMismatch,
        Stage::Run,
        &[
            ("m() + any(3, 3)", "m() + any(3, 3)", "3 x 2 and 3 x 3"),
            (
                "multiply(m(), any(3, 1))",
                "multiply(m(), any(3, 1))",
                "2 columns, the second 3 rows",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("m() * m()", "* |m()", "'multiply(a, b)'"),
            (
                "m() + [1.0, 2.0, 3.0]",
                "[1.0, 2.0, 3.0]",
                "use 'column' or 'multiply'",
            ),
            (
                "m() + Some(1.0)",
                "Some(1.0)",
                "a plain F64 beside a matrix",
            ),
            ("m() * 2", "2", "Expected F64"),
            ("m() < m()", "{ |m()", "a number or a date"),
            ("sum(m())", "m()", "an array"),
            ("m()[0]", "m()", "an array"),
            ("[1.0][0, 0]", "[1.0]", "a matrix"),
            ("Matrix(columns = [1.0])", "1.0", "Expected Array<F64>"),
            ("Matrix([[1.0]])", "Matrix([[1.0]])", "built with a name"),
            (
                "Matrix(columns = [[Some(1.0)]])",
                "Some(1.0)",
                "may be missing",
            ),
        ],
    );
    fails(
        Code::UnknownName,
        Stage::NameResolution,
        &[("Matrix(rows = [[1.0]])", "rows", "Unknown field of Matrix")],
    );
}

#[test]
fn matrix_work_is_bounded() {
    for (body, limit) in [
        // One long column shared a thousand times would copy a gigabyte.
        (
            "let c = repeat(1.0, 100000); Matrix(columns = repeat(c, 1000)); 0",
            "max_loop_iterations",
        ),
        (
            "let a = any(300, 300); multiply(a, a); 0",
            "max_loop_iterations",
        ),
        (
            "let c = repeat(1.0, 100000); Matrix(columns = repeat(c, 20)); 0",
            "max_data_bytes",
        ),
    ] {
        let options = Options {
            run_limits: RunLimits {
                max_loop_iterations: 5_000_000,
                max_data_bytes: 10_000_000,
                ..RunLimits::default()
            },
            ..Options::default()
        };
        let source = main_of("I64", body);
        let d = execute(source.as_bytes(), &options).unwrap_err();
        assert_eq!(d.limit.expect("a limit").name, limit, "{body}");
    }
}

#[test]
fn matrices_have_a_json_form() {
    let source = main_of("Matrix<F64, 1, 2>", "Matrix(columns = [[1.0], [2.5]])");
    let (value, ty) = execute_typed(source.as_bytes(), &Options::default()).unwrap();
    assert_eq!(
        value.to_json(&ty),
        "{\"type\":\"Matrix<F64, 1, 2>\",\"value\":{\"row_count\":1,\"columns\":[[\"1.0\"],[\"2.5\"]]}}"
    );
}
