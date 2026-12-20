# DIFF SUMMARY v4.1 — v4.0 → v4.1

This release repairs internal consistency and completeness only; it adds no new product subsystem or new release scope.

| Area | v4.0 defect | v4.1 change |
|---|---|---|
| Requirement IDs | PRD-local IDs reused with conflicting meanings | PRD 36 is authoritative; PRD 02–05 tables are generated from exact catalog statements; 33 local IDs are mapped; 12 aliases are retained as SUPERSEDED |
| Duplicate families | MEM/AGENT/SEC requirements overlapped | MEM-001→SEC-MEM-001; AGENT aliases→SEC-AG controls; SEC-AG-001→SEC-001; SEC-AG-008→SEC-002 |
| MVP scope | MVP labels extended into later proof/agent/security/numeric milestones | One MVP definition: M1–M2; release classes map M0–M14; no active dependency points forward |
| Test corpus | Preview types used for MVP rejection and some vectors lacked outputs | 29 registry vectors have one expected sidecar each; unit/currency tests are Preview 1; MVP negatives use supported primitives; paths standardized |
| Grammar | Function/contract binding and terminator/return rules were underspecified | MVP grammar v0.1 and separate Preview 1 contract grammar; `if` is an expression and `for` is bounded |
| Evidence states | CHECKED, VALIDATED, DISPROVED, NOT_RUN and implementation states were mixed | One seven-value evidence enum, one six-value implementation enum, and separate RUN/NOT RUN execution field; legacy mappings are documented |
| JSON Schemas | Conditional requirements were not enforced | Negative fixtures now reject invalid PROVED, mutating request, error diagnostic, MIR, intent, missing owner, and DEFERRED milestone cases |
| Governance | Risk rows lacked explicit scoring/ownership; future tooling priorities were overclassified as MUST | Ten risks include severity/likelihood/owner/mitigation/residual risk; OPT-003 moved to COULD; DATA-004, DX-001, DX-003 moved to SHOULD; active priority count is 143 MUST / 13 SHOULD / 9 COULD. Scope/Milestone, not Priority, determines release placement |
| Traceability | Requirement-family index was stale | Rebuilt from the catalog including superseded aliases and corrected SEC/SEC-AG families |
| Integrity | Manifest/checksum inventory could drift | Rebuilt SHA-256 inventory and manifest from the final directory; archive integrity rechecked |

## Evidence boundary
Expected sidecars are specification oracles. This package validation executes JSON Schema and consistency checks; it does not run a NEXA compiler, parser, interpreter, proof checker, or benchmark because those implementation components are not part of this specification pack.
