//! Runs random programs with records, enums, `Option`, `Result`, `match`, `?`, and
//! arrays with gaps, and compares each outcome with a second evaluator that copies
//! every value at every read.
//!
//! `NEXA_FUZZ_ITERATIONS` and `NEXA_FUZZ_SEED` select a longer or different run.

use std::collections::HashMap;

use nexa::{Location, Options, execute_typed};

/// SplitMix64.
struct Random(u64);

impl Random {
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
}

fn setting(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(text) => text.parse().expect("the setting must be a number"),
        Err(_) => default,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Type {
    Int,
    Bool,
    Option(Box<Type>),
    Array(Box<Type>),
    /// `Result<T, E>`
    Result(Box<Type>),
    /// `record R { a: I64, b: Array<I64>, c: Option<I64> }`
    R,
    /// `enum E { X, Y(I64), Z(Option<I64>, Array<Option<I64>>) }`
    E,
}

const DEFINITIONS: &str = "record R { a: I64, b: Array<I64>, c: Option<I64> }\n\
                           enum E { X, Y(I64), Z(Option<I64>, Array<Option<I64>>) }\n";

fn option(of: Type) -> Type {
    Type::Option(Box::new(of))
}

fn array(of: Type) -> Type {
    Type::Array(Box::new(of))
}

impl Type {
    fn name(&self) -> String {
        match self {
            Type::Int => "I64".into(),
            Type::Bool => "Bool".into(),
            Type::Option(t) => format!("Option<{}>", t.name()),
            Type::Array(t) => format!("Array<{}>", t.name()),
            Type::Result(t) => format!("Result<{}, E>", t.name()),
            Type::R => "R".into(),
            Type::E => "E".into(),
        }
    }

    /// The cases of a type, each with its name and the types of its values.
    fn cases(&self) -> Vec<(&'static str, Vec<Type>)> {
        match self {
            Type::Option(t) => vec![("None", vec![]), ("Some", vec![(**t).clone()])],
            Type::Result(t) => vec![("Ok", vec![(**t).clone()]), ("Err", vec![Type::E])],
            Type::E => vec![
                ("X", vec![]),
                ("Y", vec![Type::Int]),
                ("Z", vec![option(Type::Int), array(option(Type::Int))]),
            ],
            _ => vec![],
        }
    }
}

const FIELDS: [&str; 3] = ["a", "b", "c"];

fn field_types() -> [Type; 3] {
    [Type::Int, array(Type::Int), option(Type::Int)]
}

#[derive(Clone, Debug, PartialEq)]
enum Plain {
    Int(i64),
    Bool(bool),
    List(Vec<Plain>),
    /// The number of a case (0 for a record) and its values.
    Case(usize, Vec<Plain>),
}
use Plain::{Bool, Case, Int, List};

impl Plain {
    fn int(&self) -> i64 {
        match self {
            Int(n) => *n,
            other => panic!("ill-typed: {other:?}"),
        }
    }

    fn list(self) -> Vec<Plain> {
        match self {
            List(v) => v,
            other => panic!("ill-typed: {other:?}"),
        }
    }

    fn json(&self, of: &Type) -> String {
        let all = |values: &[Plain], types: &[Type]| {
            let values = values.iter().zip(types).map(|(v, t)| v.json(t));
            values.collect::<Vec<_>>()
        };
        match (self, of) {
            (Int(n), _) => format!("\"{n}\""),
            (Bool(b), _) => b.to_string(),
            (List(v), Type::Array(t)) => {
                let elements: Vec<_> = v.iter().map(|x| x.json(t)).collect();
                format!("[{}]", elements.join(","))
            }
            (Case(_, v), Type::R) => {
                let v = all(v, &field_types());
                format!("{{\"a\":{},\"b\":{},\"c\":{}}}", v[0], v[1], v[2])
            }
            (Case(case, v), of) => {
                let (name, types) = &of.cases()[*case];
                let v = all(v, types).join(",");
                format!("{{\"case\":\"{name}\",\"values\":[{v}]}}")
            }
            _ => panic!("ill-typed"),
        }
    }
}

#[derive(Debug)]
enum Term {
    Int(i64),
    Bool(bool),
    Variable(usize),
    List(Vec<Expr>),
    /// A record with its fields in the order written, or a case.
    Make(Type, usize, Vec<(usize, Expr)>),
    Field(Box<Expr>, usize),
    Index(Box<Expr>, Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Equal(bool, Box<Expr>, Box<Expr>),
    Builtin(&'static str, Vec<Expr>),
    Call(usize, Vec<Expr>),
    /// Passes the value through a function, which gives `None` and the like a type.
    Same(Type, Box<Expr>),
    Try(Box<Expr>),
    If(Box<Expr>, Box<Block>, Box<Block>),
    Match(Type, Box<Expr>, Vec<Arm>),
}

#[derive(Debug)]
struct Arm {
    /// `None` is `_`.
    case: Option<usize>,
    binders: Vec<Option<usize>>,
    body: Block,
}

#[derive(Debug)]
struct Expr {
    term: Term,
    span: (usize, usize),
}

#[derive(Debug)]
enum Statement {
    Declare(usize, Type, Expr),
    Assign(usize, Expr),
    AssignElement(usize, Expr, Expr),
    AssignField(usize, usize, Expr),
    /// An `if` or `match` without a value.
    Run(Expr),
    ForEach(usize, Expr, Block),
    Return(Expr, Expr),
}

#[derive(Debug)]
struct Block {
    statements: Vec<Statement>,
    tail: Option<Expr>,
}

#[derive(Debug)]
struct Function {
    parameters: Vec<(usize, Type)>,
    result: Type,
    body: Block,
}

struct Generator {
    random: Random,
    /// Variables in scope: number, type, and whether they can change.
    scope: Vec<(usize, Type, bool)>,
    variables: usize,
    functions: Vec<Function>,
    result: Type,
}

fn expr(term: Term) -> Expr {
    Expr { term, span: (0, 0) }
}

impl Generator {
    fn ty(&mut self, depth: usize) -> Type {
        let choice = self.random.below(if depth == 0 { 4 } else { 14 });
        match choice {
            0 | 1 => Type::Int,
            2 | 12 | 13 => Type::R,
            3 => Type::E,
            4..=6 => option(self.ty(depth - 1)),
            7..=9 => array(self.ty(depth - 1)),
            10 => array(option(Type::Int)),
            _ => Type::Result(Box::new(self.ty(depth - 1))),
        }
    }

    fn declare(&mut self, of: Type, mutable: bool) -> usize {
        self.variables += 1;
        self.scope.push((self.variables, of, mutable));
        self.variables
    }

    fn variable(&mut self, fits: impl Fn(&(usize, Type, bool)) -> bool) -> Option<(usize, Type)> {
        let fitting: Vec<_> = self.scope.iter().filter(|v| fits(v)).cloned().collect();
        let count = fitting.len();
        (count > 0).then(|| {
            let i = self.random.below(count).max(self.random.below(count));
            (fitting[i].0, fitting[i].1.clone())
        })
    }

    fn block(&mut self, tail: Option<&Type>, size: usize) -> Block {
        let outer = self.scope.len();
        let mut statements = Vec::new();
        for _ in 0..self.random.below(size.min(3) + 1) {
            statements.extend(self.statement(size - 1));
        }
        let tail = tail.map(|of| self.expr(of, size));
        self.scope.truncate(outer);
        Block { statements, tail }
    }

    fn statement(&mut self, size: usize) -> Option<Statement> {
        Some(match self.random.below(12) {
            0..=2 => {
                let of = self.ty(2);
                let value = self.expr(&of, size);
                let mutable = self.random.below(4) > 0;
                Statement::Declare(self.declare(of.clone(), mutable), of, value)
            }
            3 | 4 => {
                let (variable, of) = self.variable(|v| v.2)?;
                Statement::Assign(variable, self.expr(&of, size))
            }
            5 => {
                let fits = |v: &(usize, Type, bool)| v.2 && matches!(v.1, Type::Array(_));
                let (variable, Type::Array(element)) = self.variable(fits)? else {
                    panic!("chosen as an array")
                };
                let index = expr(Term::Int([0, 0, 1][self.random.below(3)]));
                Statement::AssignElement(variable, index, self.expr(&element, size))
            }
            6 | 10 | 11 => {
                let (variable, _) = self.variable(|v| v.2 && v.1 == Type::R)?;
                let field = self.random.below(3);
                let value = self.expr(&field_types()[field], size);
                Statement::AssignField(variable, field, value)
            }
            7 if size > 0 => Statement::Run(match self.random.below(2) {
                0 => {
                    let test = Box::new(self.expr(&Type::Bool, size - 1));
                    let first = Box::new(self.block(None, size - 1));
                    let second = Box::new(self.block(None, size - 1));
                    expr(Term::If(test, first, second))
                }
                _ => self.matching(None, size - 1),
            }),
            8 if size > 0 => {
                let element = self.ty(1);
                let values = self.expr(&array(element.clone()), size - 1);
                let values = same(&array(element.clone()), values);
                let outer = self.scope.len();
                let variable = self.declare(element, false);
                let body = self.block(None, size - 1);
                self.scope.truncate(outer);
                Statement::ForEach(variable, values, body)
            }
            9 if self.random.below(3) == 0 => {
                let test = self.expr(&Type::Bool, 1);
                let result = self.result.clone();
                Statement::Return(test, self.expr(&result, size))
            }
            _ => return None,
        })
    }

    fn matching(&mut self, of: Option<&Type>, size: usize) -> Expr {
        let on = match self.random.below(4) {
            0 => Type::E,
            1 => Type::Result(Box::new(self.ty(1))),
            _ => option(self.ty(1)),
        };
        let value = self.expr(&on, size);
        let cases = on.cases();
        let mut order: Vec<_> = (0..cases.len()).collect();
        if self.random.below(2) == 0 {
            order.reverse();
        }
        let mut arms = Vec::new();
        for (i, case) in order.into_iter().enumerate() {
            let outer = self.scope.len();
            // `_` covers all cases that are left.
            let rest = i > 0 && self.random.below(4) == 0;
            let mut binders = Vec::new();
            if !rest {
                for of in &cases[case].1 {
                    let named = self.random.below(5) > 0;
                    binders.push(named.then(|| self.declare(of.clone(), false)));
                }
            }
            let body = self.block(of, size);
            self.scope.truncate(outer);
            let case = (!rest).then_some(case);
            arms.push(Arm {
                case,
                binders,
                body,
            });
            if rest {
                break;
            }
        }
        let value = Box::new(same(&on, value));
        expr(Term::Match(on, value, arms))
    }

    fn expr(&mut self, of: &Type, size: usize) -> Expr {
        let leaf = size == 0 || self.random.below(4) == 0;
        if leaf
            && self.random.below(8) > 0
            && let Some((variable, _)) = self.variable(|v| v.1 == *of)
        {
            return expr(Term::Variable(variable));
        }
        let size = size.saturating_sub(1);
        if !leaf {
            match self.random.below(9) {
                0 => {
                    let test = Box::new(self.expr(&Type::Bool, size));
                    let first = Box::new(self.block(Some(of), size));
                    let second = Box::new(self.block(Some(of), size));
                    return expr(Term::If(test, first, second));
                }
                1 => return self.matching(Some(of), size),
                2 => {
                    let callable = (0..self.functions.len()).rev();
                    let mut callable = callable.filter(|i| self.functions[*i].result == *of);
                    if let Some(callee) = callable.next() {
                        let types = self.functions[callee].parameters.clone();
                        let arguments = types.iter().map(|p| self.expr(&p.1, size)).collect();
                        return expr(Term::Call(callee, arguments));
                    }
                }
                3 => {
                    let field = field_types().iter().position(|t| t == of);
                    if let Some(field) = field {
                        let record = Box::new(self.expr(&Type::R, size));
                        return expr(Term::Field(record, field));
                    }
                }
                4 => {
                    let values = self.expr(&array(of.clone()), size);
                    let values = Box::new(same(&array(of.clone()), values));
                    let index = expr(Term::Int([0, 0, 0, 1, 1, 2][self.random.below(6)]));
                    return expr(Term::Index(values, Box::new(index)));
                }
                5 => {
                    let wanted = match &self.result {
                        Type::Option(_) => option(of.clone()),
                        Type::Result(_) => Type::Result(Box::new(of.clone())),
                        _ => option(of.clone()),
                    };
                    let value = same(&wanted, self.expr(&wanted, size));
                    if matches!(self.result, Type::Option(_) | Type::Result(_)) {
                        return expr(Term::Try(Box::new(value)));
                    }
                    let other = self.expr(of, size);
                    return expr(Term::Builtin("value_or", vec![value, other]));
                }
                _ => {}
            }
        }
        self.own(of, size, leaf)
    }

    /// An expression that only makes sense for this type.
    fn own(&mut self, of: &Type, size: usize, leaf: bool) -> Expr {
        let gaps = array(option(Type::Int));
        let numbers = [Type::Int, option(Type::Int), array(Type::Int), gaps.clone()];
        if !leaf && numbers.contains(of) && self.random.below(2) == 0 {
            // One side has the type of the result and the other fits it.
            let other = match of {
                Type::Array(element) => match self.random.below(3) {
                    0 => of.clone(),
                    1 => (**element).clone(),
                    _ => Type::Int,
                },
                _ => Type::Int,
            };
            let mut sides = [of.clone(), other];
            if self.random.below(2) == 0 {
                sides.reverse();
            }
            let operator = ['+', '-', '*', '/', '%'][self.random.below(5)];
            let [a, b] = sides.map(|t| {
                let side = self.expr(&t, size);
                Box::new(same(&t, side))
            });
            return expr(Term::Binary(operator, a, b));
        }
        match of {
            Type::Int if leaf || self.random.below(3) == 0 => {
                let large = self.random.below(60) == 0;
                let small = self.random.below(12) as i64 - 3;
                expr(Term::Int(if large { i64::MAX - 2 } else { small }))
            }
            Type::Int => {
                let (name, of) = match self.random.below(4) {
                    0 => ("sum", array(Type::Int)),
                    1 => ("length", array(self.ty(1))),
                    2 => ("count_missing", gaps),
                    _ => ("count_missing", array(option(self.ty(0)))),
                };
                let argument = same(&of, self.expr(&of, size));
                expr(Term::Builtin(name, vec![argument]))
            }
            Type::Bool if leaf => expr(Term::Bool(self.random.below(2) == 0)),
            Type::Bool => {
                let of = self.ty(1);
                let (a, b) = (self.expr(&of, size), self.expr(&of, size));
                let (a, b) = (Box::new(same(&of, a)), Box::new(same(&of, b)));
                expr(Term::Equal(self.random.below(2) == 0, a, b))
            }
            Type::Array(element) => match self.random.below(if leaf { 2 } else { 5 }) {
                2 => {
                    let values = same(of, self.expr(of, size));
                    let added = self.expr(element, size);
                    expr(Term::Builtin("push", vec![values, added]))
                }
                3 => {
                    let gaps = array(option((**element).clone()));
                    let values = same(&gaps, self.expr(&gaps, size));
                    let other = self.expr(element, size);
                    expr(Term::Builtin("fill_missing", vec![values, other]))
                }
                4 => {
                    let gaps = array(option((**element).clone()));
                    let values = same(&gaps, self.expr(&gaps, size));
                    expr(Term::Builtin("present", vec![values]))
                }
                _ => {
                    let count = 2 + self.random.below(5) / 4;
                    let elements = (0..count).map(|_| self.expr(element, size));
                    expr(Term::List(elements.collect()))
                }
            },
            Type::R => {
                let mut fields = Vec::new();
                for (i, of) in field_types().iter().enumerate() {
                    fields.push((i, self.expr(of, size)));
                }
                let turn = self.random.below(3);
                fields.rotate_left(turn);
                expr(Term::Make(Type::R, 0, fields))
            }
            of => {
                let cases = of.cases();
                // `None` ends most things early, so it is less likely.
                let case = self.random.below(cases.len()).max(self.random.below(2));
                let values = cases[case].1.iter().map(|t| self.expr(t, size));
                let values = values.collect::<Vec<_>>().into_iter().enumerate();
                expr(Term::Make(of.clone(), case, values.collect()))
            }
        }
    }

    fn program(mut self) -> Vec<Function> {
        let count = 1 + self.random.below(4);
        for i in 0..count {
            let parameters = if i + 1 == count {
                0
            } else {
                self.random.below(3)
            };
            let parameters: Vec<_> = (0..parameters)
                .map(|_| {
                    let of = self.ty(2);
                    (self.declare(of.clone(), false), of)
                })
                .collect();
            let result = self.ty(2);
            self.result = result.clone();
            let body = self.block(Some(&result), 3);
            self.scope.clear();
            self.functions.push(Function {
                parameters,
                result,
                body,
            });
        }
        self.functions
    }
}

fn same(of: &Type, value: Expr) -> Expr {
    match of {
        Type::Int | Type::Bool => value,
        _ => expr(Term::Same(of.clone(), Box::new(value))),
    }
}

/// Writes source text and records the span of every expression.
#[derive(Default)]
struct Writer {
    text: String,
    /// The types of the functions that [`Term::Same`] calls.
    same: Vec<Type>,
}

impl Writer {
    fn list<'e>(&mut self, items: impl Iterator<Item = &'e mut Expr>) {
        for (i, item) in items.enumerate() {
            if i > 0 {
                self.text += ", ";
            }
            self.expr(item);
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let start = self.text.len();
        match &mut e.term {
            Term::Int(n) if *n < 0 => self.text += &format!("({n})"),
            Term::Int(n) => self.text += &n.to_string(),
            Term::Bool(b) => self.text += &b.to_string(),
            Term::Variable(v) => self.text += &format!("v{v}"),
            Term::List(elements) => {
                self.text += "[";
                self.list(elements.iter_mut());
                self.text += "]";
            }
            Term::Make(Type::R, _, fields) => {
                self.text += "R(";
                for (i, (field, value)) in fields.iter_mut().enumerate() {
                    if i > 0 {
                        self.text += ", ";
                    }
                    self.text += &format!("{} = ", FIELDS[*field]);
                    self.expr(value);
                }
                self.text += ")";
            }
            Term::Make(of, case, values) => {
                if *of == Type::E {
                    self.text += "E.";
                }
                self.text += of.cases()[*case].0;
                if !values.is_empty() {
                    self.text += "(";
                    self.list(values.iter_mut().map(|v| &mut v.1));
                    self.text += ")";
                }
            }
            Term::Field(record, field) => {
                self.expr(record);
                self.text += &format!(".{}", FIELDS[*field]);
            }
            Term::Index(values, index) => {
                self.expr(values);
                self.text += "[";
                self.expr(index);
                self.text += "]";
            }
            Term::Binary(operator, a, b) => {
                self.text += "(";
                self.expr(a);
                self.text += &format!(" {operator} ");
                self.expr(b);
                self.text += ")";
            }
            Term::Equal(equal, a, b) => {
                self.text += "(";
                self.expr(a);
                self.text += if *equal { " == " } else { " != " };
                self.expr(b);
                self.text += ")";
            }
            Term::Builtin(name, arguments) => {
                self.text += &format!("{name}(");
                self.list(arguments.iter_mut());
                self.text += ")";
            }
            Term::Call(callee, arguments) => {
                self.text += &format!("f{callee}(");
                self.list(arguments.iter_mut());
                self.text += ")";
            }
            Term::Same(of, value) => {
                let known = self.same.iter().position(|t| t == of);
                let number = known.unwrap_or_else(|| {
                    self.same.push(of.clone());
                    self.same.len() - 1
                });
                self.text += &format!("same{number}(");
                self.expr(value);
                self.text += ")";
            }
            Term::Try(value) => {
                self.expr(value);
                self.text += "?";
            }
            Term::If(test, first, second) => {
                self.text += "(if ";
                self.expr(test);
                self.block(first);
                self.text += " else";
                self.block(second);
                self.text += ")";
            }
            Term::Match(of, value, arms) => {
                self.text += "(match ";
                self.expr(value);
                self.text += " { ";
                for arm in arms {
                    self.text += match arm.case {
                        Some(case) => of.cases()[case].0,
                        None => "_",
                    };
                    if !arm.binders.is_empty() {
                        let name = |b: &Option<usize>| b.map_or("_".into(), |v| format!("v{v}"));
                        let names: Vec<String> = arm.binders.iter().map(name).collect();
                        self.text += &format!("({})", names.join(", "));
                    }
                    self.text += " =>";
                    self.block(&mut arm.body);
                    self.text += ", ";
                }
                self.text += "})";
            }
        }
        e.span = (start, self.text.len());
    }

    fn block(&mut self, block: &mut Block) {
        self.text += " { ";
        for statement in &mut block.statements {
            self.statement(statement);
        }
        if let Some(tail) = &mut block.tail {
            self.expr(tail);
        }
        self.text += " }";
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Declare(variable, of, value) => {
                self.text += &format!("var v{variable}: {} = ", of.name());
                self.expr(value);
            }
            Statement::Assign(variable, value) => {
                self.text += &format!("v{variable} = ");
                self.expr(value);
            }
            Statement::AssignElement(variable, index, value) => {
                self.text += &format!("v{variable}[");
                self.expr(index);
                self.text += "] = ";
                self.expr(value);
            }
            Statement::AssignField(variable, field, value) => {
                self.text += &format!("v{variable}.{} = ", FIELDS[*field]);
                self.expr(value);
            }
            Statement::Run(value) => self.expr(value),
            Statement::ForEach(variable, values, body) => {
                self.text += &format!("for v{variable} in ");
                self.expr(values);
                self.block(body);
                self.text += "\n";
                return;
            }
            Statement::Return(test, value) => {
                self.text += "if ";
                self.expr(test);
                self.text += " { return ";
                self.expr(value);
                self.text += "; }\n";
                return;
            }
        }
        self.text += ";\n";
    }

    fn program(mut self, functions: &mut [Function]) -> String {
        self.text = format!("module random;\n{DEFINITIONS}");
        let last = functions.len() - 1;
        for (i, f) in functions.iter_mut().enumerate() {
            let parameters = f.parameters.iter();
            let parameters: Vec<_> = parameters
                .map(|(v, of)| format!("v{v}: {}", of.name()))
                .collect();
            let name = if i == last {
                "main".into()
            } else {
                format!("f{i}")
            };
            let result = f.result.name();
            self.text += &format!("fn {name}({}) -> {result}", parameters.join(", "));
            self.block(&mut f.body);
            self.text += "\n";
        }
        for (i, of) in self.same.iter().enumerate() {
            let of = of.name();
            self.text += &format!("fn same{i}(x: {of}) -> {of} {{ x }}\n");
        }
        self.text
    }
}

enum Stop {
    Return(Plain),
    Error(&'static str, (usize, usize)),
    /// The program runs for too long to be worth comparing.
    TooLong,
}

type Outcome<T> = Result<T, Stop>;

struct Evaluator<'f> {
    functions: &'f [Function],
    /// Every variable has its own number, so blocks need no scopes of their own.
    values: HashMap<usize, Plain>,
    steps: usize,
    /// Whether `?` in the current function works on `Option`, not `Result`.
    returns_option: bool,
}

impl Evaluator<'_> {
    fn eval(&mut self, e: &Expr) -> Outcome<Plain> {
        self.steps += 1;
        if self.steps > 20_000 {
            return Err(Stop::TooLong);
        }
        Ok(match &e.term {
            Term::Int(n) => Int(*n),
            Term::Bool(b) => Bool(*b),
            Term::Variable(v) => self.values[v].clone(),
            Term::List(elements) => List(self.all(elements)?),
            Term::Make(_, case, values) => {
                let mut ordered = vec![Bool(false); values.len()];
                for (position, value) in values {
                    ordered[*position] = self.eval(value)?;
                }
                Case(*case, ordered)
            }
            Term::Field(record, field) => match self.eval(record)? {
                Case(_, values) => values[*field].clone(),
                other => panic!("ill-typed: {other:?}"),
            },
            Term::Index(values, index) => {
                let values = self.eval(values)?.list();
                let position = self.eval(index)?.int();
                values[inside(position, values.len(), index)?].clone()
            }
            Term::Binary(operator, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                binary(*operator, a, b, e)?
            }
            Term::Equal(equal, a, b) => Bool((self.eval(a)? == self.eval(b)?) == *equal),
            Term::Builtin(name, arguments) => {
                let values = self.all(arguments)?;
                builtin(name, values, e)?
            }
            Term::Call(callee, arguments) => {
                let values = self.all(arguments)?;
                self.call(&self.functions[*callee], values)?
            }
            Term::Same(_, value) => self.eval(value)?,
            Term::Try(value) => {
                let value = self.eval(value)?;
                // `Ok` is case 0 and `Some` is case 1; both carry the value.
                match &value {
                    Case(1, v) if self.returns_option => v[0].clone(),
                    Case(0, v) if !self.returns_option => v[0].clone(),
                    _ => return Err(Stop::Return(value)),
                }
            }
            Term::If(test, first, second) => {
                let chosen = if self.eval(test)? == Bool(true) {
                    first
                } else {
                    second
                };
                self.block(chosen)?.unwrap_or(Bool(false))
            }
            Term::Match(_, value, arms) => {
                let Case(case, values) = self.eval(value)? else {
                    panic!("ill-typed")
                };
                let mut arms = arms.iter().filter(|a| a.case.is_none_or(|c| c == case));
                let arm = arms.next().expect("a fitting arm");
                for (binder, value) in arm.binders.iter().zip(values) {
                    if let Some(variable) = binder {
                        self.values.insert(*variable, value);
                    }
                }
                self.block(&arm.body)?.unwrap_or(Bool(false))
            }
        })
    }

    fn all(&mut self, items: &[Expr]) -> Outcome<Vec<Plain>> {
        items.iter().map(|e| self.eval(e)).collect()
    }

    fn block(&mut self, block: &Block) -> Outcome<Option<Plain>> {
        for statement in &block.statements {
            self.statement(statement)?;
        }
        block.tail.as_ref().map(|e| self.eval(e)).transpose()
    }

    fn statement(&mut self, statement: &Statement) -> Outcome<()> {
        match statement {
            Statement::Declare(variable, _, value) | Statement::Assign(variable, value) => {
                let value = self.eval(value)?;
                self.values.insert(*variable, value);
            }
            Statement::AssignElement(variable, index, value) => {
                let position = self.eval(index)?.int();
                let value = self.eval(value)?;
                let mut values = self.values[variable].clone().list();
                let position = inside(position, values.len(), index)?;
                values[position] = value;
                self.values.insert(*variable, List(values));
            }
            Statement::AssignField(variable, field, value) => {
                let value = self.eval(value)?;
                let Some(Case(_, values)) = self.values.get_mut(variable) else {
                    panic!("ill-typed")
                };
                values[*field] = value;
            }
            Statement::Run(value) => drop(self.eval(value)?),
            Statement::ForEach(variable, values, body) => {
                for element in self.eval(values)?.list() {
                    self.values.insert(*variable, element);
                    self.block(body)?;
                }
            }
            Statement::Return(test, value) => {
                if self.eval(test)? == Bool(true) {
                    return Err(Stop::Return(self.eval(value)?));
                }
            }
        }
        Ok(())
    }

    fn call(&mut self, f: &Function, arguments: Vec<Plain>) -> Outcome<Plain> {
        let names = f.parameters.iter().map(|p| p.0);
        let caller = std::mem::replace(&mut self.values, names.zip(arguments).collect());
        let returns = matches!(f.result, Type::Option(_));
        let outer = std::mem::replace(&mut self.returns_option, returns);
        let result = self.block(&f.body);
        self.returns_option = outer;
        self.values = caller;
        match result {
            Err(Stop::Return(value)) => Ok(value),
            result => result.map(|value| value.expect("a value")),
        }
    }
}

fn inside(index: i64, length: usize, at: &Expr) -> Outcome<usize> {
    match usize::try_from(index) {
        Ok(i) if i < length => Ok(i),
        _ => Err(Stop::Error("NEXA-INDEX-0001", at.span)),
    }
}

fn none() -> Plain {
    Case(0, vec![])
}

/// What is inside an `Option`, if anything.
fn inner(value: Plain) -> Option<Plain> {
    match value {
        Case(1, mut v) => v.pop(),
        Case(0, _) => None,
        other => panic!("ill-typed: {other:?}"),
    }
}

fn binary(operator: char, a: Plain, b: Plain, at: &Expr) -> Outcome<Plain> {
    let elements = match (a, b) {
        (Int(a), Int(b)) => {
            let (a, b) = (i128::from(a), i128::from(b));
            let result = match operator {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                _ if b == 0 => return Err(Stop::Error("NEXA-ARITH-0002", at.span)),
                '/' => a / b,
                _ => a % b,
            };
            let result = i64::try_from(result).map(Int);
            return result.map_err(|_| Stop::Error("NEXA-ARITH-0001", at.span));
        }
        (List(a), List(b)) if a.len() != b.len() => {
            return Err(Stop::Error("NEXA-SHAPE-0001", at.span));
        }
        (List(a), List(b)) => a.into_iter().zip(b).collect::<Vec<_>>(),
        (List(a), b) => a.into_iter().map(|a| (a, b.clone())).collect(),
        (a, List(b)) => b.into_iter().map(|b| (a.clone(), b)).collect(),
        // At least one side is an `Option`.
        (a, b) => {
            let number = |x: Plain| match x {
                Int(_) => Some(x),
                option => inner(option),
            };
            return Ok(match (number(a), number(b)) {
                (Some(a), Some(b)) => Case(1, vec![binary(operator, a, b, at)?]),
                _ => none(),
            });
        }
    };
    let results = elements
        .into_iter()
        .map(|(a, b)| binary(operator, a, b, at));
    results.collect::<Outcome<_>>().map(List)
}

fn builtin(name: &str, mut values: Vec<Plain>, at: &Expr) -> Outcome<Plain> {
    let first = values.remove(0);
    Ok(match name {
        "length" => Int(first.list().len() as i64),
        "sum" => {
            let mut total = Int(0);
            for x in first.list() {
                total = binary('+', total, x, at)?;
            }
            total
        }
        "push" => {
            let mut array = first.list();
            array.push(values.remove(0));
            List(array)
        }
        "value_or" => inner(first).unwrap_or(values.remove(0)),
        "present" => List(first.list().into_iter().filter_map(inner).collect()),
        "count_missing" => {
            let missing = first.list().into_iter().filter(|x| *x == none());
            Int(missing.count() as i64)
        }
        "fill_missing" => {
            let other = values.remove(0);
            let filled = first.list().into_iter();
            List(filled.map(|x| inner(x).unwrap_or(other.clone())).collect())
        }
        other => panic!("{other}"),
    })
}

#[test]
fn values_behave_as_if_always_copied() {
    let mut random = Random(setting("NEXA_FUZZ_SEED", 1).wrapping_mul(0x1_0000_0005));
    let iterations = setting("NEXA_FUZZ_ITERATIONS", 4_000);
    let mut outcomes: HashMap<&str, u64> = HashMap::new();
    for _ in 0..iterations {
        let generator = Generator {
            random: Random(random.next()),
            scope: Vec::new(),
            variables: 0,
            functions: Vec::new(),
            result: Type::Int,
        };
        let mut functions = generator.program();
        let source = Writer::default().program(&mut functions);
        let mut evaluator = Evaluator {
            functions: &functions,
            values: HashMap::new(),
            steps: 0,
            returns_option: false,
        };
        let main = functions.last().unwrap();
        let expected = evaluator.call(main, Vec::new());
        if matches!(expected, Err(Stop::TooLong)) {
            *outcomes.entry("too long").or_default() += 1;
            continue;
        }
        let found = execute_typed(source.as_bytes(), &Options::default());
        let kind = match (&expected, &found) {
            (Ok(value), Ok((found, ty))) => {
                let (of, value) = (main.result.name(), value.json(&main.result));
                let json = format!("{{\"type\":\"{of}\",\"value\":{value}}}");
                assert_eq!(found.to_json(ty), json, "{source}");
                "value"
            }
            (Err(Stop::Error(code, span)), Err(d)) => {
                let place = match d.location {
                    Location::Span(s) => (s.start, s.end),
                    _ => panic!("no span"),
                };
                let found = (d.code.as_str(), place);
                assert_eq!(found, (*code, *span), "{}\n{source}", d.message);
                *code
            }
            _ => panic!("got {found:?}\n{source}"),
        };
        *outcomes.entry(kind).or_default() += 1;
    }
    println!("{outcomes:?}");
    let share = |kind| outcomes.get(kind).copied().unwrap_or(0) * 100 / iterations;
    assert!(
        share("value") >= 30,
        "too few programs finish: {outcomes:?}"
    );
    assert!(share("too long") <= 5, "{outcomes:?}");
}
