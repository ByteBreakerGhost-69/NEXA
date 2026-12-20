# PRD 44 — Change Control & Release Checklist

## 1. Change request requirements
A change request must include: motivation, affected requirement IDs, affected PRDs/schemas, compatibility impact, security implications, numeric implications, verification impact, migration plan, tests, and rollback plan.

## 2. API/grammar/IR compatibility
- Grammar version changes when accepted syntax meaning changes.
- AST/IR schemas are explicitly versioned.
- Agent protocol is independently versioned from language syntax.
- Package manifests and lockfiles have schema versions.
- Binary ABI has a separate stability policy.
- Proof artifacts bind to source/obligation/logic/checker versions.

## 3. Release checklist
- [ ] Active milestone exit requirements met.
- [ ] Requirements catalog and traceability updated.
- [ ] Clean build and applicable CI suite passed.
- [ ] Positive/negative conformance corpus passed.
- [ ] Security and dependency review completed.
- [ ] Numeric conformance report available.
- [ ] Proof coverage report available for any verification claim.
- [ ] Benchmarks reviewed for fairness and repeatability.
- [ ] Compatibility and migration notes prepared.
- [ ] Known limitations, unsupported targets, and evidence categories published.
- [ ] No unresolved critical defects.

## 4. No-go conditions
Any fabricated test/proof/benchmark claim; unresolved critical security issue; unknown semantics in a claimed supported feature; incompatible artifact schema without migration; or incomplete evidence for a public performance/correctness claim blocks release.
