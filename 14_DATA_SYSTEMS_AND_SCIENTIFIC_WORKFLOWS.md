# PRD 14 — Data Systems, Ingestion, Transformations & Scientific Workflows

## 1. Objective
Provide typed, inspectable, reproducible data workflows for empirical research, simulations, and AI datasets.

## 2. Data abstractions
Typed tables, columns, arrays, tensors, time series, panel data, null/missing values, schemas, provenance metadata, lazy/eager query plans, transformation lineage, streaming/chunked data.

## 3. Data ingestion
- Prioritize CSV and a columnar interchange format.
- Add databases through capability-controlled adapters.
- Schema inference must be previewable and overridable.
- Type inference reports ambiguity and potential data loss.
- Record encoding, locale, date parsing, null-token policy, and units where available.
- Untrusted data parsing must not execute embedded code or expressions.
- Large files support streaming/chunked ingestion where feasible.

## 4. Transformation semantics
Every transformation has input/output schema and lineage. Joins declare keys and expected cardinality where possible. Time operations declare calendar, timezone, and frequency assumptions. Aggregations declare missing-value and numeric reduction policy. Lazy query plans are inspectable and can be materialized explicitly.

## 5. Data quality
Checks include type, range, uniqueness, null, referential, temporal continuity, and selected distribution diagnostics. Reports state the snapshot checked. Validation is evidence about conformity to declared rules, not proof that source data is true.

## 6. Privacy and governance
Support local-only workflows, data classification labels, secret redaction in logs, and user-controlled data export. Do not transmit datasets to external AI services unless explicitly authorized.

## 7. Acceptance criteria
Import includes schema preview and explicit parsing policy. Transformations retain lineage. Join/time-series edge cases are tested. Large-data benchmarks include memory use. Validation reports are exportable and reproducible.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| DATA-005 | MUST | Import records encoding, locale, date parsing, null token, and schema decision. | Fixtures for ambiguous dates, malformed rows, and null encodings. |
| DATA-006 | SHOULD | Every transformation emits a lineage node with parent IDs and parameters. | Lineage graph snapshot tests. |
