import unittest

from lean_axioms import claims, problems, reports, source

ALLOWED = {"propext", "Classical.choice", "Quot.sound"}


class Claims(unittest.TestCase):
    def test_each_line_is_a_module_and_a_theorem(self) -> None:
        text = "# module and theorem\nDemo.Basic Demo.add_comm\n\nDemo.Sort Demo.sorted_perm\n"
        self.assertEqual(claims(text), [("Demo.Basic", "Demo.add_comm"), ("Demo.Sort", "Demo.sorted_perm")])

    def test_the_audit_imports_each_module_once_and_prints_each_theorem(self) -> None:
        listed = [("Demo.Basic", "Demo.a"), ("Demo.Basic", "Demo.b")]
        self.assertEqual(source(listed), "import Demo.Basic\n#print axioms Demo.a\n#print axioms Demo.b\n")


class Reports(unittest.TestCase):
    def test_a_theorem_with_axioms_lists_them(self) -> None:
        output = "'Demo.a' depends on axioms: [propext, Quot.sound]\n"
        self.assertEqual(reports(output), {"Demo.a": ["propext", "Quot.sound"]})

    def test_a_theorem_without_axioms_lists_none(self) -> None:
        self.assertEqual(reports("'Demo.a' does not depend on any axioms\n"), {"Demo.a": []})

    def test_a_list_wrapped_over_lines_is_read_whole(self) -> None:
        output = "'Demo.a' depends on axioms: [propext,\n  Classical.choice,\n  Quot.sound]\n"
        self.assertEqual(reports(output), {"Demo.a": ["propext", "Classical.choice", "Quot.sound"]})


class Problems(unittest.TestCase):
    def test_standard_axioms_pass(self) -> None:
        output = "'Demo.a' depends on axioms: [propext, Classical.choice, Quot.sound]\n"
        self.assertEqual(problems(["Demo.a"], output, ALLOWED), [])

    def test_sorry_fails(self) -> None:
        output = "'Demo.a' depends on axioms: [sorryAx]\n"
        self.assertEqual(
            problems(["Demo.a"], output, ALLOWED),
            ["Demo.a depends on sorryAx, which quality/lean-axioms.txt does not allow"],
        )

    def test_a_claimed_theorem_lean_did_not_report_fails(self) -> None:
        self.assertEqual(
            problems(["Demo.gone"], "unknown constant 'Demo.gone'\n", ALLOWED),
            ["Demo.gone: Lean printed no axioms for it; is the name or its module in quality/theorems.txt wrong?"],
        )


if __name__ == "__main__":
    unittest.main()
