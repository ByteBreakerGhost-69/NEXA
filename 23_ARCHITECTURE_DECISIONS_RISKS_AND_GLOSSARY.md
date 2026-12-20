# PRD 23 — Architecture Decisions, Risk Register & Glossary v4.1

## 1. ADR format
Every decision records ID/date/status, context, requirements affected, options, evaluation criteria, prototype/evidence, decision, rationale, consequences, security/numeric/proof impact, fallback, and revisit trigger. Use `ADR/ADR_TEMPLATE.md` as the canonical template.

## 2. Initial ADR backlog
- ADR-001 compiler implementation language.
- ADR-002 parser technology and grammar.
- ADR-003 ownership/borrow model.
- ADR-004 numeric semantics and default mode.
- ADR-005 code-generation backend.
- ADR-006 HIR/MIR/backend IR boundaries.
- ADR-007 SMT/proof assistant strategy and trusted checker.
- ADR-008 core array/data representation.
- ADR-009 agent protocol and transport.
- ADR-010 first GPU backend.
- ADR-011 package manifest/resolver.
- ADR-012 project name and namespace.
- ADR-013 linear-algebra library.
- ADR-014 type and scope rules of the MVP.

`ADR/README.md` lists the status and due date of each.

## 3. Risk register
Severity: Critical / High / Medium / Low. Likelihood: Likely / Possible / Unlikely. Residual risk is the estimated risk after controls.

| Risk ID | Risk | Severity | Likelihood | Owner | Mitigation | Residual risk |
|---|---|---|---|---|---|---|
| R-01 | Scope explosion across language, compiler, verification, AI, and GPU. | High | Likely | Program Lead | Enforce M0–M14 gates, one active vertical slice, explicit deferred list, and catalog scope checks. | Medium: ambition remains broad but scope is gated. |
| R-02 | Unsound or overstated proof claims. | Critical | Possible | Formal Methods Lead | Canonical evidence statuses, proof artifact binding, trusted checker, assumption register, and independent review. | Medium: trusted base and external assumptions remain. |
| R-03 | CPU/GPU numerical differences undermine scientific reproducibility. | High | Likely | Numerical Computing Lead | Numeric modes, tolerance/ULP test classes, reproducibility manifest, cross-backend conformance reports. | Medium: vendor libraries and hardware may vary. |
| R-04 | AI-generated source or instructions cause unsafe or incorrect changes. | High | Likely | AI Systems Lead | Treat model output as untrusted, host-enforced capabilities, schema validation, compiler gates, audit, and human approvals. | Medium: model mistakes remain possible but bounded. |
| R-05 | GPU portability and toolchain churn delay runtime. | High | Likely | Accelerator Lead | CPU reference first, one backend at a time, capability detection, adapter boundary, pinned versions. | Medium: hardware access and drivers remain external. |
| R-06 | Original syntax is difficult to learn or parse reliably. | Medium | Possible | Language Frontend Lead | Prototype grammar alternatives, readability review, deterministic EBNF, formatter, golden corpus. | Low–Medium: user adoption remains untested. |
| R-07 | Econometric users overinterpret estimates or diagnostics. | High | Possible | Econometrics Lead | Estimator specifications, visible identification assumptions, sample construction, diagnostics, independent references. | Medium: software cannot establish real-world assumptions. |
| R-08 | Malicious or vulnerable dependencies compromise builds or data. | Critical | Possible | Security Lead | Lockfiles, provenance, license review, no undeclared install scripts, sandbox, dependency scanning. | Medium: ecosystem vulnerabilities remain. |
| R-09 | Compiler/backend semantic mismatch introduces incorrect code generation. | Critical | Possible | Compiler Lead | Formal source semantics, differential tests, pass contracts, translation validation on selected paths. | Medium: unverified backend/runtime boundaries remain. |
| R-10 | Performance claims are based on unfair or noisy benchmarks. | High | Possible | Performance Engineering Lead | Fixed protocols, repeated runs, equivalent workload, variance/error reporting, independent review. | Low–Medium: benchmark representativeness remains limited. |

## 4. Glossary
AST: parsed source tree.  
HIR/MIR/LIR: high-, middle-, and low-level intermediate representations.  
Semantic IR: typed, effect-aware representation retaining intent/contracts/domain metadata.  
Intent: structured goal and constraints.  
Proof obligation: proposition required to establish a contract.  
Trusted checker: small component validating proof artifacts.  
Verified compilation: preservation of defined source semantics under explicit assumptions.  
Translation validation: checking a particular compiler transformation/output.  
Refinement type: type constrained by a predicate.  
Effect: observable behavior such as I/O, mutation, randomness, or device access.  
Numerical stability: sensitivity to finite precision and perturbations.  
Identification assumption: premise needed for an econometric causal interpretation.  
Reproducibility manifest: code/data/toolchain/hardware/numeric/random-state metadata.  
JIT: just-in-time compilation.  
FFI: foreign-function interface.
