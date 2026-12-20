# PRD 16 — Native, JIT, Interactive Execution & Foreign Interoperability

## 1. Objective
Support production binaries and exploratory research with a shared semantic model.

## 2. Execution modes
- **AOT native:** build executable/library with target, ABI, precision, and dependency metadata.
- **JIT:** compile selected units at runtime; cache key includes compiler, target, source/IR hash, flags, and dependencies.
- **Interactive:** REPL/notebook workflow for exploration, inspection, and iterative model development.
- **Hybrid project:** modules may use supported modes with explicit boundaries.

## 3. Consistency rules
Parser, type checker, and contracts are shared across modes. JIT cannot bypass mandatory checks. Interactive shortcuts are visibly exploratory. Promotion from notebook/session to module emits source and tests. Hidden session state must be exportable or explicitly disclosed.

## 4. FFI
C ABI is a likely initial boundary. Foreign declarations specify ABI, ownership, nullability, effects, error behavior, and numeric assumptions. Unsafe FFI is isolated. Python/Rust/R integrations are adapters, not mandatory core dependencies.

## 5. Acceptance criteria
Native and interactive modes agree on core semantics. JIT cache invalidation is tested. FFI boundary misuse is rejected or clearly marked unsafe. Session export can reproduce a clean run where feasible.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| EXEC-004 | LATER | JIT cache invalidates when source, toolchain, target, flags, or dependency identity changes. | Cache invalidation matrix. |
| EXEC-005 | LATER | Interactive session export records execution order, environment, and RNG state where applicable. | Clean-session replay test. |
