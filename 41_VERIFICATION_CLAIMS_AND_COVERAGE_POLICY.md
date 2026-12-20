# PRD 41 — Verification Claims & Coverage Policy v4.1

Implementation-state vocabulary is separate and uses only: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`. Execution status is separate and is only `RUN` or `NOT RUN`; it is not an implementation or verification status.
## 1. Canonical verification status vocabulary
The only verification/evidence statuses are `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, and `FAILED`. Definitions and mapping from legacy labels are in PRD 05. The implementation-state vocabulary is separate: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`.

`NOT RUN` describes whether a command was invoked. It is recorded in an execution log and must never appear as a proof status. `validated` is not a status label; use `TESTED` only after a named test has actually run and passed.

## 2. Coverage matrix
Every release publishes coverage rows for source constructs, IR passes, numeric operations, runtime calls, backend targets, and FFI boundaries. Each row uses exactly one canonical verification status and lists assumptions, tool versions, and scope. A separate implementation field reports whether the feature exists.

## 3. Proof report fields
Source hash, contract hash, obligation hash, proposition, assumptions, logic, solver/proof tool version, proof artifact digest, trusted checker/version, target model, verification status, resource budget, and reproducibility instructions. A `PROVED` result requires checker identity, artifact digest, and 64-hex obligation hash.

## 4. Forbidden shortcuts
- Green tests cannot be represented as formal proof.
- Solver `unsat` cannot become PROVED without a trusted proof validation path.
- LLM-generated proof text is never proof evidence.
- A runtime assertion on one dataset is not a proof for all inputs.
- Source-function verification does not prove external BLAS/GPU libraries or hardware.
- Implementation state such as `IMPLEMENTED` is not a verification result.

## 5. Acceptance criteria
Every public claim links to a coverage report. Out-of-scope constructs are listed. Checker/solver/backend/runtime changes invalidate relevant stale evidence. Invalid proof-result schemas are rejected before any status is shown to users.
