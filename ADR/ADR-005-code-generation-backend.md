# ADR-005 — Code-generation backend

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: BACK-001, M0-001, M0-002; informs BACK-002, BACK-003, IR-002, SEM-004
- Context: M6 needs a native backend. NEXA checks I64 arithmetic and reports exact error positions, and its F64 arithmetic is strict by default. BACK-001 requires evaluating at least two approaches. Nothing before M6 depends on this decision.
- Options:
  1. Cranelift.
  2. LLVM, from NEXA's own IR.
  3. MLIR, lowered to LLVM.
- Evaluation criteria: semantic fit, generated speed, compile speed, targets, debug information, metadata, size, maintenance.
- Prototype/evidence: options 1 and 2 in `spikes/m0.2-backend/`; results in its `REPORT.md`. Option 3 was not prototyped, because it has no ready-made build for this setup and its main benefit concerns accelerators, which start at M12.
- Decision: use Cranelift as the first backend in M6, behind a small NEXA-owned interface like the spike's `Emit`. Plan for LLVM as a second, optimizing backend, not as a replacement.
- Rationale: Cranelift gives defined results where LLVM has undefined behavior, so an early mistake is less likely to become silent miscompilation. It compiled 300 functions 14 times faster than `opt` and `llc` at `-O2`, installs as ordinary Rust crates, and can also serve the M10 JIT. Its code was about as fast for calls and scalar F64.
- Consequences/trade-offs: integer loops with overflow checks ran 2.8 times slower than with LLVM. Cranelift has no GPU targets and writes no debug sections, so NEXA must produce DWARF or CodeView itself for BACK-003. Heavy numerical work is expected to come from external libraries through FFI first (PRD 38), which limits the effect on early users.
- Security/numeric/verification impact: neither backend preserves NEXA metadata reliably, so units, contracts, and proofs must be discharged or recorded before lowering to a backend. An LLVM backend needs a reviewed list of every operation whose LLVM form can be undefined. Cranelift's version must be pinned, and its license reviewed before distribution.
- Fallback: LLVM through the same interface. The spike already contains a working emitter.
- Revisit trigger: a representative NEXA workload in M6 or M7 runs more than twice as slowly as with LLVM; work on the M12 GPU backend begins; or Cranelift drops a target NEXA supports.
