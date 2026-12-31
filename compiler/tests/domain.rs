//! Units, currencies, exchange rates, dates, and probabilities: Preview 1, slice 4
//! (TYPE-003, TYPE-004, TYPE-012).

use nexa::{Code, Location, Options, Stage, execute_typed, format};

fn main_of(of: &str, body: &str) -> String {
    format!(
        "module t;\n\
         unit Meter, Second, Kilogram;\n\
         currency USD, IDR;\n\
         record Loan {{ amount: Currency<USD>, risk: Probability }}\n\
         fn len(x: F64) -> Quantity<F64, Meter> {{ Meter(x) }}\n\
         fn rate(to: F64) -> ExchangeRate<USD, IDR> {{\n\
           ExchangeRate(from = USD(1.0), to = IDR(to), date = Date(2026, 12, 24), source = \"test\")\n\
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
        assert_eq!(ty.to_string(), *of, "{body}");
    }
}

#[track_caller]
fn fails(code: Code, stage: Stage, cases: &[(&str, &str, &str)]) {
    for (body, at, message) in cases {
        let source = main_of("I64", &format!("{body}; 0"));
        let d = execute_typed(source.as_bytes(), &Options::default()).expect_err(body);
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
fn units_follow_arithmetic() {
    gives(&[
        ("Quantity<F64, Meter>", "len(2.0) + Meter(1.5)", "3.5 Meter"),
        ("Quantity<I64, Meter>", "Meter(7) % Meter(4)", "3 Meter"),
        ("Quantity<F64, Meter>", "-len(2.0)", "-2.0 Meter"),
        ("Quantity<F64, Meter>", "3.0 * len(2.0) / 2.0", "3.0 Meter"),
        (
            "Quantity<F64, Meter / Second>",
            "len(6.0) / Second(2.0)",
            "3.0 Meter / Second",
        ),
        (
            "Quantity<F64, 1 / Second>",
            "1.0 / Second(2.0)",
            "0.5 1 / Second",
        ),
        (
            "Quantity<F64, Meter * Meter>",
            "len(2.0) * len(3.0)",
            "6.0 Meter * Meter",
        ),
        // The order in which a unit is written does not matter.
        (
            "Quantity<F64, Kilogram * Meter>",
            "let x: Quantity<F64, Meter * Kilogram> = len(2.0) * Kilogram(3.0); x",
            "6.0 Kilogram * Meter",
        ),
        (
            "Quantity<F64, Kilogram / Second>",
            "let x: Quantity<F64, Meter / Second * Kilogram / Meter> = Kilogram(1.0) / Second(2.0); x",
            "0.5 Kilogram / Second",
        ),
        ("F64", "len(6.0) / Meter(2.0)", "3.0"),
        (
            "F64",
            "len(6.0) / Second(2.0) * Second(1.0) / Meter(1.0)",
            "3.0",
        ),
        (
            "Bool",
            "len(1.0) < Meter(2.0) and len(1.0) == Meter(1.0)",
            "true",
        ),
        ("Quantity<F64, Meter>", "to_f64(Meter(3))", "3.0 Meter"),
        (
            "Array<Quantity<F64, Meter>>",
            "[1.0, 2.0] * Meter(1.0)",
            "[1.0 Meter, 2.0 Meter]",
        ),
        (
            "Quantity<F64, Meter>",
            "sum([1.0, 2.0] * Meter(1.0))",
            "3.0 Meter",
        ),
        (
            "Array<Option<Quantity<F64, Meter>>>",
            "[Some(1.0), None] * Meter(2.0) + len(1.0)",
            "[Some(3.0 Meter), None]",
        ),
        ("Option<Quantity<F64, Meter>>", "len(1.0) + None", "None"),
        (
            "Array<F64>",
            "([1.0, 2.0] * Meter(1.0))[0..2] / Meter(2.0)",
            "[0.5, 1.0]",
        ),
        (
            "Quantity<F64, Meter>",
            "var a = [len(1.0)]; a[0] = len(5.0); a = push(a, len(7.0)); a[0] + a[1]",
            "12.0 Meter",
        ),
        (
            "Quantity<F64, Meter>",
            "match Some(len(1.0)) { Some(x) => x, None => len(0.0) }",
            "1.0 Meter",
        ),
    ]);
}

#[test]
fn incompatible_units_are_rejected() {
    fails(
        Code::UnitMismatch,
        Stage::TypeCheck,
        &[
            (
                "len(1.0) + Second(1.0)",
                "Second(1.0)",
                "Incompatible units: Meter and Second",
            ),
            ("len(1.0) - 1.0", "- |1.0", "Meter and a plain number"),
            ("1.0 + len(1.0)", "len(1.0)", "a plain number and Meter"),
            ("Meter(7) % 2", "2", "Meter and a plain number"),
            (
                "len(1.0) * len(1.0) + len(1.0)",
                "+ |len(1.0)",
                "Meter * Meter and Meter",
            ),
            ("len(1.0) == Second(1.0)", "Second(1.0)", "Meter and Second"),
            (
                "let x: Quantity<F64, Second> = len(1.0)",
                "len(1.0)",
                "(expected Quantity<F64, Second>, found Quantity<F64, Meter>)",
            ),
            (
                "let x: Array<Quantity<F64, Second>> = [1.0] * Meter(1.0)",
                "[1.0] * Meter(1.0)",
                "Second and Meter",
            ),
            ("[len(1.0), Second(1.0)]", "Second(1.0)", "Meter and Second"),
            (
                "len(1.0) + [1.0] * Second(1.0)",
                "[1.0] * Second(1.0)",
                "Meter and Second",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            (
                "let x: F64 = len(1.0)",
                "len(1.0)",
                "Expected F64, found Quantity<F64, Meter>",
            ),
            ("Meter(1) + Meter(1.0)", "+ |Meter(1.0)", "Expected I64"),
            ("Meter(true)", "true", "I64 or F64"),
            ("Meter([1.0])", "[1.0]", "multiply it by Meter(1.0) instead"),
            ("Meter(len(1.0))", "(|len(1.0)", "I64 or F64"),
            (
                "let x: Quantity<Bool, Meter> = 1",
                "Bool",
                "a number type and a unit",
            ),
            (
                "let x: Quantity<F64> = 1",
                "Quantity<F64>",
                "a number type and a unit",
            ),
            (
                "let x: Quantity<F64, Meter / Meter> = 1",
                "Quantity<F64, Meter / Meter>",
                "cancels out",
            ),
            (
                "let x: Quantity<F64, USD> = 1",
                "USD",
                "product of declared units",
            ),
            (
                "let x: Quantity<F64, 2 / Meter> = 1",
                "2",
                "product of declared units",
            ),
            ("let x: Date<F64> = 1", "Date<F64>", "nothing"),
        ],
    );
    fails(
        Code::UnknownName,
        Stage::NameResolution,
        &[
            ("let x: Quantity<F64, Mile> = 1", "Mile", "Unknown unit"),
            ("let x: Currency<EUR> = 1", "EUR", "Unknown currency"),
            ("let x: Meter = 1", "Meter", "Unknown type"),
            ("Mile(1.0)", "Mile", "Unknown function"),
        ],
    );
}

#[test]
fn currencies_convert_only_with_a_rate() {
    gives(&[
        (
            "Currency<IDR>",
            "convert(USD(25.0), rate(16000.0))",
            "400000.0 IDR",
        ),
        (
            "Array<Currency<IDR>>",
            "convert([1.0, 2.0] * USD(1.0), rate(16000.0))",
            "[16000.0 IDR, 32000.0 IDR]",
        ),
        (
            "Option<Currency<IDR>>",
            "convert(USD(2.0) + None, rate(16000.0))",
            "None",
        ),
        (
            "Currency<USD>",
            "USD(1.5) * 2.0 - USD(1.0) / 4.0",
            "2.75 USD",
        ),
        ("F64", "USD(3.0) / USD(2.0)", "1.5"),
        ("Bool", "USD(3.0) > USD(2.0)", "true"),
        ("Currency<USD>", "sum([USD(1.0), USD(2.0)])", "3.0 USD"),
        ("Date", "rate(2.0).date", "2026-12-24"),
        ("String", "rate(2.0).source", "\"test\""),
        ("Currency<IDR>", "rate(2.0).to", "2.0 IDR"),
        (
            "ExchangeRate<USD, IDR>",
            "rate(2.0)",
            "ExchangeRate(from = 1.0 USD, to = 2.0 IDR, date = 2026-12-24, source = \"test\")",
        ),
        (
            "Loan",
            "Loan(amount = USD(5.0), risk = Probability(0.5))",
            "Loan(amount = 5.0 USD, risk = 0.5)",
        ),
    ]);
    fails(
        Code::CurrencyMismatch,
        Stage::TypeCheck,
        &[
            (
                "USD(1.0) + IDR(1.0)",
                "IDR(1.0)",
                "Incompatible currencies: USD and IDR; use 'convert'",
            ),
            ("USD(1.0) + 1.0", "+ |1.0", "USD and a plain number"),
            (
                "USD(1.0) == IDR(1.0)",
                "IDR(1.0)",
                "Incompatible currencies",
            ),
            (
                "USD(1.0) / IDR(1.0)",
                "IDR(1.0)",
                "Cannot divide USD by IDR",
            ),
            (
                "USD(1.0) * USD(1.0)",
                "* |USD(1.0)",
                "Cannot multiply USD by USD",
            ),
            (
                "1.0 / USD(1.0)",
                "USD(1.0)",
                "Cannot divide a plain number by USD",
            ),
            (
                "USD(1.0) / Kilogram(1.0)",
                "Kilogram(1.0)",
                "divide by the unit first",
            ),
            (
                "let x: Currency<USD> = IDR(1.0)",
                "IDR(1.0)",
                "Incompatible currencies: USD and IDR",
            ),
            // A rate works in one direction only.
            (
                "convert(IDR(1.0), rate(2.0))",
                "rate(2.0)",
                "converts USD to IDR, not IDR",
            ),
            (
                "ExchangeRate(from = USD(1.0), to = USD(2.0), date = Date(2026, 1, 1), source = \"x\")",
                "ExchangeRate(from = USD(1.0), to = USD(2.0), date = Date(2026, 1, 1), source = \"x\")",
                "two different currencies",
            ),
            (
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), source = \"x\")",
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), source = \"x\")",
                "'date' has no value",
            ),
            (
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), date = Date(2026, 1, 1))",
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), date = Date(2026, 1, 1))",
                "'source' has no value",
            ),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("USD(1)", "(|1", "Expected F64"),
            ("convert(1.0, rate(2.0))", "1.0", "an amount of a currency"),
            ("convert(USD(1.0), 2.0)", "2.0", "an exchange rate"),
            ("ExchangeRate(1.0)", "ExchangeRate(1.0)", "built with names"),
            (
                "ExchangeRate(from = 1.0, to = IDR(2.0), date = Date(2026, 1, 1), source = \"x\")",
                "= |1.0",
                "an amount of a currency",
            ),
            (
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), date = 2026, source = \"x\")",
                "= |2026",
                "Expected Date",
            ),
        ],
    );
    fails(
        Code::ValueOutOfRange,
        Stage::Run,
        &[
            (
                "rate(0.0)",
                "ExchangeRate(from = USD(1.0), to = IDR(to), date = Date(2026, 12, 24), source = \"test\")",
                "positive",
            ),
            (
                "rate(nan())",
                "ExchangeRate(from = USD(1.0), to = IDR(to), date = Date(2026, 12, 24), source = \"test\")",
                "positive",
            ),
            (
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), date = Date(2026, 1, 1), source = \" \")",
                "ExchangeRate(from = USD(1.0), to = IDR(2.0), date = Date(2026, 1, 1), source = \" \")",
                "source",
            ),
        ],
    );
    fails(
        Code::ImmutableAssignment,
        Stage::TypeCheck,
        &[(
            "var r = rate(2.0); r.to = IDR(0.0)",
            ".|to",
            "cannot change",
        )],
    );
}

#[test]
fn probabilities_stay_in_their_range() {
    gives(&[
        ("Probability", "Probability(0.0)", "0.0"),
        ("Probability", "Probability(1.0)", "1.0"),
        (
            "F64",
            "let x = to_f64(Probability(0.75)); x / (1.0 - x)",
            "3.0",
        ),
        ("Bool", "Probability(0.25) < Probability(0.5)", "true"),
        (
            "Array<Probability>",
            "var a = [Probability(0.1)]; push(a, Probability(0.2))",
            "[0.1, 0.2]",
        ),
    ]);
    fails(
        Code::ValueOutOfRange,
        Stage::TypeCheck,
        &[
            (
                "Probability(-0.1)",
                "Probability(-0.1)",
                "-0.1 is not a probability",
            ),
            (
                "Probability(1.1)",
                "Probability(1.1)",
                "1.1 is not a probability",
            ),
        ],
    );
    fails(
        Code::ValueOutOfRange,
        Stage::Run,
        &[
            ("let x = 1.1; Probability(x)", "Probability(x)", "1.1"),
            ("Probability(nan())", "Probability(nan())", "NaN"),
            ("Probability(0.0 - 0.1)", "Probability(0.0 - 0.1)", "-0.1"),
        ],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            (
                "Probability(0.5) + Probability(0.5)",
                "{ |Probability(0.5)",
                "'to_f64' gives the number",
            ),
            ("Probability(1)", "(|1", "Expected F64"),
            (
                "let x: F64 = Probability(0.5)",
                "Probability(0.5)",
                "Expected F64, found Probability",
            ),
            (
                "let x: Probability = 0.5",
                "0.5",
                "Expected Probability, found F64",
            ),
        ],
    );
}

#[test]
fn dates_exist_or_are_errors() {
    gives(&[
        ("Date", "Date(2024, 2, 29)", "2024-02-29"),
        ("Bool", "Date(2026, 1, 31) < Date(2026, 2, 1)", "true"),
        (
            "Array<Option<Date>>",
            "[Some(Date(1, 1, 1)), None]",
            "[Some(0001-01-01), None]",
        ),
    ]);
    fails(
        Code::ValueOutOfRange,
        Stage::TypeCheck,
        &[(
            "Date(2026, 2, 30)",
            "Date(2026, 2, 30)",
            "There is no date 2026-02-30",
        )],
    );
    fails(
        Code::ValueOutOfRange,
        Stage::Run,
        &[(
            "let m = 13; Date(2026, m, 1)",
            "Date(2026, m, 1)",
            "2026-13-01",
        )],
    );
    fails(
        Code::TypeMismatch,
        Stage::TypeCheck,
        &[
            ("Date(2026, 1, 1) + 1", "{ |Date(2026, 1, 1)", "I64, F64"),
            ("Date(2026, 1)", "Date(2026, 1)", "Expected 3 arguments"),
            ("sum([Date(2026, 1, 1)])", "[Date(2026, 1, 1)]", "I64, F64"),
        ],
    );
}

#[test]
fn json_carries_the_type() {
    for (of, body, expected) in [
        (
            "Quantity<F64, Meter>",
            "len(1.5)",
            "{\"type\":\"Quantity<F64, Meter>\",\"value\":\"1.5\"}",
        ),
        (
            "Date",
            "Date(2026, 12, 24)",
            "{\"type\":\"Date\",\"value\":\"2026-12-24\"}",
        ),
        (
            "ExchangeRate<USD, IDR>",
            "rate(2.0)",
            "{\"type\":\"ExchangeRate<USD, IDR>\",\"value\":{\"from\":\"1.0\",\"to\":\"2.0\",\"date\":\"2026-12-24\",\"source\":\"test\"}}",
        ),
    ] {
        let source = main_of(of, body);
        let (value, ty) = execute_typed(source.as_bytes(), &Options::default()).unwrap();
        assert_eq!(value.to_json(&ty), expected);
    }
}

#[test]
fn declarations_have_a_standard_layout() {
    let messy = "module t; unit A,B ; currency C;\nfn f(x:Quantity<F64,A/ B*A>)->Unit{let y:Quantity<F64,A>=x;}";
    let neat = "module t;\n\nunit A, B;\ncurrency C;\n\nfn f(x: Quantity<F64, A / B * A>) -> Unit {\n  let y: Quantity<F64, A> = x;\n}\n";
    let once = format(messy.as_bytes(), &Options::default()).unwrap();
    assert_eq!(once, neat);
    assert_eq!(format(neat.as_bytes(), &Options::default()).unwrap(), neat);
}
