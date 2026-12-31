# PRD 02 — Surface Syntax, Grammar & Parser Contract v4.1

## 1. Design decision
The syntax direction remains adaptive: concise for ordinary code, explicit for contracts and domain metadata. The grammar below is the **MVP grammar contract** for M1–M2. Preview syntax may be recognized by a later grammar version, but must not be accepted as executable MVP source.

## 2. Programming modes
- **Explicit:** concrete deterministic source code.
- **Intent:** structured goals, inputs, assumptions, constraints, allowed dependencies, and outputs; it is a design/synthesis specification, not natural-language execution.
- **Verified:** code accompanied by contracts and an explicit verification policy. Contracts are Preview 1, not MVP.

All modes share one versioned parser and semantic model. The parser never calls an LLM.

## 3. Normative requirements

| Canonical ID | Exact catalog statement | Release scope | Milestone |
|---|---|---|---|
| `SYN-001` | Publish grammar for every supported syntax form. | MVP | M1 |
| `SYN-002` | Parser output is deterministic for fixed source and grammar version. | MVP | M1 |
| `SYN-003` | Parser emits source spans and stable node kinds. | MVP | M1 |
| `SYN-004` | Malformed source cannot produce executable IR. | MVP | M1 |
| `SYN-005` | Formatter is idempotent and semantics-preserving for supported syntax. | MVP | M1 |
| `SYN-006` | Grammar defines tokenization, precedence, escapes, comments, and Unicode policy. | MVP | M1 |
| `SYN-008` | Keep lexing/parsing local and deterministic, with no model or network dependency in parser execution. | MVP | M1 |

These IDs are references to PRD 36; PRD 36 is the sole normative source. Legacy local IDs are mapped in `ID_MIGRATION_MAP_v4.1.md`.

## 4. MVP grammar v0.1 (normative subset; section 4.5 extends it)
This grammar defines the accepted MVP surface. Any construct absent from the grammar is rejected with the unsupported-feature or parse diagnostic according to whether it is recognized as a deferred construct.

```ebnf
module           = "module", qualified_name, terminator, { import_decl | function_decl } ;
import_decl      = "use", qualified_name, [ "as", identifier ], terminator ;
function_decl    = function_signature, block ;
function_signature = "fn", identifier, "(", [ parameter_list ], ")", "->", type_name ;
parameter_list   = parameter, { ",", parameter } ;
parameter        = identifier, ":", type_name ;
type_name        = "Bool" | "I64" | "F64" | "String" | "Unit" ;
block            = "{", { statement }, [ tail_expression ], "}" ;
statement        = let_decl | return_stmt | for_stmt | expression_stmt ;
let_decl         = "let", identifier, [ ":", type_name ], "=", expression, terminator ;
return_stmt      = "return", [ expression ], terminator ;
expression_stmt  = expression, terminator ;
for_stmt        = "for", identifier, "in", expression, "..", expression, block ;
tail_expression  = expression ;
expression       = logical_or ;
logical_or       = logical_and, { "or", logical_and } ;
logical_and      = comparison, { "and", comparison } ;
comparison       = additive, [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ), additive ] ;
additive         = multiplicative, { ( "+" | "-" ), multiplicative } ;
multiplicative   = unary, { ( "*" | "/" | "%" ), unary } ;
unary            = [ "-" | "not" ], primary ;
primary          = literal | call | identifier | "(", expression, ")" | if_expr ;
if_expr          = "if", expression, block, "else", block ;
call             = identifier, "(", [ argument_list ], ")" ;
argument_list    = expression, { ",", expression } ;
literal          = integer_literal | float_literal | boolean_literal | string_literal ;
qualified_name   = identifier, { ".", identifier } ;
terminator       = ";" ;
identifier       = xid_start, { xid_continue | "_" } ;
integer_literal  = digit, { digit | "_" } ;
float_literal    = digit, { digit | "_" }, ".", digit, { digit | "_" } ;
boolean_literal  = "true" | "false" ;
string_literal   = '"', { string_char | escape }, '"' ;
escape           = "\\", ( '"' | "\\" | "n" | "r" | "t" ) ;
xid_start        = ? Unicode XID_Start scalar, NFC-normalized identifier policy ? ;
xid_continue     = ? Unicode XID_Continue scalar ? ;
digit            = "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" ;
string_char      = ? Unicode scalar except quote, backslash, CR, and LF ? ;

```

### 4.1 Terminator and return rules
- `terminator` is the literal semicolon `;`; it is the only statement/declaration terminator in MVP. It is required after `module`, `use`, `let`, `return`, and expression statements.
- A function's final expression may omit `;`; this is its **tail expression** and becomes the implicit return value.
- `return expression;` is an explicit early return. `return;` is permitted only for `Unit` functions.
- A block with no tail expression has type `Unit`. If its context requires another type, report `NEXA-TYPE-0001` at the block's closing brace.
- Grammar v0.1 performs no control-flow divergence analysis: the body of a non-`Unit` function must end in a tail expression even if every path already executes `return`.
- Newlines are whitespace, not terminators. Identifiers use Unicode XID_Start/XID_Continue and NFC normalization; invalid UTF-8 is rejected. String escapes are limited to quote, backslash, newline, carriage return, and tab in grammar v0.1.

### 4.2 `if` expression
`if condition { then_block } else { else_block }` is an expression in MVP. Both branches are mandatory in expression position and must produce the same type. `if` without `else` is not part of MVP.

### 4.3 Bounded `for` loop
`for i in start..end { body }` evaluates `start` and `end` once, requires `I64` bounds, uses a half-open range `[start,end)`, and binds immutable `i: I64`. A range with `end <= start` executes zero iterations. The interpreter enforces a configurable `max_loop_iterations` (PRD 03 section 3.1). No `break`, `continue`, or unbounded `while` exists in MVP.

Because MVP bindings are immutable and programs are pure, a loop body cannot accumulate a value; its only observable results are an early `return`, an error, or a resource limit. Accumulation is expressed with recursion. Mutable bindings would require change control and are not implied by this section.

### 4.3.1 Entry point and call depth
- A module is executable when it declares `fn main` with no parameters. Its return type may be any MVP type, and the returned value is the program result. `main` is an ordinary identifier, not a keyword.
- A module without `main` can be parsed, formatted, and type-checked. Executing it returns `NEXA-NAME-0001` with a `no_location_reason`; `main` with parameters returns `NEXA-TYPE-0001` at the name `main`.
- Recursion is permitted. The interpreter enforces a configurable `max_call_depth` (PRD 03 section 3.1).

### 4.3.2 Lexical rules: whitespace, comments, keywords
- Space, tab, CR, and LF separate tokens and are otherwise ignored outside string literals.
- `//` starts a line comment that ends before the next LF or at end of file. Comments are trivia: they produce no AST node but are retained with spans for the formatter. `//` inside a string literal is not a comment. Block and documentation comments are not part of v0.1.
- The lexer uses longest match. In `0..10` the tokens are `0`, `..`, `10`, because a float literal requires a digit after the point.
- A numeric literal immediately followed by an XID_Continue character is one malformed token, extending through the last consecutive XID_Continue character. `1abc` is `NEXA-LEX-0001` over all four characters.
- Reserved keywords: `module`, `use`, `as`, `fn`, `let`, `return`, `for`, `in`, `if`, `else`, `and`, `or`, `not`, `true`, `false`. Reserved type names: `Bool`, `I64`, `F64`, `String`, `Unit`. None may be used as an identifier; doing so is `NEXA-PARSE-0001` at that token.
- Reserved deferred words: `async`, `await`, `with`, `contract`, `var`, `while`, `break`, `continue`, `type`, `record`, `enum`, `intent`. Any occurrence as a token in MVP source returns `NEXA-FEATURE-0001` at that word. This list defines "recognized as a deferred construct" in section 4; every other construct outside the grammar is `NEXA-PARSE-0001`, including a type name that is not in `type_name`, such as `Quantity`.

The comment syntax, keyword lists, and the rules below were accepted in ADR-002.

### 4.4 Contract/function binding (Preview 1)
The Preview 1 grammar extension binds a contract directly to a function declaration using `contract_clause` in `function_decl`:
```nexa
fn decrement_positive(x: I64) -> I64
with contract {
  requires x > 0;
  ensures result > 0;
}
{
  x - 1
}
```
Preview 1 extension grammar (separate from MVP grammar v0.1):
```ebnf
contract_function_decl = function_signature, contract_clause, block ;
contract_clause = "with", "contract", "{", { contract_item }, "}" ;
contract_item = "requires", expression, terminator | "ensures", expression, terminator ;
```

A contract is part of the same function declaration, not a free-standing declaration. `requires` and `ensures` expressions resolve against the function's parameters and the reserved post-state name `result`. Exactly one contract block may bind to a function. Contract parameters and return type are inherited from that function signature; a mismatch is a grammar/type error. The contract block must occur between the function signature and body. Contracts are Preview 1 and produce `NEXA-FEATURE-0001` if used in MVP mode.

### 4.5 Grammar v0.2 (Preview 1, M3)
ADR-016 extends grammar v0.1 for M3. `design/M3_LANGUAGE_DESIGN.md` section 9 has the complete grammar; its parts become normative here as they are implemented. The compiler reads only v0.2. Every program that is valid in v0.1 keeps its meaning, except that the words below are no longer free.

This part is implemented (M3 slices 1 to 5); names not defined here are those of section 4:
```ebnf
item            = import_decl | function_decl | record_decl | enum_decl | unit_decl | currency_decl ;
unit_decl       = "unit", identifier, { ",", identifier }, ";" ;
currency_decl   = "currency", identifier, { ",", identifier }, ";" ;
record_decl     = "record", identifier, "{", parameter, { ",", parameter }, [ "," ], "}" ;
enum_decl       = "enum", identifier, "{", enum_case, { ",", enum_case }, [ "," ], "}" ;
enum_case       = identifier, [ "(", type, { ",", type }, ")" ] ;
type            = "Bool" | "I64" | "F64" | "String" | "Unit"
                | identifier, [ "<", type_argument, { ",", type_argument }, ">" ] ;
type_argument   = argument_factor, { ( "*" | "/" ), argument_factor } ;
argument_factor = type | integer_literal ;
statement       = let_decl | var_decl | assignment | return_stmt | for_stmt | if_stmt
                | block_stmt | expression_stmt ;
var_decl        = "var", identifier, [ ":", type ], "=", expression, ";" ;
assignment      = identifier, [ "[", expression, [ ",", expression ], "]" | ".", identifier ],
                  "=", expression, ";" ;
for_stmt        = "for", identifier, "in", expression, [ "..", expression ], block ;
if_stmt         = "if", expression, block ;
block_stmt      = ( if_expr | match_expr ), ? next token is not "}" "-" "[" "." "?" ? ;
unary           = [ "-" | "not" ], postfix ;
postfix         = primary, { "[", expression, [ ( ".." | "," ), expression ], "]"
                           | ".", identifier, [ arguments ] | "?" } ;
arguments       = "(", [ expression, { ",", expression } | field, { ",", field } ], ")" ;
field           = identifier, "=", expression ;
match_expr      = "match", expression, "{", arm, { ",", arm }, [ "," ], "}" ;
arm             = pattern, "=>", ( block | expression ) ;
pattern         = "_" | identifier, [ "(", binder, { ",", binder }, ")" ] ;
binder          = "_" | identifier ;
array_literal   = "[", [ expression, { ",", expression }, [ "," ] ], "]" ;
```
`primary` also accepts `array_literal` and `match_expr`. Arguments with names are allowed only directly after an identifier. `Some`, `None`, `Ok`, and `Err` stand where an identifier may be called, read, or matched.

- `var`, `record`, `enum`, `match`, `Some`, `None`, `Ok`, `Err`, `[`, `]`, `?`, `=>`, and `_` are new tokens. None can be used as a name. `unit` and `currency` have a meaning only where an item of the module starts; elsewhere they are ordinary names.
- After a type, `>=` is read as `>` followed by `=`.
- An `if` without `else` is a statement. An `if` with `else` or a `match` that starts a statement needs no semicolon, but a following `-`, `[`, `.`, or `?` continues it as an expression, as in `if a { 1 } else { 2 } - 3`. A semicolon separates them.
- The target of an assignment is a name, one element of a named array or matrix, or one field of a named record, without parentheses.
- A type name that does not exist is no longer a syntax error; see PRD 04 section 4.2.

## 5. Parser input/output contract
**Input:** UTF-8 bytes, canonical relative file path, grammar version, release tier, and host resource limits.  
**Output:** AST, diagnostics, parser version, grammar version, source spans, and stable node IDs.  
**Failure cases:** invalid UTF-8, invalid token, unexpected token, missing terminator, missing brace, duplicate declaration, nesting/file/token/time budget exceeded, unsupported grammar version.  
**Resource limits:** file bytes, token count, nesting depth, syntax-tree height, parse time, and AST node count. Limit values are host configuration and must be recorded in diagnostics (section 5.2).

### 5.1 Source positions (normative)
- `primary_span.start` and `primary_span.end` in diagnostics are zero-based UTF-8 byte offsets into the original file, half-open `[start,end)`.
- `line` and `column` in expected sidecars are one-based; `column` counts Unicode scalar values from the line start, a tab counts as one, and `end_column` is exclusive. LF ends a line; CR in a CRLF pair belongs to the line ending.
- A conformance harness converts byte offsets to line/column using the source bytes before comparing.
- Parsing stops at the first lexical, deferred-feature, or parse error in source order, and reports only that error. A lexical error later in the file does not mask an earlier parse error.
- An unterminated string literal spans from its opening quote to the end of the line or file. An invalid escape spans the backslash and the character after it.
- For an unexpected token, the span is that token. When input ends before a required token, the span is zero-width, immediately after the last non-trivia token.

### 5.2 Resource limits (normative)
Exceeding a limit returns `NEXA-RESOURCE-0001` with `data.limit` and `data.configured_value`.

| Limit | Counts |
|---|---|
| `max_source_bytes` | Bytes in the source file. |
| `max_tokens` | Tokens, excluding comments and end of input. |
| `max_nesting_depth` | Open blocks, parenthesized expressions, `if` conditions, `match` values and arms, call arguments, array elements, indexes, and type arguments. |
| `max_type_size` | Fixed at 10,000: the values that one value of a record or enum contains, where an array counts as one, or the cases of an enum. Checked with the types. |
| `max_type_depth` | Fixed at 64: definitions that use each other. Checked with the types. |
| `max_tree_height` | Height of the syntax tree. A chain such as `a + a + a` is tall without being nested, so this limit is needed in addition to nesting depth. |
| `max_ast_nodes` | Syntax-tree nodes. |
| `max_parse_time_ms` | Elapsed time. Off by default: it makes the outcome depend on the machine, while the other limits bound the work deterministically. |

## 6. Formatter contract
The formatter operates only on syntactically valid source of a supported grammar version. It must preserve all comments in order: a comment on the same line as a preceding token stays attached to that token; any other comment attaches to the next token, or to the end of the file. It must preserve AST meaning, and be idempotent. Formatting invalid or unsupported syntax returns a structured result without writing a partial replacement.

### 6.1 Canonical style
The formatter changes only the whitespace between tokens and at the end of comments. It never adds, removes, or rewrites a token, so redundant parentheses and identifier spelling are kept.

- Lines end with LF, indentation is two spaces per block, and the file ends with one newline.
- `module`, every `use`, every `fn`, every statement, and every tail expression starts a line. One blank line separates a function from whatever precedes it, and the module declaration from the first `use`.
- Declarations of units and currencies may follow each other without a blank line.
- Function and `for` bodies span several lines. A block with neither code nor comments is written `{}`.
- An `if` expression stays on one line when both blocks hold at most a tail expression and it contains no other `if` and no comment. Otherwise each non-empty block spans several lines.
- Binary operators, `->`, and `=` have a space on both sides; `,` and `:` have one after; unary `-`, `.`, `..`, and the inside of parentheses have none.
- Between statements, `use` declarations, and comments, one blank line is kept where the source has one or more. Blank lines at the start or end of a block are removed.
- A comment that interrupts a statement moves the rest of it to a continuation line, indented one level further; `else` is not indented further.
- An `if` without `else` always spans several lines, unless its block is empty.
- Indexes, slices, and type arguments have no spaces inside their brackets or before them.
- An array with a trailing comma has its brackets on separate lines. Its elements start a new line where the source does, so rows of data stay rows. Without a trailing comma, the array stays on one line.
- The fields of a record and the cases of an enum stand on one line, or on one line each if a comma or comment follows the last one or a comment stands between them. Every arm of a `match` starts a line.
- Long lines are not wrapped.

## 7. Parser conformance
- Positive syntax fixtures must parse to the expected AST summary.
- Negative syntax fixtures must match the exact diagnostic code and source span in their expected sidecar.
- Every fixture is listed in `test-vectors/TEST_VECTOR_REGISTRY.json`.
- M1 exit requires deterministic output, formatter idempotence, and bounded fuzz tests.
