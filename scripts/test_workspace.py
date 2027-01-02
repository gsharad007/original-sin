import unittest

from workspace import Crate, Metadata, affected, crates, libs, reaches, roots, version_of, with_version

WORKSPACE = """[workspace]
members = ["crates/*"]

[workspace.dependencies.serde]
version = "1.0"

[workspace.package] \N{NUMBER SIGN} shared
edition = "2024"
version = "0.1.0"

[package]
name = "root"
version.workspace = true
"""

METADATA: Metadata = {
    "workspace_root": "/w",
    "workspace_members": ["path+file:///w/crates/core#0.1.0", "path+file:///w/crates/app#0.1.0"],
    "packages": [
        {
            "id": "path+file:///w/crates/core#0.1.0",
            "name": "core",
            "manifest_path": "/w/crates/core/Cargo.toml",
            "publish": None,
            "dependencies": [{"name": "proptest", "kind": "dev"}, {"name": "serde", "kind": None}],
            "targets": [
                {"name": "core", "kind": ["lib"], "src_path": "/w/crates/core/src/lib.rs"},
                {"name": "props", "kind": ["test"], "src_path": "/w/crates/core/tests/props.rs"},
            ],
        },
        {
            "id": "path+file:///w/crates/app#0.1.0",
            "name": "app",
            "manifest_path": "/w/crates/app/Cargo.toml",
            "publish": [],
            "dependencies": [{"name": "loom", "kind": "dev"}],
            "targets": [
                {"name": "app", "kind": ["bin"], "src_path": "/w/crates/app/src/main.rs"},
                {"name": "tool", "kind": ["bin"], "src_path": "/w/crates/app/src/bin/tool.rs"},
                {"name": "derive", "kind": ["proc-macro"], "src_path": "/w/crates/app/src/lib.rs"},
            ],
        },
        {
            "id": "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0",
            "name": "serde",
            "manifest_path": "/r/serde/Cargo.toml",
            "publish": None,
            "dependencies": [],
            "targets": [{"name": "serde", "kind": ["lib"]}],
        },
    ],
}


class Crates(unittest.TestCase):
    def test_only_workspace_members_are_listed(self) -> None:
        self.assertEqual([crate.name for crate in crates(METADATA)], ["app", "core"])

    def test_publish_null_means_published_and_empty_list_means_private(self) -> None:
        found = {crate.name: crate.published for crate in crates(METADATA)}
        self.assertEqual(found, {"app": False, "core": True})

    def test_dev_dependencies_and_binaries_are_read(self) -> None:
        app = next(crate for crate in crates(METADATA) if crate.name == "app")
        self.assertEqual(app, Crate("app", "crates/app", published=False, dev=("loom",), bins=("app", "tool")))

    def test_roots_are_the_library_binary_and_macro_sources_of_members(self) -> None:
        self.assertEqual(
            roots(METADATA),
            [
                ("app", "crates/app/src/main.rs"),
                ("app", "crates/app/src/bin/tool.rs"),
                ("app", "crates/app/src/lib.rs"),
                ("core", "crates/core/src/lib.rs"),
            ],
        )

    def test_libs_are_the_members_with_a_library_or_macro_target(self) -> None:
        self.assertEqual(libs(METADATA), ["app", "core"])

    def test_a_member_with_only_binaries_has_no_library(self) -> None:
        app: Metadata = METADATA["packages"][1]
        only_bins: Metadata = {**METADATA, "packages": [{**app, "targets": [{"name": "a", "kind": ["bin"]}]}]}
        self.assertEqual(libs(only_bins), [])


RESOLVED: Metadata = {
    "workspace_members": ["core", "app"],
    "packages": [
        {"id": "core", "name": "core"},
        {"id": "app", "name": "app"},
        {"id": "serde", "name": "serde"},
        {"id": "derive", "name": "serde_derive"},
        {"id": "tokio", "name": "tokio"},
        {"id": "proptest", "name": "proptest"},
        {"id": "cc", "name": "cc"},
    ],
    "resolve": {
        "nodes": [
            {
                "id": "core",
                "deps": [
                    {"pkg": "serde", "dep_kinds": [{"kind": None}]},
                    {"pkg": "proptest", "dep_kinds": [{"kind": "dev"}]},
                    {"pkg": "cc", "dep_kinds": [{"kind": "build"}]},
                ],
            },
            {
                "id": "app",
                "deps": [
                    {"pkg": "core", "dep_kinds": [{"kind": None}]},
                    {"pkg": "tokio", "dep_kinds": [{"kind": "dev"}, {"kind": None}]},
                ],
            },
            {"id": "serde", "deps": [{"pkg": "derive", "dep_kinds": [{"kind": None}]}]},
            {"id": "derive", "deps": []},
            {"id": "tokio", "deps": []},
            {"id": "proptest", "deps": [{"pkg": "tokio", "dep_kinds": [{"kind": None}]}]},
            {"id": "cc", "deps": []},
        ],
    },
}


class Reaches(unittest.TestCase):
    def test_a_member_reaches_its_normal_and_build_dependencies_and_theirs(self) -> None:
        self.assertEqual(reaches(RESOLVED)["core"], ("cc", "serde", "serde_derive"))

    def test_dev_dependencies_and_what_they_pull_in_are_not_reached(self) -> None:
        self.assertNotIn("tokio", reaches(RESOLVED)["core"])

    def test_a_dependency_that_is_also_dev_still_counts(self) -> None:
        self.assertEqual(reaches(RESOLVED)["app"], ("cc", "core", "serde", "serde_derive", "tokio"))

    def test_only_members_are_keys(self) -> None:
        self.assertEqual(sorted(reaches(RESOLVED)), ["app", "core"])


def member(name: str, *deps: tuple[str, str | None]) -> Metadata:
    return {
        "id": name,
        "name": name,
        "manifest_path": f"/w/crates/{name}/Cargo.toml",
        "publish": None,
        "dependencies": [{"name": dep, "kind": kind} for dep, kind in deps],
        "targets": [],
    }


CHAIN: Metadata = {
    "workspace_root": "/w",
    "workspace_members": ["base", "mid", "tested", "apart"],
    "packages": [
        member("base"),
        member("mid", ("base", None)),
        member("tested", ("mid", "dev")),
        member("apart", ("serde", None)),
    ],
}


class Affected(unittest.TestCase):
    def test_a_change_reaches_every_crate_built_or_tested_on_it(self) -> None:
        self.assertEqual(affected(CHAIN, ["crates/base/src/lib.rs"]), ["base", "mid", "tested"])
        self.assertEqual(affected(CHAIN, ["crates/apart/Cargo.toml"]), ["apart"])

    def test_documents_reach_no_crate(self) -> None:
        self.assertEqual(affected(CHAIN, ["README.md", "docs/a.md", ".claude/skills/a/SKILL.md", "LICENSE"]), [])

    def test_anything_else_outside_a_crate_reaches_everything(self) -> None:
        for path in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/lib.sh", "data/table.csv"]:
            with self.subTest(path=path):
                self.assertIsNone(affected(CHAIN, ["README.md", path]))


class Version(unittest.TestCase):
    def test_the_workspace_version_is_read_past_a_dependency_table(self) -> None:
        self.assertEqual(version_of(WORKSPACE), "0.1.0")

    def test_setting_it_changes_that_line_alone(self) -> None:
        self.assertEqual(with_version(WORKSPACE, "0.2.0"), WORKSPACE.replace('version = "0.1.0"', 'version = "0.2.0"'))

    def test_a_single_crate_has_its_package_version(self) -> None:
        text = '[package]\nname = "app"\nversion = "1.2.3"\n\n[dependencies]\nlog = { version = "0.4" }\n'
        self.assertEqual(version_of(text), "1.2.3")
        self.assertEqual(with_version(text, "1.3.0"), text.replace("1.2.3", "1.3.0"))

    def test_a_manifest_without_a_version_has_none(self) -> None:
        text = '[workspace]\nmembers = ["crates/*"]\n\n[workspace.dependencies]\nlog = "0.4"\n'
        self.assertIsNone(version_of(text))
        self.assertEqual(with_version(text, "1.0.0"), text)


if __name__ == "__main__":
    unittest.main()
