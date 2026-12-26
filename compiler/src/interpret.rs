//! Reference interpreter: runs HIR directly, one operation at a time, in the order
//! PRD 03 defines. Backends are tested against it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::array::{self, Array, Failure, Memory, Number};
use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Location, Span, Stage};
use crate::hir::{
    Arithmetic, Block, Builtin, Comparison, Expr, ExprKind, Function, FunctionId, LocalId, Logic,
    Program, Read, Statement, StatementKind, Type,
};
use crate::json;
use crate::{Options, RunLimits};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Unit,
    Bool(bool),
    I64(i64),
    F64(f64),
    String(Arc<str>),
    Array(Array),
}

/// Version of `schemas/value.schema.json` that [`Value::to_json`] follows.
pub const VALUE_SCHEMA_VERSION: &str = "0.2";

impl Value {
    /// Serializes the value. I64 and F64 are strings, because JSON numbers cannot
    /// hold every value, such as a large I64, an infinity, or NaN.
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"type\":\"{}\"", self.ty());
        if *self != Value::Unit {
            out.push_str(",\"value\":");
            self.write_json(&mut out);
        }
        out.push('}');
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Value::Unit => out.push_str("null"),
            Value::Bool(value) => json::push(out, format_args!("{value}")),
            Value::I64(value) => json::push(out, format_args!("\"{value}\"")),
            Value::F64(value) => json::push(out, format_args!("\"{value:?}\"")),
            Value::String(value) => json::string(out, value),
            Value::Array(array) => {
                let elements = (0..array.len()).filter_map(|i| array.get(i));
                json::array(out, elements, |out, e| e.write_json(out));
            }
        }
    }

    pub fn ty(&self) -> Type {
        match self {
            Value::Unit => Type::Unit,
            Value::Bool(_) => Type::Bool,
            Value::I64(_) => Type::I64,
            Value::F64(_) => Type::F64,
            Value::String(_) => Type::String,
            Value::Array(array) => Type::Array(Arc::new(array.element_type())),
        }
    }
}

/// Why evaluation stopped before its end.
enum Stop {
    Return(Value),
    Error(Box<Diagnostic>),
}

type Evaluation<T> = Result<T, Stop>;

/// Finds the entry point and runs it.
pub(crate) fn run(program: &Program, options: &Options) -> Result<Value, Box<Diagnostic>> {
    let memory = Memory::new(options.run_limits.max_array_bytes);
    run_in(program, options, &memory)
}

fn run_in(program: &Program, options: &Options, memory: &Memory) -> Result<Value, Box<Diagnostic>> {
    let entry = options.entry;
    let Some(main) = program.functions.iter().find(|f| f.name == entry) else {
        return Err(Box::new(Diagnostic {
            code: Code::UnknownName,
            stage: Stage::Run,
            message: format!("The module has no function '{entry}' to run"),
            location: Location::Unavailable("The missing function has no place in the source"),
            related: Vec::new(),
            limit: None,
        }));
    };
    if main.parameter_count > 0 {
        let message = format!("'{entry}' must not have parameters");
        let code = Code::TypeMismatch;
        return Err(Diagnostic::new(code, Stage::Run, message, main.name_span).into());
    }
    let mut interpreter = Interpreter {
        program,
        limits: &options.run_limits,
        memory,
        cancel: options.cancel,
        locals: Vec::new(),
        base: 0,
        call_depth: 0,
        evaluation_depth: 0,
        calls: 0,
        iterations: 0,
    };
    let start = interpreter.check_variables(main, main.name_span);
    match start.and_then(|()| interpreter.function(main, Vec::new())) {
        Ok(value) => Ok(value),
        Err(Stop::Error(d)) => Err(d),
        Err(Stop::Return(_)) => unreachable!("a function handles its own returns"),
    }
}

struct Interpreter<'p> {
    program: &'p Program,
    limits: &'p RunLimits,
    memory: &'p Memory,
    cancel: Option<&'p AtomicBool>,
    /// The variables of all functions in progress, innermost last.
    locals: Vec<Value>,
    /// Where the variables of the current function start.
    base: usize,
    call_depth: u64,
    evaluation_depth: u64,
    calls: u64,
    iterations: u64,
}

fn error(code: Code, message: &str, span: Span) -> Stop {
    Stop::Error(Box::new(Diagnostic::new(code, Stage::Run, message, span)))
}

fn exceeded(name: &'static str, configured: u64, span: Span) -> Stop {
    let message = format!("The program exceeds {name} = {configured}");
    let mut d = Diagnostic::new(Code::ResourceLimit, Stage::Run, message, span);
    d.limit = Some(ExceededLimit { name, configured });
    Stop::Error(Box::new(d))
}

// The methods below are small on purpose: evaluation is recursive, and the size of
// each stack frame decides how much stack `RunLimits::stack_bytes` must reserve.
impl Interpreter<'_> {
    fn function(&mut self, function: &Function, arguments: Vec<Value>) -> Evaluation<Value> {
        let caller = std::mem::replace(&mut self.base, self.locals.len());
        self.locals.extend(arguments);
        let end = self.base + function.locals.len();
        self.locals.resize(end, Value::Unit);
        let result = self.block(&function.body);
        self.locals.truncate(self.base);
        self.base = caller;
        match result {
            Err(Stop::Return(value)) => Ok(value),
            result => result,
        }
    }

    /// Only loops, calls, and array operations repeat work, so checking there is
    /// enough.
    fn check_cancelled(&self, span: Span) -> Evaluation<()> {
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => {
                let message = "The run was stopped from outside the program";
                Err(error(Code::ResourceLimit, message, span))
            }
            _ => Ok(()),
        }
    }

    /// Counts rounds of a loop, or elements that an array operation handles.
    fn count(&mut self, rounds: u64, span: Span) -> Evaluation<()> {
        let max = self.limits.max_loop_iterations;
        if rounds > max.saturating_sub(self.iterations) {
            return Err(exceeded("max_loop_iterations", max, span));
        }
        self.check_cancelled(span)?;
        self.iterations += rounds;
        Ok(())
    }

    fn check_variables(&self, function: &Function, span: Span) -> Evaluation<()> {
        let needed = (self.locals.len() + function.locals.len()) as u64;
        let max = self.limits.max_variables;
        match needed > max {
            true => Err(exceeded("max_variables", max, span)),
            false => Ok(()),
        }
    }

    fn block(&mut self, block: &Block) -> Evaluation<Value> {
        self.enter(block.node.span)?;
        let result = self.block_contents(block);
        self.evaluation_depth -= 1;
        result
    }

    fn block_contents(&mut self, block: &Block) -> Evaluation<Value> {
        for statement in &block.statements {
            self.statement(statement)?;
        }
        match &block.tail {
            Some(tail) => self.expression(tail),
            None => Ok(Value::Unit),
        }
    }

    /// Counts one more evaluation in progress. All recursion passes through
    /// `block` and `expression`, so this bounds the use of the stack.
    fn enter(&mut self, span: Span) -> Evaluation<()> {
        let max = self.limits.max_evaluation_depth;
        if self.evaluation_depth >= max {
            return Err(exceeded("max_evaluation_depth", max, span));
        }
        self.evaluation_depth += 1;
        Ok(())
    }

    fn statement(&mut self, statement: &Statement) -> Evaluation<()> {
        match &statement.kind {
            StatementKind::Let(local, value) => {
                let value = self.expression(value)?;
                *self.slot(*local) = value;
                Ok(())
            }
            StatementKind::Assign {
                local,
                index: None,
                value,
            } => {
                let value = self.expression(value)?;
                *self.slot(*local) = value;
                Ok(())
            }
            StatementKind::Assign {
                local,
                index: Some(index),
                value,
            } => self.assign_element(*local, index, value),
            StatementKind::If(condition, then_block) => match self.bool(condition)? {
                true => self.block(then_block).map(drop),
                false => Ok(()),
            },
            StatementKind::Return(None) => Err(Stop::Return(Value::Unit)),
            StatementKind::Return(Some(value)) => Err(Stop::Return(self.expression(value)?)),
            StatementKind::For { .. } => self.for_loop(statement),
            StatementKind::ForEach { .. } => self.for_each(statement),
            StatementKind::Expression(value) => self.expression(value).map(drop),
        }
    }

    fn for_loop(&mut self, statement: &Statement) -> Evaluation<()> {
        let StatementKind::For {
            variable,
            start,
            end,
            body,
        } = &statement.kind
        else {
            unreachable!("called only for loops")
        };
        let start = self.i64(start)?;
        let end = self.i64(end)?;
        for i in start..end {
            self.count(1, statement.node.span)?;
            *self.slot(*variable) = Value::I64(i);
            self.block(body)?;
        }
        Ok(())
    }

    fn for_each(&mut self, statement: &Statement) -> Evaluation<()> {
        let StatementKind::ForEach {
            variable,
            array,
            body,
        } = &statement.kind
        else {
            unreachable!("called only for loops over arrays")
        };
        let array = self.array(array)?;
        for i in 0..array.len() {
            self.count(1, statement.node.span)?;
            let element = array.get(i).expect("the index is inside the array");
            *self.slot(*variable) = element;
            self.block(body)?;
        }
        Ok(())
    }

    fn slot(&mut self, local: LocalId) -> &mut Value {
        &mut self.locals[self.base + local.0 as usize]
    }

    fn assign_element(&mut self, local: LocalId, index: &Expr, value: &Expr) -> Evaluation<()> {
        let position = self.i64(index)?;
        let value = self.expression(value)?;
        let memory = self.memory;
        let Value::Array(array) = self.slot(local) else {
            unreachable!("the checker requires an array")
        };
        let position = inside(position, array, index.node.span)?;
        let result = array.set(position, value, memory);
        result.map_err(|f| self.failed(f, index.node.span))
    }

    fn expression(&mut self, e: &Expr) -> Evaluation<Value> {
        self.enter(e.node.span)?;
        let result = self.evaluate(e);
        self.evaluation_depth -= 1;
        result
    }

    fn evaluate(&mut self, e: &Expr) -> Evaluation<Value> {
        match &e.kind {
            ExprKind::Bool(value) => Ok(Value::Bool(*value)),
            ExprKind::I64(value) => Ok(Value::I64(*value)),
            ExprKind::F64(value) => Ok(Value::F64(*value)),
            ExprKind::String(value) => Ok(Value::String(value.clone())),
            ExprKind::Local(read) => Ok(self.fetch(*read)),
            ExprKind::Array(elements) => self.array_literal(e, elements),
            ExprKind::Index(array, index) => self.index(array, index),
            ExprKind::Slice(array, start, end) => self.slice(e.node.span, array, start, end),
            ExprKind::Builtin(builtin, arguments) => self.builtin(e, *builtin, arguments),
            ExprKind::Call(id, arguments) => self.call(e.node.span, *id, arguments),
            ExprKind::Negate(operand) => self.negate(e.node.span, operand),
            ExprKind::Not(operand) => Ok(Value::Bool(!self.bool(operand)?)),
            ExprKind::Arithmetic(operator, left, right) => {
                self.arithmetic(e.node.span, *operator, left, right)
            }
            ExprKind::Compare(operator, left, right) => {
                self.compare(e.node.span, *operator, left, right)
            }
            ExprKind::Logic(operator, left, right) => {
                let left = self.bool(left)?;
                let decided = match operator {
                    Logic::And => !left,
                    Logic::Or => left,
                };
                if decided {
                    return Ok(Value::Bool(left));
                }
                self.expression(right)
            }
            ExprKind::If(condition, then_block, else_block) => match self.bool(condition)? {
                true => self.block(then_block),
                false => self.block(else_block),
            },
        }
    }

    fn bool(&mut self, e: &Expr) -> Evaluation<bool> {
        match self.expression(e)? {
            Value::Bool(value) => Ok(value),
            value => unreachable!("the checker requires Bool, not {value:?}"),
        }
    }

    fn i64(&mut self, e: &Expr) -> Evaluation<i64> {
        Ok(as_i64(self.expression(e)?))
    }

    fn array(&mut self, e: &Expr) -> Evaluation<Array> {
        Ok(as_array(self.expression(e)?))
    }

    /// The value of a variable. Its last use takes the value out, so that nothing
    /// shares an array that only the result needs.
    fn fetch(&mut self, read: Read) -> Value {
        let slot = self.slot(read.local);
        match read.last {
            true => std::mem::replace(slot, Value::Unit),
            false => slot.clone(),
        }
    }

    /// Evaluates an operand, unless it is a variable to fetch after the others.
    fn early(&mut self, e: &Expr) -> Evaluation<Value> {
        if let ExprKind::Local(Read { late: true, .. }) = e.kind {
            // The depth is still checked here, in the order of the source.
            self.enter(e.node.span)?;
            self.evaluation_depth -= 1;
            return Ok(Value::Unit);
        }
        self.expression(e)
    }

    /// Completes what [`Self::early`] left out.
    fn late(&mut self, e: &Expr, early: Value) -> Value {
        match e.kind {
            ExprKind::Local(read) if read.late => self.fetch(read),
            _ => early,
        }
    }

    fn operands(&mut self, operands: &[Expr]) -> Evaluation<Vec<Value>> {
        let mut values = Vec::with_capacity(operands.len());
        for operand in operands {
            values.push(self.early(operand)?);
        }
        for (operand, value) in operands.iter().zip(&mut values) {
            *value = self.late(operand, std::mem::replace(value, Value::Unit));
        }
        Ok(values)
    }

    fn pair(&mut self, left: &Expr, right: &Expr) -> Evaluation<(Value, Value)> {
        let early_left = self.early(left)?;
        let early_right = self.early(right)?;
        let left = self.late(left, early_left);
        Ok((left, self.late(right, early_right)))
    }

    /// Describes why an operation on numbers or arrays failed.
    fn failed(&self, failure: Failure, span: Span) -> Stop {
        let at = |index: Option<usize>| index.map_or(String::new(), |i| format!(" at index {i}"));
        match failure {
            Failure::Overflow(index) => {
                let message = format!("The result does not fit I64{}", at(index));
                error(Code::ArithmeticOverflow, &message, span)
            }
            Failure::DivisionByZero(index) => {
                let message = format!("Integer division by zero{}", at(index));
                error(Code::DivisionByZero, &message, span)
            }
            Failure::Lengths(a, b) => {
                let message = format!("The arrays have different lengths, {a} and {b}");
                error(Code::ShapeMismatch, &message, span)
            }
            Failure::Memory => exceeded("max_array_bytes", self.limits.max_array_bytes, span),
        }
    }

    fn array_literal(&mut self, e: &Expr, elements: &[Expr]) -> Evaluation<Value> {
        let Type::Array(element) = &e.ty else {
            unreachable!("an array has an array type")
        };
        let filling = Array::fill(element, elements.len(), self.memory);
        let mut filling = filling.map_err(|f| self.failed(f, e.node.span))?;
        for element in elements {
            filling.add(self.expression(element)?);
        }
        Ok(Value::Array(filling.finish()))
    }

    fn index(&mut self, array: &Expr, index: &Expr) -> Evaluation<Value> {
        let span = index.node.span;
        // Reads the element in place where the variable is used again later.
        if let ExprKind::Local(read) = array.kind
            && read.late
            && !read.last
        {
            self.early(array)?;
            let position = self.i64(index)?;
            let Value::Array(array) = self.slot(read.local) else {
                unreachable!("the checker requires an array")
            };
            return element(array, position, span);
        }
        let (array, index) = self.pair(array, index)?;
        element(&as_array(array), as_i64(index), span)
    }

    fn slice(&mut self, span: Span, array: &Expr, start: &Expr, end: &Expr) -> Evaluation<Value> {
        let early = self.early(array)?;
        let start = self.i64(start)?;
        let end = self.i64(end)?;
        let array = as_array(self.late(array, early));
        let length = array.len();
        let bounds = usize::try_from(start).ok().zip(usize::try_from(end).ok());
        let slice = bounds.and_then(|(start, end)| array.slice(start, end));
        slice.map(Value::Array).ok_or_else(|| {
            let message = format!("{start}..{end} is not a part of an array of length {length}");
            error(Code::IndexOutOfRange, &message, span)
        })
    }

    fn builtin(&mut self, e: &Expr, builtin: Builtin, arguments: &[Expr]) -> Evaluation<Value> {
        let span = e.node.span;
        let mut values = self.operands(arguments)?.into_iter();
        let mut next = || values.next().expect("the checker counts the arguments");
        match builtin {
            Builtin::Length => Ok(Value::I64(as_array(next()).len() as i64)),
            Builtin::Push => {
                let array = as_array(next()).push(next(), self.memory);
                array.map(Value::Array).map_err(|f| self.failed(f, span))
            }
            Builtin::Repeat => {
                let (value, times) = (next(), as_i64(next()));
                let Ok(times) = usize::try_from(times) else {
                    let message = format!("Cannot repeat a value {times} times");
                    return Err(error(Code::ValueOutOfRange, &message, span));
                };
                self.count(times as u64, span)?;
                let filling = Array::fill(&arguments[0].ty, times, self.memory);
                let mut filling = filling.map_err(|f| self.failed(f, span))?;
                for _ in 0..times {
                    filling.add(value.clone());
                }
                Ok(Value::Array(filling.finish()))
            }
            Builtin::Sum => {
                let array = as_array(next());
                self.count(array.len() as u64, span)?;
                array.sum().map_err(|f| self.failed(f, span))
            }
            Builtin::ToF64 => {
                let value = as_i64(next());
                let converted = value as f64;
                // I128 holds every value that the rounding can give.
                if converted as i128 != i128::from(value) {
                    let message = format!("F64 cannot hold {value} exactly");
                    return Err(error(Code::ValueOutOfRange, &message, span));
                }
                Ok(Value::F64(converted))
            }
        }
    }

    fn call(&mut self, span: Span, id: FunctionId, arguments: &[Expr]) -> Evaluation<Value> {
        let values = self.operands(arguments)?;
        let RunLimits {
            max_calls,
            max_call_depth,
            ..
        } = *self.limits;
        if self.calls >= max_calls {
            return Err(exceeded("max_calls", max_calls, span));
        }
        if self.call_depth >= max_call_depth {
            return Err(exceeded("max_call_depth", max_call_depth, span));
        }
        let program = self.program;
        let callee = &program.functions[id.0 as usize];
        self.check_variables(callee, span)?;
        self.check_cancelled(span)?;
        self.calls += 1;
        self.call_depth += 1;
        let result = self.function(callee, values);
        self.call_depth -= 1;
        result
    }

    fn negate(&mut self, span: Span, operand: &Expr) -> Evaluation<Value> {
        let result = match self.expression(operand)? {
            Value::F64(value) => value.negate().map(Value::F64),
            Value::I64(value) => value.negate().map(Value::I64),
            Value::Array(array) => {
                self.count(array.len() as u64, span)?;
                array::negate(array, self.memory)
            }
            value => unreachable!("the checker requires numbers, not {value:?}"),
        };
        result.map_err(|f| self.failed(f, span))
    }

    fn arithmetic(
        &mut self,
        span: Span,
        operator: Arithmetic,
        left: &Expr,
        right: &Expr,
    ) -> Evaluation<Value> {
        let result = match self.pair(left, right)? {
            (Value::F64(a), Value::F64(b)) => f64::apply(operator, a, b).map(Value::F64),
            (Value::I64(a), Value::I64(b)) => i64::apply(operator, a, b).map(Value::I64),
            (a, b) => {
                // With different lengths, the operation fails before any work.
                let length = |v: &Value| match v {
                    Value::Array(array) => array.len() as u64,
                    _ => u64::MAX,
                };
                self.count(length(&a).min(length(&b)), span)?;
                array::arithmetic(operator, a, b, self.memory)
            }
        };
        result.map_err(|f| self.failed(f, span))
    }

    fn compare(
        &mut self,
        span: Span,
        operator: Comparison,
        left: &Expr,
        right: &Expr,
    ) -> Evaluation<Value> {
        let (left, right) = self.pair(left, right)?;
        if let (Value::Array(a), Value::Array(b)) = (&left, &right) {
            if a.len() == b.len() {
                self.count(a.work(), span)?;
            }
            return Ok(Value::Bool((a == b) == (operator == Comparison::Equal)));
        }
        // `None` means unordered, which only NaN produces.
        let order = match (&left, &right) {
            (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
            (Value::I64(a), Value::I64(b)) => Some(a.cmp(b)),
            (Value::F64(a), Value::F64(b)) => a.partial_cmp(b),
            (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
            _ => unreachable!("the checker requires equal types"),
        };
        Ok(Value::Bool(match operator {
            Comparison::Equal => order.is_some_and(|o| o.is_eq()),
            Comparison::NotEqual => !order.is_some_and(|o| o.is_eq()),
            Comparison::Less => order.is_some_and(|o| o.is_lt()),
            Comparison::LessOrEqual => order.is_some_and(|o| o.is_le()),
            Comparison::Greater => order.is_some_and(|o| o.is_gt()),
            Comparison::GreaterOrEqual => order.is_some_and(|o| o.is_ge()),
        }))
    }
}

fn as_array(value: Value) -> Array {
    match value {
        Value::Array(array) => array,
        value => unreachable!("the checker requires an array, not {value:?}"),
    }
}

fn as_i64(value: Value) -> i64 {
    match value {
        Value::I64(value) => value,
        value => unreachable!("the checker requires I64, not {value:?}"),
    }
}

/// Checks that an index is inside an array.
fn inside(index: i64, array: &Array, span: Span) -> Evaluation<usize> {
    let position = usize::try_from(index).ok().filter(|i| *i < array.len());
    position.ok_or_else(|| {
        let length = array.len();
        let message = format!("Index {index} is outside an array of length {length}");
        error(Code::IndexOutOfRange, &message, span)
    })
}

fn element(array: &Array, index: i64, span: Span) -> Evaluation<Value> {
    let position = inside(index, array, span)?;
    Ok(array.get(position).expect("the index is inside the array"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a program and counts how often it copied an existing array.
    fn copies(source: &str) -> (Value, u64) {
        let options = Options::default();
        let module = crate::parse(source.as_bytes(), &options).unwrap();
        let program = crate::check(&module).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let memory = Memory::new(options.run_limits.max_array_bytes);
        let value = run_in(&program, &options, &memory).unwrap();
        (value, memory.copies.get())
    }

    /// ADR-003: a copy happens only when an older version is used again.
    #[test]
    fn only_shared_arrays_are_copied() {
        for (body, expected) in [
            // Building and changing in a loop.
            ("var a = [0]; for i in 0..9 { a = push(a, i); } a", 0),
            (
                "var a = [0]; for i in 0..9 { a = push(a, a[i] + length(a)); } a",
                0,
            ),
            (
                "var a = [0, 0]; for i in 0..9 { a[1] = a[0] + sum(a); } a",
                0,
            ),
            ("var a = [0]; for i in 0..9 { a = a + 1; } a", 0),
            ("var a = [0]; for i in 0..9 { a = 2 * -a - 1; } a", 0),
            (
                "var a = [0]; for i in 0..9 { if i > 5 { a = push(a, i); } } a",
                0,
            ),
            (
                "var a = [0]; for i in 0..9 { a = if i > 5 { push(a, i) } else { a }; } a",
                0,
            ),
            (
                "var a = [0]; for i in 0..3 { for j in 0..3 { a = push(a, j); } } a",
                0,
            ),
            // Through functions: arguments and results are handed over.
            ("var a = [0]; for i in 0..9 { a = add(a, i); } a", 0),
            ("var a = [0]; for i in 0..9 { a = either(a, i); } a", 0),
            ("var a = [0]; for i in 0..9 { a = set(a, i); } a", 0),
            ("var a = [0]; for i in 0..9 { a = early(a); } a", 0),
            // A temporary result is reused, whichever side it is on.
            ("let a = [1]; let b = [2]; a * b + a * b", 1),
            ("let a = [1, 2]; let s = sum(a); let d = a - s; d * d", 1),
            // An older version is used again, so one copy is needed.
            ("let a = [1]; var b = a; b[0] = 2; b[0] = 3; a", 1),
            ("let a = [1]; let b = add(a, 2); a", 1),
            ("let a = [1]; for i in 0..9 { let b = add(a, i); } a", 9),
            (
                "var a = [1]; for x in a { a = push(a, x); a = push(a, x); } a",
                1,
            ),
            // The inner call runs before `a[0]` is read.
            (
                "var a = [0]; for i in 0..9 { a = add(add(a, i), a[0]); } a",
                9,
            ),
            // The first read of `a` keeps the version before the change.
            ("var a = [1]; a + if true { a[0] = 5; a } else { a }", 1),
            // A slice is copied, not what it was cut from.
            ("let a = [1, 2, 3]; var b = a[1..3]; b[0] = 9; a", 1),
            ("var b = [1, 2, 3][1..3]; b[0] = 9; b", 0),
        ] {
            let source = format!(
                "module t;\n\
                 fn add(a: Array<I64>, x: I64) -> Array<I64> {{ push(a, x) }}\n\
                 fn set(a: Array<I64>, x: I64) -> Array<I64> {{ var b = a; b[0] = x; b }}\n\
                 fn either(a: Array<I64>, x: I64) -> Array<I64> {{\n\
                   if x > 3 {{ push(a, x) }} else {{ a }}\n\
                 }}\n\
                 fn early(a: Array<I64>) -> Array<I64> {{\n\
                   for i in 0..5 {{ if i == 3 {{ return a; }} }}\n\
                   a\n\
                 }}\n\
                 fn main() -> Array<I64> {{ {body} }}"
            );
            assert_eq!(copies(&source).1, expected, "{body}");
        }
    }

    /// The growth example of the design stays linear.
    #[test]
    fn long_loops_stay_fast() {
        let source = "module t;\n\
            fn growth(level: Array<F64>) -> Array<F64> {\n\
              var out: Array<F64> = [];\n\
              for t in 1..length(level) { out = push(out, level[t] / level[t - 1] - 1.0); }\n\
              out\n\
            }\n\
            fn main() -> Bool {\n\
              var level: Array<F64> = [];\n\
              for i in 0..200000 { level = push(level, to_f64(i + 1)); }\n\
              length(growth(level)) == 199999\n\
            }";
        assert_eq!(copies(source), (Value::Bool(true), 0));
    }
}
