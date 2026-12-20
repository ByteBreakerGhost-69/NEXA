# CHANGELOG v4.1 — Consistency Repair

## Scope
This release contains only consistency, migration, validation, and completeness corrections requested for v4. No new product subsystem or release scope was introduced.

## Normative ID repairs
- PRD 36 is the single source for active IDs and their exact meanings.
- PRD 02–05 tables are regenerated from catalog text; superseded legacy aliases are excluded from active tables.
- Legacy code reuse was eliminated: conflicting local IDs are documented in `ID_MIGRATION_MAP_v4.1.md` under `LEGACY-PRDxx-<ID>`; superseded aliases remain in the catalog only as historical records.
- Added remapped unique IDs `SEM-009` (binding initialization/immutability), `TYPE-012` (Probability range), and `VER-009` (assumption provenance) to preserve previously documented requirements without reusing legacy identifiers.
- Merged duplicate families: `MEM-001 → SEC-MEM-001`; `AGENT-002..005/007 → SEC-AG-*`; `SEC-AG-001 → SEC-001`; `SEC-AG-008 → SEC-002`. `SEC-001` is the single canonical deny-by-default capability policy for runtime external effects and AI-agent tool calls.

## Scope and milestone repairs
- Single MVP definition: M1–M2 only (parser, formatter, primitive type checker, single-threaded CPU interpreter).
- Added explicit mapping `M0_GATE`, `MVP`, `PREVIEW_1`, `PREVIEW_2`, `PREVIEW_3`, `RESEARCH`, `DEFERRED` to milestones M0–M14.
- Corrected Preview/Research assignments for type/proof/agent/security/numeric/runtime rows; no active requirement may depend on a later milestone.
- Removed erroneous M0 dependencies on later agent/QA milestones.

## Golden corpus and grammar
- Moved Quantity/unit and Currency mismatch vectors to Preview 1.
- MVP invalid vectors use MVP-supported syntax/types and have expected outputs.
- Renamed/standardized invalid vectors under `types/invalid/`.
- Added/maintained a sidecar oracle for every registered vector (29 vectors after this consistency pass); all registry paths resolve, including the renamed `false_postcondition.draft.nx` fixture.
- Added the nine-category baseline diagnostic registry plus preview-specific diagnostic codes.
- Corrected EBNF block production, terminators, tail expressions, `if/else` expression, bounded loop, and Preview 1 function-bound contract clause.
- Corrected the false-postcondition fixture to implement `x - 1` while declaring `ensures result > 0`.
- Tiered examples explicitly; `Refined<>` is Research M13 and OLS is Preview 2/M7, not MVP.

## Schema and evidence repairs
- Canonical evidence statuses: `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, `FAILED`.
- Separate implementation statuses: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`.
- `RUN`/`NOT RUN` is command-execution metadata only.
- Schemas now conditionally require proof checker/digest/hash, mutating approval/idempotency, diagnostic location/reason, MIR metadata, intent approval/allowed dependencies, and requirement owner/DEFERRED support.
- Added negative and positive schema fixtures, including rejection of a DEFERRED requirement carrying a numbered milestone.

## Governance and traceability
- Recalibrated optional/future optimization and tooling priorities: `OPT-003` → COULD; `DATA-004`, `DX-001`, and `DX-003` → SHOULD. Their scope/milestone assignments and normative statements are unchanged. Active priority distribution: 143 MUST, 13 SHOULD, 9 COULD.
- Risk register includes severity, likelihood, owner, mitigation, and residual risk for R-01..R-10.
- V4-added catalog rows have normalized area, specific failure behavior, and explicit dependency rationale.
- Rebuilt requirements traceability from the catalog.
- Corrected ADR template references and made Claude Code's first assignment one sequential M0.1 parser spike only.
- Regenerated `PACK_MANIFEST.json` and `SHA256SUMS.txt`.

## Verification limits
Expected-output sidecars are specification oracles, not claims that a compiler/verifier executed the test vectors. This consistency-repair build runs JSON Schema, ID/dependency/path/corpus/hash checks; it does not implement or execute NEXA compiler code.
