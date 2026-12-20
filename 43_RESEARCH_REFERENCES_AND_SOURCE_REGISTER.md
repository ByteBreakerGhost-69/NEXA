# PRD 43 — Research References & Technical Source Register

Sources below are primary or authoritative technical references used to ground the architecture. They do not mean NEXA must adopt the cited technology. Review license terms before any code reuse; for example, CompCert source licensing is not a blanket permission for commercial embedding.

| Area | Source | What it establishes | NEXA design implication |
|---|---|---|---|
| MLIR architecture | [MLIR Language Reference](https://mlir.llvm.org/docs/LangRef/) | Dialects define operations, attributes, and types and can coexist/lower. | Evaluate MLIR for domain IR/backends; keep a NEXA-owned semantic layer. |
| MLIR passes | [MLIR Pass Management](https://mlir.llvm.org/docs/PassManagement/) | Pass infrastructure and restrictions for transformations. | Every pass needs declared preconditions/invariants and testing. |
| GPU IR | [MLIR GPU Dialect](https://mlir.llvm.org/docs/Dialects/GPU/) | Mid-level GPU launch abstractions; docs caution the dialect may change. | Isolate behind adapter and pin versions; do not treat it as stable public NEXA API. |
| LLVM semantics | [LLVM Undefined Behavior Manual](https://llvm.org/docs/UndefinedBehavior.html) and [LLVM LangRef](https://llvm.org/docs/LangRef.html) | LLVM UB, undef, poison, and freeze semantics affect optimization. | Lowering must preserve NEXA semantics and avoid invalid LLVM assumptions. |
| Verified compiler | [CompCert documentation](https://compcert.org/doc/) and [CompCert research](https://compcert.org/research.html) | Machine-checked correctness for a specified C subset and compiler pipeline. | Verified compilation is achievable only with defined scope, semantics, and proof artifacts. |
| Verified ML | [CakeML](https://cakeml.org/) | HOL formal semantics and verified compiler backend for defined ML subset. | Study TCB, semantics, and staged proof strategy. |
| Proof assistant kernel | [Lean Reference](https://lean-lang.org/doc/reference/latest/) and [Lean External Kernels](https://lean-lang.org/doc/reference/latest/External-Kernels/) | Elaborated proofs are checked by a small core kernel; automation is outside core. | Separate proof search/AI assistance from trusted proof checking. |
| SMT | [Programming Z3](https://theory.stanford.edu/~nikolaj/programmingz3.html) and [Z3 Proof Logs](https://microsoft.github.io/z3guide/programming/Proof%20Logs/) | SMT solves supported logical fragments; proof artifacts can vary in granularity. | Use solver adapters, resource budgets, and validated evidence; don't treat every solver status as a proof. |
| Floating point | [IEEE 754-2019](https://standards.ieee.org/ieee/754/6210/) | Standard specifies formats, operations, rounding, and exception conditions. | Specify NEXA numeric semantics; don't infer cross-device identity from IEEE compliance alone. |
| GPU execution | [CUDA kernel programming](https://docs.nvidia.com/cuda/cuda-programming-guide/02-basics/writing-cuda-kernels.html) and [CUDA memory model](https://docs.nvidia.com/cuda/cuda-programming-guide/05-appendices/cuda-cpp-memory-model.html) | Grid/block/thread hierarchy and scoped synchronization. | Define a real GPU execution and memory model, not just generic “GPU support”. |
| Numerical reproducibility | [oneMKL Numerical Reproducibility](https://www.intel.com/content/www/us/en/docs/onemkl/developer-reference-dpcpp/2025-0/numerical-reproducibility.html) | Conditional reproducibility modes exist under specified conditions. | Reproducibility must be tiered and scoped to algorithm/backend. |
| Probabilistic language | [Stan Reference Manual](https://mc-stan.org/docs/reference-manual/index.html), [How Stan Works](https://mc-stan.org/docs/stan-users-guide/how-stan-works.html) | Language defines differentiable log-density target and connects to inference/posterior tools. | Keep probabilistic language/modeling and inference engine as explicit layers. |
| Agent security | [JetBrains AI Agent Security Best Practices](https://www.jetbrains.com/pages/ai-agents/security/security-best-practices/) | Least privilege, narrow tools, validation, untrusted content, approval and sandbox. | Make policy enforcement host-side and deny by default. |
| Reproducible workflows | [Snakemake documentation](https://snakemake.readthedocs.io/en/stable/) | Workflow descriptions can record parameters, code, software and reports. | NEXA scientific workflows should capture full provenance and environment. |

## Reference interpretation policy
- Prefer normative standards, official manuals, project repositories, and peer-reviewed papers over blog posts or encyclopedic summaries.
- A cited source supports only the claim in its “What it establishes” column.
- Version-sensitive technologies require pinned versions and re-evaluation during M0.
- Do not copy source implementations without license review.
