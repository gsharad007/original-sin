#!/usr/bin/env python3
# usage: scripts/dependabot.py message | paths (Dependabot message as a subject; fails on paths an update may not touch)
import re
import sys
from pathlib import PurePosixPath

SUBJECT_MAX = 72
COMMAND_ARGS = 2
GROUPED = re.compile(r"^Updates `([^`]+)` from \S+ to (\S+)$")
SINGLE = re.compile(r"^Bump (\S+) from \S+ to (\S+?)(?: in \S+)?$")
GROUP = re.compile(r"^Bump the (\S+) group")
MANIFESTS = frozenset({"Cargo.toml", "Cargo.lock"})
LOCKED = frozenset(
    {
        "quality/requirements.in",
        "quality/requirements.txt",
        "quality/overrides.txt",
        "quality/go/go.mod",
        "quality/go/go.sum",
        "quality/node/package.json",
        "quality/node/package-lock.json",
    },
)


def spoken(items: list[str]) -> str:
    return items[0] if len(items) == 1 else ", ".join(items[:-1]) + " and " + items[-1]


def message(text: str) -> str:
    lines = text.splitlines()
    title = lines[0] if lines else ""
    moved = [m.groups() for line in lines if (m := GROUPED.match(line))]
    if not moved and (m := SINGLE.match(title)):
        moved = [m.groups()]
    if not moved:
        refused = f"no update named in: {title}"
        raise ValueError(refused)
    subject = "Updating " + spoken([f"{name} to {version}" for name, version in moved])
    if len(subject) <= SUBJECT_MAX:
        return subject
    group = GROUP.match(title)
    where = f" in the {group.group(1)} group" if group else ""
    return f"Updating {len(moved)} packages{where}"


def paths(changed: list[str]) -> list[str]:
    allowed = [p for p in changed if p in LOCKED or PurePosixPath(p).name in MANIFESTS]
    return [f"{p}: an unattended update may not change this file" for p in changed if p not in allowed]


def run(command: str, text: str) -> tuple[str, int]:
    if command == "message":
        try:
            return message(text), 0
        except ValueError as refused:
            return str(refused), 1
    if command == "paths":
        found = paths([line for line in text.splitlines() if line])
        return "\n".join(found), 1 if found else 0
    return "usage: scripts/dependabot.py message | paths", 2


def main() -> int:
    command = sys.argv[1] if len(sys.argv) == COMMAND_ARGS else ""
    output, status = run(command, sys.stdin.read())
    if output:
        print(output)
    return status


if __name__ == "__main__":
    sys.exit(main())
