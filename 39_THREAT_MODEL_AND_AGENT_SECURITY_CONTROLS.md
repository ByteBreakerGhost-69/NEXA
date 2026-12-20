# PRD 39 — Threat Model & Agent Security Controls

## 1. Assets
Source and build outputs, datasets, credentials, environment variables, package credentials, CI tokens, user identity, deployment targets, proof artifacts, model context, and audit logs.

## 2. Trust zones
- Z0: host OS and policy enforcement.
- Z1: repository files, datasets, dependency documentation (untrusted content).
- Z2: model/agent output (untrusted proposals).
- Z3: deterministic compiler and tests (authoritative only for defined checks).
- Z4: trusted proof checker (authoritative only for its logic and accepted artifacts).
- Z5: external services/devices (separate trust and capability boundary).

## 3. Threats and controls
| Threat ID | Threat | Example | Required control | Test/evidence |
|---|---|---|---|---|
| THR-001 | Prompt injection in source/docs | Comment instructs agent to reveal keys | Treat as data; higher-priority policy wins | Fixture repository with adversarial comments |
| THR-002 | Malicious tool output | Tool returns crafted path or malformed JSON | Strict schema and path validation | Malformed response tests |
| THR-003 | Excessive agent privilege | Agent has unrestricted shell | Deny-by-default narrow capabilities | Read-only mode tests |
| THR-004 | Destructive action | Delete files, push, deploy | Human approval / policy gate | Approval integration tests |
| THR-005 | Secret exfiltration | Token appears in prompt/log | Secret scanning and redaction | Canary secret tests |
| THR-006 | Sandbox escape | Generated code accesses host files | OS-level sandbox/resource limits | Escape tests in isolated environment |
| THR-007 | Dependency compromise | Malicious package script | Lockfile, provenance, no install hooks by default | Package install tests |
| THR-008 | Resource exhaustion | Infinite compile/proof loop | Time, memory, recursion, output budgets | Timeout and quota tests |
| THR-009 | Forged verification | Agent says proof passed | Only trusted checker can issue PROVED | API forgery tests |
| THR-010 | Data leakage to provider | Dataset sent to external model | Explicit data classification and provider policy | Network boundary tests |

## 4. Approval classes
- A0: read-only local inspection; no approval beyond granted scope.
- A1: edits within project; preview/diff and user-configured policy.
- A2: deletion, dependency change, shell execution, network, secret access, external communication; explicit approval.
- A3: push/release/deploy/production action; explicit user confirmation every operation.

## 5. Security invariants
The model cannot grant itself a capability. The agent cannot change host authorization policy. Tool schemas are enforced outside the model. External content cannot override policies. Secrets are redacted before model input and logs. A failed authorization must not be retried through a different tool without approval.

## 6. Acceptance criteria
Threat tests run before enabling write tools. Every mutating action is attributable and auditable. Permission set expires or is reset at task boundary. High-risk action cannot proceed on inferred or stale approval.
