#!/bin/sh
# Prints the keys in Antigravity CLI's documentation (its reference.md, then agent-view.md, on stdin): `| action | keys |`.
#
#   for p in reference agent-view; do curl -fsS https://antigravity.google/docs/cli/$p.md; done | sh ci/agy-keys.sh
set -eu
rows=$(sed -n '/^## Default keybindings/,/^## Command-line flags/p; /^## Keyboard shortcuts/,/^### Remap shortcuts/p')
keys=$(printf '%s\n' "$rows" | sed -nE '/^\| (---|Key |Action )/d
    s/^\| ([^|]*) \| (`[^|]*`|`—`) \|.*/\2 \1/p
    s/^\| [^|]* \| ([^|]*) \| ([`_][^|]*) \|$/\2 \1/p')
# Every row but the tables' heads and rules.
want=$(printf '%s\n' "$rows" | grep '^|' | grep -cvE '^\| (---|Key |Action )' || true)
[ "$want" = "$(printf '%s\n' "$keys" | wc -l)" ] || { echo "agy: can't read some of its $want documented keys" >&2; exit 1; }
for a in cli.escape confirm.yes agent_view.help; do
  printf '%s\n' "$keys" | grep -qF "\`$a\`" || { echo "agy: $a isn't in its documentation's tables" >&2; exit 1; }
done
printf '%s\n' "$keys"
