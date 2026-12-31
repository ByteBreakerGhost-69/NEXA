# ADR-004 — Numeric semantics of the MVP

- Status: accepted
- Date: 2026-12-20 (proposed and accepted by the project owner)
- Requirement IDs: SEM-002, NUM-001, TYPE-002, M0-002; informs NUM-002, BACK-002
- Context: PRD 03 left several rules open, and M2 cannot be completed without them. PRD 13 asks for the default numeric mode to be fixed first.
- Options:
  1. Integer division rounding toward zero, as in C, Rust, and Java. `%` takes the sign of the dividend.
  2. Integer division rounding down, as in Python `//` and R `%/%`. `%` takes the sign of the divisor.
- Evaluation criteria: no silent surprises, agreement with established numeric standards, cost and risk in both backends.
- Prototype/evidence: `spikes/m0.2-backend/` ran option 1, overflow checks, and IEEE 754 F64 with the same results on Cranelift and LLVM. Option 2 was not prototyped; it needs a correction step after the machine instruction.
- Decision:
  1. **Mode.** `strict` is the only mode in the MVP. Operations are not reordered, fused, or approximated.
  2. **I64 `+`, `-`, `*`, unary `-`.** A result outside the I64 range is `NEXA-ARITH-0001`.
  3. **I64 `/` and `%`.** `/` rounds toward zero and `%` takes the sign of the dividend, so `(a / b) * b + a % b == a`. A zero divisor is `NEXA-ARITH-0002`. The minimum value divided by -1 is `NEXA-ARITH-0001`; its remainder is 0.
  4. **F64.** IEEE 754 binary64, rounding to nearest with ties to even. Overflow gives an infinity, invalid operations give NaN, and signed zeros are kept. None of these is an error. `NaN == NaN` is false and `NaN != NaN` is true; the ordering comparisons with NaN are false.
  5. **`%` on F64** is rejected with `NEXA-TYPE-0001`. Its variants differ between languages, so it belongs in a library with an explicit name.
  6. **Conversions.** There are no implicit conversions, including from I64 to F64, which is inexact above 2^53. F64 where I64 is required is `NEXA-TYPE-0002`; other mismatches are `NEXA-TYPE-0001`. Explicit conversions arrived with `to_f64` in M3 and `to_i64` in M4: exact, or an error.
  7. **Literals.** An I64 literal must be at most 9223372036854775807. The literal 9223372036854775808 is also allowed as the direct operand of unary `-`. An F64 literal rounds to the nearest value and must be finite. A violation is the new code `NEXA-TYPE-0005`, at the literal.
- Consequences/trade-offs: `7 / 2` is 3, unlike in R and Python, where `/` gives 3.5; documentation for economists must say so early. `-7 / 2` is -3, while rounding down gives -4. Writing `1.0` instead of `1` for F64 values is required.
- Security/numeric/verification impact: every I64 operation has one defined outcome, which keeps the later proof subset simple. Backends must guard operations they leave undefined.
- Fallback: option 2 can replace rule 3 before the first release without changing the grammar.
- Revisit trigger: user trials show that integer division misleads economists, or M4 introduces explicit conversions and further modes.
