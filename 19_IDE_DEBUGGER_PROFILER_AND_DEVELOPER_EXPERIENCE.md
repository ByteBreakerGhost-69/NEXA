# PRD 19 — IDE, Language Server, Debugger, Profiler & Developer Experience

## 1. Objective
Make NEXA discoverable and productive while exposing trustworthy compiler/scientific state.

## 2. Language server
Completion, hover, go-to-definition, references, rename, safe refactoring, semantic diagnostics, inferred type/effect/unit display, contract/proof status, intent validation, incremental updates, and cancellation.

## 3. Debugger
Source stepping, locals/watch, stack traces, breakpoints, conditional breakpoints, generated-code mapping, and device-kernel debugging only where backend support exists. Attach reproducibility metadata to sessions.

## 4. Profiler
CPU time, allocations, memory, task timeline, GPU kernels, transfer time, call graph, hotspots, numeric warnings, and overhead disclosure. Profile records link to semantic symbol IDs.

## 5. Scientific notebook
Typed cells/modules, explicit execution order, dependency tracking, session export, schema/data preview, plotting adapters, and seed/environment capture.

## 6. Acceptance criteria
LSP supports navigation and core diagnostics. Formatter and LSP share parser. Debugger maps initial backend output to source. Profiler reports overhead and full workload context.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| DX-004 | LATER | LSP, CLI, and build share diagnostic codes and source spans. | Diagnostic parity test suite. |
| DX-005 | LATER | Profiler clearly distinguishes measured samples from estimated cost model values. | Profiler schema and UI tests. |
