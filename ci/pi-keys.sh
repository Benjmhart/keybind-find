#!/bin/sh
# Prints pi's default keys on Linux, and its old action names, as data/pi/<version>.toml has them. Its two tables, the
# terminal library's first, are on stdin. Fails when an entry isn't read.
#
#   cat packages/tui/src/keybindings.ts packages/coding-agent/src/core/keybindings.ts | sh ci/pi-keys.sh
set -eu
src=$(cat)
# One entry a line: `"action": { … },`. Where the keys depend on the platform, Linux's are the last branch.
entries() {
  printf '%s\n' "$src" | sed -n '/^\(export \)\{0,1\}const [A-Z_]*KEYBINDINGS = {/,/^}/p' | grep -v '^[[:space:]]*//' | tr -s '\n\t' '  ' |
    sed 's/"\(tui\|app\)\.[A-Za-z.]*": {/\n&/g' | grep '^"[a-z.A-Z]*": {' |
    sed -E 's/defaultKeys: [a-z][^{}]* : /defaultKeys: /'
}
want=$(entries | sort -u -t: -k1,1 | grep -c .)
# A later entry replaces the keys of an earlier one, and keeps its description when it has none.
keys=$(entries | sed -nE 's/^("[^"]*"): \{.* ?defaultKeys: (\[[^]]*[]"]\]|\[\]|"[^"]*")(, description: ("[^"]*"))?,? \}.*/\1\t\2\t\4/p' |
  awk -F '\t' '
    !($1 in keys) { order[++n] = $1 }
    { keys[$1] = $2 ~ /^\[/ ? $2 : "[" $2 "]"; if ($3 != "") desc[$1] = $3 }
    END { for (i = 1; i <= n; i++) if (desc[order[i]] != "") print order[i] " = [" keys[order[i]] ", " desc[order[i]] "]" }')
have=$(printf '%s\n' "$keys" | grep -c . || true)
renamed=$(printf '%s\n' "$src" | sed -n '/^const KEYBINDING_NAME_MIGRATIONS = {/,/^}/p' | sed -nE 's/^[[:space:]]*([A-Za-z]+): ("[^"]*"),$/\1 = \2/p')
[ "$want" -gt 0 ] && [ "$want" = "$have" ] && [ -n "$renamed" ] || { echo "pi: read $have of $want keys" >&2; exit 1; }
printf '[keys]\n%s\n\n[renamed]\n%s\n' "$keys" "$renamed"
