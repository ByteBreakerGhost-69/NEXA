# PRD 09 — AI Intent Engine & Program Synthesis

## 1. Status
AI intent and program synthesis are **experimental services**, not required for MVP compilation. They are not authoritative about semantics and cannot directly mark code correct, proved, safe, or optimal.

## 2. Intent schema
Required fields: `goal`, typed `inputs`, expected `outputs`, `assumptions`, hard `correctness_constraints`, `numeric_constraints`, `performance_objectives`, allowed `dependencies`, allowed `effects`, `acceptance_tests`, `risk_level`, and `approval_policy`. Natural language may add context but cannot replace required machine-readable fields.

## 3. Candidate workflow
1. Validate intent schema.
2. Check ambiguity and conflicts.
3. Query project symbols/types/contracts/dependencies.
4. Generate architecture options and task graph.
5. Produce candidate source/patches only in an isolated workspace.
6. Run deterministic parser/type/effect/contract checks.
7. Run tests and supported proof checks.
8. Benchmark only where measurement is meaningful.
9. Produce comparison report with provenance and limitations.
10. Require approval before applying high-risk changes or external effects.

## 4. Hard gates and optimization
A candidate failing correctness/safety/mandatory contracts is rejected regardless of speed. Eligible candidates can be compared across runtime, memory, energy, numerical error, reproducibility, maintainability, and complexity. Show tradeoffs; avoid an opaque “best” score.

## 5. Failure states
Ambiguous intent, conflicting constraints, unavailable model, timeout, invalid candidate syntax, type failure, proof unknown, test failure, benchmark instability, permission denial, and dependency security failure must be explicit terminal or retryable states.

## 6. Provenance
Record intent hash, project snapshot, model/provider/version, tool versions, candidate ID, prompt/template version, patch digest, validation commands/results, approvals, and timestamps. Sensitive content must be redacted according to policy.

## 7. Acceptance criteria
No model result can bypass validation. Plan-only mode performs no edits. Generated patch is reviewable. Reports distinguish AI estimates from actual compiler/test/proof/benchmark evidence. If model service is unavailable, ordinary compiler workflow remains operational.
