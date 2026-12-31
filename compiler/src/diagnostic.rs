//! Structured diagnostics, serialized as `schemas/diagnostic.schema.json` describes.

use std::borrow::Cow;

use crate::json;

/// Version of `schemas/diagnostic.schema.json` that [`Diagnostic::to_json`] follows.
pub const SCHEMA_VERSION: &str = "0.1";

/// Byte offsets into the source, half-open (PRD 02 section 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Codes emitted by the front end. Meanings are fixed in `DIAGNOSTIC_REGISTRY.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    InvalidToken,
    Parse,
    DuplicateDeclaration,
    UnknownName,
    TypeMismatch,
    LossyConversion,
    UnitMismatch,
    CurrencyMismatch,
    LiteralOutOfRange,
    UndeterminedType,
    MatchCoverage,
    ImmutableAssignment,
    UnsupportedFeature,
    ResourceLimit,
    ArithmeticOverflow,
    DivisionByZero,
    IndexOutOfRange,
    ShapeMismatch,
    ValueOutOfRange,
    Internal,
}

impl Code {
    pub const ALL: [Code; 20] = [
        Code::InvalidToken,
        Code::Parse,
        Code::DuplicateDeclaration,
        Code::UnknownName,
        Code::TypeMismatch,
        Code::LossyConversion,
        Code::UnitMismatch,
        Code::CurrencyMismatch,
        Code::LiteralOutOfRange,
        Code::UndeterminedType,
        Code::MatchCoverage,
        Code::ImmutableAssignment,
        Code::UnsupportedFeature,
        Code::ResourceLimit,
        Code::ArithmeticOverflow,
        Code::DivisionByZero,
        Code::IndexOutOfRange,
        Code::ShapeMismatch,
        Code::ValueOutOfRange,
        Code::Internal,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Code::InvalidToken => "NEXA-LEX-0001",
            Code::Parse => "NEXA-PARSE-0001",
            Code::DuplicateDeclaration => "NEXA-DECL-0001",
            Code::UnknownName => "NEXA-NAME-0001",
            Code::TypeMismatch => "NEXA-TYPE-0001",
            Code::LossyConversion => "NEXA-TYPE-0002",
            Code::UnitMismatch => "NEXA-TYPE-0003",
            Code::CurrencyMismatch => "NEXA-TYPE-0004",
            Code::LiteralOutOfRange => "NEXA-TYPE-0005",
            Code::UndeterminedType => "NEXA-TYPE-0006",
            Code::MatchCoverage => "NEXA-TYPE-0007",
            Code::ImmutableAssignment => "NEXA-BIND-0001",
            Code::UnsupportedFeature => "NEXA-FEATURE-0001",
            Code::ResourceLimit => "NEXA-RESOURCE-0001",
            Code::ArithmeticOverflow => "NEXA-ARITH-0001",
            Code::DivisionByZero => "NEXA-ARITH-0002",
            Code::IndexOutOfRange => "NEXA-INDEX-0001",
            Code::ShapeMismatch => "NEXA-SHAPE-0001",
            Code::ValueOutOfRange => "NEXA-RANGE-0001",
            Code::Internal => "NEXA-INTERNAL-0001",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Configuration,
    Lex,
    Parse,
    NameResolution,
    TypeCheck,
    AfterTypeCheck,
    Run,
}

impl Stage {
    fn as_str(self) -> &'static str {
        match self {
            Stage::Configuration => "configuration",
            Stage::Lex => "lex",
            Stage::Parse => "parse",
            Stage::NameResolution => "name_resolution",
            Stage::TypeCheck => "type_check",
            Stage::AfterTypeCheck => "after_type_check",
            Stage::Run => "run",
        }
    }
}

/// A source span, or the reason there is none (DIAG-002). Never both, never neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Span(Span),
    Unavailable(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExceededLimit {
    pub name: &'static str,
    pub configured: u64,
}

/// An error. The front end emits no warnings yet, so there is no severity field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub stage: Stage,
    pub message: String,
    pub location: Location,
    pub related: Vec<(Span, &'static str)>,
    pub limit: Option<ExceededLimit>,
}

impl Diagnostic {
    pub(crate) fn new(code: Code, stage: Stage, message: impl Into<String>, span: Span) -> Self {
        Diagnostic {
            code,
            stage,
            message: message.into(),
            location: Location::Span(span),
            related: Vec::new(),
            limit: None,
        }
    }

    /// `file` is the canonical relative path to report.
    pub fn to_json(&self, file: &str) -> String {
        let span = |out: &mut String, span: Span| {
            out.push_str("{\"file\":");
            json::string(out, file);
            json::push(
                out,
                format_args!(",\"start\":{},\"end\":{}}}", span.start, span.end),
            );
        };
        let mut out = format!(
            "{{\"code\":\"{}\",\"severity\":\"error\",\"stage\":\"{}\",\"message\":",
            self.code.as_str(),
            self.stage.as_str()
        );
        json::string(&mut out, &self.message);
        match self.location {
            Location::Span(primary) => {
                out.push_str(",\"primary_span\":");
                span(&mut out, primary);
            }
            Location::Unavailable(reason) => {
                out.push_str(",\"no_location_reason\":");
                json::string(&mut out, reason);
            }
        }
        if !self.related.is_empty() {
            out.push_str(",\"related\":");
            json::array(&mut out, &self.related, |out, (at, message)| {
                out.push_str("{\"message\":");
                json::string(out, message);
                out.push_str(",\"span\":");
                span(out, *at);
                out.push('}');
            });
        }
        if let Some(limit) = self.limit {
            json::push(
                &mut out,
                format_args!(
                    ",\"data\":{{\"limit\":\"{}\",\"configured_value\":{}}}",
                    limit.name, limit.configured
                ),
            );
        }
        out.push('}');
        out
    }
}

/// Keeps messages bounded when source contains very long tokens.
pub(crate) fn shorten(text: &str) -> Cow<'_, str> {
    match text.char_indices().nth(40) {
        Some((end, _)) => Cow::Owned(format!("{}...", &text[..end])),
        None => Cow::Borrowed(text),
    }
}
