# M0 Exit Record — Feasibility Gate

**Date:** 2026-12-20. **Status:** ready; exits when the project owner accepts the eight proposed ADRs.

## Tasks
| Task | Result |
|---|---|
| M0.1, parser spike | Accepted. `spikes/m0.1-parser/`, ADR-002. |
| Compiler language | Accepted. `spikes/adr-001-rust/`, ADR-001. |
| M0.2, backend comparison | Accepted. `spikes/m0.2-backend/`, ADR-005. |
| M0.3, remaining decisions | ADR-003, 004, 006, 007, 009, 010, 013, and 014 are proposed. |

## What acceptance would settle
| ADR | Effect |
|---|---|
| 004, numeric semantics | Final for M2. `NEXA-TYPE-0005` joins the diagnostic registry. |
| 006, IR boundaries | Final for M2. The interpreter runs a typed HIR. |
| 014, type and scope rules | Final for M2. |
| 003, 007, 009, 010, 013 | Delay only. No technology is chosen; each names a due date. |

PRDs 02, 03, and 04 and the diagnostic registry take over the rules of ADR-004 and ADR-014 once they are accepted.

## Exit criteria
| Criterion (PRD 21 section 1.1) | Result |
|---|---|
| M0.1 to M0.3 complete | Met once the ADRs are accepted |
| Every `M0_GATE` MUST requirement | 23 of 23 have evidence in `IMPLEMENTATION_STATUS.md`. For 9 it comes from an automated check, for BACK-001 from a spike, and for 13 from document review. |
| Initial grammar decision | ADR-002, PRD 02 |
| Risk register | PRD 23; 10 risks with owner and residual rating |

## Commands
| Command | Result |
|---|---|
| `python tools/governance_check.py` | RUN, OK. Four deliberate errors, one each in an ADR, the catalog, the risk register, and the status file, were all reported. |
| `python tools/schema_check.py compiler/target/debug/nexa.exe` | RUN, OK |
| `cargo test --locked` in `compiler/` | RUN, 33 of 33 passed |

## Residual risks
- Checks run by hand. QA-001 names a traceability check in continuous integration, which does not exist yet.
- Requirements about documents were reviewed by the same author who wrote the documents.
- The deferred ADRs name candidates from general knowledge; none was tried.
- Milestone M8 has no requirement in the catalog. This does not affect M2, but must be settled before M8.

## Next
M2: typed HIR, primitive type checker, and deterministic interpreter for the MVP. FR-C-003 needs a test with the network blocked, which a CI container could provide; it would also close the SYN-008 gap from M1.
