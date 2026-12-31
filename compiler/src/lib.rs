//! NEXA compiler front end and reference interpreter for grammar v0.2 (PRD 02).
//!
//! Everything here is local and deterministic: no model, network, or file access.

use std::sync::atomic::AtomicBool;

mod array;
pub mod ast;
mod bits;
mod check;
mod date;
pub mod diagnostic;
mod elementary;
mod execute;
mod format;
pub mod hir;
mod interpret;
mod json;
mod last_use;
mod lex;
mod linear;
mod matrix;
mod parse;
mod report;
mod units;
mod value;

pub use array::Array;
pub use check::check;
pub use diagnostic::{Code, Diagnostic, Location, Span, Stage};
pub use execute::{execute, execute_typed};
pub use format::format;
pub use json::string as write_json_string;
pub use matrix::Matrix;
pub use parse::parse;
pub use report::{printable, render};
pub use units::Units;
pub use value::{Composite, VALUE_SCHEMA_VERSION, Value};

pub const GRAMMAR_VERSION: &str = "0.2";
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

/// Limits on running a program (PRD 03 section 3.1).
#[derive(Clone, Copy, Debug)]
pub struct RunLimits {
    pub max_loop_iterations: u64,
    pub max_calls: u64,
    pub max_call_depth: u64,
    pub max_evaluation_depth: u64,
    pub max_variables: u64,
    /// Bounds the memory of all arrays, records, and cases that exist at the same time.
    pub max_data_bytes: u64,
}

impl Default for RunLimits {
    fn default() -> Self {
        RunLimits {
            max_loop_iterations: 100_000_000,
            max_calls: 100_000_000,
            max_call_depth: 10_000,
            max_evaluation_depth: 100_000,
            max_variables: 10_000_000,
            max_data_bytes: 1 << 30,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options<'o> {
    pub grammar_version: &'o str,
    pub limits: Limits,
    pub run_limits: RunLimits,
    /// The function to run, normally `main`.
    pub entry: &'o str,
    /// Lets the host stop a run from another thread.
    pub cancel: Option<&'o AtomicBool>,
    /// Test harness only: fails on purpose after type checking (`MVP-ICE-001`).
    pub inject_fault: bool,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            grammar_version: GRAMMAR_VERSION,
            limits: Limits::default(),
            run_limits: RunLimits::default(),
            entry: "main",
            cancel: None,
            inject_fault: false,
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
