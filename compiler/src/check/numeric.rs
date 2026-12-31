//! Checks the numeric functions: rounding, conversions, `exp`, `log`, and linear
//! algebra.

use std::sync::Arc;

use super::domain::Dimension;
use super::shapes::{Shape, sized};
use super::{Checker, Numeric, Result, mismatch, numeric, type_error};
use crate::ast;
use crate::diagnostic::Code;
use crate::hir::{Builtin, ExprKind, Type};

impl<'a> Checker<'a> {
    /// Functions of a number that also work on each number of an array.
    pub(super) fn number_function(
        &mut self,
        builtin: Builtin,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let mut value = self.expression(&arguments[0], None)?;
        let before = self.assignments;
        let at = value.node.span;
        if builtin == Builtin::ToF64 && value.ty == Type::Probability {
            return Ok((Type::F64, ExprKind::Tag(value)));
        }
        let a = numeric(&value)?;
        let wanted = match builtin {
            Builtin::ToF64 => Some(Type::I64),
            Builtin::Abs => None,
            _ => Some(Type::F64),
        };
        if let Some(wanted) = wanted
            && a.number != wanted
        {
            return Err(mismatch(&wanted.to_string(), &value.ty, at));
        }
        let plain = matches!(
            builtin,
            Builtin::Sqrt | Builtin::Exp | Builtin::Log | Builtin::Power
        );
        if plain && a.dimension != Dimension::none() {
            let mut d = mismatch("a number without a unit", &value.ty, at);
            d.message += "; divide by the unit first";
            return Err(d);
        }
        let mut operands = Vec::with_capacity(2);
        let number = match builtin {
            Builtin::ToF64 => Type::F64,
            Builtin::ToI64 if matches!(a.shape, Shape::Matrix(..)) => {
                return Err(mismatch("a number or an array", &value.ty, at));
            }
            Builtin::ToI64 if matches!(a.dimension, Dimension::Currency(_)) => {
                let expected = "a number that is not an amount of money";
                return Err(mismatch(expected, &value.ty, at));
            }
            Builtin::ToI64 => Type::I64,
            Builtin::IsNan if a.optional || a.shape != Shape::One => {
                return Err(mismatch("a single F64", &value.ty, at));
            }
            Builtin::Power => {
                let exponent = self.operand(&arguments[1], &Type::F64)?;
                operands.push(*exponent);
                Type::F64
            }
            _ => a.number.clone(),
        };
        self.fetch_late(&mut value, before);
        operands.insert(0, *value);
        let ty = match builtin {
            Builtin::IsNan => Type::Bool,
            _ => Numeric { number, ..a }.ty(),
        };
        Ok((ty, ExprKind::Builtin(builtin, operands)))
    }

    pub(super) fn linear_function(
        &mut self,
        builtin: Builtin,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let (mut matrix, rows, columns) = self.matrix_operand(&arguments[0])?;
        let at = matrix.node.span;
        let before = self.assignments;
        let shape = |message: String, at| Err(type_error(Code::ShapeMismatch, message, at));
        let mut second = None;
        let ty = match builtin {
            Builtin::Transpose => Type::Matrix(columns, rows),
            Builtin::Inverse => {
                if let (Some(r), Some(c)) = (rows, columns)
                    && r != c
                {
                    let message =
                        format!("Only a square matrix has an inverse, not one of size {r} x {c}");
                    return shape(message, at);
                }
                let size = rows.or(columns);
                Type::Option(Arc::new(Type::Matrix(size, size)))
            }
            _ => {
                let y = self.expression(&arguments[1], Some(&Type::array(Type::F64)))?;
                let at = y.node.span;
                match &y.ty {
                    Type::Array(element, length) if **element == Type::F64 => {
                        if let (Some(r), Some(n)) = (rows, *length)
                            && r != n
                        {
                            let message = format!(
                                "The matrix has {r} rows, and the array has the length {n}"
                            );
                            return shape(message, at);
                        }
                    }
                    found => super::require(&Type::array(Type::F64), found, at)?,
                }
                second = Some(y);
                Type::Option(Arc::new(sized(&Type::array(Type::F64), columns)))
            }
        };
        self.fetch_late(&mut matrix, before);
        let mut operands = vec![*matrix];
        if let Some(mut y) = second {
            self.fetch_late(&mut y, self.assignments);
            operands.push(*y);
        }
        Ok((ty, ExprKind::Builtin(builtin, operands)))
    }
}
