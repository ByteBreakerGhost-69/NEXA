# ADR-007 — Proof strategy and trusted checker

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002; informs VER-004, VER-005, VER-006, PROOF-001, PROOF-002
- Context: M5 must report `PROVED` only when a small trusted checker accepts a proof artifact. A solver's answer alone is not enough.
- Options:
  1. An SMT solver that writes proofs, and a separate checker for that proof format. Candidates: cvc5 with the Alethe format, checked by Carcara.
  2. Z3 with its own proof logs and a NEXA-written checker.
  3. Obligations translated to a proof assistant such as Lean, whose kernel is the checker.
- Evaluation criteria: size and independence of the checker, proof coverage for bounded integer logic, license, Windows support, artifact stability.
- Prototype/evidence: none, for a written reason (M0-001). Obligations come from typed contracts, and neither types nor contracts exist before M2 and M5. A prototype now would test hand-written formulas only. The candidates come from general knowledge and have not been verified on this machine.
- Decision: defer the choice. Option 1 is the working direction. A prototype is due before M5 starts and must cover a true, a false, and an undecided obligation, plus a tampered proof that the checker rejects.
- Consequences/trade-offs: nothing in M2 to M4 may depend on a particular solver.
- Security/numeric/verification impact: until this ADR is settled, no NEXA output may contain `PROVED`. Integer rules in ADR-004 were chosen so that each operation has one outcome to model. F64 proofs are out of scope for M5.
- Fallback: option 3 for a smaller set of obligations.
- Revisit trigger: start of M5 planning, or no candidate checker supports the needed logic.
