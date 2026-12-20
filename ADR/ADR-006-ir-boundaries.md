# ADR-006 — HIR, MIR, and backend IR boundaries

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: IR-002, M0-001, M0-002; informs IR-001, IR-003, BACK-002
- Context: PRD 07 names three layers. M2 needs to know which of them exists first and what the interpreter runs.
- Options:
  1. Interpret the syntax tree directly, and add HIR later.
  2. Build a typed HIR in M2 and interpret it. Add MIR in M6.
  3. Build HIR and MIR in M2.
- Evaluation criteria: one definition of the semantics, no unused layers, stable source positions.
- Prototype/evidence: the lowering pass in `spikes/m0.2-backend/` went from the syntax tree straight to control flow. It had to find types again while lowering, which HIR would provide. Options 2 and 3 were not prototyped.
- Decision: option 2.

| Layer | From | Holds | Does not hold |
|---|---|---|---|
| Syntax tree | M1 | Source as written, comments, positions | Types, resolved names |
| HIR | M2 | Resolved symbols, a type for every expression, source positions; later units, contracts, and effects | Formatting, backend details |
| MIR | M6 | Explicit control flow, checked operations with their error positions, numeric mode, effects | Nested expressions |
| Backend IR | M6 | Cranelift IR, owned by the backend adapter | Anything NEXA needs to read back |

- Consequences/trade-offs: the HIR interpreter is the reference for program behavior, and backends are tested against it. Two layers must be kept in step from M6.
- Security/numeric/verification impact: ADR-005 found that backends drop metadata, so every NEXA fact must be used or recorded before backend IR. Contracts attach to HIR.
- Fallback: merge MIR into the backend adapter if M6 shows it adds nothing.
- Revisit trigger: the M5 contract work needs explicit control flow, or an M6 backend needs facts that MIR does not carry.
