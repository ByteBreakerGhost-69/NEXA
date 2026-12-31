# ADR-013 Spike Report — Least Squares

**Date:** 2027-01-01. **Requirements:** M0-001 and M0-002 for ADR-013; informs NUM-004 and ECON-006.

## Question
Which method should solve least-squares problems: a small one written for NEXA, or a library?

## Setup
`src/main.rs` has two methods of about 60 lines each: normal equations with a Cholesky factorization, and Householder QR on columns scaled to length 1, largest remaining column first. `compare.py` runs both and two LAPACK methods, called through SciPy, on 12 problems. The reference is the exact solution of the same `F64` data in rational arithmetic, so no published result is trusted.

## Results
Correct decimal digits of the worst coefficient; an `F64` holds about 16:

| Problem | Condition | Normal equations | Householder | LAPACK `gelsy` | LAPACK `gelsd` |
|---|---|---|---|---|---|
| Random, 2 to 10 variables | 1 to 2 | 15.0–15.3 | 14.6–15.4 | 15.2–15.8 | 14.7–15.4 |
| Longley's employment data | 5e9 | 7.2 | 11.1 | 11.1 | 10.9 |
| Polynomial of degree 5 | 6e6 | 6.3 | 9.1 | 9.7 | 9.4 |
| Polynomial of degree 8 | 1e11 | 0.0 | 5.1 | 5.3 | 4.9 |
| Polynomial of degree 10 | 1e14 | 0.0 | 3.2 | 3.3 | 2.2 |
| Columns of size 1, 1e-9, and 1e9 | — | 15.6 | 15.3 | singular | singular |
| Nearly equal columns, 1e-5 apart | 2e5 | 5.3 | 10.3 | 12.7 | 11.0 |
| Nearly equal columns, 1e-9 apart | 2e9 | 0.0 | 6.4 | 5.7 | 5.7 |
| Constant and two dummies that add up to it | — | singular | singular | singular | singular |

## Findings
1. **Normal equations are not acceptable.** They gave no correct digit on three problems, without a warning.
2. **Householder QR is as accurate as LAPACK** on these problems.
3. **Scaling the columns matters.** With its usual settings, LAPACK calls a good problem singular when its variables differ in size, as output in dollars and an interest rate do.
4. The classic mistake of one dummy too many is detected by every method.

## Limitations
- Twelve problems, one machine. No proof of accuracy.
- Speed was not measured. LAPACK will be much faster on large matrices.
- Weighted, sparse, and rank-deficient problems were not tried.

## Recommendation
Use the Householder method, written in Rust without a dependency. Revisit when speed matters.

## Reproduce
```
cargo build --release
python compare.py
```
`compare.py` needs NumPy and SciPy. `test-output.txt` holds the output.
