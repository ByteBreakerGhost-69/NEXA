//! Compares the parser with the MVP oracles in `test-vectors/` and the diagnostic registry.

use std::path::{Path, PathBuf};

use nexa::ast::{Expr, ExprKind, Item, Module};
use nexa::{Code, Diagnostic, Limits, Location, Options, line_column, parse};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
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

fn show(e: &Expr, nested: bool) -> String {
    match &e.kind {
        ExprKind::Integer(t) => t.to_string(),
        ExprKind::Name(n) => n.text.to_string(),
        ExprKind::Unary(op, x) => format!("{op}{}", show(x, true)),
        ExprKind::Binary(op, l, r) => {
            let s = format!("{}{op}{}", show(l, true), show(r, true));
            if nested { format!("({s})") } else { s }
        }
        other => panic!("not used by syntax oracles: {other:?}"),
    }
}

fn summary(m: &Module) -> String {
    let [Item::Function(f)] = &m.items[..] else {
        panic!("syntax oracles describe one function")
    };
    let path: Vec<&str> = m.path.iter().map(|n| &*n.text).collect();
    let types: Vec<_> = f
        .parameters
        .iter()
        .map(|p| p.type_name.kind.as_str())
        .collect();
    format!(
        "module {}; function {}({})->{}; tail expression {}",
        path.join("."),
        f.name.text,
        types.join(","),
        f.return_type.kind.as_str(),
        show(f.body.tail.as_ref().unwrap(), false)
    )
}

fn assert_matches_oracle(id: &str, oracle: &str, source: &[u8], d: &Diagnostic) {
    let expected = field(oracle, "expected_diagnostic_code");
    assert_eq!(Some(d.code.as_str()), expected, "{id}");
    let Location::Span(span) = d.location else {
        panic!("{id}: no span")
    };
    let number = |key| field(oracle, key).unwrap().parse::<usize>().unwrap();
    let start = (number("line"), number("column"));
    let end = (number("end_line"), number("end_column"));
    assert_eq!(line_column(source, span.start), start, "{id}");
    assert_eq!(line_column(source, span.end), end, "{id}");
}

#[test]
fn parser_matches_every_mvp_source_vector() {
    let (mut parsed, mut rejected, mut left_to_m2) = (0, 0, 0);
    for (id, oracle, source) in &vectors() {
        let result = parse(source, &Options::default());
        let code = field(oracle, "expected_diagnostic_code").unwrap();
        let in_scope = Code::ALL.iter().any(|c| c.as_str() == code);
        match result {
            Err(d) => {
                assert!(in_scope, "{id}: {d:?}");
                assert_matches_oracle(id, oracle, source, &d);
                rejected += 1;
            }
            Ok(module) => {
                assert!(!in_scope, "{id} was parsed");
                if let Some(expected) = field(oracle, "ast_summary") {
                    assert_eq!(summary(&module), expected, "{id}");
                }
                if code == "null" {
                    parsed += 1;
                } else {
                    // Name, type, and run-time errors: the source itself is well formed.
                    left_to_m2 += 1;
                }
            }
        }
    }
    println!(
        "parsed {parsed}, rejected {rejected}, well formed with a later-stage error {left_to_m2}"
    );
    assert_eq!((parsed, rejected, left_to_m2), (7, 8, 5), "corpus changed");
}

/// `MVP-RESOURCE-001` asks the harness to inject more nesting than the limit allows.
#[test]
fn resource_vector_reports_the_configured_limit() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
    let request = read("test-vectors/mvp/resources/resource_limit.request.json");
    let oracle = read("test-vectors/expected/MVP-RESOURCE-001.expected.json");
    let source = field(&request, "source").unwrap();
    let limit: usize = field(&request, "max_nesting_depth")
        .unwrap()
        .parse()
        .unwrap();
    let options = Options {
        limits: Limits {
            max_nesting_depth: limit,
            ..Limits::default()
        },
        ..Options::default()
    };
    parse(source.as_bytes(), &options).expect("the request's own source is within the limit");

    let nested = format!("{}1{}", "(".repeat(limit), ")".repeat(limit));
    let injected = source.replace("{ 1 }", &format!("{{ {nested} }}"));
    let d = parse(injected.as_bytes(), &options).unwrap_err();
    let exceeded = d.limit.unwrap();
    let code = field(&oracle, "expected_diagnostic_code");
    assert_eq!(Some(d.code.as_str()), code);
    assert_eq!(Some(exceeded.name), field(&oracle, "limit"));
    let configured = exceeded.configured.to_string();
    assert_eq!(Some(&*configured), field(&oracle, "configured_value"));
}

#[test]
fn every_emitted_code_is_registered() {
    let registry = std::fs::read_to_string(root().join("DIAGNOSTIC_REGISTRY.md")).unwrap();
    for code in Code::ALL {
        let row = format!("| `{}` |", code.as_str());
        assert_eq!(registry.matches(&row).count(), 1, "{row}");
    }
}

#[test]
fn every_truncation_and_deletion_returns_normally() {
    for (_, _, source) in vectors() {
        for i in 0..source.len() {
            let _ = parse(&source[..i], &Options::default());
            let without = [&source[..i], &source[i + 1..]].concat();
            let _ = parse(&without, &Options::default());
        }
    }
}
