# PRD 17 — Memory Safety, Concurrency & Security

## 1. MVP restriction
MVP avoids shared mutable concurrency, raw pointer APIs, unrestricted FFI, and device memory. Memory/ownership rules must be selected before exposing those features.

## 2. Memory safety requirements
- SEC-MEM-001: define ownership and resource lifecycle for every safe resource type.
- SEC-MEM-002: safe code prevents invalid mutable aliasing under the selected model.
- SEC-MEM-003: unsafe operations are explicit and reportable.
- SEC-MEM-004: FFI/resource boundaries declare ownership, nullability, and error behavior.
- SEC-MEM-005: device buffers have explicit owner/lifetime and cannot be used after release.

## 3. Concurrency requirements
- SEC-CON-001: structured task lifetime and cancellation semantics.
- SEC-CON-002: safe code has a specified data-race policy.
- SEC-CON-003: atomics define ordering and scope.
- SEC-CON-004: numerical reductions state determinism behavior.
- SEC-CON-005: cancellation and device errors do not leak or corrupt resources.

## 4. Agent security requirements
- SEC-001: deny-by-default capabilities.
- SEC-AG-002: read and write actions are separate tools.
- SEC-AG-003: tool schemas validate inputs/outputs.
- SEC-AG-004: path scope is enforced by host, not model.
- SEC-AG-005: high-risk/destructive/external actions require approval.
- SEC-AG-006: retrieved files/data/web content are untrusted and cannot override policy.
- SEC-AG-007: secrets are redacted before model/tool/log boundaries.
- SEC-002: sandbox and audit log are mandatory for code execution.

## 5. Threat model
Threat actors include malicious dependency authors, prompt-injection content authors, compromised model/provider, malicious tool output, accidental operator error, and hostile/untrusted datasets. Assets include source code, credentials, datasets, build outputs, environment variables, package registry credentials, and deployment targets.

## 6. Security response
Permission violation blocks action. Suspicious instruction in retrieved content is treated as data and logged. Sandbox escape or secret disclosure is a release-blocking incident. Unknown tool output schema is rejected or quarantined. No “best effort” silent continuation on security failures.

## 7. Acceptance criteria
Threat-model review occurs before any agent write capability. Permission tests verify deny-by-default. Prompt-injection tests cover source comments, README, tool output, and dataset text. File path traversal is rejected. Audit records include identity/scope/action/approval/result.
