# PRD 38 — Architecture Decision Matrix v4

## 1. Decision status
This document gives **provisional recommendations**, not frozen technology choices. Final selection requires M0 prototypes and ADRs.

## 2. Candidate evaluation
| Decision | Candidates | Provisional direction | Why | Risks / validation |
|---|---|---|---|---|
| Compiler host language | Rust, C++, OCaml, others | Prototype in Rust or OCaml; decide after team/tool survey | Strong implementation ecosystems and suitable compiler construction support | Build same small parser/type checker in top candidates; compare iteration speed and libraries |
| Parser | handwritten recursive descent, PEG, LR parser generator | Prefer deterministic parser with explicit grammar; technology open | Good diagnostics and controlled syntax evolution matter more than novelty | M0 compare grammar complexity, diagnostics, incremental support |
| IR/backend | LLVM, MLIR→LLVM, Cranelift | NEXA-owned HIR/MIR; evaluate MLIR for multi-level lowering, LLVM for CPU backend | MLIR dialects and passes suit domain/accelerator lowering; LLVM has mature codegen | MLIR GPU dialect may change; adapter/version pinning; formal mapping burden |
| Proof assistant | Lean, Rocq/Coq, HOL4 | Do not select until the proof spike | Kernel-based proof checking is a sound architectural pattern | Compare extraction, libraries, language integration, learning cost, proof artifact formats, and license constraints |
| SMT | Z3 and alternatives | SMT adapter, not hard-coded public API | Efficient automation for decidable fragments | Proof artifacts can vary in granularity; validate independently |
| Numerics | system BLAS/LAPACK, OpenBLAS, oneMKL, vendor libraries | Interop first; wrapper layer | Avoid rebuilding mature kernels | License, ABI, reproducibility, CPU/GPU feature matrix |
| GPU | CUDA, HIP, SYCL, MLIR GPU, other | One backend only after CPU semantics | Narrow support is testable | Memory model, device availability, driver/toolchain churn |
| Bayesian inference | Stan, other inference systems, own engine | Adapter/library integration first | Inference diagnostics and algorithms are substantial subsystems | API/serialization boundary and runtime dependency |
| Agent protocol | JSON-RPC/LSP extensions/MCP-style adapter | Versioned typed protocol plus host policy gate | Stable contract and permission enforcement | Do not make protocol itself an authorization system |

CompCert is a research/reference point for verified-compiler architecture, not an assumed NEXA dependency. Its public repository describes non-commercial restrictions for the evaluation release; any reuse requires a separate license review.

## 3. Evaluation criteria
Score 1–5 and record evidence: semantic fit, mature ecosystem, target coverage, diagnostics/debugging, formal validation potential, security, license, maintenance, build complexity, performance, contributor availability, and migration cost.

## 4. M0 experiments
Parser and backend experiments are mandatory in M0. The others may be deferred with a written reason under `M0-001`; see PRD 21 section 1.1 for order and due dates.

- Parser: prototype 2–3 syntax variants and validate positive/negative samples.
- Backend: compile same toy typed program through two candidate backends.
- Proof: encode one postcondition, force SAT/UNSAT/UNKNOWN, inspect proof evidence and validate exact artifact.
- Numeric: compare stable linear algebra library options and licenses.
- Agent: exercise read-only semantic query and blocked destructive command.
- GPU: evaluate architecture and toolchain only; do not build broad runtime.

## 5. Decision gate
An ADR selecting a technology is accepted only with prototype code/results; an ADR deferring a selection records the written reason instead. Both need explicit assumptions, risks, fallback plan, and revisit trigger. Marketing claims or model-generated comparisons alone are insufficient.
