//! Compares the front end with the MVP oracles in `test-vectors/`.

use std::path::{Path, PathBuf};

use nexa_proto::ast::{Expr, ExprKind, Module};
use nexa_proto::{Diagnostic, Error, Limits, analyze, line_column};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Reads one scalar from a pretty-printed oracle. Enough for these files; not a JSON parser.
fn field<'t>(json: &'t str, key: &str) -> Option<&'t str> {
    let marker = format!("\"{key}\": ");
    let rest = &json[json.find(&marker)? + marker.len()..];
    let value = rest.lines().next()?.trim_end_matches(',');
    Some(value.trim_matches('"'))
}

/// Every MVP vector whose input is source text: (id, oracle, source).
fn vectors() -> Vec<(String, String, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root().join("test-vectors/expected")).unwrap() {
        let oracle = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let input = field(&oracle, "input").unwrap().to_string();
        if field(&oracle, "tier") == Some("MVP") && input.ends_with(".nx") {
            let source = std::fs::read(root().join(input)).unwrap();
            let id = field(&oracle, "vector_id").unwrap().to_string();
            found.push((id, oracle, source));
        }
    }
    found.sort();
    found
}

#[track_caller]
fn rejection(source: &[u8]) -> Diagnostic {
    match analyze(source, Limits::default()) {
        Err(Error::Source(d)) => d,
        Err(other) => panic!("expected a diagnostic, got {other:?}"),
        Ok(_) => panic!("source was accepted"),
    }
}

fn show(e: &Expr, nested: bool) -> String {
    match &e.kind {
        ExprKind::Integer(t) | ExprKind::Name(t) => t.to_string(),
        ExprKind::Unary(op, x) => format!("{op}{}", show(x, true)),
        ExprKind::Binary(op, l, r) => {
            let s = format!("{}{op}{}", show(l, true), show(r, true));
            if nested { format!("({s})") } else { s }
        }
        other => panic!("not used by syntax oracles: {other:?}"),
    }
}

fn summary(m: &Module) -> String {
    let [f] = &m.functions[..] else {
        panic!("syntax oracles describe one function")
    };
    let name: Vec<_> = m.name.iter().map(|n| n.text).collect();
    let types: Vec<_> = f.parameters.iter().map(|p| format!("{:?}", p.1)).collect();
    format!(
        "module {}; function {}({})->{:?}; tail expression {}",
        name.join("."),
        f.name.text,
        types.join(","),
        f.return_type,
        show(f.body.tail.as_ref().unwrap(), false)
    )
}

#[test]
fn front_end_matches_every_mvp_source_vector() {
    let (mut accepted, mut rejected, mut runtime) = (0, 0, 0);
    for (id, oracle, source) in &vectors() {
        let outcome = field(oracle, "expected_outcome").unwrap();
        if outcome == "REJECT" {
            let d = rejection(source);
            let number = |key| field(oracle, key).unwrap().parse::<usize>().unwrap();
            let code = field(oracle, "expected_diagnostic_code");
            assert_eq!(Some(d.code), code, "{id}");
            let start = (number("line"), number("column"));
            let end = (number("end_line"), number("end_column"));
            assert_eq!(line_column(source, d.span.start), start, "{id}");
            assert_eq!(line_column(source, d.span.end), end, "{id}");
            rejected += 1;
            continue;
        }
        let module = match analyze(source, Limits::default()) {
            Ok(module) => module,
            Err(e) => panic!("{id}: {e:?}"),
        };
        if let Some(expected) = field(oracle, "ast_summary") {
            assert_eq!(summary(&module), expected, "{id}");
        }
        match outcome {
            "ACCEPT" => accepted += 1,
            // The prototype has no interpreter: only front-end acceptance is checked.
            "RUNTIME_ERROR" => runtime += 1,
            other => panic!("{id}: unknown outcome {other}"),
        }
    }
    println!("accepted {accepted}, rejected {rejected}, accepted before runtime error {runtime}");
    assert_eq!(accepted + rejected + runtime, 20, "corpus size changed");
}

#[test]
fn every_truncation_and_deletion_returns_normally() {
    for (_, _, source) in vectors() {
        for i in 0..source.len() {
            let _ = analyze(&source[..i], Limits::default());
            let without = [&source[..i], &source[i + 1..]].concat();
            let _ = analyze(&without, Limits::default());
        }
    }
}

fn function(body: &str) -> Vec<u8> {
    format!("module t;\nfn f(a: I64, x: F64) -> I64 {{ {body} }}").into_bytes()
}

#[track_caller]
fn assert_rejected(body: &str, code: &str, at: &str) {
    let source = function(body);
    let d = rejection(&source);
    let text = std::str::from_utf8(&source[d.span.start..d.span.end]).unwrap();
    assert_eq!((d.code, text), (code, at), "{body}");
}

#[test]
fn accepts_valid_constructs() {
    for body in [
        "let b: F64 = x * 2.0; if b >= 1.0 and not (a == 0) { a } else { -a }",
        "for i in 0..a { let a = i; if a > 3 { return a; } else { }; } 0",
        "let s = \"a\\n\\\"b // not a comment\"; f(a, x) // comment\n",
        "((((a))))",
    ] {
        if let Err(e) = analyze(&function(body), Limits::default()) {
            panic!("{body}: {e:?}");
        }
    }
}

#[test]
fn rejects_type_and_name_errors() {
    assert_rejected("a + x", "NEXA-TYPE-0001", "x");
    assert_rejected("let b: I64 = x; b", "NEXA-TYPE-0002", "x");
    assert_rejected("f(a)", "NEXA-TYPE-0001", "f(a)");
    assert_rejected("g(a)", "NEXA-NAME-0001", "g");
    assert_rejected("if a { 1 } else { 2 }", "NEXA-TYPE-0001", "a");
    assert_rejected("if true { 1 } else { true }", "NEXA-TYPE-0001", "true");
    assert_rejected("return a;", "NEXA-TYPE-0001", "}");
    assert_rejected("for i in 0..2 { } i", "NEXA-NAME-0001", "i");
}

#[test]
fn rejects_syntax_errors() {
    assert_rejected("a < a < a", "NEXA-PARSE-0001", "<");
    assert_rejected("a == a and a < a < a", "NEXA-PARSE-0001", "<");
    assert_rejected("--a", "NEXA-PARSE-0001", "-");
    assert_rejected("let for = 1; a", "NEXA-PARSE-0001", "for");
    assert_rejected("while", "NEXA-FEATURE-0001", "while");
    assert_rejected("\"a\\q\"", "NEXA-LEX-0001", "\\q");
    assert_rejected("1.5e3", "NEXA-LEX-0001", "1.5e3");
}

#[test]
fn invalid_utf8_does_not_mask_an_earlier_error() {
    let d = rejection(b"module t;\n// \xff\n");
    let span = (d.span.start, d.span.end);
    assert_eq!((d.code, span), ("NEXA-LEX-0001", (13, 14)));
    assert_eq!(rejection(b"module t fn \xff").code, "NEXA-PARSE-0001");
}

#[test]
fn limits_stop_deep_and_long_input() {
    let n = 100_000;
    let sum = " + a".repeat(120);
    for body in [
        format!("{}a{}", "(".repeat(n), ")".repeat(n)),
        format!("a{}", " + a".repeat(n)),
        "f(".repeat(n),
        "if true { ".repeat(n),
        "if ".repeat(n),
        // Each level alone is within the limit; only the combined height is not.
        format!(
            "{}a{}",
            "(if true { ".repeat(50),
            format!(" }} else {{ a }}){sum}").repeat(50)
        ),
    ] {
        let d = rejection(&function(&body));
        assert_eq!(d.code, "NEXA-RESOURCE-0001", "{}", d.message);
    }
    let large = vec![b' '; (1 << 20) + 1];
    assert_eq!(rejection(&large).code, "NEXA-RESOURCE-0001");
}

#[test]
fn unicode_identifiers_are_reported_as_unimplemented() {
    let source = function("let é = 1; a");
    let error = analyze(&source, Limits::default()).unwrap_err();
    assert_eq!(error, Error::OutsidePrototype("non-ASCII identifier"));
}
