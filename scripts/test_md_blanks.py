import unittest

from md_blanks import fix


class Headings(unittest.TestCase):
    def test_heading_gets_blank_lines_around_it(self) -> None:
        self.assertEqual(fix("text\n## H\nmore\n"), "text\n\n## H\n\nmore\n")

    def test_heading_at_top_gets_no_leading_blank(self) -> None:
        self.assertEqual(fix("# H\ntext\n"), "# H\n\ntext\n")


class Lists(unittest.TestCase):
    def test_list_gets_blank_lines_around_it(self) -> None:
        self.assertEqual(fix("text\n- a\n- b\nafter\n"), "text\n\n- a\n- b\n\nafter\n")

    def test_indented_continuation_stays_in_the_list(self) -> None:
        self.assertEqual(fix("- a\n  more\n- b\n"), "- a\n  more\n- b\n")

    def test_nested_and_numbered_items_stay_together(self) -> None:
        self.assertEqual(fix("1. a\n   - b\n2. c\n"), "1. a\n   - b\n2. c\n")


class Fences(unittest.TestCase):
    def test_lines_inside_a_fence_are_left_alone(self) -> None:
        text = "```text\n# not a heading\n- not a list\n```\n"
        self.assertEqual(fix(text), text)

    def test_clean_text_is_unchanged(self) -> None:
        text = "# H\n\ntext\n\n- a\n\n| t |\n"
        self.assertEqual(fix(text), text)

    def test_front_matter_is_left_alone(self) -> None:
        text = "---\nname: x\n---\n\ntext\n"
        self.assertEqual(fix(text), text)


if __name__ == "__main__":
    unittest.main()
