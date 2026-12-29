#!/bin/sh
# Prints pi's default keys on Linux, and its old action names, as data/pi/<version>.toml has them. Its two tables, the
# terminal library's first, are on stdin. Fails on anything in them it doesn't know how to read.
#
#   cat packages/tui/src/keybindings.ts packages/coding-agent/src/core/keybindings.ts | sh ci/pi-keys.sh
set -eu
src=$(cat)
fail() { echo "pi: $1" >&2; exit 1; }
# The tables without comments. An entry or a spread starts after one tab, what is in it after more.
table=$(printf '%s\n' "$src" | sed -n '/^\(export \)\{0,1\}const [A-Z_]*KEYBINDINGS = {/,/^}/p' | sed '/^[[:space:]]*\/\//d')
odd=$(printf '%s\n' "$table" | grep '^	[^	]' | grep -vE '^	("[^"]+": \{.*|\},|\.\.\.[A-Z_]+,)$' || true)
[ -z "$odd" ] || fail "can't read: $odd"
want=$(printf '%s\n' "$table" | grep -c '^	"' || true)
# One entry a line, less the branches for Windows and macOS; only an entry whose keys are then written out is printed.
value='("[^"]*"|\[[^]"]*("[^"]*"[^]"]*)*\])'
entries=$(printf '%s\n' "$table" | sed 's/^	"/@"/' | tr -s '\n\t' '  ' | tr '@' '\n' |
  sed -E ":a; s/(defaultKeys: )(windowsKeybindings|process\.platform === \"(win32|darwin)\") \? $value : /\1/; ta" |
  sed -nE "s/^(\"[^\"]+\"): \{ (\.\.\.TUI_KEYBINDINGS\[\"[^\"]+\"\], )?defaultKeys: $value(, description: (\"[^\"]*\"))?,? \},.*/\1\t\3\t\6/p")
have=$(printf '%s\n' "$entries" | grep -c . || true)
[ "$want" -gt 0 ] && [ "$want" = "$have" ] || fail "read $have of $want keys"
# A later entry replaces the keys of an earlier one, and keeps its description when it has none.
keys=$(printf '%s\n' "$entries" | awk -F '\t' '
  !($1 in keys) { order[++n] = $1 }
  { keys[$1] = $2 ~ /^\[/ ? $2 : "[" $2 "]"; if ($3 != "") desc[$1] = $3 }
  END { for (i = 1; i <= n; i++) print order[i] " = [" keys[order[i]] ", " (desc[order[i]] ? desc[order[i]] : "\"\"") "]" }')
names=$(printf '%s\n' "$src" | sed -n '/^const KEYBINDING_NAME_MIGRATIONS = {/,/^}/p' | sed '1d;$d')
renamed=$(printf '%s\n' "$names" | sed -nE 's/^	([A-Za-z]+): ("[^"]*"),$/\1 = \2/p')
[ -n "$renamed" ] && [ "$(printf '%s\n' "$names" | wc -l)" = "$(printf '%s\n' "$renamed" | wc -l)" ] || fail "can't read its old names"
printf '[keys]\n%s\n\n[renamed]\n%s\n' "$keys" "$renamed"
