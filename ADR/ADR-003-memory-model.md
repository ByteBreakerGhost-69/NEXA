# ADR-003 — Memory and ownership model

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002; informs SEC-MEM-001, SEC-MEM-002, SEM-009
- Context: PRD 03 section 5 asks M0 to compare ownership/borrowing with regions. The MVP has no arrays, references, mutation, or resources, so its values need no memory management beyond the interpreter's own. The first need comes with arrays in M3.
- Options:
  1. Ownership and borrowing, as in Rust: no run-time cost, but users must learn lifetimes.
  2. Regions: cheap bulk release, but lifetimes are still visible in programs that keep data for long.
  3. Value semantics: every value behaves as an independent copy, and the implementation shares storage until one is changed. This is close to how R behaves, at the cost of reference counts and occasional copies.
- Evaluation criteria: safety without aliasing errors, learning cost for economists, predictable copies of large arrays, fit with parallel and device memory.
- Prototype/evidence: none. A prototype needs arrays and mutation, which do not exist before M3. The comparison is judgement, not measurement.
- Decision: defer the choice. Option 3 is the working direction, because it adds no new concept for the primary users. A prototype with arrays is due before M3 implementation starts.
- Consequences/trade-offs: M2 must not expose anything that reveals whether values share storage. No memory-safety claim comparable to Rust's may be made.
- Security/numeric/verification impact: immutable values keep M2 free of aliasing. Device buffers and external resources will need explicit lifetimes under any option (SEC-MEM-005).
- Fallback: option 1, limited to resources and buffers.
- Revisit trigger: the M3 prototype shows unpredictable copies of large arrays, or concurrency work in M11 needs stronger guarantees.
