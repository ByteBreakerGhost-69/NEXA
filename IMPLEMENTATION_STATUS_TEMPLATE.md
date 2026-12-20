# Implementation Status Template v4.1

Implementation state, verification evidence, and command execution are three separate dimensions.

**Implementation status enum:** `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `BLOCKED`, `DEFERRED`, `SUPERSEDED`.

**Verification/evidence status enum:** `PROVED`, `RUNTIME_CHECKED`, `TESTED`, `ASSUMED`, `UNKNOWN`, `UNSUPPORTED`, `FAILED`.

**Command execution:** record `RUN` or `NOT RUN` for each command/test invocation. This is not a verification status. `NOT RUN` must never be converted into `UNKNOWN` automatically; record the evidence status separately.

| Requirement ID | Implementation status | Verification/evidence status | Source files | Test/evidence references | Command execution | Last checked commit | Notes/limitations |
|---|---|---|---|---|---|---|---|
