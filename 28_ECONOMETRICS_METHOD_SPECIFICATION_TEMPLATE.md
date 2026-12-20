# Technical Appendix 28 — Econometrics Method Specification Template

Every official estimator must ship a method specification using this template.

## 1. Method identity
Name, package/version, method family, supported data structures, maintainer, implementation reference.

## 2. Mathematical definition
Define estimand/parameter, objective function or moment conditions, estimator formula, and any normalization. Clearly distinguish the estimand from the estimator.

## 3. Input contract
Required outcome/regressor/instrument/time/entity columns, supported numeric types, sample-size requirements, missing-data rules, weight semantics, and data-key constraints.

## 4. Assumptions
List identification assumptions, regularity conditions, distributional assumptions, exogeneity conditions, time-series assumptions, and any finite-sample caveats. Each assumption is labeled as user-declared, data-checked, diagnostically assessed, or theoretically required.

## 5. Inference
Specify standard-error estimator, clustering dimensions, degrees-of-freedom correction, test distribution, confidence interval construction, and multiple-testing handling.

## 6. Numerical requirements
Matrix conditioning, solver tolerance, convergence criteria, precision support, singularity behavior, and expected error tolerance.

## 7. Diagnostics
Convergence, residual summaries, leverage/influence, collinearity, weak-instrument indicators, serial-correlation checks, heteroskedasticity checks, sensitivity analysis, and method-specific diagnostics.

## 8. Output schema
Estimate, standard error, covariance, test statistic, p-value/interval where applicable, sample size, dropped rows, convergence status, assumptions, warnings, provenance, and software version.

## 9. Validation plan
Reference datasets, independent implementation comparison, synthetic data with known parameters, edge cases, Monte Carlo properties where suitable, and tolerance justification.

## 10. Interpretation warning
The software computes a method under supplied assumptions. It does not certify that assumptions hold in the real world or that an interpretation is causally valid.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| ECON-005 | MUST | Every estimator distinguishes estimand from estimator and records sample construction. | Method spec review and test fixture. |
| ECON-006 | MUST | Every estimator reports non-convergence, singularity, or unsupported inference explicitly. | Failure fixture tests. |
