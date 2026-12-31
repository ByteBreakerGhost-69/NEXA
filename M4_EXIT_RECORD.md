# M4 Exit Record — Numeric Core

**Date:** 2027-01-01. **Tested commit:** `05b4562b200cee8e7459d61959958d0abb78fb6b`.
**Status:** exited under the project owner's delegation of all decisions.

## Exit criteria
| Criterion | Source | Result |
|---|---|---|
| Numeric conformance vectors pass | PRD 21 | Met: `MVP-NUM-*` and `P1-NUM-*` |
| Reference tests pass | PRD 21 | Met: `tools/numeric_check.py` compares with 60-digit and exact rational arithmetic |
| The numeric mode appears in IR and output, and routines state their precision and limits | PRD 13 section 8 | Met |

## Requirements
| ID | Result | Evidence |
|---|---|---|
| NUM-002, IR-003 | Met for the stages that exist | `numeric_metadata_survives_lowering`, schemas `hir` and `cli-output` |
| NUM-004 | Met | `NUMERIC_FUNCTIONS.json`, `every_numeric_function_is_documented` |

## Accuracy measured
| Function | Numbers tried | Largest error |
|---|---|---|
| `exp`, `log`, `sqrt`, `power` | About 600,000 in two runs | 0.50000 units in the last place, which is the best possible rounding |
| `least_squares` | Four problems | 15 digits on ordinary data, 11 on Longley's data, 9.6 on a polynomial of degree 5 |

These are samples, not proofs. The least-squares method was as accurate as LAPACK on 12 problems; see `spikes/m4.0-least-squares/REPORT.md`.

## Checks
`tools/run_checks.py` passed with 155 tests in [GitHub Actions](https://github.com/ByteBreakerGhost-69/NEXA/actions/runs/53054874554) on Ubuntu, Windows, and Ubuntu without a network.

Benchmarks: NOT RUN.

## Unresolved defects
None known.

## Residual risks
- `sum` and `multiply` round at every step. No function offers a more careful sum.
- `exp`, `log`, and `power` are slower than those of the platform, and linear algebra is slower than LAPACK. Neither was measured.
- There is no build manifest yet. The numeric mode is recorded in the output of the command, and MIR must carry it in M6.

## Next
M5, contracts and a proof checker for a small part of the language.
