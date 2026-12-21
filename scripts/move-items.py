#!/usr/bin/env python3
# usage: scripts/move-items.py <file.rs> <child> <first-last>...
import re
import sys
from pathlib import Path

VISIBILITY = r"^(?:pub(?:\([^)]*\))? )?"
KINDS = r"(?:(?:async |const |unsafe )*fn |const |static |struct |enum |type |trait |union |mod )"
ITEM = re.compile(VISIBILITY + KINDS + r"([A-Za-z_][A-Za-z0-9_]*)", re.MULTILINE)
OPENING = r"(?:(?:async |const |unsafe )*fn |const |static |struct |enum |type |trait )"
OPEN = re.compile(r"^(pub(?:\([^)]*\))? )?(?=" + OPENING + ")")
OPERANDS = 3
MODS = re.compile(r"^(?:pub(?:\([^)]*\))? )?mod ([a-z_][a-z0-9_]*);", re.MULTILINE)


def gated(text: str, at: int) -> bool:
    before = text[:at].rstrip("\n").rsplit("\n", 1)[-1]
    return before.startswith("#[cfg")


def module_path(path: Path) -> list[str]:
    parts = list(path.with_suffix("").parts)
    parts = parts[parts.index("src") + 1 :]
    if parts[-1] in ("lib", "main", "mod"):
        parts.pop()
    return ["crate", *parts]


def widen(line: str, grand: str) -> str:
    match = OPEN.match(line)
    if not match:
        return line
    vis = (match.group(1) or "").strip()
    if vis == "":
        return "pub(super) " + line
    if vis == "pub(super)":
        return "pub(in " + grand + ") " + line[len(match.group(1)) :]
    return line


def widen_methods(text: str, grand: str) -> str:
    out: list[str] = []
    inherent = False
    for line in text.split("\n"):
        if re.match(r"^(?:unsafe )?impl\b", line):
            inherent = " for " not in line
        elif line and not line.startswith((" ", "}")):
            inherent = False
        method = inherent and line.startswith("    ") and not line.startswith("     ")
        out.append("    " + widen(line[4:], grand) if method else line)
    return "\n".join(out)


def imported(uses: list[str]) -> set[str]:
    names: set[str] = set()
    for use in uses:
        tail = re.sub(r"\s+", " ", use[len("use ") : -1])
        inner = tail[tail.index("{") + 1 : tail.rindex("}")] if "{" in tail else tail.rsplit("::", 1)[-1]
        for part in inner.split(","):
            word = part.strip().split(" as ")[-1].rsplit("::", 1)[-1].strip()
            if word and word not in ("self", "*"):
                names.add(word)
    return names


def listed(names: list[str]) -> str:
    return names[0] if len(names) == 1 else "{" + ", ".join(names) + "}"


def spans(args: list[str]) -> list[tuple[int, int]]:
    found: list[tuple[int, int]] = []
    for arg in args:
        first, last = arg.split("-")
        found.append((int(first) - 1, int(last)))
    return sorted(found, reverse=True)


def target_of(path: Path, child: str) -> Path:
    if path.stem in ("lib", "main", "mod"):
        return path.parent / f"{child}.rs"
    return path.with_suffix("") / f"{child}.rs"


def main(args: list[str]) -> None:
    if len(args) < OPERANDS:
        sys.exit("usage: scripts/move-items.py <file.rs> <child> <first-last>...")
    path, child = Path(args[0]), args[1]
    lines = path.read_text().split("\n")
    parent = module_path(path)
    grand = "::".join(parent[:-1]) if len(parent) > 1 else "crate"
    chunks: list[list[str]] = []
    for start, end in spans(args[2:]):
        chunks.insert(0, lines[start:end])
        del lines[start:end]
        while start < len(lines) and lines[start] == "" and lines[start - 1] == "":
            del lines[start]
    moved = "\n".join("\n".join(chunk).strip("\n") for chunk in chunks)
    moved = "\n".join(widen(line, grand) for line in moved.split("\n"))
    moved = widen_methods(moved, grand)
    moved = re.sub(r"\bsuper::", grand + "::", moved)
    text = "\n".join(lines)
    uses = re.findall(r"^(?:pub(?:\([^)]*\))? )?use [^;]*;", text, re.MULTILINE | re.DOTALL)
    uses = [re.sub(r"^pub(?:\([^)]*\))? use ", "use ", u) for u in uses]
    uses = [re.sub(r"\bsuper::", grand + "::", u) for u in uses]
    for name in (m[1] for m in MODS.finditer(text) if not gated(text, m.start())):
        uses = [re.sub(r"^use " + name + "::", "use super::" + name + "::", u) for u in uses]
    own = {m[1] for m in ITEM.finditer(text) if not gated(text, m.start())} - {"tests"}
    own = sorted(own - imported(uses))
    if own:
        uses.append("use super::{" + ", ".join(own) + "};")
    public = sorted({m[1] for m in re.finditer(r"^pub " + KINDS + r"([A-Za-z_]\w*)", moved, re.MULTILINE)})
    private = sorted({m[1] for m in ITEM.finditer(moved)} - set(public) - {"tests"})
    target = target_of(path, child)
    target.parent.mkdir(exist_ok=True)
    target.write_text("\n".join(uses) + "\n\n" + moved + "\n")
    links = f"mod {child};\n"
    if public:
        links += f"pub use {child}::{listed(public)};\n"
    if private:
        links += f"use {child}::{listed(private)};\n"
    last_use = list(re.finditer(r"^(?:pub(?:\([^)]*\))? )?use [^;]*;\n", text, re.MULTILINE | re.DOTALL))[-1]
    text = text[: last_use.end()] + "\n" + links + text[last_use.end() :]
    path.write_text(text)
    print(target)


if __name__ == "__main__":
    main(sys.argv[1:])
