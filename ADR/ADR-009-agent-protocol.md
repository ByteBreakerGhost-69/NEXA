# ADR-009 — Agent protocol and transport

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002; informs AGENT-001, PROTO-001, SEC-001
- Context: M8 offers read-only queries about a project to tools and AI agents. `schemas/agent-request.schema.json` already describes requests.
- Options:
  1. JSON-RPC 2.0 over standard input and output, with NEXA's own methods.
  2. An extension of the Language Server Protocol, which also uses JSON-RPC.
  3. A Model Context Protocol server.
- Evaluation criteria: local use without a network port, schema validation, reuse of the later language server, independence from one vendor.
- Prototype/evidence: none, for a written reason (M0-001). The questions agents would ask concern symbols and types, which exist only after M2. The request schema rejects a change without approval, checked by `tools/schema_check.py`; that covers the data format, not a running service.
- Decision: defer the choice. Option 1 is the working direction, with options 2 and 3 as adapters over the same methods. A prototype is due before M8 starts and must show one answered query and one refused change.
- Consequences/trade-offs: M2 only needs stable node and symbol IDs, which the syntax tree already has.
- Security/numeric/verification impact: the host enforces permissions; the protocol does not grant them. No network port is opened by default.
- Fallback: a command that answers one JSON request per call.
- Revisit trigger: start of M8 planning, or language-server work begins earlier than M14.
