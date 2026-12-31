//! Run-time values and their two written forms.

use std::sync::Arc;

use crate::array::{Array, Charge, Failure, Memory};
use crate::hir::Type;
use crate::{json, printable};

/// Version of `schemas/value.schema.json` that [`Value::to_json`] follows.
pub const VALUE_SCHEMA_VERSION: &str = "0.3";

#[derive(Clone, Debug)]
pub enum Value {
    Unit,
    Bool(bool),
    I64(i64),
    F64(f64),
    String(Arc<str>),
    Array(Array),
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
            _ => "",
        }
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

    pub fn ty(&self) -> Type {
        match self {
            Value::Unit => Type::Unit,
            Value::Bool(_) => Type::Bool,
            Value::I64(_) => Type::I64,
            Value::F64(_) => Type::F64,
            Value::String(_) => Type::String,
            Value::Array(array) => Type::Array(Arc::new(array.element_type())),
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
            Value::Composite(composite) => {
                spend(budget, composite.values.len())?;
                composite.values.iter().try_for_each(|v| v.measure(budget))
            }
            _ => Some(()),
        }
    }

    /// Serializes the value. I64 and F64 are strings, because JSON numbers cannot
    /// hold every value, such as a large I64, an infinity, or NaN.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"type\":");
        json::string(&mut out, &self.ty().to_string());
        if !matches!(self, Value::Unit) {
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
            Value::Array(array) => json::array(out, array.iter(), |out, e| e.write_json(out)),
            Value::Composite(composite) => {
                let Some(case) = composite.case_name() else {
                    out.push('{');
                    for (i, value) in composite.values.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        json::string(out, composite.field(i));
                        out.push(':');
                        value.write_json(out);
                    }
                    return out.push('}');
                };
                out.push_str("{\"case\":");
                json::string(out, case);
                out.push_str(",\"values\":");
                json::array(out, &composite.values, |out, v| v.write_json(out));
                out.push('}');
            }
        }
    }

    /// The value as people read it, close to how a program would write it. Shows at
    /// most `most` elements of each array.
    pub fn show(&self, most: usize) -> String {
        let mut out = String::new();
        self.write(&mut out, most);
        out
    }

    fn write(&self, out: &mut String, most: usize) {
        match self {
            Value::Unit => out.push_str("()"),
            Value::Bool(value) => json::push(out, format_args!("{value}")),
            Value::I64(value) => json::push(out, format_args!("{value}")),
            Value::F64(value) => json::push(out, format_args!("{value:?}")),
            Value::String(value) => json::push(out, format_args!("\"{}\"", printable(value))),
            Value::Array(array) => {
                let length = array.len();
                let shorten = length > most;
                let first = if shorten { most / 2 } else { length };
                out.push('[');
                for (i, element) in array.iter().take(first).enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    element.write(out, most);
                }
                if shorten {
                    out.push_str(", ..., ");
                    let last = array.get(length - 1).expect("longer than `most`");
                    last.write(out, most);
                    return json::push(out, format_args!("] ({length} elements)"));
                }
                out.push(']');
            }
            Value::Composite(composite) => {
                match (&composite.ty, composite.case_name()) {
                    (Type::Enum(definition), Some(case)) => {
                        json::push(out, format_args!("{}.{case}", definition.name));
                    }
                    (_, Some(case)) => out.push_str(case),
                    (ty, None) => json::push(out, format_args!("{ty}")),
                }
                if composite.values.is_empty() {
                    return;
                }
                out.push('(');
                for (i, value) in composite.values.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if composite.case_name().is_none() {
                        json::push(out, format_args!("{} = ", composite.field(i)));
                    }
                    value.write(out, most);
                }
                out.push(')');
            }
        }
    }
}

pub(crate) fn spend(budget: &mut u64, parts: usize) -> Option<()> {
    *budget = budget.checked_sub(parts as u64)?;
    Some(())
}
