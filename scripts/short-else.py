#!/usr/bin/env python3
# usage: scripts/short-else.py [--fix] file.rs...
import re
import sys
from pathlib import Path

LONG = re.compile(r"^( *)(let [^\n]* else) \{\n *((?:return|continue|break)[^;\n]*);\n *\};$", re.MULTILINE)
WIDTH = 100


def short(match: re.Match[str]) -> str:
    line = f"{match[1]}{match[2]} {{ {match[3]} }};"
    return line if len(line) <= WIDTH else match[0]


def main(args: list[str]) -> int:
    fix = args[:1] == ["--fix"]
    found = 0
    for path in map(Path, args[fix:]):
        text = path.read_text(encoding="utf-8")
        new = LONG.sub(short, text)
        if new == text:
            continue
        if fix:
            path.write_text(new, encoding="utf-8")
        else:
            found += 1
            print(f"{path}: a let-else that only exits fits on one line")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
