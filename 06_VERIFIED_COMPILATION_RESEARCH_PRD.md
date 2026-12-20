# PRD 06 — Verified Compilation Research Track

## 1. Research goal
Investigate a verified compilation path for a precisely delimited NEXA subset. This is not an MVP feature and does not imply all NEXA programs, GPU kernels, FFI calls, or runtime behavior will be proved.

## 2. What “verified compilation” means
For source subset S and target semantics T, provide a machine-checked theorem that the compiled target preserves the observable behavior specified by S, under listed assumptions. The statement must identify source semantics, every relevant IR semantics, target semantics, compiler passes, runtime/ABI boundary, memory model, numeric model, allowed observations, and excluded behavior.

## 3. Research stages
- VC-0: formal semantics for a pure, terminating subset.
- VC-1: prove lowering of literals, variables, simple arithmetic in a selected model, and pure calls.
- VC-2: extend to conditionals, bounded loops, and records.
- VC-3: validate selected optimizations (constant folding, dead-code elimination subject to effects, simple CSE).
- VC-4: specify allocation, calling conventions, runtime calls, errors, and ABI assumptions.
- VC-5: target one restricted native architecture/backend subset.
- VC-6: consider concurrency, device kernels, FFI, and floating-point only as separate research projects.

## 4. Strategy options
Compare proof-producing compiler passes, translation validation, verified IR, verified backend, and mechanized source/target semantics. CompCert and CakeML demonstrate that meaningful verified compiler systems are possible for defined languages/subsets, with substantial formal development. They do not imply that broad heterogeneous NEXA can be verified cheaply. See https://compcert.org/doc/ and https://cakeml.org/.

## 5. Trusted computing base
Register parser assumptions, proof assistant kernel, proof checker, code generator/backend, assembler/linker, runtime, hardware, FFI, and bootstrapping chain. Any component outside the proven theorem remains a trusted or excluded boundary and must be disclosed.

## 6. Required research artefacts
Formal language semantics; IR semantics; pass contracts; theorem statements; proof scripts/artifacts; trusted computing base register; counterexample tests; reproducible build instructions; formal coverage report.

## 7. Acceptance criteria
A single end-to-end source-to-IR subset has a written preservation theorem and machine-checked proof. An intentionally incorrect pass is rejected. Proofs rebuild from documented versions. Coverage report names every included and excluded construct. No broader claim appears in release docs.
