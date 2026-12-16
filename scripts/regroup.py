#!/usr/bin/env python3
# usage: scripts/regroup.py <dir|file> <group> <field[=new]>...
import re
import sys
from pathlib import Path

RECEIVERS = r"\b(self|ctl|controller)"
USAGE = "usage: scripts/regroup.py <dir|file> <group> <field[=new]>..."
OPERANDS = 3


def rewrite(text: str, group: str, moves: list[tuple[str, str]]) -> str:
    for field, new in moves:
        path = r"\s*\.".join(map(re.escape, field.split(".")))
        pattern = re.compile(RECEIVERS + r"(\s*)\." + path + r"\b(?!\s*\()")
        replacement = f"\\1\\2.{group}\\2.{new}"
        text = pattern.sub(replacement, text)
    return text


def main(args: list[str]) -> None:
    if len(args) < OPERANDS:
        sys.exit(USAGE)
    root, group = Path(args[0]), args[1]
    moves = [(a.split("=")[0], a.split("=")[-1].split(".")[-1]) for a in args[2:]]
    for path in [root] if root.is_file() else sorted(root.rglob("*.rs")):
        text = path.read_text()
        new = rewrite(text, group, moves)
        if new != text:
            path.write_text(new)
            print(path)


if __name__ == "__main__":
    main(sys.argv[1:])
