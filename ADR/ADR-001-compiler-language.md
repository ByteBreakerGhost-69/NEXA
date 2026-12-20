# ADR-001 — Compiler implementation language

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-001, M0-002; informs SYN-002, SYN-008, RT-001
- Context: M1 needs a host language for the lexer, parser, and formatter; M2 adds the type checker and interpreter. The project owner chose Rust as the direction. PRD 38 asks for evidence from a small parser and type checker before the choice is accepted.
- Options: Rust; OCaml; C++.
- Evaluation criteria: suitability for AST and type-checker code, Windows support, distribution, backend integration (Cranelift, LLVM), build cost, learning cost.
- Prototype/evidence: `spikes/adr-001-rust/` implements the grammar v0.1 parser and primitive type checker. Its 8 tests pass, and the front-end outcome matches all 20 MVP source vectors; results and limits are in its `REPORT.md`. OCaml and C++ were not prototyped, because the project owner chose the direction and a second toolchain would delay M1 without a known obstacle in Rust. Comparisons with them below are judgement, not measurement.
- Decision: Rust, stable channel, pinned version, with the `x86_64-pc-windows-gnu` target and no third-party crates in the prototype.
- Consequences/trade-offs: single-binary distribution, memory safety without a garbage collector, and direct access to Cranelift. AST and type-checker code is more verbose than in OCaml and the learning curve is steeper. The GNU target ships its own linker, which avoids Visual Studio Build Tools; a later dependency that needs a C compiler would require revisiting it.
- Security/numeric/verification impact: `unsafe` is not needed for M1 or M2 and should be denied. Checked I64 arithmetic and IEEE 754 F64 are available in the standard library.
- Fallback: OCaml. Grammar, schemas, and test vectors do not depend on the host language.
- Revisit trigger: the prototype fails the MVP vectors or proves impractical to extend, or ADR-005 selects a backend that Rust cannot use well.

## Acceptance condition
A small Rust parser and primitive type checker passes the MVP parse and type vectors, with commands and results recorded. **Met on 2026-12-20.**

## Dependencies settled on acceptance
The M1 front end may use the two crates below for the Unicode identifier policy in PRD 02. Versions are pinned by a committed `Cargo.lock`. Any other dependency needs its own decision.

| Crate | Version reviewed | License | Role |
|---|---|---|---|
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | XID_Start and XID_Continue tables |
| `unicode-normalization` | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | NFC normalization |
| `tinyvec` | 1.13.3 | Zlib OR Apache-2.0 OR MIT | Required by `unicode-normalization` |

License metadata was read from crates.io on 2026-12-20; source code was not audited. All three are permissive. Distributed binaries must include the license notices, including Unicode-3.0. A Unicode table update can change which identifiers are valid, so updating either Unicode crate requires a change record.
