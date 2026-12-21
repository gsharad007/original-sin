#!/usr/bin/env python3
# usage: scripts/md_blanks.py [--fix] file.md... (blank lines around headings and lists: markdownlint MD022, MD032)
import re
import sys
from pathlib import Path

HEADING = re.compile(r"^#{1,6} ")
ITEM = re.compile(r"^\s*([-*+]|\d+\.) ")
FENCE = re.compile(r"^\s*(```|~~~)")
FRONT = "---"


def front_matter_end(lines: list[str]) -> int:
    if lines[:1] != [FRONT]:
        return 0
    return next((number + 1 for number, line in enumerate(lines[1:], start=1) if line == FRONT), 0)


def kinds(lines: list[str]) -> list[str]:
    skip = front_matter_end(lines)
    out = ["code"] * skip
    fenced = in_list = False
    for line in lines[skip:]:
        opens = bool(FENCE.match(line))
        fenced ^= opens
        if fenced or opens:
            out.append("code")
            continue
        in_list = bool(ITEM.match(line)) or (in_list and line.startswith(" ") and line.strip() != "")
        out.append("blank" if not line.strip() else "heading" if HEADING.match(line) else "list" if in_list else "text")
    return out


def needs_blank(before: str, after: str) -> bool:
    if "blank" in (before, after) or before == after == "code":
        return False
    return "heading" in (before, after) or (before == "list") != (after == "list")


def fix(text: str) -> str:
    lines = text.split("\n")
    kind = kinds(lines)
    out: list[str] = []
    for number, line in enumerate(lines):
        if number > 0 and needs_blank(kind[number - 1], kind[number]):
            out.append("")
        out.append(line)
    return "\n".join(out)


def main(args: list[str]) -> int:
    write = args[:1] == ["--fix"]
    found = 0
    for path in map(Path, args[write:]):
        text = path.read_text()
        new = fix(text)
        if new == text:
            continue
        found += 1
        if write:
            path.write_text(new)
        print(f"{path}: needs blank lines around headings or lists")
    return 0 if write or not found else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
