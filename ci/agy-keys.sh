#!/bin/sh
# Prints the keys in Antigravity CLI's documentation (its reference.md, then agent-view.md, on stdin): `| action | keys |`.
#
#   for p in reference agent-view; do curl -fsS https://antigravity.google/docs/cli/$p.md; done | sh ci/agy-keys.sh
set -eu
keys=$(sed -n '/^## Default keybindings/,/^## Command-line flags/p; /^## Keyboard shortcuts/,/^### Remap shortcuts/p' |
  sed -nE '/^\| (---|Key |Action )/d
    s/^\| ([^|]*) \| (`[^|]*`|`—`) \|.*/\2 \1/p
    s/^\| [^|]* \| ([^|]*) \| ([`_][^|]*) \|$/\2 \1/p')
for a in cli.escape confirm.yes agent_view.help; do
  printf '%s\n' "$keys" | grep -qF "\`$a\`" || { echo "agy: $a isn't in its documentation's tables" >&2; exit 1; }
done
printf '%s\n' "$keys"
