//! Name resolution and type checking (PRD 04 sections 4.1 and 4.2). Turns a syntax
//! tree into typed HIR, or reports one error.

use std::collections::HashMap;
use std::sync::Arc;

use crate::ast::{self, Item, Module, Name, TypeName};
use crate::diagnostic::{Code, Diagnostic, Span, Stage, shorten};
use crate::hir::{
    Arithmetic, Block, Builtin, Comparison, Expr, ExprKind, Function, FunctionId, Local, LocalId,
    Logic, Program, Read, Statement, StatementKind, Type,
};
use crate::last_use;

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
    // Bodies may call any function, so every signature is resolved first.
    let signatures = declared.iter().map(|f| signature(f));
    let signatures = signatures.collect::<Result<Vec<_>>>()?;
    let module_functions = declared.iter().zip(&signatures);
    let functions = module_functions.map(|(f, own)| function(f, own, &signatures, &names));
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

fn mismatch(expected: &str, found: &Type, span: Span) -> Box<Diagnostic> {
    let message = format!("Expected {expected}, found {found}");
    type_error(Code::TypeMismatch, message, span)
}

/// Checks a value for a place that requires a type.
fn require(expected: &Type, found: &Type, span: Span) -> Result<()> {
    if (expected, found) == (&Type::I64, &Type::F64) {
        let message = "Expected I64, found F64; there is no implicit conversion".to_string();
        return Err(type_error(Code::LossyConversion, message, span));
    }
    same(expected, found, span)
}

fn same(expected: &Type, found: &Type, span: Span) -> Result<()> {
    if expected != found {
        return Err(mismatch(&expected.to_string(), found, span));
    }
    Ok(())
}

fn resolve(t: &TypeName) -> Result<Type> {
    Ok(match &*t.name.text {
        "Bool" => Type::Bool,
        "I64" => Type::I64,
        "F64" => Type::F64,
        "String" => Type::String,
        "Unit" => Type::Unit,
        "Array" => {
            let [element] = &t.arguments[..] else {
                let message = "Array needs one element type, as in Array<F64>".to_string();
                return Err(type_error(Code::TypeMismatch, message, t.span));
            };
            array_of(resolve(element)?, element.span)?
        }
        _ => return Err(unknown("type", &t.name)),
    })
}

fn array_of(element: Type, span: Span) -> Result<Type> {
    if element == Type::Unit {
        let message = "An array cannot hold Unit".to_string();
        return Err(type_error(Code::TypeMismatch, message, span));
    }
    Ok(Type::Array(Arc::new(element)))
}

/// What callers of a function need to know.
struct Signature {
    parameters: Vec<Type>,
    return_type: Type,
    name_span: Span,
}

fn signature(f: &ast::Function) -> Result<Signature> {
    let parameters = f.parameters.iter().map(|p| resolve(&p.type_name));
    Ok(Signature {
        parameters: parameters.collect::<Result<_>>()?,
        return_type: resolve(&f.return_type)?,
        name_span: f.name.span,
    })
}

fn function<'a>(
    f: &'a ast::Function,
    own: &'a Signature,
    signatures: &'a [Signature],
    names: &'a HashMap<&'a str, FunctionId>,
) -> Result<Function> {
    let mut checker = Checker {
        signatures,
        names,
        return_type: &own.return_type,
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
        assignments: 0,
    };
    for (p, ty) in f.parameters.iter().zip(&own.parameters) {
        checker.declare(&p.name, ty.clone(), false)?;
    }
    // Parameters and the body's own names share one scope.
    let body = checker.block_contents(&f.body, Some(&own.return_type))?;
    let (found, span) = result(&body);
    require(&own.return_type, found, span)?;
    let mut function = Function {
        node: f.node,
        name: f.name.text.to_string(),
        name_span: f.name.span,
        parameter_count: f.parameters.len(),
        locals: checker.locals,
        return_type: own.return_type.clone(),
        body,
    };
    last_use::mark(&mut function);
    Ok(function)
}

/// A block's type, and the place to report when that type is wrong.
fn result(block: &Block) -> (&Type, Span) {
    let end = block.node.span.end;
    match &block.tail {
        Some(tail) => (&tail.ty, tail.node.span),
        None => (
            &Type::Unit,
            Span {
                start: end - 1,
                end,
            },
        ),
    }
}

struct Checker<'a> {
    signatures: &'a [Signature],
    names: &'a HashMap<&'a str, FunctionId>,
    return_type: &'a Type,
    locals: Vec<Local>,
    /// Innermost scope last.
    scopes: Vec<HashMap<&'a str, LocalId>>,
    /// Assignments seen so far in this function.
    assignments: usize,
}

impl<'a> Checker<'a> {
    fn declare(&mut self, name: &'a Name, ty: Type, mutable: bool) -> Result<LocalId> {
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
            mutable,
        });
        Ok(id)
    }

    /// Here and below, `wanted` is the type that the place requires, if it requires
    /// one. It gives `[]` its type; the caller still compares the result.
    fn block(&mut self, block: &'a ast::Block, wanted: Option<&Type>) -> Result<Box<Block>> {
        self.scopes.push(HashMap::new());
        let checked = self.block_contents(block, wanted)?;
        self.scopes.pop();
        Ok(Box::new(checked))
    }

    fn block_contents(&mut self, block: &'a ast::Block, wanted: Option<&Type>) -> Result<Block> {
        let mut statements = Vec::with_capacity(block.statements.len());
        for s in &block.statements {
            let kind = self.statement(s)?;
            statements.push(Statement { node: s.node, kind });
        }
        let tail = match &block.tail {
            Some(tail) => Some(self.expression(tail, wanted)?),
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
                mutable,
                name,
                annotation,
                value,
            } => {
                let annotation = annotation.as_ref().map(resolve).transpose()?;
                let value = self.expression(value, annotation.as_ref())?;
                if let Some(annotation) = &annotation {
                    require(annotation, &value.ty, value.node.span)?;
                }
                // Declared last, so the value cannot refer to the new name.
                let local = self.declare(name, value.ty.clone(), *mutable)?;
                Ok(StatementKind::Let(local, value))
            }
            ast::StatementKind::Assign { target, value } => self.assignment(target, value),
            ast::StatementKind::If(condition, then_block) => {
                let condition = self.operand(condition, &Type::Bool)?;
                Ok(StatementKind::If(condition, self.unit_block(then_block)?))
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
            ast::StatementKind::ForEach {
                variable,
                array,
                body,
            } => {
                let array = self.expression(array, None)?;
                let Type::Array(element) = &array.ty else {
                    let expected = "an array or a range";
                    return Err(mismatch(expected, &array.ty, array.node.span));
                };
                let (variable, body) = self.loop_body(variable, (**element).clone(), body)?;
                Ok(StatementKind::ForEach {
                    variable,
                    array,
                    body,
                })
            }
            ast::StatementKind::BlockExpression(value) => {
                let value = self.expression(value, Some(&Type::Unit))?;
                if value.ty != Type::Unit {
                    let message = format!(
                        "This statement discards a value of type {}; to discard it on purpose, \
                         add ';'",
                        value.ty
                    );
                    return Err(type_error(Code::TypeMismatch, message, value.node.span));
                }
                Ok(StatementKind::Expression(value))
            }
            ast::StatementKind::Expression(value) => {
                Ok(StatementKind::Expression(self.expression(value, None)?))
            }
        }
    }

    fn unit_block(&mut self, block: &'a ast::Block) -> Result<Box<Block>> {
        let block = self.block(block, Some(&Type::Unit))?;
        let (found, span) = result(&block);
        same(&Type::Unit, found, span)?;
        Ok(block)
    }

    fn assignment(&mut self, target: &'a ast::Expr, value: &'a ast::Expr) -> Result<StatementKind> {
        let (name, index) = match &target.kind {
            ast::ExprKind::Name(name) => (name, None),
            ast::ExprKind::Index(array, index) => match &array.kind {
                ast::ExprKind::Name(name) => (name, Some(index)),
                _ => unreachable!("the parser accepts only an index into a name"),
            },
            _ => unreachable!("the parser accepts no other target"),
        };
        let id = self.lookup(name)?;
        let local = &self.locals[id.0 as usize];
        if !local.mutable {
            let name_text = shorten(&name.text);
            let message = format!("'{name_text}' cannot change; only a 'var' variable can");
            let mut d = type_error(Code::ImmutableAssignment, message, name.span);
            d.related.push((local.span, "Declaration"));
            return Err(d);
        }
        let mut wanted = local.ty.clone();
        let index = match index {
            Some(index) => {
                let Type::Array(element) = &wanted else {
                    return Err(mismatch("an array", &wanted, name.span));
                };
                wanted = (**element).clone();
                Some(self.operand(index, &Type::I64)?)
            }
            None => None,
        };
        let value = self.expression(value, Some(&wanted))?;
        require(&wanted, &value.ty, value.node.span)?;
        self.assignments += 1;
        Ok(StatementKind::Assign {
            local: id,
            index,
            value,
        })
    }

    fn return_statement(
        &mut self,
        span: Span,
        value: Option<&'a ast::Expr>,
    ) -> Result<StatementKind> {
        let value = match value {
            Some(value) => Some(self.expression(value, Some(self.return_type))?),
            None => None,
        };
        let (found, span) = match &value {
            Some(value) => (&value.ty, value.node.span),
            None => (&Type::Unit, span),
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
        let start = self.expression(start, None)?;
        require(&Type::I64, &start.ty, start.node.span)?;
        let end = self.expression(end, None)?;
        require(&Type::I64, &end.ty, end.node.span)?;
        let (variable, body) = self.loop_body(variable, Type::I64, body)?;
        Ok(StatementKind::For {
            variable,
            start,
            end,
            body,
        })
    }

    fn loop_body(
        &mut self,
        variable: &'a Name,
        ty: Type,
        body: &'a ast::Block,
    ) -> Result<(LocalId, Box<Block>)> {
        self.scopes.push(HashMap::new());
        let variable = self.declare(variable, ty, false)?;
        let body = self.unit_block(body)?;
        self.scopes.pop();
        Ok((variable, body))
    }

    fn expression(&mut self, e: &'a ast::Expr, wanted: Option<&Type>) -> Result<Box<Expr>> {
        let (ty, kind) = match &e.kind {
            ast::ExprKind::Boolean(_)
            | ast::ExprKind::Integer(_)
            | ast::ExprKind::Float(_)
            | ast::ExprKind::String(_) => literal(e)?,
            ast::ExprKind::Name(name) => self.variable(name)?,
            ast::ExprKind::Call(name, arguments) => {
                self.call(e.node.span, name, arguments, wanted)?
            }
            ast::ExprKind::Unary("not", operand) => {
                let operand = self.operand(operand, &Type::Bool)?;
                (Type::Bool, ExprKind::Not(operand))
            }
            ast::ExprKind::Unary(_, operand) => self.negate(operand)?,
            ast::ExprKind::Binary(operator, left, right) => {
                // Checked here, so that long chains such as `a + b + c` stay shallow.
                let left = self.expression(left, None)?;
                self.binary(operator, left, right)?
            }
            ast::ExprKind::If(condition, then_block, else_block) => {
                self.if_expression(condition, then_block, else_block, wanted)?
            }
            ast::ExprKind::Array { elements, .. } => self.array(e.node.span, elements, wanted)?,
            ast::ExprKind::Index(array, index) => self.index(array, index)?,
            ast::ExprKind::Slice { array, start, end } => self.slice(array, start, end)?,
        };
        Ok(Box::new(Expr {
            node: e.node,
            ty,
            kind,
        }))
    }

    fn lookup(&self, name: &Name) -> Result<LocalId> {
        let mut scopes = self.scopes.iter().rev();
        let found = scopes.find_map(|s| s.get(&*name.text)).copied();
        found.ok_or_else(|| unknown("variable", name))
    }

    fn variable(&mut self, name: &'a Name) -> Result<(Type, ExprKind)> {
        let local = self.lookup(name)?;
        let read = Read {
            local,
            late: false,
            last: false,
        };
        let ty = self.locals[local.0 as usize].ty.clone();
        Ok((ty, ExprKind::Local(read)))
    }

    /// Lets a variable among the operands of one operation be fetched after the
    /// others, unless one of them assigns to a variable. `before` is the number of
    /// assignments seen when the operand had been checked.
    fn fetch_late(&self, operand: &mut Expr, before: usize) {
        if let ExprKind::Local(read) = &mut operand.kind
            && operand.ty.is_shared()
        {
            read.late = before == self.assignments;
        }
    }

    fn array(
        &mut self,
        span: Span,
        elements: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let mut element = match wanted {
            Some(Type::Array(element)) => Some((**element).clone()),
            _ => None,
        };
        let mut checked = Vec::with_capacity(elements.len());
        for e in elements {
            let e = self.expression(e, element.as_ref())?;
            match &element {
                Some(element) => require(element, &e.ty, e.node.span)?,
                None => {
                    array_of(e.ty.clone(), e.node.span)?;
                    element = Some(e.ty.clone());
                }
            }
            checked.push(*e);
        }
        let Some(element) = element else {
            let message = "The element type of '[]' is unknown here; state it, as in \
                           'let a: Array<F64> = [];'";
            let message = message.to_string();
            return Err(type_error(Code::UndeterminedType, message, span));
        };
        Ok((Type::Array(Arc::new(element)), ExprKind::Array(checked)))
    }

    /// Checks an operand that must be an array and returns its element type.
    fn array_operand(
        &mut self,
        e: &'a ast::Expr,
        wanted: Option<&Type>,
    ) -> Result<(Box<Expr>, Type)> {
        let checked = self.expression(e, wanted)?;
        let Type::Array(element) = &checked.ty else {
            return Err(mismatch("an array", &checked.ty, e.node.span));
        };
        let element = (**element).clone();
        Ok((checked, element))
    }

    fn index(&mut self, array: &'a ast::Expr, index: &'a ast::Expr) -> Result<(Type, ExprKind)> {
        let (mut array, element) = self.array_operand(array, None)?;
        let before = self.assignments;
        let index = self.operand(index, &Type::I64)?;
        self.fetch_late(&mut array, before);
        Ok((element, ExprKind::Index(array, index)))
    }

    fn slice(
        &mut self,
        array: &'a ast::Expr,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let (mut array, _) = self.array_operand(array, None)?;
        let before = self.assignments;
        let start = self.operand(start, &Type::I64)?;
        let end = self.operand(end, &Type::I64)?;
        self.fetch_late(&mut array, before);
        Ok((array.ty.clone(), ExprKind::Slice(array, start, end)))
    }

    fn call(
        &mut self,
        span: Span,
        name: &'a Name,
        arguments: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let Some(id) = self.names.get(&*name.text).copied() else {
            let mut builtins = Builtin::ALL.into_iter();
            return match builtins.find(|b| b.name() == name.text) {
                Some(builtin) => self.builtin(span, builtin, arguments, wanted),
                None => Err(unknown("function", name)),
            };
        };
        let signatures = self.signatures;
        let callee = &signatures[id.0 as usize];
        if let Err(mut d) = count(span, callee.parameters.len(), arguments) {
            d.related.push((callee.name_span, "Function declaration"));
            return Err(d);
        }
        let mut checked = Vec::with_capacity(arguments.len());
        let mut before = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(&callee.parameters) {
            let argument = self.expression(argument, Some(parameter))?;
            require(parameter, &argument.ty, argument.node.span)?;
            checked.push(*argument);
            before.push(self.assignments);
        }
        for (argument, before) in checked.iter_mut().zip(before) {
            self.fetch_late(argument, before);
        }
        Ok((callee.return_type.clone(), ExprKind::Call(id, checked)))
    }

    fn builtin(
        &mut self,
        span: Span,
        builtin: Builtin,
        arguments: &'a [ast::Expr],
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let expected = match builtin {
            Builtin::Length | Builtin::Sum | Builtin::ToF64 => 1,
            Builtin::Push | Builtin::Repeat => 2,
        };
        count(span, expected, arguments)?;
        let (ty, first) = match builtin {
            Builtin::Length => (Type::I64, self.array_operand(&arguments[0], None)?.0),
            Builtin::Sum => {
                let (array, element) = self.array_operand(&arguments[0], None)?;
                if !matches!(element, Type::I64 | Type::F64) {
                    let expected = "an array of I64 or F64";
                    return Err(mismatch(expected, &array.ty, array.node.span));
                }
                (element, array)
            }
            Builtin::ToF64 => (Type::F64, self.operand(&arguments[0], &Type::I64)?),
            Builtin::Push => {
                let (mut array, element) = self.array_operand(&arguments[0], wanted)?;
                let before = self.assignments;
                let added = self.expression(&arguments[1], Some(&element))?;
                require(&element, &added.ty, added.node.span)?;
                let mut added = *added;
                self.fetch_late(&mut array, before);
                self.fetch_late(&mut added, self.assignments);
                let ty = array.ty.clone();
                return Ok((ty, ExprKind::Builtin(builtin, vec![*array, added])));
            }
            Builtin::Repeat => {
                let element = match wanted {
                    Some(Type::Array(element)) => Some(&**element),
                    _ => None,
                };
                let mut value = self.expression(&arguments[0], element)?;
                let before = self.assignments;
                let ty = array_of(value.ty.clone(), value.node.span)?;
                let times = self.operand(&arguments[1], &Type::I64)?;
                self.fetch_late(&mut value, before);
                return Ok((ty, ExprKind::Builtin(builtin, vec![*value, *times])));
            }
        };
        let mut first = *first;
        self.fetch_late(&mut first, self.assignments);
        Ok((ty, ExprKind::Builtin(builtin, vec![first])))
    }

    fn operand(&mut self, e: &'a ast::Expr, expected: &Type) -> Result<Box<Expr>> {
        let checked = self.expression(e, Some(expected))?;
        same(expected, &checked.ty, e.node.span)?;
        Ok(checked)
    }

    fn arithmetic(
        &mut self,
        operator: Arithmetic,
        mut left: Box<Expr>,
        right: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let element = numeric(&left)?;
        if operator == Arithmetic::Remainder && element != Type::I64 {
            let expected = "I64 or Array<I64>";
            return Err(mismatch(expected, &left.ty, left.node.span));
        }
        let before = self.assignments;
        let array = Type::Array(Arc::new(element.clone()));
        let wanted = left.ty.is_shared().then_some(&array);
        let mut right = self.expression(right, wanted)?;
        if right.ty != element && right.ty != array {
            let expected = match wanted.is_some() || right.ty.is_shared() {
                true => format!("{element} or {array}"),
                false => element.to_string(),
            };
            return Err(mismatch(&expected, &right.ty, right.node.span));
        }
        self.fetch_late(&mut left, before);
        self.fetch_late(&mut right, self.assignments);
        let ty = match left.ty.is_shared() || right.ty.is_shared() {
            true => array,
            false => element,
        };
        Ok((ty, ExprKind::Arithmetic(operator, left, right)))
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
        let mut operand = self.expression(operand, None)?;
        numeric(&operand)?;
        self.fetch_late(&mut operand, self.assignments);
        Ok((operand.ty.clone(), ExprKind::Negate(operand)))
    }

    fn binary(
        &mut self,
        operator: &str,
        mut left: Box<Expr>,
        right: &'a ast::Expr,
    ) -> Result<(Type, ExprKind)> {
        let logic = match operator {
            "and" => Some(Logic::And),
            "or" => Some(Logic::Or),
            _ => None,
        };
        if let Some(logic) = logic {
            same(&Type::Bool, &left.ty, left.node.span)?;
            let right = self.operand(right, &Type::Bool)?;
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
            return self.arithmetic(arithmetic, left, right);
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
        let expected = match (comparison, &left.ty) {
            (Comparison::Equal | Comparison::NotEqual, Type::Unit) => Some("a comparable value"),
            (Comparison::Equal | Comparison::NotEqual, _) | (_, Type::I64 | Type::F64) => None,
            _ => Some("I64 or F64"),
        };
        if let Some(expected) = expected {
            return Err(mismatch(expected, &left.ty, left.node.span));
        }
        let before = self.assignments;
        let mut right = self.operand(right, &left.ty)?;
        self.fetch_late(&mut left, before);
        self.fetch_late(&mut right, self.assignments);
        Ok((Type::Bool, ExprKind::Compare(comparison, left, right)))
    }

    fn if_expression(
        &mut self,
        condition: &'a ast::Expr,
        then_block: &'a ast::Block,
        else_block: &'a ast::Block,
        wanted: Option<&Type>,
    ) -> Result<(Type, ExprKind)> {
        let condition = self.operand(condition, &Type::Bool)?;
        let then_block = self.block(then_block, wanted)?;
        let ty = result(&then_block).0.clone();
        let else_block = self.block(else_block, Some(&ty))?;
        let (found, span) = result(&else_block);
        same(&ty, found, span)?;
        Ok((ty, ExprKind::If(condition, then_block, else_block)))
    }
}

/// The type of the numbers in an operand of arithmetic: a number or an array.
fn numeric(operand: &Expr) -> Result<Type> {
    let element = match &operand.ty {
        Type::Array(element) => &**element,
        ty => ty,
    };
    if !matches!(element, Type::I64 | Type::F64) {
        let expected = "I64, F64, or an array of them";
        return Err(mismatch(expected, &operand.ty, operand.node.span));
    }
    Ok(element.clone())
}

fn literal(e: &ast::Expr) -> Result<(Type, ExprKind)> {
    Ok(match &e.kind {
        ast::ExprKind::Boolean(value) => (Type::Bool, ExprKind::Bool(*value)),
        ast::ExprKind::Integer(text) => (Type::I64, ExprKind::I64(integer(text, e.node.span)?)),
        ast::ExprKind::Float(text) => (Type::F64, ExprKind::F64(float(text, e.node.span)?)),
        ast::ExprKind::String(text) => (Type::String, ExprKind::String(unescape(text).into())),
        _ => unreachable!("called only for literals"),
    })
}

fn count(span: Span, expected: usize, arguments: &[ast::Expr]) -> Result<()> {
    let found = arguments.len();
    if expected != found {
        let message = format!("Expected {expected} arguments, found {found}");
        return Err(type_error(Code::TypeMismatch, message, span));
    }
    Ok(())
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
