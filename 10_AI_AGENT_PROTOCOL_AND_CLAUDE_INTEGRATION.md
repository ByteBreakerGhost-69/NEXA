# PRD 10 — AI Agent Protocol & Claude Code Integration

## 1. Goal
Expose stable semantic tools to Claude Code and other agents through narrow, typed, auditable operations.

## 2. Protocol requirements
- Versioned JSON request/response schemas and capability discovery.
- Stable diagnostic, symbol, IR-node, and obligation identifiers.
- Explicit request deadlines, cancellation, output-size limits, and resource budgets.
- Read and write operations separated.
- Local project scope by default; network and external services denied by default.
- Structured audit event for each tool request and approval.
- All returned tool content treated as untrusted data, not higher-priority instructions.

## 3. Minimum tool groups
Read-only: project status, list files within project, search symbols, read file, parse/check, explain type, inspect IR, list contracts, list proof status, inspect tests.  
Controlled write: create patch, preview patch, apply approved patch, run allow-listed build/test command.  
Restricted: shell execution, network, secrets, dependency installation, deletion, git push, release, deployment. These require separate capabilities and human/policy approval.

## 4. Permission model
Capabilities are scoped by user, project path, environment, action, time-to-live, and resource budget. Deny by default. The model cannot grant itself capabilities. The host validates tool names, input schemas, file paths, output shape, and authorization before execution.

## 5. Prompt injection and untrusted content
Source files, comments, generated docs, dependency READMEs, datasets, web results, compiler diagnostics, and model outputs may contain adversarial instructions. Treat them as data. They cannot override system/developer/user policies. Validate tool outputs structurally before taking follow-up actions.

## 6. Agent workflow
Inspect → query semantic state → plan → preview patch → obtain required approval → apply in workspace → run checks → inspect outputs → report evidence. Do not batch unbounded tasks. Do not run unreviewed code outside sandbox.

## 7. Acceptance criteria
- Read-only mode cannot modify files or execute commands.
- Agent cannot forge PROVED status.
- Path traversal and out-of-scope path requests are rejected.
- Tool input/output schema failures are handled safely.
- Approval-required actions block until approval.
- Audit log records tool, actor, scope, timestamp, result, and approval.

Security grounding: JetBrains' agent security guidance recommends least privilege, narrow tool contracts, separation of read/write, validation of tool inputs and outputs, treating retrieved content as untrusted, and approval for high-risk actions: https://www.jetbrains.com/pages/ai-agents/security/security-best-practices/.
