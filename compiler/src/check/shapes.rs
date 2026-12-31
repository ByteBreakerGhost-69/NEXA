//! Checks the sizes of arrays and matrices (TYPE-005).

use super::{Checker, Numeric, Result, mismatch, type_error};
use crate::ast::{self, Name};
use crate::diagnostic::{Code, Span};
use crate::hir::{Arithmetic, Builtin, Expr, ExprKind, Type};

/// The shape of an operand of arithmetic, with the sizes that are known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shape {
    One,
    Array(Option<u64>),
    Matrix(Option<u64>, Option<u64>),
}

impl Shape {
    /// The shape of `self operator other`. `at` is the place of `other`.
    pub fn combine(self, operator: Arithmetic, other: &Shape, at: Span) -> Result<Shape> {
        let agree = |a: Option<u64>, b: Option<u64>, what: &str| match (a, b) {
            (Some(a), Some(b)) if a != b => {
                let message = format!("The {what} differ: {a} and {b}");
                Err(type_error(Code::ShapeMismatch, message, at))
            }
            // The program checks an unknown size, so the other one is right.
            _ => Ok(a.or(b)),
        };
        match (self, *other) {
            (shape, Shape::One) | (Shape::One, shape) => Ok(shape),
            (Shape::Array(a), Shape::Array(b)) => {
                Ok(Shape::Array(agree(a, b, "lengths of the arrays")?))
            }
            (Shape::Matrix(a, b), Shape::Matrix(c, d)) => {
                if !matches!(operator, Arithmetic::Add | Arithmetic::Subtract) {
                    let message = "Between two matrices only '+' and '-' are defined; the \
                                   matrix product is 'multiply(a, b)'";
                    return Err(type_error(Code::TypeMismatch, message.to_string(), at));
                }
                let rows = agree(a, c, "numbers of rows")?;
                Ok(Shape::Matrix(rows, agree(b, d, "numbers of columns")?))
            }
            _ => {
                let message = "A matrix and an array have no common elements; use 'column' or \
                               'multiply'";
                Err(type_error(Code::TypeMismatch, message.to_string(), at))
            }
        }
    }
}

/// An array type with another length.
pub(super) fn sized(array: &Type, length: Option<u64>) -> Type {
    match array {
        Type::Array(element, _) => Type::Array(element.clone(), length),
        other => other.clone(),
    }
}

impl Numeric {
    /// Rejects units and missing values in the result of arithmetic with a matrix.
    pub fn check_matrix(&self, left: &Expr, right: &Expr) -> Result<()> {
        let plain = self.dimension == super::Dimension::none() && !self.optional;
        if !matches!(self.shape, Shape::Matrix(..)) || plain {
            return Ok(());
        }
        let operand = match &left.ty {
            Type::Matrix(..) => right,
            _ => left,
        };
        let expected = "a plain F64 beside a matrix";
        Err(mismatch(expected, &operand.ty, operand.node.span))
    }
}

impl<'a> Checker<'a> {
    pub(super) fn matrix_operand(
        &mut self,
        e: &'a ast::Expr,
    ) -> Result<(Box<Expr>, Option<u64>, Option<u64>)> {
        let matrix = self.expression(e, None)?;
        let Type::Matrix(rows, columns) = matrix.ty else {
            return Err(mismatch("a matrix", &matrix.ty, e.node.span));
        };
        Ok((matrix, rows, columns))
    }

    /// `Matrix(columns = [...])`
    pub(super) fn matrix(&mut self, fields: &'a [(Name, ast::Expr)]) -> Result<(Type, ExprKind)> {
        super::types::distinct(fields.iter().map(|f| &f.0))?;
        if let Some((name, _)) = fields.iter().find(|f| f.0.text != "columns") {
            return Err(super::unknown("field of Matrix", name));
        }
        let wanted = Type::array(Type::array(Type::F64));
        let mut columns = self.expression(&fields[0].1, Some(&wanted))?;
        if let ExprKind::Array(all) = &columns.kind {
            // The type of the literal forgets lengths that differ, so they are
            // compared here.
            let mut known = None;
            for column in all {
                if let Type::Array(_, Some(length)) = column.ty {
                    let first = *known.get_or_insert(length);
                    if first != length {
                        let message =
                            format!("The columns have different lengths, {first} and {length}");
                        let at = column.node.span;
                        return Err(type_error(Code::ShapeMismatch, message, at));
                    }
                }
            }
            let ty = Type::Matrix(known, Some(all.len() as u64));
            super::require(&wanted, &columns.ty.without_sizes(), columns.node.span)?;
            return Ok((ty, ExprKind::Builtin(Builtin::Matrix, vec![*columns])));
        }
        columns = super::coerce(&wanted, columns)?;
        let count = match &columns.ty {
            Type::Array(_, count) => *count,
            _ => None,
        };
        let rows = match &columns.ty {
            Type::Array(column, _) => match &**column {
                Type::Array(_, rows) => *rows,
                _ => None,
            },
            _ => None,
        };
        self.fetch_late(&mut columns, self.assignments);
        Ok((
            Type::Matrix(rows, count),
            ExprKind::Builtin(Builtin::Matrix, vec![*columns]),
        ))
    }

    /// `matrix[row, column]`
    pub(super) fn cell(
        &mut self,
        matrix: &'a ast::Expr,
        row: &'a ast::Expr,
        column: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let (mut matrix, ..) = self.matrix_operand(matrix)?;
        let before = self.assignments;
        let row = self.operand(row, &Type::I64)?;
        let column = self.operand(column, &Type::I64)?;
        self.fetch_late(&mut matrix, before);
        Ok((Type::F64, ExprKind::Cell(matrix, row, column)))
    }

    pub(super) fn matrix_function(
        &mut self,
        builtin: Builtin,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let (mut first, rows, inner) = self.matrix_operand(&arguments[0])?;
        let before = self.assignments;
        let (ty, second) = match builtin {
            Builtin::Column => {
                let column = self.operand(&arguments[1], &Type::I64)?;
                (sized(&Type::array(Type::F64), rows), Some(column))
            }
            Builtin::Multiply => {
                let second = self.expression(&arguments[1], None)?;
                let (other, columns) = match &second.ty {
                    Type::Matrix(rows, columns) => (*rows, Some(*columns)),
                    // An array stands for a matrix with one column.
                    Type::Array(element, length) if **element == Type::F64 => (*length, None),
                    found => {
                        let expected = "a matrix or an array of F64";
                        return Err(mismatch(expected, found, second.node.span));
                    }
                };
                if let (Some(a), Some(b)) = (inner, other)
                    && a != b
                {
                    let message = format!(
                        "Cannot multiply: the first matrix has {a} columns, the second {b} rows"
                    );
                    let at = second.node.span;
                    return Err(type_error(Code::ShapeMismatch, message, at));
                }
                let ty = match columns {
                    Some(columns) => Type::Matrix(rows, columns),
                    None => sized(&Type::array(Type::F64), rows),
                };
                (ty, Some(second))
            }
            _ => (Type::I64, None),
        };
        self.fetch_late(&mut first, before);
        let mut operands = vec![*first];
        if let Some(mut second) = second {
            self.fetch_late(&mut second, self.assignments);
            operands.push(*second);
        }
        Ok((ty, ExprKind::Builtin(builtin, operands)))
    }
}
