//! Running a pick: give focus back to the window that had it, then press its keys (or type an espanso trigger), or,
//! for a sheet entry with `run`, start that program (its argv as written, no shell) in place of the keys. Nothing
//! else from a config is ever executed.

use crate::sheet::Entry;
use anyhow::{bail, Context as _};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// xdotool's commands (`xdotool help`, 4.2026). `xdotool key`/`type` read arguments "until a new xdotool command is
/// seen", so an argument spelled like one of these would start that command (`exec` runs a program). Keys and
/// triggers that match are refused.
const XDOTOOL_COMMANDS: &[&str] = &[
    "getactivewindow",
    "getwindowfocus",
    "getwindowname",
    "getwindowclassname",
    "getwindowpid",
    "getwindowgeometry",
    "getdisplaygeometry",
    "search",
    "selectwindow",
    "help",
    "version",
    "behave",
    "behave_screen_edge",
    "click",
    "getmouselocation",
    "key",
    "keydown",
    "keyup",
    "mousedown",
    "mousemove",
    "mousemove_relative",
    "mouseup",
    "set_window",
    "type",
    "windowactivate",
    "windowfocus",
    "windowkill",
    "windowclose",
    "windowquit",
    "windowmap",
    "windowminimize",
    "windowmove",
    "windowraise",
    "windowlower",
    "windowreparent",
    "windowsize",
    "windowstate",
    "windowunmap",
    "set_num_desktops",
    "get_num_desktops",
    "set_desktop",
    "get_desktop",
    "set_desktop_for_window",
    "get_desktop_for_window",
    "get_desktop_viewport",
    "set_desktop_viewport",
    "exec",
    "sleep",
];

/// A stuck X server or a window manager that never confirms the focus change must not hang the hotkey.
const TIMEOUT: Duration = Duration::from_secs(2);

/// The commands that run `e`, as argv lists. `window` is the X window id to re-focus first (X11 only). For a `run`
/// entry the last one is its program, which `send` starts without waiting for it.
pub fn commands(window: Option<&str>, e: &Entry, wayland: bool) -> Vec<Vec<String>> {
    let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if !e.bind.run.is_empty() {
        // Focus goes back exactly as before keys, and nothing else: a macro may check the active window itself.
        let mut cmds = Vec::new();
        if let (Some(id), false) = (window, wayland) {
            cmds.push(argv(&["xdotool", "windowactivate", "--sync", id]));
        }
        cmds.push(e.bind.run.clone());
        return cmds;
    }
    let key = e.bind.key.as_str();
    if key.trim().is_empty() {
        return Vec::new();
    }
    // espanso expands what it sees typed, so its trigger is typed (exactly as written), not pressed. `--`: a trigger
    // may start with `-`.
    let typed = e.provider == "espanso";
    if wayland {
        // sway gives focus back on its own; wtype has no window targeting.
        let mut cmd = argv(&["wtype"]);
        if typed {
            cmd.extend(argv(&["--", key]));
        } else {
            for chord in key.split_whitespace() {
                cmd.extend(wtype_chord(chord));
            }
        }
        return vec![cmd];
    }
    let mut cmds = Vec::new();
    if let Some(id) = window {
        cmds.push(argv(&["xdotool", "windowactivate", "--sync", id]));
    }
    // --clearmodifiers: a modifier still held (Ctrl from fzf's ctrl-n, Super from the hotkey) would join the chord.
    if typed {
        cmds.push(argv(&["xdotool", "type", "--clearmodifiers", "--", key]));
    } else {
        let mut cmd = argv(&["xdotool", "key", "--clearmodifiers"]);
        cmd.extend(key.split_whitespace().map(xdotool_chord));
        cmds.push(cmd);
    }
    // xdotool then presses the cleared modifiers again on X's XTEST device, where letting go of the real key never
    // releases them: Ctrl stays down and every xmonad binding stops matching until re-login. Release them there.
    // ponytail: skipped when the send fails or times out; a send killed mid-chord can still strand a key.
    cmds.push(argv(&[
        "xdotool",
        "keyup",
        "Shift_L",
        "Shift_R",
        "Control_L",
        "Control_R",
        "Alt_L",
        "Alt_R",
        "Super_L",
        "Super_R",
    ]));
    cmds
}

/// xdotool reaches keypad digits (`KP_7`) by pressing Num_Lock, which leaves NumLock toggled after every send. A
/// terminal sends the same character for either key, so press the plain digit (or period) instead.
fn xdotool_chord(chord: &str) -> String {
    let (mods, keysym) = chord.rsplit_once('+').unwrap_or(("", chord));
    let plain = match keysym {
        "KP_Decimal" => Some("period".to_string()),
        k => k
            .strip_prefix("KP_")
            .filter(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit())
            .map(str::to_string),
    };
    match (plain, mods.is_empty()) {
        (Some(p), true) => p,
        (Some(p), false) => format!("{mods}+{p}"),
        (None, _) => chord.to_string(),
    }
}

/// `super+shift+k` → `-M logo -M shift -k k -m shift -m logo`: press modifiers, tap the key, release in reverse.
fn wtype_chord(chord: &str) -> Vec<String> {
    let mut parts: Vec<&str> = chord.split('+').collect();
    let keysym = parts.pop().unwrap_or_default();
    let mut mods: Vec<&str> = parts
        .into_iter()
        .map(|m| wtype_modifier(m).unwrap_or(m))
        .collect();
    // wtype looks keysyms up case-insensitively (`-k K` sends `k`): an uppercase letter is shift + the letter.
    let lower = keysym.to_ascii_lowercase();
    let keysym = if keysym.len() == 1 && keysym.as_bytes()[0].is_ascii_uppercase() {
        if !mods.contains(&"shift") {
            mods.push("shift");
        }
        lower.as_str()
    } else {
        keysym
    };
    let mut args = Vec::new();
    for m in &mods {
        args.extend(["-M".to_string(), m.to_string()]);
    }
    args.extend(["-k".to_string(), keysym.to_string()]);
    for m in mods.iter().rev() {
        args.extend(["-m".to_string(), m.to_string()]);
    }
    args
}

/// Our modifier names (and xmonad's mod1..mod5) as wtype's ("shift", "capslock", "ctrl", "logo", "win", "alt",
/// "altgr" per `man wtype`).
fn wtype_modifier(m: &str) -> Option<&'static str> {
    Some(match m {
        "super" | "mod4" => "logo",
        "ctrl" => "ctrl",
        "alt" | "mod1" => "alt",
        "shift" => "shift",
        "mod5" => "altgr",
        _ => return None,
    })
}

/// Refuses keys that can't be sent safely: anything outside the key notation (`+`-joined `[A-Za-z0-9_]` parts), an
/// xdotool command name, or a modifier wtype doesn't have; through the `portal`, a modifier or key name it has no
/// keysym for.
fn check(e: &Entry, wayland: bool, portal: bool) -> anyhow::Result<()> {
    if let Some(program) = e.bind.run.first() {
        if program.trim().is_empty() {
            bail!("{:?} has no program to run", e.bind.desc);
        }
        return Ok(());
    }
    let key = e.bind.key.as_str();
    if key.trim().is_empty() {
        bail!("{:?} has no key to send", e.bind.desc);
    }
    if e.provider == "espanso" {
        if XDOTOOL_COMMANDS.contains(&key) {
            bail!("refusing to type {key:?}: xdotool would read it as a command");
        }
        return Ok(());
    }
    for chord in key.split_whitespace() {
        let parts: Vec<&str> = chord.split('+').collect();
        let valid = parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        if !valid || XDOTOOL_COMMANDS.contains(&chord) {
            bail!("refusing to send {key:?}: {chord:?} is not a key in keybind-find's notation");
        }
        let mods = &parts[..parts.len() - 1];
        if portal {
            if let Some(m) = mods.iter().find(|m| crate::portal::modifier(m).is_none()) {
                bail!("refusing to send {key:?}: the portal has no modifier {m:?}");
            }
        } else if wayland {
            if let Some(m) = mods.iter().find(|m| wtype_modifier(m).is_none()) {
                bail!("refusing to send {key:?}: wtype has no modifier {m:?}");
            }
        } else if let Some(m) = mods
            .iter()
            .find(|m| !["super", "ctrl", "alt", "shift"].contains(m))
        {
            // xdotool silently drops a modifier it has no key for (`mod3`), so a different binding would fire.
            bail!("refusing to send {key:?}: xdotool can't press modifier {m:?}");
        }
    }
    if portal {
        crate::portal::events(e)?;
    }
    Ok(())
}

/// Runs `e`'s commands in order, or, with `dry_run`, prints them (one argv per line) and runs nothing.
pub fn send(window: Option<&str>, e: &Entry, dry_run: bool) -> anyhow::Result<()> {
    let wayland = is_wayland(std::env::var_os("WAYLAND_DISPLAY").as_deref());
    send_with(
        window,
        e,
        dry_run,
        wayland,
        crate::context::window().wm.as_deref(),
        &mut std::io::stdout().lock(),
        &run_all,
        &crate::portal::send,
    )
}

fn is_wayland(wayland_display: Option<&std::ffi::OsStr>) -> bool {
    wayland_display.is_some_and(|v| !v.is_empty())
}

/// `send` with the session (`kde`, `gnome`, … from `context::detect`), the runner and the portal sender as parameters.
#[allow(clippy::too_many_arguments)]
fn send_with(
    window: Option<&str>,
    e: &Entry,
    dry_run: bool,
    wayland: bool,
    session: Option<&str>,
    out: &mut dyn Write,
    run: &dyn Fn(&[Vec<String>]) -> anyhow::Result<()>,
    send_portal: &dyn Fn(&Entry) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    // KWin and Mutter don't implement the virtual-keyboard protocol wtype needs: keys go through their RemoteDesktop
    // portal instead. A `run` entry's key is only shown, so no session for it.
    let portal =
        !dry_run && wayland && matches!(session, Some("kde" | "gnome")) && e.bind.run.is_empty();
    // niri's virtual keyboard hands a key straight to the focused window (smithay's virtual_keyboard_handle.rs), never
    // to niri's bind matching (src/input/mod.rs `find_configured_bind` at v26.04): its own binds can't be sent.
    if !dry_run && wayland && session == Some("niri") && e.provider == "niri" {
        bail!(
            "can't send niri's own keys with wtype (they reach the window, not niri): press {} yourself",
            e.bind.key
        );
    }
    // Hyprland matches a bind against the keysym its own layout gives the keycode (src/keybinds/Manager.cpp:207-208 at
    // v0.57.0) unless `input:resolve_binds_by_sym` is on (off by default, src/config/values/ConfigValues.cpp:362).
    // wtype puts the chord's key on keycode 1, Escape in a real layout, so Hyprland would run mods+Escape's bind.
    if !dry_run
        && wayland
        && session == Some("hyprland")
        && e.provider == "hyprland"
        && !binds_by_sym(crate::context::run(
            "hyprctl",
            &["-j", "getoption", "input:resolve_binds_by_sym"],
        ))
    {
        bail!(
            "can't send Hyprland's own keys with wtype unless input:resolve_binds_by_sym is on (Hyprland would read another key): press {} yourself",
            e.bind.key
        );
    }
    // Any other key pressed with wtype lands on the same keycode 1 (wtype puts the n-th keysym of a call on evdev code
    // n), so with the option off a Hyprland bind on the chord's modifiers + Escape would run instead of the key.
    if !dry_run
        && wayland
        && session == Some("hyprland")
        && !matches!(e.provider.as_str(), "hyprland" | "espanso")
        && e.bind.run.is_empty()
        && !binds_by_sym(crate::context::run(
            "hyprctl",
            &["-j", "getoption", "input:resolve_binds_by_sym"],
        ))
    {
        if let Some(chord) = escape_clash(
            &e.bind.key,
            crate::context::run("hyprctl", &["-j", "binds"]),
        ) {
            bail!(
                "can't send {chord}: wtype's key reaches Hyprland as Escape and Hyprland has a bind on {}+Escape (unless input:resolve_binds_by_sym is on): press {} yourself",
                chord.rsplit_once('+').map_or("", |(m, _)| m),
                e.bind.key
            );
        }
    }
    check(e, wayland, portal)?;
    if portal {
        // An espanso trigger is typed, not pressed. A portal failure still names the keys.
        let verb = if e.provider == "espanso" {
            "type"
        } else {
            "press"
        };
        return send_portal(e)
            .map_err(|err| anyhow::anyhow!("{err:#}: {verb} {} yourself", e.bind.key));
    }
    let cmds = commands(window, e, wayland);
    if dry_run {
        // A closed pipe (`--print | head`) is not an error.
        return match out.write_all(render(&cmds).as_bytes()) {
            Err(err) if err.kind() != std::io::ErrorKind::BrokenPipe => Err(err.into()),
            _ => Ok(()),
        };
    }
    if e.bind.run.is_empty() {
        return run(&cmds);
    }
    // A macro may run long (a dialog, a password prompt), so it's started and left to itself.
    let (program, focus) = cmds.split_last().expect("a run entry has its program");
    run(focus)?;
    spawn(program)
}

/// Whether `hyprctl -j getoption input:resolve_binds_by_sym` says it is on: `"bool": true` from 0.56 (src/ipc/s1/
/// Commands.cpp:1774 at v0.57.0), `"int": 1` before. No answer is off.
fn binds_by_sym(reply: anyhow::Result<String>) -> bool {
    let v: serde_json::Value = reply
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();
    v["bool"] == true || v["int"].as_i64().is_some_and(|i| i != 0)
}

/// The first chord of `key` that Hyprland, matching by keycode, would read as a bind of its own on the same modifiers +
/// Escape (`binds`: `hyprctl -j binds`). wtype gives a call's first keysym evdev code 1, Escape in every layout, and
/// each new keysym the next code. ponytail: only code 1 is checked; a sequence's later keys land on the layout's digit
/// row (codes 2-11) and the active submap isn't read: read the layout if that bites.
fn escape_clash(key: &str, binds: anyhow::Result<String>) -> Option<String> {
    // X's masks, as Hyprland's `modmask`; lock states (caps 2, num 16, Mod3 32) left out on both sides.
    let bit = |m: &str| match m {
        "shift" => 1,
        "ctrl" => 4,
        "alt" | "mod1" => 8,
        "super" | "mod4" => 64,
        "mod5" => 128,
        _ => 0,
    };
    let binds: serde_json::Value = serde_json::from_str(&binds.ok()?).ok()?;
    let escapes: Vec<u64> = binds
        .as_array()?
        .iter()
        .filter(|b| {
            b["key"]
                .as_str()
                .is_some_and(|k| k.eq_ignore_ascii_case("escape"))
                // `code:9` (X keycode 9 is evdev 1; Hyprland matches either, src/keybinds/Key.cpp:105).
                || b["keycode"] == 9
        })
        .filter(|b| b["mouse"] != true)
        .filter_map(|b| b["modmask"].as_u64())
        .map(|m| m & !(2 | 16 | 32))
        .collect();
    let mut first = None;
    key.split_whitespace().find_map(|chord| {
        let (mods, keysym) = chord.rsplit_once('+').unwrap_or(("", chord));
        // wtype reads keysym names case-insensitively; an uppercase letter is sent with shift.
        let upper = keysym.len() == 1 && keysym.as_bytes()[0].is_ascii_uppercase();
        let keysym = keysym.to_ascii_lowercase();
        if *first.get_or_insert_with(|| keysym.clone()) != keysym {
            return None;
        }
        let mask = mods
            .split('+')
            .map(bit)
            .fold(if upper { 1 } else { 0 }, |a, b| a | b);
        escapes.contains(&mask).then(|| chord.to_string())
    })
}

/// Starts `argv` detached from our stdio and doesn't wait for it.
fn spawn(argv: &[String]) -> anyhow::Result<()> {
    let (program, args) = argv.split_first().context("nothing to run")?;
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("running {program}"))?;
    Ok(())
}

/// One argv per line; arguments that a shell would split or interpret are single-quoted, so the line reads (and pastes)
/// as exactly those arguments.
fn render(cmds: &[Vec<String>]) -> String {
    let quote = |a: &String| {
        let plain = !a.is_empty()
            && a.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_+-:.,/=@%".contains(c));
        if plain {
            a.clone()
        } else {
            format!("'{}'", a.replace('\'', r"'\''"))
        }
    };
    cmds.iter()
        .map(|c| c.iter().map(quote).collect::<Vec<_>>().join(" ") + "\n")
        .collect()
}

/// Runs each argv in order and stops at the first one that can't start, exits non-zero or runs past `TIMEOUT`.
fn run_all(cmds: &[Vec<String>]) -> anyhow::Result<()> {
    for cmd in cmds {
        run_one(cmd, TIMEOUT)?;
    }
    Ok(())
}

fn run_one(cmd: &[String], timeout: Duration) -> anyhow::Result<()> {
    let Some((program, args)) = cmd.split_first() else {
        return Ok(());
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {program} (is it installed?)"))?;
    let deadline = Instant::now() + timeout;
    // ponytail: polls every 10 ms; stderr is read after exit, fine for the few bytes these tools print.
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!(
                "{} did not finish within {}s",
                cmd.join(" "),
                timeout.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = child.wait_with_output()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    // xdotool skips a key name it doesn't know, still sends the modifiers, and exits 0.
    if status.success() && stderr.contains("No such key name") {
        let stderr = stderr.split_whitespace().collect::<Vec<_>>().join(" ");
        bail!("{} sent no key: {stderr}", cmd.join(" "));
    }
    if !status.success() {
        let stderr = stderr.split_whitespace().collect::<Vec<_>>().join(" ");
        if args.first().map(String::as_str) == Some("windowactivate") {
            bail!("the window to send keys to is gone or can't be focused: {stderr}");
        }
        bail!("{} failed ({status}): {stderr}", cmd.join(" "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Bind;
    use std::cell::RefCell;

    fn entry(provider: &str, key: &str) -> Entry {
        Entry {
            provider: provider.into(),
            category: "c".into(),
            bind: Bind {
                key: key.into(),
                desc: "d".into(),
                action: String::new(),
                when: Default::default(),
                run: Vec::new(),
            },
        }
    }

    fn release() -> Vec<String> {
        v(&[
            "xdotool",
            "keyup",
            "Shift_L",
            "Shift_R",
            "Control_L",
            "Control_R",
            "Alt_L",
            "Alt_R",
            "Super_L",
            "Super_R",
        ])
    }

    fn v(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn x11_chords_and_sequences() {
        assert_eq!(
            commands(Some("123"), &entry("xmonad", "super+b"), false),
            [
                v(&["xdotool", "windowactivate", "--sync", "123"]),
                v(&["xdotool", "key", "--clearmodifiers", "super+b"]),
                release(),
            ]
        );
        assert_eq!(
            commands(Some("123"), &entry("herdr", "ctrl+b c"), false)[1],
            v(&["xdotool", "key", "--clearmodifiers", "ctrl+b", "c"])
        );
        assert_eq!(
            commands(None, &entry("xmonad", "Print"), false),
            [
                v(&["xdotool", "key", "--clearmodifiers", "Print"]),
                release()
            ]
        );
        assert_eq!(
            commands(None, &entry("nvim", "space  f f "), false)[..1],
            [v(&[
                "xdotool",
                "key",
                "--clearmodifiers",
                "space",
                "f",
                "f"
            ])]
        );
    }

    #[test]
    fn espanso_is_typed_verbatim() {
        assert_eq!(
            commands(Some("123"), &entry("espanso", ":date"), false)[1],
            v(&["xdotool", "type", "--clearmodifiers", "--", ":date"])
        );
        assert_eq!(
            commands(None, &entry("espanso", "-x"), true),
            [v(&["wtype", "--", "-x"])]
        );
        assert_eq!(
            commands(None, &entry("espanso", "btw "), false)[0][4],
            "btw "
        );
    }

    #[test]
    fn wayland_uses_wtype() {
        assert_eq!(
            commands(Some("123"), &entry("sway", "super+shift+k"), true),
            [v(&[
                "wtype", "-M", "logo", "-M", "shift", "-k", "k", "-m", "shift", "-m", "logo"
            ])]
        );
        assert_eq!(
            commands(None, &entry("herdr", "ctrl+b c"), true),
            [v(&[
                "wtype", "-M", "ctrl", "-k", "b", "-m", "ctrl", "-k", "c"
            ])]
        );
        assert_eq!(
            commands(None, &entry("xmonad", "mod1+mod5+x"), true),
            [v(&[
                "wtype", "-M", "alt", "-M", "altgr", "-k", "x", "-m", "altgr", "-m", "alt"
            ])]
        );
    }

    #[test]
    fn metacharacters_stay_verbatim() {
        let nasty = "a;rm -rf ~ $(x) 'q' \"d\"";
        let typed = commands(None, &entry("espanso", nasty), false);
        assert_eq!(typed[0].iter().filter(|a| *a == nasty).count(), 1);
        let pressed = commands(None, &entry("x", "a;b $(x)"), false);
        assert_eq!(pressed[0][3..], v(&["a;b", "$(x)"]));
    }

    #[test]
    fn unsafe_keys_are_refused() {
        // xdotool would start a new command at `exec`/`windowkill`.
        for key in [
            "a exec touch x",
            "windowkill",
            "a;b",
            "$(x)",
            "-w x",
            "--window 1",
            "ctrl+",
            "+",
            "ctrl++a",
            "ö",
        ] {
            assert!(check(&entry("nvim", key), false, false).is_err(), "{key}");
        }
        assert!(check(&entry("espanso", "exec"), false, false).is_err());
        assert!(check(&entry("espanso", "exec this"), false, false).is_ok());
        for key in [
            "super+shift+Return",
            "ctrl+b c",
            "space f f",
            "XF86AudioRaiseVolume",
            "KP_7",
        ] {
            assert!(check(&entry("x", key), false, false).is_ok(), "{key}");
        }
        // xdotool silently drops mod2..mod5; wtype has no mod3.
        assert!(check(&entry("x", "mod3+a"), false, false).is_err());
        assert!(check(&entry("x", "mod5+a"), false, false).is_err());
        assert!(check(&entry("x", "mod3+a"), true, false).is_err());
        assert!(check(&entry("x", "mod5+a"), true, false).is_ok());
    }

    #[test]
    fn the_portal_path_checks_its_modifiers_and_keysyms() {
        let portal = |key: &str| check(&entry("x", key), true, true).map_err(|e| e.to_string());
        for key in [
            "super+mod4+ctrl+alt+mod1+shift+mod5+a",
            "ctrl+b c",
            "K",
            "KP_7",
            "ISO_Left_Tab",
            "XF86AudioRaiseVolume",
            "super+return",
        ] {
            assert_eq!(portal(key), Ok(()), "{key}");
        }
        for (key, why) in [
            ("mod3+a", "the portal has no modifier \"mod3\""),
            ("mod2+a", "the portal has no modifier \"mod2\""),
            ("ctrl+Foo", "no keysym \"Foo\""),
            ("a Kk", "no keysym \"Kk\""),
            ("ctrl+shift", "\"ctrl+shift\" is a modifier alone"),
        ] {
            assert_eq!(
                portal(key),
                Err(format!("refusing to send {key:?}: {why}")),
                "{key}"
            );
        }
        // The notation and xdotool-command checks stay; espanso triggers type any character.
        assert!(check(&entry("x", "a exec x"), true, true).is_err());
        assert!(check(&entry("x", "ctrl+"), true, true).is_err());
        assert!(check(&entry("espanso", "exec"), true, true).is_err());
        assert!(check(&entry("espanso", "dé ж'"), true, true).is_ok());
    }

    #[test]
    fn keypad_digits_and_uppercase() {
        assert_eq!(
            commands(None, &entry("nvim", "KP_7 ctrl+KP_Decimal KP_Add"), false)[0][3..],
            v(&["7", "ctrl+period", "KP_Add"])
        );
        assert_eq!(
            commands(None, &entry("nvim", "K"), true),
            [v(&["wtype", "-M", "shift", "-k", "k", "-m", "shift"])]
        );
        assert_eq!(
            commands(None, &entry("nvim", "shift+K"), true),
            [v(&["wtype", "-M", "shift", "-k", "k", "-m", "shift"])]
        );
        // xdotool adds the shift for `K` itself.
        assert_eq!(commands(None, &entry("nvim", "K"), false)[0][3], "K");
    }

    #[test]
    fn unknown_key_names_are_errors() {
        let e = format!(
            "{:#}",
            run_one(
                &v(&[
                    "sh",
                    "-c",
                    "echo \"(symbol) No such key name 'ö'. Ignoring it.\" >&2"
                ]),
                TIMEOUT
            )
            .unwrap_err()
        );
        assert!(e.contains("sent no key"), "{e}");
    }

    #[test]
    fn empty_key_sends_nothing() {
        assert!(commands(Some("1"), &entry("x", "  "), false).is_empty());
        assert!(send(None, &entry("x", ""), true).is_err());
    }

    fn never_run(_: &[Vec<String>]) -> anyhow::Result<()> {
        panic!("a dry run must not run anything")
    }

    fn no_portal(_: &Entry) -> anyhow::Result<()> {
        panic!("only a real send under KDE or GNOME on Wayland opens a portal session")
    }

    fn macro_entry(key: &str, run: &[&str]) -> Entry {
        let mut e = entry("sheets", key);
        e.bind.run = v(run);
        e
    }

    #[test]
    fn run_entries_refocus_then_start_the_program() {
        let m = macro_entry("", &["/home/me/.config/macros/x11/login", "--fast"]);
        // X11: focus back exactly as for keys, then the argv as written; nothing else (no keyup: no keys pressed).
        assert_eq!(
            commands(Some("123"), &m, false),
            [
                v(&["xdotool", "windowactivate", "--sync", "123"]),
                v(&["/home/me/.config/macros/x11/login", "--fast"]),
            ]
        );
        assert_eq!(
            commands(None, &m, false),
            [v(&["/home/me/.config/macros/x11/login", "--fast"])]
        );
        // Wayland: the compositor gives focus back on its own.
        assert_eq!(
            commands(Some("123"), &m, true),
            [v(&["/home/me/.config/macros/x11/login", "--fast"])]
        );
        // `run` wins over a key: the key is only shown.
        assert_eq!(
            commands(None, &macro_entry("super+l", &["login"]), true).len(),
            1
        );
        // --print renders it like the xdotool lines.
        let mut out = Vec::new();
        send_with(
            Some("123"),
            &m,
            true,
            false,
            None,
            &mut out,
            &never_run,
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "xdotool windowactivate --sync 123\n/home/me/.config/macros/x11/login --fast\n"
        );
        // Under KDE or GNOME on Wayland `--print` prints a `run` entry too.
        let mut out = Vec::new();
        send_with(
            None,
            &m,
            true,
            true,
            Some("kde"),
            &mut out,
            &never_run,
            &no_portal,
        )
        .unwrap();
        // A real send runs the focus command through the runner and starts the program without waiting for it.
        let ran = RefCell::new(Vec::new());
        let record = |cmds: &[Vec<String>]| {
            ran.borrow_mut().extend_from_slice(cmds);
            Ok(())
        };
        let slow = macro_entry("", &["sh", "-c", "sleep 5"]);
        let started = Instant::now();
        send_with(
            Some("123"),
            &slow,
            false,
            false,
            None,
            &mut Vec::new(),
            &record,
            &no_portal,
        )
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(
            ran.borrow().as_slice(),
            [v(&["xdotool", "windowactivate", "--sync", "123"])]
        );
        // A program that can't start is an error naming it; an empty one is refused before anything runs.
        let missing = macro_entry("", &["/nonexistent-kbf/macro"]);
        let err = send_with(
            None,
            &missing,
            false,
            false,
            None,
            &mut Vec::new(),
            &record,
            &no_portal,
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("running /nonexistent-kbf/macro"),
            "{err:#}"
        );
        let err = send_with(
            None,
            &macro_entry("", &[" "]),
            false,
            false,
            None,
            &mut Vec::new(),
            &never_run,
            &no_portal,
        )
        .unwrap_err();
        assert!(err.to_string().contains("no program to run"), "{err}");
    }

    #[test]
    fn dry_run_prints_and_runs_nothing() {
        let mut out = Vec::new();
        send_with(
            Some("123"),
            &entry("espanso", ":date"),
            true,
            false,
            None,
            &mut out,
            &never_run,
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "xdotool windowactivate --sync 123\nxdotool type --clearmodifiers -- :date\n\
             xdotool keyup Shift_L Shift_R Control_L Control_R Alt_L Alt_R Super_L Super_R\n"
        );
        let mut out = Vec::new();
        send_with(
            Some("123"),
            &entry("x", "super+b"),
            true,
            true,
            None,
            &mut out,
            &never_run,
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "wtype -M logo -k b -m logo\n"
        );
        // Arguments a shell would split are quoted.
        assert_eq!(
            render(&[v(&["xdotool", "type", "--", "it's a b"])]),
            "xdotool type -- 'it'\\''s a b'\n"
        );
    }

    struct Broken(std::io::ErrorKind);
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn dry_run_into_a_closed_pipe() {
        let e = entry("x", "a");
        let mut closed = Broken(std::io::ErrorKind::BrokenPipe);
        assert!(send_with(
            None,
            &e,
            true,
            false,
            None,
            &mut closed,
            &never_run,
            &no_portal
        )
        .is_ok());
        let mut full = Broken(std::io::ErrorKind::StorageFull);
        assert!(send_with(None, &e, true, false, None, &mut full, &never_run, &no_portal).is_err());
    }

    #[test]
    fn a_real_send_runs_the_commands() {
        let ran = RefCell::new(Vec::new());
        let record = |c: &[Vec<String>]| {
            ran.borrow_mut().extend_from_slice(c);
            Ok(())
        };
        send_with(
            Some("9"),
            &entry("x", "super+b"),
            false,
            false,
            None,
            &mut Vec::new(),
            &record,
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            *ran.borrow(),
            commands(Some("9"), &entry("x", "super+b"), false)
        );
        // A refused key never reaches the runner.
        assert!(send_with(
            None,
            &entry("x", "a exec x"),
            false,
            false,
            None,
            &mut Vec::new(),
            &never_run,
            &no_portal
        )
        .is_err());
    }

    #[test]
    fn kde_and_gnome_on_wayland_send_through_the_portal() {
        for session in ["kde", "gnome"] {
            // The portal sends the keys, and the pick is done.
            let opened = RefCell::new(Vec::new());
            send_with(
                None,
                &entry("x", "super+b"),
                false,
                true,
                Some(session),
                &mut Vec::new(),
                &never_run,
                &|e| {
                    opened.borrow_mut().push(e.bind.key.clone());
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(*opened.borrow(), ["super+b"], "{session}");
            // A portal failure is one line that still names the keys.
            let err = send_with(
                None,
                &entry("x", "super+b"),
                false,
                true,
                Some(session),
                &mut Vec::new(),
                &never_run,
                &|_| Err(anyhow::anyhow!("no answer").context("portal NotifyKeyboardKeysym")),
            )
            .unwrap_err();
            assert_eq!(
                format!("{err:#}"),
                "portal NotifyKeyboardKeysym: no answer: press super+b yourself"
            );
            let err = send_with(
                None,
                &entry("x", "super+b"),
                false,
                true,
                Some(session),
                &mut Vec::new(),
                &never_run,
                &|_| Err(anyhow::anyhow!("the desktop refused keyboard control")),
            )
            .unwrap_err();
            assert_eq!(
                format!("{err:#}"),
                "the desktop refused keyboard control: press super+b yourself"
            );
            // `--print` still prints, and opens no session.
            let mut out = Vec::new();
            send_with(
                None,
                &entry("x", "super+b"),
                true,
                true,
                Some(session),
                &mut out,
                &never_run,
                &no_portal,
            )
            .unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                "wtype -M logo -k b -m logo\n"
            );
            // A `run` entry with a key starts its program (no focus command on Wayland), with no session.
            let marker =
                crate::test_tmp().join(format!("kbf-run-{}-{session}", std::process::id()));
            let _ = std::fs::remove_file(&marker);
            let ran = RefCell::new(Vec::new());
            send_with(
                None,
                &macro_entry("super+l", &["touch", marker.to_str().unwrap()]),
                false,
                true,
                Some(session),
                &mut Vec::new(),
                &|c| {
                    ran.borrow_mut().extend_from_slice(c);
                    Ok(())
                },
                &no_portal,
            )
            .unwrap();
            assert!(ran.borrow().is_empty(), "{session}");
            let started = Instant::now();
            while !marker.exists() && started.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(marker.exists(), "{session}: the program didn't run");
            // Keys the portal can't send are refused before it is asked.
            for (key, why) in [
                ("mod3+x", "the portal has no modifier \"mod3\""),
                ("ctrl+Foo", "no keysym \"Foo\""),
                (
                    "a exec x",
                    "\"exec\" is not a key in keybind-find's notation",
                ),
            ] {
                let err = send_with(
                    None,
                    &entry("x", key),
                    false,
                    true,
                    Some(session),
                    &mut Vec::new(),
                    &never_run,
                    &no_portal,
                )
                .unwrap_err();
                assert_eq!(err.to_string(), format!("refusing to send {key:?}: {why}"));
            }
        }
        // An espanso trigger is typed through the portal; a failure says to type it.
        let typed = RefCell::new(Vec::new());
        send_with(
            None,
            &entry("espanso", ":date"),
            false,
            true,
            Some("kde"),
            &mut Vec::new(),
            &never_run,
            &|e| {
                typed.borrow_mut().push(e.bind.key.clone());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(*typed.borrow(), [":date"]);
        let err = send_with(
            None,
            &entry("espanso", ":date"),
            false,
            true,
            Some("kde"),
            &mut Vec::new(),
            &never_run,
            &|_| Err(anyhow::anyhow!("the desktop refused keyboard control")),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "the desktop refused keyboard control: type :date yourself"
        );
        // KDE and GNOME on X11, and every other session, send as before, with no portal.
        for (session, wayland) in [
            (Some("kde"), false),
            (Some("gnome"), false),
            (Some("sway"), true),
            (Some("hyprland"), true),
            (Some("niri"), true),
            (None, true),
            (None, false),
        ] {
            let ran = RefCell::new(0);
            send_with(
                Some("9"),
                &entry("x", "super+b"),
                false,
                wayland,
                session,
                &mut Vec::new(),
                &|_| {
                    *ran.borrow_mut() += 1;
                    Ok(())
                },
                &no_portal,
            )
            .unwrap();
            assert_eq!(*ran.borrow(), 1, "{session:?}");
        }
    }

    #[test]
    fn hyprland_escape_clash() {
        let binds = |j: &str| Ok(j.to_string());
        let hypr = r#"[{"key": "Escape", "modmask": 64, "mouse": false},
            {"key": "escape", "modmask": 13, "mouse": false},
            {"key": "Escape", "modmask": 4, "mouse": true},
            {"key": "Return", "modmask": 0, "mouse": false},
            {"key": "", "keycode": 9, "modmask": 72, "mouse": false}]"#;
        assert_eq!(
            escape_clash("super+t", binds(hypr)).as_deref(),
            Some("super+t")
        );
        // ctrl+alt+shift (13), with a lock bit on Hyprland's side ignored.
        assert_eq!(
            escape_clash("ctrl+alt+T", binds(&hypr.replace("13", "31"))).as_deref(),
            Some("ctrl+alt+T")
        );
        // A mouse bind, other modifiers, no modifiers.
        assert_eq!(escape_clash("ctrl+t", binds(hypr)), None);
        assert_eq!(escape_clash("alt+t", binds(hypr)), None);
        assert_eq!(escape_clash("t", binds(hypr)), None);
        // A `code:9` bind.
        assert_eq!(
            escape_clash("super+alt+t", binds(hypr)).as_deref(),
            Some("super+alt+t")
        );
        // A later chord: the same keysym is on code 1 again; another keysym isn't.
        assert_eq!(
            escape_clash("ctrl+x super+x", binds(hypr)).as_deref(),
            Some("super+x")
        );
        assert_eq!(escape_clash("ctrl+x super+s", binds(hypr)), None);
        // No answer from hyprctl: nothing known to clash.
        assert_eq!(
            escape_clash("super+t", Err(anyhow::anyhow!("no hyprctl"))),
            None
        );
    }

    #[test]
    fn hyprland_binds_by_sym() {
        let on = |r: &str| binds_by_sym(Ok(r.to_string()));
        assert!(on(
            r#"{"option": "input:resolve_binds_by_sym", "bool": true, "set": true }"#
        ));
        assert!(on(
            r#"{"option": "input:resolve_binds_by_sym", "int": 1, "set": true}"#
        ));
        assert!(!on(
            r#"{"option": "input:resolve_binds_by_sym", "bool": false, "set": false }"#
        ));
        assert!(!on(
            r#"{"option": "input:resolve_binds_by_sym", "int": 0, "set": false}"#
        ));
        assert!(!on("no such option"));
        assert!(!binds_by_sym(Err(anyhow::anyhow!("hyprctl: not found"))));
    }

    #[test]
    fn niri_refuses_its_own_keys_only() {
        let err = send_with(
            None,
            &entry("niri", "super+t"),
            false,
            true,
            Some("niri"),
            &mut Vec::new(),
            &never_run,
            &no_portal,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "can't send niri's own keys with wtype (they reach the window, not niri): press super+t yourself"
        );
        // An app's key is sent with wtype, as under sway.
        let ran = RefCell::new(Vec::new());
        send_with(
            None,
            &entry("foot", "ctrl+shift+c"),
            false,
            true,
            Some("niri"),
            &mut Vec::new(),
            &|c| {
                ran.borrow_mut().extend_from_slice(c);
                Ok(())
            },
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            *ran.borrow(),
            commands(None, &entry("foot", "ctrl+shift+c"), true)
        );
        assert_eq!(ran.borrow()[0][0], "wtype");
        // A niri bind is refused only under niri on Wayland: under sway (a leftover sheet) it is sent with wtype, and an
        // X11 niri session (not one niri runs) sends it as any X11 key.
        for (session, wayland) in [("sway", true), ("niri", false)] {
            let ran = RefCell::new(0);
            send_with(
                Some("9"),
                &entry("niri", "super+t"),
                false,
                wayland,
                Some(session),
                &mut Vec::new(),
                &|_| {
                    *ran.borrow_mut() += 1;
                    Ok(())
                },
                &no_portal,
            )
            .unwrap();
            assert_eq!(*ran.borrow(), 1, "{session}");
        }
        // `--print` prints a niri bind.
        let mut out = Vec::new();
        send_with(
            None,
            &entry("niri", "super+t"),
            true,
            true,
            Some("niri"),
            &mut out,
            &never_run,
            &no_portal,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "wtype -M logo -k t -m logo\n"
        );
    }

    #[test]
    fn wayland_detection() {
        assert!(!is_wayland(None));
        assert!(!is_wayland(Some("".as_ref())));
        assert!(is_wayland(Some("wayland-1".as_ref())));
    }

    #[test]
    fn failures_name_the_tool() {
        let e = format!(
            "{:#}",
            run_all(&[v(&["/nonexistent/xdotool", "key", "x"])]).unwrap_err()
        );
        assert!(e.contains("xdotool"), "{e}");
        let e = format!(
            "{:#}",
            run_all(&[v(&["sh", "-c", "echo bad window >&2; exit 1"])]).unwrap_err()
        );
        assert!(e.contains("bad window") && e.contains("sh -c"), "{e}");
        // Stops at the first failure.
        let marker = crate::test_tmp().join(format!("kbf-run-{}-stop", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let touch = v(&["touch", marker.to_str().unwrap()]);
        assert!(run_all(&[v(&["false"]), touch]).is_err());
        assert!(!marker.exists());
        assert!(run_all(&[]).is_ok());
    }

    #[test]
    fn a_hung_command_times_out() {
        let started = Instant::now();
        let e = format!(
            "{:#}",
            run_one(&v(&["sleep", "5"]), Duration::from_millis(200)).unwrap_err()
        );
        assert!(e.contains("did not finish"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(2));
        // A failed refocus says what it means.
        let e = format!(
            "{:#}",
            run_one(&v(&["sh", "windowactivate"]), TIMEOUT).unwrap_err()
        );
        assert!(e.contains("window to send keys to is gone"), "{e}");
    }
}
