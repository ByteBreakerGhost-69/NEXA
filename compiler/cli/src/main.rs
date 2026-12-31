//! The `nexa` command (PRD 32 section 6).

mod editor;
mod session;
mod ui;

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nexa::{
    GRAMMAR_VERSION, Options, PARSER_VERSION, Stage, VALUE_SCHEMA_VERSION, Value, ast, check,
    diagnostic, execute_typed, format, hir, hir::Type, parse, render,
};

const HELP: &str = "\
NEXA compiler and interpreter

Usage:
  nexa                                 Start an interactive session
  nexa <COMMAND> [OPTIONS] <FILE>...

Commands:
  run FILE        Run a program and print the value of `main`
  check FILE...   Look for syntax, name, and type errors without running
  fmt FILE...     Rewrite files in the standard style
  parse FILE      Print the syntax tree as JSON
  help            Show this text

Options:
  --json                Print one line of JSON per file, for tools
  --limit NAME=NUMBER   Change a limit, for example max_call_depth=500 (run, check, parse)
  --check               Only report files that are not in the standard style (fmt)
  --stdout              Print the result instead of changing the file (fmt)
  -h, --help            Show this text
  -V, --version         Show the version

FILE may be - to read standard input.

Exit codes:
  0 success      1 syntax or name error, or file not in the standard style
  2 usage        3 type error      4 run-time error or limit
  5 file error   70 internal failure
";

const SOURCE_ERROR: u8 = 1;
const USAGE: u8 = 2;
const TYPE_ERROR: u8 = 3;
const RUN_ERROR: u8 = 4;
const FILE_ERROR: u8 = 5;
const INTERNAL: u8 = 70;

/// Version of `schemas/cli-output.schema.json` that `--json` follows.
const OUTPUT_SCHEMA_VERSION: &str = "0.2";

#[derive(Clone, Copy, PartialEq)]
enum Command {
    Run,
    Check,
    Format,
    Parse,
}

struct Arguments {
    command: Command,
    files: Vec<PathBuf>,
    options: Options<'static>,
    json: bool,
    check_style: bool,
    to_stdout: bool,
}

fn main() -> ExitCode {
    // An internal failure is reported as a diagnostic, without a Rust panic message.
    std::panic::set_hook(Box::new(|_| {}));
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let code = match std::panic::catch_unwind(|| start(words)) {
        Ok(code) => code,
        Err(_) => {
            complain("error: the command failed; this is a defect in NEXA\n");
            INTERNAL
        }
    };
    ExitCode::from(code)
}

fn start(words: Vec<OsString>) -> u8 {
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if words.is_empty() && interactive {
        return ui::run().unwrap_or_else(|e| {
            complain(&format!("error: cannot use this terminal: {e}\n"));
            FILE_ERROR
        });
    }
    match read_arguments(words) {
        Ok(Some(arguments)) => run_all(&arguments),
        Ok(None) => 0,
        Err(message) => {
            complain(&format!("error: {message}\nTry 'nexa help'.\n"));
            USAGE
        }
    }
}

/// Writes to standard output. A reader that has gone away is not our error.
fn print(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn complain(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

/// Returns `None` when the request, such as `--help`, is already answered.
fn read_arguments(words: Vec<OsString>) -> Result<Option<Arguments>, String> {
    let mut words = words.into_iter();
    let first = words.next().unwrap_or_else(|| "help".into());
    let command = match first.to_str() {
        Some("run") => Command::Run,
        Some("check") => Command::Check,
        Some("fmt") => Command::Format,
        Some("parse") => Command::Parse,
        Some("help" | "-h" | "--help") => {
            print(HELP);
            return Ok(None);
        }
        Some("-V" | "--version") => {
            print(&format!(
                "nexa {PARSER_VERSION} (grammar {GRAMMAR_VERSION})\n"
            ));
            return Ok(None);
        }
        _ => return Err(format!("unknown command '{}'", first.to_string_lossy())),
    };
    let mut arguments = Arguments {
        command,
        files: Vec::new(),
        options: Options::default(),
        json: command == Command::Parse,
        check_style: false,
        to_stdout: false,
    };
    let formatting = command == Command::Format;
    let mut only_files = false;
    while let Some(word) = words.next() {
        match word.to_str() {
            _ if only_files => arguments.files.push(word.into()),
            Some("--") => only_files = true,
            Some("-h" | "--help") => {
                print(HELP);
                return Ok(None);
            }
            Some("--json") => arguments.json = true,
            Some("--check") if formatting => arguments.check_style = true,
            Some("--stdout") if formatting => arguments.to_stdout = true,
            Some("--limit") if !formatting => {
                let setting = words.next().unwrap_or_default();
                set_limit(&mut arguments.options, &setting.to_string_lossy())?;
            }
            Some(option) if option.starts_with('-') && option != "-" => {
                return Err(format!("this command has no option '{option}'"));
            }
            _ => arguments.files.push(word.into()),
        }
    }
    let one_file = matches!(command, Command::Run | Command::Parse);
    match arguments.files.len() {
        0 => return Err("no file given".into()),
        1 => {}
        _ if one_file => return Err("this command takes one file".into()),
        _ => {}
    }
    if arguments.check_style && arguments.to_stdout {
        return Err("--check and --stdout cannot be combined".into());
    }
    if arguments.to_stdout && arguments.json {
        return Err("--stdout and --json cannot be combined".into());
    }
    Ok(Some(arguments))
}

fn set_limit(options: &mut Options, setting: &str) -> Result<(), String> {
    let wrong = || format!("'{setting}' is not a limit setting such as max_call_depth=500");
    let (name, value) = setting.split_once('=').ok_or_else(wrong)?;
    let value: u64 = value.parse().map_err(|_| wrong())?;
    let size = usize::try_from(value).map_err(|_| wrong())?;
    let (source, run) = (&mut options.limits, &mut options.run_limits);
    match name {
        "max_source_bytes" => source.max_source_bytes = size,
        "max_tokens" => source.max_tokens = size,
        "max_nesting_depth" => source.max_nesting_depth = size,
        "max_tree_height" => source.max_tree_height = size,
        "max_ast_nodes" => source.max_ast_nodes = size,
        "max_parse_time_ms" => source.max_parse_time_ms = Some(value),
        "max_loop_iterations" => run.max_loop_iterations = value,
        "max_calls" => run.max_calls = value,
        "max_call_depth" => run.max_call_depth = value,
        "max_evaluation_depth" => run.max_evaluation_depth = value,
        "max_variables" => run.max_variables = value,
        "max_data_bytes" => run.max_data_bytes = value,
        _ => return Err(format!("unknown limit '{name}'")),
    }
    Ok(())
}

/// Handles every file and returns the exit code of the first one that failed.
fn run_all(arguments: &Arguments) -> u8 {
    let codes = arguments.files.iter().map(|file| run_one(arguments, file));
    let codes: Vec<_> = codes.collect();
    codes.into_iter().find(|c| *c != 0).unwrap_or(0)
}

fn run_one(arguments: &Arguments, path: &Path) -> u8 {
    let name = path.to_string_lossy().replace('\\', "/");
    let source = match read(path) {
        Ok(source) => source,
        Err(e) => {
            complain(&format!("error: cannot read {name}: {e}\n"));
            return FILE_ERROR;
        }
    };
    let options = &arguments.options;
    let outcome = match arguments.command {
        Command::Format => return format_one(arguments, path, &name, &source),
        Command::Run => execute_typed(&source, options).map(|(v, ty)| Output::Value(v, ty)),
        Command::Check => analyze(&source, options),
        Command::Parse => parse(&source, options).map(|m| Output::Tree(m.to_json())),
    };
    match outcome {
        Ok(output) => {
            print(&output.show(arguments.json, &name));
            0
        }
        Err(d) => {
            report(arguments.json, &name, &source, &d);
            exit_code(&d)
        }
    }
}

fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    if path.as_os_str() != "-" {
        return std::fs::read(path);
    }
    let mut source = Vec::new();
    std::io::stdin().read_to_end(&mut source)?;
    Ok(source)
}

enum Output {
    Value(Value, Type),
    Program(String),
    Tree(String),
}

fn analyze(source: &[u8], options: &Options) -> Result<Output, Box<diagnostic::Diagnostic>> {
    let program = check(&parse(source, options)?)?;
    Ok(Output::Program(program.to_json()))
}

impl Output {
    fn show(&self, json: bool, file: &str) -> String {
        match self {
            Output::Value(value, ty) if json => {
                envelope(file, "completed", "result", &value.to_json(ty))
            }
            Output::Program(program) if json => envelope(file, "checked", "hir", program),
            Output::Tree(tree) => envelope(file, "parsed", "ast", tree),
            Output::Program(_) => format!("{file}: no errors\n"),
            Output::Value(value, ty) => match value {
                Value::Unit => String::new(),
                Value::String(value) => format!("{value}\n"),
                value => format!("{}\n", value.show(ty, usize::MAX)),
            },
        }
    }
}

/// One line of JSON. `body` is already JSON.
fn envelope(file: &str, status: &str, name: &str, body: &str) -> String {
    let mut quoted = String::new();
    nexa::write_json_string(&mut quoted, file);
    format!(
        "{{\"schema_versions\":{{\"cli-output\":\"{OUTPUT_SCHEMA_VERSION}\",\"ast\":\"{}\",\
         \"diagnostic\":\"{}\",\"hir\":\"{}\",\"value\":\"{VALUE_SCHEMA_VERSION}\"}},\
         \"grammar_version\":\"{GRAMMAR_VERSION}\",\"numeric_mode\":\"{}\",\"compiler_version\":\"{PARSER_VERSION}\",\
         \"file\":{quoted},\"status\":\"{status}\",\"{name}\":{body}}}\n",
        ast::SCHEMA_VERSION,
        diagnostic::SCHEMA_VERSION,
        hir::SCHEMA_VERSION,
        hir::NumericMode::Strict.as_str(),
    )
}

fn report(json: bool, file: &str, source: &[u8], d: &diagnostic::Diagnostic) {
    if !json {
        complain(&render(d, file, source));
        return;
    }
    // "failed" means that a valid program did not finish.
    let status = match d.stage {
        Stage::AfterTypeCheck | Stage::Run => "failed",
        _ => "rejected",
    };
    let list = format!("[{}]", d.to_json(file));
    print(&envelope(file, status, "diagnostics", &list));
}

fn exit_code(d: &diagnostic::Diagnostic) -> u8 {
    match (d.code, d.stage) {
        (nexa::Code::Internal, _) => INTERNAL,
        (_, Stage::Run) => RUN_ERROR,
        (_, Stage::TypeCheck) => TYPE_ERROR,
        (_, Stage::Configuration) => USAGE,
        _ => SOURCE_ERROR,
    }
}

fn format_one(arguments: &Arguments, path: &Path, name: &str, source: &[u8]) -> u8 {
    let text = match format(source, &arguments.options) {
        Ok(text) => text,
        Err(d) => {
            report(arguments.json, name, source, &d);
            return exit_code(&d);
        }
    };
    let from_stdin = path.as_os_str() == "-";
    if arguments.to_stdout || from_stdin && !arguments.check_style {
        print(&text);
        return 0;
    }
    let changed = text.as_bytes() != source;
    if changed
        && !arguments.check_style
        && let Err(e) = replace(path, &text)
    {
        complain(&format!("error: cannot write {name}: {e}\n"));
        return FILE_ERROR;
    }
    let (status, line) = match (changed, arguments.check_style) {
        (false, _) => ("unchanged", String::new()),
        (true, false) => ("formatted", format!("formatted {name}\n")),
        (true, true) => (
            "would_change",
            format!("{name} is not in the standard style\n"),
        ),
    };
    if arguments.json {
        print(&envelope(name, status, "changed", &changed.to_string()));
    } else {
        print(&line);
    }
    u8::from(changed && arguments.check_style) * SOURCE_ERROR
}

/// Replaces a file in one step, so an interruption never leaves half of it.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    // Follow links, so that the link stays and its target changes.
    let path = path.canonicalize()?;
    let permissions = std::fs::metadata(&path)?.permissions();
    if permissions.readonly() {
        return Err(std::io::Error::other("the file is read-only"));
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::set_permissions(&temporary, permissions))
        .and_then(|()| std::fs::rename(&temporary, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}
