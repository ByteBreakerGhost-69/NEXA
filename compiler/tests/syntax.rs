//! Grammar, position, limit, and serialization rules of PRD 02.

use nexa::ast::{ArmBody, Block, Expr, ExprKind, Function, Item, StatementKind};
use nexa::{Code, Diagnostic, Limits, Location, Options, Span, parse};

fn function(body: &str) -> String {
    format!("module t;\nfn f() -> I64 {{ {body} }}")
}

#[track_caller]
fn reject(source: &[u8]) -> (Box<Diagnostic>, Span) {
    let d = parse(source, &Options::default()).expect_err("source was accepted");
    let Location::Span(span) = d.location else {
        panic!("no span: {d:?}")
    };
    (d, span)
}

#[track_caller]
fn assert_rejected(source: &str, code: Code, at: &str) {
    let (d, span) = reject(source.as_bytes());
    let found = &source[span.start..span.end];
    assert_eq!((d.code, found), (code, at), "{source}\n{}", d.message);
}

/// Writes an expression with explicit grouping.
fn group(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Integer(t) | ExprKind::Float(t) | ExprKind::String(t) => t.to_string(),
        ExprKind::Boolean(b) => b.to_string(),
        ExprKind::Name(n) => n.text.to_string(),
        ExprKind::Call(n, a) => {
            let arguments: Vec<_> = a.iter().map(group).collect();
            format!("{}({})", n.text, arguments.join(", "))
        }
        ExprKind::Unary(op, x) => format!("({op} {})", group(x)),
        ExprKind::Binary(op, l, r) => format!("({} {op} {})", group(l), group(r)),
        ExprKind::If(..) => "if".to_string(),
        ExprKind::Array { elements, .. } => {
            let elements: Vec<_> = elements.iter().map(group).collect();
            format!("[{}]", elements.join(", "))
        }
        ExprKind::Index(a, i) => format!("({} at {})", group(a), group(i)),
        ExprKind::Slice { array, start, end } => {
            format!("({} from {} to {})", group(array), group(start), group(end))
        }
        ExprKind::Try(x) => format!("({} ?)", group(x)),
        ExprKind::Cell {
            matrix,
            row,
            column,
        } => format!("({} at {}, {})", group(matrix), group(row), group(column)),
        ExprKind::Member {
            object,
            name,
            arguments,
        } => {
            let arguments = arguments
                .as_ref()
                .map(|a| a.iter().map(group).collect::<Vec<_>>());
            let arguments = arguments.map_or(String::new(), |a| format!("({})", a.join(", ")));
            format!("({} . {}{arguments})", group(object), name.text)
        }
        ExprKind::Build(name, fields) => {
            let fields = fields
                .iter()
                .map(|(n, v)| format!("{}: {}", n.text, group(v)));
            format!("{}{{{}}}", name.text, fields.collect::<Vec<_>>().join(", "))
        }
        ExprKind::Match(value, arms) => format!("match {} [{}]", group(value), arms.len()),
    }
}

#[track_caller]
fn tail_of(source: &str, check: impl Fn(&Function, &Expr)) {
    let module = match parse(source.as_bytes(), &Options::default()) {
        Ok(module) => module,
        Err(d) => panic!("{source}\n{}", d.message),
    };
    let Some(Item::Function(f)) = module.items.last() else {
        panic!("no function")
    };
    check(f, f.body.tail.as_ref().expect("no tail expression"));
}

#[test]
fn operators_group_by_precedence_and_to_the_left() {
    for (source, expected) in [
        ("a - b - c", "((a - b) - c)"),
        ("a + b * -c % d", "(a + ((b * (- c)) % d))"),
        ("(a + b) * c", "((a + b) * c)"),
        ("a or b and not c", "(a or (b and (not c)))"),
        (
            "a + 1 < b * 2 and c == d",
            "(((a + 1) < (b * 2)) and (c == d))",
        ),
        ("(a < b) == c", "((a < b) == c)"),
        ("g(a, h(), 1.5) + \"s\"", "(g(a, h(), 1.5) + \"s\")"),
        ("-a[0] * b", "((- (a at 0)) * b)"),
        ("a[i + 1][0..n - 1]", "((a at (i + 1)) from 0 to (n - 1))"),
        ("[a, [], [1,],][0]", "([a, [], [1]] at 0)"),
        ("g(a)[0] + (a + b)[1]", "((g(a) at 0) + ((a + b) at 1))"),
        ("if a { } else { }[0] - 1", "((if at 0) - 1)"),
        // A complete `if` ends the statement unless something continues it.
        ("if a { } -b", "(- b)"),
        ("if a { } else { } b", "b"),
        ("if a { } else { } [1][0] == c", "(((if at 1) at 0) == c)"),
        ("for a in b { } [1][0]", "([1] at 0)"),
        ("-a.b[0].c? * d", "((- ((((a . b) at 0) . c) ?)) * d)"),
        ("E.A(1, b).c", "((E . A(1, b)) . c)"),
        ("Some(1)?", "(Some(1) ?)"),
        ("None", "None"),
        ("a[i, j + 1] * 2", "((a at i, (j + 1)) * 2)"),
        ("P(a = 1, b = c == d)", "P{a: 1, b: (c == d)}"),
        ("g(a == 1, b)", "g((a == 1), b)"),
        ("match a { _ => 1 } + 2", "(match a [1] + 2)"),
        ("match a { _ => 1, } b", "b"),
        ("match a { Some(x) => { x }, None => 1 }", "match a [2]"),
        ("if a { } else { }.b", "(if . b)"),
    ] {
        tail_of(&function(source), |_, e| assert_eq!(group(e), expected));
    }
}

#[test]
fn all_declarations_and_statements_parse() {
    let source = "module a.b.c;\nuse x.y;\nuse x.z as w;\n\
        fn none() -> Unit { }\n\
        fn f(a: I64, b: Bool) -> I64 {\n\
        let n: F64 = 1_000.2_5; let s = \"q\\\"\\\\\\n\\r\\t // text\";\n\
        for i in 0..a { return i; }\n\
        if b { a } else { -a };\n\
        var v: Array<Array<I64>>= []; v = []; v[a] = [1,];\n\
        if b { } for x in v { } if b { } else { }\n\
        if b { 1 } else { 2 }\n}\n";
    let module = parse(source.as_bytes(), &Options::default()).unwrap();
    assert_eq!((module.path.len(), module.items.len()), (3, 4));
    let Item::Import(import) = &module.items[1] else {
        panic!()
    };
    assert_eq!(import.alias.as_ref().unwrap().text, "w");
    let Item::Function(f) = &module.items[3] else {
        panic!()
    };
    let kinds: Vec<_> = f
        .body
        .statements
        .iter()
        .map(|s| match s.kind {
            StatementKind::Let { mutable: true, .. } => "var",
            StatementKind::Let { .. } => "let",
            StatementKind::Assign { .. } => "assign",
            StatementKind::If(..) => "if",
            StatementKind::ForEach { .. } => "for each",
            StatementKind::BlockExpression(_) => "block",
            StatementKind::Return(_) => "return",
            StatementKind::For { .. } => "for",
            StatementKind::Expression(_) => "expression",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "let",
            "let",
            "for",
            "expression",
            "var",
            "assign",
            "assign",
            "if",
            "for each",
            "block"
        ]
    );
    assert!(matches!(
        f.body.tail.as_ref().unwrap().kind,
        ExprKind::If(..)
    ));
}

#[test]
fn malformed_syntax_is_rejected_at_the_right_token() {
    for (body, at) in [
        ("a < b < c", "<"),
        ("a == b and c < d < e", "<"),
        ("--a", "-"),
        ("not not a", "not"),
        ("g(a,)", ")"),
        ("g(a b)", "b"),
        ("a b", "b"),
        ("let x = 1 x", "x"),
        ("let for = 1; 1", "for"),
        ("let I64 = 1; 1", "I64"),
        ("1 + if a { 1 }", "}"),
        ("let x = if a { 1 };", ";"),
        ("if a { 1 } else 2", "2"),
        ("return", "}"),
        ("for i in 0 ; { }", ";"),
        ("for i in 0..1..2 { }", ".."),
        ("a = b = c;", "="),
        ("a = 1", "}"),
        ("a + 1 = 2;", "="),
        ("(a) = 2;", "="),
        ("(a)[0] = 2;", "="),
        ("(a[0]) = 2;", "="),
        ("f(a) = 2;", "="),
        ("a[0][1] = 2;", "="),
        ("a[0..1] = b;", "="),
        ("a.b.c = 2;", "="),
        ("a.b(1) = 2;", "="),
        ("a.1;", "1"),
        ("a.;", ";"),
        ("P(a = 1, 2)", ")"),
        ("P(1, a = 2)", "="),
        ("P((a) = 2)", "="),
        ("match a { }", "}"),
        ("match a { 1 => 2 }", "1"),
        ("match a { Some(1) => 2 }", "1"),
        ("match a { Some() => 2 }", ")"),
        ("match a { A.B => 2 }", "."),
        ("match a { A => 1 B => 2 }", "B"),
        ("let _ = 1;", "_"),
        ("let Some = 1;", "Some"),
        ("a ? b : c", "b"),
        ("[1, , 2]", ","),
        ("[1 2]", "2"),
        ("[,]", ","),
        ("a[]", "]"),
        ("a[1, 2, 3]", ","),
        ("a[1..2, 3]", ","),
        ("var a;", ";"),
        ("var let = 1;", "let"),
        ("let a: Array<> = 1;", ">"),
        ("let a: Array<F64 = 1;", "="),
        ("let a: Array<F64,> = 1;", ">"),
        ("let a: F64<I64> = 1;", "<"),
        ("()", ")"),
    ] {
        assert_rejected(&function(body), Code::Parse, at);
    }
    assert_rejected("fn f() -> I64 { 1 }", Code::Parse, "fn");
    assert_rejected("module t; let", Code::Parse, "let");
    assert_rejected("module t; record R { }", Code::Parse, "}");
    assert_rejected("module t; record R { a }", Code::Parse, "}");
    assert_rejected("module t; record R { a: I64 b: I64 }", Code::Parse, "b");
    assert_rejected("module t; enum E { }", Code::Parse, "}");
    assert_rejected("module t; enum E { A() }", Code::Parse, ")");
    assert_rejected("module t; enum E { Some }", Code::Parse, "Some");
    assert_rejected("module t; fn None() -> I64 { 1 }", Code::Parse, "None");
    assert_rejected("module t; fn f(a: I64,) -> I64 { 1 }", Code::Parse, ")");
    assert_rejected("module t; fn f(a) -> I64 { 1 }", Code::Parse, ")");
    assert_rejected("module t; fn f() { 1 }", Code::Parse, "{");
}

#[test]
fn malformed_tokens_are_rejected_with_their_full_span() {
    let lex = Code::InvalidToken;
    assert_rejected(&function("1abc"), lex, "1abc");
    assert_rejected(&function("1.5e3"), lex, "1.5e3");
    assert_rejected(&function("1é"), lex, "1é");
    assert_rejected(&function("\"a\\q\""), lex, "\\q");
    assert_rejected("module t; fn f() -> I64 { \"ab\n }", lex, "\"ab");
    assert_rejected("module t; fn f() -> I64 { \"ab\\", lex, "\"ab\\");
    assert_rejected(&function("a $ b"), lex, "$");
    assert_rejected(&function("_a"), lex, "_");
    assert_rejected("\u{feff}module t;", lex, "\u{feff}");
}

#[test]
fn deferred_words_are_reported_as_unsupported() {
    for word in [
        "async", "await", "with", "contract", "while", "break", "continue", "type", "intent",
    ] {
        assert_rejected(&function(word), Code::UnsupportedFeature, word);
    }
    tail_of(&function("whiles"), |_, e| assert_eq!(group(e), "whiles"));
}

#[test]
fn integer_range_is_not_a_float() {
    let source = function("for i in 0..10 { } 1");
    tail_of(&source, |f, _| {
        let StatementKind::For { start, end, .. } = &f.body.statements[0].kind else {
            panic!()
        };
        assert_eq!((group(start), group(end)), ("0".into(), "10".into()));
    });
}

#[test]
fn identifiers_are_normalized_but_spans_are_not() {
    // The same name, precomposed and with a combining accent.
    let source = "module t;\nfn caf\u{e9}() -> I64 { cafe\u{301}() }";
    tail_of(source, |f, e| {
        let ExprKind::Call(callee, _) = &e.kind else {
            panic!()
        };
        assert_eq!(callee.text, f.name.text);
        let span = callee.span;
        assert_eq!(&source[span.start..span.end], "cafe\u{301}");
    });
    let twice = "module t; fn \u{e9}() -> I64 { 1 } fn e\u{301}() -> I64 { 2 }";
    assert_rejected(twice, Code::DuplicateDeclaration, "e\u{301}");
}

#[test]
fn comments_are_kept_outside_the_tree() {
    let source = "// a\r\nmodule t; // b\nfn f() -> I64 { 1 } //";
    let module = parse(source.as_bytes(), &Options::default()).unwrap();
    let texts: Vec<_> = module
        .comments
        .iter()
        .map(|s| &source[s.start..s.end])
        .collect();
    assert_eq!(texts, ["// a", "// b", "//"]);
}

#[test]
fn the_first_error_in_source_order_is_reported() {
    let (d, span) = reject(b"module t;\n// \xff\n");
    assert_eq!((d.code, span.start, span.end), (Code::InvalidToken, 13, 14));
    assert_eq!(reject(b"module t fn \xff").0.code, Code::Parse);
    assert_eq!(reject(b"module t; fn f() -> I64 { \"a\xff").1.start, 28);
    // A duplicate declaration does not mask a syntax error after it.
    let source = "module t; fn f() -> I64 { 1 } fn f() -> I64 { 1 } )";
    assert_rejected(source, Code::Parse, ")");
}

#[test]
fn end_of_input_errors_point_after_the_last_token() {
    for source in ["module t", "module t // comment\n\n"] {
        let (d, span) = reject(source.as_bytes());
        assert_eq!((d.code, span.start, span.end), (Code::Parse, 8, 8));
    }
    assert_eq!(reject(b"").1, Span { start: 0, end: 0 });
}

fn limit_hit(source: &str, limits: Limits) -> Option<&'static str> {
    let options = Options {
        limits,
        ..Options::default()
    };
    let d = parse(source.as_bytes(), &options).err()?;
    assert_eq!(d.code, Code::ResourceLimit, "{}", d.message);
    Some(d.limit.unwrap().name)
}

#[test]
fn each_limit_allows_its_value_and_rejects_one_more() {
    let source = function("g(1 + 2)"); // 19 tokens; 7 nodes
    let base = Limits::default();
    type Set = fn(&mut Limits, usize);
    let cases: [(&str, usize, Set); 5] = [
        ("max_source_bytes", source.len(), |l, v| {
            l.max_source_bytes = v
        }),
        ("max_tokens", 17, |l, v| l.max_tokens = v),
        ("max_nesting_depth", 2, |l, v| l.max_nesting_depth = v),
        ("max_tree_height", 3, |l, v| l.max_tree_height = v),
        ("max_ast_nodes", 7, |l, v| l.max_ast_nodes = v),
    ];
    for (name, needed, set) in cases {
        let (mut enough, mut short) = (base, base);
        set(&mut enough, needed);
        set(&mut short, needed - 1);
        assert_eq!(limit_hit(&source, enough), None, "{name}");
        assert_eq!(limit_hit(&source, short), Some(name));
    }
    let expired = Limits {
        max_parse_time_ms: Some(0),
        ..base
    };
    assert_eq!(limit_hit(&source, expired), Some("max_parse_time_ms"));
}

/// Runs on a 1 MiB stack, the size of the main thread on Windows.
#[test]
fn default_limits_protect_a_small_stack() {
    let run = || {
        let n = 100_000;
        let sum = " + a".repeat(200);
        for (body, name) in [
            (
                format!("{}a{}", "(".repeat(n), ")".repeat(n)),
                "max_nesting_depth",
            ),
            ("g(".repeat(n), "max_nesting_depth"),
            ("if true { ".repeat(n), "max_nesting_depth"),
            ("for i in 0..1 { ".repeat(n), "max_nesting_depth"),
            (format!("a{}", " + a".repeat(n)), "max_tree_height"),
            (
                format!(
                    "{}a{}",
                    "(if true { ".repeat(25),
                    format!(" }} else {{ a }}){sum}").repeat(25)
                ),
                "max_tree_height",
            ),
        ] {
            assert_eq!(limit_hit(&function(&body), Limits::default()), Some(name));
        }
        // Shapes at the limits can also be serialized and dropped. The last one
        // puts the most stack frames into each level, and reaches the height limit first.
        let deep = |n, open: &str, close: &str| format!("{}a{}", open.repeat(n), close.repeat(n));
        for body in [
            deep(63, "(", ")"),
            deep(63, "g(", ")"),
            deep(63, "if b { ", " } else { a }"),
            format!("a{}", " + a".repeat(255)),
            deep(36, "a or a and a < a + a * -if b { ", " } else { a }"),
        ] {
            let source = function(&body);
            let module = parse(source.as_bytes(), &Options::default()).unwrap();
            assert!(module.to_json().ends_with('}'));
        }
    };
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}

#[test]
fn unsupported_grammar_version_has_a_reason_instead_of_a_location() {
    let options = Options {
        grammar_version: "0.1",
        ..Options::default()
    };
    let d = parse(b"module t;", &options).unwrap_err();
    assert_eq!(d.code, Code::UnsupportedFeature);
    let json = d.to_json("t.nx");
    assert!(json.contains("\"no_location_reason\":\"The grammar version"));
    assert!(!json.contains("primary_span"));
}

#[test]
fn diagnostics_serialize_to_the_schema_fields() {
    let source = b"module t; fn f() -> I64 { 1 } fn f() -> I64 { 2 }";
    let (d, _) = reject(source);
    assert_eq!(
        d.to_json("a \"b\".nx"),
        "{\"code\":\"NEXA-DECL-0001\",\"severity\":\"error\",\"stage\":\"name_resolution\",\
         \"message\":\"Function 'f' is already declared\",\
         \"primary_span\":{\"file\":\"a \\\"b\\\".nx\",\"start\":33,\"end\":34},\
         \"related\":[{\"message\":\"First declaration\",\
         \"span\":{\"file\":\"a \\\"b\\\".nx\",\"start\":13,\"end\":14}}]}"
    );
    let long = format!("module t; {}", "x".repeat(100_000));
    assert!(reject(long.as_bytes()).0.message.len() < 200);
}

#[test]
fn tree_serialization_is_exact_and_repeatable() {
    let source = b"module t; fn f() -> I64 { -1 }";
    let json = || parse(source, &Options::default()).unwrap().to_json();
    assert_eq!(
        json(),
        "{\"kind\":\"Module\",\"id\":4,\"span\":[0,30],\
         \"path\":[{\"text\":\"t\",\"span\":[7,8]}],\"items\":[\
         {\"kind\":\"Function\",\"id\":3,\"span\":[10,30],\"name\":{\"text\":\"f\",\"span\":[13,14]},\
         \"parameters\":[],\"return_type\":{\"name\":\"I64\",\"arguments\":[],\"span\":[20,23]},\
         \"body\":{\"kind\":\"Block\",\"id\":2,\"span\":[24,30],\"statements\":[],\
         \"tail\":{\"kind\":\"Unary\",\"id\":1,\"span\":[26,28],\"operator\":\"-\",\
         \"operand\":{\"kind\":\"Integer\",\"id\":0,\"span\":[27,28],\"text\":\"1\"}}}}],\
         \"comments\":[]}"
    );
    assert_eq!(json(), json());
}

/// Every child span lies within its parent's span.
#[test]
fn spans_nest() {
    fn inside(outer: Span, inner: Span) {
        assert!(outer.start <= inner.start && inner.end <= outer.end);
        assert!(inner.start < inner.end);
    }
    fn expr(outer: Span, e: &Expr) {
        let span = e.node.span;
        inside(outer, span);
        match &e.kind {
            ExprKind::Call(_, arguments) => arguments.iter().for_each(|a| expr(span, a)),
            ExprKind::Unary(_, x) => expr(span, x),
            ExprKind::Binary(_, l, r) => {
                expr(span, l);
                expr(span, r);
            }
            ExprKind::If(c, t, e) => {
                expr(span, c);
                block(span, t);
                block(span, e);
            }
            ExprKind::Array { elements, .. } => elements.iter().for_each(|e| expr(span, e)),
            ExprKind::Index(a, i) => {
                expr(span, a);
                expr(span, i);
            }
            ExprKind::Slice { array, start, end } => {
                expr(span, array);
                expr(span, start);
                expr(span, end);
            }
            ExprKind::Try(x) => expr(span, x),
            ExprKind::Cell {
                matrix,
                row,
                column,
            } => {
                expr(span, matrix);
                expr(span, row);
                expr(span, column);
            }
            ExprKind::Build(_, fields) => fields.iter().for_each(|f| expr(span, &f.1)),
            ExprKind::Member {
                object, arguments, ..
            } => {
                expr(span, object);
                arguments.iter().flatten().for_each(|a| expr(span, a));
            }
            ExprKind::Match(value, arms) => {
                expr(span, value);
                for arm in arms {
                    inside(span, arm.node.span);
                    inside(arm.node.span, arm.pattern.node.span);
                    match &arm.body {
                        ArmBody::Block(b) => block(arm.node.span, b),
                        ArmBody::Expression(e) => expr(arm.node.span, e),
                    }
                }
            }
            _ => {}
        }
    }
    fn block(outer: Span, b: &Block) {
        let span = b.node.span;
        inside(outer, span);
        for s in &b.statements {
            inside(span, s.node.span);
            match &s.kind {
                StatementKind::Let { value, .. } => expr(s.node.span, value),
                StatementKind::Return(value) => {
                    value.iter().for_each(|v| expr(s.node.span, v));
                }
                StatementKind::For {
                    start, end, body, ..
                } => {
                    expr(s.node.span, start);
                    expr(s.node.span, end);
                    block(s.node.span, body);
                }
                StatementKind::Assign { target, value } => {
                    expr(s.node.span, target);
                    expr(s.node.span, value);
                }
                StatementKind::If(condition, then_block) => {
                    expr(s.node.span, condition);
                    block(s.node.span, then_block);
                }
                StatementKind::ForEach { array, body, .. } => {
                    expr(s.node.span, array);
                    block(s.node.span, body);
                }
                StatementKind::Expression(value) | StatementKind::BlockExpression(value) => {
                    expr(s.node.span, value);
                }
            }
        }
        b.tail.iter().for_each(|t| expr(span, t));
    }
    let source = function(
        "let é = (1 + 2) * g(-a); for i in (0)..9 { if a { return; } else { a; }; } \
         var v = [(a), -1]; v[(a)] = v[0..1][0]; if a { } for x in [a] { } \
         v.f = P(x = (a), y = E.C(a)?); match (a) { Some(_) => (a), A => { a }, _ => 1 } \
         if a { } else { } ((a) + 1)",
    );
    tail_of(&source, |f, _| block(f.node.span, &f.body));
}
