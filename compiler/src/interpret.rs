//! Reference interpreter: runs HIR directly, one operation at a time, in the order
//! PRD 03 defines. Backends are tested against it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::array::{self, Array, Failure, Memory, Number, Operand};
use crate::date;
use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Location, Span, Stage};
use crate::elementary;
use crate::hir::{
    Arithmetic, Arm, Block, Builtin, Comparison, Expr, ExprKind, Function, FunctionId, LocalId,
    Logic, Part, Program, Read, Statement, StatementKind, Type,
};
use crate::matrix::Matrix;
use crate::value::{Composite, Value};
use crate::{Options, RunLimits};

/// Why evaluation stopped before its end.
enum Stop {
    Return(Value),
    Error(Box<Diagnostic>),
}

type Evaluation<T> = Result<T, Stop>;

/// Finds the entry point and runs it.
pub(crate) fn run(program: &Program, options: &Options) -> Result<Value, Box<Diagnostic>> {
    let memory = Memory::new(options.run_limits.max_data_bytes);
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
        // Printing the result takes time as well, so its parts are counted.
        Ok(value) => {
            let mut budget = options.run_limits.max_loop_iterations;
            match value.measure(&mut budget) {
                Some(()) => Ok(value),
                None => {
                    let max = options.run_limits.max_loop_iterations;
                    match exceeded("max_loop_iterations", max, main.name_span) {
                        Stop::Error(d) => Err(d),
                        Stop::Return(_) => unreachable!("an error"),
                    }
                }
            }
        }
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
                part: Part::Whole,
                value,
            } => {
                let value = self.expression(value)?;
                *self.slot(*local) = value;
                Ok(())
            }
            StatementKind::Assign {
                local,
                part: Part::Element(index),
                value,
            } => self.assign_element(*local, index, value),
            StatementKind::Assign {
                local,
                part: Part::Field(field),
                value,
            } => self.assign_field(statement.node.span, *local, *field, value),
            StatementKind::Assign {
                local,
                part: Part::Cell(row, column),
                value,
            } => self.assign_cell(*local, row, column, value),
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
            let element = array.element(i, self.memory);
            let element = element.map_err(|f| self.failed(f, statement.node.span))?;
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
        let position = inside(position, array.len(), "", index.node.span)?;
        let result = array.set(position, value, memory);
        result.map_err(|f| self.failed(f, index.node.span))
    }

    fn assign_cell(
        &mut self,
        local: LocalId,
        row: &Expr,
        column: &Expr,
        value: &Expr,
    ) -> Evaluation<()> {
        let (i, j) = (self.i64(row)?, self.i64(column)?);
        let value = self.expression(value)?;
        let memory = self.memory;
        let Value::Matrix(matrix) = self.slot(local) else {
            unreachable!("the checker requires a matrix")
        };
        let position = cell_position(matrix, (i, row), (j, column))?;
        let result = matrix.values.set(position, value, memory);
        result.map_err(|f| self.failed(f, row.node.span))
    }

    fn cell(&mut self, matrix: &Expr, row: &Expr, column: &Expr) -> Evaluation<Value> {
        let early = self.early(matrix)?;
        let (i, j) = (self.i64(row)?, self.i64(column)?);
        let read = |matrix: &Matrix| {
            let position = cell_position(matrix, (i, row), (j, column))?;
            Ok(matrix.values.get(position).expect("the cell is inside"))
        };
        // Reads the cell in place where the variable is used again later.
        if let ExprKind::Local(read_later) = matrix.kind
            && read_later.late
            && !read_later.last
        {
            return read(as_matrix(self.slot(read_later.local)));
        }
        let matrix = self.late(matrix, early);
        read(as_matrix(&matrix))
    }

    fn assign_field(
        &mut self,
        span: Span,
        local: LocalId,
        field: u32,
        value: &Expr,
    ) -> Evaluation<()> {
        let value = self.expression(value)?;
        let memory = self.memory;
        let Value::Composite(record) = self.slot(local) else {
            unreachable!("the checker requires a record")
        };
        if let Some(own) = Arc::get_mut(record) {
            own.values[field as usize] = value;
            return Ok(());
        }
        let mut values = record.values.clone();
        values[field as usize] = value;
        let copy = Value::composite(record.ty.clone(), record.case, values, memory);
        let copy = copy.map_err(|f| self.failed(f, span))?;
        *self.slot(local) = copy;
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
            ExprKind::String(value) => Ok(Value::String(value.clone())),
            ExprKind::Local(read) => Ok(self.fetch(*read)),
            ExprKind::Array(elements) => self.array_literal(e, elements),
            ExprKind::Index(array, index) => self.index(array, index),
            ExprKind::Slice(array, start, end) => self.slice(e.node.span, array, start, end),
            ExprKind::Builtin(builtin, arguments) => self.builtin(e, *builtin, arguments),
            ExprKind::Construct {
                case,
                positions,
                values,
            } => self.construct(e, *case, positions, values),
            ExprKind::Field(record, field) => self.field(record, *field as usize),
            ExprKind::Try(operand, returned) => self.propagate(e.node.span, operand, returned),
            ExprKind::Match(value, arms) => self.match_arms(value, arms),
            ExprKind::Tag(value) => self.expression(value),
            ExprKind::Fit(value) => {
                let value = self.expression(value)?;
                fit(value, &e.ty, e.node.span)
            }
            ExprKind::Cell(matrix, row, column) => self.cell(matrix, row, column),
            ExprKind::Call(id, arguments) => self.call(e.node.span, *id, arguments),
            ExprKind::Negate(operand) => self.negate(e, operand),
            ExprKind::Not(operand) => Ok(Value::Bool(!self.bool(operand)?)),
            ExprKind::Arithmetic(operator, left, right) => {
                self.arithmetic(e, *operator, left, right)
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
            Failure::Sizes(a, b) => {
                let message = format!(
                    "The matrices have different sizes, {} x {} and {} x {}",
                    a.0, a.1, b.0, b.1
                );
                error(Code::ShapeMismatch, &message, span)
            }
            Failure::Column(index, found, expected) => {
                let message = format!(
                    "Column {index} has the length {found}, and the first column has {expected}"
                );
                error(Code::ShapeMismatch, &message, span)
            }
            Failure::Range(index, reason) => error(
                Code::ValueOutOfRange,
                &format!("{reason}{}", at(index)),
                span,
            ),
            Failure::Memory => exceeded("max_data_bytes", self.limits.max_data_bytes, span),
        }
    }

    fn array_literal(&mut self, e: &Expr, elements: &[Expr]) -> Evaluation<Value> {
        let Type::Array(element, _) = &e.ty else {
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
            let memory = self.memory;
            let Value::Array(array) = self.slot(read.local) else {
                unreachable!("the checker requires an array")
            };
            let position = inside(position, array.len(), "", span)?;
            let element = array.element(position, memory);
            return element.map_err(|f| self.failed(f, span));
        }
        let (array, index) = self.pair(array, index)?;
        let array = as_array(array);
        let position = inside(as_i64(index), array.len(), "", span)?;
        let element = array.element(position, self.memory);
        element.map_err(|f| self.failed(f, span))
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
        let values = self.operands(arguments)?;
        self.apply(e, builtin, arguments, values)
    }

    fn apply(
        &mut self,
        e: &Expr,
        builtin: Builtin,
        arguments: &[Expr],
        values: Vec<Value>,
    ) -> Evaluation<Value> {
        let span = e.node.span;
        let mut values = values.into_iter();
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
            Builtin::Present | Builtin::CountMissing => {
                let array = as_array(next());
                self.count(array.len() as u64, span)?;
                if builtin == Builtin::CountMissing {
                    return Ok(Value::I64(array.count_missing() as i64));
                }
                let Type::Array(element, _) = &e.ty else {
                    unreachable!("the result is an array")
                };
                let present = array.present(element, self.memory);
                present.map(Value::Array).map_err(|f| self.failed(f, span))
            }
            Builtin::FillMissing => {
                let (array, value) = (as_array(next()), next());
                self.count(array.len() as u64, span)?;
                let Type::Array(element, _) = &e.ty else {
                    unreachable!("the result is an array")
                };
                let filled = array.fill_missing(value, element, self.memory);
                filled.map(Value::Array).map_err(|f| self.failed(f, span))
            }
            Builtin::ValueOr => {
                let (option, other) = (as_composite(next()), next());
                Ok(into_values(option).pop().unwrap_or(other))
            }
            Builtin::Probability => {
                let value = next();
                let Value::F64(number) = value else {
                    unreachable!("the checker requires F64, not {value:?}")
                };
                // NaN lies in no range.
                if !(0.0..=1.0).contains(&number) {
                    let message = format!("{number:?} is not a probability from 0 to 1");
                    return Err(error(Code::ValueOutOfRange, &message, span));
                }
                Ok(value)
            }
            Builtin::Date => {
                let (year, month, day) = (as_i64(next()), as_i64(next()), as_i64(next()));
                let days = date::days(year, month, day);
                days.map(Value::I64).ok_or_else(|| {
                    let message = format!("There is no date {year}-{month:02}-{day:02}");
                    error(Code::ValueOutOfRange, &message, span)
                })
            }
            Builtin::ExchangeRate => {
                let value = next();
                let reason = match rate(&value) {
                    Some((_, "")) => "An exchange rate needs a source",
                    Some(_) => return Ok(value),
                    None => "The amounts of an exchange rate must be positive and finite",
                };
                Err(error(Code::ValueOutOfRange, reason, span))
            }
            Builtin::Convert => {
                let (amount, given) = (next(), next());
                let (factor, _) = rate(&given).expect("checked when it was built");
                self.combine(e, Arithmetic::Multiply, amount, Value::F64(factor))
            }
            Builtin::Matrix => {
                let columns = as_array(next());
                let mut cells = 0_u64;
                for column in columns.iter() {
                    cells += as_array(column).len() as u64 + 1;
                    // Stops early, because many columns can share one long array.
                    if cells > self.limits.max_loop_iterations {
                        break;
                    }
                }
                self.count(cells, span)?;
                let matrix = Matrix::from_columns(&columns, self.memory);
                let matrix = matrix.map_err(|f| self.failed(f, span))?;
                Ok(Value::Matrix(Box::new(matrix)))
            }
            Builtin::Column => {
                let (matrix, column) = (next(), as_i64(next()));
                let matrix = as_matrix(&matrix);
                let at = arguments[1].node.span;
                let position = inside(column, matrix.columns, "column", at)?;
                Ok(Value::Array(matrix.column(position)))
            }
            Builtin::RowCount => Ok(Value::I64(as_matrix(&next()).rows as i64)),
            Builtin::ColumnCount => Ok(Value::I64(as_matrix(&next()).columns as i64)),
            Builtin::Multiply => {
                let (a, b) = (next(), next());
                let (b, is_array) = match b {
                    Value::Array(values) => (Matrix::single(values), true),
                    b => (as_matrix(&b).clone(), false),
                };
                let a = as_matrix(&a);
                if a.columns != b.rows {
                    let message = format!(
                        "Cannot multiply: the first matrix has {} columns, the second {} rows",
                        a.columns, b.rows
                    );
                    return Err(error(Code::ShapeMismatch, &message, span));
                }
                let work = [a.rows, a.columns.max(1), b.columns].map(|n| n as u64);
                let work = work.into_iter().fold(1, u64::saturating_mul);
                self.count(work, span)?;
                let product = a.multiply(&b, self.memory);
                let product = product.map_err(|f| self.failed(f, span))?;
                Ok(match is_array {
                    true => Value::Array(product.values),
                    false => Value::Matrix(Box::new(product)),
                })
            }
            Builtin::Power => {
                let (base, exponent) = (next(), next());
                let Value::F64(exponent) = exponent else {
                    unreachable!("the checker requires F64, not {exponent:?}")
                };
                self.map_numbers(e, base, |x| Ok(elementary::power(x, exponent)))
            }
            Builtin::Sqrt => self.map_numbers(e, next(), |x: f64| Ok(x.sqrt())),
            Builtin::Exp => self.map_numbers(e, next(), |x| Ok(elementary::exp(x))),
            Builtin::Log => self.map_numbers(e, next(), |x| Ok(elementary::log(x))),
            Builtin::Floor => self.map_numbers(e, next(), |x: f64| Ok(x.floor())),
            Builtin::Ceiling => self.map_numbers(e, next(), |x: f64| Ok(x.ceil())),
            Builtin::Round => self.map_numbers(e, next(), |x: f64| Ok(x.round_ties_even())),
            Builtin::Abs => {
                let value = next();
                match Operand::new(value.clone()) {
                    Operand::Number(Value::I64(_)) => self.map_numbers(e, value, i64_abs),
                    Operand::Array(a) if a.holds_i64() => self.map_numbers(e, value, i64_abs),
                    _ => self.map_numbers(e, value, |x: f64| Ok(x.abs())),
                }
            }
            Builtin::ToF64 => self.convert_numbers(e, next(), |x: i64| {
                let converted = x as f64;
                // I128 holds every value that the rounding can give.
                if converted as i128 != i128::from(x) {
                    return Err(Failure::Range(None, format!("F64 cannot hold {x} exactly")));
                }
                Ok(Value::F64(converted))
            }),
            Builtin::ToI64 => self.convert_numbers(e, next(), |x: f64| {
                // 2^63 is the first number above the range.
                let fits = (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x);
                if !fits || x.trunc() != x {
                    let reason = format!("{x:?} is not a whole number that fits I64");
                    return Err(Failure::Range(None, reason));
                }
                Ok(Value::I64(x as i64))
            }),
            Builtin::IsNan => match next() {
                Value::F64(x) => Ok(Value::Bool(x.is_nan())),
                other => unreachable!("the checker requires F64, not {other:?}"),
            },
            Builtin::Transpose => {
                let matrix = next();
                let matrix = as_matrix(&matrix);
                self.count(matrix.values.len() as u64, span)?;
                let result = matrix.transpose(self.memory);
                let result = result.map_err(|f| self.failed(f, span))?;
                Ok(Value::Matrix(Box::new(result)))
            }
            Builtin::LeastSquares => {
                let (x, y) = (next(), as_array(next()));
                let x = as_matrix(&x);
                if x.rows != y.len() {
                    let message = format!(
                        "The matrix has {} rows, and the array has the length {}",
                        x.rows,
                        y.len()
                    );
                    return Err(error(Code::ShapeMismatch, &message, span));
                }
                let solution = self.solve(x, &Matrix::single(y), span)?;
                self.optional(e, solution.map(|m| Value::Array(m.values)))
            }
            Builtin::Inverse => {
                let matrix = next();
                let matrix = as_matrix(&matrix);
                if matrix.rows != matrix.columns {
                    let message = format!(
                        "Only a square matrix has an inverse, not one of size {} x {}",
                        matrix.rows, matrix.columns
                    );
                    return Err(error(Code::ShapeMismatch, &message, span));
                }
                self.count((matrix.rows * matrix.rows) as u64, span)?;
                let identity = Matrix::identity(matrix.rows, self.memory);
                let identity = identity.map_err(|f| self.failed(f, span))?;
                let solution = self.solve(matrix, &identity, span)?;
                self.optional(e, solution.map(|m| Value::Matrix(Box::new(m))))
            }
        }
    }

    fn optional(&self, e: &Expr, value: Option<Value>) -> Evaluation<Value> {
        let case = u32::from(value.is_some());
        self.composite(&e.ty, case, value.into_iter().collect(), e.node.span)
    }

    fn solve(&mut self, a: &Matrix, b: &Matrix, span: Span) -> Evaluation<Option<Matrix>> {
        // Each column of `a` changes all others, and then each column of `b`.
        let work = [a.rows.max(1), a.columns, a.columns + b.columns].map(|n| n as u64);
        self.count(work.into_iter().fold(2, u64::saturating_mul), span)?;
        let solution = a.solve(b, self.memory);
        solution.map_err(|f| self.failed(f, span))
    }

    /// Applies a function to a number, or to each number of an array or matrix. What
    /// is missing stays missing.
    fn map_numbers<T: Number + Into<Value>>(
        &mut self,
        e: &Expr,
        value: Value,
        function: impl Fn(T) -> Result<T, Failure>,
    ) -> Evaluation<Value> {
        let (span, memory) = (e.node.span, self.memory);
        if let Value::Matrix(mut matrix) = value {
            self.count(matrix.values.len() as u64, span)?;
            let values = array::map(matrix.values, memory, function);
            matrix.values = as_array(values.map_err(|f| self.failed(f, span))?);
            return Ok(Value::Matrix(matrix));
        }
        let is_option = matches!(value, Value::Composite(_));
        let result = match Operand::new(value) {
            Operand::Array(array) => {
                self.count(array.len() as u64, span)?;
                array::map(array, memory, function)
            }
            Operand::Missing => return self.optional(e, None),
            Operand::Number(number) => function(T::single(&number)).map(Into::into),
        };
        let result = result.map_err(|f| self.failed(f, span))?;
        match is_option {
            true => self.optional(e, Some(result)),
            false => Ok(result),
        }
    }

    /// Like [`Self::map_numbers`], for a function whose result has another type.
    fn convert_numbers<T: Number>(
        &mut self,
        e: &Expr,
        value: Value,
        function: impl Fn(T) -> Result<Value, Failure>,
    ) -> Evaluation<Value> {
        let (span, memory) = (e.node.span, self.memory);
        let is_option = matches!(value, Value::Composite(_));
        let result = match Operand::new(value) {
            Operand::Array(array) => {
                self.count(array.len() as u64, span)?;
                let Type::Array(element, _) = &e.ty else {
                    unreachable!("the result is an array")
                };
                array::convert(&array, element, memory, function)
            }
            Operand::Missing => return self.optional(e, None),
            Operand::Number(number) => function(T::single(&number)),
        };
        let result = result.map_err(|f| self.failed(f, span))?;
        match is_option {
            true => self.optional(e, Some(result)),
            false => Ok(result),
        }
    }

    fn composite(&self, ty: &Type, case: u32, values: Vec<Value>, span: Span) -> Evaluation<Value> {
        let value = Value::composite(ty.clone(), case, values, self.memory);
        value.map_err(|f| self.failed(f, span))
    }

    fn construct(
        &mut self,
        e: &Expr,
        case: u32,
        positions: &[u32],
        values: &[Expr],
    ) -> Evaluation<Value> {
        let mut ordered = vec![Value::Unit; values.len()];
        for (value, position) in self.operands(values)?.into_iter().zip(positions) {
            ordered[*position as usize] = value;
        }
        self.composite(&e.ty, case, ordered, e.node.span)
    }

    fn field(&mut self, record: &Expr, field: usize) -> Evaluation<Value> {
        // Reads the field in place where the variable is used again later.
        if let ExprKind::Local(read) = record.kind
            && !read.last
        {
            self.enter(record.node.span)?;
            self.evaluation_depth -= 1;
            return match self.slot(read.local) {
                Value::Composite(record) => Ok(record.values[field].clone()),
                other => unreachable!("the checker requires a record, not {other:?}"),
            };
        }
        let record = as_composite(self.expression(record)?);
        Ok(match Arc::try_unwrap(record) {
            Ok(mut own) => own.values.swap_remove(field),
            Err(shared) => shared.values[field].clone(),
        })
    }

    fn propagate(&mut self, span: Span, operand: &Expr, returned: &Type) -> Evaluation<Value> {
        let value = as_composite(self.expression(operand)?);
        let continues = match operand.ty {
            Type::Option(_) => value.case == 1,
            _ => value.case == 0,
        };
        let case = value.case;
        let mut values = into_values(value);
        if continues {
            return Ok(values.pop().expect("the case has a value"));
        }
        Err(Stop::Return(self.composite(returned, case, values, span)?))
    }

    fn match_arms(&mut self, value: &Expr, arms: &[Arm]) -> Evaluation<Value> {
        let value = as_composite(self.expression(value)?);
        let case = value.case;
        let mut fitting = arms.iter().filter(|a| a.case.is_none_or(|c| c == case));
        let arm = fitting.next().expect("the checker requires every case");
        if arm.binders.iter().any(Option::is_some) {
            for (binder, value) in arm.binders.iter().zip(into_values(value)) {
                if let Some(local) = binder {
                    *self.slot(*local) = value;
                }
            }
        }
        self.block(&arm.body)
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

    fn negate(&mut self, e: &Expr, operand: &Expr) -> Evaluation<Value> {
        let operand = self.expression(operand)?;
        self.negate_value(e, operand)
    }

    fn negate_value(&mut self, e: &Expr, operand: Value) -> Evaluation<Value> {
        let span = e.node.span;
        let result = match operand {
            Value::F64(value) => value.negate().map(Value::F64),
            Value::I64(value) => value.negate().map(Value::I64),
            Value::Array(array) => {
                self.count(array.len() as u64, span)?;
                array::negate(array, self.memory)
            }
            Value::Matrix(mut matrix) => {
                self.count(matrix.values.len() as u64, span)?;
                let values = array::negate(matrix.values, self.memory);
                matrix.values = as_array(values.map_err(|f| self.failed(f, span))?);
                Ok(Value::Matrix(matrix))
            }
            option => match Operand::new(option) {
                Operand::Number(Value::F64(value)) => value.negate().map(Value::F64),
                Operand::Number(Value::I64(value)) => value.negate().map(Value::I64),
                _ => return self.composite(&e.ty, 0, Vec::new(), span),
            }
            .and_then(|v| Value::composite(e.ty.clone(), 1, vec![v], self.memory)),
        };
        result.map_err(|f| self.failed(f, span))
    }

    fn arithmetic(
        &mut self,
        e: &Expr,
        operator: Arithmetic,
        left: &Expr,
        right: &Expr,
    ) -> Evaluation<Value> {
        let (left, right) = self.pair(left, right)?;
        self.combine(e, operator, left, right)
    }

    fn combine(
        &mut self,
        e: &Expr,
        operator: Arithmetic,
        left: Value,
        right: Value,
    ) -> Evaluation<Value> {
        let span = e.node.span;
        if matches!(e.ty, Type::Matrix(..)) {
            return self.combine_matrices(e, operator, left, right);
        }
        let result = match (left, right) {
            (Value::F64(a), Value::F64(b)) => f64::apply(operator, a, b).map(Value::F64),
            (Value::I64(a), Value::I64(b)) => i64::apply(operator, a, b).map(Value::I64),
            (a, b) => return self.wide_arithmetic(e, operator, Operand::new(a), Operand::new(b)),
        };
        result.map_err(|f| self.failed(f, span))
    }

    /// Works on the cells as on an array.
    fn combine_matrices(
        &mut self,
        e: &Expr,
        operator: Arithmetic,
        left: Value,
        right: Value,
    ) -> Evaluation<Value> {
        let span = e.node.span;
        let mut sizes: Vec<(usize, usize)> = Vec::new();
        let mut cells = |value| match value {
            Value::Matrix(matrix) => {
                sizes.push((matrix.rows, matrix.columns));
                Operand::Array(matrix.values)
            }
            number => Operand::Number(number),
        };
        let (left, right) = (cells(left), cells(right));
        if let [a, b] = sizes[..]
            && a != b
        {
            return Err(self.failed(Failure::Sizes(a, b), span));
        }
        let (rows, columns) = sizes[0];
        self.count((rows * columns) as u64, span)?;
        let values = array::arithmetic(operator, left, right, self.memory);
        let values = as_array(values.map_err(|f| self.failed(f, span))?);
        Ok(Value::Matrix(Box::new(Matrix {
            values,
            rows,
            columns,
        })))
    }

    /// Arithmetic with arrays or values that may be missing.
    fn wide_arithmetic(
        &mut self,
        e: &Expr,
        operator: Arithmetic,
        left: Operand,
        right: Operand,
    ) -> Evaluation<Value> {
        let (span, memory) = (e.node.span, self.memory);
        let length = |o: &Operand| match o {
            Operand::Array(array) => Some(array.len() as u64),
            _ => None,
        };
        // With different lengths, the operation fails before any work.
        let shorter = length(&left).into_iter().chain(length(&right)).min();
        let result = match (left, right) {
            (left, right) if let Some(shorter) = shorter => {
                self.count(shorter, span)?;
                let result = array::arithmetic(operator, left, right, memory);
                match &e.ty {
                    Type::Array(element, _) if matches!(**element, Type::Option(_)) => {
                        result.and_then(|r| array::allow_missing(r, memory))
                    }
                    _ => result,
                }
            }
            (Operand::Number(Value::F64(a)), Operand::Number(Value::F64(b))) => {
                f64::apply(operator, a, b).map(Value::F64)
            }
            (Operand::Number(Value::I64(a)), Operand::Number(Value::I64(b))) => {
                i64::apply(operator, a, b).map(Value::I64)
            }
            _ => return self.composite(&e.ty, 0, Vec::new(), span),
        };
        let result = match shorter {
            Some(_) => result,
            None => result.and_then(|v| Value::composite(e.ty.clone(), 1, vec![v], memory)),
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
        self.compare_values(span, operator, left, right)
    }

    fn compare_values(
        &mut self,
        span: Span,
        operator: Comparison,
        left: Value,
        right: Value,
    ) -> Evaluation<Value> {
        if matches!(
            left,
            Value::Array(_) | Value::Matrix(_) | Value::Composite(_)
        ) {
            let max = self.limits.max_loop_iterations;
            let available = max.saturating_sub(self.iterations);
            let mut budget = available;
            let equal = left.equals(&right, &mut budget);
            let equal = equal.ok_or_else(|| exceeded("max_loop_iterations", max, span))?;
            self.count(available - budget, span)?;
            return Ok(Value::Bool(equal == (operator == Comparison::Equal)));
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

fn i64_abs(x: i64) -> Result<i64, Failure> {
    x.checked_abs().ok_or(Failure::Overflow(None))
}

/// The factor and the source of an exchange rate, if its amounts make sense.
fn rate(value: &Value) -> Option<(f64, &str)> {
    let Value::Composite(rate) = value else {
        unreachable!("the checker requires an exchange rate, not {value:?}")
    };
    let [Value::F64(from), Value::F64(to), _, Value::String(source)] = rate.values() else {
        unreachable!("an exchange rate has four values")
    };
    let positive = |x: f64| x > 0.0 && x.is_finite();
    let factor = to / from;
    let sound = positive(*from) && positive(*to) && positive(factor);
    sound.then(|| (factor, source.trim()))
}

fn as_composite(value: Value) -> Arc<Composite> {
    match value {
        Value::Composite(composite) => composite,
        value => unreachable!("the checker requires a record or case, not {value:?}"),
    }
}

/// The parts of a value, without a copy if nothing else uses it.
fn into_values(value: Arc<Composite>) -> Vec<Value> {
    Arc::try_unwrap(value).map_or_else(|shared| shared.values.clone(), |own| own.values)
}

fn as_i64(value: Value) -> i64 {
    match value {
        Value::I64(value) => value,
        value => unreachable!("the checker requires I64, not {value:?}"),
    }
}

fn as_matrix(value: &Value) -> &Matrix {
    match value {
        Value::Matrix(matrix) => matrix,
        value => unreachable!("the checker requires a matrix, not {value:?}"),
    }
}

/// Checks that an index is less than a length. `what` says what is counted.
fn inside(index: i64, length: usize, what: &str, span: Span) -> Evaluation<usize> {
    let position = usize::try_from(index).ok().filter(|i| *i < length);
    position.ok_or_else(|| {
        let message = match what {
            "" => format!("Index {index} is outside an array of length {length}"),
            what => format!("There is no {what} {index} in a matrix with {length} {what}s"),
        };
        error(Code::IndexOutOfRange, &message, span)
    })
}

fn cell_position(matrix: &Matrix, row: (i64, &Expr), column: (i64, &Expr)) -> Evaluation<usize> {
    let i = inside(row.0, matrix.rows, "row", row.1.node.span)?;
    let j = inside(column.0, matrix.columns, "column", column.1.node.span)?;
    Ok(matrix.position(i, j))
}

/// Checks the sizes that a type requires of a value.
fn fit(value: Value, ty: &Type, span: Span) -> Evaluation<Value> {
    let differs = |wanted: Option<u64>, found: usize| wanted.is_some_and(|n| n != found as u64);
    let found = match (&value, ty) {
        (Value::Array(array), Type::Array(_, length)) if differs(*length, array.len()) => {
            format!("an array of length {}", array.len())
        }
        (Value::Matrix(m), Type::Matrix(rows, columns))
            if differs(*rows, m.rows) || differs(*columns, m.columns) =>
        {
            format!("a matrix of size {} x {}", m.rows, m.columns)
        }
        _ => return Ok(value),
    };
    let message = format!("Expected {ty}, found {found}");
    Err(error(Code::ShapeMismatch, &message, span))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a program and counts how often it copied an existing array.
    fn copies(source: &str) -> (Value, u64) {
        let options = Options::default();
        let module = crate::parse(source.as_bytes(), &options).unwrap();
        let program = crate::check(&module).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let memory = Memory::new(options.run_limits.max_data_bytes);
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
            // Taking a value out of a case or a temporary record moves it.
            (
                "var a = [1]; for i in 0..9 { a = match Some(a) { Some(b) => push(b, i), None => [] }; } a",
                0,
            ),
            (
                "var a = [1]; for i in 0..9 { a = R(all = push(a, i)).all; } a",
                0,
            ),
            ("var a = [1]; for i in 0..9 { a = tried(a); } a", 0),
            // A field stays in its record, so changing it through a function copies it.
            (
                "var r = R(all = [1]); for i in 0..9 { r.all = push(r.all, i); } r.all",
                9,
            ),
            // A slice is copied, not what it was cut from.
            ("let a = [1, 2, 3]; var b = a[1..3]; b[0] = 9; a", 1),
            ("var b = [1, 2, 3][1..3]; b[0] = 9; b", 0),
        ] {
            let source = format!(
                "module t;\n\
                 record R {{ all: Array<I64> }}\n\
                 fn hold(a: Array<I64>) -> Option<Array<I64>> {{ Some(push(Some(a)?, 1)) }}\n\
                 fn tried(a: Array<I64>) -> Array<I64> {{ match hold(a) {{ Some(b) => b, None => [] }} }}\n\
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
