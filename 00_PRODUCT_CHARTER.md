# PRD 00 — Product Charter, Scope & Success Measures v4.1

## 1. Product statement
NEXA is a proposed AI-native programming language and scientific-computing environment focused on Economics, Econometrics, AI/ML, and numerical computing. It combines an original adaptive language, deterministic compiler semantics, domain-aware types, mathematical contracts, evidence-aware AI tools, and staged execution. NEXA is a working codename, not a cleared public name.

## 2. Scope boundary
Domain algorithms live primarily in typed libraries. Compiler intrinsics are reserved for language semantics and operations that need compiler support. Broad general-purpose systems programming beyond compiler/runtime needs is not an MVP objective.

## 3. Single MVP definition
MVP is **exactly M1–M2** and contains only: lexer/parser, versioned grammar, AST/source spans, canonical formatter, primitive type checker for `Bool`, `I64`, `F64`, `String`, and `Unit`, typed function signatures, immutable local bindings, basic expressions, `if/else`, bounded `for`, and a deterministic single-threaded CPU interpreter/reference executor.

MVP excludes unit/currency/probability/refinement types, records/enums/arrays/Option/Result, contracts and proof checking, econometrics, intent/agent APIs, native backend, JIT, GPU, concurrency, package registry, and verified compilation. Design work in M0 does not authorize implementation before its assigned milestone.

## 4. Release mapping
| Release class | Milestones | Scope |
|---|---|---|
| Pre-release gate (not a release) | M0 | One sequential research/prototype gate and ADRs; no product claim. |
| MVP | M1–M2 | Parser, formatter, primitive type checker, single-threaded CPU interpreter. |
| Preview 1 | M3–M5 | Domain type foundation, numeric core, contract/proof prototype. |
| Preview 2 | M6–M9 | Native backend, Econometrics A0, read-only agent protocol, intent candidate preview. |
| Preview 3 | M10–M12 and M14 | JIT/interactive, CPU parallelism, one GPU backend, ecosystem hardening. |
| Research track | M13 | Restricted verified-compilation and advanced optimization research; no release promise. |
| Deferred | Unscheduled | No implementation commitment. |

M0 is a gate, not a release. M13 is a research track. PRD 21 is the sequencing authority.

## 5. Canonical status vocabularies
**Verification/evidence status** (only these values): `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, `FAILED`.

**Implementation status** (only these values): `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`.

**Command execution** is a separate log field: `RUN` or `NOT RUN`. Neither value is a verification status. Benchmark measurements are evidence attached to a record, not a status value.

## 6. Success measures
M2 MVP corpus passes from a clean offline checkout. Negative vectors fail for the correct reason and exact span. M5 proof prototype distinguishes proved, failed, unknown, unsupported, runtime-checked, tested, and assumed. M7 econometrics reference fixtures match within declared tolerances. Performance and correctness claims are bounded by reproducible evidence.
