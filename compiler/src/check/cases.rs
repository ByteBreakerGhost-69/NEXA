//! Checks records, enums, `Option`, `Result`, `match`, and `?`.

use std::collections::HashMap;

use super::types::{distinct, option_of};
use super::{Checker, Result, count, mismatch, result, same, type_error, unknown};
use crate::ast::{self, Name};
use crate::diagnostic::{Code, Diagnostic, Span, shorten};
use crate::hir::{Arm, Block, Expr, ExprKind, RATE_FIELDS, Type};

/// The type and position of a record's field. `at` is the place of the record.
pub(super) fn field(record: &Type, name: &Name, at: Span) -> Result<(Type, u32)> {
    let Type::Record(definition) = record else {
        let position = match record {
            Type::ExchangeRate(_) => RATE_FIELDS.iter().position(|f| *f == name.text),
            _ => return Err(mismatch("a record", record, at)),
        };
        let position = position.ok_or_else(|| unknown("field of ExchangeRate", name))?;
        let ty = record.case_values(0).swap_remove(position);
        return Ok((ty, position as u32));
    };
    let mut fields = definition.cases[0].values.iter().zip(0..);
    match fields.find(|((_, field), _)| *field == name.text) {
        Some(((ty, _), position)) => Ok((ty.clone(), position)),
        None => {
            let what = format!("field of {}", shorten(&definition.name));
            Err(unknown(&what, name))
        }
    }
}

fn undetermined(what: &str, example: &str, span: Span) -> Box<Diagnostic> {
    let message = format!("The type of {what} is unknown here; state it, as in '{example}'");
    type_error(Code::UndeterminedType, message, span)
}

impl<'a> Checker<'a> {
    /// Explains a call of something that is a type.
    pub(super) fn not_a_function(&self, name: &Name) -> Box<Diagnostic> {
        let text = shorten(&name.text);
        let message = match self.types.get(&name.text) {
            Some(Type::Record(definition)) => {
                let first = &definition.cases[0].values[0].1;
                format!(
                    "A record is built with the names of its fields, as in {text}({first} = ...)"
                )
            }
            _ => format!("'{text}' is an enum; name one of its cases, as in {text}.Case"),
        };
        type_error(Code::TypeMismatch, message, name.span)
    }

    /// `Some`, `None`, `Ok`, and `Err`.
    pub(super) fn standard_case(
        &mut self,
        e: &'a ast::Expr,
        name: &'a Name,
        arguments: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let span = e.node.span;
        let text = &*name.text;
        count(span, usize::from(text != "None"), arguments)?;
        let (ty, case) = match (text, wanted) {
            ("None", Some(ty @ Type::Option(_))) => (ty.clone(), 0),
            ("Some", Some(ty @ Type::Option(_))) => (ty.clone(), 1),
            ("Ok", Some(ty @ Type::Result(_))) => (ty.clone(), 0),
            ("Err", Some(ty @ Type::Result(_))) => (ty.clone(), 1),
            ("Some", _) => {
                let mut value = self.expression(&arguments[0], None)?;
                self.fetch_late(&mut value, self.assignments);
                let ty = option_of(value.ty.clone(), value.node.span)?;
                return Ok((ty, construct(1, vec![*value])));
            }
            ("None", None) => {
                return Err(undetermined("'None'", "let x: Option<F64> = None;", span));
            }
            (_, None) => {
                let example = "let x: Result<F64, String> = Ok(1.0);";
                return Err(undetermined(&format!("'{text}'"), example, span));
            }
            (_, Some(ty)) => {
                let message = format!("Expected {ty}, found '{text}'");
                return Err(type_error(Code::TypeMismatch, message, span));
            }
        };
        let types = ty.case_values(case);
        let values = self.arguments(arguments.iter().zip(&types))?;
        Ok((ty, construct(case, values)))
    }

    /// A record, from the names and values of its fields.
    pub(super) fn build(
        &mut self,
        span: Span,
        name: &'a Name,
        fields: &'a [(Name, ast::Expr)],
    ) -> Result<(Type, ExprKind)> {
        let ty = match self.types.get(&name.text) {
            Some(ty @ Type::Record(_)) => ty.clone(),
            Some(_) => return Err(self.not_a_function(name)),
            None if self.names.contains_key(&*name.text) => {
                let message = "Only the fields of a record have names in a call".to_string();
                return Err(type_error(Code::TypeMismatch, message, fields[0].0.span));
            }
            None => return Err(unknown("record", name)),
        };
        let Type::Record(definition) = &ty else {
            unreachable!("matched above")
        };
        distinct(fields.iter().map(|f| &f.0))?;
        let (mut types, mut positions) = (Vec::new(), Vec::new());
        for (name, _) in fields {
            let (ty, position) = field(&ty, name, span)?;
            types.push(ty);
            positions.push(position);
        }
        let mut all = definition.cases[0].values.iter().zip(0..);
        if let Some(((_, missing), _)) = all.find(|(_, i)| !positions.contains(i)) {
            let message = format!("The field '{}' has no value", shorten(missing));
            return Err(type_error(Code::TypeMismatch, message, span));
        }
        let values = self.arguments(fields.iter().map(|f| &f.1).zip(&types))?;
        let kind = ExprKind::Construct {
            case: 0,
            positions,
            values,
        };
        Ok((ty, kind))
    }

    /// `object.name`: a field of a record, or a case of an enum.
    pub(super) fn member(
        &mut self,
        span: Span,
        object: &'a ast::Expr,
        name: &'a Name,
        arguments: Option<&'a [ast::Expr]>,
    ) -> Result<(Type, ExprKind)> {
        if let ast::ExprKind::Name(first) = &object.kind
            && self.lookup(first).is_err()
            && let Some(ty) = self.types.get(&first.text)
        {
            return self.case(span, ty, first, name, arguments);
        }
        let mut record = self.expression(object, None)?;
        let (ty, position) = field(&record.ty, name, object.node.span)?;
        if arguments.is_some() {
            let message = format!("'{}' is a field, not a function", shorten(&name.text));
            return Err(type_error(Code::TypeMismatch, message, name.span));
        }
        self.fetch_late(&mut record, self.assignments);
        Ok((ty, ExprKind::Field(record, position)))
    }

    fn case(
        &mut self,
        span: Span,
        ty: &Type,
        type_name: &Name,
        name: &'a Name,
        arguments: Option<&'a [ast::Expr]>,
    ) -> Result<(Type, ExprKind)> {
        let Type::Enum(definition) = ty else {
            return Err(self.not_a_function(type_name));
        };
        let mut cases = definition.cases.iter().zip(0..);
        let Some((_, case)) = cases.find(|(c, _)| c.name == name.text) else {
            let what = format!("case of {}", shorten(&definition.name));
            return Err(unknown(&what, name));
        };
        let types = ty.case_values(case);
        let arguments = arguments.unwrap_or_default();
        count(span, types.len(), arguments)?;
        let values = self.arguments(arguments.iter().zip(&types))?;
        Ok((ty.clone(), construct(case, values)))
    }

    /// `operand?`
    pub(super) fn propagate(
        &mut self,
        span: Span,
        operand: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let operand = self.expression(operand, None)?;
        let at = operand.node.span;
        let ty = match (&operand.ty, self.return_type) {
            (Type::Option(value), Type::Option(_)) => (**value).clone(),
            (Type::Result(types), Type::Result(returned)) => {
                if types.1 != returned.1 {
                    let message = format!(
                        "'?' would return an error of type {}, but the function returns {}",
                        types.1, returned.1
                    );
                    return Err(type_error(Code::TypeMismatch, message, at));
                }
                types.0.clone()
            }
            (found @ (Type::Option(_) | Type::Result(_)), returned) => {
                let message = format!(
                    "'?' returns early from the function, so with {found} the function must \
                     return {}, not {returned}",
                    match found {
                        Type::Option(_) => "an Option",
                        _ => "a Result",
                    }
                );
                return Err(type_error(Code::TypeMismatch, message, span));
            }
            (found, _) => return Err(mismatch("an Option or a Result", found, at)),
        };
        Ok((ty, ExprKind::Try(operand, self.return_type.clone())))
    }

    pub(super) fn match_expression(
        &mut self,
        span: Span,
        value: &'a ast::Expr,
        arms: &'a [ast::Arm],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let value = self.expression(value, None)?;
        let ty = value.ty.clone();
        let Some(names) = ty.case_names() else {
            let expected = "an Option, a Result, or an enum";
            return Err(mismatch(expected, &ty, value.node.span));
        };
        let positions: HashMap<_, _> = names.iter().copied().zip(0_u32..).collect();
        let mut covered: Vec<Option<Span>> = vec![None; names.len()];
        let mut result_type: Option<Type> = wanted.cloned();
        let mut checked: Vec<Arm> = Vec::with_capacity(arms.len());
        for arm in arms {
            let at = arm.pattern.node.span;
            let case = match &arm.pattern.name {
                Some(name) => Some(*positions.get(&*name.text).ok_or_else(|| {
                    unknown(&format!("case of {}", shorten(&ty.to_string())), name)
                })?),
                None => None,
            };
            let earlier = match case {
                Some(case) => covered[case as usize],
                None => covered
                    .iter()
                    .copied()
                    .min_by_key(|c| c.is_some())
                    .flatten(),
            };
            if let Some(earlier) = earlier {
                let message = "This arm never runs, because earlier arms cover it".to_string();
                let mut d = type_error(Code::MatchCoverage, message, at);
                d.related.push((earlier, "Earlier arm"));
                return Err(d);
            }
            match case {
                Some(case) => covered[case as usize] = Some(at),
                None => covered.iter_mut().for_each(|c| *c = c.or(Some(at))),
            }
            self.scopes.push(HashMap::new());
            let binders = self.binders(&arm.pattern, case.map(|c| ty.case_values(c)))?;
            // Only the place of the whole match can require a size.
            let hint = match checked.is_empty() {
                true => wanted.cloned(),
                false => result_type.as_ref().map(Type::without_sizes),
            };
            let body = self.arm_body(arm, hint.as_ref())?;
            self.scopes.pop();
            let (found, place) = result(&body);
            match checked.first() {
                // The type of the first arm decides, as it does for `if`.
                None => result_type = Some(found.clone()),
                Some(_) => {
                    let first = result_type.as_ref().expect("set by the first");
                    same(first, found, place)?;
                    result_type = first.join(found);
                }
            }
            checked.push(Arm {
                case,
                binders,
                body,
            });
        }
        let missing = names.iter().zip(&covered).filter(|(_, c)| c.is_none());
        let missing: Vec<_> = missing.map(|(n, _)| format!("'{}'", shorten(n))).collect();
        if !missing.is_empty() {
            let shown = missing[..missing.len().min(5)].join(", ");
            let more = if missing.len() > 5 {
                ", and others"
            } else {
                ""
            };
            let message = format!("This match does not cover {shown}{more}");
            return Err(type_error(Code::MatchCoverage, message, span));
        }
        let ty = result_type.expect("the parser requires an arm");
        Ok((ty, ExprKind::Match(value, checked)))
    }

    fn binders(
        &mut self,
        pattern: &'a ast::Pattern,
        types: Option<Vec<Type>>,
    ) -> Result<Vec<Option<crate::hir::LocalId>>> {
        let types = types.unwrap_or_default();
        let (expected, found) = (types.len(), pattern.binders.len());
        if expected != found {
            let message = format!("The pattern needs {expected} names or '_', found {found}");
            return Err(type_error(Code::TypeMismatch, message, pattern.node.span));
        }
        let mut binders = Vec::with_capacity(found);
        for (binder, ty) in pattern.binders.iter().zip(types) {
            binders.push(match binder {
                Some(name) => Some(self.declare(name, ty, false)?),
                None => None,
            });
        }
        Ok(binders)
    }

    fn arm_body(&mut self, arm: &'a ast::Arm, wanted: Option<&Type>) -> Result<Block> {
        match &arm.body {
            ast::ArmBody::Block(block) => Ok(*self.block(block, wanted)?),
            ast::ArmBody::Expression(e) => {
                let tail = self.expression(e, wanted)?;
                Ok(Block {
                    node: tail.node,
                    statements: Vec::new(),
                    tail: Some(tail),
                })
            }
        }
    }
}

fn construct(case: u32, values: Vec<Expr>) -> ExprKind {
    ExprKind::Construct {
        case,
        positions: (0..values.len() as u32).collect(),
        values,
    }
}
