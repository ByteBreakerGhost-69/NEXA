//! Turns written types into [`Type`] and resolves the records and enums of a module.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Result, resolution, type_error, unknown};
use crate::ast::{Item, Module, Name, TypeName};
use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Span, Stage, shorten};
use crate::hir::{Case, Definition, Type};

/// The most values that one value of a record or enum may contain, and the most
/// cases of an enum. Definitions can use each other, so a short program could
/// otherwise describe a value too large to compare or print.
const MAX_TYPE_SIZE: u64 = 10_000;
/// How deep definitions may use each other.
const MAX_TYPE_DEPTH: usize = 64;

/// Types of the language that a module cannot define again.
const STANDARD: [&str; 3] = ["Array", "Option", "Result"];

pub(super) struct Types<'a> {
    defined: HashMap<&'a str, Type>,
}

impl<'a> Types<'a> {
    pub fn new(module: &'a Module) -> Result<Self> {
        let named = module.items.iter().filter_map(|i| match i {
            Item::Record(r) => Some((&*r.name.text, i)),
            Item::Enum(e) => Some((&*e.name.text, i)),
            Item::Import(_) | Item::Function(_) => None,
        });
        let mut builder = Builder {
            items: named.collect(),
            defined: HashMap::new(),
            open: Vec::new(),
        };
        for item in &module.items {
            if let Item::Record(crate::ast::Record { name, .. })
            | Item::Enum(crate::ast::Enum { name, .. }) = item
            {
                if STANDARD.contains(&&*name.text) {
                    let message = format!("'{}' is a type of the language", name.text);
                    return Err(resolution(Code::DuplicateDeclaration, message, name.span));
                }
                builder.named(name)?;
            }
        }
        Ok(Types {
            defined: builder.defined,
        })
    }

    pub fn get(&self, name: &str) -> Option<&Type> {
        self.defined.get(name)
    }

    pub fn resolve(&self, t: &TypeName) -> Result<Type> {
        let mut named = |name: &Name| {
            let defined = self.get(&name.text).cloned();
            defined.ok_or_else(|| unknown("type", name))
        };
        resolve(t, &mut named)
    }

    pub fn in_source_order(&self, module: &Module) -> Vec<Type> {
        let names = module.items.iter().filter_map(|i| match i {
            Item::Record(r) => Some(&*r.name.text),
            Item::Enum(e) => Some(&*e.name.text),
            Item::Import(_) | Item::Function(_) => None,
        });
        names.map(|n| self.defined[n].clone()).collect()
    }
}

struct Builder<'a> {
    items: HashMap<&'a str, &'a Item<'a>>,
    defined: HashMap<&'a str, Type>,
    /// Definitions being resolved, outermost first.
    open: Vec<&'a str>,
}

impl<'a> Builder<'a> {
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
                    let ty = resolve(&f.type_name, &mut |n| self.named(n))?;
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
                        let ty = resolve(t, &mut |n| self.named(n))?;
                        values.push((a_value(ty, "An enum", t.span)?, String::new()));
                    }
                    let name = case.name.text.to_string();
                    cases.push(Case { name, values });
                }
                (Type::Enum(self.definition(key, cases)), &e.name)
            }
            Item::Import(_) | Item::Function(_) => unreachable!("not a type"),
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
    Ok(Type::Array(Arc::new(a_value(element, "An array", span)?)))
}

pub(super) fn option_of(value: Type, span: Span) -> Result<Type> {
    Ok(Type::Option(Arc::new(a_value(value, "An Option", span)?)))
}

/// Resolves a written type. `named` finds the types that a module defines.
fn resolve(t: &TypeName, named: &mut dyn FnMut(&Name) -> Result<Type>) -> Result<Type> {
    let name = &*t.name.text;
    let (example, wanted) = match name {
        "Bool" => return Ok(Type::Bool),
        "I64" => return Ok(Type::I64),
        "F64" => return Ok(Type::F64),
        "String" => return Ok(Type::String),
        "Unit" => return Ok(Type::Unit),
        "Array" => ("one type, as in Array<F64>", 1),
        "Option" => ("one type, as in Option<F64>", 1),
        "Result" => ("two types, as in Result<F64, String>", 2),
        _ => ("no types", 0),
    };
    let ty = match wanted {
        0 => Some(named(&t.name)?),
        _ => None,
    };
    if t.arguments.len() != wanted {
        let message = format!("{} takes {example}", shorten(name));
        return Err(type_error(Code::TypeMismatch, message, t.span));
    }
    if let Some(ty) = ty {
        return Ok(ty);
    }
    let first = resolve(&t.arguments[0], named)?;
    let span = t.arguments[0].span;
    match name {
        "Array" => array_of(first, span),
        "Option" => option_of(first, span),
        _ => {
            let second = resolve(&t.arguments[1], named)?;
            let first = a_value(first, "A Result", span)?;
            let second = a_value(second, "A Result", t.arguments[1].span)?;
            Ok(Type::Result(Arc::new((first, second))))
        }
    }
}
