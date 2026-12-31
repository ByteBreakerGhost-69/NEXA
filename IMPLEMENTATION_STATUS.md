# Implementation Status

Field meanings are in `IMPLEMENTATION_STATUS_TEMPLATE.md`. Requirements not listed are `NOT_STARTED`. For requirements about documents, `ASSUMED` means reviewed but not covered by an automated check.

**M1:** exited on 2026-12-20; see `M1_EXIT_RECORD.md`. **M0:** exited on 2026-12-20; see `M0_EXIT_RECORD.md`.
**M2 and the MVP:** completed on 2026-12-20; see `M2_EXIT_RECORD.md`. **M3:** exited on 2027-01-01; see `M3_EXIT_RECORD.md`. **M4:** exited on 2027-01-01; see `M4_EXIT_RECORD.md`. **Next:** M5, contracts.

| Requirement ID | Implementation status | Verification/evidence status | Source files | Test/evidence references | Command execution | Last checked | Notes/limitations |
|---|---|---|---|---|---|---|---|
| SYN-001 | IMPLEMENTED | TESTED | PRD 02; `compiler/src/parse.rs` | `corpus.rs`, `syntax.rs` | RUN | 2026-12-26 | Grammar v0.2 as far as PRD 02 section 4.5. |
| SYN-002 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `syntax.rs`, `fuzz.rs` | RUN | 2026-12-20 | Holds while `max_parse_time_ms` is off, which is the default. |
| SYN-003 | IMPLEMENTED | TESTED | `compiler/src/ast.rs` | `spans_nest`, `tools/schema_check.py` | RUN | 2026-12-20 | Output matches `schemas/ast.schema.json`. |
| SYN-004 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `every_source_vector_has_its_expected_outcome` | RUN | 2026-12-26 | Rejected source returns no tree. |
| SYN-005 | IMPLEMENTED | TESTED | `compiler/src/format.rs` | `format.rs`, `fuzz.rs` | RUN | 2026-12-20 | Long lines are not wrapped. Meaning is checked on the syntax tree; there is no interpreter yet. |
| SYN-006 | IMPLEMENTED | TESTED | `compiler/src/lex.rs` | `syntax.rs` | RUN | 2026-12-20 | — |
| SYN-008 | IMPLEMENTED | TESTED | `compiler/src/` | `cargo test --offline` | RUN | 2026-12-20 | CI job `offline` gets the same syntax-tree hash without a network. |
| DIAG-001 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `every_emitted_code_is_registered` | RUN | 2026-12-20 | — |
| DIAG-002 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `tools/schema_check.py` | RUN | 2026-12-20 | The type system allows exactly one of span and reason. |
| FR-C-004 | IMPLEMENTED | TESTED | `compiler/src/diagnostic.rs` | `tools/schema_check.py` | RUN | 2026-12-20 | Same evidence as DIAG-002. |
| FR-C-005 | IMPLEMENTED | TESTED | `compiler/src/parse.rs` | `each_limit_allows_its_value_and_rejects_one_more`, `default_limits_protect_a_small_stack` | RUN | 2026-12-20 | — |
| BACK-001 | IMPLEMENTED | TESTED | `spikes/m0.2-backend/` | `spikes/m0.2-backend/REPORT.md` | RUN | 2026-12-20 | M0 requirement: an evaluation of two backends, not a compiler backend. |
| G-001 | IMPLEMENTED | ASSUMED | PRD 33, PRD 40 | PRD 33 and 40 list the same subset | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-002 | IMPLEMENTED | ASSUMED | PRD 24 | Component matrix, PRD 24 section 4 | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-003 | IMPLEMENTED | TESTED | PRD 00, PRD 05 | `tools/governance_check.py` | RUN | 2026-12-20 | Checks the fields in this file. |
| G-004 | IMPLEMENTED | ASSUMED | PRD 00 | PRD 00 sections 1 and 2 | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-006 | IMPLEMENTED | ASSUMED | PRD 11, PRD 24 | Component matrix; the compiler has no domain algorithm | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-007 | IMPLEMENTED | ASSUMED | PRD 41, PRD 44 | Limits are stated in each report and exit record | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-008 | IMPLEMENTED | ASSUMED | PRD 21, ADR-010 | The roadmap puts the CPU interpreter first | NOT RUN | 2026-12-20 | Document review, not a test. |
| G-009 | IMPLEMENTED | ASSUMED | PRD 21 | `M1_EXIT_RECORD.md`, `M0_EXIT_RECORD.md` | NOT RUN | 2026-12-20 | Document review, not a test. |
| REQ-001 | IMPLEMENTED | TESTED | PRD 36 | `tools/governance_check.py` | RUN | 2026-12-20 | Every catalog row is validated against `schemas/requirement.schema.json`. |
| REQ-002 | IMPLEMENTED | ASSUMED | PRD 44 | `CHANGELOG_v4.1.1.md` | NOT RUN | 2026-12-20 | Document review, not a test. |
| IR-002 | IMPLEMENTED | ASSUMED | ADR-006, PRD 07 | ADR-006 | NOT RUN | 2026-12-20 | Boundaries are defined. HIR and MIR schemas follow in M2 and M6. |
| QA-001 | IMPLEMENTED | TESTED | PRD 36 | `tools/governance_check.py` | RUN | 2026-12-20 | Every requirement names its evidence. CI runs the check. |
| ROAD-001 | IMPLEMENTED | ASSUMED | PRD 21 | `M0_EXIT_RECORD.md`, `M1_EXIT_RECORD.md` | NOT RUN | 2026-12-20 | Document review, not a test. |
| CC-001 | IMPLEMENTED | ASSUMED | CLAUDE.md | Task reports | NOT RUN | 2026-12-20 | Document review, not a test. |
| CC-002 | IMPLEMENTED | ASSUMED | CLAUDE.md | Task reports, exit records | NOT RUN | 2026-12-20 | Document review, not a test. |
| CC-003 | IMPLEMENTED | ASSUMED | CLAUDE.md | Commit history | NOT RUN | 2026-12-20 | Document review, not a test. |
| M0-001 | IMPLEMENTED | ASSUMED | `ADR/` | ADR-001 to ADR-014; `spikes/` | NOT RUN | 2026-12-20 | Document review, not a test. |
| M0-002 | IMPLEMENTED | TESTED | `ADR/` | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| GOV-001 | IMPLEMENTED | TESTED | `ADR/` | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| GOV-002 | IMPLEMENTED | TESTED | PRD 23 | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| ARCH-001 | IMPLEMENTED | TESTED | PRD 24 | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| FR-C-001 | IMPLEMENTED | TESTED | `schemas/`, `compiler/src/main.rs` | `tools/schema_check.py`, `tools/governance_check.py` | RUN | 2026-12-20 | Compiler output names its schema versions. |
| FR-C-002 | IMPLEMENTED | TESTED | PRD 05, this file | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| TYPE-001 | IMPLEMENTED | TESTED | `compiler/src/check/` | `check.rs`, `corpus.rs` | RUN | 2026-12-20 | — |
| TYPE-002 | IMPLEMENTED | TESTED | `compiler/src/check/` | `check.rs`, `corpus.rs` | RUN | 2026-12-20 | There are no implicit conversions at all. |
| SEM-009 | IMPLEMENTED | TESTED | `compiler/src/check/` | `MVP-BIND-*` vectors, `check.rs` | RUN | 2026-12-26 | Assignment to a `let` is `NEXA-BIND-0001` since grammar v0.2. |
| IR-001 | IMPLEMENTED | TESTED | `compiler/src/hir.rs` | `tools/schema_check.py` | RUN | 2026-12-26 | Schemas `ast` and `hir`, version 0.2. |
| SEM-001 | IMPLEMENTED | TESTED | `compiler/src/interpret.rs` | `MVP-EXEC-ORDER-*`, `run.rs`, `oracle.rs` | RUN | 2026-12-20 | — |
| SEM-002 | IMPLEMENTED | TESTED | `compiler/src/interpret.rs` | `MVP-ARITH-*`, `run.rs`, `oracle.rs` | RUN | 2026-12-20 | — |
| SEM-003 | IMPLEMENTED | TESTED | `compiler/src/interpret.rs`, `compiler/src/check/cases.rs` | `run.rs`, `cases.rs` | RUN | 2027-01-01 | Absence is `Option`, a failure with a reason is `Result`, and run-time errors are typed diagnostics. |
| SEM-007 | IMPLEMENTED | TESTED | `compiler/src/execute.rs` | `MVP-ICE-001`, `corpus.rs` | RUN | 2026-12-20 | A panic becomes `NEXA-INTERNAL-0001`. Running out of memory still ends the process. |
| NUM-001 | IMPLEMENTED | TESTED | `compiler/src/interpret.rs` | `MVP-NUM-*`, `run.rs`, `oracle.rs` | RUN | 2026-12-20 | — |
| RT-001 | IMPLEMENTED | TESTED | `compiler/src/interpret.rs` | `corpus.rs`, `oracle.rs` | RUN | 2026-12-20 | See the backend comparison below. |
| MVP-002 | IMPLEMENTED | TESTED | `compiler/src/lex.rs` | `MVP-FEATURE-INVALID-001`, `syntax.rs` | RUN | 2026-12-20 | — |
| IR-004 | IMPLEMENTED | TESTED | `compiler/src/check/` | CI job `offline` | RUN | 2026-12-20 | — |
| ARCH-002 | IMPLEMENTED | TESTED | `compiler/` | CI job `offline` | RUN | 2026-12-20 | — |
| FR-C-003 | IMPLEMENTED | TESTED | `compiler/` | CI job `offline` | RUN | 2026-12-20 | — |
| FR-C-006 | IMPLEMENTED | TESTED | Vector registry, PRD 33 | `tools/governance_check.py` | RUN | 2026-12-20 | — |
| MVP-001 | IMPLEMENTED | TESTED | Vector registry | `tools/governance_check.py`, `corpus.rs` | RUN | 2026-12-20 | — |
| SEM-010 | IMPLEMENTED | TESTED | `compiler/src/check/`, `compiler/src/last_use.rs` | `arrays.rs`, `array_oracle.rs`, `P1-VAR-*` vectors | RUN | 2026-12-26 | — |
| TYPE-013 | IMPLEMENTED | TESTED | `compiler/src/check/`, `compiler/src/array.rs` | `arrays.rs`, `array_oracle.rs`, `P1-ARRAY-*` vectors | RUN | 2026-12-26 | — |
| RT-006 | IMPLEMENTED | TESTED | `compiler/src/array.rs`, `compiler/src/interpret.rs` | `each_limit_allows_its_value_and_rejects_one_more`, `array_memory_is_released_and_bounded`, `types_and_shared_values_stay_bounded` | RUN | 2026-12-26 | The count follows from lengths. The system may use up to about twice as much while an array grows. |
| TYPE-014 | IMPLEMENTED | TESTED | `compiler/src/check/cases.rs` | `cases.rs`, `P1-CASE-*` vectors | RUN | 2027-01-01 | — |
| TYPE-015 | IMPLEMENTED | TESTED | `compiler/src/check/types.rs` | `cases.rs`, `P1-CASE-*` vectors | RUN | 2027-01-01 | — |
| QA-002 | IMPLEMENTED | TESTED | `tools/run_checks.py` | CI artifacts `check-report-*` | RUN | 2026-12-20 | GitHub deletes artifacts after its retention period. |
| TYPE-006 | IMPLEMENTED | TESTED | `compiler/src/array.rs`, `compiler/src/bits.rs` | `missing.rs`, `P1-MISSING-*` vectors | RUN | 2027-01-01 | — |
| TYPE-011 | IMPLEMENTED | TESTED | `compiler/src/check/mod.rs` | `missing.rs` | RUN | 2027-01-01 | Follows arrays, `Option`, and `Result` to the part that differs. There are no user-written generics or refinements yet. |
| TYPE-003 | IMPLEMENTED | TESTED | `compiler/src/check/domain.rs`, `compiler/src/units.rs` | `domain.rs`, `P1-UNIT-*` and `P1-TYPE-*` vectors | RUN | 2027-01-01 | Units have no scales. |
| TYPE-004 | IMPLEMENTED | TESTED | `compiler/src/check/domain.rs` | `domain.rs`, `P1-CURRENCY-*` and `P1-TYPE-*` vectors | RUN | 2027-01-01 | Whether a rate's date and source are right cannot be checked. Prices per unit, such as USD per kilogram, are not covered. |
| TYPE-012 | IMPLEMENTED | TESTED | `compiler/src/check/domain.rs`, `compiler/src/interpret.rs` | `domain.rs`, `P1-PROBABILITY-*` vectors | RUN | 2027-01-01 | — |
| TYPE-005 | IMPLEMENTED | TESTED | `compiler/src/check/shapes.rs`, `compiler/src/matrix.rs` | `shapes.rs`, `P1-SHAPE-*` vectors | RUN | 2027-01-01 | Arrays and matrices. There are no tensors of higher rank. |
| NUM-002 | IMPLEMENTED | TESTED | `compiler/src/hir.rs`, `compiler/src/execute.rs` | `numeric_metadata_survives_lowering`, `tools/schema_check.py` | RUN | 2027-01-01 | There is one mode and no build yet, so the manifest is the command output. Later IRs must carry the mode as well. |
| IR-003 | IMPLEMENTED | TESTED | `compiler/src/hir.rs`, `compiler/src/check/` | `numeric_metadata_survives_lowering`, `tools/schema_check.py` | RUN | 2027-01-01 | HIR keeps units, sizes, the numeric mode, and places in the source. Effects and contracts do not exist yet; MIR must repeat this in M6. |
| NUM-004 | IMPLEMENTED | TESTED | `NUMERIC_FUNCTIONS.json` | `every_numeric_function_is_documented`, `tools/numeric_check.py` | RUN | 2027-01-01 | Accuracy is measured on samples, not proved. |

## Interpreter evidence
- 1,000,000 random well-typed programs gave the same value, or the same error at the same place, as a second evaluator in `compiler/tests/oracle.rs` (`NEXA_FUZZ_ITERATIONS=1000000`, `NEXA_FUZZ_SEED=2026`). The second evaluator has the same author.
- A one-off comparison, not in this repository, compiled 250 such programs with the M0.2 Cranelift and LLVM `-O2` prototypes and ran them. All 250 agreed with the interpreter on both backends, including 83 errors and their positions.

## Commands
`python tools/run_checks.py`, from the repository root, runs every check. GitHub Actions does the same on Linux, on Windows, and without a network.
