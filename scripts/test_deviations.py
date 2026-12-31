import unittest
from datetime import date

from deviations import (
    deny_ignores,
    dependabot_ignores,
    lint_allows,
    markdown_off,
    overrides,
    owners,
    problems,
    ruff_ignores,
    rules,
    tidy_removals,
    unchecked,
    yaml_off,
)

TODAY = date(2026, 12, 8)
GOOD = "ruff:D\truff.toml\tdocstrings are banned\tnone: no code runs\tsharad\t2027-12-08"
DEPENDABOT = (
    "updates:",
    "  - package-ecosystem: pip",
    "    ignore:",
    "      - dependency-name: mcp",
    '        update-types: ["version-update:semver-major"]',
    '      - dependency-name: "wcmatch"',
    "    groups: { tools: { patterns: ['*'] } }",
    "  - package-ecosystem: npm",
    "    allow:",
    "      - dependency-name: jscpd",
)


class Problems(unittest.TestCase):
    def test_a_complete_record_in_date_by_an_owner_passes(self) -> None:
        self.assertEqual(problems([GOOD], TODAY, {"sharad"}), [])

    def test_comment_and_blank_lines_are_skipped(self) -> None:
        self.assertEqual(problems(["# header", "", GOOD], TODAY, {"sharad"}), [])

    def test_a_record_short_of_six_fields_fails(self) -> None:
        self.assertEqual(
            problems(["ruff:D\truff.toml\twhy"], TODAY, {"sharad"}),
            ["line 1: rule, site, rationale, risk, approver and expiry, tab-separated, none empty"],
        )

    def test_an_empty_field_fails(self) -> None:
        line = "ruff:D\truff.toml\t\tnone\tsharad\t2027-12-08"
        self.assertIn("none empty", problems([line], TODAY, {"sharad"})[0])

    def test_an_expired_record_fails(self) -> None:
        line = GOOD.replace("2027-12-08", "2026-12-07")
        self.assertEqual(
            problems([line], TODAY, {"sharad"}),
            ["line 1: ruff:D expired on 2026-12-07: review it, then set a new expiry or remove the exception"],
        )

    def test_a_record_expiring_today_still_passes(self) -> None:
        self.assertEqual(problems([GOOD.replace("2027-12-08", "2026-12-08")], TODAY, {"sharad"}), [])

    def test_a_date_that_is_not_iso_fails(self) -> None:
        line = GOOD.replace("2027-12-08", "08/12/2027")
        self.assertEqual(problems([line], TODAY, {"sharad"}), ["line 1: expiry '08/12/2027' is not YYYY-MM-DD"])

    def test_an_approver_who_owns_no_code_fails(self) -> None:
        self.assertEqual(
            problems([GOOD], TODAY, {"someone"}),
            ["line 1: approver sharad is not an owner in .github/CODEOWNERS"],
        )

    def test_rules_lists_the_first_field_of_each_record(self) -> None:
        self.assertEqual(rules(["# header", GOOD, "x\tsite"]), {"ruff:D", "x"})


class Required(unittest.TestCase):
    def test_owners_are_the_logins_codeowners_names(self) -> None:
        text = "# header\n* @alice\n/docs @bob @org/team\n"
        self.assertEqual(owners(text), {"alice", "bob", "org/team"})

    def test_each_ruff_ignore_needs_a_record(self) -> None:
        self.assertEqual(ruff_ignores({"lint": {"ignore": ["D", "T201"]}}), {"ruff:D", "ruff:T201"})

    def test_ruff_without_ignores_needs_none(self) -> None:
        self.assertEqual(ruff_ignores({"lint": {"select": ["ALL"]}}), set())

    def test_each_check_clang_tidy_removes_needs_a_record_but_the_reset_does_not(self) -> None:
        text = "Checks: >\n  -*,\n  clang-analyzer-*,\n  -hicpp-vararg,\n  -readability-identifier-length\nNext: x\n"
        self.assertEqual(tidy_removals(text), {"clang-tidy:hicpp-vararg", "clang-tidy:readability-identifier-length"})

    def test_each_ignored_advisory_needs_a_record(self) -> None:
        config = {"advisories": {"ignore": [{"id": "RUSTSEC-1", "reason": "x"}, "RUSTSEC-2"]}}
        self.assertEqual(deny_ignores(config), {"cargo-deny:RUSTSEC-1", "cargo-deny:RUSTSEC-2"})

    def test_each_lint_allowed_workspace_wide_needs_a_record(self) -> None:
        config = {
            "workspace": {
                "lints": {
                    "rust": {"missing_docs": "warn", "unused": {"level": "allow", "priority": -1}},
                    "clippy": {"redundant_pub_crate": "allow", "pedantic": {"level": "warn", "priority": -1}},
                }
            }
        }
        self.assertEqual(lint_allows(config), {"rust:unused", "clippy:redundant_pub_crate"})

    def test_each_build_without_overflow_checks_needs_a_record(self) -> None:
        packages = {"package": {"some": {"overflow-checks": False}, "other": {"opt-level": 2}}}
        config = {
            "profile": {"release": {"overflow-checks": False}, "dev": packages, "bench": {"overflow-checks": True}}
        }
        self.assertEqual(unchecked(config), {"cargo:overflow-checks-release", "cargo:overflow-checks-dev"})
        self.assertEqual(
            unchecked({"profile": {"dev": {"debug": False}}}, "fuzz-"), {"cargo:overflow-checks-fuzz-release"}
        )
        self.assertEqual(unchecked({"profile": {"release": {"overflow-checks": True}}}), set())

    def test_each_markdown_rule_turned_off_needs_a_record(self) -> None:
        config = {"plugins": {"md013": {"enabled": False}, "md041": {"enabled": True}, "md001": {}}}
        self.assertEqual(markdown_off(config), {"pymarkdown:MD013"})

    def test_each_yaml_rule_disabled_needs_a_record(self) -> None:
        text = "extends: default\nrules:\n  document-start: disable\n  truthy:\n    check-keys: false\n"
        self.assertEqual(yaml_off(text), {"yamllint:document-start"})

    def test_each_package_version_forced_over_its_dependents_needs_a_record(self) -> None:
        text = "# header\nmcp==1.30.0\nwcmatch>=11.2\n\n"
        self.assertEqual(overrides(text), {"override:mcp", "override:wcmatch"})

    def test_each_update_dependabot_is_told_to_skip_needs_a_record(self) -> None:
        expected = {"dependabot-ignore:mcp", "dependabot-ignore:wcmatch"}
        self.assertEqual(dependabot_ignores("\n".join(DEPENDABOT)), expected)


if __name__ == "__main__":
    unittest.main()
