# M3 Exit Record — Domain Types

**Date:** 2027-01-01. **Tested commit:** `ee005ab211bf752a859f7b3e324389f88646969a`.
**Status:** exited. On 2027-01-01 the project owner handed over all project decisions, including this review.

## Exit criteria
| Criterion | Source | Result |
|---|---|---|
| Preview type vectors pass | PRD 21 | Met: 31 source files for types, arrays, cases, missing values, units, currencies, probabilities, and sizes |
| Vectors cover units, currencies, shapes, missing values | PRD 04 section 8 | Met. Proof states belong to M5 and M13 |

## Requirements
| ID | Result | Evidence |
|---|---|---|
| TYPE-003, TYPE-004, TYPE-012 | Met | `domain.rs`, `P1-UNIT-*`, `P1-CURRENCY-*`, `P1-PROBABILITY-*`, `P1-TYPE-*` |
| TYPE-005 | Met | `shapes.rs`, `P1-SHAPE-*` |
| TYPE-006 | Met | `missing.rs`, `P1-MISSING-*` |
| TYPE-011 | Met | `missing.rs`: messages name the part of a type that differs |
| TYPE-013, SEM-010, RT-006 | Met | `arrays.rs`, `array_oracle.rs`, `run.rs`, `P1-ARRAY-*`, `P1-VAR-*` |
| TYPE-014, TYPE-015, SEM-003 | Met | `cases.rs`, `value_oracle.rs`, `P1-CASE-*` |

## Checks
`tools/run_checks.py` passed with 148 tests in [GitHub Actions](https://github.com/ByteBreakerGhost-69/NEXA/actions/runs/53053534174) on Ubuntu, Windows, and Ubuntu without a network.

Longer runs on one Windows machine, all comparing the interpreter with a second evaluator that copies every value:

| Run | Result |
|---|---|
| 120,000 random programs with arrays | Same values, errors, and error positions |
| 140,000 random programs with records, enums, `Option`, `Result`, and gaps | Same |
| 150,000 random programs of the MVP subset | Same |
| 60,000 generated programs for the parser and formatter | No failure |
| 15 deliberate defects | 14 detected at once. One in changing shared records was not, and a test was added |

A long run found one defect that the normal tests had missed: the length of an array in one branch was required of the other. It is fixed.

Benchmarks: NOT RUN, apart from one measurement: a program that builds and transforms arrays of 1,000,000 numbers took 1.5 seconds, and the same loops in Python 0.6 seconds.

## Unresolved defects
None known.

## Residual risks
- The compiler, its tests, and the second evaluators have the same author. A shared misreading of the PRDs would go unnoticed.
- The rules have not been tried by economists. The likeliest surprises are index 0, `if … else …` continued by a `[` on the next line, and prices per unit, which have no type.
- A field that holds an array is copied when a function changes it, because the field stays in its record. Building a long array in a field is slow.
- Amounts of money are `F64` and not exact to the cent.
- Running out of memory still ends the process without a diagnostic. `max_data_bytes` makes this unlikely.

## Next
M4, numeric core. ADR-013 needs its comparison of least-squares methods first.
