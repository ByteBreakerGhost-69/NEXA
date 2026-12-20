# PRD 21 — Dependency-Aware Roadmap & Release Mapping v4.1

## 1. Release classes
| Release class | Milestones | Contents boundary |
|---|---|---|
| Pre-release gate (not a release) | M0 | Research decisions, grammar prototype, ADRs, risk register; no feature-complete product claim. |
| MVP | M1–M2 | Lexer/parser, AST/source spans, formatter, primitive type checker, single-threaded CPU interpreter/reference semantics. |
| Preview 1 | M3–M5 | Domain type foundation, numeric core, contract parsing/proof prototype with explicit evidence statuses. |
| Preview 2 | M6–M9 | Native backend, Econometrics A0, read-only agent protocol, intent-generated candidates in validation/sandbox workflow. |
| Preview 3 | M10–M12 and M14 | Interactive/JIT research preview, CPU parallelism, one selected GPU backend, and ecosystem hardening. |
| Research track (not a release promise) | M13 | Restricted verified-compilation and advanced optimization research. |
| Deferred | Unscheduled | Any requirement explicitly marked DEFERRED; no implementation commitment. |

### 1.1 M0 sequence (authoritative)
1. **M0.1 — parser spike.** The first and only initially authorized task, as specified in `CLAUDE.md`. Its accepted review permits M1 to start.
2. **M0.2 — backend comparison.** Compile one toy typed program through two candidate backends, satisfying `BACK-001`.
3. **M0.3 — remaining decisions.** Record ADRs for proof, numeric library, agent protocol, and GPU. A written reason for deferring the prototype is sufficient at M0 (`M0-001`); the prototype is then due before work starts on M5, M4, M8, and M12 respectively.

Full M0 exit requires every `M0_GATE` MUST requirement and is required before M2 starts. Tasks run one at a time. PRDs 22, 35, and 38 describe how to perform these tasks and do not add exit conditions.

## 2. Milestones and exact exit criteria
- **M0 — Feasibility gate:** complete M0.1–M0.3 in section 1.1 and every `M0_GATE` MUST requirement; record the initial grammar decision, ADRs, and risk register. Only M0.1 is a prerequisite for starting M1.
- **M1 — Lexer/parser/formatter:** implement grammar v0.1, AST/source spans, deterministic parser, formatter. Exit: all M1 positive/negative vectors match exact expected results; formatter idempotent.
- **M2 — Primitive semantics/type checker/interpreter:** function/module resolution, primitive types, bindings, operators, `if` expressions, bounded `for`, CPU interpreter. Exit: MVP corpus passes with exact result/diagnostics from a clean offline checkout.
- **M3 — Domain types:** records/enums/arrays and unit/shape foundations. Exit: preview type vectors pass.
- **M4 — Numeric core:** declared integer/F64 semantics, selected numerical routines, numeric metadata. Exit: numeric conformance vectors and reference tests pass.
- **M5 — Contracts prototype:** contract binding, obligation generation, proof evidence schema, trusted checker for bounded logic. Exit: false/true/unknown proof cases have expected status and all assumptions are reported.
- **M6 — Native backend:** selected backend, MIR lowering, semantic mapping, source maps. Exit: differential tests cover supported source subset.
- **M7 — Econometrics A0:** typed datasets, OLS/WLS scope chosen by method spec, inference, diagnostics, reference comparisons. Exit: estimator fixtures and provenance pass.
- **M8 — Read-only agent protocol:** versioned schema, semantic queries, capability gate, audit. Exit: read-only tests cannot mutate and malformed requests are rejected.
- **M9 — Intent candidate preview:** intent schema, plan/candidate generation, sandbox and deterministic validation. Exit: missing approval or failed compiler/test checks block candidate application.
- **M10 — Interactive/JIT preview:** shared semantics, cache rules, session export. Exit: consistency and invalidation tests pass.
- **M11 — CPU parallelism:** task model, ownership/cancellation and safe sharing. Exit: concurrency model and adversarial tests pass.
- **M12 — First GPU backend:** one selected backend, kernel subset, device memory/synchronization. Exit: device tests and fair numeric/performance report pass.
- **M13 — Verified compilation research:** restricted formal semantics, preservation theorem/translation validation, TCB. Exit: coverage report and proof artefacts are independently checked.
- **M14 — Ecosystem hardening:** package lock/provenance, LSP, debugger, profiler, compatibility rules. Exit: clean install/build/test and release checklist pass.

## 3. Dependency rules
No requirement may depend on a later milestone. The catalog's `Milestone` and `Depends on` columns are checked automatically. M13 research does not silently become a dependency of M14. A milestone may be split into smaller tasks, but must not skip predecessor contracts.

## 4. Vertical-slice sequencing
Only one active spike/task is assigned at a time. Each task must produce a working artifact and expected tests before the next task begins. See `35_M0_RESEARCH_SPIKES_AND_DECISION_MATRIX.md` and `CLAUDE.md`.

## 5. Exit record
Every milestone exit includes requirement IDs, commit hash, actual commands, test artifacts, evidence status, benchmark data if relevant, unresolved defects, and accepted residual risks.
