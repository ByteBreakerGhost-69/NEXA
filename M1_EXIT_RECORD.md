# M1 Exit Record — Lexer, Parser, Formatter

**Date:** 2026-12-20. **Tested commit:** `96a79f41e846994dead9dba0ef84c19e81447f1b`.
**Status:** accepted by the project owner on 2026-12-20, including the SYN-008 evidence gap described below.

## Exit criteria
| Criterion | Source | Result |
|---|---|---|
| All M1 positive and negative vectors match exactly | PRD 21 | Met. Of the 20 MVP source vectors, 7 parse, 8 are rejected with the exact code and span, and 5 are well formed with an error that belongs to M2. `MVP-RESOURCE-001` also matches. |
| Formatter is idempotent | PRD 21 | Met |
| Deterministic output | PRD 02 section 7 | Met |
| Bounded fuzz tests | PRD 02 section 7 | Met |

`MVP-ICE-001`, the injected internal error, is not an M1 vector: its fault point follows type checking.

## Requirements
Implementation is `IMPLEMENTED` and evidence is `TESTED` for all 11.

| ID | Acceptance evidence in PRD 36 | What was run |
|---|---|---|
| SYN-001 | Grammar and parser corpus pass | `corpus.rs`, `syntax.rs` |
| SYN-002 | Repeated parse hash equality | Two passes over every MVP source file gave the same SHA-256, `dc3cb4c6…c123`; every fuzz input was also parsed twice |
| SYN-003 | AST schema tests | 11 real trees match `schemas/ast.schema.json` |
| SYN-004 | Invalid corpus produces error and no artifact | `corpus.rs`; `parse` returns either a tree or an error |
| SYN-005 | Idempotence and parse equivalence | `format.rs`, `fuzz.rs` |
| SYN-006 | Lexer and parser test vectors | `corpus.rs`, `syntax.rs` |
| SYN-008 | Identical AST hashes with network and model access disabled | **Partly.** See below |
| DIAG-001 | Registry uniqueness check | `every_emitted_code_is_registered`; exact codes are asserted in `corpus.rs` |
| DIAG-002, FR-C-004 | Schema fixtures enforce the location rule | `tools/schema_check.py`, including a fixture with both a span and a reason |
| FR-C-005 | Resource-limit fixtures | `corpus.rs`, `syntax.rs` |

**SYN-008 gap**, closed in M2 by the CI job `offline`. The hashes were identical, but network access was not disabled at system level, which needs administrator rights on this machine. In its place: the library source uses no network, file, process, or environment API, and its three dependencies are Unicode tables and a small vector type. Running the tests in a container without a network would close the gap.

## Commands
Run on a fresh clone of the tested commit from GitHub, with `CARGO_NET_OFFLINE=true` and crates already in the local cache. Windows 11, Rust 1.100.1, `x86_64-pc-windows-gnu`.

| Command | Result |
|---|---|
| `sha256sum -c SHA256SUMS.txt` | RUN, all match |
| `cargo fmt --check` | RUN, exit 0 |
| `cargo clippy --locked --all-targets -- -D warnings` | RUN, no warnings |
| `cargo test --locked` | RUN, 33 of 33 passed |
| `python tools/schema_check.py compiler/target/debug/nexa.exe` | RUN, 13 fixtures, 11 trees, 8 diagnostics, all as expected |

Run in the working copy, on the same compiler and fuzz sources:

| Command | Result |
|---|---|
| `cargo test --release --test fuzz`, with `NEXA_FUZZ_ITERATIONS=1000000` and `NEXA_FUZZ_SEED=20261220` | RUN, passed in 334 s: 1 million generated programs, 4 million damaged files, 8 million random inputs |
| One-off comparison with a separate Python parser, not in this repository | RUN, 4,000 damaged programs; 3,999 agreed on outcome, code, and span. In the other, the Python parser reported a duplicate name ahead of a later syntax error, which PRD 02 section 5.1 rules out |

Benchmarks: NOT RUN. No performance claim is made.

## Unresolved defects
None known.

## Residual risks
- Tested on one machine, one operating system, and one target. There is no continuous integration yet.
- The parser, its tests, and the Python comparison have the same author, so a shared misreading of PRD 02 would go unnoticed.
- Formatting is checked on syntax trees. Equal run-time behavior cannot be tested before the M2 interpreter exists.
- Default limits leave a margin on a 1 MiB stack for the M1 passes only. M2 adds recursive passes and must measure again.

## Before M2
PRD 21 section 1.1 requires full M0 exit first: M0.2 (backend comparison) and M0.3 (remaining decisions). The open type rules in `spikes/adr-001-rust/REPORT.md` and ADR-004 are also needed for M2.
