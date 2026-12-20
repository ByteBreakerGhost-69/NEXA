# Technical Appendix 32 — CLI & Project Manifest Specification

## 1. CLI command groups
- `nexa init`: create project skeleton.
- `nexa check`: parse/type/effect/contract pre-check without producing final artifact.
- `nexa build`: compile project.
- `nexa run`: execute supported artifact.
- `nexa test`: run unit/integration tests.
- `nexa verify`: run configured proof checks.
- `nexa fmt`: format source.
- `nexa doc`: generate documentation.
- `nexa profile`: capture profile.
- `nexa bench`: run benchmark suite.
- `nexa env`: report compiler/target/runtime environment.
All commands need `--json` for structured agent consumption and stable exit-code policy.

## 2. Project manifest
Candidate manifest fields:
- project name and version;
- minimum/maximum compiler compatibility;
- source roots and module paths;
- dependencies and features;
- default target;
- numeric mode defaults;
- verification policy;
- allowed capabilities;
- build/test/benchmark targets.

## 3. Exit codes
Define stable categories for success, source error, type error, verification failure, test failure, configuration error, dependency error, permission denied, runtime failure, and internal compiler failure.

## 4. Logging
Human-friendly output by default; machine-readable JSON on request. Secrets are redacted. Logs include compiler version and target. Do not print misleading success when a subcommand partially failed.

## 5. Acceptance criteria
Fresh project can be initialized, checked, built, run, and tested from CLI. JSON schema is documented. Exit codes are stable and tested.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| CLI-001 | MUST | CLI has stable exit code categories and JSON output mode. | CLI integration suite. |
| CLI-002 | MUST | Manifest declares compiler compatibility and feature/numeric/verification policies. | Manifest schema tests. |
