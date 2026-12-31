"""Measure how accurate the numeric functions are (NUM-004).

Compares NEXA with 60-digit decimal and exact rational arithmetic, and fails if a
result is worse than NUMERIC_FUNCTIONS.json states. Uses only the standard library.

Run from the repository root: python tools/numeric_check.py PATH_TO_NEXA [NUMBERS] [SEED]
"""
import json
import math
import random
import subprocess
import sys
from decimal import Decimal, localcontext
from fractions import Fraction
from pathlib import Path

LONGLEY = """83.0 234289 2356 1590 107608 1947 60323|88.5 259426 2325 1456 108632 1948 61122
88.2 258054 3682 1616 109773 1949 60171|89.5 284599 3351 1650 110929 1950 61187
96.2 328975 2099 3099 112075 1951 63221|98.1 346999 1932 3594 113270 1952 63639
99.0 365385 1870 3547 115094 1953 64989|100.0 363112 3578 3350 116219 1954 63761
101.2 397469 2904 3048 117388 1955 66019|104.6 419180 2822 2857 118734 1956 67857
108.4 442769 2936 2798 120445 1957 68169|110.8 444546 4681 2637 121950 1958 66513
112.6 482704 3813 2552 123366 1959 68655|114.2 502601 3931 2514 125368 1960 69564
115.7 518173 4806 2572 127852 1961 69331|116.9 554894 4007 2827 130081 1962 70551"""


def literal(x):
    """Writes a number exactly, as the grammar has no exponents."""
    text = format(Decimal(x), "f")
    return text if "." in text else text + ".0"


def array(values):
    return "[" + ", ".join(map(literal, values)) + "]"


def run(nexa, result, body):
    source = f"module accuracy;\n\nfn main() -> {result} {{\n{body}\n}}\n"
    done = subprocess.run([nexa, "run", "--json", "--limit", "max_source_bytes=100000000", "-"],
                          input=source, capture_output=True, text=True, encoding="utf-8")
    output = json.loads(done.stdout)
    assert output["status"] == "completed", output
    return output["result"]["value"]


def error_in_ulp(found, exact):
    """`exact` is a Decimal. The unit is that of the F64 next to it."""
    nearest = float(exact)
    if math.isinf(nearest) or math.isinf(found):
        return 0.0 if nearest == found else math.inf
    return float(abs(Decimal(found) - exact) / Decimal(math.ulp(nearest)))


def elementary(rng, count):
    """Function, arguments, and the exact value, with 60 digits."""
    spread = lambda low, high: math.copysign(2.0 ** rng.uniform(low, high), rng.random() - 0.5)
    exponents = [rng.uniform(-700, 709) for _ in range(count)] + [spread(-60, 9) for _ in range(count)]
    positive = [abs(spread(-1060, 1023)) for _ in range(count)]
    positive += [1.0 + spread(-52, -1) for _ in range(count)]
    yield "exp", exponents, None, lambda x: Decimal(x).exp()
    yield "log", positive, None, lambda x: Decimal(x).ln()
    yield "sqrt", positive, None, lambda x: Decimal(x).sqrt()
    growth = [rng.uniform(0.5, 2.0) for _ in range(count)]
    for y in (0.5, 1 / 3, -1.0, 12.0, 100.7, -350.25):
        yield "power", growth, y, lambda x, y=y: (Decimal(y) * Decimal(x).ln()).exp()


def least_squares_problems(rng):
    """Name, rows of X, y, and the digits that must be correct."""
    x = [[1.0] + [rng.gauss(0, 1) for _ in range(4)] for _ in range(60)]
    yield "random", x, [sum(r) + rng.gauss(0, 1) for r in x], 12
    rows = [[float(v) for v in r.split()] for r in LONGLEY.replace("\n", "|").split("|")]
    yield "longley", [[1.0] + r[:6] for r in rows], [r[6] for r in rows], 10
    x = [[1.0, rng.gauss(0, 1) * 1e-9, rng.gauss(0, 1) * 1e9] for _ in range(50)]
    yield "mixed scales", x, [r[0] + r[1] * 1e9 + r[2] * 1e-9 + rng.gauss(0, 0.1) for r in x], 12
    x = [[float(t) ** p for p in range(6)] for t in range(21)]
    yield "polynomial of degree 5", x, [sum(r) for r in x], 8


def solve_exactly(x, y):
    k = len(x[0])
    x, y = [[Fraction(v) for v in r] for r in x], [Fraction(v) for v in y]
    m = [[sum(r[i] * r[j] for r in x) for j in range(k)] + [sum(r[i] * v for r, v in zip(x, y))]
         for i in range(k)]
    for i in range(k):
        m[i] = [v / m[i][i] for v in m[i]]
        for r in range(k):
            if r != i:
                m[r] = [a - m[r][i] * b for a, b in zip(m[r], m[i])]
    return [row[k] for row in m]


def main():
    nexa = str(Path(sys.argv[1]).resolve())
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 400
    rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
    registry = json.loads(Path("NUMERIC_FUNCTIONS.json").read_text("utf-8"))["functions"]
    allowed = {f["name"]: f["precision"].get("max_ulp", 0.5) for f in registry}
    failed = False
    worst = {}
    with localcontext(prec=60, Emin=-9999, Emax=9999):
        for name, arguments, second, exact in elementary(rng, count):
            more = "" if second is None else f", {literal(second)}"
            found = run(nexa, "Array<F64>", f"  {name}({array(arguments)}{more})")
            for x, value in zip(arguments, found, strict=True):
                error = error_in_ulp(float(value), exact(x))
                if error > worst.get(name, (0,))[0]:
                    worst[name] = (error, x, second)
    for name, (error, x, second) in worst.items():
        good = error <= allowed[name]
        failed |= not good
        at = x if second is None else f"{x}, {second}"
        print(f"{'ok  ' if good else 'FAIL'} {name}: at most {error:.5f} ulp, at {at}")

    for name, x, y, digits in least_squares_problems(rng):
        columns = "[" + ", ".join(array(c) for c in zip(*x)) + "]"
        body = f"  least_squares(Matrix(columns = {columns}), {array(y)})"
        found = [float(v) for v in run(nexa, "Option<Array<F64>>", body)["values"][0]]
        error = max(abs((Fraction(b) - t) / t) for b, t in zip(found, solve_exactly(x, y), strict=True))
        reached = 17.0 if error == 0 else -math.log10(error)
        failed |= reached < digits
        print(f"{'ok  ' if reached >= digits else 'FAIL'} least_squares, {name}: {reached:.1f} digits")
    print("FAILED" if failed else "OK")
    return failed


if __name__ == "__main__":
    sys.exit(main())
