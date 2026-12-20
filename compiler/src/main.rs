//! Development harness for the front end. The full command line of PRD 32 is a
//! later milestone.

use std::path::Path;
use std::process::ExitCode;

use nexa::{
    GRAMMAR_VERSION, Options, PARSER_VERSION, VALUE_SCHEMA_VERSION, ast, check, diagnostic,
    execute, format, hir, parse,
};

const USAGE: &str = "usage: nexa parse FILE   print the syntax tree or a diagnostic as JSON
       nexa check FILE   print the typed program (HIR) or a diagnostic as JSON
       nexa run FILE     run the program and print its result or a diagnostic as JSON
       nexa fmt FILE     print the formatted source; the file is not changed";

/// Exit codes: 0 success, 1 source diagnostic, 2 usage or I/O error.
fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let command = arguments.next().unwrap_or_default();
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let commands = ["parse", "check", "run", "fmt"];
    if !commands.iter().any(|c| command == *c) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let file = path.to_string_lossy().replace('\\', "/");
    let source = match std::fs::read(Path::new(&path)) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("{file}: {e}");
            return ExitCode::from(2);
        }
    };
    let options = Options::default();
    if command == "fmt" {
        return match format(&source, &options) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(d) => {
                eprintln!("{}", d.to_json(&file));
                ExitCode::from(1)
            }
        };
    }
    // An internal failure is reported as a diagnostic, without a Rust panic message.
    std::panic::set_hook(Box::new(|_| {}));
    let result = if command == "run" {
        execute(&source, &options).map(|value| ("completed", "result", value.to_json()))
    } else {
        parse(&source, &options).and_then(|module| match command == "check" {
            true => check(&module).map(|program| ("checked", "hir", program.to_json())),
            false => Ok(("parsed", "ast", module.to_json())),
        })
    };
    let (status, body, code) = match result {
        Ok((status, name, json)) => (status, format!("\"{name}\":{json}"), 0),
        Err(d) => (
            // "failed" means that a valid program did not finish.
            match d.stage {
                diagnostic::Stage::AfterTypeCheck | diagnostic::Stage::Run => "failed",
                _ => "rejected",
            },
            format!("\"diagnostics\":[{}]", d.to_json(&file)),
            1,
        ),
    };
    let schemas = format!(
        "{{\"ast\":\"{}\",\"diagnostic\":\"{}\",\"hir\":\"{}\",\"value\":\"{}\"}}",
        ast::SCHEMA_VERSION,
        diagnostic::SCHEMA_VERSION,
        hir::SCHEMA_VERSION,
        VALUE_SCHEMA_VERSION
    );
    println!(
        "{{\"grammar_version\":\"{GRAMMAR_VERSION}\",\"parser_version\":\"{PARSER_VERSION}\",\"schema_versions\":{schemas},\"status\":\"{status}\",{body}}}"
    );
    ExitCode::from(code)
}
