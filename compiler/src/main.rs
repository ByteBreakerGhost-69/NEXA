//! Development harness for the front end. The full command line of PRD 32 is a
//! later milestone.

use std::path::Path;
use std::process::ExitCode;

use nexa::{GRAMMAR_VERSION, Options, PARSER_VERSION, ast, diagnostic, format, parse};

const USAGE: &str = "usage: nexa parse FILE   print the syntax tree or a diagnostic as JSON
       nexa fmt FILE     print the formatted source; the file is not changed";

/// Exit codes: 0 success, 1 source diagnostic, 2 usage or I/O error.
fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let command = arguments.next().unwrap_or_default();
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if command != "parse" && command != "fmt" {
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
    let (status, body, code) = match parse(&source, &options) {
        Ok(module) => ("parsed", format!("\"ast\":{}", module.to_json()), 0),
        Err(d) => (
            "rejected",
            format!("\"diagnostics\":[{}]", d.to_json(&file)),
            1,
        ),
    };
    let schemas = format!(
        "{{\"ast\":\"{}\",\"diagnostic\":\"{}\"}}",
        ast::SCHEMA_VERSION,
        diagnostic::SCHEMA_VERSION
    );
    println!(
        "{{\"grammar_version\":\"{GRAMMAR_VERSION}\",\"parser_version\":\"{PARSER_VERSION}\",\"schema_versions\":{schemas},\"status\":\"{status}\",{body}}}"
    );
    ExitCode::from(code)
}
