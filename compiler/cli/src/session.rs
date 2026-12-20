//! What an interactive session remembers and how it evaluates input. Nothing here
//! touches the terminal.
//!
//! Grammar v0.1 only has whole modules. Each input is therefore placed in a module
//! together with everything defined before, and that module is checked and run like
//! any other program. The session adds no rules of its own to the language.

use std::sync::atomic::AtomicBool;

use nexa::ast::{Item, StatementKind as AstStatement};
use nexa::hir::{StatementKind, Type};
use nexa::{
    Diagnostic, Location, Options, Span, Value, check, execute, format, parse, printable, render,
};

/// Name of the function that holds the input.
const ENTRY: &str = "nexa_session_input";

#[derive(Clone, Debug, PartialEq)]
struct Definition {
    name: String,
    text: String,
}

#[derive(Default)]
pub struct Session {
    functions: Vec<Definition>,
    /// `let` statements in order. They are evaluated again for every input, which
    /// gives the same values, because programs have no side effects.
    variables: Vec<Definition>,
    /// The last expression and its type, for `save`.
    last: Option<(String, Type)>,
}

/// One line of an answer.
#[derive(Debug, PartialEq)]
pub enum Reply {
    /// A value, with its type.
    Value(String, &'static str),
    Note(String),
}

/// Replies, or an error text that is ready to show.
pub type Answer = Result<Vec<Reply>, String>;

/// A module made of pieces, which remembers where each piece came from.
#[derive(Default)]
struct Source {
    text: String,
    pieces: Vec<(usize, usize, String)>,
}

impl Source {
    fn piece(&mut self, label: &str, text: &str) {
        let start = self.text.len();
        self.text.push_str(text);
        self.pieces.push((start, self.text.len(), label.into()));
        self.text.push('\n');
    }

    /// Shows a diagnostic against the piece it belongs to, as the user wrote it.
    fn explain(&self, mut d: Diagnostic) -> String {
        let Location::Span(span) = d.location else {
            return render(&d, "session", self.text.as_bytes());
        };
        let found = self.pieces.iter().rev().find(|p| p.0 <= span.start);
        let Some((start, end, label)) = found else {
            return render(&d, "session", self.text.as_bytes());
        };
        if span.start > *end {
            // The module's own text after the input, such as its closing brace.
            let found = d.message.rfind(", found ").unwrap_or(d.message.len());
            d.message.truncate(found);
            d.message.push_str(", found end of input");
        }
        let shift = |at: usize| at.clamp(*start, *end) - start;
        let place = |span: Span| Span {
            start: shift(span.start),
            end: shift(span.end),
        };
        d.location = Location::Span(place(span));
        d.related.retain(|r| r.0.start >= *start && r.0.end <= *end);
        d.related.iter_mut().for_each(|r| r.0 = place(r.0));
        render(&d, label, &self.text.as_bytes()[*start..*end])
    }
}

/// Input split into its parts.
struct Parts {
    variables: Vec<Definition>,
    /// Everything that is not a `let`, or nothing.
    body: String,
    has_value: bool,
}

pub fn show(value: &Value) -> String {
    match value {
        Value::Unit => "()".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::I64(value) => value.to_string(),
        Value::F64(value) => format!("{value:?}"),
        Value::String(value) => format!("\"{}\"", printable(value)),
    }
}

/// Whether Enter should start a new line because a bracket is still open.
pub fn is_incomplete(text: &str) -> bool {
    let mut depth = 0i64;
    for line in text.lines() {
        let mut characters = line.chars().peekable();
        let mut in_string = false;
        while let Some(c) = characters.next() {
            match c {
                '\\' if in_string => drop(characters.next()),
                '"' => in_string = !in_string,
                _ if in_string => {}
                '/' if characters.peek() == Some(&'/') => break,
                '{' | '(' => depth += 1,
                '}' | ')' => depth -= 1,
                _ => {}
            }
        }
    }
    depth > 0
}

/// The first line of code, skipping blank lines and comments.
fn first_code(text: &str) -> &str {
    let mut lines = text.lines().map(str::trim_start);
    lines
        .find(|l| !l.is_empty() && !l.starts_with("//"))
        .unwrap_or("")
}

fn starts_with_word(text: &str, word: &str) -> bool {
    let rest = text.strip_prefix(word);
    rest.is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// Replaces a definition of the same name in place, or adds a new one.
fn define(list: &mut Vec<Definition>, new: Definition) {
    match list.iter_mut().find(|d| d.name == new.name) {
        Some(old) => *old = new,
        None => list.push(new),
    }
}

impl Session {
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty() && self.variables.is_empty()
    }

    /// Names that can be completed in code.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let all = self.functions.iter().chain(&self.variables);
        all.map(|d| &*d.name)
    }

    /// The definitions as the user wrote them.
    pub fn listing(&self) -> String {
        let all = self.functions.iter().chain(&self.variables);
        let texts: Vec<_> = all.map(|d| printable_lines(&d.text)).collect();
        texts.join("\n")
    }

    /// Evaluates definitions, statements, or an expression.
    pub fn evaluate(&mut self, input: &str, cancel: &AtomicBool) -> Answer {
        let code = first_code(input);
        if code.is_empty() {
            return Ok(Vec::new());
        }
        if starts_with_word(code, "module") {
            return Err("error: this is a whole program\n  \
                        Save it to a file and use /run, or enter only its functions.\n"
                .into());
        }
        if starts_with_word(code, "use") {
            return Err("error: imports are not available yet\n".into());
        }
        if starts_with_word(code, "fn") {
            return self.define_functions("input", input);
        }
        self.run_statements(input, cancel)
    }

    /// Adds the functions of a file to the session.
    pub fn load(&mut self, file: &str, source: &[u8]) -> Answer {
        let module = match parse(source, &Options::default()) {
            Ok(module) => module,
            Err(d) => return Err(render(&d, file, source)),
        };
        let text = std::str::from_utf8(source).unwrap_or_default();
        let functions = functions_of(&module.items, text, module_header_end(text, &module));
        self.add_functions(file, functions?)
    }

    fn define_functions(&mut self, label: &str, input: &str) -> Answer {
        let mut source = Source {
            text: "module session;\n".into(),
            ..Source::default()
        };
        let start = source.text.len();
        source.piece(label, input);
        let module = match parse(source.text.as_bytes(), &Options::default()) {
            Ok(module) => module,
            Err(d) => return Err(source.explain(*d)),
        };
        let functions = functions_of(&module.items, &source.text, start)?;
        self.add_functions(label, functions)
    }

    fn add_functions(&mut self, label: &str, new: Vec<Definition>) -> Answer {
        let mut functions = self.functions.clone();
        let names: Vec<_> = new.iter().map(|d| d.name.clone()).collect();
        new.into_iter().for_each(|d| define(&mut functions, d));
        let source = module(&functions, &self.variables, &names, label, "", "Unit");
        let program = match parse(source.text.as_bytes(), &Options::default())
            .and_then(|module| check(&module))
        {
            Ok(program) => program,
            Err(d) => return Err(source.explain(*d)),
        };
        let replies = program.functions.iter().filter(|f| names.contains(&f.name));
        let replies = replies.map(|f| {
            let parameters = f.locals[..f.parameter_count].iter();
            let types: Vec<_> = parameters.map(|p| p.ty.as_str()).collect();
            let (types, result) = (types.join(", "), f.return_type.as_str());
            Reply::Note(format!("defined {}({types}) -> {result}", f.name))
        });
        let replies = replies.collect();
        self.functions = functions;
        Ok(replies)
    }

    fn run_statements(&mut self, input: &str, cancel: &AtomicBool) -> Answer {
        let parts = split(input)?;
        let new: Vec<_> = parts.variables.iter().map(|d| d.name.clone()).collect();
        let mut variables = self.variables.clone();
        let parts_variables = parts.variables;
        parts_variables
            .into_iter()
            .for_each(|d| define(&mut variables, d));

        let mut replies = Vec::new();
        // Show each new variable, and find run-time errors before keeping it.
        for name in &new {
            let (value, _) = self.value(&variables, &new, name, true, cancel)?;
            replies.push(Reply::Note(format!("{name} = {}", show(&value))));
        }
        if !parts.body.is_empty() {
            let (value, of) = self.value(&variables, &new, &parts.body, parts.has_value, cancel)?;
            if parts.has_value {
                replies.push(Reply::Value(show(&value), of.as_str()));
                self.last = Some((parts.body, of));
            }
        }
        self.variables = variables;
        Ok(replies)
    }

    /// The type of an expression, without running it.
    pub fn type_of(&self, input: &str) -> Result<Type, String> {
        let parts = split(input)?;
        if !parts.variables.is_empty() || !parts.has_value {
            return Err("error: enter one expression\n".into());
        }
        self.infer(&self.variables, &[], &parts.body)
    }

    fn infer(
        &self,
        variables: &[Definition],
        new: &[String],
        expression: &str,
    ) -> Result<Type, String> {
        // As a statement, an expression may have any type.
        let closed = format!("{expression}\n;");
        let source = module(&self.functions, variables, new, "input", &closed, "Unit");
        let program = parse(source.text.as_bytes(), &Options::default())
            .and_then(|module| check(&module))
            .map_err(|d| source.explain(*d))?;
        let entry = program.functions.last().expect("the entry function");
        Ok(match entry.body.statements.last().map(|s| &s.kind) {
            Some(StatementKind::Expression(e)) => e.ty,
            _ => Type::Unit,
        })
    }

    /// Runs `body`, which is an expression or, without a value, statements.
    fn value(
        &self,
        variables: &[Definition],
        new: &[String],
        body: &str,
        has_value: bool,
        cancel: &AtomicBool,
    ) -> Result<(Value, Type), String> {
        let of = match has_value {
            true => self.infer(variables, new, body)?,
            false => Type::Unit,
        };
        let source = module(&self.functions, variables, new, "input", body, of.as_str());
        let options = Options {
            entry: ENTRY,
            cancel: Some(cancel),
            ..Options::default()
        };
        match execute(source.text.as_bytes(), &options) {
            Ok(value) => Ok((value, of)),
            Err(d) => Err(source.explain(*d)),
        }
    }

    /// Whether `program` has no place for the variables, because `main` is taken.
    pub fn loses_variables(&self) -> bool {
        !self.variables.is_empty() && self.has_main()
    }

    fn has_main(&self) -> bool {
        self.functions.iter().any(|f| f.name == "main")
    }

    /// The session as a program. `main` gives the last value, unless the user has
    /// defined a `main` of their own.
    pub fn program(&self) -> Result<String, String> {
        let mut text = String::from("module session;\n");
        for f in &self.functions {
            text += &format!("{}\n", f.text);
        }
        if !self.has_main() {
            let (body, of) = match &self.last {
                Some((body, of)) => (&**body, of.as_str()),
                None => ("", "Unit"),
            };
            text += &format!("fn main() -> {of} {{\n");
            for v in &self.variables {
                text += &format!("{}\n", v.text);
            }
            text += &format!("{body}\n}}\n");
        }
        let checked = parse(text.as_bytes(), &Options::default()).and_then(|m| check(&m));
        checked.map_err(|d| {
            let shown = render(&d, "session", text.as_bytes());
            format!(
                "{shown}The last expression no longer fits the definitions. Evaluate one first.\n"
            )
        })?;
        format(text.as_bytes(), &Options::default())
            .map_err(|d| render(&d, "session", text.as_bytes()))
    }
}

fn printable_lines(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(printable).collect();
    lines.join("\n")
}

fn module_header_end(text: &str, module: &nexa::ast::Module) -> usize {
    let name = module.path.last().map_or(0, |n| n.span.end);
    text[name..].find(';').map_or(text.len(), |i| name + i + 1)
}

/// Cuts functions out of `text`, each with the comments before it.
fn functions_of(items: &[Item], text: &str, mut from: usize) -> Result<Vec<Definition>, String> {
    let mut functions = Vec::new();
    for item in items {
        let Item::Function(f) = item else {
            return Err("error: imports are not available yet\n".into());
        };
        let end = f.node.span.end;
        functions.push(Definition {
            name: f.name.text.to_string(),
            text: text[from..end].trim().to_string(),
        });
        from = end;
    }
    Ok(functions)
}

/// Builds the module for an input. Definitions named in `new` carry its label.
fn module(
    functions: &[Definition],
    variables: &[Definition],
    new: &[String],
    label: &str,
    body: &str,
    result: &str,
) -> Source {
    let mut source = Source {
        text: "module session;\n".into(),
        ..Source::default()
    };
    let named = |d: &Definition, kind| match new.contains(&d.name) {
        true => label.to_string(),
        false => format!("{kind} {}", d.name),
    };
    for f in functions {
        source.piece(&named(f, "fn"), &f.text);
    }
    source.text += &format!("fn {ENTRY}() -> {result} {{\n");
    for v in variables {
        source.piece(&named(v, "let"), &v.text);
    }
    source.piece(label, body);
    source.text += "}\n";
    source
}

/// Separates `let` statements from the rest of an input.
fn split(input: &str) -> Result<Parts, String> {
    let wrap = |input: &str| {
        let mut source = Source {
            text: format!("module session;\nfn {ENTRY}() -> Unit {{\n"),
            ..Source::default()
        };
        source.piece("input", input);
        source.text += "}\n";
        source
    };
    let options = Options::default();
    let mut source = wrap(input);
    if let Err(d) = parse(source.text.as_bytes(), &options) {
        // The semicolon after a single statement may be left out.
        let closed = wrap(&format!("{input}\n;"));
        if parse(closed.text.as_bytes(), &options).is_err() {
            return Err(source.explain(*d));
        }
        source = closed;
    }
    let module = parse(source.text.as_bytes(), &options).expect("parsed above");
    let [Item::Function(entry)] = &module.items[..] else {
        return Err("error: enter definitions and expressions separately\n".into());
    };
    let text = |span: Span| source.text[span.start..span.end].to_string();
    let mut parts = Parts {
        variables: Vec::new(),
        body: String::new(),
        has_value: entry.body.tail.is_some(),
    };
    for statement in &entry.body.statements {
        match &statement.kind {
            AstStatement::Let { name, .. } => parts.variables.push(Definition {
                name: name.text.to_string(),
                text: text(statement.node.span),
            }),
            AstStatement::Return(_) => {
                return Err("error: 'return' works only inside a function\n".into());
            }
            _ => parts.body += &format!("{}\n", text(statement.node.span)),
        }
    }
    if let Some(tail) = &entry.body.tail {
        parts.body += &text(tail.node.span);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn ask(session: &mut Session, input: &str) -> Vec<String> {
        match session.evaluate(input, &AtomicBool::new(false)) {
            Ok(replies) => replies
                .into_iter()
                .map(|r| match r {
                    Reply::Value(value, of) => format!("{value} {of}"),
                    Reply::Note(note) => note,
                })
                .collect(),
            Err(e) => panic!("{input}:\n{e}"),
        }
    }

    #[track_caller]
    fn fail(session: &mut Session, input: &str) -> String {
        session
            .evaluate(input, &AtomicBool::new(false))
            .expect_err(input)
    }

    #[test]
    fn expressions_give_values_with_their_types() {
        let s = &mut Session::default();
        for (input, expected) in [
            ("1 + 2 * 3", "7 I64"),
            ("7.0 / 2.0", "3.5 F64"),
            ("1 < 2", "true Bool"),
            ("\"a\\nb\"", "\"a\u{fffd}b\" String"),
            ("if true { 1 } else { 2 } // note", "1 I64"),
            ("-9223372036854775808", "-9223372036854775808 I64"),
        ] {
            assert_eq!(ask(s, input), [expected], "{input}");
        }
        assert!(ask(s, "").is_empty() && ask(s, "// only a note").is_empty());
        assert!(ask(s, "1 + 1;").is_empty());
        assert!(ask(s, "for i in 0..3 { }").is_empty());
    }

    #[test]
    fn definitions_are_remembered_and_can_be_replaced() {
        let s = &mut Session::default();
        assert_eq!(ask(s, "let x = 2"), ["x = 2"]);
        assert_eq!(ask(s, "let y: I64 = x * 10;"), ["y = 20"]);
        assert_eq!(
            ask(s, "let z = 1; let w = z + y; w + 1"),
            ["z = 1", "w = 21", "22 I64"]
        );
        let double = "// twice\nfn double(a: I64) -> I64 { a * 2 }";
        assert_eq!(ask(s, double), ["defined double(I64) -> I64"]);
        assert_eq!(ask(s, "double(y)"), ["40 I64"]);
        // A new value also reaches what was computed from it.
        assert_eq!(ask(s, "let x = 5"), ["x = 5"]);
        assert_eq!(ask(s, "y"), ["50 I64"]);
        ask(s, "fn double(a: I64) -> I64 { a + a + 1 }");
        assert_eq!(ask(s, "double(1)"), ["3 I64"]);
        assert_eq!(
            s.names().collect::<Vec<_>>(),
            ["double", "x", "y", "z", "w"]
        );
    }

    #[test]
    fn a_failed_input_changes_nothing() {
        let s = &mut Session::default();
        ask(s, "let x = 1");
        ask(s, "fn f() -> I64 { 1 }");
        let before = s.listing();
        for input in [
            "let x = 1 / 0",
            "let y = true + 1",
            "let a = 1; let b = nothing",
            "fn f() -> Bool { 2 }",
            "fn g() -> I64 { missing() }",
            "let x = x + 1",
        ] {
            fail(s, input);
            assert_eq!(s.listing(), before, "{input}");
        }
        // A changed function must still fit what uses it.
        ask(s, "let y = f() + 1");
        let e = fail(s, "fn f() -> Bool { true }");
        assert!(e.contains("--> let y:1:"), "{e}");
    }

    #[test]
    fn errors_point_into_the_input() {
        let s = &mut Session::default();
        let e = fail(s, "1 + 2.0");
        assert!(
            e.contains("--> input:1:5") && e.contains("1 | 1 + 2.0\n"),
            "{e}"
        );
        let e = fail(s, "let a = 1;\n  1 / 0");
        assert!(e.contains("NEXA-ARITH-0002") && e.contains("1 / 0"), "{e}");
        for input in ["1 +", "let x =", "let"] {
            let e = fail(s, input);
            assert!(e.contains("found end of input"), "{input}: {e}");
            assert!(!e.contains(ENTRY), "{e}");
        }
        assert!(fail(s, "1 2").contains("found '2'"));
        assert!(fail(s, "fn f( { }").contains("--> input:1:7"));
        ask(s, "fn half(a: I64) -> I64 { a / 0 }");
        assert!(fail(s, "half(1)").contains("--> fn half:1:26"));
        // Closing the hidden function early does not escape from it.
        fail(s, "1 } fn evil() -> I64 { 2");
        assert!(s.names().all(|n| n != "evil"));
    }

    #[test]
    fn some_inputs_get_a_hint() {
        let s = &mut Session::default();
        assert!(fail(s, "module t; fn main() -> I64 { 1 }").contains("/run"));
        assert!(fail(s, "use a.b;").contains("imports"));
        assert!(fail(s, "return 1;").contains("return"));
        assert_eq!(ask(s, "let fnord = 1"), ["fnord = 1"]);
        assert_eq!(ask(s, "fnord"), ["1 I64"]);
    }

    #[test]
    fn types_are_found_without_running() {
        let s = &mut Session::default();
        ask(s, "let x = 1.5");
        assert_eq!(s.type_of("x * 2.0"), Ok(Type::F64));
        assert_eq!(s.type_of("1 / 0"), Ok(Type::I64));
        assert!(s.type_of("let y = 1").is_err() && s.type_of("y").is_err());
    }

    #[test]
    fn files_can_be_loaded_and_sessions_saved() {
        let s = &mut Session::default();
        let file = b"// head\nmodule a;\n// adds\nfn add(a: I64, b: I64) -> I64 { a + b }\nfn main() -> I64 { add(1, 2) }";
        assert_eq!(s.load("a.nx", file).unwrap().len(), 2);
        assert_eq!(ask(s, "main() + add(1, 1)"), ["5 I64"]);
        assert!(s.listing().starts_with("// adds\nfn add"));

        let s = &mut Session::default();
        ask(s, "fn add(a: I64, b: I64) -> I64 { a + b }");
        ask(s, "let x = 4");
        ask(s, "add(x, 1)");
        let program = s.program().unwrap();
        assert_eq!(
            program,
            "module session;\n\nfn add(a: I64, b: I64) -> I64 {\n  a + b\n}\n\n\
             fn main() -> I64 {\n  let x = 4;\n  add(x, 1)\n}\n"
        );
        let value = execute(program.as_bytes(), &Options::default());
        assert_eq!(value, Ok(Value::I64(5)));
    }

    #[test]
    fn a_run_can_be_stopped() {
        let s = &mut Session::default();
        let e = s.evaluate("for i in 0..9 { }", &AtomicBool::new(true));
        assert!(e.unwrap_err().contains("stopped"));
    }

    #[test]
    fn open_brackets_continue_the_input() {
        for text in ["fn f() -> I64 {", "(1 +", "f(1, { \"}\" ", "{ // }"] {
            assert!(is_incomplete(text), "{text}");
        }
        for text in ["1 +", "fn f() { }", "\"(\"", "// (", ")", "\"\\\"(\""] {
            assert!(!is_incomplete(text), "{text}");
        }
    }
}
