"""Run every check of the repository and write build/check-report.json.

    python tools/run_checks.py                     all checks
    python tools/run_checks.py --network-blocked   the same, and fail if a network is reachable
    python tools/run_checks.py --ast-hash          print only the hash of all syntax trees
    --expect-ast-hash HASH                         fail if the hash differs

Run from the repository root. Cargo never uses the network here: run
`cargo fetch --locked` in compiler/ once beforehand.
"""
import argparse
import hashlib
import json
import platform
import re
import socket
import subprocess
import sys
import time
from pathlib import Path

PROGRAM = Path("compiler/target/debug") / ("nexa.exe" if sys.platform == "win32" else "nexa")
CARGO = ["--locked", "--offline"]
COMMANDS = [
    ("governance", ".", [sys.executable, "-X", "utf8", "tools/governance_check.py"]),
    ("grammar design", ".", [sys.executable, "-X", "utf8", "design/grammar_check.py", "1000"]),
    ("format", "compiler", ["cargo", "fmt", "--all", "--check"]),
    ("lint", "compiler", ["cargo", "clippy", *CARGO, "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ("test", "compiler", ["cargo", "test", *CARGO, "--workspace", "--no-fail-fast"]),
    ("build", "compiler", ["cargo", "build", *CARGO, "--workspace"]),
    ("schemas", ".", [sys.executable, "-X", "utf8", "tools/schema_check.py", str(PROGRAM)]),
    ("numeric", ".", [sys.executable, "-X", "utf8", "tools/numeric_check.py", str(PROGRAM)]),
    ("terminal", ".", [sys.executable, "-X", "utf8", "tools/terminal_check.py", str(PROGRAM)]),
]


def run(command, folder="."):
    return subprocess.run(
        command, cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        encoding="utf-8", errors="replace",
    )


def check_hashes():
    """Compares the specification pack with SHA256SUMS.txt."""
    wrong = []
    for line in Path("SHA256SUMS.txt").read_text("utf-8").splitlines():
        expected, name = line.split("  ", 1)
        path = Path(name)
        if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            wrong.append(name)
    return wrong


def reachable():
    """Returns the first address that accepts a connection, if any."""
    for address in (("github.com", 443), ("1.1.1.1", 443)):
        try:
            socket.create_connection(address, timeout=5).close()
            return address[0]
        except OSError:
            continue
    return None


def ast_hash():
    digest = hashlib.sha256()
    for path in sorted(p.as_posix() for p in Path("test-vectors/mvp").glob("**/*.nx")):
        digest.update(subprocess.run([PROGRAM, "parse", path], stdout=subprocess.PIPE).stdout)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--network-blocked", action="store_true")
    parser.add_argument("--ast-hash", action="store_true")
    parser.add_argument("--expect-ast-hash")
    options = parser.parse_args()
    if options.ast_hash:
        print(ast_hash())
        return 0

    steps = []

    def record(name, passed, seconds=0.0, detail="", **extra):
        steps.append({"name": name, "passed": passed, "seconds": round(seconds, 1), **extra})
        print(f"{'ok  ' if passed else 'FAIL'} {name}", flush=True)
        if not passed:
            print(detail)

    if options.network_blocked:
        address = reachable()
        record("network is blocked", address is None, detail=f"reached {address}")
    wrong = check_hashes()
    record("pack hashes", not wrong, detail="\n".join(wrong))
    for name, folder, command in COMMANDS:
        start = time.monotonic()
        result = run(command, folder)
        extra = {}
        if name == "test":
            found = re.findall(r"^test (\S+) \.\.\. (\w+)", result.stdout, re.M)
            extra["tests"] = [{"name": n, "result": r} for n, r in found]
        passed = result.returncode == 0
        # Python's own path differs between machines and says nothing.
        shown = ["python" if c == sys.executable else c for c in command]
        record(name, passed, time.monotonic() - start, result.stdout, command=shown,
               exit_code=result.returncode, **extra)
    digest = ast_hash() if PROGRAM.exists() else None
    if options.expect_ast_hash:
        expected = options.expect_ast_hash
        record("same syntax trees", digest == expected, detail=f"{digest} instead of {expected}")

    passed = all(step["passed"] for step in steps)
    report = {
        "report_version": "0.1",
        "passed": passed,
        "commit": run(["git", "rev-parse", "HEAD"]).stdout.strip(),
        "uncommitted_changes": bool(run(["git", "status", "--porcelain"]).stdout.strip()),
        "system": f"{platform.system()} {platform.machine()}",
        "rustc": run(["rustc", "--version"], "compiler").stdout.strip(),
        "network": "blocked" if options.network_blocked else "not checked",
        "ast_sha256": digest,
        "steps": steps,
    }
    Path("build").mkdir(exist_ok=True)
    Path("build/check-report.json").write_text(json.dumps(report, indent=2) + "\n", "utf-8")
    tests = [t for step in steps for t in step.get("tests", [])]
    good = sum(t["result"] == "ok" for t in tests)
    print(f"{good} of {len(tests)} tests passed; syntax trees {digest}")
    print("PASSED" if passed else "FAILED")
    return not passed


if __name__ == "__main__":
    sys.exit(main())
