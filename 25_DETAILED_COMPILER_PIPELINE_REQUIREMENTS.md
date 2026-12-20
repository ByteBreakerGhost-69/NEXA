# Technical Appendix 25 — Detailed Compiler Pipeline Requirements

## 1. Project loading
Input: project manifest, source roots, lockfile, target, feature flags.
Output: normalized build graph.
Checks: duplicate package names, incompatible compiler versions, cyclic module rules, missing dependencies, unsupported target flags.
Acceptance: same manifest/lockfile yields same dependency graph.

## 2. Lexing
Requirements: Unicode policy, identifier normalization policy, numeric literal grammar, string escaping, comments/doc comments, source byte/character offset mapping.
Failure behavior: invalid encoding and unterminated literals produce bounded diagnostics, not panic.
Tests: Unicode identifiers, malformed escapes, very long tokens, nested/comment edge cases.

## 3. Parsing
Requirements: deterministic grammar, precedence table, error recovery, AST source spans, stable node kinds.
Failure behavior: parser recovery must not produce executable AST for an invalid module unless an explicit error node is retained and later stages reject it.
Tests: golden ASTs, fuzzing, malformed nesting, ambiguous-looking syntax.

## 4. Name resolution
Requirements: lexical scopes, module imports, visibility, aliases, generic parameter scope, shadowing rules, qualified names, cyclic import detection.
Output: every reference is either linked to a stable symbol ID or has an unresolved-name diagnostic.
Tests: shadowing, ambiguous imports, private symbol access, re-export cycles.

## 5. Type/effect checking
Requirements: unification or inference strategy, generic constraints, refinement constraints, units, tensor shapes, effect sets, ownership rules.
Output: typed semantic tree with evidence state for refinements.
Failure behavior: do not infer `Any` or insert unchecked conversions to silence errors.
Tests: inference ambiguity, unsatisfied trait constraints, unit mismatch, shape mismatch, effect violation.

## 6. Contract lowering
Requirements: normalize pre/postconditions, map `result` and parameters to symbols, identify unsupported constructs, extract assumptions, generate stable obligation IDs.
Failure behavior: unsupported expression means obligation is marked unsupported/unknown; it is not omitted.
Tests: false postcondition, free variable, division by zero in contract, unsupported quantifier.

## 7. HIR construction
Requirements: retain domain types, intent, contracts, source map, effects, numeric mode, and symbol links.
Invariant: no semantic field is discarded without a documented lowering rule.

## 8. Optimization and lowering
Each pass consumes a declared IR version and produces a declared version. Pass manager checks preconditions and postconditions in debug/validation mode.
Failure behavior: failed validation rejects the pass output and retains the last known-valid IR.

## 9. Code generation
Requirements: explicit target triple, ABI, data layout, calling convention, runtime dependencies, debug mapping, and build metadata.
Failure behavior: unsupported feature yields compile error, not silent fallback to different semantics.

## 10. Acceptance suite
A “hello numeric model” project must pass each stage with serialized artifacts available for inspection. Each stage has independent unit/golden tests and end-to-end tests.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| PIPE-001 | MUST | Each compiler stage has schema-validated input/output and stable diagnostic codes. | Stage-level golden tests. |
| PIPE-002 | MUST | Stage failure does not emit a success artifact unless partial-artifact mode is explicit. | Failure injection tests. |
