//! Development harness: parses one file and prints a JSON result.
//! The `nexa` command line of PRD 32 is a later milestone.

use std::path::Path;
use std::process::ExitCode;

use nexa::{GRAMMAR_VERSION, Options, PARSER_VERSION, parse};

/// Exit codes: 0 parsed, 1 source diagnostic, 2 usage or I/O error.
fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: nexa FILE");
        return ExitCode::from(2);
    };
    let file = path.to_string_lossy().replace('\\', "/");
    let source = match std::fs::read(Path::new(&path)) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("{file}: {e}");
            return ExitCode::from(2);
        }
    };
    let (status, body, code) = match parse(&source, &Options::default()) {
        Ok(module) => ("parsed", format!("\"ast\":{}", module.to_json()), 0),
        Err(d) => (
            "rejected",
            format!("\"diagnostics\":[{}]", d.to_json(&file)),
            1,
        ),
    };
    println!(
        "{{\"grammar_version\":\"{GRAMMAR_VERSION}\",\"parser_version\":\"{PARSER_VERSION}\",\"status\":\"{status}\",{body}}}"
    );
    ExitCode::from(code)
}
