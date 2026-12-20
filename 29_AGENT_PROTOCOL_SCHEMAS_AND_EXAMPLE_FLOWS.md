# Technical Appendix 29 — Agent Protocol Schemas & Example Flows

## 1. Common request envelope
```json
{
  "protocol_version": "0.1",
  "request_id": "stable-client-id",
  "method": "type.explain",
  "params": {},
  "deadline_ms": 10000
}
```

## 2. Common response envelope
```json
{
  "protocol_version": "0.1",
  "request_id": "stable-client-id",
  "status": "ok",
  "result": {},
  "diagnostics": []
}
```

## 3. Diagnostic record
```json
{
  "code": "NEXA-TYPE-0012",
  "severity": "error",
  "message": "Incompatible currencies",
  "primary_span": {"file": "model.nx", "start": 18, "end": 29},
  "related": [],
  "stage": "type_check",
  "data": {"left": "Currency<USD>", "right": "Currency<IDR>"}
}
```

## 4. Read-only inspection flow
Agent asks `workspace.describe` → `symbol.lookup` → `type.explain` → `contract.list` → `proof.obligations` → `test.status`. All calls are read-only and must not modify repository files.

## 5. Patch flow
Agent submits patch preview → server returns changed files, semantic symbols affected, contracts affected, dependency changes, and risk summary → user/policy authorizes apply → server applies patch → compiler/test/proof validation runs → response includes actual command outputs and resulting statuses.

## 6. Security fields
Mutating requests include requested capability, path scope, idempotency key, and approval token/policy reference. Server validates caller identity and permission. Client-supplied “verified=true” fields are ignored.

## 7. Streaming and cancellation
Long-running compile/proof/benchmark operations return job IDs and progress events. Cancellation is cooperative and must leave workspace in a consistent state. Resource budgets are mandatory for solver and synthesis calls.

## 8. Acceptance tests
Wrong protocol version rejected with supported versions. Missing capability denied. Duplicate idempotency key does not apply patch twice. Agent cannot forge proof status. Timeout and cancellation produce stable states.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| PROTO-001 | MUST | Requests include protocol version, method, request ID, and deadline/budget. | Schema validation tests. |
| PROTO-002 | MUST | Mutating requests require capability and approval context. | Authorization negative tests. |
