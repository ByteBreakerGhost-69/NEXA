"""Validate the schema fixtures and real compiler output against schemas/.

Implements only the JSON Schema keywords those schemas use, and stops on any
other keyword instead of ignoring it.

Run from the repository root, after `cargo build` in compiler/:
    python tools/schema_check.py [PATH_TO_NEXA_EXECUTABLE]
"""
import json
import re
import subprocess
import sys
from pathlib import Path

TYPES = {"object": dict, "array": list, "string": str, "null": type(None), "boolean": bool}
ANNOTATIONS = {"$schema", "$id", "$comment", "$defs", "title", "description"}


def has_type(value, name):
    if name in ("integer", "number"):
        kinds = int if name == "integer" else (int, float)
        return isinstance(value, kinds) and not isinstance(value, bool)
    return isinstance(value, TYPES[name])


def same(a, b):
    return type(a) is type(b) and a == b


def excluded(value, schema, root):
    """Whether a const or enum of a direct property already rules the schema out.

    Trees have many node kinds, and without this shortcut the time grows with the
    number of kinds to the power of the depth.
    """
    if "$ref" in schema:
        return excluded(value, root["$defs"][schema["$ref"].removeprefix("#/$defs/")], root)
    if not isinstance(value, dict):
        return False
    for name, rule in schema.get("properties", {}).items():
        choices = [rule["const"]] if "const" in rule else rule.get("enum")
        if name in value and choices and not any(same(value[name], c) for c in choices):
            return True
    return False


def errors(value, schema, root=None, at="$"):
    """Returns a list of violations; empty means valid."""
    root = root or schema
    if isinstance(schema, bool):
        return [] if schema else [f"{at}: not allowed"]
    found = []

    def require(ok, message):
        if not ok:
            found.append(f"{at}: {message}")

    for key, rule in schema.items():
        if key in ANNOTATIONS or key in ("then", "else"):
            continue
        elif key == "$ref":
            definition = rule.removeprefix("#/$defs/")
            found += errors(value, root["$defs"][definition], root, at)
        elif key == "type":
            names = rule if isinstance(rule, list) else [rule]
            require(any(has_type(value, n) for n in names), f"is not {rule}")
        elif key == "enum":
            require(any(same(value, r) for r in rule), f"{value!r} is not one of {rule}")
        elif key == "const":
            require(same(value, rule), f"is not {rule!r}")
        elif key == "allOf":
            for part in rule:
                found += errors(value, part, root, at)
        elif key in ("anyOf", "oneOf"):
            likely = [part for part in rule if not excluded(value, part, root)]
            count = sum(not errors(value, part, root, at) for part in likely)
            require(count == 1 if key == "oneOf" else count >= 1, f"{count} {key} branches match")
        elif key == "not":
            require(errors(value, rule, root, at), "matches a forbidden schema")
        elif key == "if":
            branch = "else" if errors(value, rule, root, at) else "then"
            found += errors(value, schema.get(branch, True), root, at)
        elif key in ("required", "properties", "additionalProperties"):
            if not isinstance(value, dict):
                continue
            if key == "required":
                for name in rule:
                    require(name in value, f"lacks {name}")
            elif key == "properties":
                for name in rule.keys() & value.keys():
                    found += errors(value[name], rule[name], root, f"{at}.{name}")
            else:
                for name in value.keys() - schema.get("properties", {}).keys():
                    found += errors(value[name], rule, root, f"{at}.{name}")
        elif key in ("items", "minItems", "maxItems", "uniqueItems"):
            if not isinstance(value, list):
                continue
            if key == "items":
                for i, item in enumerate(value):
                    found += errors(item, rule, root, f"{at}[{i}]")
            elif key == "uniqueItems":
                keys = [json.dumps(v, sort_keys=True) for v in value]
                require(not rule or len(set(keys)) == len(keys), "has duplicate items")
            else:
                ok = len(value) >= rule if key == "minItems" else len(value) <= rule
                require(ok, f"violates {key} {rule}")
        elif key in ("pattern", "minLength", "maxLength"):
            if not isinstance(value, str):
                continue
            if key == "pattern":
                require(re.search(rule, value), f"does not match {rule}")
            else:
                ok = len(value) >= rule if key == "minLength" else len(value) <= rule
                require(ok, f"violates {key} {rule}")
        elif key in ("minimum", "maximum"):
            if has_type(value, "number"):
                ok = value >= rule if key == "minimum" else value <= rule
                require(ok, f"violates {key} {rule}")
        else:
            raise NotImplementedError(f"schema keyword {key!r}")
    return found


def load(path):
    return json.loads(Path(path).read_text("utf-8"))


SUFFIX_TO_SCHEMA = {
    "request": "agent-request",
    "diagnostic": "diagnostic",
    "intent": "intent",
    "envelope": "ir-envelope",
    "result": "proof-result",
    "requirement": "requirement",
}


def main():
    names = [*SUFFIX_TO_SCHEMA.values(), "ast", "hir", "value", "cli-output", "numeric-functions"]
    schemas = {name: load(f"schemas/{name}.schema.json") for name in names}
    failures = checked = 0

    def check(label, value, schema, valid):
        nonlocal failures, checked
        checked += 1
        problems = errors(value, schemas[schema])
        if bool(problems) == valid:
            failures += 1
            print(f"FAIL {label}: {problems or 'accepted, but must be rejected'}")

    vectors = Path("test-vectors")
    fixtures = [(p, False) for p in (vectors / "schema-invalid").iterdir()]
    fixtures += [(p, True) for p in (vectors / "schema-valid").iterdir()]
    fixtures += [
        (vectors / "preview1/protocol/proof_unknown.result.json", True),
        (vectors / "preview2/protocol/read_only_project.request.json", True),
        (vectors / "preview2/protocol/mutating_without_approval.request.json", False),
    ]
    for path, valid in fixtures:
        check(path, load(path), SUFFIX_TO_SCHEMA[path.suffixes[-2][1:]], valid)
    check("NUMERIC_FUNCTIONS.json", load("NUMERIC_FUNCTIONS.json"), "numeric-functions", True)
    print(f"{checked} schema fixtures checked")

    if len(sys.argv) > 1:
        counts = {"ast": 0, "hir": 0, "result": 0, "diagnostics": 0}
        for path in sorted([*vectors.glob("mvp/**/*.nx"), *vectors.glob("preview1/arrays/**/*.nx"), *vectors.glob("preview1/numeric/**/*.nx"), *vectors.glob("preview1/shapes/**/*.nx"), *vectors.glob("preview1/domain/**/*.nx"), *vectors.glob("preview1/types/**/*.nx"), *vectors.glob("preview1/missing/**/*.nx"), *vectors.glob("preview1/cases/**/*.nx")]):
            for command, result in (("parse", "ast"), ("check", "hir"), ("run", "result")):
                arguments = [Path(sys.argv[1]).resolve(), command, "--json", path.as_posix()]
                output = json.loads(subprocess.run(arguments, capture_output=True).stdout)
                check(path, output, "cli-output", True)
                for name, version in output["schema_versions"].items():
                    expected = f"https://nexa.invalid/schemas/{name}-{version}.schema.json"
                    assert schemas[name]["$id"] == expected, f"{name} schema version {version}"
                if result in output:
                    check(path, output[result], "value" if result == "result" else result, True)
                    counts[result] += 1
                for diagnostic in output.get("diagnostics", []):
                    check(path, diagnostic, "diagnostic", True)
                    counts["diagnostics"] += 1
        assert all(counts.values()), "the compiler produced no output to check"
        print("compiler output checked:", ", ".join(f"{n} {k}" for k, n in counts.items()))
    print("FAILED" if failures else "OK")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
