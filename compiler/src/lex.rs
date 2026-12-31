//! On-demand lexer. Lexing one token at a time lets the parser report whichever
//! error comes first in the source (PRD 02 section 5.1).

use unicode_ident::{is_xid_continue, is_xid_start};

use crate::diagnostic::{Code, Diagnostic, Span, Stage};

const FIXED_WORDS: &[&str] = &[
    "module", "use", "as", "fn", "let", "var", "return", "for", "in", "if", "else", "and", "or",
    "not", "true", "false", "match", "record", "enum", "Some", "None", "Ok", "Err", "Bool", "I64",
    "F64", "String", "Unit",
];
const DEFERRED_WORDS: &[&str] = &[
    "async", "await", "with", "contract", "while", "break", "continue", "type", "intent",
];
// Two-character symbols come first, so the first match is the longest match.
const SYMBOLS: &[&str] = &[
    "->", "=>", "..", "==", "!=", "<=", ">=", "(", ")", "{", "}", "[", "]", ":", ";", ",", ".",
    "=", "<", ">", "+", "-", "*", "/", "%", "?",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Identifier,
    Integer,
    Float,
    String,
    /// Keyword, type name, or symbol, identified by its text.
    Fixed,
    End,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token<'a> {
    pub kind: Kind,
    /// Original spelling; identifiers are not yet normalized.
    pub text: &'a str,
    pub span: Span,
}

type Result<T> = std::result::Result<T, Box<Diagnostic>>;

pub(crate) struct Lexer<'a> {
    text: &'a str,
    position: usize,
    /// First invalid UTF-8 sequence. `text` ends just before it.
    invalid: Option<Span>,
    pub comments: Vec<Span>,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        let (text, invalid) = match std::str::from_utf8(source) {
            Ok(text) => (text, None),
            Err(e) => {
                let start = e.valid_up_to();
                let end = e.error_len().map_or(source.len(), |n| start + n);
                let text = std::str::from_utf8(&source[..start]).unwrap_or_default();
                (text, Some(Span { start, end }))
            }
        };
        Lexer {
            text,
            position: 0,
            invalid,
            comments: Vec::new(),
        }
    }

    pub fn next_token(&mut self) -> Result<Token<'a>> {
        self.skip_trivia();
        let start = self.position;
        let rest = &self.text[start..];
        let Some(first) = rest.chars().next() else {
            return match self.invalid {
                Some(span) => invalid_token("Invalid UTF-8", span),
                None => Ok(self.token(Kind::End, start)),
            };
        };
        if first.is_ascii_digit() {
            return self.number(start);
        }
        if is_xid_start(first) {
            return self.word(start);
        }
        if first == '"' {
            return self.string(start);
        }
        // `_` stands alone in patterns and never starts a name.
        if first == '_' && !rest[1..].starts_with(is_xid_continue) {
            self.position += 1;
            return Ok(self.token(Kind::Fixed, start));
        }
        if let Some(symbol) = SYMBOLS.iter().find(|s| rest.starts_with(**s)) {
            self.position += symbol.len();
            return Ok(self.token(Kind::Fixed, start));
        }
        let end = start + first.len_utf8();
        invalid_token(format!("Invalid character {first:?}"), Span { start, end })
    }

    fn skip_trivia(&mut self) {
        loop {
            self.skip_while(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
            if !self.text[self.position..].starts_with("//") {
                return;
            }
            let start = self.position;
            self.skip_while(|c| c != '\n');
            // The CR of a CRLF pair belongs to the line ending, not the comment.
            let comment = &self.text[start..self.position];
            let end = start + comment.strip_suffix('\r').unwrap_or(comment).len();
            self.comments.push(Span { start, end });
        }
    }

    fn skip_while(&mut self, accept: impl Fn(char) -> bool) {
        let rest = &self.text[self.position..];
        self.position += rest.find(|c| !accept(c)).unwrap_or(rest.len());
    }

    fn token(&self, kind: Kind, start: usize) -> Token<'a> {
        let end = self.position;
        Token {
            kind,
            text: &self.text[start..end],
            span: Span { start, end },
        }
    }

    fn word(&mut self, start: usize) -> Result<Token<'a>> {
        self.skip_while(is_xid_continue);
        let mut token = self.token(Kind::Identifier, start);
        if DEFERRED_WORDS.contains(&token.text) {
            let message = format!("'{}' is not available yet", token.text);
            let code = Code::UnsupportedFeature;
            return Err(Diagnostic::new(code, Stage::Lex, message, token.span).into());
        }
        if FIXED_WORDS.contains(&token.text) {
            token.kind = Kind::Fixed;
        }
        Ok(token)
    }

    fn number(&mut self, start: usize) -> Result<Token<'a>> {
        let digit = |c: char| c.is_ascii_digit() || c == '_';
        self.skip_while(digit);
        let mut kind = Kind::Integer;
        let fraction = self.text[self.position..].strip_prefix('.');
        if fraction.is_some_and(|f| f.starts_with(|c: char| c.is_ascii_digit())) {
            self.position += 1;
            self.skip_while(digit);
            kind = Kind::Float;
        }
        let end = self.position;
        self.skip_while(is_xid_continue);
        let token = self.token(kind, start);
        if self.position > end {
            return invalid_token("Malformed numeric literal", token.span);
        }
        Ok(token)
    }

    fn string(&mut self, start: usize) -> Result<Token<'a>> {
        self.position += 1;
        loop {
            self.skip_while(|c| !matches!(c, '"' | '\\' | '\r' | '\n'));
            let rest = &self.text[self.position..];
            if rest.starts_with('"') {
                self.position += 1;
                return Ok(self.token(Kind::String, start));
            }
            let Some(after_backslash) = rest.strip_prefix('\\') else {
                // Invalid UTF-8 is the more precise error when it cut the literal short.
                if let (true, Some(span)) = (rest.is_empty(), self.invalid) {
                    return invalid_token("Invalid UTF-8", span);
                }
                let end = self.position;
                return invalid_token("Unterminated string literal", Span { start, end });
            };
            let escape = self.position;
            self.position += 1;
            match after_backslash.chars().next() {
                Some('"' | '\\' | 'n' | 'r' | 't') => self.position += 1,
                Some('\r' | '\n') | None => {}
                Some(c) => {
                    let end = self.position + c.len_utf8();
                    return invalid_token("Invalid escape sequence", Span { start: escape, end });
                }
            }
        }
    }
}

fn invalid_token<T>(message: impl Into<String>, span: Span) -> Result<T> {
    Err(Diagnostic::new(Code::InvalidToken, Stage::Lex, message, span).into())
}
