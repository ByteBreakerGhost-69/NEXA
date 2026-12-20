"""Run from the pack root: python -B spikes/m0.1-parser/test_spike.py -v"""
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

from nexa_parse import OutsideSpike, SourceError, parse, summary

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
REGISTRY = json.loads((ROOT / "test-vectors/TEST_VECTOR_REGISTRY.json").read_text("utf-8"))
VECTORS = {v["vector_id"]: v for v in REGISTRY["vectors"]}


def load(vector_id):
    v = VECTORS[vector_id]
    return (ROOT / v["input"]).read_bytes(), json.loads((ROOT / v["expected"]).read_text("utf-8"))


def line_column(data, offset):
    before = data[:offset].decode("utf-8")
    return before.count("\n") + 1, len(before) - (before.rfind("\n") + 1) + 1


def error(data, **kw):
    try:
        parse(data, **kw)
    except SourceError as e:
        return e
    raise AssertionError("source was accepted")


class Spike(unittest.TestCase):
    def check_valid(self, vector_id):
        data, oracle = load(vector_id)
        self.assertEqual(oracle["expected_outcome"], "ACCEPT")
        self.assertEqual(summary(parse(data)), oracle["expected"]["ast_summary"])

    def check_invalid(self, vector_id):
        data, oracle = load(vector_id)
        self.assertEqual(oracle["expected_outcome"], "REJECT")
        e, x = error(data), oracle["expected"]
        self.assertEqual(e.code, oracle["expected_diagnostic_code"])
        self.assertEqual(line_column(data, e.start), (x["line"], x["column"]))
        self.assertEqual(line_column(data, e.end), (x["end_line"], x["end_column"]))

    def test_valid_basic_function(self):
        self.check_valid("MVP-SYN-VALID-001")

    def test_valid_precedence_fixture(self):
        self.check_valid("MVP-SYN-VALID-002")

    def test_invalid_missing_brace(self):
        self.check_invalid("MVP-SYN-INVALID-001")

    def test_invalid_missing_terminator_fixture(self):
        self.check_invalid("MVP-SYN-INVALID-002")

    def test_spans_are_byte_offsets(self):
        data = "module t; // é\nfn f(é: I64) -> I64 { é @ 1 }".encode()
        e = error(data)
        self.assertEqual((e.code, data[e.start:e.end]), ("NEXA-LEX-0001", b"@"))

    def test_left_associative(self):
        ast = parse(b"module t; fn f() -> I64 { 9 - 3 - 2 }")
        self.assertTrue(summary(ast).endswith("(9-3)-2"))

    def test_nesting_limit(self):
        def source(n):
            return b"module t; fn f() -> I64 { " + b"(" * n + b"1" + b")" * n + b" }"
        parse(source(4), max_nesting=4)
        self.assertEqual(error(source(5), max_nesting=4).code, "NEXA-RESOURCE-0001")
        self.assertEqual(error(source(100000)).code, "NEXA-RESOURCE-0001")

    def test_every_truncation_and_deletion_is_handled(self):
        data, _ = load("MVP-SYN-VALID-002")
        body = data.rstrip()
        for i in range(len(body)):
            error(body[:i])  # every strict prefix lacks the final brace
            try:
                parse(body[:i] + body[i + 1:])
            except (SourceError, OutsideSpike):
                pass  # any other exception fails the test

    def test_output_is_identical_across_processes(self):
        path = ROOT / VECTORS["MVP-SYN-VALID-002"]["input"]
        runs = {subprocess.run([sys.executable, "-B", str(HERE / "nexa_parse.py"), str(path)],
                               env={**os.environ, "PYTHONHASHSEED": seed},
                               capture_output=True, check=True).stdout for seed in "0123"}
        self.assertEqual(len(runs), 1)


if __name__ == "__main__":
    unittest.main()
