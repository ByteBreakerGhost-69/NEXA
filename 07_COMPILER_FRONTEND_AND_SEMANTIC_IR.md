# PRD 07 — Compiler Frontend & Semantic IR

## 1. Compiler ownership
NEXA owns the language frontend, semantic analysis, language-level HIR, contract/intent model, and the transformations it defines. Reuse of MLIR/LLVM or another backend is acceptable; “compiler from scratch” does not require rewriting instruction selection, register allocation, assemblers, and every target backend.

## 2. Frontend pipeline
Project loading → lexing → parsing → AST → name resolution → import visibility → type checking → effects/ownership → unit/shape checking → contract/intent normalization → HIR creation.

**Input contract:** source files + manifest + grammar version + target/configuration.  
**Output contract:** AST/HIR, symbol table, dependency graph, structured diagnostics, compiler/grammar/schema versions.  
**Failure states:** invalid encoding, syntax error, unresolved symbol, import cycle, type mismatch, effect violation, unsupported construct, resource limit.

## 3. IR layers
- **NEXA HIR:** retains domain types, contracts, assumptions, intent, units, shapes, effects, source identities, and high-level control flow.
- **NEXA MIR:** explicit operations, CFG/dataflow, ownership/effects, proof-relevant nodes, numerical mode, and device-independent parallel constructs.
- **Backend IR:** either an MLIR dialect/pipeline or another selected representation, with documented mapping from NEXA semantics.
- **Target IR:** backend-specific operations and ABI/layout details.

Do not force every concept into a single “Semantic IR”. Define each layer, schema, conversion, and invariant separately.

## 4. IR data contract
Each operation/node records: schema version, stable node ID, source span, opcode/dialect, operand/result IDs, type, effects, ownership region, unit/shape, numeric mode, contract links, proof status, intent provenance, target constraints, and transformation provenance where applicable.

## 5. IR invariants
- Every node is valid under the IR schema and type rules.
- Effects and ownership are preserved or explicitly discharged.
- Contracts remain attached or are discharged with evidence.
- Numeric guarantees do not silently weaken.
- Source mapping survives transformations sufficiently for diagnostics/debugging.
- Device transfers and synchronization are explicit.
- AI-created IR is untrusted and must pass verification/validation.

## 6. Backend representation decision
MLIR is a strong candidate because its dialect mechanism supports domain-specific operations/types and staged lowering. The GPU dialect provides launch abstractions but its official documentation warns it is more likely to change. Therefore: put a NEXA-owned stable HIR/MIR above it, isolate MLIR APIs behind an adapter, pin tested versions, and treat backend dialect evolution as an implementation detail. References: https://mlir.llvm.org/docs/LangRef/, https://mlir.llvm.org/docs/PassManagement/, https://mlir.llvm.org/docs/Dialects/GPU/.

## 7. Acceptance criteria
HIR/MIR serialization is deterministic for fixed inputs. Schema validation rejects malformed IR. A single module can be traced source→AST→HIR→MIR. Every lowering has differential tests. If AI service is unavailable, deterministic compilation still works.
