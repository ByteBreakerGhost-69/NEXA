//! Backend-neutral lowering. Both backends receive the same sequence of calls, so
//! differences in the result come from the backend. Assumes well-typed source.

use std::collections::HashMap;

use nexa::Span;
use nexa::ast::{Block, Expr, ExprKind, Function, Item, Module, StatementKind, Type};

/// Checked arithmetic reports these through the host function `nexa_trap`.
pub const OVERFLOW: i64 = 1;
pub const ZERO_DIVISOR: i64 = 2;

/// What a backend must provide. NEXA semantics that need care are named here:
/// `checked` and `divide` must report errors at `span` and never be undefined.
pub trait Emit {
    type Value: Copy;
    type Block: Copy;
    type Slot: Copy;

    fn location(&mut self, span: Span);
    fn integer(&mut self, value: i64) -> Self::Value;
    fn float(&mut self, value: f64) -> Self::Value;
    fn boolean(&mut self, value: bool) -> Self::Value;
    /// I64 `+`, `-`, `*`.
    fn checked(&mut self, op: &str, a: Self::Value, b: Self::Value, span: Span) -> Self::Value;
    /// I64 `/`, `%`, rounding toward zero (provisional until ADR-004).
    fn divide(&mut self, op: &str, a: Self::Value, b: Self::Value, span: Span) -> Self::Value;
    fn float_op(&mut self, op: &str, a: Self::Value, b: Self::Value) -> Self::Value;
    fn float_negate(&mut self, a: Self::Value) -> Self::Value;
    fn not(&mut self, a: Self::Value) -> Self::Value;
    fn compare(&mut self, op: &str, of: Type, a: Self::Value, b: Self::Value) -> Self::Value;
    fn call(&mut self, name: &str, arguments: &[Self::Value]) -> Option<Self::Value>;

    fn slot(&mut self, of: Type) -> Self::Slot;
    fn store(&mut self, slot: Self::Slot, value: Self::Value);
    fn load(&mut self, slot: Self::Slot) -> Self::Value;

    fn block(&mut self) -> Self::Block;
    fn enter(&mut self, block: Self::Block);
    fn jump(&mut self, to: Self::Block);
    fn branch(&mut self, condition: Self::Value, then: Self::Block, otherwise: Self::Block);
    fn give_back(&mut self, value: Option<Self::Value>);
}

pub fn functions<'m, 'a>(module: &'m Module<'a>) -> Vec<&'m Function<'a>> {
    let items = module.items.iter();
    items
        .map(|item| match item {
            Item::Function(function) => function,
            Item::Import(_) => panic!("imports are outside the spike"),
        })
        .collect()
}

type Typed<V> = (Option<V>, Type);

struct Lower<'l, E: Emit> {
    out: &'l mut E,
    returns: HashMap<&'l str, Type>,
    scopes: Vec<HashMap<&'l str, (E::Slot, Type)>>,
}

pub fn function<'l, E: Emit>(
    all: &[&'l Function],
    function: &'l Function,
    parameters: &[E::Value],
    out: &'l mut E,
) {
    let returns = all
        .iter()
        .map(|f| (&*f.name.text, f.return_type.kind))
        .collect();
    let mut lower = Lower {
        out,
        returns,
        scopes: vec![HashMap::new()],
    };
    for (p, value) in function.parameters.iter().zip(parameters) {
        lower.bind(&p.name.text, p.type_name.kind, *value);
    }
    let (value, _) = lower.block(&function.body);
    lower.out.give_back(value);
}

impl<'l, E: Emit> Lower<'l, E> {
    fn bind(&mut self, name: &'l str, of: Type, value: E::Value) -> E::Slot {
        let slot = self.out.slot(of);
        self.out.store(slot, value);
        self.scopes.last_mut().unwrap().insert(name, (slot, of));
        slot
    }

    fn block(&mut self, block: &'l Block) -> Typed<E::Value> {
        self.scopes.push(HashMap::new());
        for statement in &block.statements {
            match &statement.kind {
                StatementKind::Let { name, value, .. } => {
                    let (value, of) = self.expression(value);
                    self.bind(
                        &name.text,
                        of,
                        value.expect("no Unit variables in the spike"),
                    );
                }
                StatementKind::Return(value) => {
                    let value = value.as_ref().and_then(|v| self.expression(v).0);
                    self.out.give_back(value);
                    // Whatever follows is unreachable but still needs a block.
                    let rest = self.out.block();
                    self.out.enter(rest);
                }
                StatementKind::For {
                    variable,
                    start,
                    end,
                    body,
                } => self.for_loop(&variable.text, start, end, body),
                StatementKind::Expression(value) => drop(self.expression(value)),
            }
        }
        let result = match &block.tail {
            Some(tail) => self.expression(tail),
            None => (None, Type::Unit),
        };
        self.scopes.pop();
        result
    }

    fn for_loop(&mut self, name: &'l str, start: &'l Expr, end: &'l Expr, body: &'l Block) {
        let start = self.value(start);
        let end = self.value(end);
        self.scopes.push(HashMap::new());
        let variable = self.bind(name, Type::I64, start);
        let (test, inside, after) = (self.out.block(), self.out.block(), self.out.block());
        self.out.jump(test);
        self.out.enter(test);
        let current = self.out.load(variable);
        let more = self.out.compare("<", Type::I64, current, end);
        self.out.branch(more, inside, after);
        self.out.enter(inside);
        self.block(body);
        let current = self.out.load(variable);
        let one = self.out.integer(1);
        // Cannot overflow: the variable is below `end`. The check stays visible to
        // the backend, which may or may not remove it.
        let next = self
            .out
            .checked("+", current, one, Span { start: 0, end: 0 });
        self.out.store(variable, next);
        self.out.jump(test);
        self.out.enter(after);
        self.scopes.pop();
    }

    fn value(&mut self, e: &'l Expr) -> E::Value {
        self.expression(e).0.expect("a value")
    }

    fn expression(&mut self, e: &'l Expr) -> Typed<E::Value> {
        let span = e.node.span;
        let digits = |text: &str| text.replace('_', "");
        match &e.kind {
            ExprKind::Integer(text) => {
                let value = digits(text).parse().expect("in range");
                (Some(self.out.integer(value)), Type::I64)
            }
            ExprKind::Float(text) => {
                let value = digits(text).parse().expect("a float");
                (Some(self.out.float(value)), Type::F64)
            }
            ExprKind::Boolean(value) => (Some(self.out.boolean(*value)), Type::Bool),
            ExprKind::String(_) => panic!("strings are outside the spike"),
            ExprKind::Name(name) => {
                let found = self.scopes.iter().rev().find_map(|s| s.get(&*name.text));
                let (slot, of) = *found.expect("a known name");
                (Some(self.out.load(slot)), of)
            }
            ExprKind::Call(name, arguments) => {
                let arguments: Vec<_> = arguments.iter().map(|a| self.value(a)).collect();
                self.out.location(span);
                let result = self.out.call(&name.text, &arguments);
                (result, self.returns[&*name.text])
            }
            ExprKind::Unary(op, operand) => {
                let (value, of) = self.expression(operand);
                let value = value.unwrap();
                self.out.location(span);
                let result = match (*op, of) {
                    ("not", _) => self.out.not(value),
                    (_, Type::F64) => self.out.float_negate(value),
                    _ => {
                        let zero = self.out.integer(0);
                        self.out.checked("-", zero, value, span)
                    }
                };
                (Some(result), of)
            }
            ExprKind::Binary(op @ ("and" | "or"), left, right) => {
                let result = self.out.slot(Type::Bool);
                let left = self.value(left);
                self.out.store(result, left);
                let (more, after) = (self.out.block(), self.out.block());
                if *op == "and" {
                    self.out.branch(left, more, after);
                } else {
                    self.out.branch(left, after, more);
                }
                self.out.enter(more);
                let right = self.value(right);
                self.out.store(result, right);
                self.out.jump(after);
                self.out.enter(after);
                (Some(self.out.load(result)), Type::Bool)
            }
            ExprKind::Binary(op, left, right) => {
                let (a, of) = self.expression(left);
                let (a, b) = (a.unwrap(), self.value(right));
                self.out.location(span);
                match (*op, of) {
                    ("+" | "-" | "*" | "/", Type::F64) => (Some(self.out.float_op(op, a, b)), of),
                    ("+" | "-" | "*", _) => (Some(self.out.checked(op, a, b, span)), of),
                    ("/" | "%", Type::I64) => (Some(self.out.divide(op, a, b, span)), of),
                    ("%", _) => panic!("% on F64 is open (ADR-004)"),
                    _ => (Some(self.out.compare(op, of, a, b)), Type::Bool),
                }
            }
            ExprKind::If(condition, then_block, else_block) => {
                let condition = self.value(condition);
                let (then, otherwise) = (self.out.block(), self.out.block());
                let after = self.out.block();
                self.out.branch(condition, then, otherwise);
                self.out.enter(then);
                let (value, of) = self.block(then_block);
                let result = value.map(|v| {
                    let slot = self.out.slot(of);
                    self.out.store(slot, v);
                    slot
                });
                self.out.jump(after);
                self.out.enter(otherwise);
                let (value, _) = self.block(else_block);
                if let (Some(slot), Some(v)) = (result, value) {
                    self.out.store(slot, v);
                }
                self.out.jump(after);
                self.out.enter(after);
                (result.map(|slot| self.out.load(slot)), of)
            }
        }
    }
}
