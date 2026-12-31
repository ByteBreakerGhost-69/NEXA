# CHANGELOG v4.1.1 — M0–M2 Specification Corrections

File names and headings keep the v4.1 label. PRD 36, requirement IDs, scopes, and JSON Schemas are unchanged.

## Corrected
- Expected spans of `MVP-LEX-INVALID-001`, `MVP-NAME-INVALID-001`, `MVP-TYPE-INVALID-001`, and `MVP-SYN-INVALID-001`, which did not match their source files.
- M0 scope conflict between `CLAUDE.md` and PRDs 21, 22, 35, and 38. PRD 21 section 1.1 is now the only M0 sequence and gate.

## Specified (affects SYN-001, SYN-006, SEM-002, NUM-001, RT-001, DIAG-001, DIAG-002)
- PRD 02: source-position units and conversion, end-of-input span, `//` comments, keywords, deferred words, longest match, `main`, `max_call_depth`, and blocks without a tail expression.
- PRD 02: the limited usefulness of `for` under immutable bindings is stated; no language feature was added to change it.
- `NEXA-ARITH-0001` (integer overflow) and `NEXA-ARITH-0002` (integer division by zero).
- Six MVP vectors: comments, `if`, `for` with early return, F64 division by zero, integer overflow, and integer division by zero. Sidecar outcome `RUNTIME_ERROR` was added.

## Compatibility
Grammar v0.1 has no released implementation, so no source migration is needed. Reserved words are now unavailable as identifiers.

## Open decisions
See the due dates in `ADR/README.md`.

## Added by the M0.1 spike
- `spikes/m0.1-parser/`, `ADR/ADR-002-parser-technology.md`, and fixtures `MVP-SYN-VALID-002` and `MVP-SYN-INVALID-002`.

## Added on acceptance of ADR-002
- PRD 02: first-error ordering, malformed numeric literals, and unknown type names, with vectors `MVP-SYN-INVALID-003`, `MVP-LEX-INVALID-002`, and `MVP-SYN-INVALID-004`.

## Added on acceptance of ADR-001
- Rust is the compiler language, with the prototype `spikes/adr-001-rust/` as evidence. `unicode-ident` and `unicode-normalization` are approved for M1.

## Added in M1 slice 1
- PRD 02 section 5.2: named resource limits, including `max_tree_height`.
- PRD 02 section 5.1: spans for unterminated strings and invalid escapes.
- `IMPLEMENTATION_STATUS.md`, `compiler/`, and `tools/`. The JSON Schema fixtures are now checked by `tools/schema_check.py`.

## Added in M1 slice 2
- PRD 02 section 6.1: canonical style for grammar v0.1.
- Formatter and the `nexa fmt` development command, which prints to standard output.

## Added in M1 slice 3
- `schemas/ast.schema.json` and the fixtures `SCHEMA-DIAG-VALID-001` and `SCHEMA-DIAG-INVALID-002`.
- Deterministic fuzz tests in `compiler/tests/fuzz.rs`.
- `M1_EXIT_RECORD.md`.

## Added in M0.2
- `spikes/m0.2-backend/`, comparing Cranelift and LLVM, and the proposed `ADR/ADR-005-code-generation-backend.md`.

## Added in M0.3
- ADR-003, 004, 005, 006, 007, 009, 010, 013, and 014 were accepted.
- PRD 24 section 4: trust level, owner, and failure behavior for every component.
- PRDs 33 and 40: the same MVP feature list, including `use` syntax, comments, and `main`.
- `tools/governance_check.py`; compiler output names its schema versions.
- `M0_EXIT_RECORD.md`.

## Added in M2 slice 1
- PRDs 03 and 04 contain the rules of ADR-004 and ADR-014; `NEXA-TYPE-0005` is registered.
- Type checker, typed HIR, `schemas/hir.schema.json`, and the `nexa check` development command.
- Nine MVP vectors for bindings, imports, literals, and conversions.

## Added in M2 slice 2
- PRD 03 sections 3.1 and 3.2: execution limits and the three outcomes of a run.
- Interpreter, `schemas/value.schema.json`, and the `nexa run` development command.
- Twenty MVP vectors for arithmetic, order, calls, limits, and the entry point. Sidecars may state `no_location`.

## Added in M2 slice 3
- The `nexa` command (PRD 32 section 6), requested by the project owner ahead of M14. CLI-001 and CLI-002 stay in M14: projects, builds, and packages are not covered.
- `schemas/cli-output.schema.json`.
- `M2_EXIT_RECORD.md`.
- `tools/run_checks.py` and a GitHub Actions workflow, with one job that has no network.
- `evidence_kind` in the vector registry now says how each input is tested. The PRD 33 MVP example is tested as `examples/mvp/clamp.nx`.

## Added after M2
- Interactive `nexa` session (PRD 32 section 6.1), requested by the project owner ahead of M10, and ADR-015 for its terminal library. The command is now the separate package `compiler/cli/`.
- A host can stop a run (PRD 03 section 3.1).
- `LICENSE`: all rights reserved, by decision of the project owner.

## M3 preparation
- `spikes/m3.0-memory/` and the accepted revision of ADR-003: value semantics with last-use hand-over.
- `spikes/m3.1-arrays/` and the accepted ADR-008: typed buffers, a bitmap for missing values, and column-major matrices.
- `design/M3_LANGUAGE_DESIGN.md`, the accepted language of M3, with ADR-016 and `design/grammar_check.py`.

## Added in M3 slice 1
- Grammar v0.2 (PRD 02 section 4.5): `var`, assignment, `if` without `else`, arrays, slices, and `for` over arrays. `match`, `Some`, `None`, `Ok`, and `Err` are reserved.
- PRD 03 section 3.3 and PRD 04 section 4.2: variables, arrays, and the functions `length`, `push`, `repeat`, `sum`, and `to_f64`. The new limit `max_array_bytes`.
- Requirements SEM-010, TYPE-013, TYPE-014, TYPE-015, and RT-006, approved with ADR-016. The catalog now has 182 requirements, 170 of them active.
- Codes `NEXA-BIND-0001`, `NEXA-TYPE-0006`, `NEXA-INDEX-0001`, `NEXA-SHAPE-0001`, and `NEXA-RANGE-0001`.
- Ten Preview 1 vectors. `MVP-BIND-INVALID-001` and `MVP-SYN-INVALID-004` have new expected codes, because v0.2 reports assignment to a `let` and an unknown type after parsing.
- Schemas `ast`, `hir`, and `value` are version 0.2.
- The interactive session remembers changes to variables.

## Added in M3 slice 2
- Records, enums, `Option`, `Result`, `match`, and `?` (PRD 02 section 4.5, PRD 03 section 3.4, PRD 04 section 4.2). This completes SEM-003, TYPE-014, and TYPE-015.
- `NEXA-TYPE-0007` and the fixed limits `max_type_size` and `max_type_depth`.
- `max_array_bytes` is now `max_data_bytes` and also counts records and cases.
- Comparisons and results count the parts they look at. Before, a program could build a few shared arrays whose comparison or output would never end.
- Five Preview 1 vectors. Schemas `ast`, `hir`, and `value` are version 0.3.

## Added in M3 slice 3
- Missing values in arithmetic and arrays, with `present`, `count_missing`, `fill_missing`, and `value_or` (PRD 03 section 3.5). Arrays of optional numbers store a buffer and a bitmap (ADR-008).
- Type errors name the part that differs (TYPE-011).
- An array literal takes its type from the first element that has one, so `[None, Some(1.0)]` needs no annotation.
- Three Preview 1 vectors.

## Added in M3 slice 4
- Units and currencies (TYPE-003, TYPE-004), exchange rates with a date and a source, `convert`, dates, and probabilities (TYPE-012). PRD 03 section 3.6 and PRD 04 section 4.2 have the rules.
- Results show their unit or currency.
- Seven Preview 1 vectors. The three oldest Preview 1 vectors now declare the names they use and are executed; `currency_implicit.nx` has the return type it lacked. `MVP-SYN-INVALID-004` uses the name `Distance`, because `Quantity` is now a type.
- Schemas `ast`, `hir`, and `value` are version 0.4.

## Added in M3 slice 5
- Sizes in types and matrices (TYPE-005): PRD 03 section 3.7 and PRD 04 section 4.2. `P1-ARRAY-INVALID-002` now has lengths that are known only at run time; the checker finds the others.
- Five Preview 1 vectors. Schemas `ast`, `hir`, and `value` are version 0.5.
- The Git commit of slice 4, `f92b3df`, lacks a description because of a mistake in a script.

## Added in M3 slice 6
- `value_oracle.rs`: random programs with records, enums, `Option`, `Result`, `match`, `?`, and gaps, compared with a second evaluator. The parser tests now generate all syntax of grammar v0.2.
- Fixed: the length of an array in one branch of an `if` or `match`, or in one operand, was required of its neighbor. Correct programs could end with `NEXA-SHAPE-0001`. A longer random run found it.

## Added in M4
- ADR-013: least squares by Householder QR, written for NEXA, after a comparison with LAPACK and exact solutions in `spikes/m4.0-least-squares/`.
- `abs`, `round`, `floor`, `ceiling`, `sqrt`, `exp`, `log`, `power`, `to_i64`, `is_nan`, `transpose`, `least_squares`, and `inverse` (PRD 03 section 3.8). `to_f64` works on arrays, and `multiply` takes an array as its second operand.
- `NUMERIC_FUNCTIONS.json` with its schema, and `tools/numeric_check.py`, which compares the functions with exact arithmetic (NUM-004).
- The numeric mode in the typed program and in command output (NUM-002, IR-003). Schemas: `hir` 0.6 and `cli-output` 0.2.
- Six Preview 1 vectors, one of them `examples/preview1/consumption.nx`, a regression with missing values.

## Known issues not addressed
`schemas/ir-envelope.schema.json` still lists HIR as a level, but cannot hold literal values or symbols. HIR uses its own schema; the envelope is to be revised for MIR in M6. M8 has no catalog requirements; some PRD-local priorities differ from PRD 36; PRD 29 uses `NEXA-TYPE-0012` for a currency error; `NUM-006` is scheduled at M12.
