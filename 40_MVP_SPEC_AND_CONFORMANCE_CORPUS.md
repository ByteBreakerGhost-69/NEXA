# PRD 40 — MVP Specification & Golden Conformance Corpus v4.1

## 1. Single MVP promise
MVP is exactly M1–M2: lexer/parser, AST/source spans, formatter, primitive type checker, and deterministic single-threaded CPU interpreter. It is a language prototype, not a finished high-performance language.

## 2. Supported source subset
- module declaration and `use` syntax, each ending in `;`; only single-module programs can be checked and run (ADR-014);
- `//` line comments;
- zero-parameter `main` as the execution entry point;
- function declarations with explicit parameter/return types;
- `Bool`, `I64`, `F64`, `String`, `Unit`;
- immutable `let` bindings;
- numeric/boolean/string literals, arithmetic/comparison, function calls;
- `if/else` expression;
- bounded `for i in start..end` loops with iteration limit;
- tail-expression implicit return and explicit `return`;
- deterministic local CPU interpreter.

Records, enums, arrays, Option/Result, Quantity/Currency/Probability, contracts/proofs, OLS, intent/agent APIs, native backend, JIT, GPU, async, concurrency, and package manager are not MVP.

## 3. Canonical grammar rules
- `;` is the sole statement/declaration terminator; newline is whitespace.
- Final block expression without `;` is a tail expression and implicit return.
- `if` is a value expression only with `else`; branch types must match.
- `for` uses a half-open range `[start,end)`, evaluates bounds once, and is limited by a configured maximum iteration count.
- Contracts bind inline to a function via `with contract { ... }` in Preview 1; an unattached contract declaration is invalid.

## 4. Golden corpus
Every input under `test-vectors/` (excluding `expected/` and the registry itself) and every example listed in the registry has exactly one expected sidecar. The sidecar describes the expected parse/type/runtime/schema/security outcome; it is not evidence that an implementation has run. The registry links input path, expected path, release tier, grammar version, test category, expected result, and evidence kind. Evidence kinds:

| `evidence_kind` | Meaning |
|---|---|
| `EXECUTION_TESTED` | `compiler/tests/corpus.rs` runs the input and compares the result or run-time error |
| `PARSE_TESTED` | The same test compares the syntax tree, or the error that prevents execution |
| `SCHEMA_TESTED` | `tools/schema_check.py` validates the input |
| `SPECIFICATION_ORACLE_NOT_EXECUTED` | Illustrative; nothing has run it |

The registry records that a test exists. Whether it passed is recorded by `tools/run_checks.py` in `build/check-report.json`.

### MVP negative cases
MVP negatives must use only MVP syntax and types. Expected failure must be for the intended semantic reason, not because a preview type name is unknown:
- implicit lossy numeric conversion (`F64` returned where `I64` is declared);
- unknown identifier, including use before initialization;
- repeated name in one block, and assignment to an existing name;
- numeric literal out of range;
- unresolved import;
- duplicate function declaration;
- primitive type mismatch;
- malformed syntax;
- invalid token;
- unsupported preview construct;
- configured parser/interpreter resource limit;
- `I64` overflow and division by zero at run time;
- injected internal-error harness case.

`RUNTIME_ERROR` in a sidecar means that the source parses and type-checks, then execution ends with the stated diagnostic and no program result. It is distinct from `REJECT`.

Unit and currency mismatch vectors are Preview 1/Preview 2 only. They are not MVP negative tests.

## 5. Diagnostic registry
| Category | Stable code | Expected use |
|---|---|---|
| Invalid token | `NEXA-LEX-0001` | Illegal character or malformed lexical token. |
| Parse error | `NEXA-PARSE-0001` | Missing brace/terminator or invalid grammar structure. |
| Unknown name | `NEXA-NAME-0001` | Reference cannot be resolved. |
| Duplicate declaration | `NEXA-DECL-0001` | Duplicate function/module-level declaration. |
| Type mismatch | `NEXA-TYPE-0001` | Incompatible primitive types. |
| Invalid coercion | `NEXA-TYPE-0002` | Implicit lossy numeric conversion. |
| Literal out of range | `NEXA-TYPE-0005` | Numeric literal has no finite, in-range value. |
| Unsupported feature | `NEXA-FEATURE-0001` | Recognized feature outside selected tier. |
| Resource limit | `NEXA-RESOURCE-0001` | Parser/interpreter configured budget exceeded. |
| Integer overflow | `NEXA-ARITH-0001` | `I64` result is not representable. |
| Integer division by zero | `NEXA-ARITH-0002` | `I64` `/` or `%` by zero. |
| Internal compiler error | `NEXA-INTERNAL-0001` | Fault-injected compiler invariant failure; never a user-code semantic error. |

Diagnostic codes are registered in `DIAGNOSTIC_REGISTRY.md` and are not silently reused. Schema fixtures must reject `DEFERRED` requirements that still carry a numbered milestone.

## 6. Acceptance criteria
- All MVP positive/negative fixtures match exact expected diagnostics/spans/results.
- Each fixture has an expected file.
- No preview feature is used to test MVP rejection semantics.
- A failed parser/type/interpreter stage emits no successful executable artifact.
- CI runs from a clean offline checkout without model/network calls.
