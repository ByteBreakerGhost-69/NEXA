# PRD 37 — Revised Architecture & Data Flows

## 1. Design rule
The architecture has a **deterministic trusted core** and **untrusted assistive services**. AI must not sit in the trusted execution path between parsing, proof checking, and code generation.

## 2. Component diagram
```mermaid
flowchart TD
  Human[Human Developer / Researcher] --> Src[NEXA Source + Manifest]
  Agent[AI Coding Agent] --> Proto[Versioned Agent Protocol]
  Proto --> Policy[Host Policy + Permission Gate]
  Policy --> SemanticAPI[Semantic Workspace API]
  Src --> Front[Deterministic Frontend]
  Front --> AST[AST + Symbol Table]
  AST --> Type[Type / Effect / Unit / Shape Checker]
  Type --> HIR[NEXA HIR]
  HIR --> MIR[NEXA MIR]
  MIR --> Verify[Contract & Proof Service]
  MIR --> Opt[Deterministic Optimizer]
  Opt --> Backend[Backend Adapter]
  Backend --> CPU[CPU Target]
  Backend --> GPU[Selected GPU Target - Later]
  CPU --> Runtime[Runtime + Standard Library]
  GPU --> Runtime
  Runtime --> Result[Program Result + Provenance]
  SemanticAPI --> AI[AI Intent / Design / Candidate Service]
  AI --> Candidate[Candidate Source / Patch]
  Candidate --> Front
  Verify --> Evidence[Evidence Store]
  Runtime --> Evidence
  Opt --> Evidence
  Evidence --> SemanticAPI
```

## 3. Responsibility boundaries
- Frontend parses and resolves names; it does not call an LLM.
- Type checker determines language validity; the AI service cannot override it.
- HIR/MIR preserve source and domain semantics.
- Proof service returns evidence status, not generic “correctness”.
- Optimizer performs only registered transformations with pass contracts.
- Backend adapter lowers validated MIR and declares trusted boundaries.
- AI service queries semantic APIs and submits candidate patches; it cannot execute arbitrary operations without host authorization.
- Runtime enforces declared resources/effects and records execution metadata.

## 4. Data flow contracts
### Source compilation
Input: source + project manifest + compiler version + target + options. Output: artifact or structured diagnostics; never both “success” and fatal diagnostics.

### Verification
Input: obligation + assumptions + logic profile + time/resource budget. Output: proof artifact accepted, counterexample, UNKNOWN, or UNSUPPORTED. Solver status alone is not proof.

### AI candidate
Input: validated intent + project semantic snapshot + tool permissions. Output: patch candidates + provenance + stated ambiguity. Candidate is not executable until deterministic validation passes.

### Runtime
Input: compiled artifact + explicit runtime capabilities + environment. Output: value/result or typed runtime error + reproducibility manifest.

## 5. Failure isolation
- AI/model outage does not block parsing, building, or local tests.
- Solver timeout returns UNKNOWN and does not block non-verified mode unless policy requires proof.
- GPU unavailable returns capability error or documented CPU path only if equivalent.
- Registry unavailable does not block fully locked/offline build.
- Invalid tool response is rejected before follow-up action.

## 6. Acceptance criteria
Each component has an API schema, owner, trust level, failure contract, and integration test. Core example builds with AI service disconnected. Proof and build evidence can be inspected without model access.
