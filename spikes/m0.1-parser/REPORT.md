# M0.1 Spike Report — Parser Feasibility

**Date:** 2026-12-20. **Scope:** M0_GATE / M0.1. **Requirement:** M0-001 for the parser decision.

## Hypothesis
A hand-written lexer and recursive-descent parser can parse grammar v0.1 deterministically and report exact spans without a parser library.

## Setup
Python 3.14.6 on Windows 11, standard library only. Rust and OCaml, the PRD 38 candidates, are not installed on this machine. Python is used for a throwaway prototype and is not a proposal for ADR-001.

## Covered
One module declaration; one function with typed parameters and a return type; one tail expression made of I64 literals, names, parentheses, unary `-`, and `+ - * / %`; `//` comments. A construct outside this subset exits with code 2 and is not reported as a source error.

## Commands and results
Run from the pack root; full output is in `test-output.txt`.

`python -B spikes/m0.1-parser/test_spike.py -v` — RUN, exit 0, 9 of 9 tests passed:
- Four vectors match their sidecars: `MVP-SYN-VALID-001`, `MVP-SYN-INVALID-001`, and the new fixtures `MVP-SYN-VALID-002` and `MVP-SYN-INVALID-002`.
- Spans are byte offsets, also after non-ASCII text.
- Operators are left-associative; the nesting limit holds at 100,000 parentheses.
- Every truncation and single-byte deletion of one fixture ends without an unexpected exception.
- Output is identical across four processes with different hash seeds.

## Findings
The hypothesis holds for the covered subset. Three specification questions surfaced and are listed in `ADR/ADR-002-parser-technology.md`: error ordering, `1abc`, and preview type names.

## Limitations
- `let`, `return`, `for`, `if`, calls, imports, strings, F64 literals, comparisons, and logical operators were not tried.
- Only one parser approach was prototyped. No formatter, error recovery, incremental parsing, or performance measurement was attempted.
- Only nesting is limited; file size, token count, and time limits (FR-C-005) are not.
- Diagnostics were not validated against `schemas/diagnostic.schema.json`.

## Status
- M0-001, parser decision only: implementation `IN_PROGRESS`, evidence `TESTED` by the suite above.
- M1 requirements: `NOT_STARTED`. This spike satisfies none of them.

## Review decision
ADR-002 and its three rules were accepted by the project owner on 2026-12-20, so M1 may start (PRD 21 section 1.1). This spike was left unchanged and does not implement rules 1 and 2.
