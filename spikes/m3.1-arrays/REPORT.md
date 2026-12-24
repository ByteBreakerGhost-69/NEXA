# ADR-008 Spike Report — Array and Data Representation

**Date:** 2026-12-24. **Scope:** M3 preparation. **Requirements:** M0-001 and M0-002 for ADR-008; informs TYPE-005, TYPE-006, and DATA-002.

## Questions
1. Should an array hold raw numbers or the interpreter's tagged values?
2. How are missing values marked, so that they stay distinct from NaN (TYPE-006)?
3. Are matrices stored by column or by row?
4. Does a slice copy its elements or share them, given ADR-003?

## Setup
Windows 11, Intel Core 3 N355, Rust 1.100.1, no dependencies. Every comparison first checks that all candidates give the same answer.

**Timings are rough.** Another job was using about half of the processor. `test-output.txt` holds three runs; the first two were disturbed most, and some of their figures are ten times those of the third. The tables show the third run. The text only relies on differences that also appeared in quieter runs during development, and no decision rests on a small difference.

## Results
**Storage**, 1,000,000 F64 values:

| | Bytes each | Sum, ms | Times 2, ms |
|---|---|---|---|
| Typed buffer | 8 | 1.6 | 5.1 |
| List of tagged values | 24 | 3.3 | 21.3 |

**Missing values**, 1,000,000 elements:

| | Bytes each | Sum, none missing | Sum, 30% missing | Add, none missing | Add, 30% missing |
|---|---|---|---|---|---|
| Buffer and bitmap | 8.125 | 1.5 | 1.1 | 5.5 | 8.6 |
| Marker NaN, as in R | 8 | 2.0 | 6.7 | 5.1 | 11.7 |
| Optional elements | 16 | 2.2 | 6.2 | 8.5 | 15.7 |

**Matrix layout**, 100,000 observations of 20 variables, ms:

| | Column-major | Row-major |
|---|---|---|
| Sum one variable | 0.14 | 0.71 |
| Subtract each variable's mean | 10.0 | 11.2 |
| Add a variable | 5.3 | 6.5 |
| Keep half of the observations | 18.9 | 3.8 |
| X'X, best method tried | 33.3 | 27.1 |

**Slices**, mean of every window of 1,000,000 values, ms:

| Window | Copy | Shared slice |
|---|---|---|
| 4 | 97 | 17 |
| 20 | 142 | 26 |
| 250 | 576 | 266 |

## Findings
1. **Typed buffers are the clear choice.** Tagged values take three times the memory and were slower in every run.
2. **A marker NaN is unsafe.** A missing value plus an ordinary NaN gave "missing" or "NaN" depending on the order of the operands and on the optimization level. A separate test program printed `NaN + missing = NaN` without optimization and `NaN + missing = missing` with it. Every operation would have to check for the marker, and external libraries would not.
3. **A bitmap costs almost nothing.** It takes one bit per element, was about as fast as the marker, and was the fastest at summing data with many missing values. An array known to be complete needs no bitmap at all.
4. **Neither matrix layout wins everywhere.** Column-major was faster on whole variables, and row-major on whole observations and on this program's X'X. The decision therefore rests on other grounds: a variable of a column-major matrix is a plain slice, LAPACK's native interface and R use this order, and columnar data files match it. External libraries will compute X'X in practice (ADR-013).
5. **Shared slices work with value semantics.** Changing a slice copied only the slice, never the whole array, and left the original unchanged. A slice whose original was gone changed in place.
6. **Slices make bitmaps harder.** A slice can start in the middle of a bitmap word. Every function that reads the bitmap must handle that; removing this handling from the prototype broke two tests.

## A measurement error avoided
At first, adding arrays of optional elements appeared to take 111 to 197 ms. The cause was one way of writing the loop in Rust, not the representation: a plain loop took 4 to 8 ms in the same runs. The table uses the plain loop.

## Tests
`cargo test`: 11 of 11 passed. They compare slices at many offsets, and 3,000 random changes to arrays that share storage, with plain lists. Three deliberate defects were tried: ignoring shared storage, ignoring bitmap offsets, and losing the start of a slice. The first exposed a weak test, which was improved; all three were then detected.

## Limitations
- Only F64 was tried. Bool, I64, String, dates, and nested arrays were not.
- A small slice keeps the whole original in memory. The prototype does not address this.
- Shape checking (TYPE-005) and syntax were not part of this spike.
- No external library was called, so its layout needs are known from documentation, not tested.

## Recommendation
Adopt the representation proposed in `ADR/ADR-008-array-representation.md`.
