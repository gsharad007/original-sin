#!/usr/bin/env python3
# usage: scripts/deviations.py (checks quality/deviations.txt, and that each exception in a tool's config has a record)
import json
import re
import sys
import tomllib
from datetime import UTC, date, datetime
from pathlib import Path
from typing import Any

type Config = dict[str, Any]

FIELDS = 6
SHAPE = "rule, site, rationale, risk, approver and expiry, tab-separated, none empty"


def records(lines: list[str]) -> list[tuple[int, list[str]]]:
    return [(n, line.split("\t")) for n, line in enumerate(lines, 1) if line.strip() and not line.startswith("#")]


def rules(lines: list[str]) -> set[str]:
    return {fields[0] for _, fields in records(lines)}


def record_problems(fields: list[str], today: date, approvers: set[str]) -> list[str]:
    if len(fields) != FIELDS or not all(f.strip() for f in fields):
        return [SHAPE]
    rule, approver, expiry = fields[0], fields[4], fields[5]
    found: list[str] = []
    if approver not in approvers:
        found.append(f"approver {approver} is not an owner in .github/CODEOWNERS")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", expiry):
        found.append(f"expiry '{expiry}' is not YYYY-MM-DD")
    elif date.fromisoformat(expiry) < today:
        found.append(f"{rule} expired on {expiry}: review it, then set a new expiry or remove the exception")
    return found


def problems(lines: list[str], today: date, approvers: set[str]) -> list[str]:
    return [f"line {n}: {p}" for n, fields in records(lines) for p in record_problems(fields, today, approvers)]


def owners(codeowners: str) -> set[str]:
    return {word[1:] for line in codeowners.splitlines() if not line.startswith("#") for word in line.split()[1:]}


def ruff_ignores(config: Config) -> set[str]:
    ignored: list[str] = config.get("lint", {}).get("ignore", [])
    return {f"ruff:{code}" for code in ignored}


def tidy_removals(text: str) -> set[str]:
    block = re.search(r"^Checks:(.*?)^\S", text, re.MULTILINE | re.DOTALL)
    checks = re.split(r"[,\s>]+", block.group(1)) if block else []
    return {f"clang-tidy:{check[1:]}" for check in checks if check.startswith("-") and check != "-*"}


def deny_ignores(config: Config) -> set[str]:
    ignored: list[str | dict[str, str]] = config.get("advisories", {}).get("ignore", [])
    return {f"cargo-deny:{entry if isinstance(entry, str) else entry['id']}" for entry in ignored}


def markdown_off(config: Config) -> set[str]:
    plugins: dict[str, dict[str, Any]] = config.get("plugins", {})
    return {f"pymarkdown:{rule.upper()}" for rule, s in plugins.items() if s.get("enabled") is False}


def yaml_off(text: str) -> set[str]:
    return {f"yamllint:{rule}" for rule in re.findall(r"^  ([\w-]+): disable$", text, re.MULTILINE)}


def overrides(text: str) -> set[str]:
    names = (re.split(r"[=<>!~; \[]", line.strip(), maxsplit=1)[0] for line in text.splitlines())
    return {f"override:{name}" for name in names if name and not name.startswith("#")}


def indent(line: str) -> int:
    return len(line) - len(line.lstrip())


def dependabot_ignores(text: str) -> set[str]:
    names: set[str] = set()
    under = -1
    for line in text.splitlines():
        if under >= 0 and line.strip() and indent(line) <= under:
            under = -1
        if line.strip() == "ignore:":
            under = indent(line)
        elif under >= 0 and (m := re.match(r"\s*- dependency-name: \"?([^\"\s]+)\"?$", line)):
            names.add(f"dependabot-ignore:{m.group(1)}")
    return names


def level(setting: str | dict[str, Any]) -> str:
    return setting if isinstance(setting, str) else str(setting.get("level", ""))


def lint_allows(config: Config) -> set[str]:
    tools: dict[str, dict[str, Any]] = config.get("workspace", {}).get("lints", {})
    return {f"{tool}:{lint}" for tool, lints in tools.items() for lint, s in lints.items() if level(s) == "allow"}


def unchecked(config: Config, project: str = "") -> set[str]:
    # WHY: cargo leaves overflow checks out of a release that does not ask for them
    profiles: dict[str, dict[str, Any]] = {"release": {}} | config.get("profile", {})
    parts = {n: [{"overflow-checks": n != "release"} | p, *p.get("package", {}).values()] for n, p in profiles.items()}
    off = {name for name, own in parts.items() if any(part.get("overflow-checks") is False for part in own)}
    return {f"cargo:overflow-checks-{project}{name}" for name in off}


def toml(path: str) -> Config:
    file = Path(path)
    return tomllib.loads(file.read_text()) if file.exists() else {}


def text(path: str) -> str:
    file = Path(path)
    return file.read_text() if file.exists() else ""


def required() -> dict[str, set[str]]:
    return {
        "ruff.toml": ruff_ignores(toml("ruff.toml")),
        ".clang-tidy": tidy_removals(text(".clang-tidy")),
        "deny.toml": deny_ignores(toml("deny.toml")),
        ".pymarkdown.json": markdown_off(json.loads(text(".pymarkdown.json") or "{}")),
        ".yamllint.yml": yaml_off(text(".yamllint.yml")),
        "quality/overrides.txt": overrides(text("quality/overrides.txt")),
        ".github/dependabot.yml": dependabot_ignores(text(".github/dependabot.yml")),
        "quality/workspace.toml": lint_allows(toml("quality/workspace.toml")),
        "Cargo.toml": lint_allows(toml("Cargo.toml")) | unchecked(toml("Cargo.toml")),
        "fuzz/Cargo.toml": unchecked(toml("fuzz/Cargo.toml"), "fuzz-"),
    }


def main() -> None:
    lines = text("quality/deviations.txt").splitlines()
    today = datetime.now(UTC).date()
    found = [f"quality/deviations.txt {p}" for p in problems(lines, today, owners(text(".github/CODEOWNERS")))]
    recorded = rules(lines)
    for config, needed in required().items():
        found += [f"{config}: {rule} has no record in quality/deviations.txt" for rule in sorted(needed - recorded)]
    for line in found:
        print(line)
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
