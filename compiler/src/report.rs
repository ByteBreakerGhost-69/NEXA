//! Diagnostics as text for people. Tools should read the JSON form instead.

use crate::diagnostic::{Diagnostic, Location, Span};
use crate::line_column;

/// Characters of a source line to show. Longer lines are cut around the error.
const WIDTH: usize = 100;

/// Describes a diagnostic with the source line it refers to. `file` is only shown.
pub fn render(d: &Diagnostic, file: &str, source: &[u8]) -> String {
    let mut out = format!("error[{}]: {}\n", d.code.as_str(), printable(&d.message));
    match d.location {
        Location::Span(span) => excerpt(&mut out, file, source, span),
        Location::Unavailable(reason) => {
            out += &format!("  --> {}\n  = {reason}\n", printable(file));
        }
    }
    for (span, message) in &d.related {
        out += &format!("note: {message}\n");
        excerpt(&mut out, file, source, *span);
    }
    out
}

fn excerpt(out: &mut String, file: &str, source: &[u8], span: Span) {
    let (line, column) = line_column(source, span.start);
    let (end_line, end_column) = line_column(source, span.end);
    let text = String::from_utf8_lossy(source);
    let text: Vec<char> = text
        .split('\n')
        .nth(line - 1)
        .unwrap_or("")
        .chars()
        .collect();
    let first = column - 1;
    let last = if end_line == line {
        end_column - 1
    } else {
        text.len()
    };

    let from = match text.len() > WIDTH {
        true => first.saturating_sub(WIDTH / 3),
        false => 0,
    };
    let to = text.len().min(from + WIDTH);
    let shown: String = text[from.min(to)..to].iter().collect();
    let before = if from > 0 { "..." } else { "" };
    let after = if to < text.len() { "..." } else { "" };
    let marks = last.min(to).saturating_sub(first).max(1);

    let number = line.to_string();
    let margin = " ".repeat(number.len());
    let indent = " ".repeat(before.len() + first - from);
    *out += &format!(
        "{margin}--> {}:{line}:{column}\n\
         {margin} |\n\
         {number} | {before}{}{after}\n\
         {margin} | {indent}{}\n",
        printable(file),
        printable(shown.trim_end_matches('\r')),
        "^".repeat(marks)
    );
}

/// Replaces characters that could move the cursor, recolor the terminal, or
/// reorder text. Source files are untrusted (PRD 39).
pub fn printable(text: &str) -> String {
    let replace = |c: char| match c {
        '\t' => ' ',
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '\u{fffd}',
        c if c.is_control() => '\u{fffd}',
        c => c,
    };
    text.chars().map(replace).collect()
}
