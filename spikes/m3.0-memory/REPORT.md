# ADR-003 Spike Report — Value Semantics for Arrays

**Date:** 2026-12-21. **Scope:** M3 preparation. **Requirements:** M0-001 and M0-002 for ADR-003; informs SEC-MEM-001 and SEC-MEM-002.

## Question
ADR-003 chose value semantics as its working direction: every array behaves as an independent value, as in R. Can that work without copying large arrays again and again?

## Setup
Windows 11, Intel Core 3 N355, Rust 1.100.1, no dependencies. `src/main.rs` contains a small interpreter for a language with immutable variables, arrays, `push`, `set`, `get`, `sum`, and a loop that carries one value from round to round (`fold`). Arrays share storage through a reference count and are copied when changed while shared. Two models run the same programs:

- **Naive:** reading a variable adds a reference, so the variable always still holds its array during a change.
- **Last use:** the compiler finds the last read of each variable, and that read hands the array over instead of sharing it.

Hand-written Rust that changes one vector in place serves as the lower bound.

## Results
`cargo run --release`; full output in `test-output.txt`. Every model gave the same result as the native code in every run.

Times include building the array.

| Workload, n = 100,000 | Naive | Last use | Native |
|---|---|---|---|
| Build with `push` | 21,255 ms, 5.0 billion elements copied | 9.3 ms, no copy | 0.1 ms |
| Double every element | 34,074 ms, 15.0 billion copied | 47.0 ms, no copy | 0.2 ms |
| Keep the original, double a version | 47,359 ms, 15.0 billion copied | 47.9 ms, one copy | 0.6 ms |
| Read a shared array in a loop | 34,775 ms, 5.0 billion copied | 25.2 ms, no copy | 0.3 ms |

With last use, every workload made exactly the copies that value semantics require: none, except one where the program keeps the original. Time grew in proportion to n up to 1,000,000 elements. The naive model grows with the square of n and was not run at 1,000,000.

## Findings
1. **Value semantics is practical, but only with last-use analysis.** Without it, building an array element by element copies the whole array at every step.
2. **Copies become predictable.** A copy happens exactly when an older version is used again later. This can be explained to users, and a compiler could point out where it happens.
3. **Evaluation order matters.** In `set(a, i, get(a, i) * 2)`, `a` can be handed over only if variable arguments are fetched after the other arguments. NEXA evaluates left to right (ADR-014), so the hand-over must happen when the operation runs, not when the argument is read. Values are immutable, so this changes no result.
4. **Reads inside a loop never hand a value over**, unless the variable is the one the loop carries. Each round reads it again.
5. **The interpreter costs time.** The prototype was 29 to 169 times slower than native code at 1,000,000 elements, depending on the workload. (An earlier version of this report wrongly said 30 to 50.) That is the price of interpretation, not of the memory model; the M6 backend addresses it.

## Limitations
- No function calls. An array passed to a function and returned changed needs the same hand-over at the call; this was not tested.
- No nested arrays, records, closures, or concurrency. Concurrency would need atomic reference counts or a separate design (M11).
- Programs are built by hand in Rust, not parsed from NEXA source. The analysis is a sketch, not the compiler's.
- One machine, one run per size.

## Status
ADR-003 was accepted by the project owner on 2026-12-24. SEC-MEM-001 and SEC-MEM-002: `NOT_STARTED`.

## Recommendation
Adopt value semantics with reference counting, copying when shared, and last-use hand-over, as proposed in `ADR/ADR-003-memory-model.md`. Test function calls in the M3 implementation before arrays are released.
