# Technical Appendix 32 — CLI & Project Manifest Specification

## 1. CLI command groups
- `nexa init`: create project skeleton.
- `nexa check`: parse/type/effect/contract pre-check without producing final artifact.
- `nexa build`: compile project.
- `nexa run`: execute supported artifact.
- `nexa test`: run unit/integration tests.
- `nexa verify`: run configured proof checks.
- `nexa fmt`: format source.
- `nexa doc`: generate documentation.
- `nexa profile`: capture profile.
- `nexa bench`: run benchmark suite.
- `nexa env`: report compiler/target/runtime environment.
All commands need `--json` for structured agent consumption and stable exit-code policy.

## 2. Project manifest
Candidate manifest fields:
- project name and version;
- minimum/maximum compiler compatibility;
- source roots and module paths;
- dependencies and features;
- default target;
- numeric mode defaults;
- verification policy;
- allowed capabilities;
- build/test/benchmark targets.

## 3. Exit codes
Define stable categories for success, source error, type error, verification failure, test failure, configuration error, dependency error, permission denied, runtime failure, and internal compiler failure.

## 4. Logging
Human-friendly output by default; machine-readable JSON on request. Secrets are redacted. Logs include compiler version and target. Do not print misleading success when a subcommand partially failed.

## 5. Acceptance criteria
Fresh project can be initialized, checked, built, run, and tested from CLI. JSON schema is documented. Exit codes are stable and tested.

## 6. MVP command line (normative)
The project owner requested a usable command line with the MVP, ahead of CLI-001 and CLI-002 in M14. It covers single files only: no manifest, project creation, build, or packages.

| Command | Effect |
|---|---|
| `nexa run FILE` | Runs the program and prints the value of `main` |
| `nexa check FILE...` | Reports syntax, name, and type errors |
| `nexa fmt FILE...` | Rewrites files in the standard style. `--check` only reports; `--stdout` prints instead |
| `nexa parse FILE` | Prints the syntax tree as JSON |

`--json` prints one line of JSON per file, described by `schemas/cli-output.schema.json`. `--limit NAME=NUMBER` changes a limit of PRD 02 section 5.2 or PRD 03 section 3.1. `FILE` may be `-` for standard input. Values go to standard output and messages to standard error.

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Syntax or name error, or a file not in the standard style with `fmt --check` |
| 2 | Wrong usage or configuration |
| 3 | Type error |
| 4 | Run-time error or execution limit |
| 5 | A file cannot be read or written |
| 70 | Internal failure |

With several files, the code is that of the first file that failed. Other codes are reserved for the categories of section 3.

Text shown from source files has control and text-direction characters replaced. `fmt` replaces a file in one step and leaves invalid or read-only files unchanged.

### 6.1 Interactive session
`nexa` without arguments, in a terminal, starts a session. The project owner requested it ahead of M10; EXEC-001 and EXEC-005 stay there.

- An input is an expression, statements, or functions. It is placed in a module with everything defined before, and checked and run by the ordinary compiler. The session adds no language rules.
- Defining a name again replaces it. Variables are evaluated again for every input, so a value computed from a replaced name changes too. An input with an error changes nothing.
- A statement that changes a `var` variable of the session is kept and evaluated again as well. Declaring the variable again drops the statements that changed it. The session shows each changed variable, and shortens arrays of more than 20 elements.
- Commands start with `/`: `help`, `run`, `check`, `fmt`, `load`, `list`, `type`, `save`, `clear`, and `exit`.
- Esc or Ctrl+C stops a running program. The normal execution limits apply.
- `/save` writes the session as a program and never replaces a file. History is kept only until the session ends.
- The session uses no network and no AI service, and opens only files the user names.

## V4 requirement additions

| ID | Priority | Requirement | Acceptance evidence |
|---|---|---|---|
| CLI-001 | MUST | CLI has stable exit code categories and JSON output mode. | CLI integration suite. |
| CLI-002 | MUST | Manifest declares compiler compatibility and feature/numeric/verification policies. | Manifest schema tests. |
