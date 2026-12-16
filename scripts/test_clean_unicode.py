import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from clean_unicode import fix_text, main, scan_text


class ScanTests(unittest.TestCase):
    def test_clean_text_has_no_findings(self) -> None:
        self.assertEqual(scan_text("let x = 1; // ok -> fine\n"), [])

    def test_known_characters_are_named_with_their_line(self) -> None:
        findings = scan_text("a\nb \u2014 c \u2192 d\n")
        self.assertEqual(
            [(f.line, f.name, f.fixable) for f in findings],
            [(2, "em-dash", True), (2, "right-arrow", True)],
        )

    def test_unknown_characters_are_reported_but_not_fixable(self) -> None:
        findings = scan_text("struct World\u03a9;\n")
        self.assertEqual([(f.name, f.fixable) for f in findings], [("U+03A9", False)])


class FixTests(unittest.TestCase):
    def test_known_characters_become_ascii(self) -> None:
        self.assertEqual(
            fix_text("a \u2014 b \u2264 c \u00b1 d \u201cq\u201d\u2026"),
            'a -- b <= c +/- d "q"...',
        )

    def test_unknown_characters_are_left_alone(self) -> None:
        self.assertEqual(fix_text("\u03a9 \u2014"), "\u03a9 --")

    def test_bom_and_zero_width_space_are_removed(self) -> None:
        self.assertEqual(fix_text("\ufeffa\u200bb"), "ab")


class MainTests(unittest.TestCase):
    def run_main(self, args: list[str]) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = main(args)
        return code, out.getvalue()

    def write(self, root: str, name: str, text: str) -> Path:
        path = Path(root) / name
        path.write_bytes(text.encode("utf-8"))
        return path

    def test_explicit_files_are_checked_and_fail_on_findings(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            dirty = self.write(root, "a.rs", "x \u2014 y\n")
            clean = self.write(root, "b.rs", "x -- y\n")
            code, out = self.run_main([str(dirty), str(clean)])
        self.assertEqual(code, 1)
        self.assertIn("a.rs:1: em-dash", out)
        self.assertNotIn("b.rs", out)

    def test_clean_files_pass(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            clean = self.write(root, "b.rs", "x -- y\n")
            code, _ = self.run_main([str(clean)])
        self.assertEqual(code, 0)

    def test_fix_rewrites_only_the_listed_file_and_keeps_crlf(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            dirty = self.write(root, "a.rs", "x \u2014 y\r\nz\r\n")
            other = self.write(root, "c.rs", "keep \u2014\n")
            code, _ = self.run_main(["--fix", str(dirty)])
            self.assertEqual(dirty.read_bytes(), b"x -- y\r\nz\r\n")
            self.assertEqual(other.read_text(encoding="utf-8"), "keep \u2014\n")
        self.assertEqual(code, 0)

    def test_fix_still_fails_when_unfixable_characters_remain(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            dirty = self.write(root, "a.rs", "\u03a9 \u2014\n")
            code, out = self.run_main(["--fix", str(dirty)])
            self.assertEqual(dirty.read_text(encoding="utf-8"), "\u03a9 --\n")
        self.assertEqual(code, 1)
        self.assertIn("U+03A9", out)

    def test_files_with_other_extensions_are_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            image = self.write(root, "a.png", "\u2014")
            code, out = self.run_main([str(image)])
        self.assertEqual(code, 0)
        self.assertNotIn("a.png", out)


if __name__ == "__main__":
    unittest.main()
