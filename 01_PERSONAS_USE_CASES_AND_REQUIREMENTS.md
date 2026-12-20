# PRD 01 — Personas, User Journeys & Requirements

## 1. Personas
- **Research economist:** imports economic datasets, validates schema, estimates models, runs robustness checks, and creates reproducible reports.
- **Econometrician:** needs explicit estimator settings, panel/time-series abstractions, inference options, diagnostics, and numerical control.
- **AI/ML engineer:** needs tensors, model/runtime interoperability, accelerator execution, and deterministic experiment metadata.
- **Compiler engineer:** needs precise semantics, IR inspection, stable APIs, and backend extensibility.
- **AI coding agent:** needs machine-readable project state, symbols, types, contracts, obligations, test status, and permission-limited tools.
- **AI design system:** needs architecture, dependency graphs, API contracts, domain models, and constraints for system-design proposals.

## 2. User journeys
### UJ-001 Estimate a panel model
Import data → validate schema and panel keys → specify estimator and assumptions → fit model → inspect estimate, uncertainty, diagnostics, and provenance → export reproducible report.
Failure cases: duplicate keys, malformed periods, missing-data ambiguity, incompatible units, singular matrix, non-convergence, or undeclared assumptions.

### UJ-002 Agent implements a contracted function
Agent reads manifest → queries compiler for symbols/types/contracts → proposes plan → previews patch → compiler checks syntax/types/effects → verifier checks supported obligations → tests run → agent reports exact evidence.
Failure cases: solver timeout, unsatisfied postcondition, public API change, test failure, or missing permission.

### UJ-003 Optimize a kernel
Profiler identifies a hotspot → user specifies numeric mode and error tolerance → optimizer creates candidate → tests and contracts validate → benchmark repeats → candidate is accepted only if hard constraints pass.
Failure cases: benchmark noise, error-budget violation, unsupported device, or regression.

### UJ-004 Interactive research
Start session → import and inspect data → explore transformations/models → capture environment and random state → export source/notebook → rerun from clean environment.
Failure cases: hidden session state, missing dependency, or non-reproducible data source.

## 3. Requirement priority
- MUST: blocks milestone completion.
- SHOULD: expected unless cost/risk is recorded.
- COULD: optional future capability.
- DEFERRED: explicitly outside current milestone.

## 4. Cross-cutting requirements

| Canonical ID | Exact catalog statement | Scope | Milestone |
|---|---|---|---|
| `FR-C-001` | Version every machine-consumed schema and record the schema version in produced artefacts. | M0_GATE | M0 |
| `FR-C-002` | Keep implementation state and verification/evidence state in separate fields and reports. | M0_GATE | M0 |
| `FR-C-003` | Keep parsing, primitive type checking, and CPU reference execution available without AI or network services. | MVP | M2 |
| `FR-C-004` | Every error diagnostic includes a valid source location or a non-empty reason why a location is unavailable. | MVP | M1 |
| `FR-C-005` | Bound parser input size, nesting, token count, and elapsed work using explicit host-configured limits. | MVP | M1 |
| `FR-C-006` | Label every code example with its release tier and state whether it is illustrative, parse-tested, or execution-tested. | MVP | M2 |
| `FR-C-007` | Require deterministic validation before any generated or edited source can be treated as an accepted project change. | PREVIEW_2 | M9 |

The seven identifiers and their meanings are defined normatively in PRD 36. The canonical verification/evidence vocabulary is `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, and `FAILED`; implementation state and command execution are separate fields.
## 5. UX requirements
- Beginner quick start compiles a minimal program.
- Researchers can inspect assumptions and diagnostics without reading compiler internals.
- Agents can retrieve semantic facts without scraping unstructured text.
- Diagnostics provide concise summary plus detailed explanation and related source spans.
- Advanced features must not make common functions needlessly verbose.

## 6. Acceptance criteria
Each persona has an end-to-end example. Main journeys have integration tests or explicit prototype test plans. Failure states have diagnostics. Agent-generated recommendations are visibly distinct from authoritative compiler/test/proof results.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| UX-003 | MUST | Each primary persona has one documented end-to-end journey with inputs, outputs, and known failure cases. | CI example or reviewed prototype flow. |
| UX-004 | SHOULD | Every workflow states required user permissions and data sensitivity. | Permission and data classification review. |
