import unittest

from changelog import notes, problems, release

HEAD = "# Changelog\n\nIntro.\n\n"
GOOD = HEAD + (
    "## [Unreleased]\n\n### Added\n\n- A thing.\n\n"
    "## [1.2.0] - 2026-11-02\n\n### Fixed\n\n- A bug.\n\n"
    "## [1.1.0] - 2026-10-01\n\n### Security\n\n- A patch.\n"
)


class Problems(unittest.TestCase):
    def test_a_well_formed_changelog_passes(self) -> None:
        self.assertEqual(problems(GOOD, ["v1.1.0", "v1.2.0"]), [])

    def test_the_title_comes_first(self) -> None:
        self.assertEqual(problems(GOOD.replace("# Changelog", "# Changes"), []), ["line 1 must be # Changelog"])

    def test_unreleased_comes_first(self) -> None:
        text = GOOD.replace("## [Unreleased]\n\n### Added\n\n- A thing.\n\n", "")
        self.assertEqual(problems(text, []), ["the first section must be ## [Unreleased]"])

    def test_a_version_heading_needs_a_date(self) -> None:
        text = GOOD.replace("## [1.2.0] - 2026-11-02", "## 1.2.0")
        self.assertEqual(problems(text, []), ["'## 1.2.0' is not ## [X.Y.Z] - YYYY-MM-DD"])

    def test_versions_run_newest_first(self) -> None:
        text = GOOD.replace("[1.2.0]", "[0.9.0]")
        self.assertEqual(problems(text, []), ["0.9.0 is listed above 1.1.0: newest first"])

    def test_only_the_six_kinds_of_change_are_sections(self) -> None:
        text = GOOD.replace("### Fixed", "### Misc")
        self.assertEqual(
            problems(text, []),
            ["### Misc is not one of Added, Changed, Deprecated, Removed, Fixed, Security"],
        )

    def test_each_release_tag_has_a_section(self) -> None:
        self.assertEqual(problems(GOOD, ["v1.3.0", "not-a-version"]), ["tag v1.3.0 has no section in CHANGELOG.md"])


class Release(unittest.TestCase):
    def test_unreleased_becomes_the_version_under_a_new_empty_unreleased(self) -> None:
        released = release(GOOD, "1.3.0", "2026-12-08")
        self.assertIn("## [Unreleased]\n\n## [1.3.0] - 2026-12-08\n\n### Added\n\n- A thing.\n\n## [1.2.0]", released)
        self.assertEqual(problems(released, []), [])

    def test_an_empty_unreleased_section_is_refused(self) -> None:
        empty = release(GOOD, "1.3.0", "2026-12-08")
        with self.assertRaisesRegex(ValueError, "Unreleased lists no change"):
            release(empty, "1.4.0", "2026-12-09")

    def test_a_version_already_listed_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "1.2.0 is already in CHANGELOG.md"):
            release(GOOD, "1.2.0", "2026-12-08")


class Notes(unittest.TestCase):
    def test_a_release_gives_its_section_without_the_heading(self) -> None:
        self.assertEqual(notes(GOOD, "1.2.0"), "### Fixed\n\n- A bug.\n")

    def test_the_last_release_runs_to_the_end(self) -> None:
        self.assertEqual(notes(GOOD, "1.1.0"), "### Security\n\n- A patch.\n")

    def test_a_version_not_listed_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "1.9.0 has no section in CHANGELOG.md"):
            notes(GOOD, "1.9.0")


if __name__ == "__main__":
    unittest.main()
