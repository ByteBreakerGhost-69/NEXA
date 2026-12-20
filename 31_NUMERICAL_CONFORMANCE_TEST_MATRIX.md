# Technical Appendix 31 — Numerical Conformance Test Matrix

## 1. Primitive arithmetic
Test signed zero, infinities, NaN propagation, subnormals, overflow, underflow, rounding ties, division by zero, conversion boundaries, and integer overflow policy.

## 2. Linear algebra
Test singular and near-singular matrices, ill-conditioned systems, rank deficiency, symmetry, positive semidefiniteness, eigenvalue edge cases, decomposition failures, and residual bounds.

## 3. Statistics/econometrics
Test constant variables, zero variance, tiny sample sizes, perfect collinearity, unbalanced panels, missing observations, extreme weights, high-leverage points, weak instruments, and convergence boundaries.

## 4. Parallel execution
Compare serial/parallel result behavior per numeric mode. Test reproducible reductions, race-free writes, cancellation, scheduling variation, and deterministic RNG streams.

## 5. Cross-backend
Compare CPU and GPU outputs with mode-specific acceptance rules. Record hardware, driver, library versions, and tolerances. Do not expect bitwise identity unless the selected mode explicitly guarantees it.

## 6. Test classifications
- Exact: expected bit/value equality.
- ULP bounded: maximum representational distance.
- Relative/absolute tolerance: numerical approximation.
- Statistical property: expected distributional property over repeated runs.
- Performance: runtime/memory under controlled benchmark protocol.
Every test states which classification it uses and why.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| NUM-006 | MUST | Every numeric test states exact/ULP/tolerance/statistical/performance classification. | Test metadata schema validation. |
| NUM-007 | SHOULD | Cross-backend comparison reports transfer, math library, and operation-order differences. | Cross-device report fixture. |
