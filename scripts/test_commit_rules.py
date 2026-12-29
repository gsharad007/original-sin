#!/usr/bin/env python3
# usage: python3 -m unittest discover -s scripts -p 'test_commit_rules.py'
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
DEPENDABOT = ("dependabot[bot]", "49699333+dependabot[bot]@users.noreply.github.com")
OWNER = ("owner", "owner@example.com")
OTHER_BOT = ("other[bot]", "1+other[bot]@users.noreply.github.com")
BUMP = "Bump left-pad from 1.0 to 1.1\n\nBumps left-pad."


def commits(author: tuple[str, str], message: str, committer: tuple[str, str] = OWNER) -> int:
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env |= {"GIT_AUTHOR_NAME": author[0], "GIT_AUTHOR_EMAIL": author[1]}
    env |= {"GIT_COMMITTER_NAME": committer[0], "GIT_COMMITTER_EMAIL": committer[1]}
    with tempfile.TemporaryDirectory() as repo:
        (Path(repo) / "scripts").mkdir()
        for name in ("check/commits.sh", "message.sh"):
            copy = Path(repo) / "scripts" / name
            copy.parent.mkdir(exist_ok=True)
            copy.write_bytes((SCRIPTS / name).read_bytes())
            copy.chmod(0o755)
        for command in (["init", "-q"], ["commit", "-q", "--allow-empty", "-m", message]):
            subprocess.run(["git", *command], cwd=repo, env=env, check=True)
        check = ["scripts/check/commits.sh", "0" * 40]
        return subprocess.run(check, cwd=repo, env=env, capture_output=True, check=False).returncode


def pull_request(author: str) -> int:
    env = os.environ | {"PR_AUTHOR": author, "PR_TITLE": "Bump left-pad", "PR_BODY": BUMP}
    check = [str(SCRIPTS / "check/pr.sh")]
    return subprocess.run(check, env=env, capture_output=True, check=False).returncode


class CommitRuleTest(unittest.TestCase):
    def test_a_dependabot_commit_passes(self) -> None:
        self.assertEqual(commits(DEPENDABOT, BUMP), 0)

    def test_another_bot_author_fails(self) -> None:
        self.assertEqual(commits(OTHER_BOT, "Updating left-pad"), 1)

    def test_a_bot_committer_fails_on_a_dependabot_commit(self) -> None:
        self.assertEqual(commits(DEPENDABOT, BUMP, committer=OTHER_BOT), 1)

    def test_the_owner_still_keeps_the_message_rule(self) -> None:
        self.assertEqual(commits(OWNER, BUMP), 1)

    def test_a_dependabot_pull_request_passes(self) -> None:
        self.assertEqual(pull_request("dependabot[bot]"), 0)

    def test_another_pull_request_still_keeps_the_rule(self) -> None:
        self.assertEqual(pull_request("owner"), 1)


if __name__ == "__main__":
    unittest.main()
