//! Canonical formatter for grammar v0.2 (PRD 02 section 6).
//!
//! The output is the original token sequence with new whitespace between tokens.
//! The syntax tree only decides where lines start, so formatting cannot change
//! what the source means.

use std::collections::HashMap;

use crate::Options;
use crate::ast::{
    ArmBody, Block, Expr, ExprKind, Item, Module, Statement, StatementKind, TypeName,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::lex::{Kind, Lexer, Token};
use crate::parse::parse_syntax;

const INDENT: &str = "  ";

/// Formats one module, or returns the first syntax error and no text at all.
pub fn format(source: &[u8], options: &Options) -> Result<String, Box<Diagnostic>> {
    let module = parse_syntax(source, options)?;
    let mut lexer = Lexer::new(source);
    // Valid UTF-8 is certain: the parser has accepted the source.
    let source = std::str::from_utf8(source).unwrap_or_default();
    let mut layout = Layout {
        source,
        comments: &module.comments,
        lines: HashMap::new(),
        types: Vec::new(),
    };
    layout.module(&module);
    let mut types = layout.types.into_iter().peekable();
    let mut printer = Printer {
        source,
        out: String::with_capacity(source.len() + source.len() / 4),
        comments: module.comments.iter().copied().peekable(),
        previous: None,
        previous_in_type: false,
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
        while types.next_if(|t| t.end <= token.span.start).is_some() {}
        let in_type = types.peek().is_some_and(|t| t.start <= token.span.start);
        let line = layout.lines.get(&token.span.start).copied();
        if !in_type || token.text != ">=" {
            printer.token(token, line, in_type);
            continue;
        }
        // `Array<F64>= x` has two symbols that the lexer reads as one.
        let middle = token.span.start + 1;
        let (mut close, mut equals) = (token, token);
        (close.text, close.span.end) = (&token.text[..1], middle);
        (equals.text, equals.span.start) = (&token.text[1..], middle);
        printer.token(close, line, true);
        printer.token(equals, None, false);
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
    source: &'m str,
    comments: &'m [Span],
    lines: HashMap<usize, Line>,
    /// Types with arguments, in source order and without the types inside them.
    types: Vec<Span>,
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
        let (mut after_import, mut after_labels) = (false, false);
        for item in &module.items {
            let follows_labels = std::mem::take(&mut after_labels);
            match item {
                Item::Import(import) => {
                    self.start_line(import.node.span.start, 0, !after_import);
                    after_import = true;
                }
                Item::Function(function) => {
                    self.start_line(function.node.span.start, 0, true);
                    for parameter in &function.parameters {
                        self.type_name(&parameter.type_name);
                    }
                    self.type_name(&function.return_type);
                    self.block(&function.body, 0);
                    after_import = false;
                }
                Item::Labels(labels) => {
                    // Declarations of units and currencies may stand together.
                    self.start_line(labels.node.span.start, 0, !follows_labels);
                    after_import = false;
                    after_labels = true;
                    continue;
                }
                Item::Record(record) => {
                    self.start_line(record.node.span.start, 0, true);
                    let types = record.fields.iter().map(|f| &f.type_name);
                    types.for_each(|t| self.type_name(t));
                    let starts = record.fields.iter().map(|f| f.node.span.start);
                    self.members(record.node.span, starts.collect(), record.trailing_comma);
                    after_import = false;
                }
                Item::Enum(e) => {
                    self.start_line(e.node.span.start, 0, true);
                    let types = e.cases.iter().flat_map(|c| &c.types);
                    types.for_each(|t| self.type_name(t));
                    let starts = e.cases.iter().map(|c| c.node.span.start);
                    self.members(e.node.span, starts.collect(), e.trailing_comma);
                    after_import = false;
                }
            }
        }
    }

    /// Fields or cases stand on one line, or on one line each after a trailing comma.
    fn members(&mut self, span: Span, starts: Vec<usize>, trailing_comma: bool) {
        if !trailing_comma && !self.has_comment(span) {
            return;
        }
        for start in starts {
            self.start_line(start, 1, false);
        }
        self.close(span.end - 1, 0);
    }

    fn close(&mut self, offset: usize, level: usize) {
        let line = Line {
            level,
            separated: false,
            closes_block: true,
        };
        self.lines.insert(offset, line);
    }

    fn type_name(&mut self, type_name: &TypeName) {
        if !type_name.arguments.is_empty() {
            self.types.push(type_name.span);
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
            StatementKind::Let {
                annotation, value, ..
            } => {
                if let Some(annotation) = annotation {
                    self.type_name(annotation);
                }
                self.expression(value, level);
            }
            StatementKind::Expression(value) | StatementKind::BlockExpression(value) => {
                self.expression(value, level);
            }
            StatementKind::Assign { target, value } => {
                self.expression(target, level);
                self.expression(value, level);
            }
            StatementKind::If(condition, then_block) => {
                self.expression(condition, level);
                self.block(then_block, level);
            }
            StatementKind::ForEach { array, body, .. } => {
                self.expression(array, level);
                self.block(body, level);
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
            ExprKind::Array {
                elements,
                trailing_comma,
            } => self.array(expr.node.span, elements, *trailing_comma, level),
            ExprKind::Index(array, index) => {
                self.expression(array, level);
                self.expression(index, level);
            }
            ExprKind::Slice { array, start, end } => {
                self.expression(array, level);
                self.expression(start, level);
                self.expression(end, level);
            }
            ExprKind::Cell {
                matrix,
                row,
                column,
            } => {
                self.expression(matrix, level);
                self.expression(row, level);
                self.expression(column, level);
            }
            ExprKind::Build(_, fields) => {
                for (_, value) in fields {
                    self.expression(value, level);
                }
            }
            ExprKind::Member {
                object, arguments, ..
            } => {
                self.expression(object, level);
                for argument in arguments.iter().flatten() {
                    self.expression(argument, level);
                }
            }
            ExprKind::Try(operand) => self.expression(operand, level),
            ExprKind::Match(value, arms) => {
                self.expression(value, level);
                for arm in arms {
                    self.start_line(arm.node.span.start, level + 1, false);
                    match &arm.body {
                        ArmBody::Block(body) => self.block(body, level + 1),
                        ArmBody::Expression(body) => self.expression(body, level + 1),
                    }
                }
                // Parentheses may widen the span, so the brace is searched for.
                let inside = &self.source[..expr.node.span.end];
                let brace = inside.rfind('}').expect("a match ends with a brace");
                self.close(brace, level);
            }
        }
    }

    /// With a trailing comma, the brackets stand on their own lines, and the source
    /// decides which elements share a line, so that rows of data stay rows.
    fn array(&mut self, span: Span, elements: &[Expr], trailing_comma: bool, level: usize) {
        if !trailing_comma {
            for element in elements {
                self.expression(element, level);
            }
            return;
        }
        let mut end = None;
        for element in elements {
            let Span { start, .. } = element.node.span;
            if end.is_none_or(|end| self.source[end..start].contains('\n')) {
                self.start_line(start, level + 1, false);
            }
            self.expression(element, level + 1);
            end = Some(element.node.span.end);
        }
        let line = Line {
            level,
            separated: false,
            closes_block: true,
        };
        // Parentheses may widen the span, so the bracket is searched for.
        let inside = &self.source[..span.end];
        let bracket = inside.rfind(']').expect("an array ends with a bracket");
        self.lines.insert(bracket, line);
    }
}

fn fits_one_line(condition: &Expr, then_block: &Block, else_block: &Block) -> bool {
    let simple = |block: &Block| {
        let tail = block.tail.as_deref();
        block.statements.is_empty() && !tail.is_some_and(needs_lines)
    };
    !needs_lines(condition) && simple(then_block) && simple(else_block)
}

/// Whether an expression contains an `if` or an array over several lines.
fn needs_lines(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::If(..) | ExprKind::Match(..) => true,
        ExprKind::Build(_, fields) => fields.iter().any(|f| needs_lines(&f.1)),
        ExprKind::Member {
            object, arguments, ..
        } => needs_lines(object) || arguments.iter().flatten().any(needs_lines),
        ExprKind::Try(operand) => needs_lines(operand),
        ExprKind::Cell {
            matrix,
            row,
            column,
        } => needs_lines(matrix) || needs_lines(row) || needs_lines(column),
        ExprKind::Call(_, arguments) => arguments.iter().any(needs_lines),
        ExprKind::Unary(_, operand) => needs_lines(operand),
        ExprKind::Binary(_, left, right) => needs_lines(left) || needs_lines(right),
        ExprKind::Array {
            elements,
            trailing_comma,
        } => *trailing_comma || elements.iter().any(needs_lines),
        ExprKind::Index(array, index) => needs_lines(array) || needs_lines(index),
        ExprKind::Slice { array, start, end } => {
            needs_lines(array) || needs_lines(start) || needs_lines(end)
        }
        ExprKind::Integer(_)
        | ExprKind::Float(_)
        | ExprKind::Boolean(_)
        | ExprKind::String(_)
        | ExprKind::Name(_) => false,
    }
}

struct Printer<'a, C: Iterator<Item = Span>> {
    source: &'a str,
    out: String,
    comments: std::iter::Peekable<C>,
    previous: Option<Token<'a>>,
    previous_in_type: bool,
    /// Source offset just after the last printed token or comment.
    end: usize,
    /// Level of the current line, ignoring continuation lines.
    level: usize,
    /// Nothing but a trailing comment has been printed since `{` or `[`.
    at_block_start: bool,
    after_unary_minus: bool,
}

impl<'a, C: Iterator<Item = Span>> Printer<'a, C> {
    fn token(&mut self, token: Token<'a>, line: Option<Line>, in_type: bool) {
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
        } else if !self.after_unary_minus
            && !(in_type && is_fixed(token, &["<", ">"]))
            && !(self.previous_in_type && self.previous.is_some_and(|p| p.text == "<"))
            && self.previous.is_some_and(|p| space_between(p, token))
        {
            self.out.push(' ');
        }
        self.out.push_str(token.text);
        self.end = token.span.end;
        let after_operand = line.is_none() && self.previous.is_some_and(ends_operand);
        self.after_unary_minus = is_fixed(token, &["-"]) && !after_operand;
        self.at_block_start = is_fixed(token, &["{", "["]);
        self.previous = Some(token);
        self.previous_in_type = in_type;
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
        Kind::Fixed => is_fixed(token, &[")", "]", "}", "true", "false", "?", "None"]),
        Kind::End => false,
    }
}

/// Whether two tokens on the same line are separated by a space.
fn space_between(previous: Token, next: Token) -> bool {
    if is_fixed(next, &[";", ",", ":", ")", "]", ".", "..", "?"])
        || is_fixed(previous, &["(", "[", ".", ".."])
    {
        return false;
    }
    let callable = previous.kind == Kind::Identifier || is_fixed(previous, &["Some", "Ok", "Err"]);
    if is_fixed(next, &["("]) && callable {
        return false;
    }
    // After an operand, `[` is an index; elsewhere it starts an array.
    if is_fixed(next, &["["]) && ends_operand(previous) {
        return false;
    }
    !(is_fixed(previous, &["{"]) && is_fixed(next, &["}"]))
}
