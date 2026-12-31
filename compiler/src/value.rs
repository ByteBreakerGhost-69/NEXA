//! Run-time values and their two written forms.

use std::sync::Arc;

use crate::array::{Array, Charge, Failure, Memory};
use crate::hir::{RATE_FIELDS, Type};
use crate::matrix::Matrix;
use crate::{json, printable};

/// Version of `schemas/value.schema.json` that [`Value::to_json`] follows.
pub const VALUE_SCHEMA_VERSION: &str = "0.5";

#[derive(Clone, Debug)]
pub enum Value {
    Unit,
    Bool(bool),
    I64(i64),
    F64(f64),
    String(Arc<str>),
    Array(Array),
    Matrix(Box<Matrix>),
    Composite(Arc<Composite>),
}

/// A record, or a case of an enum, `Option`, or `Result`, with its values.
#[derive(Debug)]
pub struct Composite {
    pub(crate) ty: Type,
    pub(crate) case: u32,
    pub(crate) values: Vec<Value>,
    _charge: Charge,
}

impl Composite {
    /// The name of the case, or nothing for a record.
    pub fn case_name(&self) -> Option<&str> {
        Some(self.ty.case_names()?[self.case as usize])
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    /// The name of a record's field.
    fn field(&self, i: usize) -> &str {
        match &self.ty {
            Type::Record(definition) => &definition.cases[0].values[i].1,
            Type::ExchangeRate(_) => RATE_FIELDS[i],
            _ => "",
        }
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Value {
        Value::I64(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Value {
        Value::F64(value)
    }
}

/// Values are equal when all their parts are. NaN equals nothing, not even itself.
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        self.equals(other, &mut u64::MAX.clone()) == Some(true)
    }
}

impl Value {
    /// Creates a record or a case.
    pub(crate) fn composite(
        ty: Type,
        case: u32,
        values: Vec<Value>,
        memory: &Memory,
    ) -> Result<Value, Failure> {
        let charge = memory.composite(values.len())?;
        Ok(Self::charged(ty, case, values, charge))
    }

    pub(crate) fn charged(ty: Type, case: u32, values: Vec<Value>, charge: Charge) -> Value {
        Value::Composite(Arc::new(Composite {
            ty,
            case,
            values,
            _charge: charge,
        }))
    }

    /// The type as far as the value itself shows it. It lacks units and the like.
    pub fn ty(&self) -> Type {
        match self {
            Value::Unit => Type::Unit,
            Value::Bool(_) => Type::Bool,
            Value::I64(_) => Type::I64,
            Value::F64(_) => Type::F64,
            Value::String(_) => Type::String,
            Value::Array(array) => Type::array(array.element_type()),
            Value::Matrix(_) => Type::Matrix(None, None),
            Value::Composite(composite) => composite.ty.clone(),
        }
    }

    /// Compares two values and takes the number of parts it looked at from `budget`.
    /// Gives nothing if the budget is too small: parts can be shared, so a value can
    /// be far larger than the memory it needs.
    pub(crate) fn equals(&self, other: &Value, budget: &mut u64) -> Option<bool> {
        Some(match (self, other) {
            (Value::Unit, Value::Unit) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::I64(a), Value::I64(b)) => a == b,
            (Value::F64(a), Value::F64(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => return a.equals(b, budget),
            (Value::Matrix(a), Value::Matrix(b)) => return a.equals(b, budget),
            (Value::Composite(a), Value::Composite(b)) => {
                if a.case != b.case || a.values.len() != b.values.len() {
                    return Some(false);
                }
                spend(budget, a.values.len())?;
                for (x, y) in a.values.iter().zip(&b.values) {
                    if !x.equals(y, budget)? {
                        return Some(false);
                    }
                }
                true
            }
            _ => false,
        })
    }

    /// Takes the number of parts from `budget`, as [`Self::equals`] does.
    pub(crate) fn measure(&self, budget: &mut u64) -> Option<()> {
        match self {
            Value::Array(array) => {
                spend(budget, array.len())?;
                array.measure(budget)
            }
            Value::Matrix(matrix) => spend(budget, matrix.values.len()),
            Value::Composite(composite) => {
                spend(budget, composite.values.len())?;
                composite.values.iter().try_for_each(|v| v.measure(budget))
            }
            _ => Some(()),
        }
    }

    /// Serializes the value. `ty` is its type in the program, which can say more than
    /// the value itself, such as a unit. I64 and F64 are strings, because JSON numbers
    /// cannot hold every value, such as a large I64, an infinity, or NaN.
    pub fn to_json(&self, ty: &Type) -> String {
        let mut out = String::from("{\"type\":");
        json::string(&mut out, &ty.to_string());
        if !matches!(self, Value::Unit) {
            out.push_str(",\"value\":");
            self.write_json(&mut out, ty);
        }
        out.push('}');
        out
    }

    fn write_json(&self, out: &mut String, ty: &Type) {
        match (self, ty) {
            (Value::Unit, _) => out.push_str("null"),
            (Value::Bool(value), _) => json::push(out, format_args!("{value}")),
            (Value::I64(value), Type::Date) => json::push(out, format_args!("\"{}\"", Day(*value))),
            (Value::I64(value), _) => json::push(out, format_args!("\"{value}\"")),
            (Value::F64(value), _) => json::push(out, format_args!("\"{value:?}\"")),
            (Value::String(value), _) => json::string(out, value),
            (Value::Array(array), _) => {
                let element = element_type(ty);
                json::array(out, array.iter(), |out, e| e.write_json(out, &element));
            }
            (Value::Matrix(matrix), _) => {
                json::push(
                    out,
                    format_args!("{{\"row_count\":{},\"columns\":", matrix.rows),
                );
                let column = Type::array(Type::F64);
                json::array(out, matrix.columns(), |out, c| {
                    Value::Array(c).write_json(out, &column);
                });
                out.push('}');
            }
            (Value::Composite(composite), _) => {
                let types = ty.case_values(composite.case);
                let values = composite.values.iter().zip(&types);
                let Some(names) = ty.case_names() else {
                    out.push('{');
                    for (i, (value, ty)) in values.enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        json::string(out, composite.field(i));
                        out.push(':');
                        value.write_json(out, ty);
                    }
                    return out.push('}');
                };
                out.push_str("{\"case\":");
                json::string(out, names[composite.case as usize]);
                out.push_str(",\"values\":");
                json::array(out, values, |out, (v, ty)| v.write_json(out, ty));
                out.push('}');
            }
        }
    }

    /// The value as people read it, close to how a program would write it. `ty` is as
    /// in [`Self::to_json`]. Shows at most `most` elements of each array.
    pub fn show(&self, ty: &Type, most: usize) -> String {
        let mut out = String::new();
        self.write(&mut out, ty, most);
        out
    }

    fn write(&self, out: &mut String, ty: &Type, most: usize) {
        match (self, ty) {
            (Value::Unit, _) => out.push_str("()"),
            (Value::Bool(value), _) => json::push(out, format_args!("{value}")),
            (Value::I64(value), Type::Date) => json::push(out, format_args!("{}", Day(*value))),
            (Value::I64(value), _) => json::push(out, format_args!("{value}")),
            (Value::F64(value), _) => json::push(out, format_args!("{value:?}")),
            (Value::String(value), _) => {
                json::push(out, format_args!("\"{}\"", printable(value)));
            }
            (Value::Array(array), _) => {
                let element = element_type(ty);
                let length = array.len();
                let shorten = length > most;
                let first = if shorten { most / 2 } else { length };
                out.push('[');
                for (i, value) in array.iter().take(first).enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    value.write(out, &element, most);
                }
                if shorten {
                    out.push_str(", ..., ");
                    let last = array.get(length - 1).expect("longer than `most`");
                    last.write(out, &element, most);
                    return json::push(out, format_args!("] ({length} elements)"));
                }
                out.push(']');
            }
            (Value::Matrix(matrix), _) => {
                out.push_str("Matrix(columns = [");
                let column = Type::array(Type::F64);
                for (j, values) in matrix.columns().enumerate() {
                    if j > 0 {
                        out.push_str(", ");
                    }
                    if j >= most {
                        out.push_str("...");
                        break;
                    }
                    Value::Array(values).write(out, &column, most);
                }
                json::push(
                    out,
                    format_args!("]) ({} x {})", matrix.rows, matrix.columns),
                );
            }
            (Value::Composite(composite), _) => {
                let names = ty.case_names();
                match (ty, &names) {
                    (Type::Enum(definition), Some(names)) => {
                        let case = names[composite.case as usize];
                        json::push(out, format_args!("{}.{case}", definition.name));
                    }
                    (_, Some(names)) => out.push_str(names[composite.case as usize]),
                    (Type::ExchangeRate(_), None) => out.push_str("ExchangeRate"),
                    (ty, None) => json::push(out, format_args!("{ty}")),
                }
                if composite.values.is_empty() {
                    return;
                }
                out.push('(');
                let types = ty.case_values(composite.case);
                for (i, (value, ty)) in composite.values.iter().zip(&types).enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if names.is_none() {
                        json::push(out, format_args!("{} = ", composite.field(i)));
                    }
                    value.write(out, ty, most);
                }
                out.push(')');
            }
        }
        match ty {
            Type::Quantity(quantity) => json::push(out, format_args!(" {}", quantity.1)),
            Type::Currency(name) => json::push(out, format_args!(" {name}")),
            _ => {}
        }
    }
}

fn element_type(array: &Type) -> Type {
    match array {
        Type::Array(element, _) => (**element).clone(),
        other => unreachable!("{other} is not the type of an array"),
    }
}

/// A date as text, such as 2026-12-24.
struct Day(i64);

impl std::fmt::Display for Day {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (year, month, day) = crate::date::civil(self.0);
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

pub(crate) fn spend(budget: &mut u64, parts: usize) -> Option<()> {
    *budget = budget.checked_sub(parts as u64)?;
    Some(())
}
