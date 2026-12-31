//! Runs random programs that change variables and arrays, and compares each outcome
//! with a second evaluator that copies every array at every read. Sharing, slices,
//! and last-use hand-over (ADR-003) must never be visible.
//!
//! `NEXA_FUZZ_ITERATIONS` and `NEXA_FUZZ_SEED` select a longer or different run.

use std::collections::HashMap;

use nexa::{Code, Location, Options, Stage, execute};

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

/// How deep the arrays are nested: 0 is I64, 1 is `Array<I64>`, 2 is an array of those.
type Depth = usize;

fn type_name(depth: Depth) -> String {
    format!("{}I64{}", "Array<".repeat(depth), ">".repeat(depth))
}

#[derive(Clone, Debug, PartialEq)]
enum Plain {
    Number(i64),
    List(Vec<Plain>),
}
use Plain::{List, Number};

impl Plain {
    fn number(self) -> i64 {
        match self {
            Number(n) => n,
            List(_) => panic!("ill-typed"),
        }
    }

    fn list(self) -> Vec<Plain> {
        match self {
            List(v) => v,
            Number(_) => panic!("ill-typed"),
        }
    }

    fn json(&self) -> String {
        match self {
            Number(n) => format!("\"{n}\""),
            List(v) => {
                let elements: Vec<_> = v.iter().map(Plain::json).collect();
                format!("[{}]", elements.join(","))
            }
        }
    }
}

#[derive(Debug)]
enum Term {
    Constant(i64),
    Variable(usize),
    Array(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, Box<Expr>, Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
    /// A built-in function or a function of the module.
    Call(String, Vec<Expr>),
    If(Box<Test>, Box<Block>, Box<Block>),
}

/// `left operator right`, where the operands have the same type.
#[derive(Debug)]
struct Test(&'static str, Expr, Expr);

#[derive(Debug)]
struct Expr {
    term: Term,
    span: (usize, usize),
}

#[derive(Debug)]
enum Statement {
    Declare(usize, Depth, Expr),
    Assign(usize, Expr),
    AssignElement(usize, Expr, Expr),
    If(Test, Block, Option<Block>),
    Return(Test, Expr),
    For(usize, i64, i64, Block),
    ForEach(usize, Expr, Block),
}

#[derive(Debug)]
struct Block {
    statements: Vec<Statement>,
    tail: Option<Expr>,
}

#[derive(Debug)]
struct Function {
    parameters: Vec<(usize, Depth)>,
    result: Depth,
    body: Block,
}

struct Generator {
    random: Random,
    /// Variables in scope: number, type, and whether they can change.
    scope: Vec<(usize, Depth, bool)>,
    variables: usize,
    functions: Vec<Function>,
    result: Depth,
}

fn expr(term: Term) -> Expr {
    Expr { term, span: (0, 0) }
}

impl Generator {
    fn declare(&mut self, of: Depth, mutable: bool) -> usize {
        self.variables += 1;
        self.scope.push((self.variables, of, mutable));
        self.variables
    }

    fn a_variable(
        &mut self,
        fits: impl Fn(&(usize, Depth, bool)) -> bool,
    ) -> Option<(usize, Depth)> {
        let fitting: Vec<_> = self.scope.iter().filter(|v| fits(v)).collect();
        let count = fitting.len();
        (count > 0).then(|| {
            // Recent variables are more likely, so that values flow through them.
            let i = self.random.below(count).max(self.random.below(count));
            (fitting[i].0, fitting[i].1)
        })
    }

    fn block(&mut self, tail: Option<Depth>, size: usize) -> Block {
        let outer = self.scope.len();
        let mut statements = Vec::new();
        for _ in 0..self.random.below(size.min(4) + 1) {
            statements.extend(self.statement(size - 1));
        }
        let tail = tail.map(|of| self.expr(of, size));
        self.scope.truncate(outer);
        Block { statements, tail }
    }

    fn statement(&mut self, size: usize) -> Option<Statement> {
        Some(match self.random.below(10) {
            0..=2 => {
                let of = [0, 1, 1, 1, 2][self.random.below(5)];
                let value = self.expr(of, size);
                let mutable = self.random.below(4) > 0;
                Statement::Declare(self.declare(of, mutable), of, value)
            }
            3 | 4 => {
                let (variable, of) = self.a_variable(|v| v.2)?;
                Statement::Assign(variable, self.expr(of, size))
            }
            5 | 6 => {
                let (variable, of) = self.a_variable(|v| v.2 && v.1 > 0)?;
                let index = self.index();
                Statement::AssignElement(variable, index, self.expr(of - 1, size))
            }
            7 if size > 0 => {
                let test = self.test(size);
                let first = self.block(None, size);
                let second = (self.random.below(2) == 0).then(|| self.block(None, size));
                Statement::If(test, first, second)
            }
            8 if size > 0 => {
                let outer = self.scope.len();
                if self.random.below(2) == 0 {
                    let array = self.expr(1 + self.random.0 as usize % 2, size);
                    let of = depth_of(&array, &self.scope, &self.functions) - 1;
                    let variable = self.declare(of, false);
                    let body = self.block(None, size);
                    self.scope.truncate(outer);
                    return Some(Statement::ForEach(variable, array, body));
                }
                let from = self.random.below(2) as i64;
                let to = self.random.below(4) as i64;
                let variable = self.declare(0, false);
                let body = self.block(None, size);
                self.scope.truncate(outer);
                Statement::For(variable, from, to, body)
            }
            9 if self.random.below(3) == 0 => {
                let test = self.test(0);
                Statement::Return(test, self.expr(self.result, size))
            }
            _ => return None,
        })
    }

    /// Mostly small, so that it often lies inside an array.
    fn index(&mut self) -> Expr {
        if self.random.below(12) == 0 {
            return self.expr(0, 1);
        }
        expr(Term::Constant([0, 0, 0, 1][self.random.below(4)]))
    }

    fn test(&mut self, size: usize) -> Test {
        let of = self.random.below(2);
        let operators: &[_] = match of {
            0 => &["<", "<=", "==", "!=", ">", ">="],
            _ => &["==", "!="],
        };
        let operator = operators[self.random.below(operators.len())];
        Test(operator, self.expr(of, size), self.expr(of, size))
    }

    fn expr(&mut self, of: Depth, size: usize) -> Expr {
        let leaf = size == 0 || self.random.below(4) == 0;
        if leaf
            && let Some((variable, _)) = self.a_variable(|v| v.1 == of)
            && self.random.below(8) > 0
        {
            return expr(Term::Variable(variable));
        }
        if of == 0 && leaf {
            let large = self.random.below(40) == 0;
            let small = self.random.below(12) as i64 - 3;
            return expr(Term::Constant(if large { i64::MAX - 2 } else { small }));
        }
        let size = size.saturating_sub(1);
        let one = |g: &mut Self, of| Box::new(g.expr(of, size));
        if !leaf {
            let choice = self.random.below(if of == 2 { 5 } else { 10 });
            match choice {
                0 => {
                    let test = Box::new(self.test(size));
                    let first = Box::new(self.block(Some(of), size));
                    return expr(Term::If(test, first, Box::new(self.block(Some(of), size))));
                }
                1 => {
                    let callable =
                        (0..self.functions.len()).filter(|i| self.functions[*i].result == of);
                    let callable: Vec<_> = callable.collect();
                    if !callable.is_empty() {
                        let callee = callable[self.random.below(callable.len())];
                        let types: Vec<_> = self.functions[callee].parameters.clone();
                        let arguments = types.iter().map(|p| self.expr(p.1, size)).collect();
                        return expr(Term::Call(format!("f{callee}"), arguments));
                    }
                }
                2 if of > 0 => {
                    let arguments = vec![self.expr(of, size), self.expr(of - 1, size)];
                    return expr(Term::Call("push".into(), arguments));
                }
                3 if of > 0 => {
                    let array = one(self, of);
                    let start = Box::new(expr(Term::Constant(self.random.below(2) as i64)));
                    let end = Box::new(expr(Term::Constant([2, 2, 2, 1, 3][self.random.below(5)])));
                    return expr(Term::Slice(array, start, end));
                }
                2..=4 if of < 2 => {
                    return expr(Term::Index(one(self, of + 1), Box::new(self.index())));
                }
                5 => return expr(Term::Negate(one(self, of))),
                6.. => {
                    let operator = ['+', '+', '-', '-', '*', '*', '/', '%'][self.random.below(8)];
                    // Two arrays, or an array and a number.
                    let (a, b) = [(of, of), (of, 0), (of, 0), (0, of)][self.random.below(4)];
                    let left = one(self, a);
                    return expr(Term::Binary(operator, left, one(self, b)));
                }
                _ => {}
            }
        }
        if of == 0 {
            let (name, of) = [("sum", 1), ("length", 1), ("length", 2)][self.random.below(3)];
            return expr(Term::Call(name.into(), vec![self.expr(of, size)]));
        }
        let count = 2 + self.random.below(5) / 3;
        if self.random.below(6) == 0 {
            let value = self.expr(of - 1, size);
            let times = expr(Term::Constant(count as i64));
            return expr(Term::Call("repeat".into(), vec![value, times]));
        }
        expr(Term::Array(
            (0..count).map(|_| self.expr(of - 1, size)).collect(),
        ))
    }

    fn program(mut self) -> Vec<Function> {
        let count = 1 + self.random.below(4);
        for i in 0..count {
            let parameters = if i + 1 == count {
                0
            } else {
                self.random.below(4)
            };
            let parameters: Vec<_> = (0..parameters)
                .map(|_| {
                    let of = [0, 1, 1, 2][self.random.below(4)];
                    (self.declare(of, false), of)
                })
                .collect();
            self.result = [0, 1, 1, 2][self.random.below(4)];
            let body = self.block(Some(self.result), 4);
            self.scope.clear();
            let result = self.result;
            self.functions.push(Function {
                parameters,
                result,
                body,
            });
        }
        self.functions
    }
}

/// The type of a generated expression.
fn depth_of(e: &Expr, scope: &[(usize, Depth, bool)], functions: &[Function]) -> Depth {
    let of = |e| depth_of(e, scope, functions);
    match &e.term {
        Term::Constant(_) => 0,
        Term::Variable(v) => scope.iter().find(|s| s.0 == *v).expect("in scope").1,
        Term::Array(elements) => 1 + of(&elements[0]),
        Term::Index(array, _) => of(array) - 1,
        Term::Slice(array, ..) => of(array),
        Term::Binary(_, a, b) => of(a).max(of(b)),
        Term::Negate(x) => of(x),
        Term::Call(name, arguments) => match &**name {
            "push" => of(&arguments[0]),
            "repeat" => 1 + of(&arguments[0]),
            "sum" | "length" => 0,
            name => functions[name[1..].parse::<usize>().unwrap()].result,
        },
        // The variables of the block are gone, so its last expression says too little.
        Term::If(_, first, _) => {
            let mut inner = scope.to_vec();
            for statement in &first.statements {
                if let Statement::Declare(variable, of, _) = statement {
                    inner.push((*variable, *of, false));
                }
            }
            depth_of(first.tail.as_ref().unwrap(), &inner, functions)
        }
    }
}

/// Writes source text and records the span of every expression.
#[derive(Default)]
struct Writer(String);

impl Writer {
    fn list(&mut self, items: &mut [Expr]) {
        for (i, item) in items.iter_mut().enumerate() {
            if i > 0 {
                self.0 += ", ";
            }
            self.expr(item);
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let start = self.0.len();
        match &mut e.term {
            Term::Constant(n) if *n < 0 => self.0 += &format!("({n})"),
            Term::Constant(n) => self.0 += &n.to_string(),
            Term::Variable(v) => self.0 += &format!("v{v}"),
            Term::Array(elements) => {
                self.0 += "[";
                self.list(elements);
                self.0 += "]";
            }
            Term::Index(array, index) => {
                self.expr(array);
                self.0 += "[";
                self.expr(index);
                self.0 += "]";
            }
            Term::Slice(array, from, to) => {
                self.expr(array);
                self.0 += "[";
                self.expr(from);
                self.0 += "..";
                self.expr(to);
                self.0 += "]";
            }
            Term::Binary(operator, a, b) => {
                self.0 += "(";
                self.expr(a);
                self.0 += &format!(" {operator} ");
                self.expr(b);
                self.0 += ")";
            }
            Term::Negate(x) => {
                self.0 += "(-";
                self.expr(x);
                self.0 += ")";
            }
            Term::Call(name, arguments) => {
                self.0 += &format!("{name}(");
                self.list(arguments);
                self.0 += ")";
            }
            Term::If(test, first, second) => {
                // Parentheses let an index follow, and an `if` start a statement.
                self.0 += "(if ";
                self.test(test);
                self.block(first);
                self.0 += " else";
                self.block(second);
                self.0 += ")";
            }
        }
        e.span = (start, self.0.len());
    }

    fn test(&mut self, test: &mut Test) {
        self.expr(&mut test.1);
        self.0 += &format!(" {} ", test.0);
        self.expr(&mut test.2);
    }

    fn block(&mut self, block: &mut Block) {
        self.0 += " { ";
        for statement in &mut block.statements {
            self.statement(statement);
        }
        if let Some(tail) = &mut block.tail {
            self.expr(tail);
        }
        self.0 += " }";
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Declare(variable, of, value) => {
                self.0 += &format!("var v{variable}: {} = ", type_name(*of));
                self.expr(value);
                self.0 += "; ";
            }
            Statement::Assign(variable, value) => {
                self.0 += &format!("v{variable} = ");
                self.expr(value);
                self.0 += "; ";
            }
            Statement::AssignElement(variable, index, value) => {
                self.0 += &format!("v{variable}[");
                self.expr(index);
                self.0 += "] = ";
                self.expr(value);
                self.0 += "; ";
            }
            Statement::If(test, first, second) => {
                self.0 += "if ";
                self.test(test);
                self.block(first);
                if let Some(second) = second {
                    self.0 += " else";
                    self.block(second);
                    // Without it, a `[` that follows would continue the `if`.
                    self.0 += ";";
                }
                self.0 += "\n";
            }
            Statement::Return(test, value) => {
                self.0 += "if ";
                self.test(test);
                self.0 += " { return ";
                self.expr(value);
                self.0 += "; }\n";
            }
            Statement::For(variable, from, to, body) => {
                self.0 += &format!("for v{variable} in {from}..{to}");
                self.block(body);
                self.0 += "\n";
            }
            Statement::ForEach(variable, array, body) => {
                self.0 += &format!("for v{variable} in ");
                self.expr(array);
                self.block(body);
                self.0 += "\n";
            }
        }
    }

    fn program(mut self, functions: &mut [Function]) -> String {
        self.0 = "module random;\n".into();
        let last = functions.len() - 1;
        for (i, f) in functions.iter_mut().enumerate() {
            let parameters = f.parameters.iter();
            let parameters: Vec<_> = parameters
                .map(|(v, of)| format!("v{v}: {}", type_name(*of)))
                .collect();
            let name = if i == last {
                "main".into()
            } else {
                format!("f{i}")
            };
            let result = type_name(f.result);
            self.0 += &format!("fn {name}({}) -> {result}", parameters.join(", "));
            self.block(&mut f.body);
            self.0 += "\n";
        }
        self.0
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
}

impl Evaluator<'_> {
    fn eval(&mut self, e: &Expr) -> Outcome<Plain> {
        self.steps += 1;
        if self.steps > 20_000 {
            return Err(Stop::TooLong);
        }
        Ok(match &e.term {
            Term::Constant(n) => Number(*n),
            Term::Variable(v) => self.values[v].clone(),
            Term::Array(elements) => List(self.all(elements)?),
            Term::Index(array, index) => {
                let array = self.eval(array)?.list();
                let position = self.eval(index)?.number();
                array[inside(position, array.len(), index)?].clone()
            }
            Term::Slice(array, from, to) => {
                let array = self.eval(array)?.list();
                let (from, to) = (self.eval(from)?.number(), self.eval(to)?.number());
                if from < 0 || from > to || to as usize > array.len() {
                    return Err(Stop::Error("NEXA-INDEX-0001", e.span));
                }
                List(array[from as usize..to as usize].to_vec())
            }
            Term::Binary(operator, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                binary(*operator, a, b, e)?
            }
            Term::Negate(x) => binary('-', Number(0), self.eval(x)?, e)?,
            Term::Call(name, arguments) => {
                let mut values = self.all(arguments)?;
                match &**name {
                    "length" => Number(values.remove(0).list().len() as i64),
                    "push" => {
                        let mut array = values.remove(0).list();
                        array.push(values.remove(0));
                        List(array)
                    }
                    "repeat" => {
                        let times = values[1].clone().number();
                        List(vec![values.remove(0); times as usize])
                    }
                    "sum" => {
                        let mut total = Number(0);
                        for x in values.remove(0).list() {
                            total = binary('+', total, x, e)?;
                        }
                        total
                    }
                    name => {
                        let f = &self.functions[name[1..].parse::<usize>().unwrap()];
                        self.call(f, values)?
                    }
                }
            }
            Term::If(test, first, second) => {
                let chosen = if self.test(test)? { first } else { second };
                self.block(chosen)?.expect("a value")
            }
        })
    }

    fn all(&mut self, items: &[Expr]) -> Outcome<Vec<Plain>> {
        items.iter().map(|e| self.eval(e)).collect()
    }

    fn test(&mut self, Test(operator, a, b): &Test) -> Outcome<bool> {
        let (a, b) = (self.eval(a)?, self.eval(b)?);
        Ok(match *operator {
            "==" => a == b,
            "!=" => a != b,
            "<" => a.number() < b.number(),
            "<=" => a.number() <= b.number(),
            ">" => a.number() > b.number(),
            _ => a.number() >= b.number(),
        })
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
                let position = self.eval(index)?.number();
                let value = self.eval(value)?;
                let mut array = self.values[variable].clone().list();
                let position = inside(position, array.len(), index)?;
                array[position] = value;
                self.values.insert(*variable, List(array));
            }
            Statement::If(test, first, second) => {
                if self.test(test)? {
                    self.block(first)?;
                } else if let Some(second) = second {
                    self.block(second)?;
                }
            }
            Statement::Return(test, value) => {
                if self.test(test)? {
                    return Err(Stop::Return(self.eval(value)?));
                }
            }
            Statement::For(variable, from, to, body) => {
                for i in *from..*to {
                    self.values.insert(*variable, Number(i));
                    self.block(body)?;
                }
            }
            Statement::ForEach(variable, array, body) => {
                for element in self.eval(array)?.list() {
                    self.values.insert(*variable, element);
                    self.block(body)?;
                }
            }
        }
        Ok(())
    }

    fn call(&mut self, f: &Function, arguments: Vec<Plain>) -> Outcome<Plain> {
        let names = f.parameters.iter().map(|p| p.0);
        let caller = std::mem::replace(&mut self.values, names.zip(arguments).collect());
        let result = self.block(&f.body);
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

fn binary(operator: char, a: Plain, b: Plain, at: &Expr) -> Outcome<Plain> {
    let elements = match (a, b) {
        (Number(a), Number(b)) => {
            let (a, b) = (i128::from(a), i128::from(b));
            let result = match operator {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                _ if b == 0 => return Err(Stop::Error("NEXA-ARITH-0002", at.span)),
                '/' => a / b,
                _ => a % b,
            };
            let result = i64::try_from(result).map(Number);
            return result.map_err(|_| Stop::Error("NEXA-ARITH-0001", at.span));
        }
        (List(a), List(b)) if a.len() != b.len() => {
            return Err(Stop::Error("NEXA-SHAPE-0001", at.span));
        }
        (List(a), List(b)) => a.into_iter().zip(b).collect::<Vec<_>>(),
        (List(a), b) => a.into_iter().map(|a| (a, b.clone())).collect(),
        (a, List(b)) => b.into_iter().map(|b| (a.clone(), b)).collect(),
    };
    let results = elements
        .into_iter()
        .map(|(a, b)| binary(operator, a, b, at));
    results.collect::<Outcome<_>>().map(List)
}

#[test]
fn sharing_is_never_visible() {
    let mut random = Random(setting("NEXA_FUZZ_SEED", 1).wrapping_mul(0x1_0000_0003));
    let iterations = setting("NEXA_FUZZ_ITERATIONS", 5_000);
    let mut outcomes: HashMap<&str, u64> = HashMap::new();
    for _ in 0..iterations {
        let generator = Generator {
            random: Random(random.next()),
            scope: Vec::new(),
            variables: 0,
            functions: Vec::new(),
            result: 0,
        };
        let mut functions = generator.program();
        let source = Writer::default().program(&mut functions);
        let mut evaluator = Evaluator {
            functions: &functions,
            values: HashMap::new(),
            steps: 0,
        };
        let main = functions.last().unwrap();
        let expected = evaluator.call(main, Vec::new());
        let found = match &expected {
            Err(Stop::TooLong) => {
                *outcomes.entry("too long").or_default() += 1;
                continue;
            }
            _ => execute(source.as_bytes(), &Options::default()),
        };
        let kind = match (&expected, &found) {
            (Ok(value), Ok(found)) => {
                let of = type_name(main.result);
                let json = format!("{{\"type\":\"{of}\",\"value\":{}}}", value.json());
                assert_eq!(found.to_json(&found.ty()), json, "{source}");
                "value"
            }
            // The checker sees some different lengths before anything runs.
            (_, Err(d)) if d.stage == Stage::TypeCheck && d.code == Code::ShapeMismatch => {
                "found by the checker"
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
    assert!(share("found by the checker") <= 35, "{outcomes:?}");
}
