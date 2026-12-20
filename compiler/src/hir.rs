//! Typed, name-resolved program (ADR-006). Only [`crate::check`] creates it, so its
//! existence means that the source is well typed.
//!
//! Every name is an ID, every expression has a type, and every node keeps the ID
//! and span of the syntax node it came from.

pub use crate::ast::{Node, Type};
use crate::diagnostic::Span;
use crate::json;

/// Version of `schemas/hir.schema.json` that [`Program::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.1";

/// Index into [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionId(pub u32);

/// Index into [`Function::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub module: String,
    /// In source order.
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub node: Node,
    pub name: String,
    pub name_span: Span,
    /// The first `parameter_count` locals are the parameters.
    pub parameter_count: usize,
    pub locals: Vec<Local>,
    pub return_type: Type,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub name: String,
    pub span: Span,
    pub ty: Type,
}

/// The value of a block is its tail, or `Unit` without one.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub node: Node,
    pub statements: Vec<Statement>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub node: Node,
    pub kind: StatementKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
    Let(LocalId, Box<Expr>),
    Return(Option<Box<Expr>>),
    For {
        variable: LocalId,
        start: Box<Expr>,
        end: Box<Expr>,
        body: Box<Block>,
    },
    Expression(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub node: Node,
    pub ty: Type,
    pub kind: ExprKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Bool(bool),
    I64(i64),
    /// Always finite.
    F64(f64),
    /// Escapes are already replaced.
    String(String),
    Local(LocalId),
    Call(FunctionId, Vec<Expr>),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Arithmetic(Arithmetic, Box<Expr>, Box<Expr>),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    Logic(Logic, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Block>, Box<Block>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// I64 only.
    Remainder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

/// Skips the right side when the left one decides the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logic {
    And,
    Or,
}

impl Program {
    /// Serializes the program. I64 and F64 values are strings, because JSON numbers
    /// do not keep every value exactly.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"level\":\"HIR\",\"module\":");
        json::string(&mut out, &self.module);
        out.push_str(",\"functions\":");
        let functions = self.functions.iter().enumerate();
        json::array(&mut out, functions, |out, (i, f)| function(out, i, f));
        out.push('}');
        out
    }
}

fn span(out: &mut String, span: Span) {
    json::push(out, format_args!("[{},{}]", span.start, span.end));
}

fn function(out: &mut String, symbol: usize, f: &Function) {
    json::push(
        out,
        format_args!(
            "{{\"symbol\":{symbol},\"id\":{},\"span\":[{},{}],\"name\":",
            f.node.id, f.node.span.start, f.node.span.end
        ),
    );
    json::string(out, &f.name);
    out.push_str(",\"name_span\":");
    span(out, f.name_span);
    json::push(
        out,
        format_args!(",\"parameter_count\":{},\"locals\":", f.parameter_count),
    );
    json::array(out, f.locals.iter().enumerate(), |out, (i, local)| {
        json::push(out, format_args!("{{\"symbol\":{i},\"name\":"));
        json::string(out, &local.name);
        out.push_str(",\"span\":");
        span(out, local.span);
        json::push(out, format_args!(",\"type\":\"{}\"}}", local.ty.as_str()));
    });
    json::push(
        out,
        format_args!(",\"return_type\":\"{}\",\"body\":", f.return_type.as_str()),
    );
    block(out, &f.body);
    out.push('}');
}

/// Writes the fields every node has and leaves the object open.
fn open(out: &mut String, kind: &str, node: Node) {
    json::push(
        out,
        format_args!("{{\"kind\":\"{kind}\",\"id\":{},\"span\":", node.id),
    );
    span(out, node.span);
}

fn optional(out: &mut String, e: Option<&Expr>) {
    match e {
        Some(e) => expression(out, e),
        None => out.push_str("null"),
    }
}

fn block(out: &mut String, b: &Block) {
    open(out, "Block", b.node);
    out.push_str(",\"statements\":");
    json::array(out, &b.statements, statement);
    out.push_str(",\"tail\":");
    optional(out, b.tail.as_deref());
    out.push('}');
}

fn statement(out: &mut String, s: &Statement) {
    match &s.kind {
        StatementKind::Let(local, value) => {
            open(out, "Let", s.node);
            json::push(out, format_args!(",\"local\":{},\"value\":", local.0));
            expression(out, value);
        }
        StatementKind::Return(value) => {
            open(out, "Return", s.node);
            out.push_str(",\"value\":");
            optional(out, value.as_deref());
        }
        StatementKind::For {
            variable,
            start,
            end,
            body,
        } => {
            open(out, "For", s.node);
            json::push(out, format_args!(",\"local\":{},\"start\":", variable.0));
            expression(out, start);
            out.push_str(",\"end\":");
            expression(out, end);
            out.push_str(",\"body\":");
            block(out, body);
        }
        StatementKind::Expression(value) => {
            open(out, "ExpressionStatement", s.node);
            out.push_str(",\"value\":");
            expression(out, value);
        }
    }
    out.push('}');
}

/// Writes the fields every expression has and leaves the object open.
fn open_expression(out: &mut String, kind: &str, e: &Expr) {
    open(out, kind, e.node);
    json::push(out, format_args!(",\"type\":\"{}\"", e.ty.as_str()));
}

fn operation(out: &mut String, kind: &str, e: &Expr, operands: &[&Expr]) {
    open_expression(out, kind, e);
    out.push_str(",\"operands\":");
    json::array(out, operands, |out, operand| expression(out, operand));
}

fn expression(out: &mut String, e: &Expr) {
    match &e.kind {
        ExprKind::Bool(value) => {
            open_expression(out, "Bool", e);
            json::push(out, format_args!(",\"value\":{value}"));
        }
        ExprKind::I64(value) => {
            open_expression(out, "I64", e);
            json::push(out, format_args!(",\"value\":\"{value}\""));
        }
        ExprKind::F64(value) => {
            open_expression(out, "F64", e);
            json::push(out, format_args!(",\"value\":\"{value:?}\""));
        }
        ExprKind::String(value) => {
            open_expression(out, "String", e);
            out.push_str(",\"value\":");
            json::string(out, value);
        }
        ExprKind::Local(local) => {
            open_expression(out, "Local", e);
            json::push(out, format_args!(",\"local\":{}", local.0));
        }
        ExprKind::Call(function, arguments) => {
            open_expression(out, "Call", e);
            json::push(
                out,
                format_args!(",\"function\":{},\"operands\":", function.0),
            );
            json::array(out, arguments, expression);
        }
        ExprKind::Negate(operand) => operation(out, "Negate", e, &[operand]),
        ExprKind::Not(operand) => operation(out, "Not", e, &[operand]),
        ExprKind::Arithmetic(operator, a, b) => {
            let kind = match operator {
                Arithmetic::Add => "Add",
                Arithmetic::Subtract => "Subtract",
                Arithmetic::Multiply => "Multiply",
                Arithmetic::Divide => "Divide",
                Arithmetic::Remainder => "Remainder",
            };
            operation(out, kind, e, &[a, b]);
        }
        ExprKind::Compare(operator, a, b) => {
            let kind = match operator {
                Comparison::Equal => "Equal",
                Comparison::NotEqual => "NotEqual",
                Comparison::Less => "Less",
                Comparison::LessOrEqual => "LessOrEqual",
                Comparison::Greater => "Greater",
                Comparison::GreaterOrEqual => "GreaterOrEqual",
            };
            operation(out, kind, e, &[a, b]);
        }
        ExprKind::Logic(operator, a, b) => {
            let kind = match operator {
                Logic::And => "And",
                Logic::Or => "Or",
            };
            operation(out, kind, e, &[a, b]);
        }
        ExprKind::If(condition, then_block, else_block) => {
            open_expression(out, "If", e);
            out.push_str(",\"condition\":");
            expression(out, condition);
            out.push_str(",\"then\":");
            block(out, then_block);
            out.push_str(",\"else\":");
            block(out, else_block);
        }
    }
    out.push('}');
}
