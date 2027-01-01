#!/usr/bin/env python3
# usage: scripts/workspace.py crates|bins|libs|deps|roots|affected <base>|version [X.Y.Z] (affected: * is every crate)
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path, PurePath
from typing import Any

TIMEOUT = 600

type Metadata = dict[str, Any]


@dataclass(frozen=True)
class Crate:
    name: str
    dir: str
    published: bool
    dev: tuple[str, ...]
    bins: tuple[str, ...]


def crate_of(package: Metadata, root: PurePath) -> Crate:
    dependencies: list[Metadata] = package["dependencies"]
    targets: list[Metadata] = package["targets"]
    return Crate(
        name=str(package["name"]),
        dir=PurePath(package["manifest_path"]).parent.relative_to(root).as_posix(),
        published=package["publish"] != [],
        dev=tuple(sorted(str(d["name"]) for d in dependencies if d["kind"] == "dev")),
        bins=tuple(str(t["name"]) for t in targets if "bin" in t["kind"]),
    )


def crates(metadata: Metadata) -> list[Crate]:
    members = set(metadata["workspace_members"])
    root = PurePath(metadata["workspace_root"])
    packages: list[Metadata] = metadata["packages"]
    return sorted((crate_of(p, root) for p in packages if p["id"] in members), key=lambda crate: crate.name)


ROOT_KINDS = {"lib", "bin", "proc-macro"}


def roots(metadata: Metadata) -> list[tuple[str, str]]:
    members = set(metadata["workspace_members"])
    root = PurePath(metadata["workspace_root"])
    packages: list[Metadata] = sorted((p for p in metadata["packages"] if p["id"] in members), key=lambda p: p["name"])
    return [
        (str(p["name"]), PurePath(t["src_path"]).relative_to(root).as_posix())
        for p in packages
        for t in p["targets"]
        if ROOT_KINDS.intersection(t["kind"])
    ]


LIB_KINDS = {"lib", "rlib", "proc-macro"}


def libs(metadata: Metadata) -> list[str]:
    members = set(metadata["workspace_members"])
    packages: list[Metadata] = metadata["packages"]
    return sorted(
        str(p["name"])
        for p in packages
        if p["id"] in members and any(LIB_KINDS.intersection(t["kind"]) for t in p["targets"])
    )


def built_on(node: Metadata) -> list[str]:
    deps: list[Metadata] = node["deps"]
    return [str(d["pkg"]) for d in deps if any(k["kind"] != "dev" for k in d["dep_kinds"])]


def closure(start: str, edges: dict[str, list[str]]) -> set[str]:
    seen: set[str] = set()
    todo = list(edges[start])
    while todo:
        current = todo.pop()
        if current not in seen:
            seen.add(current)
            todo.extend(edges[current])
    return seen


def reaches(metadata: Metadata) -> dict[str, tuple[str, ...]]:
    packages: list[Metadata] = metadata["packages"]
    nodes: list[Metadata] = metadata["resolve"]["nodes"]
    names = {str(p["id"]): str(p["name"]) for p in packages}
    edges = {str(n["id"]): built_on(n) for n in nodes}
    members: list[str] = metadata["workspace_members"]
    return {names[m]: tuple(sorted({names[d] for d in closure(m, edges)})) for m in members}


DOCUMENTS = ("docs/", ".claude/")


def document(path: str) -> bool:
    return path.startswith(DOCUMENTS) or ("/" not in path and (path.endswith(".md") or path.startswith("LICENSE")))


def affected(metadata: Metadata, changed: list[str]) -> list[str] | None:
    members = crates(metadata)
    names = {crate.name for crate in members}
    built_from: dict[str, set[str]] = {
        str(p["name"]): {str(d["name"]) for d in p["dependencies"]} & names for p in metadata["packages"]
    }
    picked: set[str] = set()
    for path in changed:
        owners = {crate.name for crate in members if crate.dir != "." and path.startswith(crate.dir + "/")}
        if not owners and not document(path):
            return None
        picked |= owners
    while more := {name for name in names - picked if built_from[name] & picked}:
        picked |= more
    return sorted(picked)


VERSION_TABLES = frozenset({"workspace.package", "package"})
TABLE = re.compile(r"\s*\[\s*([^\[\]]+?)\s*\]\s*(?:#.*)?")
VERSION = re.compile(r'(\s*version\s*=\s*")([^"]*)(".*)')


def version_lines(lines: list[str]) -> list[int]:
    table = ""
    found: list[int] = []
    for n, line in enumerate(lines):
        if header := TABLE.fullmatch(line):
            table = header.group(1)
        elif table in VERSION_TABLES and VERSION.fullmatch(line):
            found.append(n)
    return found


def version_of(text: str) -> str | None:
    lines = text.splitlines()
    match = next((VERSION.fullmatch(lines[n]) for n in version_lines(lines)), None)
    return match.group(2) if match else None


def with_version(text: str, version: str) -> str:
    lines = text.splitlines(keepends=True)
    for n in version_lines([line.rstrip("\r\n") for line in lines]):
        body = lines[n].rstrip("\r\n")
        match = VERSION.fullmatch(body)
        if match:
            lines[n] = match.group(1) + version + match.group(3) + lines[n][len(body) :]
    return "".join(lines)


def load(*, resolved: bool = False) -> Metadata:
    command = ["cargo", "metadata", "--format-version", "1", "--locked", *([] if resolved else ["--no-deps"])]
    return json.loads(subprocess.run(command, check=True, capture_output=True, text=True, timeout=TIMEOUT).stdout)


def print_deps() -> None:
    for crate, deps in sorted(reaches(load(resolved=True)).items()):
        for dep in deps:
            print(f"{crate}\t{dep}")


def print_crates(*, bins: bool) -> None:
    for crate in crates(load()):
        if bins:
            for name in crate.bins:
                print(name)
        else:
            print(f"{crate.name}\t{crate.dir}\t{'yes' if crate.published else 'no'}\t{','.join(crate.dev)}")


def git(*args: str) -> list[str]:
    done = subprocess.run(["git", *args], check=True, capture_output=True, text=True, timeout=TIMEOUT)
    return done.stdout.split("\0")


def print_affected(base: str) -> None:
    try:
        fork = git("merge-base", base, "HEAD")[0].strip()
    except subprocess.CalledProcessError:
        print("*")
        return
    changed = git("diff", "-z", "--name-only", "--no-renames", fork)
    untracked = git("ls-files", "-z", "--others", "--exclude-standard")
    picked = affected(load(), [path for path in changed + untracked if path])
    print("*" if picked is None else "\n".join(picked))


def version(args: list[str]) -> None:
    manifest = Path("Cargo.toml")
    text = manifest.read_text() if manifest.is_file() else ""
    if version_of(text) is None:
        sys.exit("Cargo.toml sets no version in [workspace.package] or [package]")
    if args:
        manifest.write_text(with_version(text, args[0]))
    else:
        print(version_of(text))


def main(args: list[str]) -> None:
    if args[:1] == ["version"] and len(args) <= len(["version", "X.Y.Z"]):
        version(args[1:])
        return
    if args[:1] == ["affected"] and len(args) == len(["affected", "base"]):
        print_affected(args[1])
        return
    if args not in (["crates"], ["bins"], ["libs"], ["deps"], ["roots"]):
        sys.exit("usage: scripts/workspace.py crates|bins|libs|deps|roots|affected <base>|version [X.Y.Z]")
    if args == ["libs"]:
        print("\n".join(libs(load())))
    elif args == ["deps"]:
        print_deps()
    elif args == ["roots"]:
        for crate, path in roots(load()):
            print(f"{crate}\t{path}")
    else:
        print_crates(bins=args == ["bins"])


if __name__ == "__main__":
    main(sys.argv[1:])
