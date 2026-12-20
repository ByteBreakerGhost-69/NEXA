# Technical Appendix 30 — GPU Kernel & Device Memory Model

## 1. Goals
Provide portable concepts for kernel execution while acknowledging hardware differences and avoiding unsupported universal guarantees.

## 2. Kernel contract
A kernel declaration must identify input/output buffers, element types, shapes, memory access mode, device constraints, synchronization requirements, numeric mode, and error behavior.

## 3. Memory model
Distinguish host memory, device memory, shared/unified memory, and pinned/staging buffers. Ownership and lifetime must be explicit. Transfers are observable operations for profiling and error reporting.

## 4. Synchronization
Define host/device synchronization, stream/event behavior, barriers, atomic operations, and error propagation. No implicit global synchronization unless the API documents it.

## 5. Launch and scheduling
Launch configuration exposes or safely infers grid/block dimensions. Compiler recommendations include occupancy/resource assumptions where available. Runtime checks bounds when proof/static shape cannot establish safe indexing.

## 6. Numerical restrictions
Each backend reports supported precision and deterministic operations. Parallel reductions disclose ordering. Strict mode may need to prohibit some backend operations or use deterministic algorithms.

## 7. Fallback
CPU fallback is allowed only when a semantically equivalent implementation exists. If behavior differs or no fallback exists, fail explicitly.

## 8. Acceptance criteria
Bounds errors are caught in the safe kernel subset. Device loss and allocation failures return typed errors. Transfers are visible in profiler. Backend capability tests skip with a clear reason when hardware is unavailable.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| GPU-001 | LATER | Kernel interface specifies address spaces, launch dimensions, and synchronization scope. | Kernel IR validation tests. |
| GPU-002 | LATER | Device failure and out-of-memory errors propagate as typed errors. | Fault injection tests. |
