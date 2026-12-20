# Technical Appendix 33 — Initial Language Subset & Tiered Reference Examples v4.1

## 1. Purpose
Define exactly what is MVP and label every later example. This document does not authorize features beyond the catalog scope.

## 2. MVP subset (M1–M2 only)
- module declaration and `use` syntax, with explicit terminators; only single-module programs can be checked and run (ADR-014);
- `//` line comments;
- zero-parameter `main` as the execution entry point;
- function declarations with typed parameters and return type;
- primitive types `Bool`, `I64`, `F64`, `String`, `Unit`;
- immutable `let` bindings;
- literals, arithmetic, comparisons, function calls;
- `if/else` expression with matching branch types;
- bounded half-open `for start..end` loops with interpreter iteration budget;
- tail-expression implicit return and explicit `return`;
- deterministic parser, formatter, primitive type checker, and single-threaded CPU interpreter.

**Not MVP:** records, enums, arrays, Option/Result, Quantity/Currency/Probability/Refined types, contracts, proof engine, OLS, intent blocks, agents, JIT, GPU, concurrency, package manager, native backend.

## 3. Example tiers
### Tier A — MVP / M1–M2 (target: parse + type-check + interpreter execution; not run evidence)
```nexa
module demo.clamp;
fn clamp(value: F64, low: F64, high: F64) -> F64 {
  if value < low { low } else { if value > high { high } else { value } }
}
```
Expected: valid source; result for `clamp(5.0, 0.0, 4.0)` is `4.0`.

### Tier B — Preview 1 / M3 (illustrative source; not MVP parse/run evidence)
```nexa
module demo.units;
fn add_lengths(a: Quantity<I64, Meter>, b: Quantity<I64, Meter>) -> Quantity<I64, Meter> {
  a + b
}
```
Expected: valid only after the Tier B unit types and operators are implemented. It is not expected to parse/type-check/run under MVP.

### Tier C — Research M13: proof-aware refinement (not MVP)
```nexa
module demo.refinement;
type PositiveF64 = Refined<F64, value > 0.0>;
```
Expected: unsupported in MVP and Preview 1. `Refined<>` is a Research M13 example tied to proof-aware type states; it is illustrative until the research subset and type-level semantics are specified.

### Tier D — Preview 2 / M7 (illustrative API sketch; not MVP parse/run evidence)
```nexa
module demo.ols;
spec = OLS(outcome = y, regressors = [x1, x2], inference = HC3, missing = Reject);
result = estimate(spec, data);
```
Expected: illustrative only until the econometrics package is implemented and its method specification is validated. It must not be described as a parse/run example for the MVP subset.

### Tier E — Preview 1 (M5): contract-bound function (not MVP)
```nexa
module demo.contracts;
fn positive_identity(x: I64) -> I64
with contract {
  requires x > 0;
  ensures result > 0;
}
{ x }
```
Expected: Preview 1 contract parser and bounded verifier may prove the postcondition only when a trusted checker accepts the proof artifact. MVP must reject the contract clause as a deferred feature. The example is a syntax/verification target, not a claim of an executed proof.

## 4. Example classification rule
Every source example in the pack must include `tier`, `grammar_version`, `expected_result`, and `evidence_kind` in `test-vectors/TEST_VECTOR_REGISTRY.json`. An illustrative example is not a conformance test. A preview example cannot be used as evidence that MVP supports the feature.

## 5. Acceptance criteria
MVP examples parse and run in M1–M2. Preview examples are marked unsupported by MVP and only tested at their assigned milestone. Every runnable/negative example has an expected sidecar.
