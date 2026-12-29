#!/bin/sh
# Lists the programs whose built-in defaults (data/<program>/<version>) are older than the current release: Arch's
# package, or the GitHub release or tag of a program Arch has no package of. Exits 1 when any is, 2 when a version can't
# be read. Needs curl, jq and the network (archlinux.org, api.github.com); run by hand or from a timer, not in CI: a new
# upstream release isn't a failure.
#
#   sh ci/outdated-defaults.sh
set -eu
cd "$(dirname "$0")/.."

get() { curl -fsS --retry 3 --retry-all-errors "$1"; }

behind=0
for d in data/*/; do
  p=$(basename "$d") pkg='' gh=''
  case $p in
    # Releases several times a week, its keys change far less often: the documented key tables are compared, not versions.
    claude)
      page=$(get https://code.claude.com/docs/en/keybindings.md) || exit 2
      now=$(printf '%s\n' "$page" | sed -n '/^## Available actions/,/^## Keystroke syntax/p' | sed -nE 's/^\| (`[^|]*`) \| ([^|]*) \|.*/\1 \2/p')
      [ -n "$now" ] || { echo "$p: no key tables found in its documentation" >&2; exit 2; }
      if ! diff=$(printf '%s\n' "$now" | diff data/claude/docs-keys.txt -); then
        echo "$p: its documented keys changed (< built in, > now):"
        printf '%s\n' "$diff" | grep '^[<>]'
        behind=1
      fi
      continue ;;
    # Likewise: a few actions change in most releases, so the newest release's table is compared, not versions.
    opencode)
      json=$(get "https://api.github.com/repos/anomalyco/opencode/releases/latest") || exit 2
      tag=$(printf '%s' "$json" | jq -r '.tag_name // empty')
      src=$(get "https://raw.githubusercontent.com/anomalyco/opencode/$tag/packages/tui/src/config/keybind.ts") || exit 2
      now=$(printf '%s\n' "$src" | sh ci/opencode-keys.sh) || exit 2
      # Only what is bound, without the descriptions.
      bound() { sed -nE '/ = \["none"/d; s/^("[^"]*" = \["[^"]*").*/\1]/p'; }
      built=$(cat data/opencode/*.toml | bound | sort)
      if [ "$(printf '%s\n' "$now" | bound | sort)" != "$built" ]; then
        echo "$p: its default keys changed in $tag (< built in, > now):"
        { printf '%s\n' "$built" | sed 's/^/< /'; printf '%s\n' "$now" | bound | sort | sed 's/^/> /'; } | sort -k2 | uniq -u -f1
        behind=1
      fi
      continue ;;
    # Likewise.
    pi)
      json=$(get "https://api.github.com/repos/earendil-works/pi/releases/latest") || exit 2
      tag=$(printf '%s' "$json" | jq -r '.tag_name // empty')
      raw=https://raw.githubusercontent.com/earendil-works/pi/$tag/packages
      src=$(get "$raw/tui/src/keybindings.ts" && get "$raw/coding-agent/src/core/keybindings.ts") || exit 2
      now=$(printf '%s\n' "$src" | sh ci/pi-keys.sh) || exit 2
      # Without the comments and the descriptions.
      keys() { sed -nE 's/^("[^"]*" = \[\[.*\]), ".*/\1]/p; /^[A-Za-z]+ = "/p' | sort; }
      built=$(cat data/pi/*.toml | keys)
      now=$(printf '%s\n' "$now" | keys)
      if [ "$now" != "$built" ]; then
        echo "$p: its default keys changed in $tag (< built in, > now):"
        { printf '%s\n' "$built" | sed 's/^/< /'; printf '%s\n' "$now" | sed 's/^/> /'; } | sort -k2 | uniq -u -f1
        behind=1
      fi
      continue ;;
    # Closed source: its documented key tables are compared.
    agy)
      page=$(get https://antigravity.google/docs/cli/reference.md && get https://antigravity.google/docs/cli/agent-view.md) || exit 2
      now=$(printf '%s\n' "$page" | sh ci/agy-keys.sh) || exit 2
      if ! diff=$(printf '%s\n' "$now" | diff data/agy/docs-keys.txt -); then
        echo "$p: its documented keys changed (< built in, > now):"
        printf '%s\n' "$diff" | grep '^[<>]'
        behind=1
      fi
      continue ;;
    herdr) gh=herdrdev/herdr/releases/latest ;;
    vimium) gh=philc/vimium/tags ;; # tags only, no releases
    vscode) gh=microsoft/vscode/releases/latest ;;
    keysyms | sheets) continue ;; # not a program's versioned defaults
    xfce4_terminal) pkg=xfce4-terminal ;;
    *) pkg=$p ;;
  esac
  # The newest name in data/<program>/, less its extension and lf's `r`.
  have=$(find "$d" -mindepth 1 -maxdepth 1 -exec basename {} \; | sed -E 's/\.[a-z]+$//; s/^r//' | sort -Vu | tail -1)
  # Each request on its own line, so a failed one stops the script instead of reading as "no version".
  if [ -n "$gh" ]; then
    from=upstream
    json=$(get "https://api.github.com/repos/$gh") || exit 2
    now=$(printf '%s' "$json" | jq -r 'if type == "array" then .[].name else .tag_name end' | sed -nE 's/^v?([0-9.]+)$/\1/p' | sort -V | tail -1)
  else
    from=Arch
    json=$(get "https://archlinux.org/packages/search/json/?name=$pkg") || exit 2
    now=$(printf '%s' "$json" | jq -r '[.results[] | select(.repo | test("testing|staging") | not)][0].pkgver // empty')
  fi
  [ -n "$now" ] || { echo "$p: no version found (${pkg:-$gh})" >&2; exit 2; }
  # screen.rs takes every 5.0.x as 5.0.
  [ "$p" != screen ] || { have=${have%.*}; now=${now%.*}; }
  if [ "$have" != "$now" ] && [ "$(printf '%s\n%s\n' "$have" "$now" | sort -V | tail -1)" = "$now" ]; then
    echo "$p: built in $have, $from has $now"
    behind=1
  fi
done
[ "$behind" = 1 ] || echo "every program's defaults are current"
exit "$behind"
