# PRD 08 — Optimizer, Backend Strategy & Code Generation

## 1. Goal
Produce native artifacts while preserving NEXA's defined semantics, effects, numeric mode, ownership, and contracts.

## 2. Backend strategy
M0 compares LLVM directly, MLIR-to-LLVM, Cranelift, and other suitable options. Do not lock the project to one backend based only on familiarity. Criteria: target coverage, optimization quality, debug information, compile time, GPU paths, semantic mapping, licensing, maintenance, and ability to validate transformations.

## 3. Pass contract template
Each pass must state:
- pass ID and version;
- required input IR schema/dialect;
- preconditions and invariants;
- output schema and invariants;
- allowed effects and numeric modes;
- semantic-preservation claim;
- proof, translation-validation, differential-test, or trusted-pass evidence;
- time/memory budgets;
- rollback behavior;
- positive and negative test corpus.

## 4. Optimization ordering
MVP: no aggressive optimization; use reference interpreter or conservative lowering. Later: constant folding, constant propagation, dead-code elimination guarded by effect semantics, inlining, loop transforms, vectorization, profile-guided optimization, tensor fusion, and device-specific transforms.

## 5. LLVM semantic hazard
LLVM IR has poison/undef/undefined-behavior rules used to enable optimization. Frontend lowering must prove or establish that NEXA source rules satisfy each LLVM precondition. Undefined behavior must not be introduced by incorrectly adding flags such as no-wrap assumptions. Reference: https://llvm.org/docs/UndefinedBehavior.html and https://llvm.org/docs/LangRef.html.

## 6. Floating-point policy
Reassociation, FMA contraction, vector reductions, and parallel reductions are numeric-semantic transformations. Each is gated by mode and error constraints. Strict mode may disable them. Approximate mode requires a documented error budget and test/analysis method.

## 7. Code generation contract
Input: validated backend IR, target triple, ABI, numeric options, feature set. Output: artifact, debug/source maps, build manifest, diagnostics. Errors: unsupported target feature, linker mismatch, resource limit, codegen failure. No silent change to target or numeric mode.

## 8. Acceptance criteria
Passes run only on declared compatible IR. Transformation regression suite catches invalid rewrites. Source mapping works for initial backend. Build manifest identifies backend version and target. Performance reports compare equal algorithms and input conditions.
