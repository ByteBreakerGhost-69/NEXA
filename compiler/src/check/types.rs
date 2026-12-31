//! Turns written types into [`Type`] and resolves the records and enums of a module.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Result, resolution, type_error, unknown};
use crate::ast::{Item, Module, Name, TypeArgument, TypeName};
use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Span, Stage, shorten};
use crate::hir::{Case, Definition, Type};
use crate::units::Units;

/// The most values that one value of a record or enum may contain, and the most
/// cases of an enum. Definitions can use each other, so a short program could
/// otherwise describe a value too large to compare or print.
const MAX_TYPE_SIZE: u64 = 10_000;
/// How deep definitions may use each other.
const MAX_TYPE_DEPTH: usize = 64;

/// Types of the language that a module cannot define again.
const STANDARD: [&str; 9] = [
    "Matrix",
    "Array",
    "Option",
    "Result",
    "Quantity",
    "Currency",
    "Probability",
    "Date",
    "ExchangeRate",
];

/// What a name declared with `unit` or `currency` stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Label {
    Unit,
    Currency,
}

pub(super) struct Types<'a> {
    defined: HashMap<&'a str, Type>,
    labels: HashMap<&'a str, Label>,
}

impl<'a> Types<'a> {
    pub fn new(module: &'a Module) -> Result<Self> {
        let named = module.items.iter().filter_map(|i| match i {
            Item::Record(r) => Some((&*r.name.text, i)),
            Item::Enum(e) => Some((&*e.name.text, i)),
            Item::Import(_) | Item::Function(_) | Item::Labels(_) => None,
        });
        let mut labels = HashMap::new();
        for item in &module.items {
            if let Item::Labels(l) = item {
                let label = if l.currency {
                    Label::Currency
                } else {
                    Label::Unit
                };
                for name in &l.names {
                    not_standard(name)?;
                    labels.insert(&*name.text, label);
                }
            }
        }
        let mut builder = Builder {
            labels: &labels,
            items: named.collect(),
            defined: HashMap::new(),
            open: Vec::new(),
        };
        for item in &module.items {
            if let Item::Record(crate::ast::Record { name, .. })
            | Item::Enum(crate::ast::Enum { name, .. }) = item
            {
                not_standard(name)?;
                builder.named(name)?;
            }
        }
        let defined = builder.defined;
        Ok(Types { defined, labels })
    }

    pub fn get(&self, name: &str) -> Option<&Type> {
        self.defined.get(name)
    }

    pub fn label(&self, name: &str) -> Option<Label> {
        self.labels.get(name).copied()
    }

    pub fn resolve(&self, t: &TypeName) -> Result<Type> {
        let mut named = |name: &Name| {
            let defined = self.get(&name.text).cloned();
            defined.ok_or_else(|| unknown("type", name))
        };
        resolve(t, &self.labels, &mut named)
    }

    pub fn in_source_order(&self, module: &Module) -> Vec<Type> {
        let names = module.items.iter().filter_map(|i| match i {
            Item::Record(r) => Some(&*r.name.text),
            Item::Enum(e) => Some(&*e.name.text),
            Item::Import(_) | Item::Function(_) | Item::Labels(_) => None,
        });
        names.map(|n| self.defined[n].clone()).collect()
    }
}

fn not_standard(name: &Name) -> Result<()> {
    if STANDARD.contains(&&*name.text) {
        let message = format!("'{}' is a type of the language", name.text);
        return Err(resolution(Code::DuplicateDeclaration, message, name.span));
    }
    Ok(())
}

struct Builder<'a, 'l> {
    labels: &'l HashMap<&'a str, Label>,
    items: HashMap<&'a str, &'a Item<'a>>,
    defined: HashMap<&'a str, Type>,
    /// Definitions being resolved, outermost first.
    open: Vec<&'a str>,
}

impl Builder<'_, '_> {
    fn named(&mut self, name: &Name) -> Result<Type> {
        if let Some(defined) = self.defined.get(&*name.text) {
            return Ok(defined.clone());
        }
        let Some((&key, &item)) = self.items.get_key_value(&*name.text) else {
            return Err(unknown("type", name));
        };
        if self.open.contains(&key) {
            let message = format!("The type '{}' contains itself", shorten(key));
            return Err(type_error(Code::TypeMismatch, message, name.span));
        }
        if self.open.len() == MAX_TYPE_DEPTH {
            let max = MAX_TYPE_DEPTH as u64;
            return Err(exceeded("max_type_depth", max, name.span));
        }
        self.open.push(key);
        let (ty, own_name) = match item {
            Item::Record(r) => {
                distinct(r.fields.iter().map(|f| &f.name))?;
                let mut values = Vec::with_capacity(r.fields.len());
                for f in &r.fields {
                    let ty = resolve(&f.type_name, self.labels, &mut |n| self.named(n))?;
                    values.push((
                        a_value(ty, "A record", f.type_name.span)?,
                        f.name.text.to_string(),
                    ));
                }
                let name = String::new();
                let cases = vec![Case { name, values }];
                (Type::Record(self.definition(key, cases)), &r.name)
            }
            Item::Enum(e) => {
                distinct(e.cases.iter().map(|c| &c.name))?;
                let mut cases = Vec::with_capacity(e.cases.len());
                for case in &e.cases {
                    let mut values = Vec::with_capacity(case.types.len());
                    for t in &case.types {
                        let ty = resolve(t, self.labels, &mut |n| self.named(n))?;
                        values.push((a_value(ty, "An enum", t.span)?, String::new()));
                    }
                    let name = case.name.text.to_string();
                    cases.push(Case { name, values });
                }
                (Type::Enum(self.definition(key, cases)), &e.name)
            }
            _ => unreachable!("not a type"),
        };
        self.open.pop();
        if ty.size() > MAX_TYPE_SIZE {
            return Err(exceeded("max_type_size", MAX_TYPE_SIZE, own_name.span));
        }
        self.defined.insert(key, ty.clone());
        Ok(ty)
    }

    fn definition(&self, name: &str, cases: Vec<Case>) -> Arc<Definition> {
        Arc::new(Definition::new(name.to_string(), cases))
    }
}

fn exceeded(name: &'static str, configured: u64, span: Span) -> Box<Diagnostic> {
    let message = format!("The type exceeds {name} = {configured}");
    let mut d = Diagnostic::new(Code::ResourceLimit, Stage::TypeCheck, message, span);
    d.limit = Some(ExceededLimit { name, configured });
    Box::new(d)
}

/// Rejects a name that occurs twice among fields or cases.
pub(super) fn distinct<'n>(names: impl Iterator<Item = &'n Name<'n>>) -> Result<()> {
    let mut first = HashMap::new();
    for name in names {
        if let Some(earlier) = first.insert(&name.text, name.span) {
            let message = format!("'{}' occurs twice", shorten(&name.text));
            let mut d = resolution(Code::DuplicateDeclaration, message, name.span);
            d.related.push((earlier, "First occurrence"));
            return Err(d);
        }
    }
    Ok(())
}

fn a_value(ty: Type, holder: &str, span: Span) -> Result<Type> {
    if ty == Type::Unit {
        let message = format!("{holder} cannot hold Unit");
        return Err(type_error(Code::TypeMismatch, message, span));
    }
    Ok(ty)
}

pub(super) fn array_of(element: Type, span: Span) -> Result<Type> {
    Ok(Type::array(a_value(element, "An array", span)?))
}

pub(super) fn option_of(value: Type, span: Span) -> Result<Type> {
    Ok(Type::Option(Arc::new(a_value(value, "An Option", span)?)))
}

type Labels<'a> = HashMap<&'a str, Label>;

/// Resolves a written type. `named` finds the types that a module defines.
fn resolve(
    t: &TypeName,
    labels: &Labels,
    named: &mut dyn FnMut(&Name) -> Result<Type>,
) -> Result<Type> {
    let name = &*t.name.text;
    let (example, wanted) = match name {
        "Bool" => return Ok(Type::Bool),
        "I64" => return Ok(Type::I64),
        "F64" => return Ok(Type::F64),
        "String" => return Ok(Type::String),
        "Unit" => return Ok(Type::Unit),
        "Array" => ("one type and perhaps a length, as in Array<F64, 3>", 1),
        "Matrix" => (
            "F64 and perhaps rows and columns, as in Matrix<F64, 3, 2>",
            1,
        ),
        "Option" => ("one type, as in Option<F64>", 1),
        "Result" => ("two types, as in Result<F64, String>", 2),
        "Quantity" => ("a number type and a unit, as in Quantity<F64, Meter>", 2),
        "Currency" => ("one currency, as in Currency<USD>", 1),
        "ExchangeRate" => ("two currencies, as in ExchangeRate<USD, IDR>", 2),
        _ => ("nothing in '<' and '>'", 0),
    };
    let ty = match (wanted, name) {
        (0, "Probability") => Some(Type::Probability),
        (0, "Date") => Some(Type::Date),
        (0, _) => Some(named(&t.name)?),
        _ => None,
    };
    let wrong = |span| {
        let message = format!("{} takes {example}", shorten(name));
        type_error(Code::TypeMismatch, message, span)
    };
    // The sizes of an array or matrix are optional.
    let sizes = match name {
        "Array" => t.arguments.get(1..2).unwrap_or_default(),
        "Matrix" => t.arguments.get(1..3).unwrap_or_default(),
        _ => &[],
    };
    if t.arguments.len() != wanted + sizes.len() {
        return Err(wrong(t.span));
    }
    if let Some(ty) = ty {
        return Ok(ty);
    }
    // Every argument is a type, except the units and currencies handled below.
    let mut ty = |i: usize| match &t.arguments[i] {
        TypeArgument::Type(inner) => Ok((resolve(inner, labels, named)?, inner.span)),
        other => Err(wrong(other.span())),
    };
    let currency = |i: usize| match &t.arguments[i] {
        TypeArgument::Type(inner) if inner.arguments.is_empty() => {
            match labels.get(&*inner.name.text) {
                Some(Label::Currency) => Ok(Arc::<str>::from(&*inner.name.text)),
                Some(Label::Unit) => Err(wrong(inner.span)),
                None => Err(unknown("currency", &inner.name)),
            }
        }
        other => Err(wrong(other.span())),
    };
    match name {
        "Array" => {
            let (element, span) = ty(0)?;
            let length = sizes.first().map(size).transpose()?;
            Ok(super::sized(&array_of(element, span)?, length))
        }
        "Matrix" => {
            let (number, span) = ty(0)?;
            if number != Type::F64 {
                return Err(wrong(span));
            }
            let mut sizes = sizes.iter().map(size);
            let rows = sizes.next().transpose()?;
            Ok(Type::Matrix(rows, sizes.next().transpose()?))
        }
        "Option" => ty(0).and_then(|(ty, span)| option_of(ty, span)),
        "Result" => {
            let (first, second) = (ty(0)?, ty(1)?);
            let first = a_value(first.0, "A Result", first.1)?;
            let second = a_value(second.0, "A Result", second.1)?;
            Ok(Type::Result(Arc::new((first, second))))
        }
        "Quantity" => {
            let (number, span) = ty(0)?;
            if !matches!(number, Type::I64 | Type::F64) {
                return Err(wrong(span));
            }
            let units = units(&t.arguments[1], labels)?;
            if units.is_empty() {
                let message = format!("This unit cancels out, so the type is {number}");
                return Err(type_error(Code::TypeMismatch, message, t.span));
            }
            Ok(Type::Quantity(Arc::new((number, units))))
        }
        "Currency" => Ok(Type::Currency(currency(0)?)),
        _ => {
            let (from, to) = (currency(0)?, currency(1)?);
            if from == to {
                return Err(wrong(t.span));
            }
            Ok(Type::ExchangeRate(Arc::new((from, to))))
        }
    }
}

fn size(argument: &TypeArgument) -> Result<u64> {
    let size = match argument {
        TypeArgument::Number(text, _) => text.replace('_', "").parse().ok(),
        _ => None,
    };
    size.ok_or_else(|| {
        let message = "A size is a whole number, as in Array<F64, 3>".to_string();
        type_error(Code::TypeMismatch, message, argument.span())
    })
}

fn units(argument: &TypeArgument, labels: &Labels) -> Result<Units> {
    let not_a_unit = |span| {
        let message = "A unit is a product of declared units, as in Meter / Second".to_string();
        type_error(Code::TypeMismatch, message, span)
    };
    match argument {
        TypeArgument::Number("1", _) => Ok(Units::default()),
        TypeArgument::Number(_, span) => Err(not_a_unit(*span)),
        TypeArgument::Type(t) if t.arguments.is_empty() => match labels.get(&*t.name.text) {
            Some(Label::Unit) => Ok(Units::one(&t.name.text)),
            Some(Label::Currency) => Err(not_a_unit(t.span)),
            None => Err(unknown("unit", &t.name)),
        },
        TypeArgument::Type(t) => Err(not_a_unit(t.span)),
        TypeArgument::Product(factors, span) => {
            let mut product = Units::default();
            for (operator, factor) in factors {
                let combined = product.combine(&units(factor, labels)?, *operator == "/");
                product = combined.ok_or_else(|| not_a_unit(*span))?;
            }
            Ok(product)
        }
    }
}
