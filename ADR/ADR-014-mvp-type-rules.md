# ADR-014 — Type and scope rules of the MVP

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: TYPE-001, SEM-001, SEM-009, M0-002
- Context: the Rust prototype for ADR-001 found rules that PRDs 02 to 04 leave open. M2 needs one answer to each. Numeric rules are in ADR-004.
- Options: for each rule, the strict choice below or a more permissive one, such as allowing redeclaration in one block or comparing values of any type.
- Evaluation criteria: errors are found early, rules are short to explain, later releases can relax a rule without breaking programs.
- Prototype/evidence: `spikes/adr-001-rust/` implements most of these rules and matches the MVP type vectors. It differs in two points: it lets a body redeclare a parameter, and it allows comparing `Unit` values.
- Decision:
  1. **Redeclaration.** A name may be declared once per block; a repeat is `NEXA-DECL-0001`. An inner block may reuse a name and hides the outer one. Parameters belong to the block of the function body.
  2. **Scope.** A `let` name is visible after its statement. A `for` variable is visible only in the loop body. Functions are visible in the whole module, and calls look only at functions, so a variable and a function may share a name.
  3. **`==` and `!=`** compare two values of the same type: `Bool`, `I64`, `F64`, or `String`. Strings are equal when their Unicode scalar sequences are equal, without normalization.
  4. **`<`, `<=`, `>`, `>=`** compare two `I64` or two `F64` values.
  5. **`and`, `or`, `not`** take `Bool`. `and` and `or` skip the right side when the left decides the result.
  6. **Arithmetic** takes two values of the same numeric type. Strings cannot be added.
  7. **Operand errors** are `NEXA-TYPE-0001` at the first operand, from left to right, that does not fit.
  8. **Calls** with a wrong number of arguments are `NEXA-TYPE-0001` at the whole call.
  9. **Statements.** The value of an expression statement may have any type and is discarded. A `for` body must have type `Unit`.
  10. **Evaluation order** is left to right: operands, arguments, then the operation. The first run-time error ends the program.
  11. **Imports.** M2 runs a single module. A `use` parses, and checking reports `NEXA-NAME-0001` at its path, because no other module can be found.
- Consequences/trade-offs: beginners meet some errors that other languages accept. Most rules can be relaxed later without changing valid programs.
- Security/numeric/verification impact: no rule depends on run-time types, so checking always ends and gives one result.
- Fallback: relax a single rule through a change record.
- Revisit trigger: multi-module programs or mutable bindings are scheduled, or user trials show a rule to be a frequent obstacle.
