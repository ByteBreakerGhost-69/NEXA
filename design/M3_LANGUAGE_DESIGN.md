# M3 Language Design — Grammar v0.2

**Status:** accepted on 2026-12-26 (ADR-016). Slices 1 to 5 are implemented: their rules are now in PRDs 02, 03, and 04, which take precedence. The rest is planned.
**Decided by the project owner on 2026-12-25:** the first element has index 0, and `var` declares variables that can change.

`design/grammar_check.py` reads the grammar in section 9 and every example in this file. It checks that each example has exactly one reading.

## 1. Aims
- An economist can write a mean, a growth rate, or a weighted sum without tricks.
- Mistakes that R lets through are errors: arrays of different lengths, unnoticed missing values, mixed currencies.
- Programs that work today keep working and keep their meaning (section 8).

## 2. Variables, loops, and `if`

### Example: growth rates (Preview 1)
```nexa
module preview.growth;

// Growth from one period to the next.
fn growth(level: Array<F64>) -> Array<F64> {
  var out: Array<F64> = [];
  for t in 1..length(level) {
    out = push(out, level[t] / level[t - 1] - 1.0);
  }
  out
}

fn mean(x: Array<F64>) -> F64 { sum(x) / to_f64(length(x)) }

fn main() -> F64 {
  let gdp = [100.0, 104.0, 109.2];
  mean(growth(gdp))
}
```

- `var name = value;` declares a variable that `name = value;` can change. The type stays the same. `let`, parameters, and loop variables cannot change.
- `name[i] = value;` and `name.field = value;` change one part of a `var`. They mean "replace the variable by a copy that differs there", so other variables never change. ADR-003 avoids the actual copy when nothing else uses the old value. The index is evaluated first, then the value.
- A function sees only its own variables, so a change is never visible to its caller.
- `for x in array { }` visits each element in order. The array, like the bounds of a range, is evaluated once, before the first round.
- `if` without `else` is a statement. Its block has type `Unit`.
- `if`, `match`, and `for` statements need no semicolon. Without one, an `if` or `match` statement must have type `Unit`, so a forgotten `return` is an error instead of a lost value. A following `-`, `[`, `.`, or `?` still continues the expression, as it does today, so `if a { 1 } else { 2 } - 3` keeps its meaning.

**Order of evaluation stays left to right.** An `if` inside an expression may assign to a variable that the expression has already read. The earlier read keeps the earlier value. ADR-003 lets the compiler hand a variable's storage over late; it may do so only when nothing assigns to that variable in between.

## 3. Arrays

### Example: variance (Preview 1)
```nexa
module preview.variance;

fn mean(x: Array<F64>) -> F64 { sum(x) / to_f64(length(x)) }

fn variance(x: Array<F64>) -> F64 {
  let deviation = x - mean(x);
  sum(deviation * deviation) / to_f64(length(x) - 1)
}

fn main() -> F64 { variance([2.0, 4.0, 9.0]) }
```
Result: 13.0.

- `[a, b, c]` is an array. All elements have one type. `[]` is allowed only where a type is required, for example after `: Array<F64> =`.
- `a[i]` is one element, and `a[i..j]` the elements from `i` up to but not including `j`. An index outside the array is a run-time error. Negative indexes do not count from the end.
- `+`, `-`, `*`, `/`, `%`, and unary `-` work element by element on two arrays of the same length, or on an array and a single value. **Nothing is recycled:** arrays of different lengths are an error, unlike in R.
- `==` and `!=` compare whole arrays. `<` and the other orderings do not apply to arrays.
- An error in an elementwise operation names the first index where it happened.

Built-in functions; a function in the module with the same name takes precedence:

| Function | Result |
|---|---|
| `length(a)` | Number of elements |
| `push(a, x)` | The array with `x` at the end |
| `repeat(x, n)` | `n` copies of `x` |
| `sum(a)` | Sum in index order, of numbers, quantities, or amounts of one currency; 0 for an empty array |
| `to_f64(n)` | An `I64` as `F64`. An error if `F64` cannot hold it exactly |

`to_f64` was planned for M4. Without it, even a mean cannot be written, so it moves to M3.

## 4. Missing values, `Option`, and `Result`

### Example: missing incomes (Preview 1)
```nexa
module preview.missing;

fn mean_of_known(x: Array<Option<F64>>) -> Option<F64> {
  let known = present(x);
  if length(known) == 0 { None } else { Some(sum(known) / to_f64(length(known))) }
}

fn main() -> F64 {
  let income = [Some(3.0), None, Some(4.0), Some(5.0)];
  let in_thousands = income * 1000.0;
  match mean_of_known(in_thousands) {
    Some(m) => m,
    None => 0.0,
  }
}
```
Result: 4000.0.

- `Option<T>` is `Some(value)` or `None`. A missing observation is `None`; it is never NaN (TYPE-006).
- **Arithmetic with a missing value gives a missing value**, for single values and for arrays. The type still says `Option`, so nothing is hidden.
- Everything else asks for a decision. `sum`, comparisons with `<`, and passing an `Option<F64>` where `F64` is required are errors until the program says what to do:

| Function | Result |
|---|---|
| `present(a)` | The array without its missing elements |
| `count_missing(a)` | How many are missing |
| `fill_missing(a, x)` | The array with `x` in place of missing elements |
| `value_or(o, x)` | The value of an `Option`, or `x` |

### Example: errors as values (Preview 1)
```nexa
module preview.errors;

enum DataError { Empty, TooShort(I64) }

fn mean(x: Array<F64>) -> Result<F64, DataError> {
  if length(x) == 0 { Err(DataError.Empty) } else { Ok(sum(x) / to_f64(length(x))) }
}

fn variance(x: Array<F64>) -> Result<F64, DataError> {
  let deviation = x - mean(x)?;
  if length(x) < 2 {
    return Err(DataError.TooShort(length(x)));
  }
  Ok(sum(deviation * deviation) / to_f64(length(x) - 1))
}

fn main() -> String {
  match variance([5.0]) {
    Ok(_) => "enough data",
    Err(e) => match e {
      Empty => "no data",
      TooShort(_) => "one observation has no variance",
    },
  }
}
```
Result: `one observation has no variance`.

- `Result<T, E>` is `Ok(value)` or `Err(reason)`. `expression?` takes the value, or returns the `Err` from the function at once. It also works for `Option`, and only in a function that returns the same kind. This completes SEM-003: an error keeps its reason, and an absent value is not an error.
- `match` needs an arm for every case; `_` covers the rest. A name inside the parentheses of a pattern is a new variable. A pattern without parentheses is always a case, never a variable, so a misspelled case is an error.
- Arithmetic errors, such as division by zero, still end the program. They are not `Result` values.

## 5. Records and enums

### Example: records (Preview 1)
```nexa
module preview.countries;

record Country { name: String, population: F64, gdp: F64 }

fn income(c: Country) -> F64 { c.gdp / c.population }

fn richest(all: Array<Country>) -> Option<Country> {
  var best: Option<Country> = None;
  for c in all {
    let better = match best {
      None => true,
      Some(b) => income(c) > income(b),
    };
    if better { best = Some(c); }
  }
  best
}

fn main() -> String {
  let all = [
    Country(name = "A", population = 10.0, gdp = 300.0),
    Country(name = "B", population = 5.0, gdp = 200.0),
  ];
  match richest(all) {
    Some(c) => c.name,
    None => "none",
  }
}
```
Result: `B`.

- A record is built with the name of every field. Fields are read with `.`.
- An enum lists its cases, and a case may carry values. A case is written with its enum, as in `DataError.Empty`, except in patterns, where the enum is known.
- Two records or enum values are equal when all their parts are. A type cannot contain itself.
- Arrays of records are stored one record after another. Large data sets should use one array per variable; tables arrive in M7.

## 6. Units, currencies, probabilities

### Example: units (Preview 1)
```nexa
module preview.harvest;

unit Kilogram, Hectare;

fn per_area(
  harvest: Quantity<F64, Kilogram>,
  area: Quantity<F64, Hectare>
) -> Quantity<F64, Kilogram / Hectare> {
  harvest / area
}

fn main() -> F64 {
  let result = per_area(Kilogram(5200.0), Hectare(2.0));
  result / (Kilogram(1.0) / Hectare(1.0))
}
```
Result: 2600.0.

- `unit` declares units. `Kilogram(5200.0)` makes a quantity, and an array becomes one with `values * Kilogram(1.0)`.
- `+`, `-`, and comparisons need the same unit (TYPE-003). `*` and `/` combine units, and a unit that cancels completely leaves a plain number. This is also how a unit is removed.
- NEXA knows no scales. `Meter` and `Kilometer` are unrelated until the program converts with a factor such as `Meter(1000.0) / Kilometer(1.0)`.
- Units exist only during checking. They cost no memory and no time.

### Example: currencies (Preview 1)
```nexa
module preview.exchange;

currency USD, IDR;

fn main() -> Currency<IDR> {
  let rate = ExchangeRate(
    from = USD(1.0),
    to = IDR(16000.0),
    date = Date(2026, 12, 24),
    source = "example, not a real rate"
  );
  convert(USD(25.0), rate)
}
```
Result: 400000.0 IDR.

- `Currency<USD>` and `Currency<IDR>` cannot be added or compared. An amount can be multiplied or divided by an `F64`, and two amounts of one currency give a plain ratio.
- `convert` also works on arrays of amounts. Only `convert` changes a currency. It needs a rate with a date and a source (TYPE-004) and works only in the direction of the rate.
- Amounts are `F64`, so they are not exact to the cent. Exact decimal amounts are not part of M3.
- An amount has no date. NEXA makes the date of a rate visible but cannot tell whether it is the right one.

### Example: probabilities (Preview 1)
```nexa
module preview.probability;

fn odds(p: Probability) -> F64 {
  let x = to_f64(p);
  x / (1.0 - x)
}

fn main() -> F64 { odds(Probability(0.75)) }
```
Result: 3.0.

- `Probability(x)` accepts 0 to 1, including both ends (TYPE-012). A literal outside this range is found by the checker, any other value when the program runs. NaN is rejected.
- Probabilities have no arithmetic, because a sum can leave the range. `to_f64` gives the number.

## 7. Shapes and matrices

### Example: a matrix (Preview 1)
```nexa
module preview.demean;

fn main() -> Array<F64> {
  let x: Matrix<F64, 3, 2> = Matrix(columns = [[1.0, 1.0, 1.0], [2.0, 4.0, 9.0]]);
  let price = column(x, 1);
  price - sum(price) / to_f64(row_count(x))
}
```
Result: `[-3.0, -1.0, 4.0]`.

- A size may be part of the type: `Array<F64, 3>`, or `Matrix<F64, 3, 2>` with 3 rows and 2 columns. Without it, the size is known only at run time.
- Two sizes that are both known and differ are an error in the checker. When a size is known only at run time, the same rule is checked there (TYPE-005).
- An array literal has a known length. A `var` without a type forgets it, because `push` may change it. Two branches with different lengths give an array without a known length.
- `Matrix(columns = ...)` takes one array per variable. `m[i, j]` is one element, `column(m, j)` a column, and `multiply(a, b)` the matrix product. `row_count` and `column_count` give the sizes.
- `+` and `-` work element by element, and `*` and `/` only with a single value. `*` between two matrices is an error that names `multiply`, because readers disagree about what it should mean.
- A matrix cannot hold missing values (ADR-008).

## 8. What changes for existing programs
- Every program that passes `nexa check` today has the same meaning in v0.2, with one exception: `match`, `Some`, `None`, `Ok`, and `Err` can no longer be names of variables or functions. `unit` and `currency` stay ordinary names, because they are special only where a declaration can start.
- Some errors change. Assigning to a `let` is no longer a syntax error but `NEXA-BIND-0001`. An unknown type name such as `Quantity` in v0.1 is now resolved, so a misspelled type is `NEXA-NAME-0001`.
- The compiler reads only v0.2. The MVP vectors are run again under it; those whose expected error changes get a new sidecar and keep their old one in Git history.

Types are resolved where they are needed: `[]`, `None`, `Ok(x)`, and `Err(e)` take their type from the place that requires one. If there is none, the program must state the type.

## 9. Grammar v0.2
Lexical rules are those of PRD 02, with five new tokens: `[`, `]`, `?`, `=>`, and `_`. After a type, `>=` is read as `>` followed by `=`.

```ebnf
module          = "module", qualified_name, ";", { item } ;
item            = import_decl | function_decl | record_decl | enum_decl | unit_decl | currency_decl ;
import_decl     = "use", qualified_name, [ "as", identifier ], ";" ;
function_decl   = "fn", identifier, "(", [ parameter, { ",", parameter } ], ")", "->", type, block ;
parameter       = identifier, ":", type ;
record_decl     = "record", identifier, "{", parameter, { ",", parameter }, [ "," ], "}" ;
enum_decl       = "enum", identifier, "{", enum_case, { ",", enum_case }, [ "," ], "}" ;
enum_case       = identifier, [ "(", type, { ",", type }, ")" ] ;
unit_decl       = "unit", identifier, { ",", identifier }, ";" ;
currency_decl   = "currency", identifier, { ",", identifier }, ";" ;
qualified_name  = identifier, { ".", identifier } ;

type            = "Bool" | "I64" | "F64" | "String" | "Unit"
                | identifier, [ "<", type_argument, { ",", type_argument }, ">" ] ;
type_argument   = argument_factor, { ( "*" | "/" ), argument_factor } ;
argument_factor = type | integer_literal ;

block           = "{", { statement }, [ expression ], "}" ;
statement       = let_decl | var_decl | assignment | return_stmt | for_stmt | if_stmt
                | block_stmt | expression_stmt ;
let_decl        = "let", identifier, [ ":", type ], "=", expression, ";" ;
var_decl        = "var", identifier, [ ":", type ], "=", expression, ";" ;
assignment      = identifier, [ "[", expression, [ ",", expression ], "]" | ".", identifier ],
                  "=", expression, ";" ;
return_stmt     = "return", [ expression ], ";" ;
for_stmt        = "for", identifier, "in", expression, [ "..", expression ], block ;
if_stmt         = "if", expression, block ;
block_stmt      = ( if_expr | match_expr ), ? next token is not "}" "-" "[" "." "?" ? ;
expression_stmt = expression, ";" ;

expression      = logical_and, { "or", logical_and } ;
logical_and     = comparison, { "and", comparison } ;
comparison      = additive, [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ), additive ] ;
additive        = multiplicative, { ( "+" | "-" ), multiplicative } ;
multiplicative  = unary, { ( "*" | "/" | "%" ), unary } ;
unary           = [ "-" | "not" ], postfix ;
postfix         = primary, { "[", index, "]" | ".", identifier, [ arguments ] | "?" } ;
index           = expression, [ ( ".." | "," ), expression ] ;
primary         = integer_literal | float_literal | string_literal | "true" | "false"
                | identifier, [ arguments ] | "(", expression, ")" | array_literal
                | if_expr | match_expr ;
arguments       = "(", [ expression, { ",", expression } | field, { ",", field } ], ")" ;
field           = identifier, "=", expression ;
array_literal   = "[", [ expression, { ",", expression }, [ "," ] ], "]" ;
if_expr         = "if", expression, block, "else", block ;
match_expr      = "match", expression, "{", arm, { ",", arm }, [ "," ], "}" ;
arm             = pattern, "=>", ( block | expression ) ;
pattern         = "_" | identifier, [ "(", binder, { ",", binder }, ")" ] ;
binder          = "_" | identifier ;
```

## 10. New diagnostics
| Code | Meaning |
|---|---|
| `NEXA-INDEX-0001` | Index or slice outside the array |
| `NEXA-SHAPE-0001` | Lengths or matrix sizes do not fit; found by the checker or at run time |
| `NEXA-RANGE-0001` | Value outside its type's range, such as `Probability(1.1)` or `Date(2026, 2, 30)` |
| `NEXA-BIND-0001` | Assignment to something that is not a `var` |
| `NEXA-TYPE-0006` | The type cannot be determined, for example `let a = [];` |
| `NEXA-TYPE-0007` | A `match` does not cover every case, or covers one twice |

`NEXA-TYPE-0003` (units) and `NEXA-TYPE-0004` (currencies) are already registered. A mismatch inside a type names the part that failed: for `Array<Option<F64>>` against `Array<F64>`, the message says that the element may be missing and where each type comes from (TYPE-011).

## 11. Limits
- Array operations repeat work without a loop. Each element they handle counts as one iteration of `max_loop_iterations`; otherwise that limit would no longer bound a run.
- A new limit, `max_data_bytes`, bounds the memory of all arrays, records, and cases, counted from their number, lengths, and element sizes, so that the outcome does not depend on the machine.
- A copy that ADR-003 requires is not counted. A program can still be slow within its limits.

## 12. Beyond the catalog
Six M3 requirements exist: TYPE-003, 004, 005, 006, 011, and 012. The roadmap also names records, enums, and arrays, but no requirement describes them. These were added to PRD 36 on 2026-12-26, all PREVIEW_1, M3, and MUST:

| ID | Requirement |
|---|---|
| SEM-010 | `var` and assignment change only the function's own variables and never another value |
| TYPE-013 | Arrays hold one element type; indexing and elementwise operations are checked |
| TYPE-014 | `Option`, `Result`, and `match` make absence and failure explicit, and every case is covered |
| TYPE-015 | Records and enums are distinct named types |
| RT-006 | Array work and memory are bounded by counted limits |

## 13. Left out of M3
| Not included | Consequence, or what to do instead |
|---|---|
| Prices such as USD per kilogram | Remove the unit first: `USD(2.0) * (weight / Kilogram(1.0))`. This is the first candidate to add later |
| `print`, files, data import | Programs still return one value; import is planned for M7 |
| `log`, `exp`, and other functions | M4 |
| `while` | Loops stay bounded |
| User-written generic functions, functions as values | A function works on one type |
| Dates with arithmetic, time series, frequencies | `Date` only labels a rate |
| Joining or ordering text | As today |

## 14. Order of work
Each slice ends with tests, a commit, and a review, as in M1 and M2.

1. `var`, assignment, `if` without `else`, arrays, `for` over arrays, last-use hand-over, limits. Function calls get special attention, because the ADR-003 prototype did not cover them.
2. `Option`, `Result`, `match`, `?`, records, and enums. Completes SEM-003.
3. Missing values in arrays, with the ADR-008 bitmap.
4. Units, currencies, dates for rates, and probabilities.
5. Sizes in types, and matrices.
6. Random testing against a second evaluator, documentation, and exit review.
