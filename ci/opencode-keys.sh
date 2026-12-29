#!/bin/sh
# Prints opencode's default key table (its `packages/tui/src/config/keybind.ts`, on stdin) as the lines of
# data/opencode/<version>.toml: `"action" = ["keys", "description"]`. Fails when an entry isn't read.
#
#   curl -fsS https://raw.githubusercontent.com/anomalyco/opencode/v2.7.0/packages/tui/src/config/keybind.ts | sh ci/opencode-keys.sh
set -eu
src=$(cat)
leader=$(printf '%s\n' "$src" | sed -nE 's/^export const LeaderDefault = ("[^"]*").*/\1/p')
table=$(printf '%s\n' "$src" | sed -n '/^export const Definitions/,/^}/p')
keys=$(printf '%s\n' "$table" | sed -E "s/keybind\(LeaderDefault,/keybind($leader,/; s/keybind\(\{ key: (\"[^\"]*\")[^}]*\}/keybind(\1/" |
  sed -nE 's/^  "?([^":]+)"?: keybind\(("[^"]*"), (".*")\),?$/"\1" = [\2, \3]/p')
want=$(printf '%s\n' "$table" | grep -c 'keybind(' || true)
have=$(printf '%s\n' "$keys" | grep -c . || true)
[ "$want" -gt 0 ] && [ "$want" = "$have" ] || { echo "opencode: read $have of $want keys" >&2; exit 1; }
printf '%s\n' "$keys"
