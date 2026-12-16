#!/usr/bin/env python3
# usage: scripts/move-tests.py <tests.rs> <child> <fn>...
import re
import sys
from pathlib import Path

OPERANDS = 3


def item_span(lines: list[str], name: str) -> tuple[int, int]:
    head = re.compile(r"^(?:pub(?:\([^)]*\))? )?(?:const )?fn " + re.escape(name) + r"\b")
    at = next(i for i, line in enumerate(lines) if head.match(line))
    start = at
    while start > 0 and lines[start - 1].startswith(("#[", "///")):
        start -= 1
    depth, opened = 0, False
    for close in range(at, len(lines)):
        depth += lines[close].count("{") - lines[close].count("}")
        opened = opened or "{" in lines[close]
        if opened and depth == 0:
            end = close
            while end + 1 < len(lines) and lines[end + 1] == "":
                end += 1
            return start, end + 1
    sys.exit(f"no end for {name}")


def target_of(path: Path, child: str) -> Path:
    return path.with_suffix("") / f"{child}.rs"


def main(args: list[str]) -> None:
    if len(args) < OPERANDS:
        sys.exit("usage: scripts/move-tests.py <tests.rs> <child> <fn>...")
    path, child, names = Path(args[0]), args[1], args[2:]
    lines = path.read_text().split("\n")
    moved: list[str] = []
    for name in names:
        start, end = item_span(lines, name)
        moved.append("\n".join(lines[start:end]).rstrip("\n"))
        del lines[start:end]
    text = "\n".join(lines).rstrip("\n") + "\n"
    mods = list(re.finditer(r"^mod [a-z_0-9]+;\n", text, re.MULTILINE))
    at = mods[-1].end() if mods else len(text)
    text = text[:at] + ("" if mods else "\n") + f"mod {child};\n" + text[at:]
    path.write_text(text)
    target = target_of(path, child)
    target.parent.mkdir(exist_ok=True)
    old = target.read_text().rstrip("\n") + "\n\n" if target.exists() else "use super::*;\n\n"
    target.write_text(old + "\n\n".join(moved) + "\n")
    print(target)


if __name__ == "__main__":
    main(sys.argv[1:])
