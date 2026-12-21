#!/usr/bin/env python3
# usage: scripts/mutants-status.py target/<out>...
import json
import sys
from collections import Counter
from pathlib import Path

KINDS = ("caught", "unviable", "missed", "timeout")
LOG_ERRORS = ("internal error", "No space left")
SHOWN_ERRORS = 3


def file_of(name: str) -> str:
    return name.partition(":")[0]


def outcomes(found: Path) -> dict[str, list[str]]:
    paths = {kind: found / f"{kind}.txt" for kind in KINDS}
    return {kind: path.read_text().splitlines() for kind, path in paths.items() if path.exists()}


def log_errors(out: Path) -> list[str]:
    log = out.with_name(out.name + ".log")
    lines = log.read_text().splitlines() if log.exists() else []
    return [line.strip() for line in lines if any(error in line for error in LOG_ERRORS)]


def report(out: Path) -> bool:
    found = out / "mutants.out"
    mutants: list[dict[str, object]] = json.loads((found / "mutants.json").read_text())
    names = [str(mutant["name"]) for mutant in mutants]
    outcome = outcomes(found)
    missed, hangs = set(outcome.get("missed", [])), set(outcome.get("timeout", []))
    done = {line for lines in outcome.values() for line in lines}
    total, tested, left = Counter(map(file_of, names)), Counter(map(file_of, done)), Counter(map(file_of, missed))
    print(f"== {out}")
    for file in sorted(total):
        state = "clean" if tested[file] == total[file] and not left[file] else ""
        print(f"{file:55} {tested[file]:4}/{total[file]:<4} survived {left[file]:<3} {state}")
    for line in sorted(missed):
        print("  missed    " + line)
    for line in sorted(hangs):
        print("  hangs     " + line)
    untested = sorted(set(names) - done)
    for name in untested:
        print("  untested  " + name)
    errors = log_errors(out)
    for line in errors[:SHOWN_ERRORS]:
        print(f"  error     {line}")
    return bool(untested or errors)


def main(args: list[str]) -> int:
    failed = [report(out) for out in map(Path, args)]
    return 1 if any(failed) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
