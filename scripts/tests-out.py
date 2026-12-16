#!/usr/bin/env python3
# usage: scripts/tests-out.py crates/x/src/a.rs...
import re
import sys
from pathlib import Path

OPEN = "#[cfg(test)]\nmod tests {\n"
USAGE = "usage: scripts/tests-out.py crates/x/src/a.rs..."


def split(text: str) -> tuple[str, str]:
    at = text.index(OPEN)
    end = text.index("\n}\n", at) + 1
    body = text[at + len(OPEN) : end]
    lines = [line.removeprefix("    ") for line in body.strip("\n").split("\n")]
    return text[:at] + "#[cfg(test)]\nmod tests;\n" + text[end + 2 :], "\n".join(lines) + "\n"


def target_of(path: Path) -> Path:
    if path.stem in ("lib", "main", "mod"):
        return path.parent / "tests.rs"
    return path.with_suffix("") / "tests.rs"


def deeper(tests: str) -> str:
    return re.sub(r'(include_(?:bytes|str)!\(")(?=\.\./|[^/"])', r"\1../", tests)


def main(args: list[str]) -> None:
    if not args or args[0].startswith("-"):
        sys.exit(USAGE)
    for path in map(Path, args):
        kept, tests = split(path.read_text())
        target = target_of(path)
        if target.parent != path.parent:
            tests = deeper(tests)
        target.parent.mkdir(exist_ok=True)
        target.write_text(tests)
        path.write_text(kept)
        print(f"{path} -> {target}")


if __name__ == "__main__":
    main(sys.argv[1:])
