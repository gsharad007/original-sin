import unittest

from dependabot import message, paths

GROUP = (
    "Bump the tools group across 1 directory with 2 updates",
    "",
    "Bumps the tools group with 2 updates in the /quality directory: [mcp](https://example.com/mcp).",
    "",
    "Updates `mcp` from 1.30.0 to 2.3.0",
    "- [Release notes](https://example.com/mcp/releases)",
    "",
    "Updates `wcmatch` from 11.2 to 13.0",
    "",
    "---",
    "updated-dependencies:",
    "- dependency-name: mcp",
)
SINGLE = (
    "Bump ruff from 0.17.5 to 0.17.6 in /quality",
    "",
    "Bumps [ruff](https://example.com/ruff) from 0.17.5 to 0.17.6.",
    "- [Release notes](https://example.com/ruff/releases)",
)


def updates(count: int) -> str:
    moved = [f"Updates `package-number-{n}` from 1.0.0 to 2.0.0" for n in range(count)]
    return "\n".join(("Bump the node group in /quality/node with 9 updates", "", *moved))


class Message(unittest.TestCase):
    def test_a_group_names_each_package_and_its_new_version(self) -> None:
        self.assertEqual(message("\n".join(GROUP)), "Updating mcp to 2.3.0 and wcmatch to 13.0")

    def test_a_single_update_names_the_package(self) -> None:
        self.assertEqual(message("\n".join(SINGLE)), "Updating ruff to 0.17.6")

    def test_three_packages_read_as_a_list(self) -> None:
        text = "\n".join(("Bump the go group", "", *(f"Updates `{n}` from 1 to 2" for n in ("a", "b", "c"))))
        self.assertEqual(message(text), "Updating a to 2, b to 2 and c to 2")

    def test_a_list_too_long_for_a_subject_counts_the_packages_instead(self) -> None:
        self.assertEqual(message(updates(5)), "Updating 5 packages in the node group")

    def test_text_naming_no_update_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            message("Merge branch main")


class Paths(unittest.TestCase):
    def test_dependency_files_may_change(self) -> None:
        changed = [
            "Cargo.lock",
            "crates/core/Cargo.toml",
            "quality/requirements.txt",
            "quality/overrides.txt",
            "quality/go/go.sum",
            "quality/node/package-lock.json",
        ]
        self.assertEqual(paths(changed), [])

    def test_workflows_and_scripts_may_not(self) -> None:
        self.assertEqual(
            paths([".github/workflows/ci.yml", "scripts/verify.sh", "Cargo.lock"]),
            [
                ".github/workflows/ci.yml: an unattended update may not change this file",
                "scripts/verify.sh: an unattended update may not change this file",
            ],
        )


if __name__ == "__main__":
    unittest.main()
