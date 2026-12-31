# ADR-013 — Linear-algebra library

- Status: accepted
- Date: 2026-12-20, revised 2027-01-01 under the project owner's delegation of all decisions. It replaces the deferral of 2026-12-20.
- Requirement IDs: M0-001, M0-002, G-006; informs NUM-004, ECON-001
- Context: OLS and later estimators need matrix factorizations. PRD 38 prefers using established libraries over writing kernels.
- Options:
  1. A BLAS/LAPACK library such as OpenBLAS, through its C interface.
  2. Intel oneMKL: fast on Intel hardware, larger, and under a proprietary license.
  3. A library written in Rust, such as `faer`: no foreign code, but less widely used.
  4. A small method written for NEXA.
- Evaluation criteria: accuracy on ill-conditioned problems, repeatable results across thread counts, license, Windows build, speed.
- Prototype/evidence: `spikes/m4.0-least-squares/` compared two small methods and two LAPACK methods with exact solutions on 12 problems. Householder QR with scaled columns was as accurate as LAPACK. It also solved a problem that LAPACK called singular because its columns differ in size. Normal equations lost every digit on three problems. Options 2 and 3 were not tried.
- Decision: option 4 for M4 and M7: Householder QR with scaled columns and pivoting, in Rust, without a dependency. It is behind NEXA's own functions, so a library can replace it.
- Consequences/trade-offs: no foreign code, no download, and the same result on every platform. It is slower than LAPACK on large matrices; how much was not measured. PRD 38 prefers established libraries, and this is an exception for a small, well-known method that is checked against exact solutions.
- Security/numeric/verification impact: accuracy is tested, not proved. A matrix whose columns depend on each other, to working precision, is reported instead of solved. Execution uses one thread.
- Fallback: option 1.
- Revisit trigger: speed on large data matters, or a method needs eigenvalues, singular values, or sparse matrices.
