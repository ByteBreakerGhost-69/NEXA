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
| `SEM-010` | Assignment changes only a `var` variable of the same function, never another value. | PREVIEW_1 | M3 |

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
| `max_loop_iterations` | Iterations of all loops during the whole run, and elements that array operations handle (section 3.3) | The `for` statement or the operation |
| `max_calls` | Function calls during the whole run, without `main` | The call expression |
| `max_call_depth` | Function calls in progress, without `main` | The call expression |
| `max_evaluation_depth` | Expressions and blocks in progress, in all active calls. It bounds the stack, which call depth alone does not. | The expression or block |
| `max_variables` | Variables and parameters of all functions in progress. It bounds memory. | The call expression, or the name `main` |
| `max_data_bytes` | Bytes of all arrays, records, and cases that exist at the same time. An array counts 64, and for each element 8 (`I64`, `F64`), 1 (`Bool`), 16 (`String`), 24 (an inner array), or 32 (a record or case). A record or case counts 64, and 32 for each of its values. What several values share counts once. | The operation that needs more |

Loops, calls, and array operations are the only ways to repeat work, so the first two limits bound the length of every run. A copy that section 3.3 requires is not counted.

A host may also stop a run from outside. That is reported as `NEXA-RESOURCE-0001` without `data`, and is the only outcome that depends on timing.

### 3.2 Outcome of a run (normative)
A run ends in exactly one of three ways: a value of the return type of `main`, a diagnostic about the program, or `NEXA-INTERNAL-0001` when the compiler itself fails. A failure is never reported as a value, and no partial result accompanies an error.

### 3.3 Variables and arrays (Preview 1; ADR-003, ADR-008, and ADR-016)
- `var name = value;` declares a variable that `name = value;` replaces later. The type stays the same. `let` bindings, parameters, and loop variables never change.
- `name[i] = value;` replaces `name` by an array that differs in one element. The index is evaluated first, then the value, and then the index is checked.
- Arrays are values. A change to one variable is never visible through another variable, in a caller, or in a loop that is already running over the array.
- Evaluation stays left to right. A variable that an expression has already read keeps the value it had then, even if a later part of the expression assigns to it.
- `for x in array { }` evaluates the array once and binds each element in order.
- The first element has index 0. `a[i]` needs `0 <= i < length`, and `a[i..j]` needs `0 <= i <= j <= length`; otherwise the result is `NEXA-INDEX-0001`, at the index or at the whole slice.
- Arithmetic works element by element on two arrays of the same length, or on an array and a single value. Different lengths are `NEXA-SHAPE-0001`; nothing is repeated to fit. An error in one element names the first index where it occurs.
- Two arrays are equal when their lengths and all their elements are. An array that contains NaN therefore does not equal itself.

| Function | Result |
|---|---|
| `length(a)` | The number of elements |
| `push(a, x)` | The array with `x` after its last element |
| `repeat(x, n)` | `n` copies of `x`; a negative `n` is `NEXA-RANGE-0001` |
| `sum(a)` | The sum in index order, starting at 0. An `I64` overflow on the way is an error even if the total would fit |
| `to_f64(n)` | The `I64` as `F64`; `NEXA-RANGE-0001` if `F64` cannot hold it exactly |

Elementwise operations, `repeat`, and `sum` count each element toward `max_loop_iterations`. Comparisons count each part they look at, up to the first difference. The parts of the program's result must fit the same limit.

An implementation may share storage and change it in place as long as no program can tell. The interpreter copies an array when it changes while another live value uses the same storage. The last use of a variable hands its storage over, so building an array in a loop does not copy it.

### 3.4 Records, cases, and `match` (Preview 1; ADR-016)
- Records and cases are values, like arrays. `name.field = value;` replaces `name` by a record that differs in one field.
- The values of a record or case are evaluated in the order in which they are written.
- `match` evaluates its value once and runs the first arm that fits. The names in the pattern are new immutable variables of that arm.
- `e?` gives the value of `Some` or `Ok`. For `None` or `Err`, it ends the function, which returns the same `None` or `Err`.
- An error value is an ordinary value. Run-time errors, such as division by zero, still end the program and cannot be matched.
- Two records or cases are equal when they have the same case and all their values are equal.

### 3.5 Missing values (Preview 1; TYPE-006, ADR-008)
- A missing value is `None`. It is never NaN, and NaN is never missing.
- Arithmetic with a missing value gives a missing value, for single values and for each element of an array. It is not carried out there, so it cannot fail: `None / 0` is `None`.
- Nothing else skips, fills, or converts missing values on its own. A program does so with these functions:

| Function | Result |
|---|---|
| `present(a)` | The array without its missing elements |
| `count_missing(a)` | How many elements are missing |
| `fill_missing(a, x)` | The array with `x` in the place of missing elements |
| `value_or(o, x)` | The value of an `Option`, or `x` if it is `None`. Both arguments are evaluated |

The first three count each element toward `max_loop_iterations`. An array of `Option<Bool>`, `Option<I64>`, or `Option<F64>` counts, in `max_data_bytes`, like an array without `Option` and one bit more for each element.

### 3.6 Units, currencies, dates, and probabilities (Preview 1; ADR-016)
- Units and currencies exist only while a program is checked. A quantity is computed exactly like a plain number, and an amount like an `F64`, so amounts are not exact to the cent.
- `convert(amount, rate)` multiplies the amount by `rate.to / rate.from`, which is computed first. The program states the date and source of a rate; NEXA cannot know whether they are right or fit the amount.
- `ExchangeRate(from = ..., to = ..., date = ..., source = ...)` is `NEXA-RANGE-0001` unless both amounts and their ratio are positive and finite and the source is not blank.
- `Probability(x)` is `NEXA-RANGE-0001` unless `0 <= x <= 1`; NaN is outside.
- `Date(year, month, day)` is `NEXA-RANGE-0001` for a day that does not exist. Years go from 1 to 9999 in the Gregorian calendar, which is applied to all of them. Dates can be compared, and earlier is less.
- The checker reports the same errors for literal arguments.

### 3.7 Matrices (Preview 1; ADR-008 and ADR-016)
- `Matrix(columns = a)` copies the arrays in `a`, one for each column. They must have one length; without any column, the matrix has no rows.
- `m[i, j]` is the value in row `i` and column `j`, both counted from 0, and `m[i, j] = x;` replaces it. Outside the matrix, the result is `NEXA-INDEX-0001`.
- `+` and `-` between two matrices, and `+`, `-`, `*`, and `/` between a matrix and a number, work on each value. Different sizes are `NEXA-SHAPE-0001`.

| Function | Result |
|---|---|
| `row_count(m)`, `column_count(m)` | The sizes |
| `column(m, j)` | Column `j` as an array |
| `multiply(a, b)` | The matrix product. Each value adds its products in the order of the inner index, starting at 0 |

A matrix counts toward `max_data_bytes` as the array of its values. Work counts toward `max_loop_iterations`: each value of an operation, each value and column that `Matrix` copies, and each product that `multiply` adds.

A place whose type states a size, such as a parameter of type `Array<F64, 3>`, checks a value whose size the checker did not know. A different size is `NEXA-SHAPE-0001` at the value.

### 3.8 Numeric functions (Preview 1, M4)
`strict` is still the only numeric mode. It is part of the typed program and of every output of the `nexa` command, and a program without it does not run (NUM-002).

| Function | Result |
|---|---|
| `abs(x)` | The size of a number; `NEXA-ARITH-0001` for the smallest `I64` |
| `round(x)`, `floor(x)`, `ceiling(x)` | A whole `F64`. `round` gives the nearest one and, for a tie, the even one |
| `sqrt(x)`, `exp(x)`, `log(x)`, `power(x, y)` | As usual. Outside their range they give NaN or an infinity, like `/`, and special cases follow IEEE 754 |
| `to_f64(n)`, `to_i64(x)` | The same number in the other type; `NEXA-RANGE-0001` if that type cannot hold it |
| `is_nan(x)` | Whether `x` is NaN |
| `transpose(m)` | The matrix with rows and columns exchanged |
| `least_squares(x, y)` | `Some` of the coefficients `b` that bring `multiply(x, b)` closest to the array `y`, or `None` if the columns of `x` depend on each other to working precision or outnumber its rows |
| `inverse(m)` | `Some` of the inverse of a square matrix, or `None` if there is none to working precision |

- All but the last four also work on each number of an array and, where they give an `F64`, of a matrix. What is missing stays missing. `multiply` also takes an array as its second operand and then gives an array.
- `least_squares` and `inverse` give NaN everywhere if a number in their operands is not finite.
- Every result is the same on every platform. `NUMERIC_FUNCTIONS.json` states the precision, the evidence, and the limits of each function (NUM-004).
- Each number counts toward `max_loop_iterations`. `least_squares` and `inverse` count twice the rows, times the columns, times the columns of both operands.

## 4. Effects and optimizer boundary
MVP programs are treated as pure except for interpreter-level output in the CLI harness. Observable effects (`IO`, `State`, `Random`, `Device`, `Async`, `Unsafe`, `Foreign`) are introduced only in their assigned later milestone. An optimizer may not reorder observable effects. A pure MVP function has an empty effect set by definition.

## 5. Ownership and memory design
ADR-003 selects value semantics with reference-counted storage; section 3.3 states what programs see. No Rust-equivalent safety claim is permitted before the rules, aliasing model, resource lifecycle, and adversarial test suite exist. Concurrency and manual resource ownership remain deferred.

## 6. LLVM/backend semantic boundary
If a later backend uses LLVM, NEXA must specify an explicit semantic mapping for overflow, invalid operations, memory accesses, poison/undef propagation, and observable effects. Backend semantics must not accidentally strengthen assumptions beyond NEXA source semantics. Backend lowering is Preview 2, not an MVP dependency.

## 7. Acceptance criteria
M2 has a written operational/reference semantics for every supported construct. Tests cover evaluation order, primitive arithmetic, overflow, division by zero, binding initialization, immutable reassignment, branches, and bounded loops. Unsupported concurrency or resource features produce an explicit diagnostic.
