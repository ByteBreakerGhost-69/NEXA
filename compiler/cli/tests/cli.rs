//! The `nexa` command: output, exit codes, and what it does to files.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Outcome {
    code: i32,
    out: String,
    err: String,
}

fn nexa_with(arguments: &[&str], input: &str) -> Outcome {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nexa"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The command may finish without reading its input.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let output = child.wait_with_output().unwrap();
    Outcome {
        code: output.status.code().expect("an exit code"),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

fn nexa(arguments: &[&str]) -> Outcome {
    nexa_with(arguments, "")
}

/// Runs a command on source from standard input.
fn on(command: &str, source: &str) -> Outcome {
    nexa_with(&[command, "-"], source)
}

/// A file that is removed at the end of its test.
struct File(PathBuf);

impl File {
    fn new(name: &str, text: &str) -> Self {
        let name = format!("nexa-cli-{}-{name}.nx", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, text).unwrap();
        File(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn run_prints_the_plain_value() {
    for (main, expected) in [
        ("I64 { 6 * 7 }", "42\n"),
        ("F64 { 0.5 + 0.5 }", "1.0\n"),
        ("Bool { 1 < 2 }", "true\n"),
        ("String { \"a b\" }", "a b\n"),
        ("Unit { }", ""),
    ] {
        let o = on("run", &format!("module t; fn main() -> {main}"));
        assert_eq!((o.code, &*o.out, &*o.err), (0, expected, ""), "{main}");
    }
}

#[test]
fn errors_show_the_source_and_have_distinct_exit_codes() {
    let o = on("run", "module t;\nfn main() -> I64 {\n  1 + 2.0\n}\n");
    let expected = "error[NEXA-TYPE-0001]: Expected I64, found F64\n \
                    --> -:3:7\n  \
                    |\n\
                    3 |   1 + 2.0\n  \
                    |       ^^^\n";
    assert_eq!((o.code, &*o.out, &*o.err), (3, "", expected));
    for (source, code, name) in [
        ("module t", 1, "NEXA-PARSE-0001"),
        ("module t; fn main() -> I64 { x }", 1, "NEXA-NAME-0001"),
        ("module t; fn main() -> I64 { 1 / 0 }", 4, "NEXA-ARITH-0002"),
        ("module t;", 4, "NEXA-NAME-0001"),
    ] {
        let o = on("run", source);
        assert_eq!((o.code, &*o.out), (code, ""), "{source}");
        assert!(o.err.contains(name), "{}", o.err);
    }
}

#[test]
fn related_places_are_shown() {
    let o = on(
        "check",
        "module t;\nfn f() -> Unit { }\nfn f() -> Unit { }\n",
    );
    assert_eq!(o.code, 1);
    assert!(o.err.contains("--> -:3:4"), "{}", o.err);
    assert!(
        o.err.contains("note: First declaration\n --> -:2:4"),
        "{}",
        o.err
    );
}

#[test]
fn source_cannot_control_the_terminal() {
    let source = "module t; fn main() -> I64 { \"\u{1b}[31m\u{202e}\" b }";
    let o = on("run", source);
    assert_eq!(o.code, 1);
    assert!(!o.err.contains('\u{1b}') && !o.err.contains('\u{202e}'));
    let name = on("run", "module t; fn main() -> I64 { 1 \"\u{1b}[2J\" }");
    assert!(name.err.contains("found") && !name.err.contains('\u{1b}'));
}

#[test]
fn long_lines_are_cut_around_the_error() {
    let padding = " ".repeat(5_000);
    let source = format!("module t; fn main() -> I64 {{{padding}oops{padding}}}");
    let o = on("check", &source);
    let lines: Vec<_> = o.err.lines().collect();
    assert!(lines.iter().all(|l| l.len() < 130), "{}", o.err);
    let column = lines[4].find('^').unwrap();
    assert_eq!(&lines[3][column..column + 4], "oops");
    assert_eq!(lines[4].matches('^').count(), 4);
}

#[test]
fn every_error_place_can_be_shown() {
    // An empty span at the end, an error on a blank line, and a multi-line span.
    for source in [
        "",
        "module t; fn f() -> I64 { 1\n\n\n",
        "module t;\r\nfn main() -> I64 {\r\n  1 / (0 +\r\n  0)\r\n}",
        "module t; // \u{e9}\u{e9}\n\u{e9}",
    ] {
        let o = on("run", source);
        assert!(o.code == 1 || o.code == 4, "{source:?}: {}", o.err);
        assert!(o.err.contains("^"), "{source:?}: {}", o.err);
        assert!(!o.err.contains('\r'));
    }
}

#[test]
fn check_handles_several_files_and_reports_the_first_failure() {
    let good = File::new("good", "module t;\n");
    let bad = File::new("bad", "module t; fn f() -> I64 { true }");
    let worse = File::new("worse", "module");
    let o = nexa(&["check", good.path(), bad.path(), worse.path()]);
    assert_eq!(o.code, 3);
    assert!(o.out.contains("good.nx: no errors") && o.err.contains("NEXA-PARSE-0001"));
}

#[test]
fn json_is_one_line_per_file() {
    let good = File::new("json-good", "module t; fn main() -> I64 { 1 }");
    let bad = File::new("json-bad", "module t; fn main() -> I64 { 1 / 0 }");
    let o = nexa(&["check", "--json", good.path(), bad.path()]);
    assert_eq!((o.code, o.out.lines().count(), &*o.err), (0, 2, ""));
    assert!(
        o.out
            .lines()
            .all(|l| l.starts_with('{') && l.contains("\"status\":\"checked\""))
    );
    let o = nexa(&["run", "--json", bad.path()]);
    assert_eq!((o.code, &*o.err), (4, ""));
    assert!(o.out.contains("\"status\":\"failed\",\"diagnostics\":[{"));
}

#[test]
fn fmt_rewrites_files_only_when_asked_and_needed() {
    let messy = "module t;fn f()->I64{1}";
    let tidy = "module t;\n\nfn f() -> I64 {\n  1\n}\n";
    let file = File::new("fmt", messy);

    let o = nexa(&["fmt", "--check", file.path()]);
    assert_eq!((o.code, file.text()), (1, messy.to_string()));
    let o = nexa(&["fmt", "--stdout", file.path()]);
    assert_eq!((o.code, &*o.out, file.text()), (0, tidy, messy.to_string()));
    let o = nexa(&["fmt", file.path()]);
    assert_eq!((o.code, file.text()), (0, tidy.to_string()));
    assert!(o.out.starts_with("formatted "));
    let o = nexa(&["fmt", file.path()]);
    assert_eq!((o.code, &*o.out), (0, ""));
    assert_eq!(nexa(&["fmt", "--check", file.path()]).code, 0);
    assert_eq!(on("fmt", messy).out, tidy);
}

#[test]
fn fmt_leaves_invalid_and_read_only_files_alone() {
    let file = File::new("fmt-invalid", "module t; fn");
    let o = nexa(&["fmt", file.path()]);
    assert_eq!((o.code, file.text()), (1, "module t; fn".to_string()));

    let file = File::new("fmt-read-only", "module   t;");
    let mut permissions = std::fs::metadata(&file.0).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file.0, permissions.clone()).unwrap();
    let o = nexa(&["fmt", file.path()]);
    assert_eq!((o.code, file.text()), (5, "module   t;".to_string()));
    // Writable again, so that the file can be removed.
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&file.0, permissions).unwrap();

    let parent = file.0.parent().unwrap();
    let prefix = format!("nexa-cli-{}-fmt", std::process::id());
    let left = std::fs::read_dir(parent).unwrap().filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        let name = name.to_string_lossy();
        name.starts_with(&prefix) && name.ends_with(".tmp")
    });
    assert_eq!(left.count(), 0, "a temporary file was left behind");
}

#[test]
fn limits_can_be_changed() {
    let source = "module t; fn f(n: I64) -> I64 { f(n + 1) } fn main() -> I64 { f(0) }";
    let o = nexa_with(&["run", "--limit", "max_call_depth=20", "-"], source);
    assert_eq!(o.code, 4);
    assert!(o.err.contains("max_call_depth = 20"), "{}", o.err);
    let o = nexa_with(&["check", "--limit", "max_tokens=5", "-"], source);
    assert_eq!(o.code, 1);
    assert!(o.err.contains("max_tokens = 5"), "{}", o.err);
}

#[test]
fn wrong_usage_is_explained() {
    for arguments in [
        &["walk"][..],
        &["run"],
        &["run", "a.nx", "b.nx"],
        &["run", "--fast", "a.nx"],
        &["run", "--check", "a.nx"],
        &["run", "--limit", "a.nx"],
        &["run", "--limit", "max_calls=-1", "a.nx"],
        &["run", "--limit", "max_fun=1", "a.nx"],
        &["fmt", "--check", "--stdout", "a.nx"],
    ] {
        let o = nexa(arguments);
        assert_eq!((o.code, &*o.out), (2, ""), "{arguments:?}");
        assert!(o.err.starts_with("error: ") && o.err.contains("nexa help"));
    }
    assert_eq!(nexa(&["run", "does-not-exist.nx"]).code, 5);
    for arguments in [&[][..], &["help"], &["--help"], &["run", "--help"]] {
        let o = nexa(arguments);
        assert!(
            o.code == 0 && o.out.contains("Usage:\n  nexa "),
            "{arguments:?}"
        );
    }
    assert!(nexa(&["--version"]).out.starts_with("nexa 0."));
}
