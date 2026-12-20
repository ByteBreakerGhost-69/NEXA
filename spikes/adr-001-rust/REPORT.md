# ADR-001 Prototype Report — Rust Front End

**Date:** 2026-12-20. **Scope:** M0_GATE. **Requirements:** M0-001, M0-002 for the host-language decision.

## Hypothesis
Rust, using only its standard library, can implement the grammar v0.1 parser and primitive type checker with exact diagnostics on this Windows machine.

## Setup
Rust 1.100.1, target `x86_64-pc-windows-gnu`, edition 2024, no third-party crates, `unsafe` forbidden. Windows 11.

## Covered
- Lexer and parser for grammar v0.1, including the three rules of ADR-002.
- Type checker for primitive types, functions, `let`, operators, `if`, `for`, and `return`.
- Limits on source size, nesting, and syntax-tree height.

Not covered: interpreter, formatter, import resolution, non-ASCII identifiers, token and time limits, JSON diagnostics. The program reports imports, non-ASCII identifiers, and `%` on F64 as outside the prototype, not as source errors.

## Commands and results
Run from this directory; full output is in `test-output.txt`.

- `cargo fmt --check` and `cargo clippy --offline --all-targets -- -D warnings`: RUN, exit 0.
- `cargo test --offline --test corpus`: RUN, 8 of 8 tests passed.

| Corpus result | Vectors |
|---|---|
| Accepted by the front end, as expected | 7 |
| Rejected with the expected code and exact span | 11 |
| Accepted by the front end; the expected runtime error was not exercised | 2 |

Program results of the accepted execution vectors were also not exercised. Further tests cover truncated and damaged source, invalid UTF-8, and inputs with up to 100,000 nested or chained constructs.

Three deliberate defects were introduced one at a time: wrong operator precedence, a wrong diagnostic code, and no tree-height limit. The suite failed each time; the defects were then reverted.

## Findings
1. **Unicode needs a dependency or a smaller promise.** The standard library has no XID or NFC tables, which PRD 02 requires for identifiers. M1 needs either the `unicode-ident` and `unicode-normalization` crates or ASCII-only identifiers in v0.1.
2. **A nesting limit alone is not enough.** Long operator chains build tall trees, and recursive passes over them overflow the stack. The tree height must be limited too. The prototype uses 128 for both. PRD 02 names only nesting depth.
3. **PRD 02–04 leave type rules open.** The prototype chose the behavior below; none of it is normative.

| Open rule | Prototype behavior |
|---|---|
| Redeclaring a `let` name | Rejected in the same block; allowed in an inner block |
| `==` and `!=` operands | Any two values of the same type |
| `<`, `<=`, `>`, `>=` operands | I64 or F64 only |
| Mixing I64 and F64 in an operator | `NEXA-TYPE-0001` |
| Wrong argument count | `NEXA-TYPE-0001` over the whole call |
| `for` body with a non-`Unit` tail | `NEXA-TYPE-0001` |

## Limitations
- No second language was prototyped, so nothing here compares Rust with OCaml.
- Tested on one machine and one target. No performance was measured.

## Status
- M0-001, host-language decision only: implementation `IN_PROGRESS`, evidence `TESTED` by the suite above.
- M1 and M2 requirements: `NOT_STARTED`. This prototype satisfies none of them.

**Later changes:** the corpus has grown since this run, and ADR-014 decided two rules differently, so `cargo test` here no longer matches the current corpus. The results above hold for commit `e4c2499`.

## Review decision
ADR-001 was accepted by the project owner on 2026-12-20. Finding 1 is settled by allowing the two crates. Finding 2 should be settled in M1, and finding 3 before M2 starts.
