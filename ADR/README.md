# Architecture Decision Records

Use `ADR_TEMPLATE.md` for every architecture decision. Each accepted decision must cite active requirement IDs from `36_REQUIREMENTS_CATALOG_V4_1.md`, include alternatives/evidence/tradeoffs/fallback/revisit triggers, and update affected PRDs and tests. `python tools/governance_check.py` checks the required fields.

Do not use superseded legacy IDs from `ID_MIGRATION_MAP_v4.1.md` in new decisions.

| ADR | Subject | Decision | Prototype or choice due |
|---|---|---|---|
| 001 | Compiler language | Rust | — |
| 002 | Parser | Hand-written recursive descent | — |
| 003 | Memory model | Value semantics with last-use hand-over | — |
| 004 | Numeric semantics of the MVP | Strict; division toward zero | — |
| 005 | Code-generation backend | Cranelift first, LLVM later | — |
| 006 | IR boundaries | HIR in M2, MIR in M6 | — |
| 007 | Proof strategy | Deferred; solver plus separate checker as direction | Before M5 |
| 008 | Array and data representation | Typed buffers, bitmap for missing, column-major | — |
| 009 | Agent protocol | Deferred; JSON-RPC as direction | Before M8 |
| 010 | First GPU backend | Deferred | Before M12 |
| 011 | Package manifest and resolver | Not written | Before M14 |
| 012 | Project name | Not written | Before any release under the name |
| 013 | Linear-algebra library | Deferred; BLAS/LAPACK as direction | Before M4 |
| 014 | Type and scope rules of the MVP | Strict rules | — |
| 015 | Terminal library for the interactive session | `crossterm`, in the command only | — |
| 016 | M3 language | Proposed: index from 0, `var`, strict arrays, explicit missing | — |

Each ADR states whether it is proposed or accepted. Accepting a deferral accepts the delay and its due date, not a technology.
