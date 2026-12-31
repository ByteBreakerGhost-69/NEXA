"""Compare least-squares methods with the exact solution in rational arithmetic.

Needs NumPy and SciPy, which call LAPACK. Run in this folder:
    cargo build --release && python compare.py
"""
import math
import random
import struct
import subprocess
from fractions import Fraction
from pathlib import Path

import numpy
import scipy

# Longley (1967): GNP deflator, GNP, unemployed, armed forces, population, year; employed.
LONGLEY = """83.0 234289 2356 1590 107608 1947 60323|88.5 259426 2325 1456 108632 1948 61122
88.2 258054 3682 1616 109773 1949 60171|89.5 284599 3351 1650 110929 1950 61187
96.2 328975 2099 3099 112075 1951 63221|98.1 346999 1932 3594 113270 1952 63639
99.0 365385 1870 3547 115094 1953 64989|100.0 363112 3578 3350 116219 1954 63761
101.2 397469 2904 3048 117388 1955 66019|104.6 419180 2822 2857 118734 1956 67857
108.4 442769 2936 2798 120445 1957 68169|110.8 444546 4681 2637 121950 1958 66513
112.6 482704 3813 2552 123366 1959 68655|114.2 502601 3931 2514 125368 1960 69564
115.7 518173 4806 2572 127852 1961 69331|116.9 554894 4007 2827 130081 1962 70551"""


def problems():
    rng = random.Random(1)
    for k in (2, 5, 10):
        x = [[1.0] + [rng.gauss(0, 1) for _ in range(k - 1)] for _ in range(100)]
        yield f"random_{k}", x, [sum(r) + rng.gauss(0, 1) for r in x]
    rows = [[float(v) for v in r.split()] for r in LONGLEY.replace("\n", "|").split("|")]
    yield "longley", [[1.0] + r[:6] for r in rows], [r[6] for r in rows]
    for degree in (3, 5, 8, 10):
        x = [[float(t) ** p for p in range(degree + 1)] for t in range(21)]
        yield f"polynomial_{degree}", x, [sum(r) for r in x]
    scale = [1.0, 1e-9, 1e9]
    x = [[s * v for s, v in zip(scale, (1.0, rng.gauss(0, 1), rng.gauss(0, 1)))] for _ in range(50)]
    yield "mixed_scales", x, [r[0] + r[1] * 1e9 + r[2] * 1e-9 + rng.gauss(0, 0.1) for r in x]
    for gap in (1e-5, 1e-9):
        x = [[1.0, v, v + gap * rng.gauss(0, 1)] for v in (rng.gauss(0, 1) for _ in range(50))]
        yield f"collinear_{gap:g}", x, [sum(r) + rng.gauss(0, 1) for r in x]
    x = [[1.0, float(i % 2), 1.0 - i % 2] for i in range(20)]
    yield "dummy_trap", x, [float(i) for i in range(20)]


def exact(x, y):
    """The least-squares solution without rounding, or None if there are many."""
    k = len(x[0])
    x = [[Fraction(v) for v in row] for row in x]
    y = [Fraction(v) for v in y]
    m = [[sum(r[i] * r[j] for r in x) for j in range(k)] + [sum(r[i] * v for r, v in zip(x, y))]
         for i in range(k)]
    for i in range(k):
        pivot = next((r for r in range(i, k) if m[r][i]), None)
        if pivot is None:
            return None
        m[i], m[pivot] = m[pivot], m[i]
        m[i] = [v / m[i][i] for v in m[i]]
        for r in range(k):
            if r != i:
                m[r] = [a - m[r][i] * b for a, b in zip(m[r], m[i])]
    return [row[k] for row in m]


def digits(found, truth):
    """Correct decimal digits of the worst coefficient."""
    if found is None or truth is None:
        return "singular" if found is None else "NOT DETECTED"
    worst = max(abs((Fraction(float(f)) - t) / t) for f, t in zip(found, truth))
    return "exact" if worst == 0 else f"{max(0.0, min(17.0, -math.log10(worst))):.1f}"


def main():
    cases = list(problems())
    word = lambda v: struct.pack(">d", v).hex()
    text = "\n".join(
        f"{name} {len(x)} {len(x[0])} " + " ".join(word(r[j]) for j in range(len(x[0])) for r in x)
        + " " + " ".join(map(word, y)) for name, x, y in cases)
    folder = Path("target/release")
    program = next(p for n in ("", ".exe") if (p := folder / f"least-squares-spike{n}").is_file())
    output = subprocess.run([program], input=text, capture_output=True, text=True, check=True).stdout
    found = {}
    for line in output.splitlines():
        name, method, *values = line.split()
        found[name, method] = None if values == ["singular"] else [
            struct.unpack(">d", bytes.fromhex(v))[0] for v in values]
    print(f"NumPy {numpy.__version__}, SciPy {scipy.__version__}")
    print("Correct digits of the worst coefficient")
    print(f"{'problem':16}{'condition':>10}{'normal':>14}{'householder':>14}{'LAPACK gelsy':>14}{'LAPACK gelsd':>14}")
    for name, x, y in cases:
        truth, a = exact(x, y), numpy.array(x)
        row = [digits(found[name, m], truth) for m in ("normal", "householder")]
        for driver in ("gelsy", "gelsd"):
            b, _, rank, _ = scipy.linalg.lstsq(a, numpy.array(y), lapack_driver=driver)
            row.append(digits(b if rank == a.shape[1] else None, truth))
        print(f"{name:16}{numpy.linalg.cond(a):10.1e}" + "".join(f"{r:>14}" for r in row))


if __name__ == "__main__":
    main()
