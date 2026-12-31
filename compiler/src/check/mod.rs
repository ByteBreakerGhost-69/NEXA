//! Name resolution and type checking (PRD 04 sections 4.1 and 4.2). Turns a syntax
//! tree into typed HIR, or reports one error.

use std::collections::HashMap;
use std::sync::Arc;

use crate::ast::{self, Item, Module, Name};
use crate::diagnostic::{Code, Diagnostic, Span, Stage, shorten};
use crate::hir::{
    Arithmetic, Block, Builtin, Comparison, Expr, ExprKind, Function, FunctionId, Local, LocalId,
    Logic, NumericMode, Part, Program, Read, Statement, StatementKind, Type,
};
use crate::last_use;

mod cases;
mod domain;
mod numeric;
mod shapes;
mod types;

use domain::Dimension;
use shapes::{Shape, sized};
use types::{Types, array_of};

type Result<T> = std::result::Result<T, Box<Diagnostic>>;

/// Checks a module returned by [`crate::parse`], which has already rejected
/// duplicate functions.
pub fn check(module: &Module) -> Result<Program> {
    let mut declared = Vec::new();
    for item in &module.items {
        match item {
            Item::Function(function) => declared.push(function),
            Item::Record(_) | Item::Enum(_) | Item::Labels(_) => {}
            Item::Import(import) => {
                let parts: Vec<_> = import.path.iter().map(|n| &*n.text).collect();
                let path = parts.join(".");
                let message = format!("Unknown module '{}'", shorten(&path));
                let (first, last) = (&import.path[0], &import.path[import.path.len() - 1]);
                let span = Span {
                    start: first.span.start,
                    end: last.span.end,
                };
                return Err(resolution(Code::UnknownName, message, span));
            }
        }
    }
    let ids = (0..).map(FunctionId);
    let names = declared.iter().map(|f| &*f.name.text).zip(ids).collect();
    // Bodies may use any type and function, so these are resolved first.
    let types = Types::new(module)?;
    let signatures = declared.iter().map(|f| signature(f, &types));
    let signatures = signatures.collect::<Result<Vec<_>>>()?;
    let module_functions = declared.iter().zip(&signatures);
    let functions = module_functions.map(|(f, own)| function(f, own, &signatures, &names, &types));
    let functions = functions.collect::<Result<_>>()?;
    let path: Vec<_> = module.path.iter().map(|n| &*n.text).collect();
    Ok(Program {
        module: path.join("."),
        numeric_mode: NumericMode::Strict,
        types: types.in_source_order(module),
        functions,
    })
}

fn resolution(code: Code, message: String, span: Span) -> Box<Diagnostic> {
    Box::new(Diagnostic::new(code, Stage::NameResolution, message, span))
}

fn unknown(what: &str, name: &Name) -> Box<Diagnostic> {
    let message = format!("Unknown {what} '{}'", shorten(&name.text));
    resolution(Code::UnknownName, message, name.span)
}

fn type_error(code: Code, message: String, span: Span) -> Box<Diagnostic> {
    Box::new(Diagnostic::new(code, Stage::TypeCheck, message, span))
}

fn mismatch(expected: &str, found: &Type, span: Span) -> Box<Diagnostic> {
    let message = format!("Expected {expected}, found {found}");
    type_error(Code::TypeMismatch, message, span)
}

/// A mismatch between two whole types. Names the part that differs, unless the
/// types differ as a whole (TYPE-011).
fn type_mismatch(expected: &Type, found: &Type, span: Span) -> Box<Diagnostic> {
    if let Some((a, b)) = different_dimensions(expected, found) {
        let mut d = domain::incompatible(&a, &b, span);
        d.message += &format!(" (expected {expected}, found {found})");
        return d;
    }
    let mut d = mismatch(&expected.to_string(), found, span);
    if let Some(reason) = difference(expected, found) {
        d.message += &format!("; {reason}");
    }
    d
}

/// The dimensions of two types that differ in nothing else.
fn different_dimensions(expected: &Type, found: &Type) -> Option<(Dimension, Dimension)> {
    match (expected, found) {
        (Type::Array(a, _), Type::Array(b, _)) | (Type::Option(a), Type::Option(b)) => {
            different_dimensions(a, b)
        }
        (Type::Quantity(a), Type::Quantity(b)) if a.0 == b.0 && a.1 != b.1 => {
            Some((Dimension::Units(a.1.clone()), Dimension::Units(b.1.clone())))
        }
        (Type::Currency(a), Type::Currency(b)) if a != b => Some((
            Dimension::Currency(a.clone()),
            Dimension::Currency(b.clone()),
        )),
        _ => None,
    }
}

/// Follows two types to the first part that differs.
fn difference(expected: &Type, found: &Type) -> Option<String> {
    let inside = |what: &str, expected: &Type, found: &Type| {
        difference(expected, found).or_else(|| {
            (expected != found).then(|| format!("{what} must be {expected}, not {found}"))
        })
    };
    match (expected, found) {
        (expected, Type::Option(value)) if **value == *expected => {
            Some("the value may be missing, so use 'match' or 'value_or' first".into())
        }
        (Type::Option(value), found) if **value == *found => {
            Some("write Some(...) for a value that is present".into())
        }
        (Type::Array(a, _), Type::Array(b, _)) => match (&**a, &**b) {
            (a, Type::Option(b)) if *a == **b => {
                Some("elements may be missing, so use 'present' or 'fill_missing' first".into())
            }
            (a, b) => inside("the elements", a, b),
        },
        (Type::Option(a), Type::Option(b)) => inside("the value", a, b),
        (Type::Result(a), Type::Result(b)) => {
            inside("the value of Ok", &a.0, &b.0).or_else(|| inside("the value of Err", &a.1, &b.1))
        }
        _ => None,
    }
}

/// Checks a value for a place that requires a type.
fn require(expected: &Type, found: &Type, span: Span) -> Result<()> {
    if (expected, found) == (&Type::I64, &Type::F64) {
        let message = "Expected I64, found F64; there is no implicit conversion".to_string();
        return Err(type_error(Code::LossyConversion, message, span));
    }
    same(expected, found, span)
}

/// A type in which two sizes are known and differ (TYPE-005).
fn wrong_size(expected: &Type, found: &Type, span: Span) -> Option<Box<Diagnostic>> {
    let (a, b) = expected.conflict(found)?;
    let message = format!("Expected {expected}, found {found}: the sizes {a} and {b} differ");
    Some(type_error(Code::ShapeMismatch, message, span))
}

/// Lets a value stand where a type is required. Sizes that the checker cannot compare
/// are compared when the program runs.
fn coerce(expected: &Type, e: Box<Expr>) -> Result<Box<Expr>> {
    let span = e.node.span;
    if e.ty.fits(expected) {
        return Ok(e);
    }
    if e.ty.without_sizes() != expected.without_sizes() {
        require(expected, &e.ty, span)?;
    }
    if let Some(d) = wrong_size(expected, &e.ty, span) {
        return Err(d);
    }
    // Only the outermost sizes can be checked without looking at every element.
    let inner = match (expected, &e.ty) {
        (Type::Array(a, _), Type::Array(b, _)) => b.fits(a),
        (Type::Matrix(..), Type::Matrix(..)) => true,
        _ => false,
    };
    if !inner {
        let mut d = mismatch(&expected.to_string(), &e.ty, span);
        d.message += "; the size of an inner array is known only when the program runs";
        return Err(d);
    }
    Ok(Box::new(Expr {
        node: e.node,
        ty: expected.clone(),
        kind: ExprKind::Fit(e),
    }))
}

fn same(expected: &Type, found: &Type, span: Span) -> Result<()> {
    if expected.without_sizes() != found.without_sizes() {
        return Err(type_mismatch(expected, found, span));
    }
    Ok(())
}

/// What callers of a function need to know.
struct Signature {
    parameters: Vec<Type>,
    return_type: Type,
    name_span: Span,
}

fn signature(f: &ast::Function, types: &Types) -> Result<Signature> {
    let parameters = f.parameters.iter().map(|p| types.resolve(&p.type_name));
    Ok(Signature {
        parameters: parameters.collect::<Result<_>>()?,
        return_type: types.resolve(&f.return_type)?,
        name_span: f.name.span,
    })
}

fn function<'a>(
    f: &'a ast::Function,
    own: &'a Signature,
    signatures: &'a [Signature],
    names: &'a HashMap<&'a str, FunctionId>,
    types: &'a Types,
) -> Result<Function> {
    let mut checker = Checker {
        types,
        signatures,
        names,
        return_type: &own.return_type,
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
        assignments: 0,
    };
    for (p, ty) in f.parameters.iter().zip(&own.parameters) {
        checker.declare(&p.name, ty.clone(), false)?;
    }
    // Parameters and the body's own names share one scope.
    let mut body = checker.block_contents(&f.body, Some(&own.return_type))?;
    match body.tail.take() {
        Some(tail) => body.tail = Some(coerce(&own.return_type, tail)?),
        None => {
            let (found, span) = result(&body);
            require(&own.return_type, found, span)?;
        }
    }
    let mut function = Function {
        node: f.node,
        name: f.name.text.to_string(),
        name_span: f.name.span,
        parameter_count: f.parameters.len(),
        locals: checker.locals,
        return_type: own.return_type.clone(),
        body,
    };
    last_use::mark(&mut function);
    Ok(function)
}

/// A block's type, and the place to report when that type is wrong.
fn result(block: &Block) -> (&Type, Span) {
    let end = block.node.span.end;
    match &block.tail {
        Some(tail) => (&tail.ty, tail.node.span),
        None => (
            &Type::Unit,
            Span {
                start: end - 1,
                end,
            },
        ),
    }
}

struct Checker<'a> {
    types: &'a Types<'a>,
    signatures: &'a [Signature],
    names: &'a HashMap<&'a str, FunctionId>,
    return_type: &'a Type,
    locals: Vec<Local>,
    /// Innermost scope last.
    scopes: Vec<HashMap<&'a str, LocalId>>,
    /// Assignments seen so far in this function.
    assignments: usize,
}

impl<'a> Checker<'a> {
    fn declare(&mut self, name: &'a Name, ty: Type, mutable: bool) -> Result<LocalId> {
        let id = LocalId(self.locals.len() as u32);
        let scope = self.scopes.last_mut().expect("a scope is always open");
        if let Some(earlier) = scope.insert(&name.text, id) {
            let message = format!(
                "'{}' is already declared in this block",
                shorten(&name.text)
            );
            let mut d = resolution(Code::DuplicateDeclaration, message, name.span);
            let earlier = self.locals[earlier.0 as usize].span;
            d.related.push((earlier, "First declaration"));
            return Err(d);
        }
        self.locals.push(Local {
            name: name.text.to_string(),
            span: name.span,
            ty,
            mutable,
        });
        Ok(id)
    }

    /// Here and below, `wanted` is the type that the place requires, if it requires
    /// one. It gives `[]` its type; the caller still compares the result. A type that
    /// only comes from a neighboring value is passed without sizes, because the sizes
    /// of that value are no requirement.
    fn block(&mut self, block: &'a ast::Block, wanted: Option<&Type>) -> Result<Box<Block>> {
        self.scopes.push(HashMap::new());
        let checked = self.block_contents(block, wanted)?;
        self.scopes.pop();
        Ok(Box::new(checked))
    }

    fn block_contents(&mut self, block: &'a ast::Block, wanted: Option<&Type>) -> Result<Block> {
        let mut statements = Vec::with_capacity(block.statements.len());
        for s in &block.statements {
            let kind = self.statement(s)?;
            statements.push(Statement { node: s.node, kind });
        }
        let tail = match &block.tail {
            Some(tail) => Some(self.expression(tail, wanted)?),
            None => None,
        };
        Ok(Block {
            node: block.node,
            statements,
            tail,
        })
    }

    fn statement(&mut self, statement: &'a ast::Statement) -> Result<StatementKind> {
        match &statement.kind {
            ast::StatementKind::Let {
                mutable,
                name,
                annotation,
                value,
            } => {
                let annotation = annotation.as_ref().map(|t| self.types.resolve(t));
                let annotation = annotation.transpose()?;
                let mut value = self.expression(value, annotation.as_ref())?;
                // A `var` may later hold an array of another length.
                let ty = match annotation {
                    Some(annotation) => {
                        value = coerce(&annotation, value)?;
                        annotation
                    }
                    None if *mutable => value.ty.without_sizes(),
                    None => value.ty.clone(),
                };
                // Declared last, so the value cannot refer to the new name.
                let local = self.declare(name, ty, *mutable)?;
                Ok(StatementKind::Let(local, value))
            }
            ast::StatementKind::Assign { target, value } => self.assignment(target, value),
            ast::StatementKind::If(condition, then_block) => {
                let condition = self.operand(condition, &Type::Bool)?;
                Ok(StatementKind::If(condition, self.unit_block(then_block)?))
            }
            ast::StatementKind::Return(value) => {
                self.return_statement(statement.node.span, value.as_deref())
            }
            ast::StatementKind::For {
                variable,
                start,
                end,
                body,
            } => self.for_statement(variable, start, end, body),
            ast::StatementKind::ForEach {
                variable,
                array,
                body,
            } => {
                let array = self.expression(array, None)?;
                let Type::Array(element, _) = &array.ty else {
                    let expected = "an array or a range";
                    return Err(mismatch(expected, &array.ty, array.node.span));
                };
                let (variable, body) = self.loop_body(variable, (**element).clone(), body)?;
                Ok(StatementKind::ForEach {
                    variable,
                    array,
                    body,
                })
            }
            ast::StatementKind::BlockExpression(value) => {
                let value = self.expression(value, Some(&Type::Unit))?;
                if value.ty != Type::Unit {
                    let message = format!(
                        "This statement discards a value of type {}; to discard it on purpose, \
                         add ';'",
                        value.ty
                    );
                    return Err(type_error(Code::TypeMismatch, message, value.node.span));
                }
                Ok(StatementKind::Expression(value))
            }
            ast::StatementKind::Expression(value) => {
                Ok(StatementKind::Expression(self.expression(value, None)?))
            }
        }
    }

    fn unit_block(&mut self, block: &'a ast::Block) -> Result<Box<Block>> {
        let block = self.block(block, Some(&Type::Unit))?;
        let (found, span) = result(&block);
        same(&Type::Unit, found, span)?;
        Ok(block)
    }

    fn assignment(&mut self, target: &'a ast::Expr, value: &'a ast::Expr) -> Result<StatementKind> {
        let whole = match &target.kind {
            ast::ExprKind::Index(whole, _)
            | ast::ExprKind::Cell { matrix: whole, .. }
            | ast::ExprKind::Member { object: whole, .. } => whole,
            _ => target,
        };
        let ast::ExprKind::Name(name) = &whole.kind else {
            unreachable!("the parser accepts only names and their parts")
        };
        let id = self.lookup(name)?;
        let local = &self.locals[id.0 as usize];
        if !local.mutable {
            let name_text = shorten(&name.text);
            let message = format!("'{name_text}' cannot change; only a 'var' variable can");
            let mut d = type_error(Code::ImmutableAssignment, message, name.span);
            d.related.push((local.span, "Declaration"));
            return Err(d);
        }
        let mut wanted = local.ty.clone();
        let part = match &target.kind {
            ast::ExprKind::Index(_, index) => {
                let Type::Array(element, _) = &wanted else {
                    return Err(mismatch("an array", &wanted, name.span));
                };
                wanted = (**element).clone();
                Part::Element(self.operand(index, &Type::I64)?)
            }
            ast::ExprKind::Cell { row, column, .. } => {
                if !matches!(wanted, Type::Matrix(..)) {
                    return Err(mismatch("a matrix", &wanted, name.span));
                }
                wanted = Type::F64;
                let row = self.operand(row, &Type::I64)?;
                Part::Cell(row, self.operand(column, &Type::I64)?)
            }
            ast::ExprKind::Member { name: field, .. } => {
                if matches!(wanted, Type::ExchangeRate(_)) {
                    let message = "The parts of an exchange rate cannot change; build a new one";
                    let message = message.to_string();
                    return Err(type_error(Code::ImmutableAssignment, message, field.span));
                }
                let (ty, position) = cases::field(&wanted, field, name.span)?;
                wanted = ty;
                Part::Field(position)
            }
            _ => Part::Whole,
        };
        let value = self.expression(value, Some(&wanted))?;
        let value = coerce(&wanted, value)?;
        self.assignments += 1;
        Ok(StatementKind::Assign {
            local: id,
            part,
            value,
        })
    }

    fn return_statement(
        &mut self,
        span: Span,
        value: Option<&'a ast::Expr>,
    ) -> Result<StatementKind> {
        let value = match value {
            Some(value) => {
                let value = self.expression(value, Some(self.return_type))?;
                Some(coerce(self.return_type, value)?)
            }
            None => {
                require(self.return_type, &Type::Unit, span)?;
                None
            }
        };
        Ok(StatementKind::Return(value))
    }

    fn for_statement(
        &mut self,
        variable: &'a Name,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        body: &'a ast::Block,
    ) -> Result<StatementKind> {
        let start = self.expression(start, None)?;
        require(&Type::I64, &start.ty, start.node.span)?;
        let end = self.expression(end, None)?;
        require(&Type::I64, &end.ty, end.node.span)?;
        let (variable, body) = self.loop_body(variable, Type::I64, body)?;
        Ok(StatementKind::For {
            variable,
            start,
            end,
            body,
        })
    }

    fn loop_body(
        &mut self,
        variable: &'a Name,
        ty: Type,
        body: &'a ast::Block,
    ) -> Result<(LocalId, Box<Block>)> {
        self.scopes.push(HashMap::new());
        let variable = self.declare(variable, ty, false)?;
        let body = self.unit_block(body)?;
        self.scopes.pop();
        Ok((variable, body))
    }

    /// Checks one expression. This function and [`Self::kind`] are on the stack for
    /// every level of nesting, so they hold no temporary values of their own.
    fn expression(&mut self, e: &'a ast::Expr, wanted: Option<&Type>) -> Result<Box<Expr>> {
        if matches!(e.kind, ast::ExprKind::Binary(..)) {
            return self.chain(e);
        }
        let (ty, kind) = self.kind(e, wanted)?;
        Ok(expr(e, ty, kind))
    }

    /// Checks a chain such as `a + b + c` in a loop, because it can be much longer
    /// than nesting can be deep.
    fn chain(&mut self, e: &'a ast::Expr) -> Result<Box<Expr>> {
        let (mut chain, mut first) = (Vec::new(), e);
        while let ast::ExprKind::Binary(operator, left, right) = &first.kind {
            chain.push((first, *operator, &**right));
            first = left;
        }
        let mut left = self.expression(first, None)?;
        while let Some((e, operator, right)) = chain.pop() {
            let (ty, kind) = self.binary(operator, left, right)?;
            left = expr(e, ty, kind);
        }
        Ok(left)
    }

    fn kind(&mut self, e: &'a ast::Expr, wanted: Option<&Type>) -> Result<(Type, ExprKind)> {
        let span = e.node.span;
        match &e.kind {
            ast::ExprKind::Boolean(_)
            | ast::ExprKind::Integer(_)
            | ast::ExprKind::Float(_)
            | ast::ExprKind::String(_) => literal(e),
            ast::ExprKind::Name(name) => match &*name.text {
                "Some" | "None" | "Ok" | "Err" => self.standard_case(e, name, &[], wanted),
                _ => self.variable(name),
            },
            ast::ExprKind::Call(name, arguments) => self.call(e, name, arguments, wanted),
            ast::ExprKind::Build(name, fields) => match &*name.text {
                "ExchangeRate" => self.exchange_rate(e, fields),
                "Matrix" => self.matrix(fields),
                _ => self.build(span, name, fields),
            },
            ast::ExprKind::Member {
                object,
                name,
                arguments,
            } => self.member(span, object, name, arguments.as_deref()),
            ast::ExprKind::Try(operand) => self.propagate(span, operand),
            ast::ExprKind::Match(value, arms) => self.match_expression(span, value, arms, wanted),
            ast::ExprKind::Unary("not", operand) => self.not(operand),
            ast::ExprKind::Unary(_, operand) => self.negate(operand),
            ast::ExprKind::Binary(..) => unreachable!("checked as a chain"),
            ast::ExprKind::If(condition, then_block, else_block) => {
                self.if_expression(condition, then_block, else_block, wanted)
            }
            ast::ExprKind::Array { elements, .. } => self.array(span, elements, wanted),
            ast::ExprKind::Index(array, index) => self.index(array, index),
            ast::ExprKind::Slice { array, start, end } => self.slice(array, start, end),
            ast::ExprKind::Cell {
                matrix,
                row,
                column,
            } => self.cell(matrix, row, column),
        }
    }

    fn not(&mut self, operand: &'a ast::Expr) -> Result<(Type, ExprKind)> {
        let operand = self.operand(operand, &Type::Bool)?;
        Ok((Type::Bool, ExprKind::Not(operand)))
    }

    fn lookup(&self, name: &Name) -> Result<LocalId> {
        let mut scopes = self.scopes.iter().rev();
        let found = scopes.find_map(|s| s.get(&*name.text)).copied();
        found.ok_or_else(|| unknown("variable", name))
    }

    fn variable(&mut self, name: &'a Name) -> Result<(Type, ExprKind)> {
        let local = self.lookup(name)?;
        let read = Read {
            local,
            late: false,
            last: false,
        };
        let ty = self.locals[local.0 as usize].ty.clone();
        Ok((ty, ExprKind::Local(read)))
    }

    /// Lets a variable among the operands of one operation be fetched after the
    /// others, unless one of them assigns to a variable. `before` is the number of
    /// assignments seen when the operand had been checked.
    fn fetch_late(&self, operand: &mut Expr, before: usize) {
        if let ExprKind::Local(read) = &mut operand.kind
            && operand.ty.is_shared()
        {
            read.late = before == self.assignments;
        }
    }

    fn array(
        &mut self,
        span: Span,
        elements: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let mut element = match wanted {
            Some(Type::Array(element, _)) => Some((**element).clone()),
            _ => None,
        };
        let required = element.is_some();
        // Without a required type, the first element that has a type of its own decides.
        let mut decisive = None;
        if element.is_none()
            && let Some(i) = elements.iter().position(|e| !is_undetermined(e))
        {
            let e = self.expression(&elements[i], None)?;
            array_of(e.ty.clone(), e.node.span)?;
            element = Some(e.ty.clone());
            decisive = Some((i, e));
        }
        let mut checked = Vec::with_capacity(elements.len());
        for (i, e) in elements.iter().enumerate() {
            let mut e = match decisive.take() {
                Some((at, e)) if at == i => e,
                other => {
                    decisive = other;
                    self.expression(e, element.as_ref())?
                }
            };
            if let Some(element) = &mut element {
                match element.join(&e.ty) {
                    // Inner arrays of different lengths make an array without one.
                    Some(joined) if !required => *element = joined,
                    _ => e = coerce(element, e)?,
                }
            }
            checked.push(*e);
        }
        let Some(element) = element else {
            let message = "The element type of '[]' is unknown here; state it, as in \
                           'let a: Array<F64> = [];'";
            let message = message.to_string();
            return Err(type_error(Code::UndeterminedType, message, span));
        };
        let length = Some(checked.len() as u64);
        Ok((
            Type::Array(Arc::new(element), length),
            ExprKind::Array(checked),
        ))
    }

    /// Checks an operand that must be an array and returns its element type.
    fn array_operand(
        &mut self,
        e: &'a ast::Expr,
        wanted: Option<&Type>,
    ) -> Result<(Box<Expr>, Type)> {
        let checked = self.expression(e, wanted)?;
        let Type::Array(element, _) = &checked.ty else {
            return Err(mismatch("an array", &checked.ty, e.node.span));
        };
        let element = (**element).clone();
        Ok((checked, element))
    }

    /// Checks an operand that must be an array with elements that may be missing, and
    /// returns the type of those that are present.
    fn gaps_operand(&mut self, e: &'a ast::Expr) -> Result<(Box<Expr>, Type)> {
        let (array, element) = self.array_operand(e, None)?;
        let Type::Option(value) = element else {
            let expected = "an array of Option";
            return Err(mismatch(expected, &array.ty, e.node.span));
        };
        Ok((array, (*value).clone()))
    }

    fn index(&mut self, array: &'a ast::Expr, index: &'a ast::Expr) -> Result<(Type, ExprKind)> {
        let (mut array, element) = self.array_operand(array, None)?;
        let before = self.assignments;
        let index = self.operand(index, &Type::I64)?;
        self.fetch_late(&mut array, before);
        Ok((element, ExprKind::Index(array, index)))
    }

    fn slice(
        &mut self,
        array: &'a ast::Expr,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let (mut array, _) = self.array_operand(array, None)?;
        let before = self.assignments;
        let start = self.operand(start, &Type::I64)?;
        let end = self.operand(end, &Type::I64)?;
        self.fetch_late(&mut array, before);
        let length = match (&start.kind, &end.kind) {
            (ExprKind::I64(start), ExprKind::I64(end)) => {
                end.checked_sub(*start).and_then(|n| u64::try_from(n).ok())
            }
            _ => None,
        };
        let ty = sized(&array.ty, length);
        Ok((ty, ExprKind::Slice(array, start, end)))
    }

    fn call(
        &mut self,
        e: &'a ast::Expr,
        name: &'a Name,
        arguments: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let span = e.node.span;
        if matches!(&*name.text, "Some" | "None" | "Ok" | "Err") {
            return self.standard_case(e, name, arguments, wanted);
        }
        let Some(id) = self.names.get(&*name.text).copied() else {
            if self.types.get(&name.text).is_some() {
                return Err(self.not_a_function(name));
            }
            if let Some(label) = self.types.label(&name.text) {
                return self.label(span, name, label, arguments);
            }
            let mut builtins = Builtin::ALL.into_iter();
            return match builtins.find(|b| b.name() == name.text) {
                Some(builtin) => self.builtin(span, builtin, arguments, wanted),
                None => Err(unknown("function", name)),
            };
        };
        let signatures = self.signatures;
        let callee = &signatures[id.0 as usize];
        if let Err(mut d) = count(span, callee.parameters.len(), arguments) {
            d.related.push((callee.name_span, "Function declaration"));
            return Err(d);
        }
        let arguments = arguments.iter().zip(&callee.parameters);
        let checked = self.arguments(arguments)?;
        Ok((callee.return_type.clone(), ExprKind::Call(id, checked)))
    }

    /// Checks the operands of one operation against the types they must have.
    fn arguments<'t>(
        &mut self,
        arguments: impl Iterator<Item = (&'a ast::Expr<'a>, &'t Type)>,
    ) -> Result<Vec<Expr>> {
        let (mut checked, mut before) = (Vec::new(), Vec::new());
        for (argument, wanted) in arguments {
            let argument = self.expression(argument, Some(wanted))?;
            checked.push(*coerce(wanted, argument)?);
            before.push(self.assignments);
        }
        for (argument, before) in checked.iter_mut().zip(before) {
            self.fetch_late(argument, before);
        }
        Ok(checked)
    }

    fn builtin(
        &mut self,
        span: Span,
        builtin: Builtin,
        arguments: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let expected = match builtin {
            Builtin::Length
            | Builtin::Sum
            | Builtin::ToF64
            | Builtin::Present
            | Builtin::RowCount
            | Builtin::ColumnCount
            | Builtin::Abs
            | Builtin::Sqrt
            | Builtin::Exp
            | Builtin::Log
            | Builtin::Floor
            | Builtin::Ceiling
            | Builtin::Round
            | Builtin::ToI64
            | Builtin::IsNan
            | Builtin::Transpose
            | Builtin::Inverse
            | Builtin::CountMissing => 1,
            Builtin::Push
            | Builtin::Repeat
            | Builtin::FillMissing
            | Builtin::ValueOr
            | Builtin::Convert
            | Builtin::Column
            | Builtin::Power
            | Builtin::LeastSquares
            | Builtin::Multiply => 2,
            Builtin::Probability => 1,
            Builtin::Date => 3,
            Builtin::Matrix => {
                let message = "A matrix is built with a name, as in Matrix(columns = [x, y])";
                return Err(type_error(Code::TypeMismatch, message.to_string(), span));
            }
            Builtin::ExchangeRate => {
                let message = "An exchange rate is built with names, as in \
                               ExchangeRate(from = USD(1.0), to = ...)";
                return Err(type_error(Code::TypeMismatch, message.to_string(), span));
            }
        };
        count(span, expected, arguments)?;
        let (ty, first) = match builtin {
            Builtin::Length => (Type::I64, self.array_operand(&arguments[0], None)?.0),
            Builtin::Sum => {
                let (array, element) = self.array_operand(&arguments[0], None)?;
                let numeric = numeric(&array)?;
                if numeric.optional {
                    let complete = Numeric {
                        optional: false,
                        ..numeric
                    };
                    return Err(type_mismatch(&complete.ty(), &array.ty, array.node.span));
                }
                (element, array)
            }
            Builtin::ToF64
            | Builtin::Abs
            | Builtin::Sqrt
            | Builtin::Exp
            | Builtin::Log
            | Builtin::Power
            | Builtin::Floor
            | Builtin::Ceiling
            | Builtin::Round
            | Builtin::ToI64
            | Builtin::IsNan => return self.number_function(builtin, arguments),
            Builtin::Transpose | Builtin::LeastSquares | Builtin::Inverse => {
                return self.linear_function(builtin, arguments);
            }
            Builtin::Probability => return self.probability(span, arguments),
            Builtin::Date => return self.date(span, arguments),
            Builtin::Convert => return self.convert(arguments),
            Builtin::RowCount | Builtin::ColumnCount | Builtin::Column | Builtin::Multiply => {
                return self.matrix_function(builtin, arguments);
            }
            Builtin::ExchangeRate | Builtin::Matrix => unreachable!("handled above"),
            Builtin::Present => {
                let (array, value) = self.gaps_operand(&arguments[0])?;
                (Type::array(value), array)
            }
            Builtin::CountMissing => (Type::I64, self.gaps_operand(&arguments[0])?.0),
            Builtin::FillMissing | Builtin::ValueOr => {
                let (mut first, value, ty) = if builtin == Builtin::FillMissing {
                    let (array, value) = self.gaps_operand(&arguments[0])?;
                    let ty = match &array.ty {
                        Type::Array(_, length) => Type::Array(Arc::new(value.clone()), *length),
                        _ => unreachable!("checked to be an array"),
                    };
                    (array, value, ty)
                } else {
                    let wanted = wanted.map(|t| Type::Option(Arc::new(t.clone())));
                    let option = self.expression(&arguments[0], wanted.as_ref())?;
                    let Type::Option(value) = &option.ty else {
                        return Err(mismatch("an Option", &option.ty, option.node.span));
                    };
                    let value = (**value).clone();
                    (option, value.clone(), value)
                };
                let before = self.assignments;
                let other = self.expression(&arguments[1], Some(&value.without_sizes()))?;
                let value = value.join(&other.ty).unwrap_or(value);
                let mut other = *coerce(&value, other)?;
                let ty = match (builtin, ty) {
                    (Builtin::FillMissing, Type::Array(_, length)) => {
                        Type::Array(Arc::new(value), length)
                    }
                    _ => value,
                };
                self.fetch_late(&mut first, before);
                self.fetch_late(&mut other, self.assignments);
                return Ok((ty, ExprKind::Builtin(builtin, vec![*first, other])));
            }
            Builtin::Push => {
                let (mut array, element) = self.array_operand(&arguments[0], wanted)?;
                let before = self.assignments;
                let added = self.expression(&arguments[1], Some(&element.without_sizes()))?;
                // The new element decides nothing about the sizes of inner arrays.
                let joined = element.join(&added.ty);
                let element = joined.unwrap_or(element);
                let mut added = *coerce(&element, added)?;
                self.fetch_late(&mut array, before);
                self.fetch_late(&mut added, self.assignments);
                let ty = Type::array(element);
                return Ok((ty, ExprKind::Builtin(builtin, vec![*array, added])));
            }
            Builtin::Repeat => {
                let element = match wanted {
                    Some(Type::Array(element, _)) => Some(&**element),
                    _ => None,
                };
                let mut value = self.expression(&arguments[0], element)?;
                let before = self.assignments;
                let ty = array_of(value.ty.clone(), value.node.span)?;
                let times = self.operand(&arguments[1], &Type::I64)?;
                self.fetch_late(&mut value, before);
                let length = match &times.kind {
                    ExprKind::I64(times) => u64::try_from(*times).ok(),
                    _ => None,
                };
                let ty = sized(&ty, length);
                return Ok((ty, ExprKind::Builtin(builtin, vec![*value, *times])));
            }
        };
        let mut first = *first;
        self.fetch_late(&mut first, self.assignments);
        Ok((ty, ExprKind::Builtin(builtin, vec![first])))
    }

    fn operand(&mut self, e: &'a ast::Expr, expected: &Type) -> Result<Box<Expr>> {
        let checked = self.expression(e, Some(expected))?;
        same(expected, &checked.ty, e.node.span)?;
        Ok(checked)
    }

    fn arithmetic(
        &mut self,
        operator: Arithmetic,
        mut left: Box<Expr>,
        right: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let a = numeric(&left)?;
        if operator == Arithmetic::Remainder && a.number != Type::I64 {
            return Err(mismatch("I64", &left.ty, left.node.span));
        }
        let before = self.assignments;
        // `None` and `[]` on the right take their type from the left.
        let same = !matches!(operator, Arithmetic::Multiply | Arithmetic::Divide);
        let (array, optional) = match &right.kind {
            ast::ExprKind::Array { elements, .. } => (true, elements.iter().any(is_none)),
            _ => (false, true),
        };
        let wanted = Numeric {
            number: a.number.clone(),
            dimension: if same {
                a.dimension.clone()
            } else {
                Dimension::none()
            },
            optional,
            shape: if array {
                Shape::Array(None)
            } else {
                Shape::One
            },
        };
        let wanted = (!array || is_undetermined(right)).then(|| wanted.ty());
        let mut right = self.expression(right, wanted.as_ref())?;
        let b = numeric(&right)?;
        let at = right.node.span;
        if b.number != a.number {
            let number = &a.number;
            let is_array = |s: &Shape| matches!(s, Shape::Array(_));
            let expected = match is_array(&a.shape) || is_array(&b.shape) {
                true => format!("{number} or Array<{number}>"),
                false => number.to_string(),
            };
            return Err(mismatch(&expected, &right.ty, at));
        }
        let result = Numeric {
            dimension: domain::combine(operator, &a.dimension, &b.dimension, at)?,
            number: a.number,
            optional: a.optional || b.optional,
            shape: a.shape.combine(operator, &b.shape, at)?,
        };
        result.check_matrix(&left, &right)?;
        self.fetch_late(&mut left, before);
        self.fetch_late(&mut right, self.assignments);
        Ok((result.ty(), ExprKind::Arithmetic(operator, left, right)))
    }

    fn negate(&mut self, operand: &'a ast::Expr) -> Result<(Type, ExprKind)> {
        // The minimum I64 has no positive counterpart, so `-9223372036854775808` is
        // read as one value. Parentheses around the literal widen its span.
        if let ast::ExprKind::Integer(text) = &operand.kind {
            let Span { start, end } = operand.node.span;
            if end - start == text.len() && magnitude(text) == Some(i64::MIN.unsigned_abs()) {
                return Ok((Type::I64, ExprKind::I64(i64::MIN)));
            }
        }
        let mut operand = self.expression(operand, None)?;
        numeric(&operand)?;
        self.fetch_late(&mut operand, self.assignments);
        Ok((operand.ty.clone(), ExprKind::Negate(operand)))
    }

    fn binary(
        &mut self,
        operator: &str,
        mut left: Box<Expr>,
        right: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let logic = match operator {
            "and" => Some(Logic::And),
            "or" => Some(Logic::Or),
            _ => None,
        };
        if let Some(logic) = logic {
            same(&Type::Bool, &left.ty, left.node.span)?;
            let right = self.operand(right, &Type::Bool)?;
            return Ok((Type::Bool, ExprKind::Logic(logic, left, right)));
        }
        let arithmetic = match operator {
            "+" => Some(Arithmetic::Add),
            "-" => Some(Arithmetic::Subtract),
            "*" => Some(Arithmetic::Multiply),
            "/" => Some(Arithmetic::Divide),
            "%" => Some(Arithmetic::Remainder),
            _ => None,
        };
        if let Some(arithmetic) = arithmetic {
            return self.arithmetic(arithmetic, left, right);
        }
        let comparison = match operator {
            "==" => Comparison::Equal,
            "!=" => Comparison::NotEqual,
            "<" => Comparison::Less,
            "<=" => Comparison::LessOrEqual,
            ">" => Comparison::Greater,
            ">=" => Comparison::GreaterOrEqual,
            _ => unreachable!("the parser knows no other operator"),
        };
        let expected = match (comparison, &left.ty) {
            (Comparison::Equal | Comparison::NotEqual, Type::Unit) => Some("a comparable value"),
            (Comparison::Equal | Comparison::NotEqual, _) => None,
            (_, ty) if is_ordered(ty) => None,
            (_, Type::Option(value)) if is_ordered(value) => {
                return Err(type_mismatch(value, &left.ty, left.node.span));
            }
            _ => Some("a number or a date"),
        };
        if let Some(expected) = expected {
            return Err(mismatch(expected, &left.ty, left.node.span));
        }
        let before = self.assignments;
        let mut right = self.operand(right, &left.ty.without_sizes())?;
        self.fetch_late(&mut left, before);
        self.fetch_late(&mut right, self.assignments);
        Ok((Type::Bool, ExprKind::Compare(comparison, left, right)))
    }

    fn if_expression(
        &mut self,
        condition: &'a ast::Expr,
        then_block: &'a ast::Block,
        else_block: &'a ast::Block,
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let condition = self.operand(condition, &Type::Bool)?;
        let then_block = self.block(then_block, wanted)?;
        let ty = result(&then_block).0.clone();
        let else_block = self.block(else_block, Some(&ty.without_sizes()))?;
        let (found, span) = result(&else_block);
        same(&ty, found, span)?;
        let ty = ty.join(found).expect("the types differ at most in sizes");
        Ok((ty, ExprKind::If(condition, then_block, else_block)))
    }
}

fn expr(e: &ast::Expr, ty: Type, kind: ExprKind) -> Box<Expr> {
    let node = e.node;
    Box::new(Expr { node, ty, kind })
}

fn is_none(e: &ast::Expr) -> bool {
    matches!(&e.kind, ast::ExprKind::Name(name) if name.text == "None")
}

/// Whether an expression has no type of its own, such as `[]` or `None`.
fn is_undetermined(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Array { elements, .. } => elements.iter().all(is_undetermined),
        ast::ExprKind::Call(name, _) => matches!(&*name.text, "Ok" | "Err"),
        _ => is_none(e),
    }
}

/// The type of an operand of arithmetic.
#[derive(Clone)]
struct Numeric {
    /// `I64` or `F64`.
    number: Type,
    dimension: Dimension,
    /// Values may be missing.
    optional: bool,
    shape: Shape,
}

impl Numeric {
    fn ty(&self) -> Type {
        let mut ty = self.dimension.apply(self.number.clone());
        if self.optional {
            ty = Type::Option(Arc::new(ty));
        }
        match self.shape {
            Shape::One => ty,
            Shape::Array(length) => Type::Array(Arc::new(ty), length),
            Shape::Matrix(rows, columns) => Type::Matrix(rows, columns),
        }
    }
}

fn numeric(operand: &Expr) -> Result<Numeric> {
    let (shape, element) = match &operand.ty {
        Type::Array(element, length) => (Shape::Array(*length), &**element),
        Type::Matrix(rows, columns) => (Shape::Matrix(*rows, *columns), &Type::F64),
        ty => (Shape::One, ty),
    };
    let (optional, value) = match element {
        Type::Option(value) => (true, &**value),
        ty => (false, ty),
    };
    let (number, dimension) = match value {
        Type::I64 | Type::F64 => (value.clone(), Dimension::none()),
        Type::Quantity(q) => (q.0.clone(), Dimension::Units(q.1.clone())),
        Type::Currency(name) => (Type::F64, Dimension::Currency(name.clone())),
        _ => {
            let expected = "I64, F64, or an array of them";
            let mut d = mismatch(expected, &operand.ty, operand.node.span);
            if *value == Type::Probability {
                d.message += "; 'to_f64' gives the number of a probability";
            }
            return Err(d);
        }
    };
    Ok(Numeric {
        number,
        dimension,
        optional,
        shape,
    })
}

/// Whether `<` and the other orderings apply.
fn is_ordered(ty: &Type) -> bool {
    matches!(
        ty,
        Type::I64
            | Type::F64
            | Type::Quantity(_)
            | Type::Currency(_)
            | Type::Probability
            | Type::Date
    )
}

fn literal(e: &ast::Expr) -> Result<(Type, ExprKind)> {
    Ok(match &e.kind {
        ast::ExprKind::Boolean(value) => (Type::Bool, ExprKind::Bool(*value)),
        ast::ExprKind::Integer(text) => (Type::I64, ExprKind::I64(integer(text, e.node.span)?)),
        ast::ExprKind::Float(text) => (Type::F64, ExprKind::F64(float(text, e.node.span)?)),
        ast::ExprKind::String(text) => (Type::String, ExprKind::String(unescape(text).into())),
        _ => unreachable!("called only for literals"),
    })
}

fn count(span: Span, expected: usize, arguments: &[ast::Expr]) -> Result<()> {
    let found = arguments.len();
    if expected != found {
        let message = format!("Expected {expected} arguments, found {found}");
        return Err(type_error(Code::TypeMismatch, message, span));
    }
    Ok(())
}

/// The value of an integer literal, if it fits 64 bits.
fn magnitude(text: &str) -> Option<u64> {
    text.replace('_', "").parse().ok()
}

fn integer(text: &str, span: Span) -> Result<i64> {
    let value = magnitude(text).and_then(|m| i64::try_from(m).ok());
    value.ok_or_else(|| {
        let message = format!("I64 literal '{}' is out of range", shorten(text));
        type_error(Code::LiteralOutOfRange, message, span)
    })
}

fn float(text: &str, span: Span) -> Result<f64> {
    // The standard library rounds to the nearest value, ties to even.
    let value: Option<f64> = text.replace('_', "").parse().ok();
    value.filter(|v| v.is_finite()).ok_or_else(|| {
        let message = format!("F64 literal '{}' is out of range", shorten(text));
        type_error(Code::LiteralOutOfRange, message, span)
    })
}

/// The value of a string literal that the lexer has accepted.
fn unescape(literal: &str) -> String {
    let mut value = String::with_capacity(literal.len());
    let mut characters = literal[1..literal.len() - 1].chars();
    while let Some(c) = characters.next() {
        value.push(match c {
            '\\' => match characters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some(quoted) => quoted,
                None => unreachable!("the lexer rejects an unfinished escape"),
            },
            c => c,
        });
    }
    value
}
