//! Bounded, deterministic fuzz tests of the parser, formatter, and type checker.
//!
//! `NEXA_FUZZ_ITERATIONS` and `NEXA_FUZZ_SEED` select a longer or different run.
//! A failure prints the source that caused it.

use std::path::Path;

use nexa::{Diagnostic, Location, Options, check, format, parse};

/// SplitMix64: small, fast, and good enough for test data.
struct Random(u64);

impl Random {
    fn new(stream: u64) -> Self {
        Random(setting("NEXA_FUZZ_SEED", 1).wrapping_mul(0x1_0000_0001) ^ (stream << 48))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<'t>(&mut self, items: &[&'t str]) -> &'t str {
        items[self.below(items.len())]
    }
}

fn setting(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(text) => text.parse().expect("the setting must be a number"),
        Err(_) => default,
    }
}

fn iterations() -> u64 {
    setting("NEXA_FUZZ_ITERATIONS", 3_000)
}

/// Prints the current input if the test panics, including inside the compiler.
struct Input<'s>(&'s [u8]);

impl Drop for Input<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("failing source:\n{}\n", String::from_utf8_lossy(self.0));
            eprintln!("as bytes: {:?}", self.0);
        }
    }
}

/// The syntax tree as JSON without positions or comments.
fn tree(source: &[u8]) -> String {
    let json = parse(source, &Options::default())
        .unwrap_or_else(|d| panic!("{d:?}"))
        .to_json();
    let mut rest = &json[..json.rfind(",\"comments\":").unwrap()];
    let mut tree = String::new();
    while let Some(i) = rest.find("\"span\":[") {
        tree.push_str(&rest[..i]);
        rest = &rest[i..][rest[i..].find(']').unwrap() + 1..];
    }
    tree + rest
}

fn check_diagnostic(source: &[u8], d: &Diagnostic) {
    let Location::Span(span) = d.location else {
        panic!("no span: {d:?}")
    };
    assert!(span.start <= span.end && span.end <= source.len(), "{d:?}");
    let before = std::str::from_utf8(&source[..span.start]);
    assert!(before.is_ok(), "span starts inside a character: {d:?}");
    assert!(d.message.len() < 400, "unbounded message");
}

/// Checks everything that must hold for any input. Returns whether it was parsed.
fn check_any(source: &[u8]) -> bool {
    let _input = Input(source);
    let options = Options::default();
    let result = parse(source, &options);
    match (&result, parse(source, &options)) {
        (Ok(a), Ok(b)) => assert_eq!(a.to_json(), b.to_json()),
        (Err(a), Err(b)) => assert_eq!(*a, b),
        _ => panic!("outcome differs between runs"),
    }
    match &result {
        Err(d) => {
            check_diagnostic(source, d);
            false
        }
        Ok(_) => {
            let once = format(source, &options).expect("parsed source can be formatted");
            let twice = format(once.as_bytes(), &options).expect("formatted source is valid");
            assert_eq!(once, twice, "formatting is not idempotent");
            assert_eq!(
                tree(source),
                tree(once.as_bytes()),
                "formatting changed the tree"
            );
            check_types(source, once.as_bytes());
            true
        }
    }
}

/// Checking ends normally, and formatting does not change its outcome.
fn check_types(source: &[u8], formatted: &[u8]) {
    let outcome = |source| {
        let module = parse(source, &Options::default()).unwrap();
        let result = check(&module);
        if let Err(d) = &result {
            check_diagnostic(source, d);
        }
        result
            .map(|p| p.functions.len())
            .map_err(|d| (d.code, d.message))
    };
    assert_eq!(outcome(source), outcome(formatted));
}

const NAMES: &[&str] = &[
    "a",
    "b",
    "x1",
    "long_name",
    "é",
    "cafe\u{301}",
    "变量",
    "whiles",
];
const TYPES: &[&str] = &["Bool", "I64", "F64", "String", "Unit"];
const ATOMS: &[&str] = &[
    "0",
    "1_000",
    "9223372036854775807",
    "1.5",
    "0.0",
    "true",
    "false",
    "\"\"",
    "\"a // b\"",
    "\"\\\"\\\\\\n\"",
];
/// Operators by precedence level, loosest first, as listed in PRD 02 section 4.
const LEVELS: &[&[&str]] = &[
    &["or"],
    &["and"],
    &["==", "!=", "<", "<=", ">", ">="],
    &["+", "-"],
    &["*", "/", "%"],
];
const UNARY: usize = 5;
const PRIMARY: usize = 6;

/// Builds a valid program twice: with only the parentheses precedence requires,
/// and with parentheses around every operation. Both must give the same tree.
struct Generator {
    random: Random,
    minimal: Vec<String>,
    full: Vec<String>,
}

impl Generator {
    fn both(&mut self, token: &str) {
        self.minimal.push(token.into());
        self.full.push(token.into());
    }

    fn all(&mut self, tokens: &str) {
        tokens.split(' ').for_each(|t| self.both(t));
    }

    fn name(&mut self) {
        let name = self.random.pick(NAMES);
        self.both(name);
    }

    fn type_name(&mut self) {
        match self.random.below(12) {
            0 => {
                self.all("Array <");
                self.type_name();
                if self.random.one_in(3) {
                    self.all(", 3");
                }
                return self.both(">");
            }
            1 => {
                self.all("Result <");
                self.type_name();
                self.both(",");
                self.type_name();
                return self.both(">");
            }
            2 => return self.all("Quantity < F64 , 1 / a * b / a >"),
            3 => return self.name(),
            _ => {}
        }
        let name = self.random.pick(TYPES);
        self.both(name);
    }

    fn module(&mut self) {
        self.both("module");
        self.name();
        if self.random.one_in(3) {
            self.both(".");
            self.name();
        }
        self.both(";");
        for i in 0..self.random.below(4) {
            if self.random.one_in(4) {
                self.both("use");
                self.name();
                if self.random.one_in(2) {
                    self.both("as");
                    self.name();
                }
                self.both(";");
                continue;
            }
            match self.random.below(8) {
                0 => {
                    let word = self.random.pick(&["unit", "currency"]);
                    self.all(&format!("{word} u{i} , w{i} ;"));
                    continue;
                }
                1 => {
                    self.all(&format!("record r{i} {{"));
                    self.members(|g| {
                        g.name();
                        g.both(":");
                        g.type_name();
                    });
                    continue;
                }
                2 => {
                    self.all(&format!("enum e{i} {{"));
                    self.members(|g| {
                        g.name();
                        if g.random.one_in(2) {
                            g.both("(");
                            g.type_name();
                            g.both(")");
                        }
                    });
                    continue;
                }
                _ => {}
            }
            self.all(&format!("fn f{i} ("));
            for p in 0..self.random.below(3) {
                if p > 0 {
                    self.both(",");
                }
                self.name();
                self.both(":");
                self.type_name();
            }
            self.all(") ->");
            self.type_name();
            self.block(4);
        }
    }

    /// One to three items, a comma between them and perhaps after them, and `}`.
    fn members(&mut self, mut item: impl FnMut(&mut Self)) {
        let count = 1 + self.random.below(3);
        for i in 0..count {
            item(self);
            if i + 1 < count || self.random.one_in(2) {
                self.both(",");
            }
        }
        self.both("}");
    }

    fn matching(&mut self, depth: usize) {
        self.both("match");
        self.expression(0, depth);
        self.both("{");
        self.members(|g| {
            let pattern = ["_", "a", "None", "Some ( b )", "x1 ( _ , a )"];
            let pattern = g.random.pick(&pattern);
            g.all(pattern);
            g.both("=>");
            match g.random.one_in(2) {
                true => g.block(depth),
                false => g.expression(0, depth),
            }
        });
    }

    fn block(&mut self, depth: usize) {
        self.both("{");
        for _ in 0..self.random.below(3) {
            match self.random.below(7) {
                0 => {
                    let word = self.random.pick(&["let", "var"]);
                    self.both(word);
                    self.name();
                    if self.random.one_in(2) {
                        self.both(":");
                        self.type_name();
                    }
                    self.both("=");
                    self.expression(0, depth);
                    self.both(";");
                }
                1 => {
                    self.both("return");
                    if self.random.one_in(2) {
                        self.expression(0, depth);
                    }
                    self.both(";");
                }
                2 if depth > 0 => {
                    self.both("for");
                    self.name();
                    self.both("in");
                    self.expression(0, depth);
                    self.both("..");
                    self.expression(0, depth);
                    self.block(depth - 1);
                }
                3 => {
                    self.name();
                    match self.random.below(4) {
                        0 => {
                            self.both("[");
                            self.expression(0, depth);
                            if self.random.one_in(3) {
                                self.both(",");
                                self.expression(0, depth);
                            }
                            self.both("]");
                        }
                        1 => {
                            self.both(".");
                            self.name();
                        }
                        _ => {}
                    }
                    self.both("=");
                    self.expression(0, depth);
                    self.both(";");
                }
                4 if depth > 0 => {
                    self.both("for");
                    self.name();
                    self.both("in");
                    self.expression(0, depth);
                    self.block(depth - 1);
                }
                5 if depth > 0 && self.random.one_in(3) => {
                    self.matching(depth - 1);
                    self.all("return ;");
                }
                5 if depth > 0 => {
                    self.both("if");
                    self.expression(0, depth);
                    self.block(depth - 1);
                    if self.random.one_in(2) {
                        self.both("else");
                        self.block(depth - 1);
                        // Anything that starts with `-` or `[` would continue it.
                        self.all("return ;");
                    }
                }
                _ => {
                    self.expression(0, depth);
                    self.both(";");
                }
            }
        }
        if self.random.one_in(2) {
            self.expression(0, depth);
        }
        self.both("}");
    }

    /// Writes an expression that may stand where `level` or tighter is required.
    fn expression(&mut self, level: usize, depth: usize) {
        let own = match depth {
            0 => PRIMARY,
            _ => self.random.below(PRIMARY + 3).min(PRIMARY),
        };
        if own == PRIMARY {
            return self.primary(depth);
        }
        let needs_parentheses = own < level;
        if needs_parentheses {
            self.minimal.push("(".into());
        }
        self.full.push("(".into());
        if own == UNARY {
            let operator = self.random.pick(&["-", "not"]);
            self.both(operator);
            self.expression(PRIMARY, depth - 1);
        } else {
            // Left-associative, except that comparisons do not chain.
            let comparison = LEVELS[own][0] == "==";
            self.expression(own + usize::from(comparison), depth - 1);
            let operator = self.random.pick(LEVELS[own]);
            self.both(operator);
            self.expression(own + 1, depth - 1);
        }
        if needs_parentheses {
            self.minimal.push(")".into());
        }
        self.full.push(")".into());
    }

    fn primary(&mut self, depth: usize) {
        match self.random.below(if depth == 0 { 2 } else { 10 }) {
            0 => self.name(),
            1 => {
                let atom = self.random.pick(ATOMS);
                self.both(atom);
            }
            2 => {
                self.name();
                self.both("(");
                for i in 0..self.random.below(3) {
                    if i > 0 {
                        self.both(",");
                    }
                    self.expression(0, depth - 1);
                }
                self.both(")");
            }
            3 => {
                self.both("[");
                let elements = self.random.below(4);
                for i in 0..elements {
                    self.expression(0, depth - 1);
                    if i + 1 < elements || self.random.one_in(3) {
                        self.both(",");
                    }
                }
                self.both("]");
            }
            4 => {
                self.primary(depth - 1);
                self.both("[");
                self.expression(0, depth - 1);
                if self.random.one_in(2) {
                    let separator = self.random.pick(&["..", ","]);
                    self.both(separator);
                    self.expression(0, depth - 1);
                }
                self.both("]");
            }
            5 => self.matching(depth - 1),
            6 => {
                self.name();
                self.both("(");
                for i in 0..1 + self.random.below(2) {
                    if i > 0 {
                        self.both(",");
                    }
                    self.name();
                    self.both("=");
                    self.expression(0, depth - 1);
                }
                self.both(")");
            }
            7 => {
                self.primary(depth - 1);
                self.both(".");
                self.name();
                if self.random.one_in(3) {
                    self.both("(");
                    self.expression(0, depth - 1);
                    self.both(")");
                }
            }
            8 => {
                self.primary(depth - 1);
                self.both("?");
            }
            _ => {
                self.both("if");
                self.expression(0, depth - 1);
                self.block(depth - 1);
                self.both("else");
                self.block(depth - 1);
            }
        }
    }
}

/// Joins tokens with random whitespace and comments. Every gap starts with white
/// space, so tokens never merge with each other or with a comment.
fn scatter(random: &mut Random, tokens: &[String]) -> String {
    let mut source = String::new();
    for token in tokens {
        for _ in 0..=random.below(2) {
            source.push_str(random.pick(&[
                " ",
                " ",
                " ",
                "\t",
                "\n",
                "\r\n",
                "\n\n\n",
                " // note\n",
                " //\r\n",
                "\n// é  \n\n",
            ]));
        }
        source.push_str(token);
    }
    source
}

#[test]
fn generated_programs_parse_and_format() {
    let mut random = Random::new(1);
    let (mut tokens, mut longest) = (0, 0);
    for _ in 0..iterations() {
        let mut generator = Generator {
            random: Random(random.next()),
            minimal: Vec::new(),
            full: Vec::new(),
        };
        generator.module();
        let minimal = scatter(&mut random, &generator.minimal);
        let _input = Input(minimal.as_bytes());
        if let Err(d) = parse(minimal.as_bytes(), &Options::default()) {
            panic!("a valid program was rejected: {d:?}");
        }
        check_any(minimal.as_bytes());
        let full = generator.full.join(" ");
        assert_eq!(
            tree(minimal.as_bytes()),
            tree(full.as_bytes()),
            "precedence differs from:\n{full}"
        );
        tokens += generator.minimal.len();
        longest = longest.max(generator.minimal.len());
    }
    println!("{tokens} tokens, longest program {longest}");
    assert!(longest > 100, "the generator only made small programs");
}

fn corpus() -> Vec<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let folders = ["test-vectors/mvp", "test-vectors/preview1", "examples/mvp"];
    let mut folders: Vec<_> = folders.iter().map(|f| root.join(f)).collect();
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "nx") {
                files.push(path);
            }
        }
    }
    files.sort();
    files.iter().map(|f| std::fs::read(f).unwrap()).collect()
}

#[test]
fn damaged_source_never_breaks_the_front_end() {
    let mut random = Random::new(2);
    let corpus = corpus();
    let (mut parsed, mut rejected) = (0, 0);
    for _ in 0..iterations() * 4 {
        let mut source = corpus[random.below(corpus.len())].clone();
        for _ in 0..=random.below(4) {
            let at = random.below(source.len() + 1);
            let end = (at + random.below(6)).min(source.len());
            match random.below(5) {
                0 => source.insert(at, random.next() as u8),
                1 => drop(source.drain(at..end)),
                2 => {
                    let copy = source[at..end].to_vec();
                    let to = random.below(source.len() + 1);
                    source.splice(to..to, copy);
                }
                3 => {
                    let other = &corpus[random.below(corpus.len())];
                    let from = random.below(other.len());
                    let to = (from + random.below(30)).min(other.len());
                    source.splice(at..at, other[from..to].iter().copied());
                }
                _ => {
                    let token = random.pick(TOKENS).bytes();
                    source.splice(at..end, token);
                }
            }
        }
        match check_any(&source) {
            true => parsed += 1,
            false => rejected += 1,
        }
    }
    println!("parsed {parsed}, rejected {rejected}");
    assert!(parsed > 0 && rejected > parsed);
}

const TOKENS: &[&str] = &[
    "module", "use", "as", "fn", "let", "return", "for", "in", "if", "else", "and", "or", "not",
    "true", "I64", "Unit", "while", "a", "b", "é", "1", "1.5", "1a", "\"s\"", "\"", "\\", "->",
    "..", "==", "<", "=", "(", ")", "{", "}", ":", ";", ",", ".", "+", "-", "*", "%", "//", "\n",
    "@", "\u{feff}", "\u{301}", "\0",
];

#[test]
fn random_tokens_and_bytes_never_break_the_front_end() {
    let mut random = Random::new(3);
    for i in 0..iterations() * 4 {
        let mut source = b"module t; fn f() -> I64 {".to_vec();
        for _ in 0..random.below(40) {
            if i % 4 == 0 {
                source.push(random.next() as u8);
            } else {
                source.extend(random.pick(TOKENS).bytes());
                source.push(b' ');
            }
        }
        check_any(&source);
        check_any(&source[25..]);
    }
}
