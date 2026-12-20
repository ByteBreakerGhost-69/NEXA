# NEXA compiler

Front end for grammar v0.1 (PRD 02). It parses a module and prints its syntax tree or a diagnostic as JSON. There is no formatter, type checker, or interpreter yet; see `../IMPLEMENTATION_STATUS.md`.

```
cargo run -- ../examples/mvp/arithmetic.nx
cargo test
```

Exit codes: 0 parsed, 1 source diagnostic, 2 usage or I/O error. This command is a development harness, not the command line of PRD 32.
