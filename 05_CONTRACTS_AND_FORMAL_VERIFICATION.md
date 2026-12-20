# PRD 05 — Contracts, Proof Obligations & Formal Verification v4.1

Implementation-state vocabulary is separate and uses only: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`. Execution status is separate and is only `RUN` or `NOT RUN`; it is not an implementation or verification status.
## 1. Canonical verification/evidence vocabulary
The only verification/evidence statuses are:
- `PROVED`: a trusted checker accepted an artifact for the exact proposition, obligation hash, assumptions, logic, and checker version.
- `RUNTIME_CHECKED`: a runtime assertion passed in one identified execution; it says nothing about all inputs.
- `TESTED`: a named finite test set passed; it is not a universal proof.
- `ASSUMED`: a premise is explicitly accepted but not established.
- `UNKNOWN`: a solver/checker timed out or could not decide.
- `UNSUPPORTED`: the construct is outside the configured verifier logic or coverage.
- `FAILED`: a counterexample was found or a required proof check was rejected.

`NOT RUN` is an execution fact about whether a command/test was invoked. It is not a verification status. `IMPLEMENTED`, `BLOCKED`, and `DEFERRED` are implementation states and must never appear as verification statuses.

### 1.1 Mapping from legacy vocabulary
| Legacy label / context | Canonical field/value | Rule |
|---|---|---|
| `validated` in a test/schema context | `TESTED` | Use only when a named validation test actually ran and passed. |
| `checked` without a stated execution | `UNKNOWN` | Do not infer a successful runtime check. |
| `CHECKED` for a single executed assertion | `RUNTIME_CHECKED` | Must include execution identity/inputs. |
| `RUNTIME_CHECKED` | `RUNTIME_CHECKED` | Retained unchanged. |
| `DISPROVED` / counterexample found | `FAILED` | Use only when a counterexample is produced or a required proof check is rejected. |
| `proved` / `PROVED` | `PROVED` | Requires trusted checker, artifact digest, and obligation hash. |
| `not covered` | `UNSUPPORTED` | Use when the feature is outside verification coverage. |
| `not run` / `NOT_RUN` | no verification status | Record in the separate command execution log only. |
| `specified`, `implemented`, `deferred`, `blocked`, `unknown` in implementation templates | implementation status vocabulary | Move to the implementation-status field, never to verification status. |

## 2. Normative requirements

| Canonical ID | Exact catalog statement | Release scope | Milestone |
|---|---|---|---|
| `VER-001` | Parse contracts into typed, symbol-resolved AST nodes. | PREVIEW_1 | M5 |
| `VER-002` | Generate stable obligation IDs from source/spec hashes. | PREVIEW_1 | M5 |
| `VER-003` | Distinguish PROVED, RUNTIME_CHECKED, TESTED, ASSUMED, UNKNOWN, UNSUPPORTED, FAILED. | PREVIEW_1 | M5 |
| `VER-004` | Solver timeout or unsupported logic never returns PROVED. | PREVIEW_1 | M5 |
| `VER-005` | Trusted checker validates proof artifact against exact obligation and assumptions. | PREVIEW_1 | M5 |
| `VER-006` | AI-generated proof text cannot directly set PROVED status. | PREVIEW_1 | M5 |
| `VER-007` | Generate source-mapped counterexample for supported false obligations. | PREVIEW_1 | M5 |
| `VER-009` | Include every declared assumption and axiom, with provenance, in every proof result and report. | PREVIEW_1 | M5 |
| `PROOF-001` | Proof artifacts bind to the exact obligation, assumptions, logic version, and checker version. | PREVIEW_1 | M5 |
| `PROOF-002` | Solver/proof search has explicit timeout, memory, and cancellation budgets. | PREVIEW_1 | M5 |
| `VC-001` | Formalize operational semantics for a restricted pure subset. | RESEARCH | M13 |
| `VC-002` | Prove or validate source-to-IR preservation for the restricted subset. | RESEARCH | M13 |
| `VC-003` | Publish trusted computing base and excluded boundaries. | RESEARCH | M13 |

These IDs are references to PRD 36; PRD 36 is the sole normative source. Legacy local IDs are mapped in `ID_MIGRATION_MAP_v4.1.md`.

## 3. Contract binding
A contract is syntactically attached to one function using the `with contract { requires ...; ensures ...; }` clause between its signature and body (defined in PRD 02). Contract parameter names must resolve to the function's exact parameters; `result` refers to the function's post-state return value. A contract cannot bind by a coincidentally matching free-standing name. Duplicate contract clauses or signature mismatch are errors.

## 4. Proof pipeline
Source contract → symbol resolution → normalization → obligation generation → solver/proof assistant candidate → trusted checker → evidence record. Solver status alone, LLM text, tests, or runtime assertions cannot issue PROVED. Proof records bind to source/contract/obligation hashes, assumptions, logic, checker/tool versions, and resource budget.

## 5. Floating-point and econometrics boundaries
Real-arithmetic proofs do not imply floating-point correctness. A proof must name its arithmetic model, rounding assumptions, exceptional-value policy, and supported transformations. An econometric identification assumption is a premise; the verifier cannot establish its real-world truth merely because it appears in source.

## 6. Acceptance criteria
Every proof result conforms to `schemas/proof-result.schema.json`. PROVED without checker/artifact/hash is rejected. Timeout returns UNKNOWN. Unsupported logic returns UNSUPPORTED. An explicit false postcondition returns FAILED with a counterexample when the solver supports one. Assumptions are always visible.
