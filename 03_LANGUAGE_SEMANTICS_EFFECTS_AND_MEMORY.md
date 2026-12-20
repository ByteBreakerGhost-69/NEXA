# PRD 03 — Core Semantics, Effects, Ownership & Errors v4.1

## 1. Objective
Specify runtime meaning independently of syntax, compiler implementation, or AI interpretation. The MVP semantics are intentionally small and single-threaded.

## 2. Normative requirements

| Canonical ID | Exact catalog statement | Release scope | Milestone |
|---|---|---|---|
| `SEM-001` | Specify expression and argument evaluation order. | MVP | M2 |
| `SEM-002` | Specify overflow behavior per integer operation/type. | MVP | M2 |
| `NUM-001` | Define MVP integer and F64 arithmetic semantics, including division by zero, overflow, exceptional values, and conversion boundaries for the supported subset. | MVP | M2 |
| `SEM-003` | Define typed error propagation and distinguish error from absence in the tier where Result/Option becomes available; MVP interpreter errors remain explicit typed runtime/compiler outcomes. | MVP | M2 |
| `SEM-004` | Represent observable effects for optimizer analysis. | PREVIEW_2 | M6 |
| `SEM-005` | Restrict the initial proof subset to pure, bounded expressions whose semantics are explicitly specified. | PREVIEW_1 | M5 |
| `SEM-007` | Define the panic/abort boundary and prevent panic/abort from being silently converted into ordinary success. | MVP | M2 |
| `SEM-008` | Defer concurrency semantics until the memory/ownership model and concurrency conformance suite are approved. | DEFERRED | — |
| `SEM-009` | Define initialization, immutable binding, and reassignment rules for the MVP subset. | MVP | M2 |

These IDs are references to PRD 36; PRD 36 is the sole normative source. Legacy local IDs are mapped in `ID_MIGRATION_MAP_v4.1.md`.

## 3. MVP operational semantics
- MVP supports pure function calls, immutable locals, primitive values, arithmetic/comparison, `if` expressions, and bounded `for` loops.
- Expression and function argument evaluation is left-to-right.
- Integer arithmetic uses the specified checked-overflow policy; overflow returns a typed arithmetic error (`NEXA-ARITH-0001`) rather than wrapping silently. The error span is the whole arithmetic expression.
- `F64` follows the numeric behavior defined for the MVP subset in PRD 13. Integer and floating-point division-by-zero are distinct cases: `I64` `/` or `%` by zero returns `NEXA-ARITH-0002`; `F64` division by zero follows IEEE 754 default results (infinity or NaN) and is not an error.
- `I64` `/` rounds toward zero, and `%` takes the sign of the dividend, so `(a / b) * b + a % b == a`. The minimum value divided by -1 is `NEXA-ARITH-0001`; its remainder is 0.
- `F64` is IEEE 754 binary64, rounding to nearest with ties to even. Overflow, invalid operations, NaN comparisons, and signed zeros follow IEEE 754 and are not errors. `%` does not apply to `F64`.
- `strict` is the only numeric mode: operations are not reordered, fused, or approximated.
- `and` and `or` skip the right side when the left decides the result. The first run-time error ends the program.
- These rules were accepted in ADR-004 and ADR-014.
- `let` bindings are immutable and must be initialized at declaration. `var` is not in MVP.
- Function bodies return the tail expression; explicit `return` is allowed with a type-consistent value.
- `Result`/`Option`, user-defined records/enums, and mutable bindings are outside MVP unless a later release manifest explicitly includes them.

### 3.1 Execution limits (normative)
Exceeding a limit ends the program with `NEXA-RESOURCE-0001`, with `data.limit` and `data.configured_value`. Every limit is a count, so the outcome does not depend on the machine.

| Limit | Counts | Reported at |
|---|---|---|
| `max_loop_iterations` | Iterations of all loops during the whole run | The `for` statement |
| `max_calls` | Function calls during the whole run, without `main` | The call expression |
| `max_call_depth` | Function calls in progress, without `main` | The call expression |
| `max_evaluation_depth` | Expressions and blocks in progress, in all active calls. It bounds the stack, which call depth alone does not. | The expression or block |
| `max_variables` | Variables and parameters of all functions in progress. It bounds memory. | The call expression, or the name `main` |

Loops and calls are the only ways to repeat work, so the first two limits bound the length of every run.

A host may also stop a run from outside. That is reported as `NEXA-RESOURCE-0001` without `data`, and is the only outcome that depends on timing.

### 3.2 Outcome of a run (normative)
A run ends in exactly one of three ways: a value of the return type of `main`, a diagnostic about the program, or `NEXA-INTERNAL-0001` when the compiler itself fails. A failure is never reported as a value, and no partial result accompanies an error.

## 4. Effects and optimizer boundary
MVP programs are treated as pure except for interpreter-level output in the CLI harness. Observable effects (`IO`, `State`, `Random`, `Device`, `Async`, `Unsafe`, `Foreign`) are introduced only in their assigned later milestone. An optimizer may not reorder observable effects. A pure MVP function has an empty effect set by definition.

## 5. Ownership and memory design
The exact safe-memory model is not selected yet. M0 records an ADR comparing ownership/borrowing and region-based approaches. No Rust-equivalent safety claim is permitted before the rules, aliasing model, resource lifecycle, and adversarial test suite exist. Concurrency and manual resource ownership remain deferred.

## 6. LLVM/backend semantic boundary
If a later backend uses LLVM, NEXA must specify an explicit semantic mapping for overflow, invalid operations, memory accesses, poison/undef propagation, and observable effects. Backend semantics must not accidentally strengthen assumptions beyond NEXA source semantics. Backend lowering is Preview 2, not an MVP dependency.

## 7. Acceptance criteria
M2 has a written operational/reference semantics for every supported construct. Tests cover evaluation order, primitive arithmetic, overflow, division by zero, binding initialization, immutable reassignment, branches, and bounded loops. Unsupported concurrency or resource features produce an explicit diagnostic.
