//! Syntax tree for grammar v0.2.
//!
//! Expressions and blocks are boxed so that recursive passes keep small stack frames.

use std::borrow::Cow;

use crate::diagnostic::Span;
use crate::json;

/// Version of `schemas/ast.schema.json` that [`Module::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.5";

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

/// A type as written. Whether it exists is the checker's concern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeName<'a> {
    pub name: Name<'a>,
    pub arguments: Vec<TypeArgument<'a>>,
    /// Covers the arguments and their brackets.
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeArgument<'a> {
    Type(TypeName<'a>),
    /// A size, or the 1 in a unit such as `1 / Second`.
    Number(&'a str, Span),
    /// A unit such as `Meter / Second`. The first operator is `*`.
    Product(Vec<(&'a str, TypeArgument<'a>)>, Span),
}

impl TypeArgument<'_> {
    pub fn span(&self) -> Span {
        match self {
            TypeArgument::Type(t) => t.span,
            TypeArgument::Number(_, span) | TypeArgument::Product(_, span) => *span,
        }
    }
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
    Record(Record<'a>),
    Enum(Enum<'a>),
    Labels(Labels<'a>),
}

/// `unit A, B;` or `currency A, B;`
#[derive(Clone, Debug, PartialEq)]
pub struct Labels<'a> {
    pub node: Node,
    pub names: Vec<Name<'a>>,
    pub currency: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub fields: Vec<Parameter<'a>>,
    /// Only the formatter uses this.
    pub trailing_comma: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enum<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub cases: Vec<Case<'a>>,
    /// Only the formatter uses this.
    pub trailing_comma: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub types: Vec<TypeName<'a>>,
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
    pub return_type: TypeName<'a>,
    pub body: Box<Block<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter<'a> {
    pub node: Node,
    pub name: Name<'a>,
    pub type_name: TypeName<'a>,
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
        /// Declared with `var`, so later statements may change it.
        mutable: bool,
        name: Name<'a>,
        annotation: Option<TypeName<'a>>,
        value: Box<Expr<'a>>,
    },
    /// The target is a name, an index into a name, or a field of a name.
    Assign {
        target: Box<Expr<'a>>,
        value: Box<Expr<'a>>,
    },
    /// An `if` without `else`.
    If(Box<Expr<'a>>, Box<Block<'a>>),
    Return(Option<Box<Expr<'a>>>),
    For {
        variable: Name<'a>,
        start: Box<Expr<'a>>,
        end: Box<Expr<'a>>,
        body: Box<Block<'a>>,
    },
    ForEach {
        variable: Name<'a>,
        array: Box<Expr<'a>>,
        body: Box<Block<'a>>,
    },
    /// An expression that ends in a block and has no semicolon.
    BlockExpression(Box<Expr<'a>>),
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
    Array {
        elements: Vec<Expr<'a>>,
        /// Only the formatter uses this.
        trailing_comma: bool,
    },
    Index(Box<Expr<'a>>, Box<Expr<'a>>),
    Slice {
        array: Box<Expr<'a>>,
        start: Box<Expr<'a>>,
        end: Box<Expr<'a>>,
    },
    /// `matrix[row, column]`
    Cell {
        matrix: Box<Expr<'a>>,
        row: Box<Expr<'a>>,
        column: Box<Expr<'a>>,
    },
    /// A call with the name of every argument, which builds a record.
    Build(Name<'a>, Vec<(Name<'a>, Expr<'a>)>),
    /// `value.name`, or a case of an enum with its values.
    Member {
        object: Box<Expr<'a>>,
        name: Name<'a>,
        arguments: Option<Vec<Expr<'a>>>,
    },
    /// `value?`
    Try(Box<Expr<'a>>),
    Match(Box<Expr<'a>>, Vec<Arm<'a>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm<'a> {
    pub node: Node,
    pub pattern: Pattern<'a>,
    pub body: ArmBody<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArmBody<'a> {
    Block(Box<Block<'a>>),
    Expression(Box<Expr<'a>>),
}

/// Without a name, the pattern is `_` and fits every case.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern<'a> {
    pub node: Node,
    pub name: Option<Name<'a>>,
    /// The new variables; `None` stands for `_`.
    pub binders: Vec<Option<Name<'a>>>,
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
            Item::Labels(l) => {
                open(out, if l.currency { "Currency" } else { "Unit" }, l.node);
                out.push_str(",\"names\":");
                json::array(out, &l.names, name);
                out.push('}');
            }
            Item::Record(r) => {
                open(out, "Record", r.node);
                out.push_str(",\"name\":");
                name(out, &r.name);
                out.push_str(",\"fields\":");
                json::array(out, &r.fields, parameter);
                out.push('}');
            }
            Item::Enum(e) => {
                open(out, "Enum", e.node);
                out.push_str(",\"name\":");
                name(out, &e.name);
                out.push_str(",\"cases\":");
                json::array(out, &e.cases, |out, c| {
                    open(out, "Case", c.node);
                    out.push_str(",\"name\":");
                    name(out, &c.name);
                    out.push_str(",\"types\":");
                    json::array(out, &c.types, type_name);
                    out.push('}');
                });
                out.push('}');
            }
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
    out.push_str("{\"name\":");
    json::string(out, &t.name.text);
    out.push_str(",\"arguments\":");
    json::array(out, &t.arguments, type_argument);
    out.push_str(",\"span\":");
    span(out, t.span);
    out.push('}');
}

fn type_argument(out: &mut String, argument: &TypeArgument) {
    match argument {
        TypeArgument::Type(t) => type_name(out, t),
        TypeArgument::Number(text, at) => {
            json::push(out, format_args!("{{\"number\":\"{text}\",\"span\":"));
            span(out, *at);
            out.push('}');
        }
        TypeArgument::Product(factors, at) => {
            out.push_str("{\"factors\":");
            json::array(out, factors, |out, (operator, factor)| {
                json::push(
                    out,
                    format_args!("{{\"operator\":\"{operator}\",\"factor\":"),
                );
                type_argument(out, factor);
                out.push('}');
            });
            out.push_str(",\"span\":");
            span(out, *at);
            out.push('}');
        }
    }
}

fn parameter(out: &mut String, p: &Parameter) {
    open(out, "Parameter", p.node);
    out.push_str(",\"name\":");
    name(out, &p.name);
    out.push_str(",\"type\":");
    type_name(out, &p.type_name);
    out.push('}');
}

fn arm(out: &mut String, arm: &Arm) {
    open(out, "Arm", arm.node);
    out.push_str(",\"pattern\":");
    open(out, "Pattern", arm.pattern.node);
    out.push_str(",\"name\":");
    optional(out, arm.pattern.name.as_ref(), name);
    out.push_str(",\"binders\":");
    json::array(out, &arm.pattern.binders, |out, b| {
        optional(out, b.as_ref(), name)
    });
    out.push_str("},\"body\":");
    match &arm.body {
        ArmBody::Block(b) => block(out, b),
        ArmBody::Expression(e) => expression(out, e),
    }
    out.push('}');
}

fn function(out: &mut String, f: &Function) {
    open(out, "Function", f.node);
    out.push_str(",\"name\":");
    name(out, &f.name);
    out.push_str(",\"parameters\":");
    json::array(out, &f.parameters, parameter);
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
            mutable,
            name: bound,
            annotation,
            value,
        } => {
            open(out, if *mutable { "Var" } else { "Let" }, s.node);
            out.push_str(",\"name\":");
            name(out, bound);
            out.push_str(",\"annotation\":");
            optional(out, annotation.as_ref(), type_name);
            out.push_str(",\"value\":");
            expression(out, value);
        }
        StatementKind::Assign { target, value } => {
            open(out, "Assign", s.node);
            out.push_str(",\"target\":");
            expression(out, target);
            out.push_str(",\"value\":");
            expression(out, value);
        }
        StatementKind::If(condition, then_block) => {
            open(out, "IfStatement", s.node);
            out.push_str(",\"condition\":");
            expression(out, condition);
            out.push_str(",\"then\":");
            block(out, then_block);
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
        StatementKind::ForEach {
            variable,
            array,
            body,
        } => {
            open(out, "ForEach", s.node);
            out.push_str(",\"variable\":");
            name(out, variable);
            out.push_str(",\"array\":");
            expression(out, array);
            out.push_str(",\"body\":");
            block(out, body);
        }
        StatementKind::BlockExpression(value) => {
            open(out, "BlockStatement", s.node);
            out.push_str(",\"value\":");
            expression(out, value);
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
        ExprKind::Array { elements, .. } => {
            open(out, "Array", e.node);
            out.push_str(",\"elements\":");
            json::array(out, elements, expression);
        }
        ExprKind::Index(array, index) => {
            open(out, "Index", e.node);
            out.push_str(",\"array\":");
            expression(out, array);
            out.push_str(",\"index\":");
            expression(out, index);
        }
        ExprKind::Build(record, fields) => {
            open(out, "Build", e.node);
            out.push_str(",\"record\":");
            name(out, record);
            out.push_str(",\"fields\":");
            json::array(out, fields, |out, (field, value)| {
                out.push_str("{\"name\":");
                name(out, field);
                out.push_str(",\"value\":");
                expression(out, value);
                out.push('}');
            });
        }
        ExprKind::Member {
            object,
            name: member,
            arguments,
        } => {
            open(out, "Member", e.node);
            out.push_str(",\"object\":");
            expression(out, object);
            out.push_str(",\"name\":");
            name(out, member);
            out.push_str(",\"arguments\":");
            optional(out, arguments.as_ref(), |out, all| {
                json::array(out, all, expression);
            });
        }
        ExprKind::Try(operand) => {
            open(out, "Try", e.node);
            out.push_str(",\"operand\":");
            expression(out, operand);
        }
        ExprKind::Match(value, arms) => {
            open(out, "Match", e.node);
            out.push_str(",\"value\":");
            expression(out, value);
            out.push_str(",\"arms\":");
            json::array(out, arms, arm);
        }
        ExprKind::Cell {
            matrix,
            row,
            column,
        } => {
            open(out, "Cell", e.node);
            out.push_str(",\"matrix\":");
            expression(out, matrix);
            out.push_str(",\"row\":");
            expression(out, row);
            out.push_str(",\"column\":");
            expression(out, column);
        }
        ExprKind::Slice { array, start, end } => {
            open(out, "Slice", e.node);
            out.push_str(",\"array\":");
            expression(out, array);
            out.push_str(",\"start\":");
            expression(out, start);
            out.push_str(",\"end\":");
            expression(out, end);
        }
    }
    out.push('}');
}
