use crate::ast::{Block, Expr, ExprKind, Function, Module, Name, Statement, Type};
use crate::lex::{Kind, Lexer, Token};
use crate::{Limits, Result, Span, error};

pub fn parse(source: &[u8], limits: Limits) -> Result<Module<'_>> {
    if source.len() > limits.max_source_bytes {
        let end = limits.max_source_bytes;
        let span = Span { start: end, end };
        return error(
            "NEXA-RESOURCE-0001",
            "Source exceeds max_source_bytes",
            span,
        );
    }
    let mut lexer = Lexer::new(source);
    let current = lexer.next_token()?;
    let parser = Parser {
        lexer,
        current,
        last_end: 0,
        depth: 0,
        max_depth: limits.max_depth,
    };
    parser.module()
}

/// Tokens are lexed one at a time, so the first error in source order wins.
struct Parser<'a> {
    lexer: Lexer<'a>,
    current: Token<'a>,
    last_end: usize,
    depth: usize,
    max_depth: usize,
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
        if self.current.kind == Kind::End {
            let end = self.last_end;
            let message = format!("Expected {expected}, found end of input");
            return error("NEXA-PARSE-0001", message, Span { start: end, end });
        }
        let message = format!("Expected {expected}, found '{}'", self.current.text);
        error("NEXA-PARSE-0001", message, self.current.span)
    }

    fn advance(&mut self) -> Result<Token<'a>> {
        let token = self.current;
        self.last_end = token.span.end;
        self.current = self.lexer.next_token()?;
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

    fn name(&mut self) -> Result<Name<'a>> {
        if self.current.kind != Kind::Identifier {
            return self.fail("identifier");
        }
        let Token { text, span, .. } = self.advance()?;
        Ok(Name { text, span })
    }

    fn type_name(&mut self) -> Result<Type> {
        let found = match self.current.text {
            _ if self.current.kind != Kind::Fixed => return self.fail("type name"),
            "Bool" => Type::Bool,
            "I64" => Type::I64,
            "F64" => Type::F64,
            "String" => Type::String,
            "Unit" => Type::Unit,
            _ => return self.fail("type name"),
        };
        self.advance()?;
        Ok(found)
    }

    fn check_depth(&self, depth: usize, span: Span) -> Result<()> {
        if depth > self.max_depth {
            return error("NEXA-RESOURCE-0001", "Nesting exceeds max_depth", span);
        }
        Ok(())
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.depth += 1;
        self.check_depth(self.depth, self.current.span)?;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn qualified_name(&mut self) -> Result<Vec<Name<'a>>> {
        let mut parts = vec![self.name()?];
        while self.accept(".")? {
            parts.push(self.name()?);
        }
        Ok(parts)
    }

    fn module(mut self) -> Result<Module<'a>> {
        self.take("module")?;
        let name = self.qualified_name()?;
        self.take(";")?;
        let (mut has_imports, mut functions) = (false, Vec::new());
        while self.current.kind != Kind::End {
            if self.accept("use")? {
                has_imports = true;
                self.qualified_name()?;
                if self.accept("as")? {
                    self.name()?;
                }
                self.take(";")?;
            } else if self.at("fn") {
                functions.push(self.function()?);
            } else {
                return self.fail("declaration");
            }
        }
        Ok(Module {
            name,
            has_imports,
            functions,
        })
    }

    fn function(&mut self) -> Result<Function<'a>> {
        self.take("fn")?;
        let name = self.name()?;
        self.take("(")?;
        let mut parameters = Vec::new();
        if !self.at(")") {
            loop {
                let parameter = self.name()?;
                self.take(":")?;
                parameters.push((parameter, self.type_name()?));
                if !self.accept(",")? {
                    break;
                }
            }
        }
        self.take(")")?;
        self.take("->")?;
        Ok(Function {
            name,
            parameters,
            return_type: self.type_name()?,
            body: self.block()?,
        })
    }

    fn block(&mut self) -> Result<Block<'a>> {
        self.nested(Self::block_contents)
    }

    fn block_contents(&mut self) -> Result<Block<'a>> {
        self.take("{")?;
        let (mut statements, mut tail, mut height) = (Vec::new(), None, 0);
        while !self.at("}") {
            if self.at("let") || self.at("return") || self.at("for") {
                let (statement, statement_height) = self.keyword_statement()?;
                height = height.max(statement_height);
                statements.push(statement);
                continue;
            }
            let value = self.expression(1)?;
            height = height.max(value.height);
            if !self.accept(";")? {
                tail = Some(Box::new(value));
                break;
            }
            statements.push(Statement::Expr(value));
        }
        let close = self.take("}")?.span;
        Ok(Block {
            statements,
            tail,
            close,
            height,
        })
    }

    /// Parses `let`, `return`, or `for`, and returns the statement's height.
    fn keyword_statement(&mut self) -> Result<(Statement<'a>, usize)> {
        let keyword = self.advance()?;
        match keyword.text {
            "let" => {
                let name = self.name()?;
                let annotation = match self.accept(":")? {
                    true => Some(self.type_name()?),
                    false => None,
                };
                self.take("=")?;
                let value = self.expression(1)?;
                self.take(";")?;
                let height = value.height;
                let statement = Statement::Let {
                    name,
                    annotation,
                    value,
                };
                Ok((statement, height))
            }
            "return" => {
                let value = match self.at(";") {
                    true => None,
                    false => Some(self.expression(1)?),
                };
                self.take(";")?;
                let height = value.as_ref().map_or(0, |v| v.height);
                let keyword = keyword.span;
                Ok((Statement::Return { keyword, value }, height))
            }
            _ => {
                let variable = self.name()?;
                self.take("in")?;
                let start = self.expression(1)?;
                self.take("..")?;
                let end = self.expression(1)?;
                let body = self.block()?;
                let height = start.height.max(end.height).max(body.height + 1);
                let statement = Statement::For {
                    variable,
                    start,
                    end,
                    body,
                };
                Ok((statement, height))
            }
        }
    }

    /// Precedence climbing over the five binary levels of grammar v0.1.
    fn expression(&mut self, minimum: u8) -> Result<Expr<'a>> {
        let mut left = self.unary()?;
        let mut after_comparison = false;
        while self.current.kind == Kind::Fixed {
            let Some(level) = precedence(self.current.text).filter(|l| *l >= minimum) else {
                break;
            };
            if level == COMPARISON && after_comparison {
                return self.fail("end of comparison");
            }
            after_comparison = level == COMPARISON;
            let operator = self.advance()?;
            let right = self.expression(level + 1)?;
            let height = left.height.max(right.height) + 1;
            self.check_depth(height, operator.span)?;
            left = Expr {
                span: Span {
                    start: left.span.start,
                    end: right.span.end,
                },
                height,
                kind: ExprKind::Binary(operator.text, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr<'a>> {
        if !self.at("-") && !self.at("not") {
            return self.primary();
        }
        let operator = self.advance()?;
        let operand = self.primary()?;
        Ok(Expr {
            span: Span {
                start: operator.span.start,
                end: operand.span.end,
            },
            height: operand.height + 1,
            kind: ExprKind::Unary(operator.text, Box::new(operand)),
        })
    }

    fn primary(&mut self) -> Result<Expr<'a>> {
        let token = self.current;
        let kind = match (token.kind, token.text) {
            (Kind::Integer, text) => ExprKind::Integer(text),
            (Kind::Float, text) => ExprKind::Float(text),
            (Kind::String, text) => ExprKind::String(text),
            (Kind::Fixed, "true") => ExprKind::Bool(true),
            (Kind::Fixed, "false") => ExprKind::Bool(false),
            (Kind::Identifier, _) => return self.name_or_call(),
            (Kind::Fixed, "(") => return self.parenthesized(),
            (Kind::Fixed, "if") => return self.if_expression(),
            _ => return self.fail("expression"),
        };
        self.advance()?;
        Ok(Expr {
            kind,
            span: token.span,
            height: 1,
        })
    }

    fn parenthesized(&mut self) -> Result<Expr<'a>> {
        let start = self.take("(")?.span.start;
        let mut inner = self.nested(|p| p.expression(1))?;
        let end = self.take(")")?.span.end;
        inner.span = Span { start, end };
        Ok(inner)
    }

    fn if_expression(&mut self) -> Result<Expr<'a>> {
        let keyword = self.take("if")?.span;
        let condition = self.nested(|p| p.expression(1))?;
        let then_block = self.block()?;
        self.take("else")?;
        let else_block = self.block()?;
        let height = condition
            .height
            .max(then_block.height)
            .max(else_block.height)
            + 1;
        self.check_depth(height, keyword)?;
        Ok(Expr {
            span: Span {
                start: keyword.start,
                end: else_block.close.end,
            },
            height,
            kind: ExprKind::If(Box::new(condition), then_block, else_block),
        })
    }

    fn name_or_call(&mut self) -> Result<Expr<'a>> {
        let name = self.name()?;
        if !self.accept("(")? {
            return Ok(Expr {
                span: name.span,
                kind: ExprKind::Name(name.text),
                height: 1,
            });
        }
        let mut arguments = Vec::new();
        if !self.at(")") {
            loop {
                arguments.push(self.nested(|p| p.expression(1))?);
                if !self.accept(",")? {
                    break;
                }
            }
        }
        let end = self.take(")")?.span.end;
        let height = arguments.iter().map(|a| a.height).max().unwrap_or(0) + 1;
        self.check_depth(height, name.span)?;
        Ok(Expr {
            span: Span {
                start: name.span.start,
                end,
            },
            height,
            kind: ExprKind::Call(name, arguments),
        })
    }
}
