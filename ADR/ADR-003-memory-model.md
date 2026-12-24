# ADR-003 — Memory and ownership model

- Status: accepted
- Date: 2026-12-21, accepted by the project owner on 2026-12-24. It replaces the deferral accepted on 2026-12-20.
- Requirement IDs: M0-001, M0-002; informs SEC-MEM-001, SEC-MEM-002, SEM-009
- Context: PRD 03 section 5 asks for a comparison of ownership/borrowing with regions. M3 adds arrays, the first values large enough for copies to matter. NEXA's users are economists, many of whom know R, where every value behaves as an independent copy.
- Options:
  1. Ownership and borrowing, as in Rust: no run-time cost, but users must learn lifetimes.
  2. Regions: cheap bulk release, but lifetimes are still visible in programs that keep data for long.
  3. Value semantics with reference counting: storage is shared and copied only when a shared array changes.
  4. Option 3 plus last-use hand-over: the compiler finds the last read of each variable, and that read passes the storage on instead of sharing it.
- Evaluation criteria: safety without aliasing errors, learning cost for economists, predictable copies of large arrays, fit with parallel and device memory.
- Prototype/evidence: `spikes/m3.0-memory/` compared options 3 and 4 against native code on four workloads up to 1,000,000 elements. Option 3 copied the whole array at every step: building an array of 100,000 elements and doubling each one took 34 seconds. Option 4 made exactly the copies that value semantics requires and grew linearly: 47 ms for the same work. Options 1 and 2 were not prototyped; their cost to users is judgement.
- Decision: option 4. Arrays and later aggregate values are immutable values with reference-counted storage. A change copies the storage only if another live value shares it. The last read of a variable hands its storage over. Arguments that are variables are fetched when the operation runs, after the other arguments.
- Consequences/trade-offs: programs never see shared storage, so there are no aliasing errors to learn about. A copy happens exactly when an older version is used again, which documentation and tools can explain. Each array carries a reference count. The compiler needs a last-use analysis on HIR before arrays ship.
- Security/numeric/verification impact: immutable values without cycles need no garbage collector and cannot leak through cycles. Hand-over changes no result, because values are immutable. Concurrency will need atomic counts or a separate design (M11). Device buffers and external resources still need explicit lifetimes (SEC-MEM-005).
- Fallback: option 1, limited to resources and device buffers.
- Revisit trigger: the M3 implementation copies where this analysis did not, function calls defeat the hand-over, or M11 finds reference counts too costly for parallel work.
