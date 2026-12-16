import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "reword-history.sh"
IDENTITY = ("-c", "user.name=owner", "-c", "user.email=owner@example.com")
OLD = ("Add the parser", "Fix the lexer", "Updating the docs")
MAP = "Add the parser\tAdding the parser\nFix the lexer\tFixing the lexer\n"


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", *IDENTITY, *args], cwd=repo, check=True, capture_output=True, text=True).stdout


def reword(repo: Path, rows: str) -> subprocess.CompletedProcess[str]:
    (repo.parent / "map.tsv").write_text(rows)
    command = [str(SCRIPT), "main", str(repo.parent / "map.tsv")]
    return subprocess.run(command, cwd=repo, check=False, capture_output=True, text=True)


class RewordHistory(unittest.TestCase):
    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.repo = Path(self.scratch.name) / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "main")
        for n, subject in enumerate(OLD):
            (self.repo / f"file{n}.txt").write_text(subject)
            git(self.repo, "add", "-A")
            git(self.repo, "commit", "-q", "-m", subject)

    def tearDown(self) -> None:
        self.scratch.cleanup()

    def test_each_mapped_subject_is_replaced_and_the_rest_kept(self) -> None:
        self.assertEqual(reword(self.repo, MAP).returncode, 0)
        subjects = git(self.repo, "log", "--reverse", "--format=%s", "main-reworded").splitlines()
        self.assertEqual(subjects, ["Adding the parser", "Fixing the lexer", "Updating the docs"])

    def test_the_files_and_the_author_stay_the_same(self) -> None:
        reword(self.repo, MAP)
        tree = git(self.repo, "rev-parse", "main^{tree}")
        self.assertEqual(git(self.repo, "rev-parse", "main-reworded^{tree}"), tree)
        authors = set(git(self.repo, "log", "--format=%an %ae", "main-reworded").splitlines())
        self.assertEqual(authors, {"owner owner@example.com"})

    def test_a_subject_left_breaking_the_rule_fails(self) -> None:
        result = reword(self.repo, "Add the parser\tAdding the parser\n")
        self.assertEqual(result.returncode, 1)
        self.assertIn("Fix the lexer", result.stdout)

    def test_the_branch_itself_is_left_alone(self) -> None:
        before = git(self.repo, "rev-parse", "main")
        reword(self.repo, MAP)
        self.assertEqual(git(self.repo, "rev-parse", "main"), before)


if __name__ == "__main__":
    unittest.main()
