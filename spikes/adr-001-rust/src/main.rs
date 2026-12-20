use std::process::ExitCode;

use nexa_proto::{Error, Limits, analyze, line_column};

/// Exit codes: 0 accepted, 1 source diagnostic, 2 outside the prototype, 3 usage or I/O error.
fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: nexa-proto FILE");
        return ExitCode::from(3);
    };
    let source = match std::fs::read(&path) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::from(3);
        }
    };
    match analyze(&source, Limits::default()) {
        Ok(module) => {
            println!("{path}: ok, {} function(s)", module.functions.len());
            ExitCode::SUCCESS
        }
        Err(Error::Source(d)) => {
            let (line, column) = line_column(&source, d.span.start);
            println!("{path}:{line}:{column}: {}: {}", d.code, d.message);
            ExitCode::from(1)
        }
        Err(Error::OutsidePrototype(what)) => {
            println!("{path}: outside the prototype: {what}");
            ExitCode::from(2)
        }
    }
}
