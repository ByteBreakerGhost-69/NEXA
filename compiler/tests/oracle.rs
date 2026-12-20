//! Runs random well-typed programs and compares each outcome with a second,
//! separately written evaluator that computes integers in 128 bits.
//!
//! `NEXA_FUZZ_ITERATIONS` and `NEXA_FUZZ_SEED` select a longer or different run.

use nexa::{Location, Options, Value, execute};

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

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

fn setting(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(text) => text.parse().expect("the setting must be a number"),
        Err(_) => default,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Type {
    I,
    F,
    B,
}
use Type::{B, F, I};

#[derive(Clone, Copy, Debug)]
enum Plain {
    Int(i128),
    Float(f64),
    Bool(bool),
}
use Plain::{Bool, Float, Int};

#[derive(Debug)]
enum Term {
    Constant(Plain),
    Variable(usize),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Body>, Box<Body>),
    Call(usize, Vec<Expr>),
}

#[derive(Debug)]
struct Expr {
    term: Term,
    /// Where `Writer` put the expression, including its parentheses.
    span: (usize, usize),
}

/// `for variable in from..to { if test { return result; } else { }; }`
#[derive(Debug)]
struct Loop {
    variable: usize,
    from: Expr,
    to: Expr,
    test: Expr,
    result: Expr,
}

#[derive(Debug)]
struct Body {
    bindings: Vec<(usize, Expr)>,
    search: Option<Loop>,
    tail: Expr,
}

#[derive(Debug)]
struct Function {
    parameters: Vec<(usize, Type)>,
    result: Type,
    body: Body,
}

struct Generator {
    random: Random,
    /// Variables in scope: number and type.
    scope: Vec<(usize, Type)>,
    variables: usize,
    functions: Vec<Function>,
    result: Type,
}

const MIN: i128 = i64::MIN as i128;
const MAX: i128 = i64::MAX as i128;

impl Generator {
    fn variable(&mut self, of: Type) -> usize {
        self.variables += 1;
        self.scope.push((self.variables, of));
        self.variables
    }

    fn body(&mut self, of: Type, depth: usize) -> Body {
        let outer = self.scope.len();
        let mut bindings = Vec::new();
        for _ in 0..self.random.below(3) {
            let of = self.random.pick(&[I, F, B]);
            let value = self.expr(of, depth);
            bindings.push((self.variable(of), value));
        }
        let search = (self.random.below(4) == 0).then(|| {
            // Small bounds keep nested loops short.
            let from = constant(Int(self.random.below(4) as i128 - 2));
            let to = constant(Int(self.random.below(5) as i128));
            let variable = self.variable(I);
            let test = self.expr(B, depth);
            let result = self.expr(self.result, depth);
            self.scope.pop();
            Loop {
                variable,
                from,
                to,
                test,
                result,
            }
        });
        let tail = self.expr(of, depth);
        self.scope.truncate(outer);
        Body {
            bindings,
            search,
            tail,
        }
    }

    fn leaf(&mut self, of: Type) -> Term {
        let fitting: Vec<_> = self.scope.iter().filter(|v| v.1 == of).collect();
        if !fitting.is_empty() && self.random.below(3) > 0 {
            return Term::Variable(fitting[self.random.below(fitting.len())].0);
        }
        Term::Constant(match of {
            I => {
                let small = self.random.below(21) as i128 - 10;
                let values = [0, 1, -1, small, small, 1 << 32, MAX, MAX - 1, MIN, MIN + 1];
                Int(self.random.pick(&values))
            }
            F => {
                let values = [
                    0.0,
                    1.0,
                    0.1,
                    2.5,
                    3.0,
                    1e16,
                    1e200,
                    1e-200,
                    5e-324,
                    f64::MAX,
                ];
                Float(self.random.pick(&values))
            }
            B => Bool(self.random.below(2) == 0),
        })
    }

    fn expr(&mut self, of: Type, depth: usize) -> Expr {
        if depth == 0 || self.random.below(5) == 0 {
            return expr(self.leaf(of));
        }
        let depth = depth - 1;
        match self.random.below(8) {
            0 => {
                let condition = Box::new(self.expr(B, depth));
                let then = Box::new(self.body(of, depth));
                return expr(Term::If(condition, then, Box::new(self.body(of, depth))));
            }
            1 => {
                let count = self.functions.len();
                let callable = (0..count).filter(|i| self.functions[*i].result == of);
                let callable: Vec<_> = callable.collect();
                if !callable.is_empty() {
                    let callee = self.random.pick(&callable);
                    let types: Vec<_> = self.functions[callee].parameters.clone();
                    let arguments = types.iter().map(|p| self.expr(p.1, depth)).collect();
                    return expr(Term::Call(callee, arguments));
                }
            }
            2 if of == B => return expr(Term::Not(Box::new(self.expr(B, depth)))),
            2 => return expr(Term::Negate(Box::new(self.expr(of, depth)))),
            _ => {}
        }
        let (operator, operands) = match of {
            I => (self.random.pick(&["+", "-", "*", "/", "%"]), I),
            F => (self.random.pick(&["+", "-", "*", "/"]), F),
            B if self.random.below(3) == 0 => (self.random.pick(&["and", "or"]), B),
            B => {
                let operands = self.random.pick(&[I, I, F, F, B]);
                let operators = ["==", "!=", "<", "<=", ">", ">="];
                let count = if operands == B { 2 } else { 6 };
                (operators[self.random.below(count)], operands)
            }
        };
        let left = Box::new(self.expr(operands, depth));
        let right = Box::new(self.expr(operands, depth));
        expr(Term::Binary(operator, left, right))
    }

    fn program(mut self) -> Vec<Function> {
        let count = 1 + self.random.below(4);
        for i in 0..count {
            let main = i + 1 == count;
            let parameters = if main { 0 } else { self.random.below(4) };
            let parameters: Vec<_> = (0..parameters)
                .map(|_| {
                    let of = self.random.pick(&[I, F, B]);
                    (self.variable(of), of)
                })
                .collect();
            let result = self.random.pick(&[I, I, F, B]);
            self.result = result;
            let depth = 2 + self.random.below(3);
            let body = self.body(result, depth);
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

fn expr(term: Term) -> Expr {
    Expr { term, span: (0, 0) }
}

fn constant(value: Plain) -> Expr {
    expr(Term::Constant(value))
}

/// Writes source text and records the span of every expression.
struct Writer(String);

impl Writer {
    fn expr(&mut self, e: &mut Expr) {
        let start = self.0.len();
        match &mut e.term {
            Term::Constant(Int(value)) if *value < 0 => self.0 += &format!("({value})"),
            Term::Constant(Int(value)) => self.0 += &value.to_string(),
            // `{:.1}` writes every digit, as grammar v0.1 has no exponents.
            Term::Constant(Float(value)) if value.fract() == 0.0 => {
                self.0 += &format!("{value:.1}");
            }
            Term::Constant(Float(value)) => self.0 += &value.to_string(),
            Term::Constant(Bool(value)) => self.0 += &value.to_string(),
            Term::Variable(i) => self.0 += &format!("v{i}"),
            Term::Negate(x) => {
                self.0 += "(-";
                self.expr(x);
                self.0 += ")";
            }
            Term::Not(x) => {
                self.0 += "(not ";
                self.expr(x);
                self.0 += ")";
            }
            Term::Binary(operator, a, b) => {
                self.0 += "(";
                self.expr(a);
                self.0 += &format!(" {operator} ");
                self.expr(b);
                self.0 += ")";
            }
            Term::If(condition, then, otherwise) => {
                self.0 += "if ";
                self.expr(condition);
                self.0 += " { ";
                self.body(then);
                self.0 += " } else { ";
                self.body(otherwise);
                self.0 += " }";
            }
            Term::Call(callee, arguments) => {
                self.0 += &format!("f{callee}(");
                for (i, argument) in arguments.iter_mut().enumerate() {
                    if i > 0 {
                        self.0 += ", ";
                    }
                    self.expr(argument);
                }
                self.0 += ")";
            }
        }
        e.span = (start, self.0.len());
    }

    fn body(&mut self, body: &mut Body) {
        for (variable, value) in &mut body.bindings {
            self.0 += &format!("let v{variable} = ");
            self.expr(value);
            self.0 += "; ";
        }
        if let Some(search) = &mut body.search {
            self.0 += &format!("for v{} in ", search.variable);
            self.expr(&mut search.from);
            self.0 += "..";
            self.expr(&mut search.to);
            self.0 += " { if ";
            self.expr(&mut search.test);
            self.0 += " { return ";
            self.expr(&mut search.result);
            self.0 += "; } else { }; } ";
        }
        self.expr(&mut body.tail);
    }

    fn program(mut self, functions: &mut [Function]) -> String {
        let name = |of| match of {
            I => "I64",
            F => "F64",
            B => "Bool",
        };
        let last = functions.len() - 1;
        for (i, f) in functions.iter_mut().enumerate() {
            let parameters = f.parameters.iter();
            let parameters: Vec<_> = parameters
                .map(|(v, of)| format!("v{v}: {}", name(*of)))
                .collect();
            let title = if i == last {
                "main".into()
            } else {
                format!("f{i}")
            };
            let (parameters, result) = (parameters.join(", "), name(f.result));
            self.0 += &format!("fn {title}({parameters}) -> {result} {{ ");
            self.body(&mut f.body);
            self.0 += " }\n";
        }
        self.0
    }
}

enum Stop {
    Return(Plain),
    Error(&'static str, (usize, usize)),
}

struct Evaluator<'f> {
    functions: &'f [Function],
    /// Values of the current function's variables, newest last.
    values: Vec<(usize, Plain)>,
}

const OVERFLOW: &str = "NEXA-ARITH-0001";
const ZERO_DIVISOR: &str = "NEXA-ARITH-0002";

impl Evaluator<'_> {
    fn fit(&self, value: i128, e: &Expr) -> Result<Plain, Stop> {
        match (MIN..=MAX).contains(&value) {
            true => Ok(Int(value)),
            false => Err(Stop::Error(OVERFLOW, e.span)),
        }
    }

    fn eval(&mut self, e: &Expr) -> Result<Plain, Stop> {
        match &e.term {
            Term::Constant(value) => Ok(*value),
            Term::Variable(i) => {
                let found = self.values.iter().rev().find(|v| v.0 == *i);
                Ok(found.expect("in scope").1)
            }
            Term::Negate(x) => match self.eval(x)? {
                Int(x) => self.fit(-x, e),
                Float(x) => Ok(Float(-x)),
                Bool(_) => panic!("ill-typed"),
            },
            Term::Not(x) => match self.eval(x)? {
                Bool(x) => Ok(Bool(!x)),
                _ => panic!("ill-typed"),
            },
            Term::Binary(operator, a, b) => {
                let a = self.eval(a)?;
                match (*operator, a) {
                    ("and", Bool(false)) | ("or", Bool(true)) => return Ok(a),
                    _ => {}
                }
                let b = self.eval(b)?;
                self.binary(operator, a, b, e)
            }
            Term::If(condition, then, otherwise) => match self.eval(condition)? {
                Bool(true) => self.body(then),
                _ => self.body(otherwise),
            },
            Term::Call(callee, arguments) => {
                let f = &self.functions[*callee];
                let mut values = Vec::new();
                for (argument, parameter) in arguments.iter().zip(&f.parameters) {
                    values.push((parameter.0, self.eval(argument)?));
                }
                self.call(f, values)
            }
        }
    }

    fn binary(&self, operator: &str, a: Plain, b: Plain, e: &Expr) -> Result<Plain, Stop> {
        Ok(match (operator, a, b) {
            ("/" | "%", Int(_), Int(0)) => return Err(Stop::Error(ZERO_DIVISOR, e.span)),
            ("/" | "%", Int(a), Int(b)) => {
                // Divide the magnitudes, then apply the sign: rounding toward zero.
                let magnitude = a.abs() / b.abs();
                let quotient = if (a < 0) == (b < 0) {
                    magnitude
                } else {
                    -magnitude
                };
                match operator {
                    "/" => return self.fit(quotient, e),
                    _ => Int(a - quotient * b),
                }
            }
            ("+", Int(a), Int(b)) => return self.fit(a + b, e),
            ("-", Int(a), Int(b)) => return self.fit(a - b, e),
            ("*", Int(a), Int(b)) => return self.fit(a * b, e),
            ("+", Float(a), Float(b)) => Float(a + b),
            ("-", Float(a), Float(b)) => Float(a - b),
            ("*", Float(a), Float(b)) => Float(a * b),
            ("/", Float(a), Float(b)) => Float(a / b),
            ("and" | "or", _, Bool(b)) => Bool(b),
            (_, Int(a), Int(b)) => Bool(compare(operator, a, b)),
            (_, Float(a), Float(b)) => Bool(compare(operator, a, b)),
            (_, Bool(a), Bool(b)) => Bool(compare(operator, a, b)),
            _ => panic!("ill-typed"),
        })
    }

    fn body(&mut self, body: &Body) -> Result<Plain, Stop> {
        for (variable, value) in &body.bindings {
            let value = self.eval(value)?;
            self.values.push((*variable, value));
        }
        if let Some(search) = &body.search {
            let (from, to) = (self.eval(&search.from)?, self.eval(&search.to)?);
            let (Int(mut i), Int(to)) = (from, to) else {
                panic!("ill-typed")
            };
            while i < to {
                self.values.push((search.variable, Int(i)));
                if let Bool(true) = self.eval(&search.test)? {
                    return Err(Stop::Return(self.eval(&search.result)?));
                }
                i += 1;
            }
        }
        self.eval(&body.tail)
    }

    fn call(&mut self, f: &Function, values: Vec<(usize, Plain)>) -> Result<Plain, Stop> {
        let caller = std::mem::replace(&mut self.values, values);
        let result = self.body(&f.body);
        self.values = caller;
        match result {
            Err(Stop::Return(value)) => Ok(value),
            result => result,
        }
    }
}

fn compare<T: PartialOrd>(operator: &str, a: T, b: T) -> bool {
    match operator {
        "==" => a == b,
        "!=" => a != b,
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        _ => a >= b,
    }
}

#[test]
fn random_programs_match_a_second_evaluator() {
    let mut random = Random(setting("NEXA_FUZZ_SEED", 1).wrapping_mul(0x1_0000_0001));
    let iterations = setting("NEXA_FUZZ_ITERATIONS", 5_000);
    let (mut values, mut overflows, mut divisions, mut not_a_number) = (0u64, 0u64, 0u64, 0u64);
    for _ in 0..iterations {
        let generator = Generator {
            random: Random(random.next()),
            scope: Vec::new(),
            variables: 0,
            functions: Vec::new(),
            result: I,
        };
        let mut functions = generator.program();
        let source = Writer("module t;\n".into()).program(&mut functions);
        let mut evaluator = Evaluator {
            functions: &functions,
            values: Vec::new(),
        };
        let expected = evaluator.call(&functions[functions.len() - 1], Vec::new());
        let found = execute(source.as_bytes(), &Options::default());
        let same = match (&expected, &found) {
            (Ok(Int(a)), Ok(Value::I64(b))) => *a == i128::from(*b),
            // Equal bits tell zeros apart. The bits of a NaN are not specified.
            (Ok(Float(a)), Ok(Value::F64(b))) => {
                not_a_number += u64::from(a.is_nan());
                a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
            }
            (Ok(Bool(a)), Ok(Value::Bool(b))) => a == b,
            (Err(Stop::Error(code, span)), Err(d)) => {
                let Location::Span(found) = d.location else {
                    panic!("no span: {d:?}")
                };
                *code == d.code.as_str() && *span == (found.start, found.end)
            }
            _ => false,
        };
        let shown = match &expected {
            Err(Stop::Error(code, span)) => format!("{code} at {:?}", &source[span.0..span.1]),
            Ok(value) => format!("{value:?}"),
            Err(Stop::Return(_)) => unreachable!(),
        };
        assert!(same, "expected {shown}, found {found:?}\n{source}");
        match expected {
            Err(Stop::Error(OVERFLOW, _)) => overflows += 1,
            Err(_) => divisions += 1,
            Ok(_) => values += 1,
        }
    }
    println!(
        "{values} values ({not_a_number} NaN), {overflows} overflows, {divisions} divisions by zero"
    );
    assert!(values > iterations / 4 && overflows > iterations / 50 && divisions > iterations / 50);
}
