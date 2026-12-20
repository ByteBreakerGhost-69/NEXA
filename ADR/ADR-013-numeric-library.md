# ADR-013 — Linear-algebra library

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002, G-006; informs NUM-004, ECON-001
- Context: OLS and later estimators need matrix factorizations. PRD 38 prefers using established libraries over writing kernels.
- Options:
  1. A BLAS/LAPACK library such as OpenBLAS, through its C interface.
  2. Intel oneMKL: fast on Intel hardware, larger, and under a proprietary license.
  3. A library written in Rust, such as `faer`: no foreign code, but less widely used.
- Evaluation criteria: accuracy on ill-conditioned problems, repeatable results across thread counts, license, Windows build, speed.
- Prototype/evidence: none, for a written reason (M0-001). Candidates can only be compared through NEXA arrays and the numeric test classes of M4. The candidates come from general knowledge and have not been verified on this machine.
- Decision: defer the choice. Option 1 is the working direction, behind a NEXA-owned interface. A prototype is due before M4 starts and must compare at least two options on well- and ill-conditioned least-squares problems.
- Consequences/trade-offs: option 1 needs a prebuilt library or a C and Fortran toolchain, which ADR-001 avoided so far.
- Security/numeric/verification impact: results of external libraries are tested, not proved. Single-threaded execution is the reference.
- Fallback: option 3.
- Revisit trigger: start of M4 planning, or a licensing problem.
