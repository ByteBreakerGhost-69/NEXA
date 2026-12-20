# Technical Appendix 34 — Requirement IDs, Diagnostics & Change Policy

## 1. Requirement IDs
Each PRD requirement receives a stable identifier, for example `SYN-001`, `NUM-001`, `ECON-001`. IDs must remain stable across edits; retired requirements are marked superseded rather than reused.

## 2. Diagnostic code format
Recommended form: `NEXA-<AREA>-<NUMBER>`, for example `NEXA-PARSE-0004`, `NEXA-TYPE-0012`, `NEXA-VERIFY-0003`.

## 3. Diagnostic fields
Code, severity, short message, detailed explanation, primary source span, related spans, stage, machine-readable details, safe remediation hint, and whether an automated fix is available.

## 4. Severity
Error blocks relevant action. Warning indicates likely issue but may be accepted. Info provides contextual result. Hint is optional guidance. Severity must not change meaning across CLI/IDE/agent interfaces.

## 5. Change management
A requirement change needs reason, affected PRDs, semantic/API compatibility analysis, tests, migration notes, and review. Diagnostic codes must not be reused for unrelated errors.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| DIAG-001 | MUST | Diagnostic identifiers are stable and never silently reused. | Diagnostic registry check. |
| DIAG-002 | MUST | Every error includes location or explains why no location is possible. | Diagnostic completeness tests. |
