# PRD 20 — Testing, Benchmarks & Release Quality

## 1. Test pyramid
Unit tests; grammar golden tests; AST/IR golden tests; semantic tests; type positive/negative tests; property-based tests; fuzzing; differential numeric tests; proof-checker adversarial tests; runtime integration tests; GPU capability tests; domain reference tests; agent protocol security tests; documentation compilation tests.

## 2. Required per-feature test record
Each requirement must list: test ID, preconditions, input fixture, command, expected output/status, failure class, tolerance/assumption, target platform, and evidence artifact. Tests that are not implemented are marked planned—not passed.

## 3. Golden tests
- Parser: source→AST and diagnostics.
- Type checker: source→type results/errors.
- Contracts: source→obligation set and states.
- IR: source→HIR/MIR schema snapshots.
- Agent protocol: request→response JSON fixtures.
Golden updates require review because they can mask changed semantics.

## 4. Differential and scientific tests
Compare supported numerical functions to independent implementations/reference datasets. Document algorithm, version, data source, precision, tolerance, sample definition, and expected limitations. For econometrics, use synthetic data with known coefficients and real reference fixtures. For probability, use distributional property tests and simulation diagnostics.

## 5. Benchmark rules
Record hardware, OS/driver, compiler/backend version, build flags, numeric mode, dataset, algorithm, input size, warmup, repetition count, distribution/statistics, memory, power/transfer where measured, and correctness/error metrics. Compare equivalent algorithms and precision. Never report “Rust parity” from a single microbenchmark.

## 6. CI gates
Every change: format, build, unit, parser/type tests. Relevant changes: fuzz, differential, proof, integration, security, GPU. Nightly: longer fuzz/property suites and reproducibility runs. Release: complete applicable suite and known limitations report.

## 7. Release blockers
Critical correctness/security bug; missing semantics for supported feature; fabricated/missing proof evidence; unstable numeric behavior outside declared tolerances; unsupported compatibility change; unreviewed dependency/license issue; benchmark claim without reproducible method.

## 8. Acceptance criteria
CI publishes machine-readable results and test artifacts. Hardware tests are marked skipped with reason when unavailable. Release record identifies tested commit, toolchain, test matrix, known issues, and evidence category.
