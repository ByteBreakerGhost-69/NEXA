//! Recursive-descent parser for grammar v0.2 (ADR-002).

use std::borrow::Cow;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use unicode_normalization::UnicodeNormalization;

use crate::ast::{
    Arm, ArmBody, Block, Case, Enum, Expr, ExprKind, Function, Import, Item, Labels, Module, Name,
    Node, Parameter, Pattern, Record, Statement, StatementKind, TypeArgument, TypeName,
};
use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Location, Span, Stage, shorten};
use crate::lex::{Kind, Lexer, Token};
use crate::{GRAMMAR_VERSION, Limits, Options};

type Result<T> = std::result::Result<T, Box<Diagnostic>>;

/// Parses one module. Returns a complete tree or the first error, never both, so
/// rejected source cannot reach a later stage (SYN-004).
pub fn parse<'a>(source: &'a [u8], options: &Options) -> Result<Module<'a>> {
    let module = parse_syntax(source, options)?;
    reject_duplicate_names(&module)?;
    Ok(module)
}

/// Parses without checking declarations, for tools that need only valid syntax.
pub(crate) fn parse_syntax<'a>(source: &'a [u8], options: &Options) -> Result<Module<'a>> {
    if options.grammar_version != GRAMMAR_VERSION {
        return Err(Box::new(Diagnostic {
            code: Code::UnsupportedFeature,
            stage: Stage::Configuration,
            message: format!("Unsupported grammar version '{}'", options.grammar_version),
            location: Location::Unavailable("The grammar version is configured outside the source"),
            related: Vec::new(),
            limit: None,
        }));
    }
    let limits = options.limits;
    if source.len() > limits.max_source_bytes {
        let end = limits.max_source_bytes;
        let span = Span { start: end, end };
        return Err(exceeded("max_source_bytes", end as u64, span));
    }
    let start = Token {
        kind: Kind::End,
        text: "",
        span: Span { start: 0, end: 0 },
    };
    let mut parser = Parser {
        lexer: Lexer::new(source),
        current: start,
        last_end: 0,
        limits,
        started: Instant::now(),
        tokens: 0,
        nodes: 0,
        depth: 0,
    };
    parser.advance()?;
    parser.module()
}

fn exceeded(name: &'static str, configured: u64, span: Span) -> Box<Diagnostic> {
    let message = format!("Source exceeds {name} = {configured}");
    let mut d = Diagnostic::new(Code::ResourceLimit, Stage::Parse, message, span);
    d.limit = Some(ExceededLimit { name, configured });
    Box::new(d)
}

/// Functions, records, and enums share their names, because all can stand before `(`.
fn reject_duplicate_names(module: &Module) -> Result<()> {
    let mut first = HashMap::new();
    for item in &module.items {
        let (what, names) = match item {
            Item::Function(f) => ("Function", std::slice::from_ref(&f.name)),
            Item::Record(r) => ("Record", std::slice::from_ref(&r.name)),
            Item::Enum(e) => ("Enum", std::slice::from_ref(&e.name)),
            Item::Labels(l) if l.currency => ("Currency", &l.names[..]),
            Item::Labels(l) => ("Unit", &l.names[..]),
            Item::Import(_) => continue,
        };
        for name in names {
            let Some(earlier) = first.insert(&name.text, name.span) else {
                continue;
            };
            let message = format!("{what} '{}' is already declared", shorten(&name.text));
            let code = Code::DuplicateDeclaration;
            let mut d = Diagnostic::new(code, Stage::NameResolution, message, name.span);
            d.related.push((earlier, "First declaration"));
            return Err(Box::new(d));
        }
    }
    Ok(())
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    current: Token<'a>,
    /// End of the last consumed token.
    last_end: usize,
    limits: Limits,
    started: Instant,
    tokens: usize,
    nodes: usize,
    depth: usize,
}

/// What [`Parser::other_statement`] found.
enum Other<'a> {
    Statement(StatementKind<'a>, usize),
    Tail(Box<Expr<'a>>),
}

/// Whether `=` may follow: a name, or an index into or field of a name, without
/// parentheses.
fn is_target(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(name) => name.span == e.node.span,
        ExprKind::Index(array, _)
        | ExprKind::Cell { matrix: array, .. }
        | ExprKind::Member {
            object: array,
            arguments: None,
            ..
        } => {
            // Parentheses around the whole expression move its start.
            let start = e.node.span.start == array.node.span.start;
            start && matches!(&array.kind, ExprKind::Name(n) if n.span == array.node.span)
        }
        _ => false,
    }
}

const COMPARISON: u8 = 3;

fn precedence(operator: &str) -> Option<u8> {
    Some(match operator {
        "or" => 1,
        "and" => 2,
        "==" | "!=" | "<" | "<=" | ">" | ">=" => COMPARISON,
        "+" | "-" => 4,
        "*" | "/" | "%" => 5,
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn at(&self, text: &str) -> bool {
        self.current.kind == Kind::Fixed && self.current.text == text
    }

    fn fail<T>(&self, expected: &str) -> Result<T> {
        let (found, span) = if self.current.kind == Kind::End {
            let end = self.last_end;
            ("end of input".to_string(), Span { start: end, end })
        } else {
            let text = shorten(self.current.text);
            (format!("'{text}'"), self.current.span)
        };
        let message = format!("Expected {expected}, found {found}");
        Err(Diagnostic::new(Code::Parse, Stage::Parse, message, span).into())
    }

    fn advance(&mut self) -> Result<Token<'a>> {
        let token = self.current;
        self.last_end = token.span.end;
        self.current = self.lexer.next_token()?;
        if self.current.kind != Kind::End {
            self.tokens += 1;
        }
        let Limits {
            max_tokens,
            max_parse_time_ms,
            ..
        } = self.limits;
        if self.tokens > max_tokens {
            return Err(exceeded("max_tokens", max_tokens as u64, self.current.span));
        }
        if let Some(ms) = max_parse_time_ms
            && self.started.elapsed() >= Duration::from_millis(ms)
        {
            return Err(exceeded("max_parse_time_ms", ms, self.current.span));
        }
        Ok(token)
    }

    fn take(&mut self, text: &str) -> Result<Token<'a>> {
        if self.at(text) {
            self.advance()
        } else {
            self.fail(&format!("'{text}'"))
        }
    }

    fn accept(&mut self, text: &str) -> Result<bool> {
        let found = self.at(text);
        if found {
            self.advance()?;
        }
        Ok(found)
    }

    /// Creates a node from `start` to the last consumed token.
    fn node(&mut self, start: usize) -> Result<Node> {
        let end = self.last_end;
        let span = Span { start, end };
        let max = self.limits.max_ast_nodes;
        let id = u32::try_from(self.nodes).ok().filter(|_| self.nodes < max);
        let Some(id) = id else {
            return Err(exceeded("max_ast_nodes", max as u64, span));
        };
        self.nodes += 1;
        Ok(Node { id, span })
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let max = self.limits.max_nesting_depth;
        if self.depth >= max {
            let span = self.current.span;
            return Err(exceeded("max_nesting_depth", max as u64, span));
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn expr(&mut self, start: usize, kind: ExprKind<'a>) -> Result<Box<Expr<'a>>> {
        let height = 1 + match &kind {
            ExprKind::Integer(_)
            | ExprKind::Float(_)
            | ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Name(_) => 0,
            ExprKind::Call(_, arguments) => arguments.iter().map(|a| a.height).max().unwrap_or(0),
            ExprKind::Unary(_, operand) => operand.height,
            ExprKind::Binary(_, left, right) => left.height.max(right.height),
            ExprKind::If(condition, then_block, else_block) => condition
                .height
                .max(then_block.height)
                .max(else_block.height),
            ExprKind::Array { elements, .. } => {
                elements.iter().map(|e| e.height).max().unwrap_or(0)
            }
            ExprKind::Index(array, index) => array.height.max(index.height),
            ExprKind::Slice {
                array: a,
                start: b,
                end: c,
            }
            | ExprKind::Cell {
                matrix: a,
                row: b,
                column: c,
            } => a.height.max(b.height).max(c.height),
            ExprKind::Build(_, fields) => fields.iter().map(|f| f.1.height).max().unwrap_or(0),
            ExprKind::Member {
                object, arguments, ..
            } => {
                let arguments = arguments.iter().flatten().map(|a| a.height);
                arguments.max().unwrap_or(0).max(object.height)
            }
            ExprKind::Try(operand) => operand.height,
            ExprKind::Match(value, arms) => {
                let arms = arms.iter().map(|a| match &a.body {
                    ArmBody::Block(b) => b.height,
                    ArmBody::Expression(e) => e.height,
                });
                arms.max().unwrap_or(0).max(value.height)
            }
        };
        let node = self.node(start)?;
        self.check_height(height, node.span)?;
        Ok(Box::new(Expr { node, kind, height }))
    }

    fn check_height(&self, height: usize, span: Span) -> Result<()> {
        let max = self.limits.max_tree_height;
        if height > max {
            return Err(exceeded("max_tree_height", max as u64, span));
        }
        Ok(())
    }

    fn name(&mut self) -> Result<Name<'a>> {
        if self.current.kind != Kind::Identifier {
            return self.fail("identifier");
        }
        self.any_name()
    }

    /// Turns the current token into a name, whatever it is.
    fn any_name(&mut self) -> Result<Name<'a>> {
        let Token { text, span, .. } = self.advance()?;
        let text = if text.is_ascii() {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(text.nfc().collect())
        };
        Ok(Name { text, span })
    }

    fn path(&mut self) -> Result<Vec<Name<'a>>> {
        let mut parts = vec![self.name()?];
        while self.accept(".")? {
            parts.push(self.name()?);
        }
        Ok(parts)
    }

    fn type_name(&mut self) -> Result<TypeName<'a>> {
        const FIXED: [&str; 5] = ["Bool", "I64", "F64", "String", "Unit"];
        if FIXED.iter().any(|t| self.at(t)) {
            let Token { text, span, .. } = self.advance()?;
            let text = Cow::Borrowed(text);
            return Ok(TypeName {
                name: Name { text, span },
                arguments: Vec::new(),
                span,
            });
        }
        if self.current.kind != Kind::Identifier {
            return self.fail("type name");
        }
        let name = self.name()?;
        let mut arguments = Vec::new();
        if self.accept("<")? {
            arguments = self.nested(|p| {
                let mut arguments = vec![p.type_argument()?];
                while p.accept(",")? {
                    arguments.push(p.type_argument()?);
                }
                Ok(arguments)
            })?;
            self.close_type()?;
        }
        let start = name.span.start;
        Ok(TypeName {
            name,
            arguments,
            span: Span {
                start,
                end: self.last_end,
            },
        })
    }

    fn type_argument(&mut self) -> Result<TypeArgument<'a>> {
        let start = self.current.span.start;
        let mut factors = vec![("*", self.type_factor()?)];
        while self.at("*") || self.at("/") {
            let operator = self.advance()?.text;
            factors.push((operator, self.type_factor()?));
        }
        if factors.len() == 1 {
            return Ok(factors.remove(0).1);
        }
        let end = self.last_end;
        Ok(TypeArgument::Product(factors, Span { start, end }))
    }

    fn type_factor(&mut self) -> Result<TypeArgument<'a>> {
        if self.current.kind == Kind::Integer {
            let Token { text, span, .. } = self.advance()?;
            return Ok(TypeArgument::Number(text, span));
        }
        self.type_name().map(TypeArgument::Type)
    }

    /// Takes the `>` after type arguments. The lexer reads `>=` as one symbol, as in
    /// `Array<F64>= x`, so its first half is taken here.
    fn close_type(&mut self) -> Result<()> {
        if !self.at(">=") {
            if !self.at(">") {
                return self.fail("',' or '>'");
            }
            return self.advance().map(drop);
        }
        self.current.text = &self.current.text[1..];
        self.current.span.start += 1;
        self.last_end = self.current.span.start;
        Ok(())
    }

    fn module(mut self) -> Result<Module<'a>> {
        let start = self.take("module")?.span.start;
        let path = self.path()?;
        self.take(";")?;
        let mut items = Vec::new();
        while self.current.kind != Kind::End {
            items.push(if self.at("use") {
                Item::Import(self.import()?)
            } else if self.at("fn") {
                Item::Function(self.function()?)
            } else if self.at("record") {
                Item::Record(self.record()?)
            } else if self.at("enum") {
                Item::Enum(self.enumeration()?)
            } else if self.at_word("unit") || self.at_word("currency") {
                Item::Labels(self.labels()?)
            } else {
                return self.fail("'fn', 'record', 'enum', 'unit', 'currency', or 'use'");
            });
        }
        Ok(Module {
            node: self.node(start)?,
            path,
            items,
            comments: self.lexer.comments,
        })
    }

    fn import(&mut self) -> Result<Import<'a>> {
        let start = self.take("use")?.span.start;
        let path = self.path()?;
        let alias = match self.accept("as")? {
            true => Some(self.name()?),
            false => None,
        };
        self.take(";")?;
        let node = self.node(start)?;
        Ok(Import { node, path, alias })
    }

    /// Whether an ordinary name stands here that has a meaning only in this place.
    fn at_word(&self, word: &str) -> bool {
        self.current.kind == Kind::Identifier && self.current.text == word
    }

    fn labels(&mut self) -> Result<Labels<'a>> {
        let Token { text, span, .. } = self.advance()?;
        let mut names = vec![self.name()?];
        while self.accept(",")? {
            names.push(self.name()?);
        }
        self.take(";")?;
        Ok(Labels {
            node: self.node(span.start)?,
            names,
            currency: text == "currency",
        })
    }

    fn record(&mut self) -> Result<Record<'a>> {
        let start = self.take("record")?.span.start;
        let name = self.name()?;
        let (fields, trailing_comma) = self.braced(Self::parameter)?;
        Ok(Record {
            node: self.node(start)?,
            name,
            fields,
            trailing_comma,
        })
    }

    fn enumeration(&mut self) -> Result<Enum<'a>> {
        let start = self.take("enum")?.span.start;
        let name = self.name()?;
        let (cases, trailing_comma) = self.braced(|p| {
            let name = p.name()?;
            let mut types = Vec::new();
            if p.at("(") {
                types = p.list_of(Some("type name"), Self::type_name)?;
            }
            let node = p.node(name.span.start)?;
            Ok(Case { node, name, types })
        })?;
        Ok(Enum {
            node: self.node(start)?,
            name,
            cases,
            trailing_comma,
        })
    }

    /// One or more items in braces. The comma after the last one may be left out.
    fn braced<T>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<(Vec<T>, bool)> {
        self.take("{")?;
        let mut items = vec![item(self)?];
        let mut trailing_comma = self.accept(",")?;
        while trailing_comma && !self.at("}") {
            items.push(item(self)?);
            trailing_comma = self.accept(",")?;
        }
        if !self.at("}") {
            return self.fail("',' or '}'");
        }
        self.advance()?;
        Ok((items, trailing_comma))
    }

    fn parameter(&mut self) -> Result<Parameter<'a>> {
        let name = self.name()?;
        self.take(":")?;
        let type_name = self.type_name()?;
        let node = self.node(name.span.start)?;
        Ok(Parameter {
            node,
            name,
            type_name,
        })
    }

    fn function(&mut self) -> Result<Function<'a>> {
        let start = self.take("fn")?.span.start;
        let name = self.name()?;
        let parameters = self.list(Self::parameter)?;
        self.take("->")?;
        let return_type = self.type_name()?;
        let body = self.block()?;
        Ok(Function {
            node: self.node(start)?,
            name,
            parameters,
            return_type,
            body,
        })
    }

    /// A parenthesized, comma-separated list without a trailing comma.
    fn list<T>(&mut self, item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        self.list_of(None, item)
    }

    /// `required` names the item that an empty list lacks.
    fn list_of<T>(
        &mut self,
        required: Option<&str>,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        self.take("(")?;
        if let Some(what) = required
            && self.at(")")
        {
            return self.fail(what);
        }
        let mut items = Vec::new();
        if !self.at(")") {
            items.push(item(self)?);
            while self.accept(",")? {
                items.push(item(self)?);
            }
            if !self.at(")") {
                return self.fail("',' or ')'");
            }
        }
        self.take(")")?;
        Ok(items)
    }

    fn block(&mut self) -> Result<Box<Block<'a>>> {
        self.nested(Self::block_contents)
    }

    fn block_contents(&mut self) -> Result<Box<Block<'a>>> {
        let start = self.take("{")?.span.start;
        let (mut statements, mut tail, mut height) = (Vec::new(), None, 0);
        while !self.at("}") {
            let start = self.current.span.start;
            let (kind, statement_height) = if self.at("let") || self.at("var") {
                self.let_statement()?
            } else if self.at("return") {
                self.return_statement()?
            } else if self.at("for") {
                self.for_statement()?
            } else {
                match self.other_statement()? {
                    Other::Statement(kind, height) => (kind, height),
                    Other::Tail(value) => {
                        height = height.max(value.height);
                        tail = Some(value);
                        break;
                    }
                }
            };
            height = height.max(statement_height);
            let node = self.node(start)?;
            statements.push(Statement { node, kind });
        }
        self.take("}")?;
        Ok(Box::new(Block {
            node: self.node(start)?,
            statements,
            tail,
            height,
        }))
    }

    /// Parses what starts with an expression: a block's tail, an assignment, an
    /// `if`, or an expression with a semicolon.
    fn other_statement(&mut self) -> Result<Other<'a>> {
        let value = if self.at("if") || self.at("match") {
            let value = match self.at("if") {
                true => match self.if_statement()? {
                    Other::Tail(value) => value,
                    statement => return Ok(statement),
                },
                false => self.match_expression()?,
            };
            // Without a token that continues it, the expression is complete.
            let continues = self.current.kind == Kind::End
                || self.current.kind == Kind::Fixed
                    && (["}", ";", "[", ".", "?"].contains(&self.current.text)
                        || precedence(self.current.text).is_some());
            if !continues {
                let height = value.height;
                return Ok(Other::Statement(
                    StatementKind::BlockExpression(value),
                    height,
                ));
            }
            let value = self.postfix(value)?;
            self.operators(value, 1)?
        } else {
            self.expression(1)?
        };
        if self.at("}") {
            return Ok(Other::Tail(value));
        }
        if self.at("=") && is_target(&value) {
            return self.assignment(value);
        }
        if !self.at(";") {
            return self.fail("';' or '}'");
        }
        self.advance()?;
        let height = value.height;
        Ok(Other::Statement(StatementKind::Expression(value), height))
    }

    fn assignment(&mut self, target: Box<Expr<'a>>) -> Result<Other<'a>> {
        self.take("=")?;
        let value = self.expression(1)?;
        self.take(";")?;
        let height = target.height.max(value.height);
        Ok(Other::Statement(
            StatementKind::Assign { target, value },
            height,
        ))
    }

    /// Returns a tail for an `if` with `else`, which is an expression.
    fn if_statement(&mut self) -> Result<Other<'a>> {
        let keyword = self.take("if")?;
        let condition = self.nested(|p| p.expression(1))?;
        let then_block = self.block()?;
        if self.accept("else")? {
            let else_block = self.block()?;
            let kind = ExprKind::If(condition, then_block, else_block);
            return Ok(Other::Tail(self.expr(keyword.span.start, kind)?));
        }
        let height = condition.height.max(then_block.height + 1);
        self.check_height(height, keyword.span)?;
        Ok(Other::Statement(
            StatementKind::If(condition, then_block),
            height,
        ))
    }

    fn let_statement(&mut self) -> Result<(StatementKind<'a>, usize)> {
        let mutable = self.advance()?.text == "var";
        let name = self.name()?;
        let annotation = match self.accept(":")? {
            true => Some(self.type_name()?),
            false => None,
        };
        self.take("=")?;
        let value = self.expression(1)?;
        self.take(";")?;
        let height = value.height;
        let kind = StatementKind::Let {
            mutable,
            name,
            annotation,
            value,
        };
        Ok((kind, height))
    }

    fn return_statement(&mut self) -> Result<(StatementKind<'a>, usize)> {
        self.take("return")?;
        let value = match self.at(";") {
            true => None,
            false => Some(self.expression(1)?),
        };
        self.take(";")?;
        let height = value.as_ref().map_or(0, |v| v.height);
        Ok((StatementKind::Return(value), height))
    }

    fn for_statement(&mut self) -> Result<(StatementKind<'a>, usize)> {
        let keyword = self.take("for")?;
        let variable = self.name()?;
        self.take("in")?;
        let start = self.expression(1)?;
        let end = match self.accept("..")? {
            true => Some(self.expression(1)?),
            false => None,
        };
        if !self.at("{") {
            let range = end.is_none() && self.current.kind != Kind::End;
            return self.fail(if range { "'..' or '{'" } else { "'{'" });
        }
        let body = self.block()?;
        let bounds = start.height.max(end.as_ref().map_or(0, |e| e.height));
        let height = bounds.max(body.height + 1);
        self.check_height(height, keyword.span)?;
        let kind = match end {
            Some(end) => StatementKind::For {
                variable,
                start,
                end,
                body,
            },
            None => StatementKind::ForEach {
                variable,
                array: start,
                body,
            },
        };
        Ok((kind, height))
    }

    fn expression(&mut self, minimum: u8) -> Result<Box<Expr<'a>>> {
        let left = self.unary()?;
        self.operators(left, minimum)
    }

    /// Precedence climbing over the five binary levels, from a complete left operand.
    fn operators(&mut self, mut left: Box<Expr<'a>>, minimum: u8) -> Result<Box<Expr<'a>>> {
        let mut after_comparison = false;
        while self.current.kind == Kind::Fixed {
            let Some(level) = precedence(self.current.text).filter(|l| *l >= minimum) else {
                break;
            };
            if level == COMPARISON && after_comparison {
                return self.fail("end of comparison");
            }
            after_comparison = level == COMPARISON;
            let operator = self.advance()?.text;
            let right = self.expression(level + 1)?;
            let start = left.node.span.start;
            let kind = ExprKind::Binary(operator, left, right);
            left = self.expr(start, kind)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Box<Expr<'a>>> {
        if !self.at("-") && !self.at("not") {
            let operand = self.primary()?;
            return self.postfix(operand);
        }
        let operator = self.advance()?;
        let operand = self.primary()?;
        let operand = self.postfix(operand)?;
        let kind = ExprKind::Unary(operator.text, operand);
        self.expr(operator.span.start, kind)
    }

    /// Indexes, slices, fields, and `?` after a complete operand.
    fn postfix(&mut self, mut operand: Box<Expr<'a>>) -> Result<Box<Expr<'a>>> {
        while self.at("[") || self.at(".") || self.at("?") {
            let start = operand.node.span.start;
            if self.at("?") {
                self.advance()?;
                operand = self.expr(start, ExprKind::Try(operand))?;
                continue;
            }
            if self.at(".") {
                self.advance()?;
                operand = self.member(operand)?;
                continue;
            }
            self.advance()?;
            let (index, end, is_cell) = self.nested(|p| {
                let index = p.expression(1)?;
                let is_cell = p.at(",");
                let end = match p.accept("..")? || p.accept(",")? {
                    true => Some(p.expression(1)?),
                    false => None,
                };
                Ok((index, end, is_cell))
            })?;
            self.take("]")?;
            let kind = match end {
                Some(column) if is_cell => ExprKind::Cell {
                    matrix: operand,
                    row: index,
                    column,
                },
                Some(end) => ExprKind::Slice {
                    array: operand,
                    start: index,
                    end,
                },
                None => ExprKind::Index(operand, index),
            };
            operand = self.expr(start, kind)?;
        }
        Ok(operand)
    }

    fn member(&mut self, object: Box<Expr<'a>>) -> Result<Box<Expr<'a>>> {
        let start = object.node.span.start;
        let name = self.name()?;
        let arguments = match self.at("(") {
            true => Some(self.list(|p| Ok(*p.nested(|p| p.expression(1))?))?),
            false => None,
        };
        let kind = ExprKind::Member {
            object,
            name,
            arguments,
        };
        self.expr(start, kind)
    }

    /// The nested forms live in their own functions so that deep nesting does not
    /// pay for every form's locals at each level of the stack.
    fn primary(&mut self) -> Result<Box<Expr<'a>>> {
        let Token { kind, text, span } = self.current;
        let literal = match (kind, text) {
            (Kind::Integer, text) => ExprKind::Integer(text),
            (Kind::Float, text) => ExprKind::Float(text),
            (Kind::String, text) => ExprKind::String(text),
            (Kind::Fixed, "true") => ExprKind::Boolean(true),
            (Kind::Fixed, "false") => ExprKind::Boolean(false),
            (Kind::Identifier, _) => return self.name_or_call(),
            (Kind::Fixed, "(") => return self.parenthesized(),
            (Kind::Fixed, "if") => return self.if_expression(),
            (Kind::Fixed, "[") => return self.array(),
            (Kind::Fixed, "match") => return self.match_expression(),
            (Kind::Fixed, "Some" | "None" | "Ok" | "Err") => return self.name_or_call(),
            _ => return self.fail("expression"),
        };
        self.advance()?;
        self.expr(span.start, literal)
    }

    fn name_or_call(&mut self) -> Result<Box<Expr<'a>>> {
        let name = self.any_name()?;
        let start = name.span.start;
        if !self.at("(") {
            return self.expr(start, ExprKind::Name(name));
        }
        // Either every argument has a name or none does; the first one decides.
        let (mut names, mut named) = (Vec::new(), None);
        let arguments = self.list(|p| {
            let value = p.nested(|p| p.expression(1))?;
            let bare = matches!(&value.kind, ExprKind::Name(n) if n.span == value.node.span);
            let is_name = p.at("=") && bare && named != Some(false);
            if named == Some(true) && !is_name {
                return p.fail("'=' and a value");
            }
            named = Some(is_name);
            match value.kind {
                ExprKind::Name(name) if is_name => {
                    p.advance()?;
                    names.push(name);
                    Ok(*p.nested(|p| p.expression(1))?)
                }
                _ => Ok(*value),
            }
        })?;
        self.expr(
            start,
            match named {
                Some(true) => ExprKind::Build(name, names.into_iter().zip(arguments).collect()),
                _ => ExprKind::Call(name, arguments),
            },
        )
    }

    fn match_expression(&mut self) -> Result<Box<Expr<'a>>> {
        let start = self.take("match")?.span.start;
        let value = self.nested(|p| p.expression(1))?;
        let (arms, _) = self.nested(|p| p.braced(Self::arm))?;
        self.expr(start, ExprKind::Match(value, arms))
    }

    fn arm(&mut self) -> Result<Arm<'a>> {
        let start = self.current.span.start;
        let pattern = self.pattern()?;
        self.take("=>")?;
        let body = match self.at("{") {
            true => ArmBody::Block(self.block()?),
            false => ArmBody::Expression(self.expression(1)?),
        };
        let node = self.node(start)?;
        Ok(Arm {
            node,
            pattern,
            body,
        })
    }

    fn pattern(&mut self) -> Result<Pattern<'a>> {
        let start = self.current.span.start;
        let is_case = ["Some", "None", "Ok", "Err"].iter().any(|c| self.at(c));
        let name = if self.accept("_")? {
            None
        } else if is_case || self.current.kind == Kind::Identifier {
            Some(self.any_name()?)
        } else {
            return self.fail("a case or '_'");
        };
        let mut binders = Vec::new();
        if name.is_some() && self.at("(") {
            binders = self.list_of(Some("a name or '_'"), |p| match p.accept("_")? {
                true => Ok(None),
                false => p.name().map(Some),
            })?;
        }
        Ok(Pattern {
            node: self.node(start)?,
            name,
            binders,
        })
    }

    fn parenthesized(&mut self) -> Result<Box<Expr<'a>>> {
        let start = self.take("(")?.span.start;
        let mut inner = self.nested(|p| p.expression(1))?;
        let end = self.take(")")?.span.end;
        inner.node.span = Span { start, end };
        Ok(inner)
    }

    fn array(&mut self) -> Result<Box<Expr<'a>>> {
        let start = self.take("[")?.span.start;
        let (mut elements, mut trailing_comma) = (Vec::new(), false);
        while !self.at("]") {
            elements.push(*self.nested(|p| p.expression(1))?);
            trailing_comma = self.accept(",")?;
            if !trailing_comma && !self.at("]") {
                return self.fail("',' or ']'");
            }
        }
        self.advance()?;
        let kind = ExprKind::Array {
            elements,
            trailing_comma,
        };
        self.expr(start, kind)
    }

    fn if_expression(&mut self) -> Result<Box<Expr<'a>>> {
        let start = self.take("if")?.span.start;
        let condition = self.nested(|p| p.expression(1))?;
        let then_block = self.block()?;
        self.take("else")?;
        let else_block = self.block()?;
        self.expr(start, ExprKind::If(condition, then_block, else_block))
    }
}
