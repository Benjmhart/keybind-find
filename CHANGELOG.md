# Changelog

All notable changes to keybind-find are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- opencode 2: its keys when a session has focus, in a terminal or inside herdr, tmux, zellij or screen: its default table (2.7.0) with your `cli.json` keybinds on top, `<leader>` written out, and a dialog's or viewer's keys tagged with where they work (`[opencode_context=dialog]`).
- pi, the coding agent: its keys when a session has focus, in a terminal or inside herdr, tmux, zellij or screen: its default tables (1.12.0) with your `keybindings.json` on top, and a menu's, the tree's or a list's keys tagged with where they work (`[pi_context=tree]`).
- Antigravity CLI (`agy`): its keys when a session has focus, in a terminal or inside herdr, tmux, zellij or screen: its defaults (1.5.22) with your `keybindings.json` on top, and a menu's, a confirmation's or Agent View's keys tagged with where they work (`[agy_context=confirm]`).

### Changed

- Built-in defaults for the current versions of two programs. New keys: VS Code 1.151.1 (the Markdown editor's bold, italic and insert menu, find and go to page in a PDF preview, chat and agent sessions, even editor widths and more). Same keys, so no more version note: herdr 0.9.5; its `ctrl++` for the plus key is read too.

## [1.6.0] - 2026-12-29

### Added

- Claude Code: its keys when a session has focus, in a terminal or inside herdr, tmux, zellij or screen: its documented defaults with your `keybindings.json` on top, each menu's and dialog's keys tagged with where they work (`[claude_context=transcript]`), and the prompt's fixed keys (`!`, `@`, …).

## [1.5.5] - 2026-12-27

### Changed

- Built-in defaults for the current versions of these programs. New keys: lazygit 0.69.0 (jump back and forward, a commit's message, the origin of a line, whole-file context and more; a key list in its config is now all of a command's keys), zathura 2026.12.22 (visual mode, paging the index), Zed 1.34.0 and Obsidian 1.16.2. Same keys, so no more version note: foot 1.29.0, kitty 0.51.1, Konsole 26.12.0, labwc 0.20.3, nano 9.4 and xfce4-terminal 1.2.1.

### Security

- `zbus` 6.9.0 (RUSTSEC-2026-0724): a local program could cut keybind-find off from D-Bus, which the RemoteDesktop portal (GNOME and KDE on Wayland) uses.

## [1.5.4] - 2026-12-26

1.5.3 was tagged but never released: its release build failed before anything was published.

### Added

- Releases carry a static riscv64 binary (`riscv64gc-unknown-linux-musl`) beside the x86_64 one; the test suite runs on riscv64 hardware in CI.

### Security

- `serde_json` 1.0.157 (RUSTSEC-2026-0650, RUSTSEC-2026-0659 and a `RawValue` validation fix) and `rustix` 1.1.7 (RUSTSEC-2026-0486). `Cargo.lock` is now checked against RustSec every week.

### Fixed

- alacritty: a key that works only in Vi mode or while searching is tagged with the states it works in (`[alacritty_mode=vi]`, `[alacritty_mode=search,vi_search]`), not listed as a key that works any time; a binding that needs a mode it also excludes, which alacritty never fires, is left out with a note.

## [1.5.2] - 2026-12-17

### Fixed

Found by trying each desktop and GUI program on a lived-in public config (#103-#115, #130-#135):

- Hyprland: a pick of one of Hyprland's own binds is refused, naming the keys to press, unless `input:resolve_binds_by_sym` is on; with it off Hyprland matched the sent key as Escape and ran another bind (#161).
- Hyprland: a pick of an app's key is refused the same way when, with `input:resolve_binds_by_sym` off, Hyprland has a bind on that key's modifiers + Escape, which would run instead of the app's key (#171).
- i3: blanks around `+` in a `bindsym` key are read as i3 reads them (`ctrl + F1` is ctrl+F1), not as a bind of `ctrl` alone (#159).
- i3: a modifier followed by a blank with no `+` (`bindsym Mod4 q`) is read as i3 reads it, as Mod4+q (#170).
- sxhkd: a hotkey that cycles through commands (`{floating,tiled}`) is listed once, its commands joined and marked "(alternates)"; a sequence item's leading blank is trimmed (#165).
- GNOME (and every GTK accelerator reader): a key named without its `XF86` prefix (`<Super>AudioStop`) gets it, as mutter and GTK do, so a pick sends the right key (#166).
- foot: the search and URL mode bindings are tagged with their mode (`[foot_mode=search]`, `[foot_mode=url]`), not listed as normal-mode keys (#160).
- VS Code and Zed: a bind listed twice as the same entry, because its two `when`s or contexts reduce to the same scopes, is listed once (#168, #164).
- GIMP: key-name aliases are one key (`Page_Up` is `Prior`), so a `shortcutsrc` line on `Prior` takes the key from GIMP's default, as GIMP does (#162).
- LibreOffice: a key bound to a style is described by the style's name, as Customize › Keyboard shows it, not by the raw `.uno:StyleApply` command (#163).

## [1.5.1] - 2026-12-17

### Fixed

Found by trying each terminal program on a lived-in public config (#116-#129):

- fish: a multi-line bind command (fish's own vi-mode Escape among them) is shown on one line, not with `\x0a` and its indentation (#152).
- GNU screen: a bound command is shown as screen's help page shows it: `^Z` for a control character, an argument with a space in quotes (#154).
- Kakoune: a mapping with no docstring, read from the running Kakoune, shows its keys as typed (`:delete-buffer<ret>`), not as `:delete<minus>buffer<ret>` (#151).
- lazygit: with `quitOnTopLevelReturn: true`, the global Esc is "Quit", as lazygit shows it (#155).
- ranger: a `source` line whose file can't be read gets its own note naming the file and line; ranger reads on past it (#156).
- Midnight Commander: sections mc 4.8.33 doesn't load (such as the old `[main]`) and action names it doesn't know are left out; a dead default no longer hides a working key (the tree's F2 and ctrl+r are `Reread`) (#150).
- Emacs: a `menu-item` with a `:filter` no longer hides the binding Emacs falls back to when the filter declines; it is listed as "(only when its filter allows)" (#153).

## [1.5.0] - 2026-12-06

### Added

- labwc: the keybinds of the `rc.xml` labwc reads, each with its actions, over labwc's built-in keys (0.20.2's built in) as labwc applies them: at `<default/>` or when no keybind is read, a key bound again replacing the earlier one, a keybind with no action removing its key. Found as the session's window manager under Wayland; no focused window is read.
- Hyprland: checked end to end against a real Hyprland 0.57.0 (headless, in the e2e image, on the host's GPU render node): a key of its config, the focused window, and the key of every bind against Hyprland's own `hyprctl binds`. Not yet tried on a real Hyprland desktop.
- Cinnamon and MATE: their window, desktop and media-key shortcuts and your custom shortcuts, from `gsettings` as GNOME's are (MATE's custom shortcuts found with `dconf list`), each as the session's window manager on X11; checked end to end against the desktops' own settings libraries (cinnamon-desktop 6.6.2, marco 1.29.0, mate-settings-daemon 1.28.0).
- herbstluftwm: the keys the running herbstluftwm has bound, from `herbstclient list_keybinds`, each with its command; checked end to end against herbstluftwm 0.9.6's own list.
- qtile: the keys the running qtile has bound (X11), from `qtile cmd-obj -o root -f display_kb`, each with its description, chords as key sequences; checked end to end against qtile 0.37.1's own key table.

## [1.4.1] - 2026-11-25

### Changed

- GIMP: the built-in defaults are GIMP 3.2.8's, so GIMP 3.2.8 gets no "using the defaults of 3.2.6" note; its defaults are unchanged from 3.2.6, which keeps its own.
- Releases publish to crates.io from the release tag (trusted publishing).

### Fixed

- The unit tests no longer fail on a busy machine (a parse time limit, a "Text file busy" race, a pipe-close grace), so packagers can run them all, in parallel.

## [1.4.0] - 2026-11-22

### Added

- LibreOffice: the shortcuts of the module in front (Writer, Calc, Impress, Draw, Math, Base, Start Center) and the global ones, named as its menus name them: its installed defaults with your Tools › Customize › Keyboard changes applied, read as LibreOffice reads them ([#59](https://github.com/Benjmhart/keybind-find/issues/59)).
- Inkscape: its keyboard shortcuts by section, named as its Keyboard preferences name them: the preset it loads (its own, Xara, Corel, …) with your `keys/default.xml` on top, read as Inkscape reads them ([#61](https://github.com/Benjmhart/keybind-find/issues/61)).
- GIMP 3: its keyboard shortcuts by menu group, named as GIMP's menus name them: GIMP 3.2.6's defaults with your `shortcutsrc` applied as GIMP applies it ([#60](https://github.com/Benjmhart/keybind-find/issues/60)).
- Where the keys come from: for the 25 programs whose defaults are built in for one version, fzf's header says which version's defaults are listed and which version is installed, in red when keybind-find has no defaults for the installed version or that version is unknown, and `keybind-find dump` adds a `source` object; Konsole, Midnight Commander, ranger, ncmpcpp and lf are now asked their version (`--version`, lf's `-version`), Obsidian's is read from its window title ([#80](https://github.com/Benjmhart/keybind-find/issues/80)).
- lf: its keys in normal, visual and command-line mode, asked of the running lf (`lf -remote "query <pid> maps"`) once it has run a shell command, else lf r42's defaults with your `lfrc` files, `-command`s and `source`d files on top, read as lf reads them ([#54](https://github.com/Benjmhart/keybind-find/issues/54)).
- lazygit: its keys by panel, as its keybindings cheatsheet lists them, lazygit 0.66.2's defaults with your `config.yml` files and the repo's `.lazygit.yml`/`.git/lazygit.yml` applied as lazygit applies them (their `keybinding:` section, read with a strict YAML subset); custom commands aren't listed yet ([#56](https://github.com/Benjmhart/keybind-find/issues/56)).
- nnn: its keys as built (nnn 5.3's key table), plus the plugin (`;` + key) and bookmark (`b` + key) keys of the running nnn's `NNN_PLUG` and `NNN_BMS`, read from its environment as nnn parses them ([#55](https://github.com/Benjmhart/keybind-find/issues/55)).
- Kakoune: its built-in keys by mode (Kakoune 2026.05.21's, from its source) with the running session's mappings on top, asked through `kak -p` (`debug mappings`: kakrc, plugins, hooks, window and buffer maps), else your kakrc and autoload files read as Kakoune parses them ([#58](https://github.com/Benjmhart/keybind-find/issues/58)).
- Openbox (alone, or under LXDE or LXQt): the keybinds of the `rc.xml` Openbox loaded (the one its `_OB_CONFIG_FILE` names, else the XDG lookup Openbox does), each with its actions, chains as key sequences, grouped under the comments that head them ([#52](https://github.com/Benjmhart/keybind-find/issues/52)).
- qutebrowser: its bindings by mode, asked of the running browser over its IPC socket (`:debug-pyeval --file` with a script of keybind-find's: exactly what `qute://bindings` lists, and the mode it is in), else qutebrowser 3.7.0's defaults with your `autoconfig.yml` on top, read by qutebrowser's own Python ([#49](https://github.com/Benjmhart/keybind-find/issues/49)).

### Changed

- A plugin in `config.toml` named `lf`, `lazygit`, `nnn`, `kakoune`, `openbox`, `qutebrowser`, `gimp`, `inkscape` or `libreoffice` is now refused ("keybind-find's own"): each is a built-in provider's name now. Rename the plugin.

## [1.2.0] - 2026-11-19

### Added

- WezTerm: its keys from `wezterm show-keys`, as WezTerm reads your `wezterm.lua` (defaults, `keys`, key tables tagged `key_table`, leader binds as sequences), and the program in its focused pane, asked of `wezterm cli list-clients` with nothing to configure ([#48](https://github.com/Benjmhart/keybind-find/issues/48)).
- zellij: its keys in every mode, tagged `input_mode`, from the installed zellij's keybinding preset (`zellij setup --dump-keybinds`, from 0.46, leader keys included) or default keys (before), with your `config.kdl` applied as zellij applies it, and nvim in its focused pane ([#57](https://github.com/Benjmhart/keybind-find/issues/57)).
- sxhkd (bspwm, or any X11 window manager): the hotkeys of your running sxhkd, from the config files it loaded, read and expanded as sxhkd 0.6.3 does (`{a,b}` and `{1-9}` sequences, chains as key sequences), each described by the comment above it ([#51](https://github.com/Benjmhart/keybind-find/issues/51)).
- Konsole: its shortcuts, Konsole 26.08.2's defaults built in with your Configure Keyboard Shortcuts changes (`konsoleui.rc`, `sessionui.rc`), shortcut scheme and profile shortcuts on top, and the default keytab's scrolling keys ([#47](https://github.com/Benjmhart/keybind-find/issues/47)).
- awesome: its hotkeys from the running awesome over D-Bus (what its hotkeys popup reads), with each key's description and group; nothing to set up for the stock config, an `rc.lua` must load `awful` ([#50](https://github.com/Benjmhart/keybind-find/issues/50)).
- niri: its binds from the `config.kdl` niri reads (KDL 1 as niri 26.04 reads it, `include`s merged as niri merges them), each with its `hotkey-overlay-title` or else its action, and the focused window from `niri msg --json focused-window`, so the focused app's keys are listed under niri too; niri's own binds are listed but not sent (wtype's keys reach the window, not niri) ([#53](https://github.com/Benjmhart/keybind-find/issues/53)).
- KDE Plasma and GNOME on Wayland: a pick is sent through the desktop's RemoteDesktop portal (keys pressed as X keysyms, espanso triggers typed), after you allow it once; the approval is kept in `~/.local/state/keybind-find/portal-token`, and a `run` entry's program now starts there too.

### Fixed

- Global sheets (with `run` macros, and dwm's session sheet on an empty desktop) now apply when the focused window's class is unknown: GNOME on Wayland, and KDE without kdotool.
- After the portal's permission dialog, the first keys wait 500 ms for the window to take focus back; GNOME dropped a pick's first chord without the wait.

## [1.1.2] - 2026-11-10

### Fixed

- The unit tests remove their scratch files when they finish, failed tests included. Before, every `cargo test` left new `kbf-*` directories in `$TMPDIR`, some unreadable, which made tmpfiles cleaners fail ([#44](https://github.com/Benjmhart/keybind-find/pull/44)).

## [1.1.1] - 2026-11-09

### Documentation

- `docs/picker.md`: how to size and theme the picker window (fuzzel's `fuzzel.ini` or flags, fzf's terminal, the others' flags), and wofi, bemenu, tofi and plain rofi as dmenu-style `[picker]` examples ([#41](https://github.com/Benjmhart/keybind-find/issues/41)).

## [1.1.0] - 2026-11-06

### Added

- Sheets: a global sheet (`"provider": "*"`, or an executable sheet named `global`) applies whatever window is focused, and a binding with `"run": ["argv0", "arg"]` runs that program when picked (no shell; after the picker has closed and focus is back, as keys would be sent; not waited for) in place of keys, so macros without a key of their own are findable. `keybind-find-sheet`'s `Bind` has a new `run` field (left out of the JSON when empty; a Rust plugin that builds `Bind` by hand adds `run: Vec::new()`).

## [1.0.0] - 2026-10-31

### Changed

- The xmonad float rule in the docs caps the picker at 90% of the screen; `doCenterFloat` alone let it run off a small or high-DPI screen.
- The oldest Rust that builds keybind-find is now 1.95 (`rust-version`, was 1.98), so `cargo install` works with the Rust most distributions ship.

### Added

- vim: a running vim with a server (`--servername`, or gvim's own) is asked for its maps, mode and filetype over `--remote-expr`, so its buffer's maps and maps made by hand are listed and other modes' maps hidden; without a server, the headless read as before.
- helix: its keys in normal, select and insert mode from the default keymap pinned per version (25.01.1, 25.07.1) with your `config.toml` keys merged as helix merges them, when helix is in the focused terminal. A plugin named `helix` is now refused, since the name is the built-in provider's.
- Xfce Terminal: its menu and scrolling shortcuts from defaults pinned per version (1.2.0) with your `accels.scm` on top; and on X11 the program in the focused window of a terminal serving several windows from one process (Xfce Terminal, kitty, urxvtd, …) is found by the `WINDOWID` in its environment, when no window of that process has tabs and each window it names still exists.
- ranger: its file-browser keys from the default rc.conf pinned at 1.9.4 (the same since 1.9.3) with `/etc/ranger/rc.conf` and your `rc.conf` on top, read into ranger's key tree, when ranger is in the focused terminal.
- ncmpcpp: its keys from defaults pinned at 0.10.1 (the same since 0.9.2) with your `bindings` files on top, read as ncmpcpp reads them, when ncmpcpp is in the focused terminal.
- Zed: its keys from the Linux keymaps of Zed 1.25.3 (built in) for your base keymap and vim or helix mode, with your `keymap.json` on top, each bind's context as tags, and the file's extension guessed from the window title.
- Emacs: the keys active in the buffer you are in, asked of the running Emacs over its server (`emacsclient`), with its major mode and evil state as facts; with no server, the global map (and evil's state maps) of your init file from `emacs --batch`. In a terminal (`emacs`, `emacsclient -t`) or an Emacs window.
- st, surf, tabbed and dwm: their stock keys from `config.def.h` (st 0.9.3, surf 2.1, tabbed 0.9, dwm 6.8) as built-in sheets, st's, surf's and tabbed's by window class and dwm's in a dwm session.
- VS Code: a small companion extension (`editors/vscode/`) that tells keybind-find the focused window's language and file extension, in place of the window-title guess.
- VS Code (and Insiders, VSCodium, Code - OSS): its default keys (1.143.1) with your installed extensions' and your `keybindings.json` on top, each `when` clause as scopes, and the file's language guessed from the window title.
- Midnight Commander: its keys by keymap section, from mc's compiled-in defaults (4.8.33) with the system and your keymap on top, when mc, mcedit, mcview or mcdiff is in the focused terminal.
- GNOME Terminal: its keyboard shortcuts from `gsettings`, as its preferences set them, when a GNOME Terminal window has focus (on X11, sway and Hyprland).
- Obsidian: its command hotkeys from defaults pinned for 1.14.5 with the focused vault's `hotkeys.json` on top (the vault picked by window title), when an Obsidian window has focus.
- foot: its key, search and URL bindings from defaults pinned per version (1.28.0) with your `foot.ini` on top (following `include=`), and its text bindings, when a foot or footclient window has focus.
- GNOME: its window, shell, mutter and media-key shortcuts, your custom shortcuts and the overlay key, from `gsettings`; on GNOME Wayland the list opens in fzf in alacritty (fuzzel needs layer-shell).
- micro: its keys from defaults pinned per version (2.0.11, 2.0.14, 2.0.15) with your `bindings.json` on top, when micro is in the focused terminal.
- zathura: its keys from defaults pinned per version (0.5.2, 0.5.11, 2026.10.23) with your zathurarc's `map`/`unmap` on top, when a zathura window has focus.
- yazi: its keys from pinned default keymaps (25.4.8, 25.5.31, 26.9.1) with your `keymap.toml` merged in, when yazi is in the focused terminal.
- i3: the bindings of the config i3 has loaded, from `i3-msg -t get_config`, read with sway's parser.
- Xfce: xfwm4's window shortcuts and the application shortcuts from `xfconf-query`, as Xfce picks your customized set or its defaults.
- kitty: its keys from pinned defaults (0.49.2) with your kitty.conf on top, and, with kitty's remote control on, the program in its focused tab.
- GNU screen: its command keys from pinned defaults (4.9.1, 5.0.2) with your screenrc on top, and nvim inside screen.
- Ghostty: its keys from `ghostty +list-keybinds` (key tables tagged), when a Ghostty window has focus.
- KDE Plasma: its global shortcuts and apps' launch shortcuts, the focused window on Wayland through `kdotool`, and, on KDE and GNOME under Wayland, an error naming the keys to press instead of a send that can only fail.

### Fixed

- zathura: your `~/.config/zathura/zathurarc` was ignored, since native zathura's windows carry the Flatpak's app id (`org.pwmt.zathura`) and were taken for the Flatpak's; its file is read now unless there is none, then the Flatpak's.
- A GTK terminal (GNOME Terminal, Terminator) lost the program inside to its image-loader sandbox (`bwrap`), a second child with no tty: only children with a tty count now.
- Wayland: `XDG_CURRENT_DESKTOP=KDE` or `GNOME` names KDE or GNOME only while Plasma or GNOME Shell runs, and `SWAYSOCK`, `NIRI_SOCKET` or `HYPRLAND_INSTANCE_SIGNATURE` only while its socket exists, so other compositors no longer have their picks refused.
- mpv: a key your script binds at load no longer goes missing now and then; the sheet is read once the bindings settle.

## [0.1.0-alpha.1] - 2026-10-27

The first public pre-release. 1.0.0 follows once it has been used for a while.

### Added

Everything below is new.

#### Providers

- xmonad: the running keymap, with each binding's name, as `XMonad.Util.NamedActions` reports it.
- sway: `bindsym` lines from the sway config, following `include` and `set $var`; the focused window from sway's tree.
- alacritty: alacritty's defaults merged with your `[[keyboard.bindings]]`.
- nvim: your mappings from a headless nvim with your config, with each map's `desc`.
- herdr: herdr's defaults for its version, your `config.toml` and plugin commands.
- tmux: the running server's key tables, with your prefix and each key's note.
- nvim inside a herdr or tmux pane is found and listed.
- Vimium: its defaults for the installed version, and your remaps from a saved backup.
- espanso: your matches for the focused app; picking one types its trigger.

#### Picker and key search

- fzf in a floating alacritty window on X11, with aligned key, description and program columns.
- Key search (X11, fzf 0.66 or newer): press a binding's keys, Super combinations included, to narrow the list; it is how the list opens.
- `ctrl-s` changes the search scope (all, keys, description, program).
- fuzzel on Wayland (sway; other compositors read only XWayland windows), dmenu on X11 without fzf or alacritty, or any dmenu-style program through `KEYBIND_FIND_PICKER`.
- The picked binding is sent to the focused window (`xdotool` on X11, `wtype` on Wayland); `--print` prints it instead.
- `keybind-find dump [<provider>]` prints the sheets as JSON; `keybind-find keys` prints the keys you press.
- Errors under a hotkey are also shown as a desktop notification.

#### Sheets

- Your own JSON sheets and executable parsers in `~/.config/keybind-find/sheets/`, matched by window class.
- Web-app sheets, matched by window title in any common browser.
- Built-in sheets for Gmail, YouTube and GitHub.

#### Ranking

- The bindings you pick most come first, from a local usage log.
- The rest alternate between programs, the focused app first, then the window manager.

#### Config

- `config.toml` rebinds keybind-find's own picker keys (run, text search, undo, key search, scope); its own keys are listed too.

[Unreleased]: https://github.com/Benjmhart/keybind-find/compare/v1.6.0...staging
[1.6.0]: https://github.com/Benjmhart/keybind-find/compare/v1.5.5...v1.6.0
[1.5.5]: https://github.com/Benjmhart/keybind-find/compare/v1.5.4...v1.5.5
[1.5.4]: https://github.com/Benjmhart/keybind-find/compare/v1.5.2...v1.5.4
[1.5.2]: https://github.com/Benjmhart/keybind-find/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/Benjmhart/keybind-find/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/Benjmhart/keybind-find/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/Benjmhart/keybind-find/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/Benjmhart/keybind-find/compare/v1.2.0...v1.4.0
[1.2.0]: https://github.com/Benjmhart/keybind-find/compare/v1.1.2...v1.2.0
[1.1.2]: https://github.com/Benjmhart/keybind-find/compare/v1.1.1...v1.1.2
[1.1.1]: https://github.com/Benjmhart/keybind-find/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/Benjmhart/keybind-find/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Benjmhart/keybind-find/compare/v0.1.0-alpha.1...v1.0.0
[0.1.0-alpha.1]: https://github.com/Benjmhart/keybind-find/releases/tag/v0.1.0-alpha.1
