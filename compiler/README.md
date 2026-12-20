# NEXA compiler

Front end for grammar v0.1 (PRD 02). It parses, type-checks, formats, and runs single-module programs; see `../IMPLEMENTATION_STATUS.md`.

```
cargo run -- parse ../examples/mvp/arithmetic.nx   # syntax tree or diagnostic, as JSON
cargo run -- check ../examples/mvp/arithmetic.nx   # typed program (HIR) or diagnostic, as JSON
cargo run -- run ../examples/mvp/arithmetic.nx     # result or diagnostic, as JSON
cargo run -- fmt ../examples/mvp/arithmetic.nx     # formatted source; the file is not changed
cargo test
```

A longer fuzz run, in PowerShell:

```
$env:NEXA_FUZZ_ITERATIONS = 1000000; $env:NEXA_FUZZ_SEED = 2; cargo test --release --test fuzz
```

Exit codes: 0 success, 1 source diagnostic, 2 usage or I/O error. This command is a development harness, not the command line of PRD 32.
