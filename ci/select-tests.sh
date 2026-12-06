#!/bin/sh
# Which tests a change needs (story 13.1): per-PR CI runs only these; the full suite runs before releases.
#
#   git diff --no-renames --name-only BASE...HEAD | sh ci/select-tests.sh
#     prints the selection, one per line (nothing printed: no tests); why each path chose what it did goes to stderr:
#       full                    the whole gate, `mise run ci` (every test, and the packaging checks)
#       unit <filter>           the unit tests (all in the keybind-find binary) whose names contain <filter>
#       main                    main.rs's own unit tests (`tests::…`)
#       test <name>             one integration test (tests/<name>.rs)
#   sh ci/select-tests.sh run [BASE]       runs the selection against BASE (origin/staging).
#   sh ci/select-tests.sh budget START     fails loudly if over 5 minutes since START (epoch seconds).
#
# Anything this doesn't place selects the full suite: a wrong guess costs time, never coverage.
set -eu
cd "$(dirname "$0")/.."

# The tests covering every src/ file that matches $2 (grep -F or -E, as $1 says): a provider's own tests; for
# src/providers/mod.rs, whose dispatch and re-exports reach every provider, its tests and those of every other file
# that calls into providers (main.rs, context.rs, …); for any other file, the full suite. Nothing when none match.
users() {
  for f in $(grep -rl "$1" --include='*.rs' -e "$2" src || true); do
    case $f in
      src/providers/mod.rs)
        echo 'unit providers::tests::'
        for g in $(grep -l 'providers::' src/*.rs); do
          case $g in src/main.rs) echo main ;; *) g=${g#src/}; echo "unit ${g%.rs}::" ;; esac
        done ;;
      src/providers/*.rs) m=${f#src/providers/}; echo "unit providers::${m%.rs}::" ;;
      *) echo full ;;
    esac
  done
}

# The integration tests run the built binary, so any change compiled into it selects them too.
binary='test cli
test templates'

select_tests() {
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    case $p in
      # Not built in, unless the source names the file (lf's unit tests include an e2e lfrc).
      docs/* | man/* | packaging/* | tests/e2e/* | tests/vm/* | .github/workflows/nix.yml | .github/workflows/release.yml)
        s=$(users -F "$p") ;;
      src/providers/mod.rs | src/providers/*/*) s=full ;;
      src/providers/*.rs)
        # The module's own tests, and those of the files (one level) that use it: `kdl_v1`, `pinned`, … are helpers.
        m=${p#src/providers/}; m=${m%.rs}
        s=$(printf 'unit providers::%s::\n%s\n' "$m" "$binary"; users -E "(^|[^A-Za-z0-9_])$m::") ;;
      data/*/*) d=${p#data/}; d=${d%%/*}; s=$(users -F "data/$d/"); s=${s:-full}; s=$(printf '%s\n%s' "$s" "$binary") ;;
      # A provider's fixtures: the tests that name their directory (`tests/fixtures/labwc/`), else everything.
      tests/fixtures/*/*) d=${p#tests/fixtures/}; d=${d%%/*}; s=$(users -F "tests/fixtures/$d/"); s=${s:-full} ;;
      templates/frontends/*) s=full ;; # picker.rs's unit tests run the rofi frontend's test
      templates/*) s='test templates' ;;
      tests/cli.rs) s='test cli' ;;
      */*) s=full ;;
      *.md | LICENSE | .gitignore) s=$(users -F "$p") ;; # top level only: a crate's README is its docs, tested
      *) s=full ;;
    esac
    printf '%s -> %s\n' "$p" "$(printf '%s' "${s:-no tests}" | tr '\n' ' ')" >&2
    [ -z "$s" ] || printf '%s\n' "$s"
  done | sort -u | {
    sel=$(cat)
    if printf '%s\n' "$sel" | grep -qx full; then echo full; elif [ -n "$sel" ]; then printf '%s\n' "$sel"; fi
  }
}

case ${1:-} in
  budget)
    t=$(($(date +%s) - $2))
    echo "CI took ${t}s; the per-PR budget is 300s."
    [ "$t" -le 300 ] || { echo "::error title=CI budget::This run took ${t}s, over the 5-minute per-PR budget."; exit 1; }
    exit 0 ;;
  run) ;;
  *) select_tests; exit ;;
esac

base=${2:-origin/staging}
# On its own line, so a failed diff (no merge base) stops the run instead of selecting nothing.
changed=$(git diff --no-renames --name-only "$base"...HEAD)
echo "Changed since $base:"
sel=$(printf '%s\n' "$changed" | select_tests)
echo "Selected: $(printf '%s' "${sel:-no tests}" | tr '\n' ' ')"
case $sel in
  "") ;;
  full) exec mise run ci ;;
  *)
    filters=$(printf '%s\n' "$sel" | sed -n 's/^unit //p')
    # shellcheck disable=SC2086 # one filter per word
    [ -z "$filters" ] || cargo test --locked -p keybind-find --bin keybind-find -- $filters
    # main.rs's tests are `tests::…`; every other module's are `…::tests::…`.
    if printf '%s\n' "$sel" | grep -qx main; then
      cargo test --locked -p keybind-find --bin keybind-find -- tests:: --skip ::tests::
    fi
    for t in $(printf '%s\n' "$sel" | sed -n 's/^test //p'); do cargo test --locked -p keybind-find --test "$t"; done ;;
esac
