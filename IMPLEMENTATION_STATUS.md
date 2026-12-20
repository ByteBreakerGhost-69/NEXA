# Implementation Status

Field meanings are in `IMPLEMENTATION_STATUS_TEMPLATE.md`. Requirements not listed are `NOT_STARTED`.

**M1:** exited on 2026-12-20; see `M1_EXIT_RECORD.md`. **M0.2:** done; ADR-005 awaits the project owner's decision. **Next:** M0.3, remaining decisions. M2 may not start before M0 exits.

| Requirement ID | Implementation status | Verification/evidence status | Source files | Test/evidence references | Command execution | Last checked | Notes/limitations |
|---|---|---|---|---|---|---|---|
| SYN-001 | IMPLEMENTED | TESTED | PRD 02; `compiler/src/parse.rs` | `corpus.rs`, `syntax.rs` | RUN | 2026-12-20 | Grammar v0.1 only. |
| SYN-002 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `syntax.rs`, `fuzz.rs` | RUN | 2026-12-20 | Holds while `max_parse_time_ms` is off, which is the default. |
| SYN-003 | IMPLEMENTED | TESTED | `compiler/src/ast.rs` | `spans_nest`, `tools/schema_check.py` | RUN | 2026-12-20 | Output matches `schemas/ast.schema.json`. |
| SYN-004 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `parser_matches_every_mvp_source_vector` | RUN | 2026-12-20 | Rejected source returns no tree. |
| SYN-005 | IMPLEMENTED | TESTED | `compiler/src/format.rs` | `format.rs`, `fuzz.rs` | RUN | 2026-12-20 | Long lines are not wrapped. Meaning is checked on the syntax tree; there is no interpreter yet. |
| SYN-006 | IMPLEMENTED | TESTED | `compiler/src/lex.rs` | `syntax.rs` | RUN | 2026-12-20 | — |
| SYN-008 | IMPLEMENTED | TESTED | `compiler/src/` | `cargo test --offline` | RUN | 2026-12-20 | The library opens no file or network connection; network access was not blocked during the test. |
| DIAG-001 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `every_emitted_code_is_registered` | RUN | 2026-12-20 | — |
| DIAG-002 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `tools/schema_check.py` | RUN | 2026-12-20 | The type system allows exactly one of span and reason. |
| FR-C-004 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `tools/schema_check.py` | RUN | 2026-12-20 | Same evidence as DIAG-002. |
| FR-C-005 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `each_limit_allows_its_value_and_rejects_one_more`, `default_limits_protect_a_small_stack` | RUN | 2026-12-20 | — |
| BACK-001 | IMPLEMENTED | TESTED | `spikes/m0.2-backend/` | `spikes/m0.2-backend/REPORT.md` | RUN | 2026-12-20 | M0 requirement: an evaluation of two backends, not a compiler backend. |

## Commands
From `compiler/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
From the repository root, after `cargo build`: `python tools/schema_check.py compiler/target/debug/nexa.exe`.
