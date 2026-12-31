//! Formatter style and guarantees (SYN-005, PRD 02 section 6).

use std::path::Path;

use nexa::{Code, Options, format, parse};

#[track_caller]
fn fmt(source: &str) -> String {
    match format(source.as_bytes(), &Options::default()) {
        Ok(text) => text,
        Err(d) => panic!("{}\n{source}", d.message),
    }
}

/// The syntax tree without positions, and the comments without trailing spaces.
#[track_caller]
fn meaning(source: &str) -> (String, Vec<&str>) {
    let module = parse(source.as_bytes(), &Options::default()).unwrap();
    let json = module.to_json();
    let mut rest = &json[..json.rfind(",\"comments\":").unwrap()];
    let mut tree = String::new();
    while let Some(i) = rest.find("\"span\":[") {
        tree.push_str(&rest[..i]);
        rest = &rest[i..][rest[i..].find(']').unwrap() + 1..];
    }
    tree.push_str(rest);
    let comments = module.comments.iter();
    let comments = comments.map(|c| source[c.start..c.end].trim_end());
    (tree, comments.collect())
}

/// Checks every guarantee that holds for all valid source, and returns the result.
#[track_caller]
fn check(source: &str) -> String {
    let once = fmt(source);
    assert_eq!(fmt(&once), once, "not idempotent for:\n{source}");
    assert_eq!(
        meaning(source),
        meaning(&once),
        "changed:\n{source}\n{once}"
    );
    assert!(once.ends_with('\n') && !once.ends_with("\n\n"), "{once}");
    assert!(once.lines().all(|l| l.trim_end() == l), "{once}");
    once
}

#[track_caller]
fn assert_style(source: &str, expected: &str) {
    let found = check(source);
    assert!(found == expected, "found:\n{found}\nexpected:\n{expected}");
}

const MESSY: &str = "module   a . b ;use x.y;use z as w;
fn  f ( a:I64 ,b : Bool )->I64{let x:I64=- a*( 1+2 )- -3;


let s=\"a  //  b\" ;for i in 0 .. -x{g ( i,x ) ;}if b{ return x ; }else{ } ;
if not b and(a<=1){a}else{- a}}
fn g(a:I64,b:I64)->Unit{}
fn h(a: F64, lo: F64) -> F64 { if a < lo { lo } else { if a == 1.5 { a } else { -a } } }";

const TIDY: &str = "module a.b;

use x.y;
use z as w;

fn f(a: I64, b: Bool) -> I64 {
  let x: I64 = -a * (1 + 2) - -3;

  let s = \"a  //  b\";
  for i in 0..-x {
    g(i, x);
  }
  if b {
    return x;
  } else {};
  if not b and (a <= 1) { a } else { -a }
}

fn g(a: I64, b: I64) -> Unit {}

fn h(a: F64, lo: F64) -> F64 {
  if a < lo {
    lo
  } else {
    if a == 1.5 { a } else { -a }
  }
}
";

const COMMENTED: &str = "

// file


// about t
module t; // name

// about f
fn f() -> I64 { // body

  // first

  let a = 1;   // one
  // two


  a + // left
    // right
    2
  // last

} // end
// tail


";

const COMMENTED_TIDY: &str = "// file

// about t
module t; // name

// about f
fn f() -> I64 { // body
  // first

  let a = 1; // one
  // two

  a + // left
    // right
    2
  // last
} // end
// tail
";

#[test]
fn messy_source_gets_the_canonical_style() {
    assert_style(MESSY, TIDY);
    assert_style(TIDY, TIDY);
    assert_style(&TIDY.replace('\n', "\r\n"), TIDY);
}

#[test]
fn comments_keep_their_place() {
    assert_style(COMMENTED, COMMENTED_TIDY);
    assert_style(&COMMENTED.replace('\n', "\r\n"), COMMENTED_TIDY);
}

#[test]
fn comments_inside_constructs_force_several_lines() {
    assert_style(
        "module t; fn f() -> I64 { if a { 1 } // c\n else { 2 } } fn g() -> Unit { // d\n }",
        "module t;

fn f() -> I64 {
  if a {
    1
  } // c
  else {
    2
  }
}

fn g() -> Unit { // d
}
",
    );
}

#[test]
fn minus_is_spaced_by_its_role() {
    assert_style(
        "module t; fn f() -> I64 { for i in 0..1 { } -a-1-(-b)-g(-1,- 2)-if a{-1}else{2}-3 }",
        "module t;

fn f() -> I64 {
  for i in 0..1 {}
  -a - 1 - (-b) - g(-1, -2) - if a { -1 } else { 2 } - 3
}
",
    );
}

/// Positions where a comment can be inserted without changing the syntax tree:
/// everywhere except inside tokens.
fn token_boundaries(source: &str) -> Vec<usize> {
    let tree = meaning(source).0;
    let keeps = |i: &usize| {
        let with = format!("{}//\n{}", &source[..*i], &source[*i..]);
        parse(with.as_bytes(), &Options::default()).is_ok() && meaning(&with).0 == tree
    };
    (0..=source.len())
        .filter(|i| source.is_char_boundary(*i))
        .filter(keeps)
        .collect()
}

#[test]
fn a_comment_at_any_token_boundary_survives() {
    let mut boundaries = 0;
    for source in [TIDY, MESSY, COMMENTED] {
        for i in token_boundaries(source) {
            let (before, after) = source.split_at(i);
            for comment in ["// c\n", " // c  \n\n", "\n// c\n", "\n\n// c\n// d\n\n\n"] {
                check(&format!("{before}{comment}{after}"));
            }
            boundaries += 1;
        }
    }
    println!("{boundaries} positions");
    assert!(boundaries > 300, "{boundaries}");
}

/// Without comments, the result depends only on the tokens and kept blank lines.
#[test]
fn line_breaks_in_the_source_do_not_matter() {
    let no_blank_line = TIDY.replace("- -3;\n\n", "- -3;\n");
    for i in token_boundaries(TIDY) {
        let (before, after) = TIDY.split_at(i);
        assert_eq!(
            check(&format!("{before} \t\n {after}")).replace("\n\n", "\n"),
            TIDY.replace("\n\n", "\n")
        );
    }
    let one_line = TIDY.replace('\n', " ");
    assert_style(&one_line, &no_blank_line);
}

#[test]
fn every_parsable_corpus_file_can_be_formatted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let folders = [
        "test-vectors/mvp",
        "test-vectors/preview1/arrays",
        "test-vectors/preview1/cases",
        "test-vectors/preview1/missing",
        "test-vectors/preview1/domain",
        "test-vectors/preview1/types",
        "test-vectors/preview1/shapes",
        "test-vectors/preview1/numeric",
        "examples/mvp",
        "examples/preview1",
    ];
    let mut folders: Vec<_> = folders.iter().map(|f| root.join(f)).collect();
    let (mut formatted, mut refused) = (0, 0);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "nx") {
                let source = std::fs::read_to_string(&path).unwrap();
                if parse(source.as_bytes(), &Options::default()).is_ok() {
                    check(&source);
                    formatted += 1;
                } else if format(source.as_bytes(), &Options::default()).is_err() {
                    refused += 1;
                }
            }
        }
    }
    // The duplicate function is in neither group: parsing rejects it, formatting does not.
    assert_eq!((formatted, refused), (79, 6));
}

#[test]
fn invalid_syntax_is_refused_but_duplicate_names_are_not() {
    let d = format(b"module t; fn f( { }", &Options::default()).unwrap_err();
    assert_eq!(d.code, Code::Parse);
    let twice = fmt("module t; fn f() -> Unit { } fn f() -> Unit { }");
    assert_eq!(twice.matches("fn f() -> Unit {}").count(), 2);
}

#[test]
fn redundant_parentheses_and_spelling_are_kept() {
    let source = "module t;\n\nfn cafe\u{301}() -> I64 {\n  ((1_0)) + (2 * 3)\n}\n";
    assert_style(source, source);
}

#[test]
fn source_at_the_nesting_limit_is_formatted() {
    let open = "if b { ".repeat(63);
    let close = " } else { a }".repeat(63);
    let source = format!("module t; fn f() -> I64 {{ {open}a{close} }}");
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    let run = move || check(&source).len();
    assert!(thread.spawn(run).unwrap().join().unwrap() > 0);
}
