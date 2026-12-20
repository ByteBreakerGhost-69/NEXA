# M2 Exit Record — MVP

**Date:** 2026-12-20. **Tested commit:** `4f1e8a18fc005084d65313b02edf294b384d20d2`.
**Status:** accepted by the project owner on 2026-12-20, including the split of SEM-003 below. With M1, this completes the MVP.

## Exit criteria
| Criterion | Source | Result |
|---|---|---|
| The MVP corpus passes with exact results and diagnostics | PRD 21 | Met: 47 source files, 4 limit requests, and the injected fault |
| From a clean offline checkout | PRD 21 | Met: CI job `offline` |
| Reference semantics for every construct, with tests | PRD 03 section 7 | Met: PRD 03 section 3, PRD 04 section 4.1 |
| No preview feature is used to test MVP rejection | PRD 40 section 6 | Met |
| A failed stage gives no result | PRD 40 section 6 | Met |

## Requirements
| ID | Result | Evidence |
|---|---|---|
| SEM-001, SEM-002, SEM-009, NUM-001 | Met | MVP vectors, `run.rs`, `oracle.rs` |
| SEM-003 | **MVP part met** | Run-time errors are typed and keep their cause. Telling an error from an absent value needs `Option` and `Result`, which arrive in M3 |
| SEM-007 | Met | `MVP-ICE-001`, `corpus.rs` |
| TYPE-001, TYPE-002 | Met | MVP vectors, `check.rs` |
| IR-001 | Met | Schemas `ast` and `hir`, checked on real output |
| RT-001 | Met | `corpus.rs`, `oracle.rs`, and agreement with two backends |
| QA-002 | Met | CI stores `check-report.json` for every run. GitHub deletes it after its retention period, so a release must keep its own copy |
| MVP-001, MVP-002, FR-C-006 | Met | `tools/governance_check.py`, vector registry |
| IR-004, ARCH-002, FR-C-003 | Met | CI job `offline`; no AI service exists in the project |

SEM-003 is assigned to M2, but its acceptance evidence names preview types that M2 does not have. The project owner accepted that the rest is due in M3.

**SYN-008, open since M1, is closed.** The `offline` job confirms that the network is unreachable, builds from nothing, passes every check, and gets the same hash of all syntax trees as before the network was removed.

## Checks
`tools/run_checks.py` ran in [GitHub Actions](https://github.com/ByteBreakerGhost-69/NEXA/actions/runs/50574688978) and passed in all three jobs: Ubuntu, Windows, and Ubuntu without a network. It covers the pack hashes, governance, formatting, lint, 72 tests, the build, and 10 schemas.

Longer runs, made during M2 on one Windows machine:

| Run | Result |
|---|---|
| 1,000,000 random well-typed programs, interpreter against a second evaluator | Same values, errors, and error positions |
| 250 random programs, interpreter against Cranelift and LLVM `-O2` prototypes; one-off, not in this repository | Same, including 83 errors |
| 3.9 million generated, damaged, or random inputs to the parser, formatter, and checker | No failure |
| 10 deliberate defects each in the checker and the interpreter | All detected |

Benchmarks: NOT RUN. No performance claim is made.

## Unresolved defects
None known.

## Residual risks
- The compiler, its tests, and the second evaluator have the same author. A shared misreading of the PRDs would go unnoticed. The two backends are independent for arithmetic, but use the same parser.
- Running out of memory ends the process without a diagnostic. `max_variables` and `max_source_bytes` make this unlikely.
- `for` cannot accumulate a value, and programs cannot print. Both follow from the MVP scope, and users will notice them first.
- No one outside the project has used the language. Whether its rules suit economists is untested.
- The MVP has no license file, so others may not legally use the code.

## After this record
Commit `853ca29` added the interactive session (PRD 32 section 6.1) at the project owner's request. All checks, then 99 tests, passed on it in [GitHub Actions](https://github.com/ByteBreakerGhost-69/NEXA/actions/runs/50576925774).

A `LICENSE` file was added on 2026-12-20: all rights reserved. Others may read the code but still may not use it without permission.

## Next
M3, domain types. ADR-003 (memory model) and ADR-008 (array representation) need prototypes before it starts.
