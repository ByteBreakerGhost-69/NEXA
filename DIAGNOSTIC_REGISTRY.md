# NEXA Diagnostic Code Registry v4.1

This registry defines the stable baseline diagnostic codes used by the MVP golden corpus. Codes are immutable once released; a retired code remains reserved and is never reused. Every diagnostic MUST comply with `schemas/diagnostic.schema.json` and DIAG-002: an error has `primary_span` or `no_location_reason`.

| Category | Stable code | Meaning | MVP status | Expected source location |
|---|---|---|---|---|
| Invalid token | `NEXA-LEX-0001` | Illegal character, malformed numeric literal, or malformed lexical token. | MVP | Offending token span. |
| Parse error | `NEXA-PARSE-0001` | Token sequence cannot form an MVP grammar production, including missing brace or terminator. | MVP | Unexpected token; at end of input, the zero-width point after the last token. |
| Unknown name | `NEXA-NAME-0001` | Identifier reference cannot be resolved in the current module/scope. | MVP | Identifier reference span. |
| Duplicate declaration | `NEXA-DECL-0001` | Name is declared more than once in a scope where duplicate declarations are forbidden. | MVP | Later declaration span plus related first declaration. |
| Type mismatch | `NEXA-TYPE-0001` | Types are incompatible under the MVP primitive type rules. | MVP | Expression/return/argument span. |
| Invalid coercion | `NEXA-TYPE-0002` | Implicit conversion would lose precision or change type semantics. | MVP | Conversion expression or assignment span. |
| Literal out of range | `NEXA-TYPE-0005` | Numeric literal has no finite, in-range value of its type. | MVP | Literal span. |
| Unsupported feature | `NEXA-FEATURE-0001` | Source construct is recognized but outside the selected release tier. | MVP gate | Feature keyword or construct span. |
| Resource limit | `NEXA-RESOURCE-0001` | Configured parser/interpreter/solver resource budget is exceeded. | MVP interpreter/parser; later solver | Exhaustion point, or `no_location_reason` if no source span exists. |
| Integer overflow | `NEXA-ARITH-0001` | Checked `I64` arithmetic result is not representable. | MVP interpreter | Arithmetic expression span. |
| Integer division by zero | `NEXA-ARITH-0002` | `I64` `/` or `%` has a zero divisor. | MVP interpreter | Arithmetic expression span. |
| Internal compiler error | `NEXA-INTERNAL-0001` | Fault-injected or unexpected compiler invariant failure; never use for user semantic errors. | Harness only | Source span when attributable; otherwise `no_location_reason`. |

## Preview 1 codes in use
| Category | Stable code | Meaning | Status | Expected source location |
|---|---|---|---|---|
| Assignment to an immutable name | `NEXA-BIND-0001` | The target of an assignment is not a `var` variable. | Preview 1 | Name in the target, plus related declaration. |
| Incompatible units | `NEXA-TYPE-0003` | Quantities with different units are added, subtracted, compared, or exchanged for each other. | Preview 1 | The second operand, or the value that does not fit. |
| Incompatible currencies | `NEXA-TYPE-0004` | Currencies are mixed, or a conversion lacks a fitting rate, date, or source. | Preview 1 | The second operand, or the value that does not fit. |
| Undetermined type | `NEXA-TYPE-0006` | Nothing states the type of an expression such as `[]`. | Preview 1 | Expression span. |
| Match coverage | `NEXA-TYPE-0007` | A `match` leaves a case out, or has an arm that never runs. | Preview 1 | The `match`, or the pattern that never runs. |
| Index out of range | `NEXA-INDEX-0001` | An index or slice lies outside the array. | Preview 1 | Index expression, or the whole slice. |
| Shape mismatch | `NEXA-SHAPE-0001` | Array lengths or matrix sizes do not fit. | Preview 1 | From the checker, the second operand or the value that does not fit; at run time, the operation or that value. |
| Value out of range | `NEXA-RANGE-0001` | A value is outside the range that a function or type accepts. | Preview 1 | Call span. |

## Preview-specific codes already used by the corpus
- `NEXA-VERIFY-0001`: a supported contract obligation fails; expected verification status is `FAILED`.
- `SCHEMA-AGENT-APPROVAL`: protocol policy validation error for mutation without approval (Preview 2; not a language compiler diagnostic).

## Registry rules
- Span units and line/column conversion are defined in PRD 02 section 5.1.
- A code is never reassigned to a different category or meaning.
- Diagnostic text may improve, but code and structured data remain stable within a major protocol version.
- A diagnostic with no meaningful source location MUST provide `no_location_reason`.
- An ICE is a compiler defect; it must not be emitted as the normal result for invalid user source.
- Registry changes require a change record and compatibility note.
