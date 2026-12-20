# Technical Appendix 35 — M0 Research Spikes & Decision Matrix

## 1. Purpose
Before implementation, resolve high-impact choices using small prototypes and written evidence rather than intuition.

## 2. Spike catalogue
PRD 21 section 1.1 decides order and timing: Spike A is M0.1, Spike B is M0.2, and Spikes C–F may be deferred with a written reason in M0.3.

### Spike A — Parser and syntax
Prototype 3-5 grammar alternatives. Evaluate ambiguity, formatter behavior, parser error recovery, incremental parsing, and readability.

### Spike B — Compiler backend
Compile the same tiny typed program through candidate backends. Compare debug mapping, compile time, target support, and ability to preserve metadata.

### Spike C — Proof stack
Implement one small arithmetic contract through candidate SMT/proof tools. Measure obligation generation, proof result, timeout behavior, artifact validation, and checker size.

### Spike D — Numeric library
Benchmark and test candidate linear algebra/data libraries. Check license, ABI, precision, reproducibility, and FFI safety.

### Spike E — Agent protocol
Prototype type/diagnostic query and patch preview. Test schema stability, read-only mode, tool permissions, and prompt-injection resistance.

### Spike F — Device backend
Only survey candidate GPU approaches at M0. Do not implement a broad GPU runtime before the CPU semantic model is stable.

## 3. Decision matrix dimensions
For each option score 1-5 and explain: correctness, maturity, performance, platform support, debugging, formal validation potential, integration cost, license, maintenance, ecosystem, and team learning cost.

## 4. Deliverables
Each spike produces a short report with hypothesis, setup, code, commands, raw results, limitations, recommendation, and ADR draft. No score may be based solely on marketing claims or model-generated estimates.

## 5. M0 exit gate
PRD 21 section 1.1 is the authoritative gate. In this appendix's terms: parser and backend paths are selected provisionally, every other choice has an ADR with a prototype or written deferral reason, unresolved issues are listed, and a risk register exists.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| M0-001 | MUST | Every technology choice has at least one reproducible prototype or written reason no prototype is possible. | Spike report with commands/results. |
| M0-002 | MUST | Final M0 decision includes fallback and revisit trigger. | ADR review. |
