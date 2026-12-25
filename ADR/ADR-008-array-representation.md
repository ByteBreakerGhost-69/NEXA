# ADR-008 — Array and data representation

- Status: accepted
- Date: 2026-12-24, accepted by the project owner on 2026-12-25
- Requirement IDs: M0-001, M0-002, TYPE-006; informs TYPE-005, DATA-002, TYPE-010, NUM-004
- Context: M3 adds arrays. Economic data has many observations, missing values, and a few variables that are used one at a time. TYPE-006 requires missing values to be distinct from NaN, and ADR-003 makes every array an independent value.
- Options:
  1. Elements: a typed buffer, or a list of the interpreter's tagged values.
  2. Missing values: a separate bitmap; a marker NaN, as in R; or an optional value in every element.
  3. Matrices: column-major or row-major.
  4. Slices: shared storage or a copy.
- Evaluation criteria: missing distinct from NaN in every operation, memory, speed, exchange with BLAS/LAPACK and columnar files, simplicity.
- Prototype/evidence: `spikes/m3.1-arrays/`; results and their limits are in its `REPORT.md`. The timings were taken on a busy machine. No choice below rests on a small difference.
- Decision:
  1. **Buffer.** An array is one-dimensional and holds elements of one type next to each other: 8 bytes for `F64` and `I64`, one byte for `Bool`. `String` elements are shared references for now.
  2. **Missing values** show in the type: `Array<F64>` has none, and `Array<Option<F64>>` may have some. The latter stores a buffer and a bitmap with one bit per element, set when the value is present. There is no marker value. The place of a missing element holds zero, which no program can observe.
  3. **Matrices** are column-major. `Matrix<F64>` cannot hold missing values, so a program must decide how to treat them before it builds one.
  4. **Slices** of neighboring elements share storage. Everything else, such as a matrix row, is copied. Changing a slice copies at most the slice.
  5. **Limits.** Arrays need a limit on total array memory in PRD 03 section 3.1, because `max_variables` counts an array as one variable.
- Consequences/trade-offs: a type tells whether data can have gaps, which R does not show. Work on single observations is slower than with row-major matrices. A small slice can keep a large array in memory; an implementation may copy it instead, which programs cannot notice. Functions that read a bitmap must handle slices that start inside a word.
- Security/numeric/verification impact: arithmetic never turns "missing" into NaN or back, whatever the optimization level. Contents under missing places must not leak, for example into saved files. External libraries receive only complete buffers.
- Fallback: optional elements for small arrays; row-major copies for libraries or methods that need them.
- Revisit trigger: ADR-013 chooses a library with other layout needs, M7 workloads are dominated by operations on single observations, or categorical and date columns do not fit this form.
- Not decided here: whether the first element has index 0 or 1, the syntax of arrays, and shape checking (TYPE-005). They belong to the M3 language design.
