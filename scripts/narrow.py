#!/usr/bin/env python3
# usage: scripts/narrow.py <child.rs>...
import re
import sys
from pathlib import Path

WIDE = re.compile(
    r"^(\s*)pub\((super|in [a-z_:]+)\) ((?:(?:async |const |unsafe )*fn |struct |enum |type |const |static ))"
    r"([A-Za-z_][A-Za-z0-9_]*)",
    re.MULTILINE,
)


def parent_scope(child: Path) -> list[Path]:
    folder = child.parent
    owners = (folder.with_suffix(".rs"), folder / "mod.rs", folder.parent / "lib.rs", folder.parent / "main.rs")
    files = list(folder.rglob("*.rs"))
    files.extend(o for o in owners if o.exists() and (o.stem not in ("lib", "main") or folder.name == "src"))
    return [f for f in files if f != child]


def module_scope(child: Path, path: str) -> list[Path]:
    src = next(p for p in child.parents if p.name == "src")
    folder = src.joinpath(*path.split("::")[1:])
    files = list(folder.rglob("*.rs")) if folder.is_dir() else []
    files += [f for f in (folder.with_suffix(".rs"), folder / "mod.rs") if f.exists()]
    if folder == src:
        files = list(src.rglob("*.rs"))
    return [f for f in files if f != child]


def used_elsewhere(name: str, files: list[Path]) -> bool:
    word = re.compile(r"\b" + re.escape(name) + r"\b")
    return any(word.search(f.read_text()) for f in files)


def narrow(child: Path) -> list[str]:
    text = child.read_text()
    others = parent_scope(child)
    kept: list[str] = []

    def fix(match: re.Match[str]) -> str:
        scope = others if match.group(2) == "super" else module_scope(child, match.group(2)[len("in ") :])
        if used_elsewhere(match.group(4), scope):
            return match.group(0)
        kept.append(match.group(4))
        return match.group(1) + match.group(3) + match.group(4)

    child.write_text(WIDE.sub(fix, text))
    return kept


def main(args: list[str]) -> None:
    for name in args:
        for item in narrow(Path(name)):
            print(f"{name}: {item}")


if __name__ == "__main__":
    main(sys.argv[1:])
