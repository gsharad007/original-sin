#!/usr/bin/env python3
# usage: scripts/comments.py list [path...] | apply plan | drop-docs [path...]
import pathlib
import re
import subprocess
import sys
from collections.abc import Callable, Iterator
from dataclasses import dataclass

SLASH = (".rs", ".slint", ".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".cs")
HASH = (".sh", ".py", ".ps1", ".toml", ".yml", ".yaml", ".feature", "Dockerfile")
DASH = (".lean",)
SKIP = ("vendor/", "spikes/", "supply-chain/")
USAGE_LINES = 3
ALLOWED = re.compile(r"^(HACK|WORKAROUND|WHY): \S")
SOURCE = re.compile(r"https://\S+")
DIRECTIVE = re.compile(r"^(shellcheck (source|shell)=|syntax=)")
WAIVER = re.compile(r"\b(noqa|type: *ignore|pyright: *ignore|NOLINT|shellcheck disable|eslint-disable)")
PINNED = re.compile(r"\buses: [^@\s]+@(?:[0-9a-f]{40}|[0-9a-f]{64}) # v\d+(\.\d+)*$")
DOCSTRING = re.compile(r'^\s*[rRbBuUfF]?("""|\'\'\')')
DEFINITION = re.compile(r"\s*(async def|def|class) .*:\s*$")
DOC_LINE = re.compile(r"^\s*//[/!]")
LEAN_DOC = re.compile(r"^\s*/-[-!]")
DOC_RECORD = "comments:doc-comments"


@dataclass(frozen=True)
class Syntax:
    line: re.Pattern[str]
    block: re.Pattern[str] | None
    marker: str
    quotes: str


SYNTAX = {
    SLASH: Syntax(re.compile(r"(?<![:/])//"), re.compile(r"(?<![:/])/\*"), "//", '"'),
    HASH: Syntax(re.compile(r"(^|\s)#(?!!)"), re.compile(r"^\s*<#"), "#", "\"'"),
    DASH: Syntax(re.compile(r"(^|\s)--(\s|$)"), re.compile(r"(^|\s)/-"), "--", '"'),
}


def syntax_of(name: str) -> Syntax | None:
    return next((syntax for suffixes, syntax in SYNTAX.items() if name.endswith(suffixes)), None)


def outside_string(quotes: str, line: str, at: int) -> bool:
    return all(line[:at].count(quote) % 2 == 0 for quote in quotes)


def first_match(syntax: Syntax, pattern: re.Pattern[str], line: str) -> int | None:
    matches = (match for match in pattern.finditer(line) if outside_string(syntax.quotes, line, match.start()))
    found = next(matches, None)
    return None if found is None else found.start() + len(found.group(0)) - len(found.group(0).lstrip())


def comment_text(syntax: Syntax, line: str) -> str | None:
    at = first_match(syntax, syntax.line, line)
    return None if at is None else line[at + len(syntax.marker) :].strip()


def is_directive(number: int, line: str, text: str) -> bool:
    usage = number <= USAGE_LINES and text.startswith("usage: ")
    requires = number == 1 and line.startswith("#Requires -")
    return usage or requires or DIRECTIVE.match(text) is not None or PINNED.search(line) is not None


def is_doc(line: str, *, docs: bool) -> bool:
    return docs and (DOC_LINE.match(line) is not None or LEAN_DOC.match(line) is not None)


def verdict(syntax: Syntax, number: int, line: str, text: str, *, docs: bool) -> str | None:
    if WAIVER.search(text):
        return "inline lint waiver: record the exception in the tool's config"
    if syntax.marker == "//" and text.startswith(("/", "!")):
        return None if is_doc(line, docs=docs) else "doc comment: attach docs with #[doc = include_str!(...)]"
    if is_directive(number, line, text) or ALLOWED.match(text) or SOURCE.search(text):
        return None
    return "comment: delete it, or keep one HACK:, WORKAROUND:, WHY: or source-link line"


def is_docstring(lines: list[str], index: int) -> bool:
    if not DOCSTRING.match(lines[index]):
        return False
    code = [line for line in lines[:index] if line.strip() and not line.lstrip().startswith("#")]
    return not code or DEFINITION.match(code[-1]) is not None


def line_findings(name: str, lines: list[str], index: int, *, docs: bool) -> Iterator[str]:
    syntax = syntax_of(name)
    line = lines[index]
    if syntax is None:
        return
    block = syntax.block is not None and first_match(syntax, syntax.block, line) is not None
    if block and not is_doc(line, docs=docs):
        yield "block comment: use one line"
    if name.endswith(".py") and is_docstring(lines, index):
        yield "docstring: delete it"
    text = comment_text(syntax, line)
    reason = None if text is None else verdict(syntax, index + 1, line, text, docs=docs)
    if reason is not None:
        yield reason


def is_comment_only(name: str, number: int, line: str, *, docs: bool) -> bool:
    syntax = syntax_of(name)
    if syntax is None or not line.lstrip().startswith(syntax.marker) or is_doc(line, docs=docs):
        return False
    text = comment_text(syntax, line)
    return text is not None and not is_directive(number, line, text)


def run_starts(name: str, lines: list[str], *, docs: bool) -> Iterator[int]:
    for index in range(1, len(lines)):
        first = is_comment_only(name, index, lines[index - 1], docs=docs)
        pair = first and is_comment_only(name, index + 1, lines[index], docs=docs)
        starts = index == 1 or not is_comment_only(name, index - 1, lines[index - 2], docs=docs)
        if pair and starts:
            yield index


def findings(name: str, text: str, *, docs: bool = False) -> list[tuple[int, str]]:
    lines = text.splitlines()
    found = [
        (index + 1, reason) for index in range(len(lines)) for reason in line_findings(name, lines, index, docs=docs)
    ]
    found += [(start, "comment over one line: keep one line") for start in run_starts(name, lines, docs=docs)]
    return sorted(set(found))


def rewrite(name: str, line: str, action: str) -> str | None:
    syntax = syntax_of(name)
    at = None if syntax is None else first_match(syntax, syntax.line, line)
    if syntax is None or at is None:
        sys.exit(f"{name}: no comment in {line}")
    code, text = line[:at].rstrip(), line[at + len(syntax.marker) :].strip()
    if action == "delete":
        return code or None
    return f"{line[:at]}{syntax.marker} {action}: {text}"


def drop_docs(text: str) -> str:
    return "".join(line for line in text.splitlines(keepends=True) if not DOC_LINE.match(line))


def is_checked(name: str) -> bool:
    return syntax_of(name) is not None and not name.startswith(SKIP)


def tracked(paths: list[str]) -> list[pathlib.Path]:
    command = ["git", "ls-files", "--cached", "--others", "--exclude-standard", *paths]
    listed = subprocess.run(command, capture_output=True, text=True, check=True).stdout.split()
    return [pathlib.Path(name) for name in listed if is_checked(name)]


def docs_recorded() -> bool:
    record = pathlib.Path("quality/deviations.txt")
    lines = record.read_text().splitlines() if record.exists() else []
    return any(line.split("\t", 1)[0] == DOC_RECORD for line in lines)


def show(paths: list[str]) -> None:
    docs = docs_recorded()
    for path in tracked(paths):
        for number, reason in findings(str(path), path.read_text(), docs=docs):
            print(f"{path}:{number}: {reason}")


def apply(paths: list[str]) -> None:
    plan: dict[str, dict[int, str]] = {}
    for entry in pathlib.Path(paths[0]).read_text().split("\n"):
        if entry.strip():
            place, action = entry.split()
            name, number = place.rsplit(":", 1)
            plan.setdefault(name, {})[int(number)] = action
    for name, actions in plan.items():
        lines = pathlib.Path(name).read_text().split("\n")
        for number in sorted(actions, reverse=True):
            changed = rewrite(name, lines[number - 1], actions[number])
            lines[number - 1 : number] = [] if changed is None else [changed]
        pathlib.Path(name).write_text("\n".join(lines))


def drop(paths: list[str]) -> None:
    for path in tracked(paths or ["*.rs"]):
        path.write_text(drop_docs(path.read_text()))


COMMANDS: dict[str, Callable[[list[str]], None]] = {"list": show, "apply": apply, "drop-docs": drop}


def main(argv: list[str]) -> None:
    command = argv[1] if len(argv) > 1 else ""
    if command not in COMMANDS or (command == "apply" and len(argv[2:]) != 1):
        sys.exit("usage: scripts/comments.py list [path...] | apply plan | drop-docs [path...]")
    COMMANDS[command](argv[2:])


if __name__ == "__main__":
    main(sys.argv)
