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

These IDs are references to PRD 36; PRD 36 is the sole normative source. Legacy local IDs are mapped in `ID_MIGRATION_MAP_v4.1.md`.

## 4. Coercion rules
No implicit conversion may lose precision, change unit/currency/frequency, erase missingness, change ownership, or alter device layout. The exact lossless widening lattice is frozen by ADR before implementation. Unknown coercions are rejected rather than guessed.

## 5. Unit and currency distinction
Physical/economic dimensions such as time may be composed under the bounded unit algebra. Currency is a domain identity with code and valuation context, not a physical dimension. USD and IDR are distinct currency types. Conversion requires an explicit dated exchange-rate observation with source and direction. A currency mismatch diagnostic must say **incompatible currencies**, not incompatible dimensions.

## 6. Shape rules
Static shape mismatch is rejected at compile time. Dynamic shape mismatch is checked at runtime. Broadcasting requires a declared rule and cannot silently allocate a large copy. Shape metadata is carried through the relevant IR tier.

## 7. Proof-state rules
An assumption is not a check; a runtime check is not a proof; a proof can only be introduced by a trusted verification path. Ordinary casts and constructors cannot manufacture `Proven` values. Proof-state wrappers are not part of MVP.

## 8. Acceptance criteria
M2 rejects MVP primitive mismatches and implicit lossy conversions. Preview test vectors cover units, currencies, shapes, missingness, and proof-state transitions. Every advanced type is labeled with its tier and is not claimed to parse/run in MVP.
