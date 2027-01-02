#!/usr/bin/env python3
# usage: scripts/changelog.py check | draft | release X.Y.Z | notes X.Y.Z (check; list commits; date; print a release)
import itertools
import re
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

TIMEOUT = 120

FILE = Path("CHANGELOG.md")
KINDS = ("Added", "Changed", "Deprecated", "Removed", "Fixed", "Security")
UNRELEASED = "## [Unreleased]"
VERSION = re.compile(r"^## \[(\d+)\.(\d+)\.(\d+)\] - \d{4}-\d{2}-\d{2}$")
TAG = re.compile(r"^v(\d+\.\d+\.\d+)$")
RELEASE_ARGS = 2
type Version = tuple[int, ...]


def dotted(version: Version) -> str:
    return ".".join(str(part) for part in version)


def versions(lines: list[str]) -> list[Version]:
    return [tuple(int(g) for g in m.groups()) for line in lines if (m := VERSION.match(line))]


def section_problems(lines: list[str]) -> list[str]:
    sections = [line for line in lines if line.startswith("## ")]
    found = [] if sections[:1] == [UNRELEASED] else ["the first section must be ## [Unreleased]"]
    found += [f"'{s}' is not ## [X.Y.Z] - YYYY-MM-DD" for s in sections if s != UNRELEASED and not VERSION.match(s)]
    listed = versions(lines)
    pairs = itertools.pairwise(listed)
    return found + [f"{dotted(a)} is listed above {dotted(b)}: newest first" for a, b in pairs if a <= b]


def problems(text: str, tags: list[str]) -> list[str]:
    lines = text.splitlines()
    found = [] if lines[:1] == ["# Changelog"] else ["line 1 must be # Changelog"]
    found += section_problems(lines)
    kinds = ", ".join(KINDS)
    found += [f"{line} is not one of {kinds}" for line in lines if line.startswith("### ") and line[4:] not in KINDS]
    listed = {dotted(v) for v in versions(lines)}
    tagged = [m.group(1) for tag in tags if (m := TAG.match(tag))]
    return found + [f"tag v{v} has no section in CHANGELOG.md" for v in tagged if v not in listed]


def refusal(text: str, version: str) -> str | None:
    start = text.find(UNRELEASED)
    end = text.find("\n## ", start + len(UNRELEASED))
    pending = text[start : end if end >= 0 else len(text)]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        return f"{version} is not X.Y.Z"
    if f"## [{version}]" in text:
        return f"{version} is already in CHANGELOG.md"
    if start < 0 or not any(line.startswith("- ") for line in pending.splitlines()):
        return "Unreleased lists no change: curate it from scripts/changelog.py draft first"
    return None


def release(text: str, version: str, date: str) -> str:
    message = refusal(text, version)
    if message is not None:
        raise ValueError(message)
    return text.replace(UNRELEASED, f"{UNRELEASED}\n\n## [{version}] - {date}", 1)


def notes(text: str, version: str) -> str:
    lines = text.splitlines()
    starts = [n for n, line in enumerate(lines) if line.startswith(f"## [{version}] - ")]
    if not starts:
        message = f"{version} has no section in CHANGELOG.md"
        raise ValueError(message)
    rest = lines[starts[0] + 1 :]
    end = next((n for n, line in enumerate(rest) if line.startswith("## ")), len(rest))
    return "\n".join(rest[:end]).strip() + "\n"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=False, capture_output=True, text=True, timeout=TIMEOUT).stdout


def draft() -> str:
    last = git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*").strip()
    return git("log", "--no-merges", "--format=- %s", f"{last}..HEAD" if last else "HEAD")


def main(args: list[str]) -> None:
    if args == ["check"]:
        found = problems(FILE.read_text() if FILE.exists() else "", git("tag", "--list", "v*").split())
        for line in found:
            print(f"CHANGELOG.md: {line}")
        sys.exit(1 if found else 0)
    elif args == ["draft"]:
        print(draft(), end="")
    elif len(args) == RELEASE_ARGS and args[0] == "notes":
        try:
            print(notes(FILE.read_text(), args[1]), end="")
        except ValueError as error:
            sys.exit(str(error))
    elif len(args) == RELEASE_ARGS and args[0] == "release":
        message = refusal(FILE.read_text(), args[1])
        if message is not None:
            sys.exit(message)
        FILE.write_text(release(FILE.read_text(), args[1], datetime.now(UTC).date().isoformat()))
    else:
        sys.exit("usage: scripts/changelog.py check | draft | release X.Y.Z | notes X.Y.Z")


if __name__ == "__main__":
    main(sys.argv[1:])
