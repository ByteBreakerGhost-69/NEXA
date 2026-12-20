//! ADR-001 prototype: grammar v0.1 parser and primitive type checker.
//! Throwaway evidence for the host-language decision, not the NEXA compiler.

pub mod ast;
pub mod check;
mod lex;
pub mod parse;

/// Byte offsets into the source, half-open (PRD 02 section 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A verdict about the source.
    Source(Diagnostic),
    /// Something the prototype does not implement; not a verdict about the source.
    OutsidePrototype(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn error<T>(code: &'static str, message: impl Into<String>, span: Span) -> Result<T> {
    Err(Error::Source(Diagnostic {
        code,
        message: message.into(),
        span,
    }))
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_source_bytes: usize,
    /// Bounds both syntactic nesting and syntax-tree height, because parsing,
    /// checking, and dropping the tree are all recursive.
    pub max_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_source_bytes: 1 << 20,
            max_depth: 128,
        }
    }
}

/// Parses and type-checks one module.
pub fn analyze(source: &[u8], limits: Limits) -> Result<ast::Module<'_>> {
    let module = parse::parse(source, limits)?;
    check::check(&module)?;
    Ok(module)
}

/// One-based line and column, counting Unicode scalars (PRD 02 section 5.1).
pub fn line_column(source: &[u8], offset: usize) -> (usize, usize) {
    let before = String::from_utf8_lossy(&source[..offset]);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}
