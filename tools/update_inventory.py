"""Regenerate PACK_MANIFEST.json and SHA256SUMS.txt for the specification pack.

Covers the specification, test vectors, ADRs, and spikes. Implementation code in
compiler/, tools/, and .github/ is tracked by Git only.

Run from the repository root: python tools/update_inventory.py
"""
import hashlib
import json
import os
from pathlib import Path

MANIFEST, SUMS = "PACK_MANIFEST.json", "SHA256SUMS.txt"
EXCLUDED_DIRS = {".git", ".claude", "target", "__pycache__", "build", "playground", "compiler", "tools", ".github"}


def read_json(path):
    return json.loads(Path(path).read_text("utf-8"))


def write(path, text):
    Path(path).write_text(text, "utf-8", newline="")


def pack_files():
    found = []
    for folder, dirs, names in os.walk("."):
        dirs[:] = [d for d in dirs if d not in EXCLUDED_DIRS]
        found += [(Path(folder) / n).as_posix() for n in names]
    return sorted(found)


def check_registry():
    vectors = read_json("test-vectors/TEST_VECTOR_REGISTRY.json")["vectors"]
    assert len({v["vector_id"] for v in vectors}) == len(vectors), "duplicate vector ID"
    for v in vectors:
        oracle = read_json(v["expected"])
        assert Path(v["input"]).exists(), v["input"]
        actual = (oracle["vector_id"], oracle["input"], oracle["expected_outcome"])
        assert actual == (v["vector_id"], v["input"], v["expected_result"]), v["vector_id"]
    listed = {v["expected"] for v in vectors}
    present = {p.as_posix() for p in Path("test-vectors/expected").iterdir()}
    assert listed == present, listed ^ present
    return len(vectors)


def main():
    vector_count = check_registry()
    files = pack_files()
    content = [f for f in files if f not in (MANIFEST, SUMS)]
    manifest = read_json(MANIFEST)
    manifest.update(
        registered_test_vector_count=vector_count,
        schema_count=sum(f.startswith("schemas/") for f in files),
        markdown_document_count=sum(f.endswith(".md") for f in files),
        content_file_count_excluding_manifest_and_checksums=len(content),
        content_files_excluding_manifest_and_checksums=content,
        checksum_policy=f"{SUMS} covers every pack file except itself; {MANIFEST} is included. "
        "compiler/, tools/, and .github/ are tracked by Git only.",
    )
    write(MANIFEST, json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
    hashed = [f for f in files if f != SUMS]
    write(SUMS, "".join(f"{hashlib.sha256(Path(f).read_bytes()).hexdigest()}  {f}\n" for f in hashed))
    print(f"{vector_count} vectors, {len(hashed)} files hashed")


if __name__ == "__main__":
    main()
