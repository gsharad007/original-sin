#!/usr/bin/env python3
# usage: scripts/group-imports.py <file.rs>...
import re
import sys
from pathlib import Path

USE = re.compile(r"^(?:pub(?:\([^)]*\))? )?use [^;]*;\n", re.MULTILINE | re.DOTALL)
STD = ("std", "core", "alloc")
LOCAL = ("crate", "super", "self")


def rank(use: str) -> int:
    root = re.sub(r"^(?:pub(?:\([^)]*\))? )?use (?:::)?", "", use).split("::")[0].split(";")[0]
    if root in STD:
        return 0
    if root in LOCAL:
        return 2
    return 1


def regroup(text: str) -> str:
    first = USE.search(text)
    if not first:
        return text
    end = first.start()
    block: list[str] = []
    while True:
        match = USE.match(text, end)
        if match:
            block.append(match.group(0))
            end = match.end()
        elif text.startswith("\n", end):
            end += 1
        else:
            break
    plain = [u for u in block if not u.startswith("pub")]
    shown = [u for u in block if u.startswith("pub")]
    groups = [[u for u in plain if rank(u) == r] for r in range(3)]
    parts = ["".join(g) for g in groups if g]
    if shown:
        parts.append("".join(shown))
    return text[: first.start()] + "\n".join(parts) + "\n" + text[end:]


def main(args: list[str]) -> None:
    for name in args:
        path = Path(name)
        path.write_text(regroup(path.read_text()))


if __name__ == "__main__":
    main(sys.argv[1:])
