#!/usr/bin/env python3
# usage: scripts/clean_unicode.py [--fix] [--repo | --base ref] [path...]
import argparse
import subprocess
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

ASCII_END = 0x80
SUFFIXES = (".rs", ".feature", ".toml", ".ron", ".py", ".sh", ".ps1", ".yml", ".yaml", ".json", ".slint", ".md")

REPLACEMENTS = {
    "\u2014": ("em-dash", "--"),
    "\u2013": ("en-dash", "-"),
    "\u2192": ("right-arrow", "->"),
    "\u2190": ("left-arrow", "<-"),
    "\u21d2": ("double-r-arrow", "=>"),
    "\u2018": ("left-squote", "'"),
    "\u2019": ("right-squote", "'"),
    "\u201c": ("left-dquote", '"'),
    "\u201d": ("right-dquote", '"'),
    "\u2026": ("ellipsis", "..."),
    "\u00d7": ("mult-sign", "x"),
    "\u00a0": ("nbsp", " "),
    "\u200b": ("zwsp", ""),
    "\ufeff": ("BOM", ""),
    "\u2022": ("bullet", "*"),
    "\u2265": ("gte", ">="),
    "\u2264": ("lte", "<="),
    "\u2260": ("neq", "!="),
    "\u00b1": ("plus-minus", "+/-"),
    "\u2248": ("approx-eq", "~="),
}


@dataclass(frozen=True)
class Finding:
    line: int
    name: str
    fixable: bool


def scan_text(text: str) -> list[Finding]:
    findings: list[Finding] = []
    for number, line in enumerate(text.splitlines(), start=1):
        for char in line:
            if ord(char) < ASCII_END:
                continue
            known = REPLACEMENTS.get(char)
            name = known[0] if known else f"U+{ord(char):04X}"
            findings.append(Finding(number, name, known is not None))
    return findings


def fix_text(text: str) -> str:
    return "".join(REPLACEMENTS[c][1] if c in REPLACEMENTS else c for c in text)


def git_lines(args: list[str]) -> list[str]:
    result = subprocess.run(["git", *args], capture_output=True, text=True, check=True)
    return [line for line in result.stdout.splitlines() if line]


def changed_files(base: str) -> list[str]:
    names = set(git_lines(["diff", "--name-only", "--diff-filter=d", base]))
    names.update(git_lines(["ls-files", "--others", "--exclude-standard"]))
    return sorted(names)


def select_files(args: argparse.Namespace) -> list[Path]:
    paths: list[str] = args.paths
    if paths:
        return [Path(p) for p in paths]
    if args.repo:
        return [Path(p) for p in git_lines(["ls-files"])]
    return [Path(p) for p in changed_files(str(args.base))]


def check_file(path: Path, *, fix: bool) -> int:
    try:
        text = path.read_bytes().decode("utf-8")
    except UnicodeDecodeError:
        print(f"{path}: not UTF-8, skipped")
        return 0
    findings = scan_text(text)
    for finding in findings:
        action = "fixed" if fix and finding.fixable else ""
        print(f"{path}:{finding.line}: {finding.name} {action}".rstrip())
    if not fix or not findings:
        return len(findings)
    path.write_bytes(fix_text(text).encode("utf-8"))
    return sum(1 for finding in findings if not finding.fixable)


def parse_args(argv: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Find, and with --fix replace, non-ASCII characters.")
    parser.add_argument("paths", nargs="*", help="files to check (default: files changed since --base)")
    parser.add_argument("--fix", action="store_true", help="replace the characters with known ASCII forms")
    scope = parser.add_mutually_exclusive_group()
    scope.add_argument("--repo", action="store_true", help="every tracked file")
    scope.add_argument("--base", default="HEAD", help="git ref to diff against (default HEAD)")
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        files = select_files(args)
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"could not list files: {error}")
        return 2
    wanted = (path for path in files if path.suffix in SUFFIXES and path.is_file())
    fix = bool(args.fix)
    remaining = sum(check_file(path, fix=fix) for path in wanted)
    print("clean" if remaining == 0 else f"{remaining} non-ASCII character(s) remain")
    return 0 if remaining == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
