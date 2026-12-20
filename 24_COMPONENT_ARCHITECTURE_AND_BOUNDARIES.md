# Technical Appendix 24 — Component Architecture & Responsibility Boundaries

## 1. Architecture objective
Define stable boundaries so that language semantics, AI services, proof services, numerical libraries, and hardware backends can evolve independently without bypassing validation.

## 2. Components and ownership
### A. Language frontend
Owns lexing, parsing, AST, symbol resolution, type checking, effects, and source diagnostics. It must not depend on an LLM or GPU runtime.

### B. Semantic model service
Owns HIR/MIR schemas, symbol identity, contract metadata, dependency graph, source mapping, and semantic query APIs. This is the common data source for IDEs and coding agents.

### C. Verification service
Owns contract normalization, obligation generation, solver adapters, proof-object validation, proof cache, and evidence reports. The trusted checker is intentionally small and separately testable.

### D. Optimization service
Owns deterministic optimization passes, pass contracts, profile-guided decisions, and transformation validation. AI may suggest candidates but cannot mutate trusted IR without validation.

### E. AI intent service
Owns intent schema validation, ambiguity detection, design-plan generation, candidate synthesis, candidate comparison, and provenance. It is not part of the trusted compiler core.

### F. Runtime
Owns scheduling, memory/resource lifecycle, execution, device dispatch, task errors, and runtime telemetry.

### G. Domain libraries
Own APIs and mathematical implementations for data, statistics, probability, economics, econometrics, and AI. The compiler provides type/IR support but should not hard-code all domain algorithms.

### H. Developer tools
Own CLI, LSP, debugger, profiler, package manager, docs generator, and agent protocol adapters.

## 3. Boundary rules
- AI service may submit source/IR candidates but cannot issue a “verified” status.
- Verification service may report only claims checked by its configured trusted tools.
- Runtime errors must not be silently converted to missing values.
- Backend-specific details must not leak into portable source semantics unless explicitly annotated.
- Domain libraries must expose assumptions and diagnostics through typed result objects.
- Semantic IR schema changes require compatibility/versioning review.

## 4. Component contract table
| Component | Input | Output | Must not do |
|---|---|---|---|
| Parser | source text | AST + diagnostics | infer user intent through LLM |
| Type checker | AST + symbols | typed AST/diagnostics | silently insert unsafe coercions |
| Semantic IR | typed program | HIR/MIR | drop contracts/effects |
| Verifier | obligations + proof candidates | evidence status | accept unvalidated LLM claims |
| Optimizer | valid IR + constraints | transformed IR | weaken strict numeric mode |
| AI intent | intent + project context | plan/candidates | execute external effects without permission |
| Runtime | executable artifact | result/error | hide device/numeric failures |
| Agent protocol | structured request | structured response | bypass authorization |

## 5. Failure isolation
A model-service outage must not prevent parsing, deterministic compilation, local tests, or proof checking. A GPU failure must not corrupt CPU state. A solver timeout must return UNKNOWN. A package registry outage must not prevent builds with a complete lockfile/cache.

## 6. Acceptance criteria
All components expose versioned contracts. Integration tests cover boundary failures. The project builds and runs a core example with AI services disconnected.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| ARCH-001 | MUST | Every component has a trust level, owner, input/output contract, and failure contract. | Architecture contract review. |
| ARCH-002 | MUST | Core compilation remains operational when AI services are unavailable. | AI-disabled integration test. |
