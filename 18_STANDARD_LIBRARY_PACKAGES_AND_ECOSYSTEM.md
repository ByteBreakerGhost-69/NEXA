# PRD 18 — Standard Library, Packages & Ecosystem

## 1. Objective
Create a maintainable ecosystem while keeping the compiler core small.

## 2. Core vs package boundary
Compiler/runtime core: primitive types, memory, effects, essential collections, result/error types, contracts, module system, basic numeric operations.

Standard library: text, collections, filesystem abstractions, time, synchronization, formatting, serialization, test framework.

Official package candidates:
- `nexa.numeric`
- `nexa.linalg`
- `nexa.stats`
- `nexa.probability`
- `nexa.economics`
- `nexa.econometrics`
- `nexa.data`
- `nexa.ai`
- `nexa.accelerator`
- `nexa.visualization` (interop-first)

## 3. Manifest metadata
Package name/version, compiler compatibility, dependencies, target support, effects/capabilities, license, source repository, numeric behavior, and optional verification metadata.

## 4. Package manager
Version resolution, lockfile, offline cache, dependency graph, provenance, platform features, reproducible install/build, security/license reporting, and clear conflict diagnostics. Start with local and Git-based dependencies before operating a public registry.

## 5. Compatibility
Semantic versioning where appropriate, deprecation windows, compiler/stdlib compatibility matrix, migration guides, and explicit experimental API labels.

## 6. Acceptance criteria
Local dependency resolution and lockfile work. Clean environment reproduces dependency graph. Manifest validation is tested. Official examples build in CI.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| PKG-003 | LATER | Package resolver produces deterministic lockfile output for fixed manifest/index state. | Resolver reproducibility test. |
| PKG-004 | LATER | Packages declare license and target compatibility metadata. | Manifest schema/registry validation. |
