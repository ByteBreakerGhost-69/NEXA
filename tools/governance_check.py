"""Check the requirements catalog, ADRs, risk register, and component matrix.

Covers REQ-001, QA-001, GOV-001, GOV-002, ARCH-001, FR-C-001, FR-C-002, FR-C-006, and M0-002.

Run from the repository root: python tools/governance_check.py
"""
import re
import sys
from collections import Counter
from pathlib import Path

from schema_check import errors, load

ID = re.compile(r"\b[A-Z][A-Z0-9]*(?:-[A-Z]+)*-\d{3}\b")
EVIDENCE = "PROVED RUNTIME_CHECKED TESTED ASSUMED UNKNOWN UNSUPPORTED FAILED".split()
IMPLEMENTATION = "NOT_STARTED IN_PROGRESS IMPLEMENTED BLOCKED DEFERRED SUPERSEDED".split()
ADR_FIELDS = [
    "Status", "Date", "Requirement IDs", "Context", "Options", "Evaluation criteria",
    "Prototype/evidence", "Decision", "Consequences/trade-offs",
    "Security/numeric/verification impact", "Fallback", "Revisit trigger",
]
problems = []


def require(ok, message):
    if not ok:
        problems.append(message)


def rows(path, first_cell):
    """Yields the cells of table rows whose first cell matches a pattern."""
    for line in Path(path).read_text("utf-8").splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if line.startswith("|") and re.fullmatch(first_cell, cells[0]):
            yield cells


def blank(cell):
    return cell in ("", "—", "-")


def check_catalog():
    schema = load("schemas/requirement.schema.json")
    catalog = {}
    for row in rows("36_REQUIREMENTS_CATALOG_V4_1.md", ID.pattern):
        require(len(row) == 12, f"{row[0]}: {len(row)} columns instead of 12")
        (name, area, priority, scope, milestone, owner, lifecycle,
         statement, evidence, failure, depends, replaced) = row
        require(name not in catalog, f"{name}: listed twice")
        record = {
            "id": name, "area": area, "priority": priority, "scope": scope,
            "milestone": None if blank(milestone) else milestone,
            "owner": "" if blank(owner) else owner, "lifecycle": lifecycle,
            "statement": statement, "acceptance": [] if blank(evidence) else [evidence],
            "failure_behavior": failure, "dependencies": ID.findall(depends),
        }
        if lifecycle == "SUPERSEDED":
            record["superseded_by"] = ID.findall(replaced)
        for problem in errors(record, schema):
            problems.append(f"{name}: {problem}")
        catalog[name] = record
    active = {n for n, r in catalog.items() if r["lifecycle"] == "ACTIVE"}
    for name in active:
        own = catalog[name]["milestone"]
        for other in catalog[name]["dependencies"]:
            require(other in active, f"{name}: depends on {other}, which is not active")
            due = catalog.get(other, {}).get("milestone")
            if own and due:
                require(int(due[1:]) <= int(own[1:]), f"{name}: depends on the later {other}")
            elif own:
                problems.append(f"{name}: depends on the unscheduled {other}")
    print(f"catalog: {len(catalog)} requirements, {len(active)} active")
    return active


def check_adrs(active):
    states = Counter()
    for path in sorted(Path("ADR").glob("ADR-*.md")):
        text = path.read_text("utf-8")
        fields = dict(re.findall(r"^- ([A-Z][^:\n]+):((?:(?!^- [A-Z]|^## ).*\n?)*)", text, re.M))
        for field in ADR_FIELDS:
            require(fields.get(field, "").strip(), f"{path.name}: no {field}")
        status = fields.get("Status", "").strip()
        states[status] += 1
        require(status in ("proposed", "accepted", "superseded"), f"{path.name}: status {status}")
        for name in ID.findall(fields.get("Requirement IDs", "")):
            require(name in active, f"{path.name}: {name} is not an active requirement")
    print("ADRs:", ", ".join(f"{n} {s}" for s, n in sorted(states.items())))


def check_risks():
    risks = list(rows("23_ARCHITECTURE_DECISIONS_RISKS_AND_GLOSSARY.md", r"R-\d+"))
    for row in risks:
        require(len(row) == 7 and not any(map(blank, row)), f"{row[0]}: incomplete")
        require(row[2] in ("Critical", "High", "Medium", "Low"), f"{row[0]}: severity {row[2]}")
        require(row[3] in ("Likely", "Possible", "Unlikely"), f"{row[0]}: likelihood {row[3]}")
        rating = re.match(r"(Critical|High|Medium|Low)\b", row[6])
        require(rating, f"{row[0]}: no residual-risk rating")
    require(risks, "no risk register")
    print(f"risk register: {len(risks)} risks")


def check_components():
    path = "24_COMPONENT_ARCHITECTURE_AND_BOUNDARIES.md"
    text = Path(path).read_text("utf-8")
    table = text.split("## 4. Component contract table")[1].split("\n## ")[0]
    lines = [l for l in table.splitlines() if l.startswith("|")]
    header, body = lines[0], lines[2:]
    for column in ("Trust level", "Owner", "Input", "Output", "On failure"):
        require(column in header, f"component matrix: no column {column}")
    for line in body:
        cells = [c.strip() for c in line.strip("|").split("|")]
        complete = len(cells) == header.count("|") - 1 and not any(map(blank, cells))
        require(complete, f"component matrix: {cells[0]} is incomplete")
    print(f"component matrix: {len(body)} components")


def check_schemas():
    paths = sorted(Path("schemas").glob("*.schema.json"))
    for path in paths:
        name = path.name.removesuffix(".schema.json")
        pattern = rf"https://nexa\.invalid/schemas/{name}-\d+\.\d+\.schema\.json"
        require(re.fullmatch(pattern, load(path).get("$id", "")), f"{path}: no version in $id")
    print(f"schemas: {len(paths)} with versions")


def check_status(active):
    count = 0
    for row in rows("IMPLEMENTATION_STATUS.md", ID.pattern):
        count += 1
        require(row[0] in active, f"status of {row[0]}: not an active requirement")
        require(row[1] in IMPLEMENTATION, f"status of {row[0]}: implementation {row[1]}")
        require(row[2] in EVIDENCE, f"status of {row[0]}: evidence {row[2]}")
        require(row[5] in ("RUN", "NOT RUN"), f"status of {row[0]}: execution {row[5]}")
        require(row[1] != "IMPLEMENTED" or not blank(row[4]), f"status of {row[0]}: no evidence")
    print(f"implementation status: {count} requirements")


def check_examples():
    """FR-C-006: every example states its tier and how it is tested."""
    registry = load("test-vectors/TEST_VECTOR_REGISTRY.json")["vectors"]
    kinds = Counter(v["evidence_kind"] for v in registry)
    known = "EXECUTION_TESTED PARSE_TESTED SCHEMA_TESTED SPECIFICATION_ORACLE_NOT_EXECUTED".split()
    for v in registry:
        require(v["evidence_kind"] in known, f"{v['vector_id']}: evidence {v['evidence_kind']}")
        untested = v["evidence_kind"] == "SPECIFICATION_ORACLE_NOT_EXECUTED"
        require(not (untested and v["tier"] == "MVP"), f"{v['vector_id']}: MVP, but not tested")
    files = [Path(v["input"]).read_text("utf-8") for v in registry if v["tier"] == "MVP"]
    blocks = 0
    for path in Path(".").glob("*.md"):
        heading, code = "", None
        for line in path.read_text("utf-8").splitlines():
            if code is None and line.startswith("#"):
                heading = line
            elif code is None and line == "```nexa":
                code = []
            elif code is not None and line == "```":
                blocks += 1
                labelled = re.search(r"MVP|Preview|Research", heading)
                require(labelled, f"{path}: example without a tier under '{heading}'")
                if "execution-tested" in heading:
                    example = "\n".join(code)
                    tested = any(example in text for text in files)
                    require(tested, f"{path}: '{heading}' is not in a tested file")
                code = None
            elif code is not None:
                code.append(line)
    print("examples:", ", ".join(f"{n} {k}" for k, n in sorted(kinds.items())), f"; {blocks} in text")


def main():
    active = check_catalog()
    check_adrs(active)
    check_risks()
    check_components()
    check_schemas()
    check_status(active)
    check_examples()
    for problem in problems:
        print("FAIL", problem)
    print("FAILED" if problems else "OK")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
