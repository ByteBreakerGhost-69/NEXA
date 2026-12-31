# PRD 13 — Numerical Semantics, Stability & Reproducibility

## 1. Objective
Define arithmetic modes precisely enough that programmers, optimizers, libraries, and hardware backends know which numerical transformations are permitted.

## 2. Proposed modes
- `strict`: preserve specified operation semantics; disable transformations not justified by those semantics.
- `reproducible`: repeatability within an explicitly stated toolchain/device/algorithm scope.
- `fast`: permit selected transformations; document altered rounding/association.
- `approximate`: requires a numeric error budget and validation method.
- `exact`: selected integer/rational/decimal computations with explicit overflow/scale behavior.
Names and exact behavior must be fixed through ADR-004 before MVP numeric semantics freeze.

## 3. IEEE 754 relation
Use IEEE 754-2019 as the primary reference for supported floating formats, rounding, and exception conditions. Conformance to IEEE 754 does not imply identical results for distinct operation sequences, parallel reduction trees, math-library implementations, or device architectures. Standard reference: https://standards.ieee.org/ieee/754/6210/.

## 4. Required semantic topics
Format; rounding; subnormals; NaN; infinities; signed zero; overflow/underflow; division by zero; FMA contraction; conversion; transcendental library accuracy; parallel reduction order; atomics; host/device differences.

## 5. Reproducibility tiers
- **R0 repeatable run:** same executable/environment inputs.
- **R1 same-target deterministic:** repeatable on same target/toolchain under restrictions.
- **R2 cross-thread-count:** repeatable across selected scheduling/thread configurations.
- **R3 cross-device:** tolerance-bounded or statistically equivalent across named devices; bitwise equality only when separately demonstrated.
Each function/library method declares the tier it supports.

## 6. Error evidence
Error statements distinguish mathematically proven bounds, conservative analytical bounds, empirical estimates, and test tolerances. `ErrorBound<T>` cannot imply proof solely from a floating-point sample test.

## 7. Parallel numerical behavior
Parallel summation/reduction order can change results. Provide reproducible reduction algorithms where feasible and disclose cost. Vendor-specific reproducibility modes are examples of scoped guarantees, not universal language guarantees. Intel oneMKL documents conditional numerical reproducibility under specified circumstances: https://www.intel.com/content/www/us/en/docs/onemkl/developer-reference-dpcpp/2025-0/numerical-reproducibility.html.

## 7.1 Implemented in M4
Only `strict` exists. Everything runs on one thread, so results have tier R1, and the arithmetic and functions use no platform library, so they also agree between platforms that follow IEEE 754. `NUMERIC_FUNCTIONS.json` is the registry of numeric functions; `tools/numeric_check.py` measures them.

## 8. Acceptance criteria
A conformance suite covers boundary/exception cases. Numeric mode appears in IR/build manifests. Optimizer obeys mode. Cross-device output is judged under declared equality/tolerance policy. Every numeric library routine states supported precision and limitations.
