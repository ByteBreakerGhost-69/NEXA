# M0.2 Spike Report — Cranelift and LLVM

**Date:** 2026-12-20. **Scope:** M0_GATE / M0.2. **Requirements:** BACK-001, M0-001, M0-002.

## Question
Which code generator should NEXA use first, given its semantics: checked I64 arithmetic with exact error positions, strict IEEE 754 F64, and fixed evaluation order?

## Setup
Intel Core 3 N355, Windows 11, Rust 1.100.1, `x86_64-pc-windows-gnu`.

| | Cranelift 0.138.2 | LLVM 23.1.5 |
|---|---|---|
| Obtained as | 48 Rust crates, 4.8 MB | Rust's `llvm-tools` component, 96.5 MB; `opt` and `llc` are 205 MB each installed |
| Driven by | API calls in one process | Textual IR, then two processes |
| License | Apache-2.0 with LLVM exception; dependencies permissive | Apache-2.0 with LLVM exception |

The M1 parser reads each program. `src/lower.rs` walks the tree once and issues the same operations to either backend, so differences come from the backends. Type checking is assumed.

Run from this directory, after `rustup component add llvm-tools`: `cargo run --release`. Full output is in `test-output.txt`.

## Results
**Semantics.** Both backends gave the expected result, error code, and error position for all 7 MVP execution vectors and 11 edge cases. LLVM was checked at `-O0` and `-O2`.

**Run time**, ms, best of 3:

| Program | Cranelift | LLVM `-O2` |
|---|---|---|
| Calls, `fib(35)` | 53 | 50 |
| Checked integer loops | 162 | 58 |
| F64 arithmetic | 112 | 114 |

**Compile time**, ms, tree to object file, median of 5:

| Functions | Cranelift | LLVM `-O0` | LLVM `-O2` |
|---|---|---|---|
| 1 | 1 | 76 | 92 |
| 300 | 132 | 603 | 1,888 |
| 3,000 | 1,525 | 11,439 | 25,043 |

The LLVM figures include writing and parsing text and starting two processes, about 75 ms in total for a tiny program. Using LLVM as a library would be faster; that was not measured.

**Source positions and metadata**, 300 functions:
- Cranelift carries one 32-bit number per instruction; 1,800 of 2,100 distinct positions reached machine code. It wrote no debug sections; NEXA would have to write them itself.
- LLVM kept 2,098 of 2,401 positions after `-O2`, counted in its IR, and wrote DWARF line tables.
- LLVM kept custom metadata, such as a unit, on 5,662 of 12,300 instructions after `-O2`. Neither backend can be trusted to carry NEXA facts. They must stay in NEXA's own IR.

**Repeatability.** Two builds of one program gave identical object files on both backends.

**Targets.** Cranelift supports x86-64, AArch64, RISC-V 64, and s390x, and no GPU. This LLVM build lists those and many others, including NVIDIA (`nvptx64`) and AMD (`amdgpu`) GPUs.

## Findings
1. **LLVM needs more care for the same semantics.** `srem` of the minimum I64 by -1 is undefined in LLVM. Without the guard in `src/llvm.rs`, a test program returned 0 at `-O2` and hung at `-O0`. Cranelift defines the result as 0. Each such case in LLVM must be found and guarded by hand.
2. **LLVM's speed advantage depends on the code.** It was 2.8 times faster on integer loops with overflow checks and about equal on calls and scalar F64.
3. **Cranelift's API changes often.** Several calls written from its earlier API did not compile against 0.138. Its version must be pinned and kept behind an adapter.
4. **One small interface served both backends.** The `Emit` trait in `src/lower.rs` shows that a second backend can be added without changing lowering.

## Limitations
- One machine and one target. The benchmarks are small, and none uses arrays or vector instructions, where LLVM is usually expected to gain more.
- MLIR and other generators were not prototyped. MLIR has no ready-made build for this setup, and building it needs a C++ toolchain. Its main benefit, multi-level lowering for accelerators, matters from M12.
- Strings, imports, loop limits, and recursion limits are not implemented. Deep recursion was not tested.
- The spike uses the compiler crate by path, so later changes to the syntax tree can stop it from building.

## Status
BACK-001: implementation `IMPLEMENTED` as an evaluation of two approaches, evidence `TESTED` by this run. BACK-002 and BACK-003: `NOT_STARTED`.

## Recommendation
Start with Cranelift in M6, and add LLVM when a measured need appears. See `ADR/ADR-005-code-generation-backend.md`.
