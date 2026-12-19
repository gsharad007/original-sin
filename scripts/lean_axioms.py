#!/usr/bin/env python3
# usage: scripts/lean_axioms.py source <theorems> | check <theorems> <allowed> <lean-output> (the #print axioms audit)
import re
import sys
from pathlib import Path

PAIR = 2
SOURCE_ARGS = 2
CHECK_ARGS = 4
REPORT = re.compile(r"'([^']+)' (?:depends on axioms: \[([^\]]*)\]|does not depend on any axioms)")


def listed(text: str) -> list[str]:
    return [line.strip() for line in text.splitlines() if line.strip() and not line.startswith("#")]


def claims(text: str) -> list[tuple[str, str]]:
    pairs = [line.split() for line in listed(text)]
    return [(pair[0], pair[1]) for pair in pairs if len(pair) == PAIR]


def source(claimed: list[tuple[str, str]]) -> str:
    modules = dict.fromkeys(module for module, _ in claimed)
    return "".join(f"import {m}\n" for m in modules) + "".join(f"#print axioms {t}\n" for _, t in claimed)


def reports(output: str) -> dict[str, list[str]]:
    found = REPORT.finditer(output)
    return {m.group(1): [a.strip() for a in m.group(2).split(",")] if m.group(2) else [] for m in found}


def problems(theorems: list[str], output: str, allowed: set[str]) -> list[str]:
    printed = reports(output)
    found: list[str] = []
    for theorem in theorems:
        if theorem not in printed:
            found.append(
                f"{theorem}: Lean printed no axioms for it; is the name or its module in quality/theorems.txt wrong?"
            )
        found += [
            f"{theorem} depends on {axiom}, which quality/lean-axioms.txt does not allow"
            for axiom in printed.get(theorem, [])
            if axiom not in allowed
        ]
    return found


def main(args: list[str]) -> None:
    if len(args) == SOURCE_ARGS and args[0] == "source":
        print(source(claims(Path(args[1]).read_text())), end="")
        return
    if len(args) != CHECK_ARGS or args[0] != "check":
        sys.exit("usage: scripts/lean_axioms.py source <theorems> | check <theorems> <allowed> <lean-output>")
    theorems = [theorem for _, theorem in claims(Path(args[1]).read_text())]
    allowed = set(listed(Path(args[2]).read_text()))
    found = problems(theorems, Path(args[3]).read_text(), allowed)
    for line in found:
        print(line)
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main(sys.argv[1:])
