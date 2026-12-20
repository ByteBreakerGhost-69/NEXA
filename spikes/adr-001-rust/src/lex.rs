use crate::{Error, Result, Span, error};

const FIXED_WORDS: &[&str] = &[
    "module", "use", "as", "fn", "let", "return", "for", "in", "if", "else", "and", "or", "not",
    "true", "false", "Bool", "I64", "F64", "String", "Unit",
];
const DEFERRED_WORDS: &[&str] = &[
    "async", "await", "with", "contract", "var", "while", "break", "continue", "type", "record",
    "enum", "intent",
];
// Two-character symbols come first, so the first match is the longest match.
const SYMBOLS: &[&str] = &[
    "->", "..", "==", "!=", "<=", ">=", "(", ")", "{", "}", ":", ";", ",", ".", "=", "<", ">", "+",
    "-", "*", "/", "%",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Identifier,
    Integer,
    Float,
    String,
    /// Keyword, type name, or symbol, identified by its text.
    Fixed,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub span: Span,
}

pub struct Lexer<'a> {
    text: &'a str,
    position: usize,
    /// First invalid UTF-8 sequence. `text` ends just before it.
    invalid: Option<Span>,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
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
        }
    }

    pub fn next_token(&mut self) -> Result<Token<'a>> {
        loop {
            self.skip_while(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
            if !self.text[self.position..].starts_with("//") {
                break;
            }
            self.skip_while(|b| b != b'\n');
        }
        let start = self.position;
        let rest = &self.text[start..];
        let Some(first) = rest.chars().next() else {
            return match self.invalid {
                Some(span) => error("NEXA-LEX-0001", "Invalid UTF-8", span),
                None => Ok(self.token(Kind::End, start)),
            };
        };
        if first.is_ascii_digit() {
            return self.number(start);
        }
        if first.is_ascii_alphabetic() {
            return self.word(start);
        }
        if first == '"' {
            return self.string(start);
        }
        if let Some(symbol) = SYMBOLS.iter().find(|s| rest.starts_with(**s)) {
            self.position += symbol.len();
            return Ok(self.token(Kind::Fixed, start));
        }
        if first.is_alphabetic() {
            return Err(Error::OutsidePrototype("non-ASCII identifier"));
        }
        let end = start + first.len_utf8();
        let message = format!("Invalid character {first:?}");
        error("NEXA-LEX-0001", message, Span { start, end })
    }

    fn skip_while(&mut self, accept: impl Fn(u8) -> bool) {
        let rest = &self.text.as_bytes()[self.position..];
        self.position += rest.iter().position(|&b| !accept(b)).unwrap_or(rest.len());
    }

    fn token(&self, kind: Kind, start: usize) -> Token<'a> {
        let end = self.position;
        Token {
            kind,
            text: &self.text[start..end],
            span: Span { start, end },
        }
    }

    /// The standard library has no XID tables, so a word that continues with a
    /// non-ASCII letter cannot be classified here.
    fn reject_unicode_word(&self) -> Result<()> {
        match self.text[self.position..].chars().next() {
            Some(c) if !c.is_ascii() && c.is_alphanumeric() => {
                Err(Error::OutsidePrototype("non-ASCII identifier"))
            }
            _ => Ok(()),
        }
    }

    fn word(&mut self, start: usize) -> Result<Token<'a>> {
        self.skip_while(is_word);
        self.reject_unicode_word()?;
        let mut token = self.token(Kind::Identifier, start);
        if DEFERRED_WORDS.contains(&token.text) {
            let message = format!("'{}' is not available in the MVP", token.text);
            return error("NEXA-FEATURE-0001", message, token.span);
        }
        if FIXED_WORDS.contains(&token.text) {
            token.kind = Kind::Fixed;
        }
        Ok(token)
    }

    fn number(&mut self, start: usize) -> Result<Token<'a>> {
        let digits = |b: u8| b.is_ascii_digit() || b == b'_';
        self.skip_while(digits);
        let mut kind = Kind::Integer;
        let rest = &self.text.as_bytes()[self.position..];
        if rest.first() == Some(&b'.') && rest.get(1).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
            self.skip_while(digits);
            kind = Kind::Float;
        }
        let end = self.position;
        self.skip_while(is_word);
        self.reject_unicode_word()?;
        let token = self.token(kind, start);
        if self.position > end {
            return error("NEXA-LEX-0001", "Malformed numeric literal", token.span);
        }
        Ok(token)
    }

    fn string(&mut self, start: usize) -> Result<Token<'a>> {
        self.position += 1;
        loop {
            self.skip_while(|b| !matches!(b, b'"' | b'\\' | b'\r' | b'\n'));
            let rest = &self.text[self.position..];
            if rest.starts_with('"') {
                self.position += 1;
                return Ok(self.token(Kind::String, start));
            }
            if !rest.starts_with('\\') {
                let span = self.token(Kind::String, start).span;
                return error("NEXA-LEX-0001", "Unterminated string literal", span);
            }
            let escape = self.position;
            self.position += 1;
            match rest[1..].chars().next() {
                Some('"' | '\\' | 'n' | 'r' | 't') => self.position += 1,
                Some('\r' | '\n') | None => {}
                Some(c) => {
                    self.position += c.len_utf8();
                    let span = self.token(Kind::String, escape).span;
                    return error("NEXA-LEX-0001", "Invalid escape sequence", span);
                }
            }
        }
    }
}
