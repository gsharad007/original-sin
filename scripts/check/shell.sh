#!/usr/bin/env bash
# usage: scripts/check/shell.sh (fails on shellcheck findings, a missing header or a silenced failure)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.sh' '.githooks/*')
[ ${#files[@]} -gt 0 ] || exit 0
need shellcheck
shellcheck --enable=avoid-nullary-conditions,deprecate-which "${files[@]}"
bad=0
for f in "${files[@]}"; do
  [ "$(head -1 "$f")" = '#!/usr/bin/env bash' ] || { echo "$f: first line must be #!/usr/bin/env bash"; bad=1; }
  [[ "$(sed -n 2p "$f")" == '# usage: '* ]] || { echo "$f: second line must be # usage: ..."; bad=1; }
  head -4 "$f" | grep -x 'set -euo pipefail' >/dev/null || { echo "$f: set -euo pipefail in the first four lines"; bad=1; }
done
if grep -nE '\|\|[[:space:]]*(true|:)([[:space:];)]|$)|set \+[a-z]*e|\beval[[:space:]]|curl[^|]*\|[[:space:]]*(ba|z)?sh\b' "${files[@]}"; then
  echo "silenced failure, use of eval, or curl piped to a shell above: handle each expected exit status by name"; bad=1
fi
exit $bad
