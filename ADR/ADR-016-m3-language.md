# ADR-016 — Language of M3

- Status: accepted
- Date: 2026-12-25, accepted by the project owner on 2026-12-26
- Requirement IDs: TYPE-003, TYPE-004, TYPE-005, TYPE-006, TYPE-011, TYPE-012, SEM-003, M0-002; adds SEM-010, TYPE-013, TYPE-014, TYPE-015, RT-006; informs SEM-009, NUM-001
- Context: M3 adds arrays, records, enums, missing values, units, currencies, and matrix sizes. Users meet these choices in every program, and changing them later breaks programs. `design/M3_LANGUAGE_DESIGN.md` describes the whole language with examples.
- Options:
  1. First index: 0, as in Python; or 1, as in R, Stata, and MATLAB. The project owner chose 0 on 2026-12-25.
  2. Collecting values in a loop: variables that can change (`var`); or loops that return a value. The project owner chose `var` on 2026-12-25.
  3. Arrays of different lengths: an error; or repeating the shorter one, as R does.
  4. Missing values in arithmetic: the result is missing and its type says so; or every operation must unwrap them first.
  5. `*` between matrices: an error that names `multiply`; elementwise, as in R; or the matrix product, as in MATLAB.
- Evaluation criteria: mistakes become errors, familiarity for economists, few rules, no change of meaning for programs of v0.1.
- Prototype/evidence: `design/grammar_check.py` reads the proposed grammar and finds exactly one parse for each of the 9 example programs, for all 39 MVP programs without syntax errors, and for 3,000 random sentences. It detected four ambiguities that were added on purpose. The absence of others is not proved. Types and execution rules were checked by reading only; the numeric results of the examples were recomputed separately in Python.
- Decision: grammar v0.2 and the rules of the design document. In short: index from 0; `var` for change inside one function; no recycling of arrays; arithmetic keeps missing values visible in the type; `match` must cover every case; units and currencies cannot be mixed; sizes are checked by the checker where known and at run time otherwise; `*` between matrices is an error.
- Consequences/trade-offs: users of R, Stata, and MATLAB must get used to index 0, and a wrong index inside the array is not detected. `match`, `Some`, `None`, `Ok`, and `Err` become reserved. Prices such as USD per kilogram cannot be typed yet. `to_f64` moves from M4 to M3, which amends ADR-004. Assignment inside an expression limits when ADR-003 may hand storage over; the design states the rule.
- Security/numeric/verification impact: array operations count toward `max_loop_iterations`, and `max_array_bytes` bounds memory, so runs stay bounded. A changed variable is visible only in its own function, which keeps functions pure for the M5 proof subset; loops with `var` will need invariants there.
- Fallback: a slice of M3 can be left out or postponed without changing the others, except that all depend on slice 1.
- Revisit trigger: trials show frequent off-by-one mistakes or trouble with missing values, or a slice finds a rule that cannot be implemented as written.
