# PRD 04 — Type System: Staged Specification v4.1

## 1. Objective
Keep the MVP checker small and decidable while reserving richer economic, statistical, probabilistic, and proof-aware types for later releases.

## 2. Feature tiers
### Tier A — MVP (M2)
`Bool`, `I64`, `F64`, `String`, `Unit`, function signatures, and local inference limited to unambiguous expressions. No user-defined records, enums, generics, arrays, shapes, or domain wrappers in the MVP checker.

### Tier B — Preview 1 (M3–M5)
Records/enums, `Option<T>` and `Result<T,E>` as library-compatible structural types, arrays, basic generics if the M3 type-checker prototype demonstrates bounded compile time, `Quantity<T,Dimension>`, bounded unit algebra, and missing-value wrappers.

### Tier C — Preview 2/3
Currency and frequency wrappers, statically constrained matrix/tensor shapes, Probability constructors, distribution/model/estimator types, and proof-state wrappers. These remain staged library/type-system additions, not MVP intrinsics.

### Tier D — Research
Dependent types, arbitrary type-level computation, general theorem-prover integration into type checking, and large proof-carrying predicates.

## 3. Normative requirements

| Canonical ID | Exact catalog statement | Release scope | Milestone |
|---|---|---|---|
| `TYPE-001` | Implement the MVP primitive type checker for Bool, I64, F64, String, and Unit, including function signatures and immutable local bindings. | MVP | M2 |
| `TYPE-002` | Reject implicit lossy numeric conversion. | MVP | M2 |
| `TYPE-003` | Reject addition/subtraction of incompatible units. | PREVIEW_1 | M3 |
| `TYPE-004` | Require explicit dated/source-tagged currency conversion. | PREVIEW_1 | M3 |
| `TYPE-005` | Check static tensor/matrix shape compatibility. | PREVIEW_1 | M3 |
| `TYPE-006` | Represent missing values distinctly from IEEE NaN. | PREVIEW_1 | M3 |
| `TYPE-007` | Separate assumed, runtime-checked, and formally proven refinements. | RESEARCH | M13 |
| `TYPE-008` | Bound type-level computation resource usage. | RESEARCH | M13 |
| `TYPE-010` | Missing values are not silently coerced to NaN or silently dropped from observations. | PREVIEW_2 | M7 |
| `TYPE-011` | Type diagnostics expose the failed generic/refinement constraint chain where supported. | PREVIEW_1 | M3 |
| `TYPE-012` | Reject Probability values outside the closed interval [0,1] through a checked constructor or proof-backed refinement. | PREVIEW_1 | M3 |
| `TYPE-013` | Arrays hold one element type, and indexing and elementwise operations are checked. | PREVIEW_1 | M3 |
| `TYPE-014` | Absence and failure are explicit through Option, Result, and exhaustive match. | PREVIEW_1 | M3 |
| `TYPE-015` | Records and enums are distinct named types. | PREVIEW_1 | M3 |

These IDs are references to PRD 36; PRD 36 is the sole normative source. Legacy local IDs are mapped in `ID_MIGRATION_MAP_v4.1.md`.

## 4. Coercion rules
No implicit conversion may lose precision, change unit/currency/frequency, erase missingness, change ownership, or alter device layout. Unknown coercions are rejected rather than guessed.

### 4.1 MVP rules (normative; ADR-004 and ADR-014)
Conversions and literals:
- There are no implicit conversions, not even from `I64` to `F64`. `F64` where `I64` is required is `NEXA-TYPE-0002`; every other mismatch is `NEXA-TYPE-0001`. A type is *required* by a `let` annotation, parameter, return type, or loop bound.
- An `I64` literal is at most 9223372036854775807. The literal 9223372036854775808 is also allowed directly after unary `-`, without parentheses. An `F64` literal must round to a finite value. A violation is `NEXA-TYPE-0005` at the literal.

Names:
- A name may be declared once per block; a repeat is `NEXA-DECL-0001`. An inner block may reuse a name and hides the outer one. Parameters belong to the block of the function body.
- A `let` name is visible after its statement, and a `for` variable only in the loop body. Functions are visible in the whole module. Calls look only at functions and other uses only at variables; an unknown name is `NEXA-NAME-0001`.
- Programs have one module. A `use` is `NEXA-NAME-0001` at its path.

Operators and statements:
- `==` and `!=` take two values of one type: `Bool`, `I64`, `F64`, or `String`. Strings are equal when their Unicode scalar sequences are equal.
- `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, and `/` take two `I64` or two `F64` values; `%` takes two `I64` values. `and`, `or`, and `not` take `Bool`.
- An operand error is `NEXA-TYPE-0001` at the first operand, from left to right, that does not fit. A wrong number of arguments is `NEXA-TYPE-0001` at the whole call.
- Both blocks of an `if` have the same type; otherwise `NEXA-TYPE-0001` at the result of the `else` block. The result of a block is its tail expression, or its closing brace when it has none.
- `return` without a value is allowed only in a function that returns `Unit`; otherwise `NEXA-TYPE-0001` at the whole statement.
- The value of an expression statement is discarded. A `for` body has type `Unit`.

Checking reports one error: a duplicate function first, then an unknown import, then the first error in the function bodies in source order.

### 4.2 Preview 1 rules (normative as implemented; ADR-016)
Variables and arrays, M3 slice 1:
- Assigning to anything but a `var` variable is `NEXA-BIND-0001` at its name. The new value must have the variable's type.
- `Array<T>` holds elements of one type `T`, which may be an array but not `Unit`. An unknown type name is `NEXA-NAME-0001`.
- `[]` takes its type from the place that requires one: an annotation, parameter, field, return type, assignment, element, or the other operand to its left. Without such a place it is `NEXA-TYPE-0006`. The elements of any other literal must have the required type or, without one, the type of the first element that has a type of its own.
- `+`, `-`, `*`, and `/` also take two arrays of `I64` or of `F64`, or such an array and a single value of its element type; `%` does so for `I64`. Unary `-` takes an array of numbers. `==` and `!=` take two arrays of one type. `<` and the other orderings do not take arrays.
- An index and the bounds of a slice are `I64`. `for x in e` needs an array.
- The functions of PRD 03 section 3.3 can be called from every module. A function of the module with the same name replaces them.
- The block of an `if` without `else` has type `Unit`. So does an `if` with `else` that ends a statement without a semicolon; any other value there is `NEXA-TYPE-0001`, because it would be lost.

Records, enums, `Option`, and `Result`, M3 slice 2:
- Records and enums are distinct types, even with equal contents. Functions, records, and enums share their names; a repeat, or a repeated field or case, is `NEXA-DECL-0001`. `Array`, `Option`, and `Result` cannot be defined again.
- A type cannot contain itself, not even in an array: `NEXA-TYPE-0001`. Nothing can hold `Unit`.
- A record is built with the name of every field: `P(x = 1.0, y = 2.0)`. A missing field is `NEXA-TYPE-0001`, an unknown one `NEXA-NAME-0001`.
- A case is written with its enum, as in `E.A`, and without it in patterns. A variable hides an enum of the same name.
- `None`, `Ok`, and `Err` take their type from the place that requires one, like `[]`; otherwise they are `NEXA-TYPE-0006`. `Some(x)` needs no such place.
- `match` takes an `Option`, a `Result`, or an enum. Its arms must cover every case, and an arm that can never run is an error; both are `NEXA-TYPE-0007`. All arms have the type of the first one.
- `e?` is allowed for an `Option` in a function that returns an `Option`, and for a `Result` in a function that returns a `Result` with the same error type.

Missing values, M3 slice 3:
- The operands of arithmetic may also be `Option<I64>`, `Option<F64>`, or arrays of them. The result is an `Option`, or an array of `Option`, if an operand is.
- An `Option<T>` is never accepted where `T` is required, nor `T` where `Option<T>` is. `sum` and `<` therefore reject values that may be missing.
- When two types differ only inside, the message names the part that differs and, for a missing value, what to do (TYPE-011).

Units, currencies, dates, and probabilities, M3 slice 4:
- `unit` and `currency` declare names, which share the names of functions, records, and enums. `Quantity<N, U>` is a number of type `N` (`I64` or `F64`) with the unit `U`, a product of declared units as in `Kilogram * Meter / Second / Second` or `1 / Second`. The order of the factors does not matter. A unit has at most 32 different names with exponents up to 100.
- `Meter(x)` gives a plain number its unit, and `USD(x)` makes an `F64` an amount of type `Currency<USD>`.
- `+`, `-`, `%`, and comparisons need the same unit on both sides; otherwise `NEXA-TYPE-0003`. `*` and `/` combine units, and a unit that cancels out leaves a plain number.
- An amount can be multiplied or divided by a plain number, and two amounts of one currency divide to a plain number. Anything else that mixes currencies, or an amount with a plain number or a unit, is `NEXA-TYPE-0004`.
- `ExchangeRate<A, B>` needs two different currencies. Its parts `from`, `to`, `date`, and `source` can be read but not changed. `convert` accepts amounts of `A` only and gives `B`.
- `Probability` and `Date` have no arithmetic. `to_f64` also takes a `Probability`.
- NEXA knows no relation between units, such as 1000 meters in a kilometer. A program states it as a factor.

Sizes and matrices, M3 slice 5:
- `Array<T, n>` is an array of length `n`, and `Matrix<F64, r, c>` a matrix with `r` rows and `c` columns. Without sizes, they are known only when the program runs. A matrix holds `F64` without units or missing values.
- The checker knows the length of an array literal, of `repeat` and a slice with literal numbers, and of results that follow from these. A `var` without a written type, `push`, and branches or elements with different lengths forget it.
- Two sizes that are both known and differ are `NEXA-SHAPE-0001`. A value with a known size can stand where the type states none. A value with an unknown size can stand where the type states one, and is checked when the program runs. That does not apply to arrays inside other values, which are `NEXA-TYPE-0001`.
- `==` and `!=` accept arrays and matrices of different sizes, which are not equal.
- `*` and `/` between two matrices are `NEXA-TYPE-0001`, and the message names `multiply`. So is arithmetic between a matrix and an array.

Numeric functions, M4:
- `sqrt`, `exp`, `log`, and `power` take numbers without a unit. `abs`, `round`, `floor`, and `ceiling` keep the unit or currency. `to_f64` and `to_i64` keep a unit; `to_i64` does not take amounts of money. The exponent of `power` is a single `F64`.
- `transpose`, `least_squares`, and `inverse` take matrices. Known sizes are compared by the checker as in slice 5.

The definitions of all types are resolved first, then all function signatures, and then the function bodies in source order.

## 5. Unit and currency distinction
Physical/economic dimensions such as time may be composed under the bounded unit algebra. Currency is a domain identity with code and valuation context, not a physical dimension. USD and IDR are distinct currency types. Conversion requires an explicit dated exchange-rate observation with source and direction. A currency mismatch diagnostic must say **incompatible currencies**, not incompatible dimensions.

## 6. Shape rules
Static shape mismatch is rejected at compile time. Dynamic shape mismatch is checked at runtime. Broadcasting requires a declared rule and cannot silently allocate a large copy. Shape metadata is carried through the relevant IR tier.

## 7. Proof-state rules
An assumption is not a check; a runtime check is not a proof; a proof can only be introduced by a trusted verification path. Ordinary casts and constructors cannot manufacture `Proven` values. Proof-state wrappers are not part of MVP.

## 8. Acceptance criteria
M2 rejects MVP primitive mismatches and implicit lossy conversions. Preview test vectors cover units, currencies, shapes, missingness, and proof-state transitions. Every advanced type is labeled with its tier and is not claimed to parse/run in MVP.
