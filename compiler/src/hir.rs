//! Typed, name-resolved program (ADR-006). Only [`crate::check`] creates it, so its
//! existence means that the source is well typed.
//!
//! Every name is an ID, every expression has a type, and every node keeps the ID
//! and span of the syntax node it came from.

use std::fmt;
use std::sync::Arc;

pub use crate::ast::Node;
use crate::diagnostic::Span;
use crate::json;

/// Version of `schemas/hir.schema.json` that [`Program::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.2";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    I64,
    F64,
    String,
    Unit,
    /// The type of the elements, which is never `Unit`.
    Array(Arc<Type>),
}

impl Type {
    /// Whether values of this type share storage, so that copies matter (ADR-003).
    pub(crate) fn is_shared(&self) -> bool {
        matches!(self, Type::Array(_))
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Type::Bool => f.write_str("Bool"),
            Type::I64 => f.write_str("I64"),
            Type::F64 => f.write_str("F64"),
            Type::String => f.write_str("String"),
            Type::Unit => f.write_str("Unit"),
            Type::Array(element) => write!(f, "Array<{element}>"),
        }
    }
}

/// Index into [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionId(pub u32);

/// Index into [`Function::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    /// Declared with `var`.
    pub mutable: bool,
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
    /// Declares a `let` or `var` variable.
    Let(LocalId, Box<Expr>),
    /// Replaces a `var`, or one element of it. The index is evaluated first.
    Assign {
        local: LocalId,
        index: Option<Box<Expr>>,
        value: Box<Expr>,
    },
    If(Box<Expr>, Box<Block>),
    Return(Option<Box<Expr>>),
    For {
        variable: LocalId,
        start: Box<Expr>,
        end: Box<Expr>,
        body: Box<Block>,
    },
    ForEach {
        variable: LocalId,
        array: Box<Expr>,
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
    String(Arc<str>),
    Local(Read),
    Call(FunctionId, Vec<Expr>),
    Builtin(Builtin, Vec<Expr>),
    Array(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    /// The array, the first index, and the index after the last.
    Slice(Box<Expr>, Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    /// Works element by element when an operand is an array.
    Arithmetic(Arithmetic, Box<Expr>, Box<Expr>),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    Logic(Logic, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Block>, Box<Block>),
}

/// A use of a variable. The two flags decide when its storage is copied, never what
/// the program means (ADR-003). They are set only for types that share storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub local: LocalId,
    /// Fetched after the other operands of the same operation.
    pub late: bool,
    /// The variable is not read again before it changes, so its value can be moved.
    pub last: bool,
}

/// Functions of the language itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Length,
    Push,
    Repeat,
    Sum,
    ToF64,
}

impl Builtin {
    pub const ALL: [Builtin; 5] = [
        Builtin::Length,
        Builtin::Push,
        Builtin::Repeat,
        Builtin::Sum,
        Builtin::ToF64,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Length => "length",
            Builtin::Push => "push",
            Builtin::Repeat => "repeat",
            Builtin::Sum => "sum",
            Builtin::ToF64 => "to_f64",
        }
    }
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
        json::push(
            out,
            format_args!(",\"type\":\"{}\",\"mutable\":{}}}", local.ty, local.mutable),
        );
    });
    json::push(
        out,
        format_args!(",\"return_type\":\"{}\",\"body\":", f.return_type),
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
        StatementKind::Assign {
            local,
            index,
            value,
        } => {
            open(out, "Assign", s.node);
            json::push(out, format_args!(",\"local\":{},\"index\":", local.0));
            optional(out, index.as_deref());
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
        StatementKind::ForEach {
            variable,
            array,
            body,
        } => {
            open(out, "ForEach", s.node);
            json::push(out, format_args!(",\"local\":{},\"array\":", variable.0));
            expression(out, array);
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
    json::push(out, format_args!(",\"type\":\"{}\"", e.ty));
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
        ExprKind::Local(Read { local, late, last }) => {
            open_expression(out, "Local", e);
            json::push(
                out,
                format_args!(",\"local\":{},\"late\":{late},\"last\":{last}", local.0),
            );
        }
        ExprKind::Builtin(builtin, arguments) => {
            open_expression(out, "Builtin", e);
            json::push(
                out,
                format_args!(",\"function\":\"{}\",\"operands\":", builtin.name()),
            );
            json::array(out, arguments, expression);
        }
        ExprKind::Array(elements) => {
            open_expression(out, "Array", e);
            out.push_str(",\"operands\":");
            json::array(out, elements, expression);
        }
        ExprKind::Index(array, index) => operation(out, "Index", e, &[array, index]),
        ExprKind::Slice(array, start, end) => operation(out, "Slice", e, &[array, start, end]),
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
