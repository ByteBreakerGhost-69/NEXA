# ADR-002 — Parser technology and grammar v0.1

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002; informs SYN-001, SYN-002, SYN-003, SYN-004, SYN-006, SYN-008, DIAG-002, FR-C-005
- Context: M1 needs a deterministic parser with exact source spans and stable diagnostics for the small grammar in PRD 02. The compiler implementation language is a separate, open decision (ADR-001).
- Options:
  1. Hand-written lexer and recursive-descent parser.
  2. PEG or parser combinators.
  3. LR parser generator.
- Evaluation criteria: exact diagnostics and spans, determinism, resource limits, grammar ambiguity detection, incremental parsing, dependency cost.
- Prototype/evidence: option 1 only, in `spikes/m0.1-parser/`; results in its `REPORT.md`. Options 2 and 3 were not prototyped because M0.1 authorizes one minimal parser path. The comparison with them is therefore reasoning, not measurement.
- Decision: use option 1 for M1. Accept `//` line comments and the keyword and deferred-word lists in PRD 02 section 4.3.2.
- Consequences/trade-offs: full control over diagnostics, spans, and limits, with no parser dependency. Unlike an LR generator, it does not detect grammar ambiguity, so conformance vectors and review must do so. The EBNF and code must be kept in step by hand.
- Security/numeric/verification impact: nesting must be limited explicitly, since recursion otherwise exhausts the stack. Integer literals are kept as text, so range checking remains for M2. No verification claim is made.
- Fallback: an LR generator fed from the same EBNF; the test vectors are independent of parser technology.
- Revisit trigger: an ambiguity found in review or fuzzing, a grammar change that needs unbounded lookahead, or incremental-parsing requirements for the language server (M14) that this design cannot meet.

## Rules settled on acceptance
Normative text is in PRD 02 sections 4.3.2 and 5.1.
1. The earliest lexical, deferred-feature, or parse error in source order is reported (`MVP-SYN-INVALID-003`).
2. A numeric literal running into identifier characters, such as `1abc`, is one malformed token: `NEXA-LEX-0001` (`MVP-LEX-INVALID-002`).
3. A type name outside the grammar, such as `Quantity`, is `NEXA-PARSE-0001` (`MVP-SYN-INVALID-004`).

The M0.1 spike predates rules 1 and 2 and does not implement them; the M1 parser must.
