//! Reference interpreter: runs HIR directly, one operation at a time, in the order
//! PRD 03 defines. Backends are tested against it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Location, Span, Stage};
use crate::hir::{
    Arithmetic, Block, Comparison, Expr, ExprKind, Function, FunctionId, Logic, Program, Statement,
    StatementKind, Type,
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
}

/// Version of `schemas/value.schema.json` that [`Value::to_json`] follows.
pub const VALUE_SCHEMA_VERSION: &str = "0.1";

impl Value {
    /// Serializes the value. I64 and F64 are strings, because JSON numbers cannot
    /// hold every value, such as a large I64, an infinity, or NaN.
    pub fn to_json(&self) -> String {
        match self {
            Value::Unit => "{\"type\":\"Unit\"}".to_string(),
            Value::Bool(value) => format!("{{\"type\":\"Bool\",\"value\":{value}}}"),
            Value::I64(value) => format!("{{\"type\":\"I64\",\"value\":\"{value}\"}}"),
            Value::F64(value) => format!("{{\"type\":\"F64\",\"value\":\"{value:?}\"}}"),
            Value::String(value) => {
                let mut out = String::from("{\"type\":\"String\",\"value\":");
                json::string(&mut out, value);
                out.push('}');
                out
            }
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

    /// Loops and calls are the only ways to repeat work, so checking there is enough.
    fn check_cancelled(&self, span: Span) -> Evaluation<()> {
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => {
                let message = "The run was stopped from outside the program";
                Err(error(Code::ResourceLimit, message, span))
            }
            _ => Ok(()),
        }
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
                self.locals[self.base + local.0 as usize] = value;
                Ok(())
            }
            StatementKind::Return(None) => Err(Stop::Return(Value::Unit)),
            StatementKind::Return(Some(value)) => Err(Stop::Return(self.expression(value)?)),
            StatementKind::For { .. } => self.for_loop(statement),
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
            let max = self.limits.max_loop_iterations;
            if self.iterations >= max {
                return Err(exceeded("max_loop_iterations", max, statement.node.span));
            }
            self.check_cancelled(statement.node.span)?;
            self.iterations += 1;
            self.locals[self.base + variable.0 as usize] = Value::I64(i);
            self.block(body)?;
        }
        Ok(())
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
            ExprKind::String(value) => Ok(Value::String(value.as_str().into())),
            ExprKind::Local(local) => Ok(self.locals[self.base + local.0 as usize].clone()),
            ExprKind::Call(id, arguments) => self.call(e.node.span, *id, arguments),
            ExprKind::Negate(operand) => self.negate(e.node.span, operand),
            ExprKind::Not(operand) => Ok(Value::Bool(!self.bool(operand)?)),
            ExprKind::Arithmetic(operator, left, right) => {
                self.arithmetic(e.node.span, *operator, left, right)
            }
            ExprKind::Compare(operator, left, right) => self.compare(*operator, left, right),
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
        match self.expression(e)? {
            Value::I64(value) => Ok(value),
            value => unreachable!("the checker requires I64, not {value:?}"),
        }
    }

    fn f64(&mut self, e: &Expr) -> Evaluation<f64> {
        match self.expression(e)? {
            Value::F64(value) => Ok(value),
            value => unreachable!("the checker requires F64, not {value:?}"),
        }
    }

    fn call(&mut self, span: Span, id: FunctionId, arguments: &[Expr]) -> Evaluation<Value> {
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            values.push(self.expression(argument)?);
        }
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
        if operand.ty == Type::F64 {
            return Ok(Value::F64(-self.f64(operand)?));
        }
        match self.i64(operand)?.checked_neg() {
            Some(value) => Ok(Value::I64(value)),
            None => Err(overflow(span)),
        }
    }

    fn arithmetic(
        &mut self,
        span: Span,
        operator: Arithmetic,
        left: &Expr,
        right: &Expr,
    ) -> Evaluation<Value> {
        if left.ty == Type::F64 {
            let (a, b) = (self.f64(left)?, self.f64(right)?);
            return Ok(Value::F64(match operator {
                Arithmetic::Add => a + b,
                Arithmetic::Subtract => a - b,
                Arithmetic::Multiply => a * b,
                Arithmetic::Divide => a / b,
                Arithmetic::Remainder => unreachable!("the checker rejects % on F64"),
            }));
        }
        let (a, b) = (self.i64(left)?, self.i64(right)?);
        let result = match operator {
            Arithmetic::Add => a.checked_add(b),
            Arithmetic::Subtract => a.checked_sub(b),
            Arithmetic::Multiply => a.checked_mul(b),
            Arithmetic::Divide | Arithmetic::Remainder if b == 0 => {
                let message = "Integer division by zero";
                return Err(error(Code::DivisionByZero, message, span));
            }
            Arithmetic::Divide => a.checked_div(b),
            // Every remainder is defined; the minimum value % -1 is 0.
            Arithmetic::Remainder => Some(a.wrapping_rem(b)),
        };
        result.map(Value::I64).ok_or_else(|| overflow(span))
    }

    fn compare(&mut self, operator: Comparison, left: &Expr, right: &Expr) -> Evaluation<Value> {
        let left = self.expression(left)?;
        let right = self.expression(right)?;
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

fn overflow(span: Span) -> Stop {
    let message = "The result does not fit I64";
    error(Code::ArithmeticOverflow, message, span)
}
