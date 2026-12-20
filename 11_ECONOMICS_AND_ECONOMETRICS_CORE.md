# PRD 11 — Economics & Econometrics Library

## 1. Product decision
Economics and econometrics functionality is delivered primarily as **official typed libraries**, not as a large collection of compiler intrinsics or new grammar keywords. The compiler provides types, arrays, units, contracts, and runtime support needed by those libraries.

## 2. Library layers
- `nexa.economics`: economic quantities, currency/time context, index numbers, growth rates, accounting identities, scenario types.
- `nexa.data`: time series, panel, cross-sectional data, schema, missingness, provenance.
- `nexa.linalg`: matrix decompositions, solves, condition estimates, numerically stable primitives.
- `nexa.stats`: descriptive statistics, distributions, tests, interval construction.
- `nexa.econometrics`: estimators, covariance estimators, model diagnostics, causal-design utilities, reporting.

## 3. Method maturity
- **A0:** descriptive statistics, OLS, WLS, common covariance estimators, confidence intervals, basic lag/difference/time-series transforms.
- **A1:** fixed effects, random effects, clustered covariance, 2SLS, bootstrap, selected ARIMA features.
- **A2:** difference-in-differences, event studies, regression discontinuity utilities, Bayesian econometrics, state-space and structural models.
No advanced method is included until its estimator contract, test corpus, and independent reference comparison exist.

## 4. Required method specification
Every estimator uses Appendix 28 and records estimand, estimator, formula, assumptions, input schema, sample construction, missingness policy, inference/SE method, numerical requirements, diagnostics, convergence, output schema, reference implementation, and known limitations.

## 5. Scientific boundaries
- An estimator output is not automatically causal.
- Identification assumptions remain explicit premises; diagnostics cannot prove them true.
- P-values, confidence intervals, and posterior probabilities are not formal correctness proofs.
- Data cleaning, filtering, deflation, seasonal adjustment, and outlier treatment must be inspectable transformations.
- Model reports must include dropped observations and reasons.

## 6. Interoperability strategy
Benchmark and evaluate existing numerical/econometric libraries rather than reimplementing everything immediately. Use FFI or data interchange adapters when suitable. A method may start as a wrapper if it has clear typed semantics, versioning, and test coverage.

## 7. Acceptance criteria
Each A0 method has mathematical specification, synthetic known-parameter tests, real reference fixture, edge-case tests, tolerance rationale, and complete result metadata. A method without those artefacts remains experimental.
