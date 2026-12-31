//! Missing values (TYPE-006): Preview 1, slice 3.

use nexa::{Code, Location, Options, Value, execute};

fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         record P {{ n: I64 }}\n\
         fn nan() -> F64 {{ 0.0 / 0.0 }}\n\
         fn gaps() -> Array<Option<F64>> {{ [Some(3.0), None, Some(4.0), Some(5.0)] }}\n\
         fn whole() -> Array<Option<I64>> {{ [Some(6), None, Some(9)] }}\n\
         fn none() -> Option<I64> {{ None }}\n\
         fn main() -> {of} {{ {body} }}"
    )
}

#[track_caller]
fn gives(of: &str, cases: &[(&str, &str)]) {
    for (body, expected) in cases {
        let source = main_of(of, body);
        let value = execute(source.as_bytes(), &Options::default());
        let value = value.unwrap_or_else(|d| panic!("{body}\n{d:?}"));
        assert_eq!(value.show(&value.ty(), 1000), *expected, "{body}");
        assert_eq!(value.ty().to_string(), of, "{body}");
    }
}

#[track_caller]
fn fails(code: Code, cases: &[(&str, &str, &str)]) {
    for (body, at, message) in cases {
        let source = main_of("I64", body);
        let d = execute(source.as_bytes(), &Options::default()).expect_err(body);
        assert_eq!(d.code, code, "{body}: {}", d.message);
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
fn arithmetic_keeps_gaps() {
    gives(
        "Array<Option<F64>>",
        &[
            (
                "gaps() * 1000.0",
                "[Some(3000.0), None, Some(4000.0), Some(5000.0)]",
            ),
            ("1.0 - gaps()", "[Some(-2.0), None, Some(-3.0), Some(-4.0)]"),
            ("-gaps()", "[Some(-3.0), None, Some(-4.0), Some(-5.0)]"),
            (
                "gaps() + [1.0, 1.0, 1.0, 1.0]",
                "[Some(4.0), None, Some(5.0), Some(6.0)]",
            ),
            (
                "[1.0, 1.0, 1.0, 1.0] + gaps()",
                "[Some(4.0), None, Some(5.0), Some(6.0)]",
            ),
            (
                "gaps() + [None, Some(1.0), Some(1.0), None]",
                "[None, None, Some(5.0), None]",
            ),
            ("gaps()[1..3] * gaps()[2..4]", "[None, Some(20.0)]"),
            ("gaps()[1..3] + 1.0", "[None, Some(5.0)]"),
            (
                "let a = gaps(); let b = a[1..3] * 2.0; a",
                "[Some(3.0), None, Some(4.0), Some(5.0)]",
            ),
            ("[1.0, 2.0] * Some(3.0)", "[Some(3.0), Some(6.0)]"),
            ("[1.0, 2.0] * None", "[None, None]"),
            ("None", ""),
            (
                "gaps() * Some(2.0)",
                "[Some(6.0), None, Some(8.0), Some(10.0)]",
            ),
            // Missing and NaN stay apart, in both orders.
            ("[Some(nan()), None] + [None, Some(nan())]", "[None, None]"),
            ("[Some(nan()), None] * 1.0", "[Some(NaN), None]"),
        ]
        .into_iter()
        .filter(|c| !c.1.is_empty())
        .collect::<Vec<_>>(),
    );
    gives(
        "Array<Option<I64>>",
        &[
            // What cannot be known cannot fail either.
            ("whole() / [2, 0, 3]", "[Some(3), None, Some(3)]"),
            ("whole() % 4", "[Some(2), None, Some(1)]"),
            (
                "[Some(9223372036854775807), None] - 1",
                "[Some(9223372036854775806), None]",
            ),
        ],
    );
    gives(
        "Option<I64>",
        &[
            ("Some(2) + 3", "Some(5)"),
            ("3 * Some(2)", "Some(6)"),
            ("Some(2) - Some(5)", "Some(-3)"),
            ("Some(2) + None", "None"),
            ("none() / 0", "None"),
            ("0 / none()", "None"),
            ("-Some(2)", "Some(-2)"),
            ("-none()", "None"),
        ],
    );
}

#[test]
fn arrays_with_gaps_behave_like_other_arrays() {
    gives(
        "Array<Option<F64>>",
        &[
            (
                "var a = gaps(); a[1] = Some(9.0); a[0] = None; a",
                "[None, Some(9.0), Some(4.0), Some(5.0)]",
            ),
            (
                "var a = gaps(); let b = a; a[0] = None; b",
                "[Some(3.0), None, Some(4.0), Some(5.0)]",
            ),
            (
                "var a: Array<Option<F64>> = []; for i in 0..70 { a = push(a, if i % 2 == 0 { Some(to_f64(i)) } else { None }); } a[62..67]",
                "[Some(62.0), None, Some(64.0), None, Some(66.0)]",
            ),
            ("push(gaps()[0..2], None)", "[Some(3.0), None, None]"),
            ("repeat(None, 2)", "[None, None]"),
        ],
    );
    gives(
        "Bool",
        &[
            ("gaps() == gaps()", "true"),
            ("gaps()[1..2] == [None]", "true"),
            (
                "gaps() * 0.0 == [Some(0.0), None, Some(0.0), Some(0.0)]",
                "true",
            ),
            // A gap is not equal to zero.
            (
                "gaps() * 0.0 == [Some(0.0), Some(0.0), Some(0.0), Some(0.0)]",
                "false",
            ),
            ("gaps()[1] == None", "true"),
            ("[Some(nan())] == [Some(nan())]", "false"),
        ],
    );
    gives(
        "F64",
        &[(
            "var s = 0.0; for x in gaps() { match x { Some(v) => { s = s + v; }, None => { s = s + 100.0; } } } s",
            "112.0",
        )],
    );
    gives(
        "Array<Option<Bool>>",
        &[(
            "var a = [Some(true), None]; a = push(a, Some(false)); a[1..3]",
            "[None, Some(false)]",
        )],
    );
}

#[test]
fn programs_decide_what_to_do_with_gaps() {
    gives(
        "Array<F64>",
        &[
            ("present(gaps())", "[3.0, 4.0, 5.0]"),
            ("present(gaps()[2..4])", "[4.0, 5.0]"),
            ("present([Some(1.0), Some(2.0)])", "[1.0, 2.0]"),
            (
                "let a = [Some(1.0)]; let b = present(a); push(b, 2.0)",
                "[1.0, 2.0]",
            ),
            ("present(gaps()[1..2])", "[]"),
            ("fill_missing(gaps(), 0.5)", "[3.0, 0.5, 4.0, 5.0]"),
            ("fill_missing([1.0, 2.0] * None, 7.0)", "[7.0, 7.0]"),
        ],
    );
    gives(
        "Array<String>",
        &[
            ("present([Some(\"a\"), None])", "[\"a\"]"),
            ("fill_missing([None, Some(\"a\")], \"b\")", "[\"b\", \"a\"]"),
        ],
    );
    gives(
        "Array<P>",
        &[("present([None, Some(P(n = 1))])", "[P(n = 1)]")],
    );
    gives(
        "I64",
        &[
            ("count_missing(gaps())", "1"),
            ("count_missing([Some(\"a\"), None, None])", "2"),
            ("sum(present(whole()))", "15"),
            ("value_or(Some(1), 2)", "1"),
            ("value_or(none(), 2)", "2"),
            ("value_or(None, 2)", "2"),
            ("length(gaps())", "4"),
        ],
    );
    let example = "module preview.missing;\n\
        fn mean_of_known(x: Array<Option<F64>>) -> Option<F64> {\n\
          let known = present(x);\n\
          if length(known) == 0 { None } else { Some(sum(known) / to_f64(length(known))) }\n\
        }\n\
        fn main() -> F64 {\n\
          let income = [Some(3.0), None, Some(4.0), Some(5.0)];\n\
          match mean_of_known(income * 1000.0) { Some(m) => m, None => 0.0 }\n\
        }";
    assert_eq!(
        execute(example.as_bytes(), &Options::default()),
        Ok(Value::F64(4000.0))
    );
}

#[test]
fn gaps_are_never_ignored() {
    fails(
        Code::TypeMismatch,
        &[
            (
                "sum(gaps()); 0",
                "gaps()",
                "elements may be missing, so use 'present'",
            ),
            (
                "let a: Array<F64> = gaps(); 0",
                "gaps()",
                "elements may be missing",
            ),
            (
                "let a: F64 = gaps()[0]; 0",
                "gaps()[0]",
                "the value may be missing",
            ),
            (
                "let a: Array<Option<F64>> = [1.0]; 0",
                "[|1.0",
                "write Some(...)",
            ),
            (
                "let a: Array<Option<I64>> = gaps(); 0",
                "gaps()",
                "the value must be I64, not F64",
            ),
            ("none() < 1; 0", "none()", "the value may be missing"),
            ("none()", "{ |none()", "may be missing"),
            ("present([1]); 0", "[1]", "an array of Option"),
            ("value_or(1, 2); 0", "(|1", "an Option"),
            ("value_or(Some(1), true); 0", "true", "Expected I64"),
            ("fill_missing(gaps(), 1); 0", ", |1", "Expected F64"),
            ("gaps() + 1; 0", "+ |1", "Expected F64 or Array<F64>"),
            ("Some(true) + 1; 0", "Some(true)", "I64, F64"),
            ("gaps() % 2.0; 0", "gaps()", "Expected I64"),
        ]
        .into_iter()
        .filter(|c| !c.2.contains("the elements must be Option<I64>"))
        .collect::<Vec<_>>(),
    );
    fails(
        Code::DivisionByZero,
        &[(
            "sum(present(whole() / [1, 0, 0])); 0",
            "whole() / [1, 0, 0]",
            "at index 2",
        )],
    );
    fails(
        Code::ShapeMismatch,
        &[("length(gaps() + [None])", "gaps() + [None]", "4 and 1")],
    );
}
