# ADR-015 — Terminal library for the interactive session

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: M0-002, GOV-001; informs CLI-001, EXEC-001, EXEC-005
- Context: the project owner asked for an interactive session in the style of a modern command-line assistant, with a live prompt, a command menu, and history. Rust's standard library cannot read single keys. ADR-001 requires a decision for every further dependency.
- Options:
  1. `crossterm`: keys, colors, and cursor movement; NEXA draws its own prompt.
  2. A ready-made line editor such as `rustyline` or `reedline`: less code, less control over the menu.
  3. No library: whole lines only, without a menu, completion, or colors.
- Evaluation criteria: live menu on Windows and Linux, size, license, separation from the compiler.
- Prototype/evidence: option 1 is implemented in `compiler/cli/`. Options 2 and 3 were not built.
- Decision: option 1, in a separate package. The `nexa` library that parses, checks, and runs programs does not depend on it.
- Consequences/trade-offs: 36 packages in the lock file, 20.3 MB to download, most of them for other systems. `parking_lot_core` is held at 0.9.11, because 0.9.12 needs an assembler that Rust's GNU toolchain for Windows does not include. NEXA maintains its own line editor.
- Security/numeric/verification impact: license metadata was read from crates.io: MIT, Apache-2.0, and Apache-2.0 with LLVM exception, all permissive. The source was not audited. Text from programs is cleaned of control characters before it is shown. The session runs programs under the normal limits and opens only files the user names.
- Fallback: option 3; every function of the session is also available as an ordinary command.
- Revisit trigger: `crossterm` is no longer maintained, or the editor needs features that justify option 2.
