//! Canonical formatter for grammar v0.1 (PRD 02 section 6).
//!
//! The output is the original token sequence with new whitespace between tokens.
//! The syntax tree only decides where lines start, so formatting cannot change
//! what the source means.

use std::collections::HashMap;

use crate::Options;
use crate::ast::{Block, Expr, ExprKind, Item, Module, Statement, StatementKind};
use crate::diagnostic::{Diagnostic, Span};
use crate::lex::{Kind, Lexer, Token};
use crate::parse::parse_syntax;

const INDENT: &str = "  ";

/// Formats one module, or returns the first syntax error and no text at all.
pub fn format(source: &[u8], options: &Options) -> Result<String, Box<Diagnostic>> {
    let module = parse_syntax(source, options)?;
    let mut layout = Layout {
        comments: &module.comments,
        lines: HashMap::new(),
    };
    layout.module(&module);

    let mut lexer = Lexer::new(source);
    // Valid UTF-8 is certain: the parser has accepted the source.
    let source = std::str::from_utf8(source).unwrap_or_default();
    let mut printer = Printer {
        source,
        out: String::with_capacity(source.len() + source.len() / 4),
        comments: module.comments.iter().copied().peekable(),
        previous: None,
        end: 0,
        level: 0,
        at_block_start: false,
        after_unary_minus: false,
    };
    loop {
        let token = lexer.next_token()?;
        if token.kind == Kind::End {
            return Ok(printer.finish(token.span.start));
        }
        printer.token(token, layout.lines.get(&token.span.start).copied());
    }
}

/// Describes a token that starts a line.
#[derive(Clone, Copy)]
struct Line {
    level: usize,
    /// Requires a blank line above, or above the comments that lead to the token.
    separated: bool,
    closes_block: bool,
}

/// Finds the tokens that start a line, keyed by their byte offset.
struct Layout<'m> {
    comments: &'m [Span],
    lines: HashMap<usize, Line>,
}

impl Layout<'_> {
    fn start_line(&mut self, offset: usize, level: usize, separated: bool) {
        let line = Line {
            level,
            separated,
            closes_block: false,
        };
        self.lines.insert(offset, line);
    }

    fn has_comment(&self, span: Span) -> bool {
        let next = self.comments.partition_point(|c| c.start < span.start);
        self.comments.get(next).is_some_and(|c| c.start < span.end)
    }

    fn module(&mut self, module: &Module) {
        self.start_line(module.node.span.start, 0, false);
        let mut after_import = false;
        for item in &module.items {
            match item {
                Item::Import(import) => {
                    self.start_line(import.node.span.start, 0, !after_import);
                    after_import = true;
                }
                Item::Function(function) => {
                    self.start_line(function.node.span.start, 0, true);
                    self.block(&function.body, 0);
                    after_import = false;
                }
            }
        }
    }

    /// Lays out a block over several lines, unless it is empty.
    fn block(&mut self, block: &Block, level: usize) {
        let span = block.node.span;
        if block.statements.is_empty() && block.tail.is_none() && !self.has_comment(span) {
            return;
        }
        for statement in &block.statements {
            self.start_line(statement.node.span.start, level + 1, false);
            self.statement(statement, level + 1);
        }
        if let Some(tail) = &block.tail {
            self.start_line(tail.node.span.start, level + 1, false);
            self.expression(tail, level + 1);
        }
        let line = Line {
            level,
            separated: false,
            closes_block: true,
        };
        self.lines.insert(span.end - 1, line);
    }

    fn statement(&mut self, statement: &Statement, level: usize) {
        match &statement.kind {
            StatementKind::Let { value, .. } | StatementKind::Expression(value) => {
                self.expression(value, level);
            }
            StatementKind::Return(value) => {
                if let Some(value) = value {
                    self.expression(value, level);
                }
            }
            StatementKind::For {
                start, end, body, ..
            } => {
                self.expression(start, level);
                self.expression(end, level);
                self.block(body, level);
            }
        }
    }

    fn expression(&mut self, expr: &Expr, level: usize) {
        match &expr.kind {
            ExprKind::Integer(_)
            | ExprKind::Float(_)
            | ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Name(_) => {}
            ExprKind::Call(_, arguments) => {
                for argument in arguments {
                    self.expression(argument, level);
                }
            }
            ExprKind::Unary(_, operand) => self.expression(operand, level),
            ExprKind::Binary(_, left, right) => {
                self.expression(left, level);
                self.expression(right, level);
            }
            ExprKind::If(condition, then_block, else_block) => {
                if fits_one_line(condition, then_block, else_block)
                    && !self.has_comment(expr.node.span)
                {
                    return;
                }
                self.expression(condition, level);
                self.block(then_block, level);
                self.block(else_block, level);
            }
        }
    }
}

fn fits_one_line(condition: &Expr, then_block: &Block, else_block: &Block) -> bool {
    let simple = |block: &Block| {
        let tail = block.tail.as_deref();
        block.statements.is_empty() && !tail.is_some_and(contains_if)
    };
    !contains_if(condition) && simple(then_block) && simple(else_block)
}

fn contains_if(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::If(..) => true,
        ExprKind::Call(_, arguments) => arguments.iter().any(contains_if),
        ExprKind::Unary(_, operand) => contains_if(operand),
        ExprKind::Binary(_, left, right) => contains_if(left) || contains_if(right),
        _ => false,
    }
}

struct Printer<'a, C: Iterator<Item = Span>> {
    source: &'a str,
    out: String,
    comments: std::iter::Peekable<C>,
    previous: Option<Token<'a>>,
    /// Source offset just after the last printed token or comment.
    end: usize,
    /// Level of the current line, ignoring continuation lines.
    level: usize,
    /// Nothing but a trailing comment has been printed since `{`.
    at_block_start: bool,
    after_unary_minus: bool,
}

impl<'a, C: Iterator<Item = Span>> Printer<'a, C> {
    fn token(&mut self, token: Token<'a>, line: Option<Line>) {
        let continuation = self.level + usize::from(token.text != "else");
        let comment_level = match line {
            Some(line) => line.level + usize::from(line.closes_block),
            None => continuation,
        };
        let separated = line.is_some_and(|l| l.separated);
        let after_comment =
            self.comments_before(token.span.start, comment_level, line.is_some(), separated);
        if let Some(line) = line {
            let blank = !line.closes_block
                && (self.source_has_blank_line(token.span.start)
                    || separated && after_comment != Some(Placement::OwnLine));
            self.new_line(line.level, blank);
            self.level = line.level;
        } else if after_comment.is_some() {
            self.new_line(continuation, false);
        } else if !self.after_unary_minus && self.previous.is_some_and(|p| space_between(p, token))
        {
            self.out.push(' ');
        }
        self.out.push_str(token.text);
        self.end = token.span.end;
        let after_operand = line.is_none() && self.previous.is_some_and(ends_operand);
        self.after_unary_minus = is_fixed(token, &["-"]) && !after_operand;
        self.at_block_start = token.text == "{";
        self.previous = Some(token);
    }

    fn finish(mut self, end: usize) -> String {
        self.comments_before(end, 0, true, false);
        self.out.push('\n');
        self.out
    }

    /// Prints the comments before `offset` and returns where the last one went.
    fn comments_before(
        &mut self,
        offset: usize,
        level: usize,
        keep_blank_lines: bool,
        mut separated: bool,
    ) -> Option<Placement> {
        let mut last = None;
        while let Some(comment) = self.comments.next_if(|c| c.start < offset) {
            let gap = &self.source[self.end..comment.start];
            if self.previous.is_some() && last.is_none() && !gap.contains('\n') {
                self.out.push(' ');
                last = Some(Placement::Trailing);
            } else {
                let blank = separated || self.source_has_blank_line(comment.start);
                self.new_line(level, keep_blank_lines && blank);
                self.at_block_start = false;
                separated = false;
                last = Some(Placement::OwnLine);
            }
            let text = &self.source[comment.start..comment.end];
            self.out.push_str(text.trim_end());
            self.end = comment.end;
        }
        last
    }

    fn source_has_blank_line(&self, offset: usize) -> bool {
        let gap = &self.source[self.end..offset];
        gap.bytes().filter(|b| *b == b'\n').count() > 1
    }

    fn new_line(&mut self, level: usize, blank: bool) {
        if !self.out.is_empty() {
            self.out.push('\n');
            if blank && !self.at_block_start {
                self.out.push('\n');
            }
        }
        for _ in 0..level {
            self.out.push_str(INDENT);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    Trailing,
    OwnLine,
}

fn is_fixed(token: Token, texts: &[&str]) -> bool {
    token.kind == Kind::Fixed && texts.contains(&token.text)
}

/// Whether a `-` after `token`, within one statement, is binary.
fn ends_operand(token: Token) -> bool {
    match token.kind {
        Kind::Identifier | Kind::Integer | Kind::Float | Kind::String => true,
        Kind::Fixed => is_fixed(token, &[")", "}", "true", "false"]),
        Kind::End => false,
    }
}

/// Whether two tokens on the same line are separated by a space.
fn space_between(previous: Token, next: Token) -> bool {
    if is_fixed(next, &[";", ",", ":", ")", ".", ".."]) || is_fixed(previous, &["(", ".", ".."]) {
        return false;
    }
    if is_fixed(next, &["("]) && previous.kind == Kind::Identifier {
        return false;
    }
    !(is_fixed(previous, &["{"]) && is_fixed(next, &["}"]))
}
