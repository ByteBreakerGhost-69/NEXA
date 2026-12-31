//! Compares the compiler with the oracles in `test-vectors/` and the diagnostic registry.

use std::path::{Path, PathBuf};

use nexa::ast::{Expr, ExprKind, Item, Module};
use nexa::{
    Code, Diagnostic, Limits, Location, Options, RunLimits, Stage, Value, execute, line_column,
    parse,
};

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

/// Every vector of an implemented part whose input is source text: (id, oracle, source).
fn vectors() -> Vec<(String, String, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root().join("test-vectors/expected")).unwrap() {
        let oracle = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let input = field(&oracle, "input").unwrap().to_string();
        let parts = [
            "test-vectors/mvp/",
            "test-vectors/preview1/arrays/",
            "test-vectors/preview1/cases/",
            "test-vectors/preview1/missing/",
            "test-vectors/preview1/domain/",
            "test-vectors/preview1/types/",
            "test-vectors/preview1/shapes/",
            "test-vectors/preview1/numeric/",
            "examples/mvp/",
            "examples/preview1/",
        ];
        if parts.iter().any(|p| input.starts_with(p)) && input.ends_with(".nx") {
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
        .map(|p| &*p.type_name.name.text)
        .collect();
    format!(
        "module {}; function {}({})->{}; tail expression {}",
        path.join("."),
        f.name.text,
        types.join(","),
        f.return_type.name.text,
        show(f.body.tail.as_ref().unwrap(), false)
    )
}

fn assert_matches_oracle(id: &str, oracle: &str, source: &[u8], d: &Diagnostic) {
    let expected = field(oracle, "expected_diagnostic_code");
    assert_eq!(Some(d.code.as_str()), expected, "{id}");
    if field(oracle, "no_location") == Some("true") {
        assert!(matches!(d.location, Location::Unavailable(_)), "{id}");
        return;
    }
    let Location::Span(span) = d.location else {
        panic!("{id}: no span")
    };
    let number = |key| field(oracle, key).unwrap().parse::<usize>().unwrap();
    let start = (number("line"), number("column"));
    let end = (number("end_line"), number("end_column"));
    assert_eq!(line_column(source, span.start), start, "{id}");
    assert_eq!(line_column(source, span.end), end, "{id}");
}

/// Whether a result is the one an oracle states as a JSON number or Boolean.
fn is_result(value: &Value, expected: &str) -> bool {
    match value {
        Value::Bool(value) => value.to_string() == expected,
        Value::I64(value) => value.to_string() == expected,
        Value::F64(value) => format!("{value:?}") == expected,
        Value::String(value) => **value == *expected,
        value => value.show(&value.ty(), usize::MAX) == expected,
    }
}

#[test]
fn every_source_vector_has_its_expected_outcome() {
    let (mut completed, mut rejected, mut failed) = (0, 0, 0);
    for (id, oracle, source) in &vectors() {
        let options = Options::default();
        if let (Ok(module), Some(expected)) =
            (parse(source, &options), field(oracle, "ast_summary"))
        {
            assert_eq!(summary(&module), expected, "{id}");
        }
        let result = execute(source, &options);
        let expected = field(oracle, "program_result");
        match (result, field(oracle, "expected_outcome").unwrap()) {
            (Err(d), outcome @ ("REJECT" | "RUNTIME_ERROR")) => {
                assert_eq!(d.stage == Stage::Run, outcome == "RUNTIME_ERROR", "{id}");
                assert_matches_oracle(id, oracle, source, &d);
                match d.stage {
                    Stage::Run => failed += 1,
                    _ => rejected += 1,
                }
            }
            (Ok(value), "ACCEPT") => {
                assert!(is_result(&value, expected.unwrap()), "{id}: {value:?}");
                completed += 1;
            }
            // Some vectors describe modules without `main`.
            (Err(d), "ACCEPT") if expected.is_none() => {
                assert_eq!((d.stage, d.code), (Stage::Run, Code::UnknownName), "{id}");
                completed += 1;
            }
            (result, outcome) => panic!("{id}: expected {outcome}, got {result:?}"),
        }
    }
    println!("completed {completed}, rejected {rejected}, failed {failed}");
    assert_eq!(
        (completed, rejected, failed),
        (40, 32, 14),
        "corpus changed"
    );
}

/// Resource vectors that run a program under one lowered limit.
#[test]
fn run_limit_vectors_match() {
    for number in 2..=4 {
        let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
        let oracle = read(&format!(
            "test-vectors/expected/MVP-RESOURCE-00{number}.expected.json"
        ));
        let request = read(field(&oracle, "input").unwrap());
        let name = field(&oracle, "limit").unwrap();
        let value: u64 = field(&request, name).unwrap().parse().unwrap();
        let mut run_limits = RunLimits::default();
        match name {
            "max_loop_iterations" => run_limits.max_loop_iterations = value,
            "max_call_depth" => run_limits.max_call_depth = value,
            "max_calls" => run_limits.max_calls = value,
            _ => panic!("unknown limit {name}"),
        }
        let options = Options {
            run_limits,
            ..Options::default()
        };
        let source = field(&request, "source").unwrap().as_bytes();
        let d = execute(source, &options).unwrap_err();
        let limit = d.limit.expect("a limit");
        assert_eq!((limit.name, limit.configured), (name, value));
        if field(&oracle, "line").is_some() {
            assert_matches_oracle(name, &oracle, source, &d);
        }
    }
}

/// `MVP-ICE-001`: an injected compiler failure is neither a result nor a user error.
#[test]
fn an_injected_fault_is_an_internal_error() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
    let request = read("test-vectors/mvp/internal/internal_error.inject.json");
    let oracle = read("test-vectors/expected/MVP-ICE-001.expected.json");
    assert_eq!(
        field(&request, "fault_point"),
        Some("assert_invariant_after_type_check")
    );
    let source = read(field(&request, "source_path").unwrap());
    let options = Options {
        inject_fault: true,
        ..Options::default()
    };
    let d = execute(source.as_bytes(), &options).unwrap_err();
    assert_eq!(
        Some(d.code.as_str()),
        field(&oracle, "expected_diagnostic_code")
    );
    let json = d.to_json("t.nx");
    let stage = format!("\"stage\":\"{}\"", field(&oracle, "stage").unwrap());
    assert!(json.contains(&stage), "{json}");
    assert!(
        !json.contains("injected") && !json.contains(".rs"),
        "{json}"
    );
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
