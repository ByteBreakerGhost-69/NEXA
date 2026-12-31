# NEXA — Engineering Specification Pack v4.1

**Working codename:** NEXA (provisional; not trademark-cleared)  
**Specification status:** consistency-repaired engineering baseline; not implementation evidence  
**Audience:** engineering team, compiler researchers, domain-library developers, and Claude Code

## Product boundary
NEXA is proposed for Economics, Econometrics, AI/ML, and high-performance numerical computing. The compiler owns language syntax, semantics, frontend, IR, type checking, and compilation orchestration. Domain algorithms remain primarily in typed libraries. AI services propose designs/candidates but are not part of the trusted compiler core.

## Version 4.1 consistency changes
- PRD 36 is the single source of active requirement IDs and meanings.
- Legacy PRD-local identifiers are mapped in `ID_MIGRATION_MAP_v4.1.md`; conflicting old meanings are retired rather than silently reused.
- MVP is one definition only: M1–M2, consisting of parser, formatter, primitive type checker, and single-threaded CPU interpreter.
- Release classes map explicitly to M0–M14 in PRD 00 and PRD 21.
- Preview domain types and econometrics tests cannot be used as MVP rejection vectors.
- Verification/evidence and implementation status use separate canonical vocabularies; `RUN` / `NOT RUN` is a command-execution fact only.
- JSON Schemas enforce conditional invariants for PROVED proof results, mutating agent requests, error diagnostics, MIR metadata, intent requests, and requirements.
- Every registered test vector has an expected sidecar; diagnostic codes are centrally registered.
- Grammar v0.2 adds variables, arrays, records, enums, units, and matrices to grammar v0.1 (PRD 02 section 4.5).
- Grammar v0.1 defines terminators, tail expressions, `if` expressions, bounded loops, and Preview 1 contract binding.
- Risk register, catalog additions, traceability, hashes, and manifest are regenerated.

## Canonical scope values
| Scope | Meaning | Milestones |
|---|---|---|
| `M0_GATE` | Pre-release research/design gate, not a release | M0 |
| `MVP` | Minimal parser/type/interpreter prototype | M1–M2 |
| `PREVIEW_1` | Domain types, numeric core, contract prototype | M3–M5 |
| `PREVIEW_2` | Native backend, Econometrics A0, read-only agent/intent preview | M6–M9 |
| `PREVIEW_3` | JIT/interactive, CPU parallel, one GPU target, ecosystem | M10–M12 and M14 |
| `RESEARCH` | Verified-compilation/advanced optimization research only | M13 |
| `DEFERRED` | No scheduled implementation commitment | — |

Release placement is determined by the catalog `Scope` and `Milestone` columns. `Priority` does not define release timing; it defines whether a requirement blocks its assigned milestone.

## Canonical state vocabularies
- Verification/evidence: `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, `FAILED`.
- Implementation: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`.
- Command execution: `RUN` or `NOT RUN`, recorded separately.

## Version 4.1.1 corrections
Corrects MVP source spans, completes grammar v0.1, adds execution vectors, and defines one M0 sequence. Requirement IDs and the catalog are unchanged. See `CHANGELOG_v4.1.1.md`.

## Important files
- `compiler/` — the implementation, in Rust; `IMPLEMENTATION_STATUS.md` states what exists and how it was tested.
- `CLAUDE.md` — project-wide Claude Code rules.
- `36_REQUIREMENTS_CATALOG_V4_1.md` — authoritative requirements catalog.
- `ID_MIGRATION_MAP_v4.1.md` — legacy ID mappings and superseded aliases.
- `REQUIREMENTS_TRACEABILITY.md` — generated family-to-PRD index.
- `DIAGNOSTIC_REGISTRY.md` — stable compiler diagnostic codes.
- `40_MVP_SPEC_AND_CONFORMANCE_CORPUS.md` — MVP scope and golden corpus policy.
- `schemas/` — versioned JSON Schemas.
- `test-vectors/TEST_VECTOR_REGISTRY.json` — input-to-expected mapping.
- `SHA256SUMS.txt` — integrity hashes for all pack files except itself; `compiler/`, `tools/`, and `.github/` are tracked by Git only.
- `PACK_MANIFEST.json` — exact file inventory and counts.

## Start sequence
1. Read `CLAUDE.md`, PRD 00, PRD 21, PRD 36, PRD 40, and the ID migration map.
2. Inspect repository state.
3. Execute only the next single vertical slice listed by PRD 21; stop at its exit gate.
4. Use the catalog's active requirement IDs only.
5. Record actual commands and outcomes. Do not claim tests or proofs from expected-output files alone.

This pack is a specification, not proof that any implementation, benchmark, or formal proof exists.

## License
Copyright (c) 2026 ByteBreakerGhost-69. All rights reserved. The repository may be read, but using, changing, or distributing it needs written permission; see `LICENSE`. Third-party packages keep their own licenses.
