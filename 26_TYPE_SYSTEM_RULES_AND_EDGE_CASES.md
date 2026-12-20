# Technical Appendix 26 — Type System Rules, Inference & Edge Cases

## 1. Subtyping and coercion policy
Do not assume unrestricted implicit numeric coercion. Define a conversion lattice and require explicit conversion when it can lose precision, change units, alter currency, narrow a shape, or discard missingness information.

## 2. Missing values
Missingness is not equivalent to NaN. A nullable observation should use an explicit option/missing wrapper. Statistical procedures must declare their missing-data policy: reject, listwise deletion, pairwise handling, imputation, or method-specific treatment.

## 3. Units
Addition/subtraction require compatible dimensions and compatible scales or an explicit conversion. Multiplication/division compose dimensions. A unit cast cannot change the underlying physical/economic value without conversion logic.

## 4. Currency
`Currency<USD>` and `Currency<IDR>` are distinct. Conversion requires exchange-rate observation, timestamp/date, source, and direction. A current spot rate must not be silently applied to historical data.

## 5. Time and frequency
A quarterly series and monthly series are distinct frequency types. Converting requires explicit aggregation, interpolation, or resampling policy. Calendar alignment and time zones must be represented where applicable.

## 6. Matrix and tensor shapes
Static dimensions are checked at compile time. Dynamic dimensions produce runtime shape checks. Broadcasting must have a documented rule and explicit allocation behavior. Device/layout metadata is preserved or converted explicitly.

## 7. Refinement lifecycle
- `Unrefined<T>`: ordinary value.
- `Checked<T, Predicate>`: runtime predicate passed for a particular value.
- `Proven<T, Predicate>`: checker established a property under listed assumptions.
- `Assumed<T, Predicate>`: caller supplied a premise.
The exact public syntax may change; these states cannot be conflated.

## 8. Generic constraints
Trait constraints must be decidable under documented rules. Avoid silently assuming algebraic laws from method names. If a numeric algorithm requires associativity, commutativity, differentiability, or positivity, the requirement must be represented in its API/contract.

## 9. Inference boundaries
Inference should be predictable and local. Public package signatures should annotate key domain types. Error output must show the constraint chain that caused failure, not only “type mismatch.”

## 10. Required edge-case tests
- Zero-length and singleton arrays.
- Empty samples and degrees-of-freedom limits.
- Integer overflow.
- NaN vs missing.
- Currency conversion with unavailable date.
- Non-monotonic time index.
- Zero/negative variance.
- Degenerate covariance matrix.
- Dynamic tensor shape mismatch.
- Conversion that loses precision.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| TYPE-010 | MUST | Missing values are not silently coerced to NaN or dropped observations. | Missingness negative tests. |
| TYPE-011 | SHOULD | Type diagnostics include the chain of failed generic/refinement constraints. | Diagnostic fixture tests. |
