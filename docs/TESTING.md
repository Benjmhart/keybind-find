# Testing

How the tests run, what each test file covers, and the gaps that stay untested on purpose.

## Running the tests

The gate is `mise run ci`:

```sh
mise install
mise run ci
```

`mise run ci` runs, in order:

1. `cargo fmt --check` — formatting.
2. `cargo clippy --all-targets --locked -- -D warnings` — lints, warnings denied.
3. `cargo test --locked` — every unit and integration test in the workspace.
4. `cargo package --locked` — the release tarball and its file list.
5. Two `cargo package --locked --list` checks, one per crate — only the files that crate's `include` allows, and
   every file it must ship (the sheet crate's `src/`, `tests/` and fixtures; the binary's `src/`, `data/`, `man/`,
   `docs/` and `README.md`).

CI does not run that full gate on every pull request. Ordinary pull requests and pushes to `staging` run
`mise run ci-pr` (`.github/workflows/ci.yml`): the selection script's self-test (`ci/select-tests.test.sh`), then
`cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, and only the tests selected from the diff
by `ci/select-tests.sh`, with a 5-minute budget. The full `mise run ci` runs on pushes to `main`, on `release/*`
pull requests and on `workflow_dispatch`. When the selected tests include `providers::mpv::` (or the full gate
runs), CI also installs `mpv` with apt first; `mpv`'s version is the runner image's unpinned one.

The bare equivalents (against whatever Rust is on `PATH`) are:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo package --locked
```

`cargo test --locked` runs the two crates' tests together, since the workspace's `default-members` are both the
binary and `crates/keybind-find-sheet`. A single test can be run with, e.g.:

```sh
cargo test --locked -p keybind-find providers::lazygit::tests::a_real_repo
cargo test --locked -p keybind-find-sheet
```

Rust (with `rustfmt` and `clippy`) and the real `nvim` some tests run against are pinned in `mise.toml`. The e2e
and vm harnesses are not part of `cargo test`; see below.

## The test files

### Unit tests, `#[cfg(test)] mod tests` at the bottom of each source file

- `crates/keybind-find-sheet/src/lib.rs` — 21 tests for the sheet model and key notation: `Sheet`/`Bind`/`Name`/
  `Values` and `Request`/`Response`/`Manifest` JSON both ways, `chord`, `Modifier`/`Keysym`/`Chord`/`Key` parsing
  to canonical spelling, key checks (including `normalize_sheet` through the response path), and the `run`/
  `run_request` stdin→stdout protocol through the in-process `serve` seam and one child-process test. The
  `testing::assert_fixture` helper has its own match, mismatch and key-check tests.
- `src/sheet.rs`, `src/scope.rs`, `src/usage.rs` — entries flattening, `when`-scope filtering/tagging, and the
  usage log's counts/ranking/path rules. `usage`'s environment-writing wrappers (`path`, `load`, `record` and
  missing-state-directory refusal) are tested in a child test binary with a controlled `XDG_STATE_HOME`/`HOME`.
- `src/config.rs`, `src/picker.rs`, `src/plugins.rs` — config stanzas and refusals (plus `load`/`picker`/`plugins`
  reading a controlled `XDG_CONFIG_HOME` in a child process), picker command lines, fallback picker alignment,
  columns/JSON input, fzf arguments, its key-search signal socket, and plugin matching, manifests, caching,
  `plugin list`/`add` wrappers and `check-plugin`.
- `src/context.rs` — window/process detection with fake `/proc` and environment seams (the largest unit suite).
  `live_window` is an `#[ignore]` manual check for a live X session.
- `src/run.rs`, `src/portal.rs`, `src/capture.rs` — the xdotool/wtype command lines; the portal protocol's pure
  helpers (paths, device/response codes, handshake deadlines, token file, sender checks, session handles, event
  encoding, keysym table, `Start` refusal) plus `send` refusing a bad key before any D-Bus connection is opened;
  and key-capture decoding/ending rules. `capture_until`/`capture` refusal paths and the `layout_keysyms`/
  `shifted_keysyms` wrappers (against a fake `xmodmap` on a controlled `PATH`) are covered in child-process
  tests; the real X keyboard grab and event loop are not.
- `src/providers/*.rs` — every provider module except `alacritty_defaults.rs` has a test module. Most parser
  suites draw on `tests/fixtures/`; some use inline inputs. `alacritty_defaults.rs` is built-in data
  (`include_str!`) with no tests of its own; `providers/mod.rs` checks its version pin and the dispatch table.
  The `alacritty::sheet` wrapper reading an environment's config is covered in a child-process test.

### Integration tests, `tests/`

- `tests/cli.rs` — the whole binary run as a child with a clean environment, a fixture xmonad keymap and an empty
  `PATH`: `dump` (all and named), `--print`, bad arguments, no entries, the whole pick/cancel flow, the usage log
  (logging, ranking, failed sends not logged, unwritable/unreadable log lines), the fallback picker's aligned
  columns, the fzf path (mapping its hidden own-entry index back, Escape/out-of-range cancels, failures), and the
  dmenu fallback when alacritty is absent. Plugin commands are not tested here; they are covered by
  `src/plugins.rs`'s unit tests, `main.rs`'s command tests, and `tests/templates.rs`.
- `tests/templates.rs` — every plugin template in `templates/` through `templates/check.sh`: the template's own
  test script and `keybind-find check-plugin`; a template whose interpreter is missing is skipped with a message,
  except under CI (where only Lua may be missing).

### End-to-end, not under `cargo test`

- `tests/e2e/` (`tests/e2e/run`) — a real desktop in Docker built from `tests/e2e/Dockerfile`, with programs
  installed and each case's configs in `tests/e2e/home`. On X11 (Xvfb) it starts i3, awesome, qtile, Openbox and
  herbstluftwm; on Wayland it starts headless sway, niri, labwc and Hyprland (Hyprland needs a GPU render node and
  is skipped without one). It runs `keybind-find dump` against the running programs and checks the results with
  `tests/e2e/check.py`/`oracle.py`. It also runs picks through a fake GNOME session and
  `tests/e2e/fake_portal.py` on the session bus, checking the portal calls, stored token and resulting keys.
- `tests/vm/` (`tests/vm/run`, `tests/vm/go`) — boots a pinned Fedora Workstation (GNOME) or KDE live ISO in QEMU
  with KVM and a display, serves a static `keybind-find`, and runs `tests/vm/go` inside the guest: it installs
  the binary, opens the desktop's editor and picks twice through the real RemoteDesktop portal (the first pick
  approves the dialog and stores a token, the second should not ask again), then uploads a report.

### Fixtures

- `tests/fixtures/` — real configs, program outputs and fake parsers used by provider and sheet tests, plugin
  fixture scripts, and the xmonad keymap used by `tests/cli.rs`.
- `crates/keybind-find-sheet/tests/fixtures/` — the `sample.txt`→`sample.json` pair used by the sheet crate's
  `testing::assert_fixture`.

## Tests that need the real program

Most tests are hermetic, but some run a real tool or desktop and skip with a printed `skipping: ...` message when
their prerequisite is missing (unless they are part of the CI e2e suites, which require their programs):

- `providers::mpv::tests::real_mpv_*` run real `mpv` headless. When `mpv` is absent they print a skip and return,
  except under `CI` where `has_mpv` panics so a misconfigured CI can't silently skip them. CI installs `mpv` only
  when the selection includes `providers::mpv::` or runs the full `mise run ci`.
- `providers::lazygit::tests::a_real_repo` and the repo-file part of
  `version_from_the_focused_binary_and_the_repo_files` run real `git`; they print a skip when git is not
  installed. `real_lazygit_version` runs real `lazygit` and skips when it isn't installed.
- Many other provider modules have conditional `real_*`/`live_*` tests for their program or platform tools
  (`nvim`, `vim`, `emacs`, `foot`, `awesome`, `qtile`, `gsettings`, `xvfb`, `lua`, etc.). Some need more than the
  program itself (Xvfb, a D-Bus session, a display). `nvim` is installed in CI from `mise.toml`; other tools vary
  with the runner image.
- `context::tests::live_window` is ignored by default and is a manual check on a live X session:
  `cargo test --locked live_ -- --ignored --nocapture`.

## Gaps that stay untested

- `src/capture.rs` — the real X server interaction (grabbing the keyboard, reading X events and driving
  `chord_for`/`held_after` from actual events) isn't unit-tested; the state machine is tested from synthetic
  values, and the X-free refusal and `xmodmap`-based wrapper paths are covered. The e2e/VM end-to-end suites use
  real captures in their desktop sessions.
- `src/portal.rs` — the real D-Bus handshake (`open`, `NotifyKeyboardKeysym`, `Session::close`) is not unit-tested
  without a portal service; the protocol helpers, token file, wait logic, event encoding, keysym table and
  pre-connection refusals are. Real portal traffic is exercised by `tests/e2e` against `fake_portal.py` and by
  `tests/vm` against the live GNOME/KDE portals.
- `crates/keybind-find-sheet/src/lib.rs` — `normalize_sheet` and `run_request` are exercised through their
  callers (`serve`, response parsing and `run`) rather than each by a dedicated direct unit test.
- Provider `sheet` entry points that read host files or spawn programs are mostly tested through their parser
  seams, fixtures and the CLI/e2e suites. The thin environment wrappers are covered where practical with
  child-process tests (e.g. `alacritty::sheet`); the rest rely on the same parser tests and the provider dispatch
  test, with only selected real-program conditional tests running during `cargo test`.

These wrappers are intentionally kept small (environment lookup and out) so the untested surface stays trivial;
when one grows logic, move that logic into a pure function and test the function, as the modules above do. The
environment-reading tests that do exist re-run the test binary as a child with a controlled environment so they
never race the parallel test harness's own environment.
