# Testing

How the tests run, what each test file covers, and the gaps that stay untested on purpose.

## Running the tests

The gate is `mise run ci` (what CI runs on every pull request):

```sh
mise install
mise run ci
```

That runs, in order:

1. `cargo fmt --check` — formatting.
2. `cargo clippy --all-targets --locked -- -D warnings` — lints, warnings denied.
3. `cargo test --locked` — every unit and integration test.
4. `cargo package --locked` — the release tarball and its file list.

The bare equivalents (against whatever Rust is on `PATH`) are:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

`cargo test --locked` runs the two crates' tests together, since the workspace's `default-members` are both the
binary and `crates/keybind-find-sheet`. A single test can be run with, e.g.:

```sh
cargo test --locked -p keybind-find providers::lazygit::tests::a_real_repo
cargo test --locked -p keybind-find-sheet
```

Rust, and the real `nvim` some tests run against, are pinned in `mise.toml`. The e2e and vm harnesses are not part
of `cargo test`; see below.

## The test files

### Unit tests, `#[cfg(test)] mod tests` at the bottom of each source file

- `crates/keybind-find-sheet/src/lib.rs` — the sheet model and key notation: `Sheet`/`Bind`/`Name`/`Values` and
  `Request`/`Response`/`Manifest` JSON both ways, `chord`, `Modifier`/`Keysym`/`Chord`/`Key` parsing to canonical
  spelling, `normalize_sheet`, and the `run`/`run_request` stdin→stdout protocol (through the in-process `serve`
  seam and, once, a child process).
- `src/sheet.rs`, `src/scope.rs`, `src/usage.rs` — entries flattening, `when`-scope filtering/tagging, and the
  usage log's counts/ranking/path rules (the pure parts; the file I/O wrappers are below).
- `src/config.rs`, `src/picker.rs`, `src/plugins.rs` — config stanzas and refusals, picker command lines, plugin
  matching/manifests/caching/`plugin add`/`check-plugin`.
- `src/context.rs` — window/process detection, with fake `/proc` and env seams (the largest unit suite).
- `src/run.rs`, `src/portal.rs`, `src/capture.rs` — the xdotool/wtype command lines, the Wayland portal protocol
  against a fake portal bus, and key-capture decoding (the pure decode helpers; the X grabs are not exercised).
- `src/providers/*.rs` — one parser suite per provider, fed by `tests/fixtures/` so it passes without the program
  installed. `src/providers/alacritty_defaults.rs` is only built-in data (`include_str!`) and has no tests.

### Integration tests, `tests/`

- `tests/cli.rs` — the whole binary run as a child with a clean environment and an empty `PATH`: the `dump`
  command, `--print`, plugin commands, and the picker through a stand-in tool.
- `tests/templates.rs` — every plugin template through its own test script and `keybind-find check-plugin`.

### End-to-end, not under `cargo test`

- `tests/e2e/` (`tests/e2e/run`) — a full desktop in Docker with the real programs, checked against oracles.
- `tests/vm/` (`tests/vm/run`, `tests/vm/go`) — a VM image that boots and runs the e2e suite.

### Fixtures

- `tests/fixtures/` — real configs and program output each provider's parser is tested against.
- `crates/keybind-find-sheet/tests/fixtures/` — the `sample.txt`→`sample.json` pair used by the sheet crate's
  `testing::assert_fixture`.

## Tests that need the real program

Most tests are hermetic, but a few run the real tool when it is on `PATH` and skip (with a printed message) when
it is not:

- `providers::mpv::tests::real_mpv_*` run real `mpv` headless. `has_mpv` panics under `CI` if mpv is missing, so
  CI installs it (`.github/workflows/ci.yml`).
- `providers::lazygit::tests::a_real_repo` and friends run real `git` for `git init` and `repo_files`; they skip
  when git is not installed.
- `providers::emacs::tests` and a few others run the real program when available.

## Gaps that stay untested

The public entry points below have no direct test. Each is a thin wrapper around a tested pure core, and reads the
environment or spawns a program, which a unit test can't isolate without racing the parallel test harness's own
environment:

- `src/usage.rs` — `load` and `record` read/write the usage log under `$XDG_STATE_HOME`/`$HOME` via `path()`;
  their logic (`counts`, `rank`, `path_from`, `state_dir_from`, `line`) is tested directly.
- `src/config.rs` — `load`, `picker`, `plugins` read `~/.config/keybind-find/config.toml`; the parsing and
  refusal logic is tested through `load_with_plugins`/`picker_at`/`plugins_from` on a path or text.
- `src/capture.rs` — `capture`, `capture_until`, `layout_keysyms`, `shifted_keysyms` grab the X server or read
  `xmodmap`/`xkbcomp`; their decoding (`chord_for`, `parse_shifted`, `parse_keymap`, the end-of-session state
  machine) is tested on text.
- `src/portal.rs` — `send` and `Session` talk to the real `org.freedesktop.portal.RemoteDesktop` over D-Bus; the
  handshake and event encoding are tested against a fake portal bus.
- Each provider's `pub fn sheet` spawns the program and reads its output; the parser it feeds is tested against
  fixtures, and `tests/cli.rs` covers the dispatch end-to-end for the providers it can.

These wrappers are intentionally as small as possible (an error line and out) so the untested surface stays trivial;
if one grows logic, move that logic into a pure function and test the function, as the modules above do.
