#!/bin/sh
# Lists the programs whose built-in defaults (data/<program>/<version>) are older than Arch's package. Exits 1 when any
# is. Needs curl, jq and the network (archlinux.org); run by hand, not in CI: a new upstream release isn't a failure.
#
#   sh ci/outdated-defaults.sh
set -eu
cd "$(dirname "$0")/.."

behind=0
for d in data/*/; do
  p=$(basename "$d")
  case $p in
    herdr | vimium | vscode) echo "$p: not checked, no Arch package of the same program"; continue ;;
    keysyms | sheets) continue ;; # not a program's versioned defaults
    xfce4_terminal) pkg=xfce4-terminal ;;
    *) pkg=$p ;;
  esac
  # The newest name in data/<program>/, less its extension and lf's `r`.
  have=$(find "$d" -mindepth 1 -maxdepth 1 -exec basename {} \; | sed -E 's/\.[a-z]+$//; s/^r//' | sort -Vu | tail -1)
  # On its own line, so a failed request stops the script instead of reading as "no package".
  json=$(curl -fsS --retry 3 --retry-all-errors "https://archlinux.org/packages/search/json/?name=$pkg")
  arch=$(printf '%s' "$json" | jq -r '[.results[] | select(.repo | test("testing|staging") | not)][0].pkgver // empty')
  [ -n "$arch" ] || { echo "$p: Arch has no package $pkg" >&2; exit 2; }
  # screen.rs takes every 5.0.x as 5.0.
  [ "$p" != screen ] || { have=${have%.*}; arch=${arch%.*}; }
  if [ "$have" != "$arch" ] && [ "$(printf '%s\n%s\n' "$have" "$arch" | sort -V | tail -1)" = "$arch" ]; then
    echo "$p: built in $have, Arch has $arch"
    behind=1
  fi
done
[ "$behind" = 1 ] || echo "every checked program's defaults are current"
exit "$behind"
