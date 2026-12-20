//! Name resolution and type checking (PRD 04 section 4.1). Turns a syntax tree into
//! typed HIR, or reports one error.

use std::collections::HashMap;

use crate::ast::{self, Item, Module, Name, Type};
use crate::diagnostic::{Code, Diagnostic, Span, Stage, shorten};
use crate::hir::{
    Arithmetic, Block, Comparison, Expr, ExprKind, Function, FunctionId, Local, LocalId, Logic,
    Program, Statement, StatementKind,
};

type Result<T> = std::result::Result<T, Box<Diagnostic>>;

/// Checks a module returned by [`crate::parse`], which has already rejected
/// duplicate functions.
pub fn check(module: &Module) -> Result<Program> {
    let mut declared = Vec::new();
    for item in &module.items {
        match item {
            Item::Function(function) => declared.push(function),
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
    let functions = declared.iter().map(|f| function(f, &declared, &names));
    let functions = functions.collect::<Result<_>>()?;
    let path: Vec<_> = module.path.iter().map(|n| &*n.text).collect();
    Ok(Program {
        module: path.join("."),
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

fn mismatch(expected: &str, found: Type, span: Span) -> Box<Diagnostic> {
    let message = format!("Expected {expected}, found {}", found.as_str());
    type_error(Code::TypeMismatch, message, span)
}

/// Checks a value for a place that requires a type.
fn require(expected: Type, found: Type, span: Span) -> Result<()> {
    if (expected, found) == (Type::I64, Type::F64) {
        let message = "Expected I64, found F64; there is no implicit conversion".to_string();
        return Err(type_error(Code::LossyConversion, message, span));
    }
    same(expected, found, span)
}

fn same(expected: Type, found: Type, span: Span) -> Result<()> {
    if expected != found {
        return Err(mismatch(expected.as_str(), found, span));
    }
    Ok(())
}

fn function<'a>(
    f: &'a ast::Function,
    declared: &'a [&'a ast::Function],
    names: &'a HashMap<&'a str, FunctionId>,
) -> Result<Function> {
    let mut checker = Checker {
        declared,
        names,
        return_type: f.return_type.kind,
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
    };
    for p in &f.parameters {
        checker.declare(&p.name, p.type_name.kind)?;
    }
    // Parameters and the body's own names share one scope.
    let body = checker.block_contents(&f.body)?;
    let (found, span) = result(&body);
    require(f.return_type.kind, found, span)?;
    Ok(Function {
        node: f.node,
        name: f.name.text.to_string(),
        name_span: f.name.span,
        parameter_count: f.parameters.len(),
        locals: checker.locals,
        return_type: f.return_type.kind,
        body,
    })
}

/// A block's type, and the place to report when that type is wrong.
fn result(block: &Block) -> (Type, Span) {
    let end = block.node.span.end;
    match &block.tail {
        Some(tail) => (tail.ty, tail.node.span),
        None => (
            Type::Unit,
            Span {
                start: end - 1,
                end,
            },
        ),
    }
}

struct Checker<'a> {
    declared: &'a [&'a ast::Function<'a>],
    names: &'a HashMap<&'a str, FunctionId>,
    return_type: Type,
    locals: Vec<Local>,
    /// Innermost scope last.
    scopes: Vec<HashMap<&'a str, LocalId>>,
}

impl<'a> Checker<'a> {
    fn declare(&mut self, name: &'a Name, ty: Type) -> Result<LocalId> {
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
        });
        Ok(id)
    }

    fn block(&mut self, block: &'a ast::Block) -> Result<Box<Block>> {
        self.scopes.push(HashMap::new());
        let checked = self.block_contents(block)?;
        self.scopes.pop();
        Ok(Box::new(checked))
    }

    fn block_contents(&mut self, block: &'a ast::Block) -> Result<Block> {
        let mut statements = Vec::with_capacity(block.statements.len());
        for s in &block.statements {
            let kind = self.statement(s)?;
            statements.push(Statement { node: s.node, kind });
        }
        let tail = match &block.tail {
            Some(tail) => Some(self.expression(tail)?),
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
                name,
                annotation,
                value,
            } => {
                let value = self.expression(value)?;
                if let Some(annotation) = annotation {
                    require(annotation.kind, value.ty, value.node.span)?;
                }
                // Declared last, so the value cannot refer to the new name.
                let local = self.declare(name, value.ty)?;
                Ok(StatementKind::Let(local, value))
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
            ast::StatementKind::Expression(value) => {
                Ok(StatementKind::Expression(self.expression(value)?))
            }
        }
    }

    fn return_statement(
        &mut self,
        span: Span,
        value: Option<&'a ast::Expr>,
    ) -> Result<StatementKind> {
        let value = match value {
            Some(value) => Some(self.expression(value)?),
            None => None,
        };
        let (found, span) = match &value {
            Some(value) => (value.ty, value.node.span),
            None => (Type::Unit, span),
        };
        require(self.return_type, found, span)?;
        Ok(StatementKind::Return(value))
    }

    fn for_statement(
        &mut self,
        variable: &'a Name,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        body: &'a ast::Block,
    ) -> Result<StatementKind> {
        let start = self.expression(start)?;
        require(Type::I64, start.ty, start.node.span)?;
        let end = self.expression(end)?;
        require(Type::I64, end.ty, end.node.span)?;
        self.scopes.push(HashMap::new());
        let variable = self.declare(variable, Type::I64)?;
        let body = self.block(body)?;
        self.scopes.pop();
        let (found, span) = result(&body);
        same(Type::Unit, found, span)?;
        Ok(StatementKind::For {
            variable,
            start,
            end,
            body,
        })
    }

    fn expression(&mut self, e: &'a ast::Expr) -> Result<Box<Expr>> {
        let (ty, kind) = match &e.kind {
            ast::ExprKind::Boolean(value) => (Type::Bool, ExprKind::Bool(*value)),
            ast::ExprKind::Integer(text) => {
                let value = integer(text, e.node.span)?;
                (Type::I64, ExprKind::I64(value))
            }
            ast::ExprKind::Float(text) => {
                let value = float(text, e.node.span)?;
                (Type::F64, ExprKind::F64(value))
            }
            ast::ExprKind::String(text) => (Type::String, ExprKind::String(unescape(text))),
            ast::ExprKind::Name(name) => self.variable(name)?,
            ast::ExprKind::Call(name, arguments) => self.call(e.node.span, name, arguments)?,
            ast::ExprKind::Unary("not", operand) => {
                let operand = self.operand(operand, Type::Bool)?;
                (Type::Bool, ExprKind::Not(operand))
            }
            ast::ExprKind::Unary(_, operand) => self.negate(operand)?,
            ast::ExprKind::Binary(operator, left, right) => self.binary(operator, left, right)?,
            ast::ExprKind::If(condition, then_block, else_block) => {
                self.if_expression(condition, then_block, else_block)?
            }
        };
        Ok(Box::new(Expr {
            node: e.node,
            ty,
            kind,
        }))
    }

    fn variable(&mut self, name: &'a Name) -> Result<(Type, ExprKind)> {
        let mut scopes = self.scopes.iter().rev();
        let Some(id) = scopes.find_map(|s| s.get(&*name.text)).copied() else {
            return Err(unknown("variable", name));
        };
        Ok((self.locals[id.0 as usize].ty, ExprKind::Local(id)))
    }

    fn call(
        &mut self,
        span: Span,
        name: &'a Name,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let Some(id) = self.names.get(&*name.text).copied() else {
            return Err(unknown("function", name));
        };
        let callee = self.declared[id.0 as usize];
        let (expected, found) = (callee.parameters.len(), arguments.len());
        if expected != found {
            let message = format!("Expected {expected} arguments, found {found}");
            let mut d = type_error(Code::TypeMismatch, message, span);
            d.related.push((callee.name.span, "Function declaration"));
            return Err(d);
        }
        let mut checked = Vec::with_capacity(found);
        for (argument, parameter) in arguments.iter().zip(&callee.parameters) {
            let argument = self.expression(argument)?;
            require(parameter.type_name.kind, argument.ty, argument.node.span)?;
            checked.push(*argument);
        }
        Ok((callee.return_type.kind, ExprKind::Call(id, checked)))
    }

    fn operand(&mut self, e: &'a ast::Expr, expected: Type) -> Result<Box<Expr>> {
        let checked = self.expression(e)?;
        same(expected, checked.ty, e.node.span)?;
        Ok(checked)
    }

    fn number(&mut self, e: &'a ast::Expr) -> Result<Box<Expr>> {
        let checked = self.expression(e)?;
        if !matches!(checked.ty, Type::I64 | Type::F64) {
            return Err(mismatch("I64 or F64", checked.ty, e.node.span));
        }
        Ok(checked)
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
        let operand = self.number(operand)?;
        Ok((operand.ty, ExprKind::Negate(operand)))
    }

    fn binary(
        &mut self,
        operator: &str,
        left: &'a ast::Expr,
        right: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let logic = match operator {
            "and" => Some(Logic::And),
            "or" => Some(Logic::Or),
            _ => None,
        };
        if let Some(logic) = logic {
            let left = self.operand(left, Type::Bool)?;
            let right = self.operand(right, Type::Bool)?;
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
            let left = match arithmetic {
                Arithmetic::Remainder => self.operand(left, Type::I64)?,
                _ => self.number(left)?,
            };
            let right = self.operand(right, left.ty)?;
            return Ok((left.ty, ExprKind::Arithmetic(arithmetic, left, right)));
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
        let left = match comparison {
            Comparison::Equal | Comparison::NotEqual => {
                let checked = self.expression(left)?;
                if checked.ty == Type::Unit {
                    return Err(mismatch("a comparable value", Type::Unit, left.node.span));
                }
                checked
            }
            _ => self.number(left)?,
        };
        let right = self.operand(right, left.ty)?;
        Ok((Type::Bool, ExprKind::Compare(comparison, left, right)))
    }

    fn if_expression(
        &mut self,
        condition: &'a ast::Expr,
        then_block: &'a ast::Block,
        else_block: &'a ast::Block,
    ) -> Result<(Type, ExprKind)> {
        let condition = self.operand(condition, Type::Bool)?;
        let then_block = self.block(then_block)?;
        let else_block = self.block(else_block)?;
        let (ty, _) = result(&then_block);
        let (found, span) = result(&else_block);
        same(ty, found, span)?;
        Ok((ty, ExprKind::If(condition, then_block, else_block)))
    }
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
