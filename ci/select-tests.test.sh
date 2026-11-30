#!/bin/sh
# ci/select-tests.sh on one path list per mapping rule (story 13.1). Run by `mise run ci-pr` before the selection.
set -eu
cd "$(dirname "$0")/.."
fail=0
check() { # check "<paths, one per line>" "<expected selection, one per line>"
  got=$(printf '%s\n' "$1" | sh ci/select-tests.sh 2>/dev/null)
  [ "$got" = "$2" ] || { printf 'select-tests: for\n%s\nwant\n%s\ngot\n%s\n\n' "$1" "$2" "$got"; fail=1; }
}
check 'README.md
docs/x.md
man/keybind-find.1
packaging/aur/PKGBUILD
tests/e2e/run' ''
check 'src/providers/tmux.rs' 'unit providers::tests::
unit providers::tmux::'
check 'src/providers/kdl_v1.rs' 'unit providers::kdl_v1::
unit providers::niri::
unit providers::zellij::'
check 'data/foot/defaults.toml' 'unit providers::foot::'
check 'data/no-such-provider/x.toml' 'full'
check 'templates/python/plugin.py' 'test templates'
check 'tests/cli.rs' 'test cli'
check 'src/main.rs' 'full'
check 'src/providers/mod.rs' 'full'
check 'Cargo.lock' 'full'
check 'some/unknown/path' 'full'
check 'README.md
src/providers/tmux.rs' 'unit providers::tests::
unit providers::tmux::'
check 'src/providers/tmux.rs
src/context.rs' 'full'
[ "$fail" = 0 ] && echo "select-tests: all cases pass"
exit "$fail"
