# Legacy ID Migration Map v4.1

PRD 36 is the sole normative source of active requirement IDs. Earlier PRD-local identifiers are historical aliases, not a second namespace for active requirements. When a legacy local code collided with an existing catalog ID that had a different meaning, the old local meaning is recorded here as `LEGACY-<PRD>-<ID>` and never reuses the active code. Requested absent codes are retained in PRD 36 as `SUPERSEDED` rows when their meaning is already covered. Distinct existing requirements that were previously assigned a colliding local code receive a new unique ID only to preserve that already-documented behavior; no new product scope is introduced.

| Legacy reference | Previous meaning | Canonical replacement | Disposition | Notes |
|---|---|---|---|---|
| `LEGACY-PRD02-SYN-001` | Publish a versioned EBNF for the supported subset. | `SYN-001` | MAPPED | Mapped to canonical grammar publication requirement. |
| `LEGACY-PRD02-SYN-002` | Define tokenization, identifier normalization, escapes, comments, numeric literals, and source offsets. | `SYN-006` | MAPPED | Lexical/token/Unicode/precedence grammar requirements consolidated into canonical grammar details. |
| `LEGACY-PRD02-SYN-003` | Define operator precedence and associativity. | `SYN-006` | MAPPED | Precedence/associativity is part of the canonical grammar specification. |
| `LEGACY-PRD02-SYN-004` | Define block termination and indentation/brace policy. | `SYN-001` | MAPPED | Grammar/terminator syntax retained under the canonical grammar requirement. |
| `LEGACY-PRD02-SYN-005` | Define modules/imports/visibility and cyclic import rules. | `SYN-001` | PARTIAL_MAPPING | Module/import syntax retained in grammar; visibility and cycle resolution are not claimed as MVP behavior and must be separately scoped only if already present in an approved milestone. |
| `LEGACY-PRD02-SYN-006` | Define canonical formatter output. | `SYN-005` | MAPPED | Formatter behavior maps to canonical formatter idempotence/semantic-preservation requirement. |
| `LEGACY-PRD02-SYN-007` | Preserve stable source spans and node identities. | `SYN-003` | SUPERSEDED_ALIAS | Legacy alias is superseded; source spans and stable node kinds are canonicalized under SYN-003. |
| `LEGACY-PRD02-SYN-008` | Deterministic parse; parser must not query an LLM. | `SYN-008` | SAME_MEANING | The requested missing ID is now in the catalog with this no-model/no-network parser meaning. |
| `LEGACY-PRD03-SEM-001` | Define evaluation order. | `SEM-001` | SAME_MEANING | Same semantics retained. |
| `LEGACY-PRD03-SEM-002` | Define integer overflow for each primitive type. | `SEM-002` | SAME_MEANING | Same semantics retained. |
| `LEGACY-PRD03-SEM-003` | Define division-by-zero behavior. | `NUM-001` | MAPPED | Numeric operation behavior is owned by numeric semantics, not general error propagation. |
| `LEGACY-PRD03-SEM-004` | Define variable initialization and mutation. | `SEM-009` | MAPPED_NEW_ID | Reassigned to a new unique ID; SEM-006 remains reserved for its original effects meaning and is superseded into SEM-004. |
| `LEGACY-PRD03-SEM-005` | Define error propagation. | `SEM-003` | MAPPED | Error/absence semantics map to canonical typed error propagation. |
| `LEGACY-PRD03-SEM-006` | Define effects and prevent optimizer reordering observable effects. | `SEM-004` | SUPERSEDED_ALIAS | Newly added legacy alias is marked SUPERSEDED because the canonical catalog already owns this meaning as SEM-004. |
| `LEGACY-PRD03-SEM-007` | Define panic/abort boundary. | `SEM-007` | SAME_MEANING | Newly added catalog ID carries this same meaning. |
| `LEGACY-PRD03-SEM-008` | Defer concurrency semantics until memory model ADR and tests are approved. | `SEM-008` | SAME_MEANING | Newly added catalog ID retains this deferred meaning; no release milestone assigned. |
| `LEGACY-PRD04-TYPE-001` | Prohibit implicit conversion that loses precision. | `TYPE-002` | MAPPED | Canonical type checker itself is TYPE-001; lossy-conversion rule maps to TYPE-002. |
| `LEGACY-PRD04-TYPE-002` | Incompatible units cannot be added/subtracted. | `TYPE-003` | MAPPED | Unit algebra maps to the canonical unit-compatibility requirement. |
| `LEGACY-PRD04-TYPE-003` | Currency conversion requires explicit dated rate context. | `TYPE-004` | MAPPED | Currency semantics map to the canonical dated/source-tagged conversion requirement. |
| `LEGACY-PRD04-TYPE-004` | Matrix multiplication checks inner shape dimensions. | `TYPE-005` | MAPPED | Static matrix/tensor shape compatibility maps to TYPE-005. |
| `LEGACY-PRD04-TYPE-005` | Runtime shape checks are explicit for dynamic dimensions. | `TYPE-005` | CONSOLIDATED | Dynamic shape checks are consolidated into TYPE-005; static mismatch is compile-time, dynamic mismatch runtime. |
| `LEGACY-PRD04-TYPE-006` | Missing value is distinct from NaN. | `TYPE-006` | SAME_MEANING | Same semantics retained. |
| `LEGACY-PRD04-TYPE-007` | Assumption, checked value, and proven value are distinct. | `TYPE-007` | SAME_MEANING | Same semantics retained; canonical statuses are defined in PRD 05. |
| `LEGACY-PRD04-TYPE-008` | Invalid Probability values are rejected. | `TYPE-012` | MAPPED_NEW_ID | Moved to a new unique ID so the existing catalog TYPE-008 keeps its bounded type-level computation meaning. |
| `LEGACY-PRD04-TYPE-009` | Type-level work has bounded resources. | `TYPE-008` | SUPERSEDED_ALIAS | Newly added legacy alias is SUPERSEDED into the catalog’s existing TYPE-008 requirement. |
| `LEGACY-PRD05-VER-001` | Parse contracts into typed AST nodes. | `VER-001` | SAME_MEANING | Same core meaning retained; canonical AST is symbol-resolved. |
| `LEGACY-PRD05-VER-002` | Bind parameters/result to resolved symbols. | `VER-001` | CONSOLIDATED | Consolidated into the canonical typed, symbol-resolved contract AST requirement. |
| `LEGACY-PRD05-VER-003` | Generate stable obligation IDs and normalized propositions. | `VER-002` | MAPPED | Obligation identity maps to canonical stable source/spec-hash requirement. |
| `LEGACY-PRD05-VER-004` | Distinguish canonical verification states. | `VER-003` | MAPPED | Status semantics map to canonical verification vocabulary. |
| `LEGACY-PRD05-VER-005` | Solver timeout returns UNKNOWN. | `VER-004` | MAPPED | Timeout/unsupported logic rule maps to canonical no-false-PROVED requirement. |
| `LEGACY-PRD05-VER-006` | Proof checker validates artifact against obligation hash. | `VER-005` | MAPPED | Trusted proof artifact checking maps to canonical checker requirement. |
| `LEGACY-PRD05-VER-007` | Assumptions are included in proof report. | `VER-009` | MAPPED_NEW_ID | Moved to a unique ID so the existing VER-007 counterexample requirement is not overwritten. |
| `LEGACY-PRD05-VER-008` | AI-generated proof text cannot create PROVED. | `VER-006` | SUPERSEDED_ALIAS | Newly added legacy alias is SUPERSEDED into the catalog’s canonical AI-proof anti-forgery requirement. |

## Catalog superseded aliases

| Catalog ID | Lifecycle | Superseded by | Historical meaning |
|---|---|---|---|
| `SEM-006` | SUPERSEDED | `SEM-004` | Legacy effects/order requirement, already owned by canonical SEM-004. |
| `SYN-007` | SUPERSEDED | `SYN-003` | Legacy source-span/node-identity requirement consolidated with canonical syntax-node/source-span contract. |
| `TYPE-009` | SUPERSEDED | `TYPE-008` | Legacy bounded type-level computation requirement. |
| `VER-008` | SUPERSEDED | `VER-006` | Legacy AI-proof anti-forgery requirement. |
| `MEM-001` | SUPERSEDED | `SEC-MEM-001` | Legacy memory/resource ownership requirement. |
| `AGENT-002` | SUPERSEDED | `SEC-AG-002` | Legacy separation of read/write capabilities. |
| `AGENT-003` | SUPERSEDED | `SEC-AG-004` | Legacy host path-scope enforcement. |
| `AGENT-004` | SUPERSEDED | `SEC-AG-005` | Legacy approval gate for high-risk actions. |
| `AGENT-005` | SUPERSEDED | `SEC-AG-003`, `SEC-AG-006` | Legacy request validation and untrusted-data policy. |
| `AGENT-007` | SUPERSEDED | `SEC-AG-007` | Legacy secret redaction requirement. |
| `SEC-AG-001` | SUPERSEDED | `SEC-001` | Duplicate deny-by-default capability policy for agent tools; merged into the single runtime-and-agent capability policy. |
| `SEC-AG-008` | SUPERSEDED | `SEC-002` | Legacy sandbox/isolation requirement for untrusted candidate code. |

## Duplicate-family boundary decisions

- `SEC-001` is the single deny-by-default, least-privilege capability policy for runtime external effects and AI-agent tool calls; `SEC-AG-001` is retired into it.
- `SEC-002` is the single resource-limited sandbox requirement for untrusted/candidate code; `SEC-AG-008` is retired into it.
- `SEC-MEM-001` is the canonical memory/resource ownership ID; `MEM-001` is retired.
- `AGENT-002..005/007` permission/security aliases are retired into the relevant `SEC-AG-*` controls; `AGENT-001` and `AGENT-006` remain active because they define protocol envelope and audit behavior.

The PRDs 02–05 use only active canonical IDs. Superseded aliases are not valid dependency targets.
