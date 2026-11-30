#!/bin/sh
# Which tests a change needs (story 13.1): per-PR CI runs only these; the full suite runs before releases.
#
#   git diff --name-only BASE...HEAD | sh ci/select-tests.sh      prints the selection, one per line:
#       full                    the whole `cargo test --locked`
#       unit providers::<m>::   the unit tests (in the keybind-find binary) of one provider module
#       test <name>             one integration test (tests/<name>.rs)
#     nothing printed means no tests. Why each path chose what it did goes to stderr.
#   sh ci/select-tests.sh run [BASE]                               runs the selection against BASE (origin/staging).
#   sh ci/select-tests.sh budget START                             fails loudly if over 5 min since START (epoch s).
#
# Anything this doesn't place selects the full suite: a wrong guess costs time, never coverage.
set -eu
cd "$(dirname "$0")/.."

# The tests covering every file whose source matches the regex $1: a provider module's own tests; for
# src/providers/mod.rs (its dispatch names every provider), its own tests; "full" for any other file (src/*.rs).
# Prints nothing when no file matches.
users() {
  for f in $(grep -rlE --include='*.rs' -e "$1" src || true); do
    case $f in
      src/providers/mod.rs) echo 'unit providers::tests::' ;;
      src/providers/*.rs) m=${f#src/providers/}; echo "unit providers::${m%.rs}::" ;;
      *) echo full ;;
    esac
  done
}

select_tests() {
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    case $p in
      *.md | docs/* | man/* | packaging/* | LICENSE | tests/e2e/* | tests/vm/* | .gitignore \
        | .github/workflows/nix.yml | .github/workflows/release.yml) s= ;;
      src/providers/mod.rs | src/providers/*/*) s=full ;;
      src/providers/*.rs)
        # The module's own tests, and those of the modules (one level) that use it: `kdl_v1`, `pinned`, … are helpers.
        m=${p#src/providers/}; m=${m%.rs}
        s=$(printf 'unit providers::%s::\n' "$m"; users "(^|[^A-Za-z0-9_])$m::") ;;
      data/*/*) d=${p#data/}; d=${d%%/*}; s=$(users "data/$d/"); s=${s:-full} ;;
      templates/*) s='test templates' ;;
      tests/cli.rs) s='test cli' ;;
      *) s=full ;;
    esac
    printf '%s -> %s\n' "$p" "$(printf '%s' "${s:-no tests}" | tr '\n' ' ')" >&2
    [ -z "$s" ] || printf '%s\n' "$s"
  done | sort -u | {
    sel=$(cat)
    if printf '%s\n' "$sel" | grep -qx full; then echo full; elif [ -n "$sel" ]; then printf '%s\n' "$sel"; fi
  }
}

if [ "${1:-}" = budget ]; then
  t=$(($(date +%s) - $2))
  echo "CI took ${t}s; the per-PR budget is 300s."
  [ "$t" -le 300 ] || { echo "::error title=CI budget::This run took ${t}s, over the 5-minute per-PR budget."; exit 1; }
  exit 0
fi
if [ "${1:-}" != run ]; then select_tests; exit; fi

base=${2:-origin/staging}
echo "Changed since $base:"
sel=$(git diff --name-only "$base"...HEAD | select_tests)
echo "Selected: $(printf '%s' "${sel:-no tests}" | tr '\n' ' ')"
case $sel in
  "") ;;
  full) cargo test --locked ;;
  *)
    filters=$(printf '%s\n' "$sel" | sed -n 's/^unit //p')
    # shellcheck disable=SC2086 # one filter per word
    [ -z "$filters" ] || cargo test --locked -p keybind-find --bin keybind-find -- $filters
    for t in $(printf '%s\n' "$sel" | sed -n 's/^test //p'); do cargo test --locked -p keybind-find --test "$t"; done ;;
esac
