# NEXA compiler

Parses, type-checks, formats, and runs single-module programs in grammar v0.2 (PRD 02). `../IMPLEMENTATION_STATUS.md` lists what exists and how it was tested.

## Install

```
cargo install --path compiler/cli --locked
```

Run this from the repository root, and again after a change to the compiler.

## Use

```
nexa                                    start an interactive session
nexa run examples/preview1/consumption.nx   print the value of main
nexa check examples/mvp/arithmetic.nx   look for errors without running
nexa fmt program.nx                     rewrite the file in the standard style
nexa help                               options and exit codes
```

Add `--json` for output that tools can read. PRD 32 section 6 describes the command in full.

## Test

From the repository root, after `cargo fetch --locked` in `compiler/`:

```
python tools/run_checks.py
```

A longer fuzz run, in PowerShell:

```
$env:NEXA_FUZZ_ITERATIONS = 1000000; $env:NEXA_FUZZ_SEED = 2; cargo test --release -p nexa --test fuzz --test oracle
```
