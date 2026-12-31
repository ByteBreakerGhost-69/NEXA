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
use crate::units::Units;

/// Version of `schemas/hir.schema.json` that [`Program::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.6";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    I64,
    F64,
    String,
    Unit,
    /// The type of the elements, which is never `Unit`, and the length if the checker
    /// knows it.
    Array(Arc<Type>, Option<u64>),
    /// A matrix of `F64` with its number of rows and columns, where known.
    Matrix(Option<u64>, Option<u64>),
    Option(Arc<Type>),
    /// The type of `Ok`, then that of `Err`.
    Result(Arc<(Type, Type)>),
    Record(Arc<Definition>),
    Enum(Arc<Definition>),
    /// A number of type `I64` or `F64` with a unit.
    Quantity(Arc<(Type, Units)>),
    /// An amount of the named currency.
    Currency(Arc<str>),
    /// A number from 0 to 1.
    Probability,
    Date,
    /// Converts amounts of the first currency to the second.
    ExchangeRate(Arc<(Arc<str>, Arc<str>)>),
}

/// The names of the values in an [`Type::ExchangeRate`].
pub(crate) const RATE_FIELDS: [&str; 4] = ["from", "to", "date", "source"];

/// A record, which has one case with named fields, or an enum.
#[derive(Clone, Debug)]
pub struct Definition {
    pub name: String,
    pub cases: Vec<Case>,
    /// See [`Type::size`]. Kept, because definitions may use each other many times.
    size: u64,
}

impl Definition {
    pub(crate) fn new(name: String, cases: Vec<Case>) -> Self {
        let add = |c: &Case| {
            let sizes = c.values.iter().map(|v| v.0.size());
            sizes.fold(1, u64::saturating_add)
        };
        // The number of cases counts as well, which bounds the search for one.
        let size = cases.iter().map(add).max().unwrap_or(1);
        let size = size.max(cases.len() as u64);
        Definition { name, cases, size }
    }
}

/// Names are unique in a module, so they identify a definition.
impl PartialEq for Definition {
    fn eq(&self, other: &Definition) -> bool {
        self.name == other.name
    }
}

impl Eq for Definition {}

#[derive(Clone, Debug)]
pub struct Case {
    /// Empty for a record.
    pub name: String,
    /// The type and, in a record, the name of each value.
    pub values: Vec<(Type, String)>,
}

impl Type {
    /// Whether values of this type share storage, so that copies matter (ADR-003).
    pub(crate) fn is_shared(&self) -> bool {
        !matches!(
            self,
            Type::Bool
                | Type::I64
                | Type::F64
                | Type::String
                | Type::Unit
                | Type::Quantity(_)
                | Type::Currency(_)
                | Type::Probability
                | Type::Date
        )
    }

    pub(crate) fn array(element: Type) -> Type {
        Type::Array(Arc::new(element), None)
    }

    /// The same type without the sizes of arrays and matrices.
    pub fn without_sizes(&self) -> Type {
        match self {
            Type::Array(element, _) => Type::array(element.without_sizes()),
            Type::Matrix(..) => Type::Matrix(None, None),
            Type::Option(value) => Type::Option(Arc::new(value.without_sizes())),
            Type::Result(types) => {
                let types = (types.0.without_sizes(), types.1.without_sizes());
                Type::Result(Arc::new(types))
            }
            other => other.clone(),
        }
    }

    /// Combines two types that may differ in sizes. Where they do, `size` decides.
    /// Gives nothing if they differ in anything else.
    fn merge(&self, other: &Type, size: &mut dyn FnMut(Size, Size) -> Size) -> Option<Type> {
        Some(match (self, other) {
            (Type::Array(a, n), Type::Array(b, m)) => {
                Type::Array(Arc::new(a.merge(b, size)?), size(*n, *m))
            }
            (Type::Matrix(a, b), Type::Matrix(c, d)) => Type::Matrix(size(*a, *c), size(*b, *d)),
            (Type::Option(a), Type::Option(b)) => Type::Option(Arc::new(a.merge(b, size)?)),
            (Type::Result(a), Type::Result(b)) => {
                let types = (a.0.merge(&b.0, size)?, a.1.merge(&b.1, size)?);
                Type::Result(Arc::new(types))
            }
            (a, b) => (a == b).then(|| a.clone())?,
        })
    }

    /// The type of a value that has one of two types: sizes that differ are forgotten.
    pub(crate) fn join(&self, other: &Type) -> Option<Type> {
        self.merge(other, &mut |a, b| if a == b { a } else { None })
    }

    /// Whether a value of type `self` can stand where `expected` is required. A known
    /// size may be forgotten.
    pub(crate) fn fits(&self, expected: &Type) -> bool {
        self.join(expected).as_ref() == Some(expected)
    }

    /// Two sizes that are both known and differ, if the types differ only in sizes.
    pub(crate) fn conflict(&self, other: &Type) -> Option<(u64, u64)> {
        let mut found = None;
        self.merge(other, &mut |a, b| {
            if let (Some(a), Some(b)) = (a, b)
                && a != b
            {
                found.get_or_insert((a, b));
            }
            a
        })?;
        found
    }

    /// The type that holds the values of this one while a program runs. Units and
    /// currencies exist only for the checker.
    pub(crate) fn stored(&self) -> Type {
        match self {
            Type::Quantity(quantity) => quantity.0.clone(),
            Type::Currency(_) | Type::Probability => Type::F64,
            Type::Date => Type::I64,
            Type::Option(value) => Type::Option(Arc::new(value.stored())),
            other => other.clone(),
        }
    }

    /// The cases of an `Option`, `Result`, or enum.
    pub(crate) fn case_names(&self) -> Option<Vec<&str>> {
        match self {
            Type::Option(_) => Some(vec!["None", "Some"]),
            Type::Result(_) => Some(vec!["Ok", "Err"]),
            Type::Enum(definition) => Some(definition.cases.iter().map(|c| &*c.name).collect()),
            _ => None,
        }
    }

    /// The types of the values in a case.
    pub(crate) fn case_values(&self, case: u32) -> Vec<Type> {
        match (self, case) {
            (Type::Option(value), 1) => vec![(**value).clone()],
            (Type::Result(types), 0) => vec![types.0.clone()],
            (Type::Result(types), 1) => vec![types.1.clone()],
            (Type::ExchangeRate(pair), _) => vec![
                Type::Currency(pair.0.clone()),
                Type::Currency(pair.1.clone()),
                Type::Date,
                Type::String,
            ],
            (Type::Record(definition) | Type::Enum(definition), _) => {
                let values = definition.cases[case as usize].values.iter();
                values.map(|v| v.0.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// How many single values a value of this type can contain at most, where an
    /// array counts as one. Shared parts count each time.
    pub(crate) fn size(&self) -> u64 {
        match self {
            Type::Option(value) => value.size().saturating_add(1),
            Type::Result(types) => types.0.size().max(types.1.size()).saturating_add(1),
            Type::Record(definition) | Type::Enum(definition) => definition.size,
            Type::ExchangeRate(_) => 5,
            _ => 1,
        }
    }
}

type Size = Option<u64>;

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Type::Bool => f.write_str("Bool"),
            Type::I64 => f.write_str("I64"),
            Type::F64 => f.write_str("F64"),
            Type::String => f.write_str("String"),
            Type::Unit => f.write_str("Unit"),
            Type::Array(element, None) => write!(f, "Array<{element}>"),
            Type::Array(element, Some(length)) => write!(f, "Array<{element}, {length}>"),
            Type::Matrix(None, None) => f.write_str("Matrix<F64>"),
            Type::Matrix(rows, columns) => {
                let size = |n: &Option<u64>| n.map_or("?".to_string(), |n| n.to_string());
                write!(f, "Matrix<F64, {}, {}>", size(rows), size(columns))
            }
            Type::Option(value) => write!(f, "Option<{value}>"),
            Type::Result(types) => write!(f, "Result<{}, {}>", types.0, types.1),
            Type::Record(definition) | Type::Enum(definition) => f.write_str(&definition.name),
            Type::Quantity(quantity) => write!(f, "Quantity<{}, {}>", quantity.0, quantity.1),
            Type::Currency(name) => write!(f, "Currency<{name}>"),
            Type::Probability => f.write_str("Probability"),
            Type::Date => f.write_str("Date"),
            Type::ExchangeRate(pair) => write!(f, "ExchangeRate<{}, {}>", pair.0, pair.1),
        }
    }
}

/// Index into [`Program::functions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionId(pub u32);

/// Index into [`Function::locals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

/// Which changes to arithmetic an implementation may make (PRD 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumericMode {
    /// None: operations are not reordered, fused, or approximated.
    Strict,
}

impl NumericMode {
    pub fn as_str(self) -> &'static str {
        match self {
            NumericMode::Strict => "strict",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub module: String,
    /// Every later form of the program must keep this mode (NUM-002).
    pub numeric_mode: NumericMode,
    /// The records and enums, in source order.
    pub types: Vec<Type>,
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
    /// Replaces a `var` or one part of it. An index is evaluated before the value.
    Assign {
        local: LocalId,
        part: Part,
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
pub enum Part {
    Whole,
    Element(Box<Expr>),
    /// Row and column of a matrix.
    Cell(Box<Expr>, Box<Expr>),
    /// Position of a field in its record.
    Field(u32),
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
    /// Works element by element when an operand is an array. The result is missing
    /// where an operand is.
    Arithmetic(Arithmetic, Box<Expr>, Box<Expr>),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    Logic(Logic, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Block>, Box<Block>),
    /// Builds a record or a case. Values are evaluated in the order given here, and
    /// `positions` tells where each one belongs.
    Construct {
        case: u32,
        positions: Vec<u32>,
        values: Vec<Expr>,
    },
    Field(Box<Expr>, u32),
    /// Gives a value another type that is stored in the same way, such as a unit.
    Tag(Box<Expr>),
    /// Checks that an array or matrix has the sizes of this expression's type.
    Fit(Box<Expr>),
    /// The matrix, the row, and the column.
    Cell(Box<Expr>, Box<Expr>, Box<Expr>),
    /// Takes the value of `Some` or `Ok`. For the other case, returns from the
    /// function, whose return type is given.
    Try(Box<Expr>, Type),
    /// The first arm that fits runs. Together, the arms fit every case.
    Match(Box<Expr>, Vec<Arm>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    /// `None` fits every case.
    pub case: Option<u32>,
    /// The variable for each value of the case, if it has one.
    pub binders: Vec<Option<LocalId>>,
    pub body: Block,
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
    Present,
    CountMissing,
    FillMissing,
    ValueOr,
    /// Checks that a number lies between 0 and 1.
    Probability,
    Date,
    /// Checks the values of an exchange rate that has been built.
    ExchangeRate,
    Convert,
    Matrix,
    Column,
    RowCount,
    ColumnCount,
    Multiply,
    Abs,
    Sqrt,
    Exp,
    Log,
    Power,
    Floor,
    Ceiling,
    Round,
    ToI64,
    IsNan,
    Transpose,
    LeastSquares,
    Inverse,
}

impl Builtin {
    pub const ALL: [Builtin; 31] = [
        Builtin::Length,
        Builtin::Push,
        Builtin::Repeat,
        Builtin::Sum,
        Builtin::ToF64,
        Builtin::Present,
        Builtin::CountMissing,
        Builtin::FillMissing,
        Builtin::ValueOr,
        Builtin::Probability,
        Builtin::Date,
        Builtin::ExchangeRate,
        Builtin::Convert,
        Builtin::Matrix,
        Builtin::Column,
        Builtin::RowCount,
        Builtin::ColumnCount,
        Builtin::Multiply,
        Builtin::Abs,
        Builtin::Sqrt,
        Builtin::Exp,
        Builtin::Log,
        Builtin::Power,
        Builtin::Floor,
        Builtin::Ceiling,
        Builtin::Round,
        Builtin::ToI64,
        Builtin::IsNan,
        Builtin::Transpose,
        Builtin::LeastSquares,
        Builtin::Inverse,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Length => "length",
            Builtin::Push => "push",
            Builtin::Repeat => "repeat",
            Builtin::Sum => "sum",
            Builtin::ToF64 => "to_f64",
            Builtin::Present => "present",
            Builtin::CountMissing => "count_missing",
            Builtin::FillMissing => "fill_missing",
            Builtin::ValueOr => "value_or",
            Builtin::Probability => "Probability",
            Builtin::Date => "Date",
            Builtin::ExchangeRate => "ExchangeRate",
            Builtin::Convert => "convert",
            Builtin::Matrix => "Matrix",
            Builtin::Column => "column",
            Builtin::RowCount => "row_count",
            Builtin::ColumnCount => "column_count",
            Builtin::Multiply => "multiply",
            Builtin::Abs => "abs",
            Builtin::Sqrt => "sqrt",
            Builtin::Exp => "exp",
            Builtin::Log => "log",
            Builtin::Power => "power",
            Builtin::Floor => "floor",
            Builtin::Ceiling => "ceiling",
            Builtin::Round => "round",
            Builtin::ToI64 => "to_i64",
            Builtin::IsNan => "is_nan",
            Builtin::Transpose => "transpose",
            Builtin::LeastSquares => "least_squares",
            Builtin::Inverse => "inverse",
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
        let mode = self.numeric_mode.as_str();
        json::push(&mut out, format_args!(",\"numeric_mode\":\"{mode}\""));
        out.push_str(",\"types\":");
        json::array(&mut out, &self.types, definition);
        out.push_str(",\"functions\":");
        let functions = self.functions.iter().enumerate();
        json::array(&mut out, functions, |out, (i, f)| function(out, i, f));
        out.push('}');
        out
    }
}

fn definition(out: &mut String, ty: &Type) {
    let (kind, definition) = match ty {
        Type::Record(definition) => ("Record", definition),
        Type::Enum(definition) => ("Enum", definition),
        other => unreachable!("{other} is not defined in a module"),
    };
    json::push(out, format_args!("{{\"kind\":\"{kind}\",\"name\":"));
    json::string(out, &definition.name);
    out.push_str(",\"cases\":");
    json::array(out, &definition.cases, |out, case| {
        out.push_str("{\"name\":");
        json::string(out, &case.name);
        out.push_str(",\"values\":");
        json::array(out, &case.values, |out, (ty, name)| {
            out.push_str("{\"name\":");
            json::string(out, name);
            json::push(out, format_args!(",\"type\":\"{ty}\"}}"));
        });
        out.push('}');
    });
    out.push('}');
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
        StatementKind::Assign { local, part, value } => {
            open(out, "Assign", s.node);
            json::push(out, format_args!(",\"local\":{},\"index\":", local.0));
            match part {
                Part::Element(index) => expression(out, index),
                Part::Cell(..) | Part::Whole | Part::Field(_) => out.push_str("null"),
            }
            out.push_str(",\"cell\":");
            match part {
                Part::Cell(row, column) => {
                    json::array(out, [row, column], |out, e| expression(out, e));
                }
                _ => out.push_str("null"),
            }
            out.push_str(",\"field\":");
            match part {
                Part::Field(field) => json::push(out, format_args!("{field}")),
                _ => out.push_str("null"),
            }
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
        ExprKind::Construct {
            case,
            positions,
            values,
        } => {
            open_expression(out, "Construct", e);
            json::push(out, format_args!(",\"case\":{case},\"positions\":"));
            json::array(out, positions, |out, p| {
                json::push(out, format_args!("{p}"));
            });
            out.push_str(",\"operands\":");
            json::array(out, values, expression);
        }
        ExprKind::Field(record, field) => {
            open_expression(out, "Field", e);
            json::push(out, format_args!(",\"field\":{field},\"operands\":["));
            expression(out, record);
            out.push(']');
        }
        ExprKind::Try(operand, _) => operation(out, "Try", e, &[operand]),
        ExprKind::Tag(operand) => operation(out, "Tag", e, &[operand]),
        ExprKind::Fit(operand) => operation(out, "Fit", e, &[operand]),
        ExprKind::Cell(matrix, row, column) => {
            operation(out, "Cell", e, &[matrix, row, column]);
        }
        ExprKind::Match(value, arms) => {
            open_expression(out, "Match", e);
            out.push_str(",\"value\":");
            expression(out, value);
            out.push_str(",\"arms\":");
            json::array(out, arms, |out, arm| {
                out.push_str("{\"case\":");
                match arm.case {
                    Some(case) => json::push(out, format_args!("{case}")),
                    None => out.push_str("null"),
                }
                out.push_str(",\"binders\":");
                json::array(out, &arm.binders, |out, binder| match binder {
                    Some(local) => json::push(out, format_args!("{}", local.0)),
                    None => out.push_str("null"),
                });
                out.push_str(",\"body\":");
                block(out, &arm.body);
                out.push('}');
            });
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
