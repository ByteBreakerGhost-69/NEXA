use std::collections::HashMap;

use crate::ast::{Block, Expr, ExprKind, Function, Module, Name, Statement, Type};
use crate::{Error, Result, Span, error};

pub fn check(module: &Module) -> Result<()> {
    if module.has_imports {
        return Err(Error::OutsidePrototype("import resolution"));
    }
    let mut functions = HashMap::new();
    for function in &module.functions {
        if functions.insert(function.name.text, function).is_some() {
            return duplicate(&function.name);
        }
    }
    for function in &module.functions {
        let mut checker = Checker {
            functions: &functions,
            return_type: function.return_type,
            scopes: vec![HashMap::new()],
        };
        for (name, parameter_type) in &function.parameters {
            checker.bind(name, *parameter_type)?;
        }
        let (found, span) = checker.block(&function.body)?;
        expect(function.return_type, found, span)?;
    }
    Ok(())
}

fn duplicate<T>(name: &Name) -> Result<T> {
    let message = format!("'{}' is already declared", name.text);
    error("NEXA-DECL-0001", message, name.span)
}

fn unknown<T>(name: &str, span: Span) -> Result<T> {
    error("NEXA-NAME-0001", format!("Unknown name '{name}'"), span)
}

fn mismatch<T>(expected: &str, found: Type, span: Span) -> Result<T> {
    let message = format!("Expected {expected}, found {found:?}");
    error("NEXA-TYPE-0001", message, span)
}

/// Checks a value flowing into a place that requires a type.
fn expect(expected: Type, found: Type, span: Span) -> Result<()> {
    match (expected, found) {
        _ if expected == found => Ok(()),
        (Type::I64, Type::F64) => error(
            "NEXA-TYPE-0002",
            "Implicit conversion from F64 to I64 loses precision",
            span,
        ),
        _ => mismatch(&format!("{expected:?}"), found, span),
    }
}

struct Checker<'m, 'a> {
    functions: &'m HashMap<&'a str, &'m Function<'a>>,
    return_type: Type,
    scopes: Vec<HashMap<&'a str, Type>>,
}

impl<'a> Checker<'_, 'a> {
    fn bind(&mut self, name: &Name<'a>, bound: Type) -> Result<()> {
        let scope = self.scopes.last_mut().expect("a scope is always open");
        if scope.insert(name.text, bound).is_some() {
            return duplicate(name);
        }
        Ok(())
    }

    /// Returns the block's type and the span that produced it.
    fn block(&mut self, block: &Block<'a>) -> Result<(Type, Span)> {
        self.scopes.push(HashMap::new());
        for statement in &block.statements {
            self.statement(statement)?;
        }
        let result = match &block.tail {
            Some(tail) => (self.expression(tail)?, tail.span),
            None => (Type::Unit, block.close),
        };
        self.scopes.pop();
        Ok(result)
    }

    fn statement(&mut self, statement: &Statement<'a>) -> Result<()> {
        match statement {
            Statement::Let {
                name,
                annotation,
                value,
            } => {
                let found = self.expression(value)?;
                if let Some(expected) = annotation {
                    expect(*expected, found, value.span)?;
                }
                self.bind(name, found)
            }
            Statement::Return { keyword, value } => {
                let (found, span) = match value {
                    Some(value) => (self.expression(value)?, value.span),
                    None => (Type::Unit, *keyword),
                };
                expect(self.return_type, found, span)
            }
            Statement::For {
                variable,
                start,
                end,
                body,
            } => {
                for bound in [start, end] {
                    expect(Type::I64, self.expression(bound)?, bound.span)?;
                }
                self.scopes.push(HashMap::new());
                self.bind(variable, Type::I64)?;
                let (found, span) = self.block(body)?;
                self.scopes.pop();
                expect(Type::Unit, found, span)
            }
            Statement::Expr(value) => self.expression(value).map(drop),
        }
    }

    fn expression(&mut self, expr: &Expr<'a>) -> Result<Type> {
        match &expr.kind {
            ExprKind::Integer(_) => Ok(Type::I64),
            ExprKind::Float(_) => Ok(Type::F64),
            ExprKind::Bool(_) => Ok(Type::Bool),
            ExprKind::String(_) => Ok(Type::String),
            ExprKind::Name(name) => match self.scopes.iter().rev().find_map(|s| s.get(name)) {
                Some(found) => Ok(*found),
                None => unknown(name, expr.span),
            },
            ExprKind::Call(name, arguments) => self.call(expr.span, name, arguments),
            ExprKind::Unary("not", operand) => {
                expect(Type::Bool, self.expression(operand)?, operand.span)?;
                Ok(Type::Bool)
            }
            ExprKind::Unary(_, operand) => self.number(operand),
            ExprKind::Binary(operator, left, right) => self.binary(operator, left, right),
            ExprKind::If(condition, then_block, else_block) => {
                expect(Type::Bool, self.expression(condition)?, condition.span)?;
                let (expected, _) = self.block(then_block)?;
                let (found, span) = self.block(else_block)?;
                expect(expected, found, span)?;
                Ok(expected)
            }
        }
    }

    fn call(&mut self, span: Span, name: &Name<'a>, arguments: &[Expr<'a>]) -> Result<Type> {
        let Some(function) = self.functions.get(name.text).copied() else {
            return unknown(name.text, name.span);
        };
        let (expected, found) = (function.parameters.len(), arguments.len());
        if expected != found {
            let message = format!("Expected {expected} arguments, found {found}");
            return error("NEXA-TYPE-0001", message, span);
        }
        for (argument, (_, expected)) in arguments.iter().zip(&function.parameters) {
            expect(*expected, self.expression(argument)?, argument.span)?;
        }
        Ok(function.return_type)
    }

    fn number(&mut self, expr: &Expr<'a>) -> Result<Type> {
        match self.expression(expr)? {
            found @ (Type::I64 | Type::F64) => Ok(found),
            found => mismatch("a number", found, expr.span),
        }
    }

    fn binary(&mut self, operator: &str, left: &Expr<'a>, right: &Expr<'a>) -> Result<Type> {
        if matches!(operator, "and" | "or") {
            for side in [left, right] {
                expect(Type::Bool, self.expression(side)?, side.span)?;
            }
            return Ok(Type::Bool);
        }
        let expected = match operator {
            "==" | "!=" => self.expression(left)?,
            _ => self.number(left)?,
        };
        let found = self.expression(right)?;
        if found != expected {
            return mismatch(&format!("{expected:?}"), found, right.span);
        }
        match operator {
            "%" if found == Type::F64 => Err(Error::OutsidePrototype("'%' on F64 (ADR-004)")),
            "+" | "-" | "*" | "/" | "%" => Ok(found),
            _ => Ok(Type::Bool),
        }
    }
}
