#!/usr/bin/env python3
# usage: scripts/cargo-sources.py (prints the crates of Cargo.lock as flatpak-builder sources, for a build offline)
import json
import sys
import tomllib
from pathlib import Path

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
CONFIG = """[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "cargo/vendor"
"""


def crate_sources(package: dict[str, str]) -> list[dict[str, object]]:
    name, version, checksum = package["name"], package["version"], package["checksum"]
    folder = f"cargo/vendor/{name}-{version}"
    return [
        {
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": checksum,
            "dest": folder,
        },
        {
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": folder,
            "dest-filename": ".cargo-checksum.json",
        },
    ]


def main() -> int:
    packages = tomllib.loads(Path("Cargo.lock").read_text(encoding="utf-8"))["package"]
    fetched = [package for package in packages if "source" in package]
    elsewhere = [package["name"] for package in fetched if package["source"] != REGISTRY]
    if elsewhere:
        print(f"not from crates.io, so not listed: {', '.join(elsewhere)}", file=sys.stderr)
        return 1
    sources = [source for package in fetched for source in crate_sources(package)]
    config = {"type": "inline", "contents": CONFIG, "dest": "cargo", "dest-filename": "config.toml"}
    print(json.dumps([*sources, config], indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
