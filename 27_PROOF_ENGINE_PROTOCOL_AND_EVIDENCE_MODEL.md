# Technical Appendix 27 — Proof Engine Protocol & Evidence Model

## 1. Obligation object
Each obligation should carry:
- stable obligation ID;
- source symbol and source span;
- normalized proposition;
- originating contract clause;
- assumptions and axioms;
- logic/theory identifier;
- numeric model if relevant;
- proof status;
- solver/checker versions;
- timeout and resource budget;
- proof artifact or counterexample reference.

## 2. Proof status transitions
`GENERATED → PROVED | FAILED | UNKNOWN | UNSUPPORTED`.
Runtime checks and tests are separate evidence channels and cannot transition an obligation to PROVED. An assumption may discharge a proof only when explicitly introduced as a premise and displayed in the result.

## 3. Solver adapter
Input: normalized obligation, logic profile, resource budget.
Output: proof candidate, counterexample (which maps to `FAILED` for the obligation), unknown, timeout, or unsupported.
The adapter must normalize solver-specific output into a stable NEXA schema.

## 4. Trusted checker
- Small, deterministic, independently testable.
- Validates proof artifact against the exact obligation hash.
- Rejects mismatched source/obligation hashes.
- Rejects malformed artifacts and unsupported proof rules.
- Does not download code or execute arbitrary scripts as part of proof validation.
- Records checker version and trusted assumptions.

## 5. Cache rules
Cache key includes obligation hash, assumptions, logic version, checker version, relevant compiler version, and proof dependencies. Any change to these inputs invalidates or rechecks the proof.

## 6. Counterexamples
Where supported, present concrete values and map them back to source parameters. Mark partial or solver-generated counterexamples as such. Do not imply every failed proof has a counterexample; UNKNOWN is a valid result.

## 7. Acceptance tests
Invalid artifact rejected; valid artifact accepted; altered obligation invalidates artifact; timeout is UNKNOWN; unsupported floating-point construct remains unsupported; LLM-generated proof text without checker artifact is not accepted.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| PROOF-001 | MUST | Proof artifacts bind to exact obligation, assumptions, logic version, and checker version. | Tampering/staleness tests. |
| PROOF-002 | MUST | Solver resource budgets include timeout, memory, and cancellation. | Budget exhaustion tests. |
