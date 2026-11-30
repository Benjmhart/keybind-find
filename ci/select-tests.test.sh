#!/bin/sh
# ci/select-tests.sh on one path list per mapping rule (story 13.1). Run by `mise run ci-pr` before the selection.
set -eu
cd "$(dirname "$0")/.."
fail=0
check() { # check "<paths, one per line>" "<expected selection, one per line>"
  got=$(printf '%s\n' "$1" | sh ci/select-tests.sh 2>/dev/null)
  [ "$got" = "$2" ] || { printf 'select-tests: for\n%s\nwant\n%s\ngot\n%s\n\n' "$1" "$2" "$got"; fail=1; }
}
# Through mod.rs (dispatch, re-exports): its tests and those of the files that call into providers.
via_mod='main
test cli
test templates
unit config::
unit context::
unit plugins::
unit providers::tests::'
check 'README.md
docs/install.md
man/keybind-find.1
packaging/aur/keybind-find/PKGBUILD
tests/e2e/run' ''
check 'src/providers/tmux.rs' "$via_mod
unit providers::tmux::"
check 'src/providers/kdl_v1.rs' 'test cli
test templates
unit providers::kdl_v1::
unit providers::niri::
unit providers::zellij::'
check 'data/foot/defaults.toml' 'test cli
test templates
unit providers::foot::'
check 'data/no-such-provider/x.toml' 'full'
# Named by a unit test, so not docs-only.
check 'tests/e2e/home/.config/lf/lfrc' 'unit providers::lf::'
check 'docs/xmonad.md' 'unit providers::xmonad::'
# Markdown below the top level is data or crate docs.
check 'crates/keybind-find-sheet/README.md' 'full'
check 'tests/fixtures/lazygit/Keybindings_en.md' 'full'
check 'templates/frontends/rofi/README.md' 'full'
check 'templates/python/plugin.py' 'test templates'
check 'tests/cli.rs' 'test cli'
check 'src/main.rs' 'full'
check 'src/providers/mod.rs' 'full'
check 'Cargo.lock' 'full'
check 'some/unknown/path' 'full'
check 'README.md
src/providers/tmux.rs' "$via_mod
unit providers::tmux::"
check 'src/providers/tmux.rs
src/context.rs' 'full'
[ "$fail" = 0 ] && echo "select-tests: all cases pass"
exit "$fail"
