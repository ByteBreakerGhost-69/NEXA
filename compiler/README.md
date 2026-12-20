# NEXA compiler

Front end for grammar v0.1 (PRD 02). It parses and formats modules. There is no type checker or interpreter yet; see `../IMPLEMENTATION_STATUS.md`.

```
cargo run -- parse ../examples/mvp/arithmetic.nx   # syntax tree or diagnostic, as JSON
cargo run -- fmt ../examples/mvp/arithmetic.nx     # formatted source; the file is not changed
cargo test
```

Exit codes: 0 success, 1 source diagnostic, 2 usage or I/O error. This command is a development harness, not the command line of PRD 32.
