#!/usr/bin/env python3
# usage: scripts/cognitive.py <threshold> <file>...
import json
import re
import shutil
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

GATED = re.compile(r"#\[cfg\(test\)\]\s*(?:#\[(?:[^\[\]]|\[[^\]]*\])*\]\s*)*mod (\w+);")
INLINE = re.compile(r"^#\[cfg\(test\)\]\s*\nmod \w+ \{", re.MULTILINE)
ROOTS = ("lib.rs", "main.rs", "mod.rs")
SKIPPED = frozenset({"tests", "examples", "benches"})
TOOL = "rust-code-analysis-cli"
USAGE = "usage: scripts/cognitive.py <threshold> <file>..."

type Space = dict[str, Any]


def test_only(files: list[Path]) -> set[Path]:
    out: set[Path] = set()
    for path in files:
        for name in GATED.findall(path.read_text()):
            base = path.parent if path.name in ROOTS else path.with_suffix("")
            out.add(base / f"{name}.rs")
            out.add(base / name)
    return out


def excluded(path: Path, gated: set[Path]) -> bool:
    if SKIPPED & set(path.parts) or path.name == "tests.rs":
        return True
    return any(path == g or g in path.parents for g in gated)


def functions(space: Space) -> Iterator[Space]:
    if space.get("kind") == "function" and space.get("name") != "<anonymous>":
        yield space
    children: list[Space] = space.get("spaces", [])
    for child in children:
        yield from functions(child)


def measure(path: Path) -> Iterator[tuple[int, str, int]]:
    command = [TOOL, "-m", "-O", "json", "-p", str(path)]
    out = subprocess.run(command, check=True, capture_output=True, text=True).stdout
    text = path.read_text()
    tests_from = min((text[: m.start()].count("\n") + 1 for m in INLINE.finditer(text)), default=None)
    for fn in functions(json.loads(out)):
        start: int = fn["start_line"]
        if tests_from is None or start < tests_from:
            yield start, str(fn["name"]), int(fn["metrics"]["cognitive"]["sum"])


def main(args: list[str]) -> None:
    if not args:
        sys.exit(USAGE)
    if not shutil.which(TOOL):
        sys.exit(f"{TOOL} is missing: cargo install --locked {TOOL}@0.0.25")
    limit, files = int(args[0]), [Path(f) for f in args[1:]]
    gated = test_only(files)
    for path in files:
        if excluded(path, gated):
            continue
        for line, name, score in measure(path):
            if score > limit:
                print(f"{path}:{line}: {name} has a cognitive complexity of ({score}/{limit})")


if __name__ == "__main__":
    main(sys.argv[1:])
