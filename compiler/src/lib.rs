//! NEXA compiler front end for grammar v0.1 (PRD 02).
//!
//! Lexing and parsing are local and deterministic: no model, network, or file access.

pub mod ast;
mod check;
pub mod diagnostic;
mod format;
pub mod hir;
mod json;
mod lex;
mod parse;

pub use check::check;
pub use diagnostic::{Code, Diagnostic, Location, Span, Stage};
pub use format::format;
pub use parse::parse;

pub const GRAMMAR_VERSION: &str = "0.1";
pub const PARSER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Host-configured resource limits (PRD 02 section 5.2).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_source_bytes: usize,
    pub max_tokens: usize,
    pub max_nesting_depth: usize,
    pub max_tree_height: usize,
    pub max_ast_nodes: usize,
    /// `None` keeps the outcome independent of machine speed.
    pub max_parse_time_ms: Option<u64>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_source_bytes: 4 << 20,
            max_tokens: 1_000_000,
            // Debug builds must parse this deep on a 1 MiB stack, with margin.
            max_nesting_depth: 64,
            max_tree_height: 256,
            max_ast_nodes: 1_000_000,
            max_parse_time_ms: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options<'o> {
    pub grammar_version: &'o str,
    pub limits: Limits,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            grammar_version: GRAMMAR_VERSION,
            limits: Limits::default(),
        }
    }
}

/// One-based line and column, counting Unicode scalar values (PRD 02 section 5.1).
/// `offset` must be a span boundary within `source`.
pub fn line_column(source: &[u8], offset: usize) -> (usize, usize) {
    let before = String::from_utf8_lossy(&source[..offset]);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}
