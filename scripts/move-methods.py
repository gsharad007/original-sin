#!/usr/bin/env python3
# usage: scripts/move-methods.py <file.rs> <child> <fn>...
import re
import sys
from pathlib import Path

VISIBILITY = r"^(?:pub(?:\([^)]*\))? )?"
KINDS = r"(?:(?:async |const |unsafe )*fn |const |static |struct |enum |type |trait |union |mod )"
ITEM = re.compile(VISIBILITY + KINDS + r"([A-Za-z_][A-Za-z0-9_]*)", re.MULTILINE)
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


def item_span(lines: list[str], name: str) -> tuple[int, int]:
    head = re.compile(r"^    (pub(\([^)]*\))? )?(const |async |unsafe )*fn " + re.escape(name) + r"\b")
    at = next(i for i, line in enumerate(lines) if head.match(line))
    start = at
    while lines[start - 1].startswith(("    #", "    //")) or lines[start - 1] == "    )]":
        if lines[start - 1] == "    )]":
            while not lines[start - 1].startswith("    #["):
                start -= 1
        start -= 1
    end = next(i for i in range(at, len(lines)) if lines[i] == "    }")
    return start, end + 1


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


def widen(text: str, parent: list[str]) -> str:
    def fix(m: re.Match[str]) -> str:
        vis = m.group(1) or ""
        if vis == "":
            return "    pub(super) "
        if vis.strip() == "pub(super)":
            return "    pub(in " + "::".join(parent[:-1]) + ") "
        return m.group(0)

    head = re.compile(r"^    (pub(?:\([^)]*\))? )?(?=(?:const |async |unsafe )*fn )", re.MULTILINE)
    return head.sub(fix, text, count=1)


def main(args: list[str]) -> None:
    if len(args) < OPERANDS:
        sys.exit("usage: scripts/move-methods.py <file.rs> <child> <fn>...")
    path, child, names = Path(args[0]), args[1], args[2:]
    lines = path.read_text().split("\n")
    parent = module_path(path)
    moved: list[str] = []
    first = item_span(lines, names[0])[0]
    header = next(line for line in reversed(lines[:first]) if re.match(r"^impl\b.*\{$", line))
    for name in names:
        start, end = item_span(lines, name)
        body = widen("\n".join(lines[start:end]), parent)
        moved.append(re.sub(r"\bsuper::", "::".join(parent[:-1]) + "::", body))
        del lines[start:end]
        if lines[start - 1] == "" and lines[start] == "":
            del lines[start]
    text = "\n".join(lines)
    uses = re.findall(r"^(?:pub(?:\([^)]*\))? )?use [^;]*;", text, re.MULTILINE | re.DOTALL)
    uses = [re.sub(r"^pub(?:\([^)]*\))? use ", "use ", u) for u in uses]
    grand = "::".join(parent[:-1]) + "::"
    uses = [re.sub(r"\bsuper::", grand, u) for u in uses]
    for name in (m[1] for m in MODS.finditer(text) if not gated(text, m.start())):
        uses = [re.sub(r"^use " + name + "::", "use super::" + name + "::", u) for u in uses]
    own = {m[1] for m in ITEM.finditer(text) if not gated(text, m.start())} - {"tests"}
    own = sorted(own - imported(uses))
    if own:
        uses.append("use super::{" + ", ".join(own) + "};")
    body = "\n".join(uses) + "\n\n" + header + "\n" + "\n\n".join(moved) + "\n}\n"
    owner = path.parent if path.stem in ("lib", "main", "mod") else path.with_suffix("")
    target = owner / f"{child}.rs"
    target.parent.mkdir(exist_ok=True)
    target.write_text(body)
    last_use = list(re.finditer(r"^(?:pub(?:\([^)]*\))? )?use [^;]*;\n", text, re.MULTILINE | re.DOTALL))[-1]
    text = text[: last_use.end()] + "\n" + f"mod {child};\n" + text[last_use.end() :]
    path.write_text(text)
    print(target)


if __name__ == "__main__":
    main(sys.argv[1:])
