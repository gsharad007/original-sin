#!/usr/bin/env bash
# usage: scripts/check/python.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.py')
[ ${#files[@]} -gt 0 ] || exit 0
need ruff pyright
bad=0
for f in "${files[@]}"; do
  case $(basename "$f") in test_*) continue ;; esac
  [ "$(head -1 "$f")" = '#!/usr/bin/env python3' ] || { echo "$f: first line must be #!/usr/bin/env python3"; bad=1; }
  [[ "$(sed -n 2p "$f")" == '# usage: '* ]] || { echo "$f: second line must be # usage: ..."; bad=1; }
done
ruff format --check "${files[@]}" || bad=1
ruff check "${files[@]}" || bad=1
pyright "${files[@]}" || bad=1
# WHY: in a hook git names the repo, index and author in the environment, which would steer the repos the tests make
mapfile -t hook < <(git rev-parse --local-env-vars; compgen -e GIT_AUTHOR_; compgen -e GIT_COMMITTER_)
env "${hook[@]/#/--unset=}" python3 -I -B -m unittest discover -s scripts -p 'test_*.py' || bad=1
exit $bad
