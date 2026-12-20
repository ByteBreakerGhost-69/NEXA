# PRD 42 — Numeric Conformance & Performance Benchmark Protocol

## 1. Separate correctness from speed
A candidate must pass correctness and numeric acceptance first. Speed cannot compensate for violated contracts, unstable results, or missing diagnostics.

## 2. Benchmark record schema
Record: benchmark ID, commit, compiler/backend versions, target triple, hardware/driver, OS, flags, numeric mode, algorithm, input shape/dataset hash, precision, warmup, repetition count, summary statistics, memory, transfer time, error metric, baseline version, and notes.

## 3. Fair comparison rules
- Use equivalent algorithms and mathematical definitions.
- Match data types, precision, thread counts, and hardware conditions or disclose differences.
- Separate compile time from runtime.
- Include data transfer and allocation costs for GPU.
- Run enough repetitions to characterize variance.
- Avoid cherry-picked datasets or single-run claims.
- Retain raw results and scripts.

## 4. Required benchmark groups
Compiler startup/compile time; scalar operations; array transforms; matrix factorization/multiplication; OLS/2SLS where implemented; time-series transforms; data import/join; CPU parallel; GPU kernel + transfer; JIT warm/cold; memory overhead.

## 5. Baselines
Use established native and scientific tools only where workload equivalence is defensible. Baseline choices and versions must be recorded in ADR and benchmark report. Never use a generic “Rust is X faster” claim from a tiny unrelated test.

## 6. Acceptance criteria
Benchmarks run from documented scripts. Results include numeric error and performance. No claim is published without a reproducible record and independent review.
