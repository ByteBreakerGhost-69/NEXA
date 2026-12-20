use crate::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    I64,
    F64,
    String,
    Unit,
}

#[derive(Debug, PartialEq)]
pub struct Name<'a> {
    pub text: &'a str,
    pub span: Span,
}

#[derive(Debug, PartialEq)]
pub struct Module<'a> {
    pub name: Vec<Name<'a>>,
    pub has_imports: bool,
    pub functions: Vec<Function<'a>>,
}

#[derive(Debug, PartialEq)]
pub struct Function<'a> {
    pub name: Name<'a>,
    pub parameters: Vec<(Name<'a>, Type)>,
    pub return_type: Type,
    pub body: Block<'a>,
}

#[derive(Debug, PartialEq)]
pub struct Block<'a> {
    pub statements: Vec<Statement<'a>>,
    pub tail: Option<Box<Expr<'a>>>,
    pub close: Span,
    /// Height of the tallest expression or nested block inside.
    pub height: usize,
}

#[derive(Debug, PartialEq)]
pub enum Statement<'a> {
    Let {
        name: Name<'a>,
        annotation: Option<Type>,
        value: Expr<'a>,
    },
    Return {
        keyword: Span,
        value: Option<Expr<'a>>,
    },
    For {
        variable: Name<'a>,
        start: Expr<'a>,
        end: Expr<'a>,
        body: Block<'a>,
    },
    Expr(Expr<'a>),
}

#[derive(Debug, PartialEq)]
pub struct Expr<'a> {
    pub kind: ExprKind<'a>,
    pub span: Span,
    pub height: usize,
}

#[derive(Debug, PartialEq)]
pub enum ExprKind<'a> {
    Integer(&'a str),
    Float(&'a str),
    Bool(bool),
    String(&'a str),
    Name(&'a str),
    Call(Name<'a>, Vec<Expr<'a>>),
    Unary(&'a str, Box<Expr<'a>>),
    Binary(&'a str, Box<Expr<'a>>, Box<Expr<'a>>),
    If(Box<Expr<'a>>, Block<'a>, Block<'a>),
}
