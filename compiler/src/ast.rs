//! Syntax tree for grammar v0.1.
//!
//! Expressions and blocks are boxed so that recursive passes keep small stack frames.

use std::borrow::Cow;

use crate::diagnostic::Span;
use crate::json;

/// Version of `schemas/ast.schema.json` that [`Module::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.1";

/// Identity and position of a node. IDs are assigned in parse order, so the same
/// source and grammar version always produce the same IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: u32,
    pub span: Span,
}

/// An identifier, normalized to NFC. `span` covers the original spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name<'a> {
    pub text: Cow<'a, str>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    I64,
    F64,
    String,
    Unit,
}

impl Type {
    pub fn as_str(self) -> &'static str {
        match self {
            Type::Bool => "Bool",
            Type::I64 => "I64",
            Type::F64 => "F64",
            Type::String => "String",
            Type::Unit => "Unit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeName {
    pub kind: Type,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module<'a> {
    pub node: Node,
    pub path: Vec<Name<'a>>,
    pub items: Vec<Item<'a>>,
    /// Comments in source order. They are not syntax nodes.
    pub comments: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item<'a> {
    Import(Import<'a>),
    Function(Function<'a>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Import<'a> {
    pub node: Node,
    pub path: Vec<Name<'a>>,
    pub alias: Option<Name<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub parameters: Vec<Parameter<'a>>,
    pub return_type: TypeName,
    pub body: Box<Block<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub type_name: TypeName,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block<'a> {
    pub node: Node,
    pub statements: Vec<Statement<'a>>,
    pub tail: Option<Box<Expr<'a>>>,
    pub(crate) height: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement<'a> {
    pub node: Node,
    pub kind: StatementKind<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind<'a> {
    Let {
        name: Name<'a>,
        annotation: Option<TypeName>,
        value: Box<Expr<'a>>,
    },
    Return(Option<Box<Expr<'a>>>),
    For {
        variable: Name<'a>,
        start: Box<Expr<'a>>,
        end: Box<Expr<'a>>,
        body: Box<Block<'a>>,
    },
    Expression(Box<Expr<'a>>),
}

/// The span of a parenthesized expression includes its parentheses.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr<'a> {
    pub node: Node,
    pub kind: ExprKind<'a>,
    pub(crate) height: usize,
}

/// Literals keep their source text; their values are the type checker's concern.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind<'a> {
    Integer(&'a str),
    Float(&'a str),
    Boolean(bool),
    String(&'a str),
    Name(Name<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
    Unary(&'a str, Box<Expr<'a>>),
    Binary(&'a str, Box<Expr<'a>>, Box<Expr<'a>>),
    If(Box<Expr<'a>>, Box<Block<'a>>, Box<Block<'a>>),
}

impl Module<'_> {
    /// Serializes the tree. Node kinds and field names are stable within a grammar version.
    pub fn to_json(&self) -> String {
        let out = &mut String::new();
        open(out, "Module", self.node);
        path(out, &self.path);
        out.push_str(",\"items\":");
        json::array(out, &self.items, |out, item| match item {
            Item::Import(i) => {
                open(out, "Import", i.node);
                path(out, &i.path);
                out.push_str(",\"alias\":");
                optional(out, i.alias.as_ref(), name);
                out.push('}');
            }
            Item::Function(f) => function(out, f),
        });
        out.push_str(",\"comments\":");
        json::array(out, &self.comments, |out, s| span(out, *s));
        out.push('}');
        std::mem::take(out)
    }
}

/// Writes the fields every node has and leaves the object open.
fn open(out: &mut String, kind: &str, node: Node) {
    json::push(
        out,
        format_args!("{{\"kind\":\"{kind}\",\"id\":{},\"span\":", node.id),
    );
    span(out, node.span);
}

fn span(out: &mut String, span: Span) {
    json::push(out, format_args!("[{},{}]", span.start, span.end));
}

fn optional<T>(out: &mut String, value: Option<T>, write: impl FnOnce(&mut String, T)) {
    match value {
        Some(value) => write(out, value),
        None => out.push_str("null"),
    }
}

fn name(out: &mut String, name: &Name) {
    out.push_str("{\"text\":");
    json::string(out, &name.text);
    out.push_str(",\"span\":");
    span(out, name.span);
    out.push('}');
}

fn path(out: &mut String, parts: &[Name]) {
    out.push_str(",\"path\":");
    json::array(out, parts, name);
}

fn type_name(out: &mut String, t: &TypeName) {
    json::push(
        out,
        format_args!("{{\"name\":\"{}\",\"span\":", t.kind.as_str()),
    );
    span(out, t.span);
    out.push('}');
}

fn function(out: &mut String, f: &Function) {
    open(out, "Function", f.node);
    out.push_str(",\"name\":");
    name(out, &f.name);
    out.push_str(",\"parameters\":");
    json::array(out, &f.parameters, |out, p| {
        open(out, "Parameter", p.node);
        out.push_str(",\"name\":");
        name(out, &p.name);
        out.push_str(",\"type\":");
        type_name(out, &p.type_name);
        out.push('}');
    });
    out.push_str(",\"return_type\":");
    type_name(out, &f.return_type);
    out.push_str(",\"body\":");
    block(out, &f.body);
    out.push('}');
}

fn block(out: &mut String, b: &Block) {
    open(out, "Block", b.node);
    out.push_str(",\"statements\":");
    json::array(out, &b.statements, statement);
    out.push_str(",\"tail\":");
    optional(out, b.tail.as_deref(), expression);
    out.push('}');
}

fn statement(out: &mut String, s: &Statement) {
    match &s.kind {
        StatementKind::Let {
            name: bound,
            annotation,
            value,
        } => {
            open(out, "Let", s.node);
            out.push_str(",\"name\":");
            name(out, bound);
            out.push_str(",\"annotation\":");
            optional(out, annotation.as_ref(), type_name);
            out.push_str(",\"value\":");
            expression(out, value);
        }
        StatementKind::Return(value) => {
            open(out, "Return", s.node);
            out.push_str(",\"value\":");
            optional(out, value.as_deref(), expression);
        }
        StatementKind::For {
            variable,
            start,
            end,
            body,
        } => {
            open(out, "For", s.node);
            out.push_str(",\"variable\":");
            name(out, variable);
            out.push_str(",\"start\":");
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

fn expression(out: &mut String, e: &Expr) {
    let literal = |out: &mut String, kind, text| {
        open(out, kind, e.node);
        out.push_str(",\"text\":");
        json::string(out, text);
    };
    match &e.kind {
        ExprKind::Integer(text) => literal(out, "Integer", text),
        ExprKind::Float(text) => literal(out, "Float", text),
        ExprKind::String(text) => literal(out, "String", text),
        ExprKind::Boolean(value) => {
            open(out, "Boolean", e.node);
            json::push(out, format_args!(",\"value\":{value}"));
        }
        ExprKind::Name(n) => {
            open(out, "Name", e.node);
            out.push_str(",\"name\":");
            name(out, n);
        }
        ExprKind::Call(callee, arguments) => {
            open(out, "Call", e.node);
            out.push_str(",\"callee\":");
            name(out, callee);
            out.push_str(",\"arguments\":");
            json::array(out, arguments, expression);
        }
        ExprKind::Unary(operator, operand) => {
            open(out, "Unary", e.node);
            json::push(
                out,
                format_args!(",\"operator\":\"{operator}\",\"operand\":"),
            );
            expression(out, operand);
        }
        ExprKind::Binary(operator, left, right) => {
            open(out, "Binary", e.node);
            json::push(out, format_args!(",\"operator\":\"{operator}\",\"left\":"));
            expression(out, left);
            out.push_str(",\"right\":");
            expression(out, right);
        }
        ExprKind::If(condition, then_block, else_block) => {
            open(out, "If", e.node);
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
