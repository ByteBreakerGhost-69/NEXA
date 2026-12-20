# PRD 12 — Probability, Statistics & Bayesian Computing

## 1. Product decision
Probability and Bayesian modeling are library/runtime capabilities first. The compiler may support useful types and syntax later, but MVP does not include a custom inference engine or a fully verified probabilistic language.

## 2. Core abstractions
`Probability`, `Distribution<T>`, `RandomVariable<T>`, `Sample<T,Design>`, `Likelihood<P>`, `Estimator<P,A>`, `Posterior<P>`, `ConfidenceInterval<T>`, `CredibleInterval<T>`, and simulation result metadata.

## 3. Distribution contract
For each distribution, define support, parameter constraints, PDF/PMF, CDF, quantile availability, moments, sampling algorithm, numerical behavior, RNG interaction, edge cases, and reference tests. Do not claim normalization or moments are statically proved unless proof evidence exists.

## 4. Bayesian interface
Define data, parameters, transforms, target log density, inference algorithm, warmup/sampling settings, convergence diagnostics, posterior predictive checks, and serialization. Support adapters to established systems as a staged option. Stan's documentation is a useful precedent: its language specifies target log density and inference/posterior tools as related but distinct components. References: https://mc-stan.org/docs/reference-manual/index.html and https://mc-stan.org/docs/stan-users-guide/how-stan-works.html.

## 5. Validation
Simulation-based calibration, prior/posterior predictive checks, convergence diagnostics, effective sample size, autocorrelation, chain diagnostics, gradient finite-difference checks where appropriate, and comparison to reference implementations.

## 6. Reproducibility
Record RNG algorithm/version, seed, stream, initialization, inference settings, data snapshot, library versions, hardware and numeric mode. Parallel RNG stream policy must be documented.

## 7. Acceptance criteria
Initial distributions pass support/parameter tests and statistical property checks. Sampling and inference outputs include diagnostics and metadata. Statistical evidence remains distinct from deductive proof. Unsupported algorithms return explicit capability errors.
