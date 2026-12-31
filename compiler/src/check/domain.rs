//! Checks what belongs to units, currencies, exchange rates, dates, and probabilities.

use std::sync::Arc;

use super::types::Label;
use super::{Checker, Result, count, mismatch, require, type_error, type_mismatch};
use crate::ast::{self, Name};
use crate::date;
use crate::diagnostic::{Code, Diagnostic, Span, shorten};
use crate::hir::{Arithmetic, Builtin, Expr, ExprKind, RATE_FIELDS, Type};
use crate::units::Units;

/// What a number measures.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Dimension {
    /// Empty for a plain number.
    Units(Units),
    Currency(Arc<str>),
}

impl Dimension {
    pub fn none() -> Self {
        Dimension::Units(Units::default())
    }

    /// Adds the dimension to `I64` or `F64`.
    pub fn apply(&self, number: Type) -> Type {
        match self {
            Dimension::Units(units) if units.is_empty() => number,
            Dimension::Units(units) => Type::Quantity(Arc::new((number, units.clone()))),
            Dimension::Currency(name) => Type::Currency(name.clone()),
        }
    }

    fn describe(&self) -> String {
        match self {
            Dimension::Units(units) if units.is_empty() => "a plain number".into(),
            Dimension::Units(units) => units.to_string(),
            Dimension::Currency(name) => name.to_string(),
        }
    }
}

pub(super) fn incompatible(a: &Dimension, b: &Dimension, at: Span) -> Box<Diagnostic> {
    let currencies = [a, b].iter().any(|d| matches!(d, Dimension::Currency(_)));
    let (code, what) = match currencies {
        true => (Code::CurrencyMismatch, "currencies"),
        false => (Code::UnitMismatch, "units"),
    };
    let mut message = format!("Incompatible {what}: {} and {}", a.describe(), b.describe());
    if matches!((a, b), (Dimension::Currency(_), Dimension::Currency(_))) {
        message += "; use 'convert' with a dated exchange rate";
    }
    type_error(code, message, at)
}

/// The dimension of `a operator b`, or an error at `at`, the place of `b`.
pub(super) fn combine(
    operator: Arithmetic,
    a: &Dimension,
    b: &Dimension,
    at: Span,
) -> Result<Dimension> {
    let plain = Dimension::none();
    match (operator, a, b) {
        (Arithmetic::Add | Arithmetic::Subtract | Arithmetic::Remainder, a, b) => match a == b {
            true => Ok(a.clone()),
            false => Err(incompatible(a, b, at)),
        },
        (_, Dimension::Units(x), Dimension::Units(y)) => {
            let units = x.combine(y, operator == Arithmetic::Divide);
            let units = units.ok_or_else(|| {
                let message = "The unit of the result has too many factors".to_string();
                type_error(Code::UnitMismatch, message, at)
            })?;
            Ok(Dimension::Units(units))
        }
        (_, Dimension::Currency(_), b) if *b == plain => Ok(a.clone()),
        (Arithmetic::Multiply, a, Dimension::Currency(_)) if *a == plain => Ok(b.clone()),
        (Arithmetic::Divide, a, b) if a == b => Ok(plain),
        _ => {
            let sign = if operator == Arithmetic::Divide {
                "divide"
            } else {
                "multiply"
            };
            let mut d = incompatible(a, b, at);
            d.message = format!("Cannot {sign} {} by {}", a.describe(), b.describe());
            let one = |d: &Dimension| matches!(d, Dimension::Units(u) if !u.is_empty());
            if one(a) || one(b) {
                d.message += "; divide by the unit first to get a plain number";
            }
            Err(d)
        }
    }
}

/// The number that an expression always gives, if it is a literal.
fn literal(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::F64(value) => Some(*value),
        ExprKind::I64(value) => Some(*value as f64),
        ExprKind::Negate(operand) => literal(operand).map(|x| -x),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    /// `Meter(5.0)` or `USD(5.0)`.
    pub(super) fn label(
        &mut self,
        span: Span,
        name: &'a Name,
        label: Label,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        count(span, 1, arguments)?;
        let value = self.expression(&arguments[0], None)?;
        let at = value.node.span;
        let ty = match label {
            Label::Currency => {
                require(&Type::F64, &value.ty, at)?;
                Type::Currency((*name.text).into())
            }
            Label::Unit if matches!(value.ty, Type::I64 | Type::F64) => {
                Dimension::Units(Units::one(&name.text)).apply(value.ty.clone())
            }
            Label::Unit => {
                let mut d = mismatch("I64 or F64", &value.ty, at);
                if matches!(value.ty, Type::Array(..) | Type::Option(_)) {
                    let name = shorten(&name.text);
                    d.message += &format!("; multiply it by {name}(1.0) instead");
                }
                return Err(d);
            }
        };
        Ok((ty, ExprKind::Tag(value)))
    }

    /// `Probability(0.5)`
    pub(super) fn probability(
        &mut self,
        span: Span,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let values = self.arguments(arguments.iter().zip([&Type::F64]))?;
        if let Some(value) = literal(&values[0])
            && !(0.0..=1.0).contains(&value)
        {
            let message = format!("{value:?} is not a probability from 0 to 1");
            return Err(type_error(Code::ValueOutOfRange, message, span));
        }
        let kind = ExprKind::Builtin(Builtin::Probability, values);
        Ok((Type::Probability, kind))
    }

    /// `Date(2026, 12, 24)`
    pub(super) fn date(
        &mut self,
        span: Span,
        arguments: &'a [ast::Expr],
    ) -> Result<(Type, ExprKind)> {
        let values = self.arguments(arguments.iter().zip([&Type::I64; 3]))?;
        let parts: Vec<_> = values
            .iter()
            .filter_map(literal)
            .map(|x| x as i64)
            .collect();
        if let [year, month, day] = parts[..]
            && date::days(year, month, day).is_none()
        {
            let message = format!("There is no date {year}-{month:02}-{day:02}");
            return Err(type_error(Code::ValueOutOfRange, message, span));
        }
        Ok((Type::Date, ExprKind::Builtin(Builtin::Date, values)))
    }

    /// `ExchangeRate(from = USD(1.0), to = IDR(16000.0), date = ..., source = ...)`
    pub(super) fn exchange_rate(
        &mut self,
        e: &'a ast::Expr,
        fields: &'a [(Name, ast::Expr)],
    ) -> Result<(Type, ExprKind)> {
        let span = e.node.span;
        super::types::distinct(fields.iter().map(|f| &f.0))?;
        let (mut values, mut positions) = (Vec::new(), Vec::new());
        let mut currencies: [Option<Arc<str>>; 2] = [None, None];
        for (name, value) in fields {
            let Some(position) = RATE_FIELDS.iter().position(|f| *f == name.text) else {
                return Err(super::unknown("field of ExchangeRate", name));
            };
            let value = self.expression(value, None)?;
            let at = value.node.span;
            match (position, &value.ty) {
                (0 | 1, Type::Currency(name)) => currencies[position] = Some(name.clone()),
                (0 | 1, found) => return Err(mismatch("an amount of a currency", found, at)),
                (2, found) => require(&Type::Date, found, at)?,
                (_, found) => require(&Type::String, found, at)?,
            }
            positions.push(position as u32);
            values.push(*value);
        }
        if let Some(missing) = (0..4).find(|i| !positions.contains(i)) {
            let missing = RATE_FIELDS[missing as usize];
            let message = format!(
                "The field '{missing}' has no value; a rate needs both amounts, a date, and a source"
            );
            return Err(type_error(Code::CurrencyMismatch, message, span));
        }
        let [Some(from), Some(to)] = currencies else {
            unreachable!("both fields have a value")
        };
        if from == to {
            let message = format!("A rate needs two different currencies, not {from} twice");
            return Err(type_error(Code::CurrencyMismatch, message, span));
        }
        let ty = Type::ExchangeRate(Arc::new((from, to)));
        let kind = ExprKind::Construct {
            case: 0,
            positions,
            values,
        };
        let rate = *super::expr(e, ty.clone(), kind);
        Ok((ty, ExprKind::Builtin(Builtin::ExchangeRate, vec![rate])))
    }

    /// `convert(amount, rate)`
    pub(super) fn convert(&mut self, arguments: &'a [ast::Expr]) -> Result<(Type, ExprKind)> {
        let mut amount = self.expression(&arguments[0], None)?;
        let before = self.assignments;
        let numeric = super::numeric(&amount)?;
        let Dimension::Currency(from) = &numeric.dimension else {
            let expected = "an amount of a currency";
            return Err(mismatch(expected, &amount.ty, amount.node.span));
        };
        let mut rate = self.expression(&arguments[1], None)?;
        let Type::ExchangeRate(pair) = &rate.ty else {
            return Err(mismatch("an exchange rate", &rate.ty, rate.node.span));
        };
        if pair.0 != *from {
            let message = format!(
                "Incompatible currencies: the rate converts {} to {}, not {from}",
                pair.0, pair.1
            );
            return Err(type_error(Code::CurrencyMismatch, message, rate.node.span));
        }
        let ty = super::Numeric {
            dimension: Dimension::Currency(pair.1.clone()),
            ..numeric
        }
        .ty();
        self.fetch_late(&mut amount, before);
        self.fetch_late(&mut rate, self.assignments);
        Ok((
            ty,
            ExprKind::Builtin(Builtin::Convert, vec![*amount, *rate]),
        ))
    }

    /// `to_f64(value)`
    pub(super) fn plain_number(&mut self, argument: &'a ast::Expr) -> Result<(Type, ExprKind)> {
        let value = self.expression(argument, None)?;
        let ty = match &value.ty {
            Type::I64 => Type::F64,
            Type::Probability => return Ok((Type::F64, ExprKind::Tag(value))),
            Type::Quantity(q) if q.0 == Type::I64 => {
                Type::Quantity(Arc::new((Type::F64, q.1.clone())))
            }
            Type::Option(inner) if **inner == Type::I64 => {
                return Err(type_mismatch(inner, &value.ty, value.node.span));
            }
            found => return Err(mismatch("I64 or a Probability", found, value.node.span)),
        };
        Ok((ty, ExprKind::Builtin(Builtin::ToF64, vec![*value])))
    }
}
