# ADR-010 — First GPU backend

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002, G-008; informs GPU-001, RT-003
- Context: PRD 35 asks M0 only to survey GPU approaches. G-008 requires CPU behavior to be settled first, and M12 is the first GPU milestone.
- Options: CUDA for NVIDIA; HIP for AMD; SYCL; LLVM's GPU targets, directly or through MLIR; calling existing GPU libraries without compiling kernels.
- Evaluation criteria: hardware the team and users have, toolchain size, numeric guarantees, stability of interfaces, testability.
- Prototype/evidence: none, for a written reason (M0-001). There is no array type, MIR, or device memory model to compile from. The M0.2 spike confirmed only that the LLVM build lists NVIDIA and AMD targets and that Cranelift has no GPU target.
- Decision: defer, with no working direction. A survey and prototype are due before M12 starts.
- Consequences/trade-offs: language and library design before M12 must not assume one vendor.
- Security/numeric/verification impact: GPU results will be compared with CPU reference results under declared tolerances (NUM-003).
- Fallback: call an existing GPU library through FFI and compile no kernels.
- Revisit trigger: start of M12 planning, or a primary user group needs GPU execution sooner.
