//! herbstluftwm: the running window manager's keybinds, as `herbstclient list_keybinds` prints them. The autostart is
//! never read: it is a script, and only herbstluftwm knows what it bound.
//!
//! At v0.9.6, `KeyManager::listKeybindsCommand` prints one line per bind: the key combination (`KeyCombo::str()`), a
//! TAB, then the command's arguments joined by TABs, unescaped (`src/keymanager.cpp:77-86`). `KeyCombo::str()` writes
//! an optional `Release` prefix, the modifier names (`Mod1`…`Mod5`, `Shift`, `Control`; `Alt`, `Super` and `Ctrl`
//! are only taken on input) and the key's `XKeysymToString` name, each followed by `+` (`src/keycombo.cpp:17-28,
//! 96-120,215-229`, `src/keycombo.h:25-26,73`); `-` is taken on input too. One key per bind: v0.9.6 has no key chains.

use crate::context::{run_for, Context};
use crate::sheet::{chord, Bind, Sheet};
use anyhow::anyhow;
use std::process::Command;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

pub fn sheet(_ctx: &Context) -> anyhow::Result<Sheet> {
    let (sheet, left) = read(command())?;
    let notes = left.notes();
    if !notes.is_empty() {
        eprintln!("keybind-find: herbstluftwm: {notes}");
    }
    Ok(sheet)
}

fn command() -> Command {
    let mut cmd = Command::new("herbstclient");
    cmd.arg("list_keybinds");
    cmd
}

fn read(cmd: Command) -> anyhow::Result<(Sheet, LeftOut)> {
    let out = run_for(cmd, TIMEOUT).map_err(explain)?;
    parse(&out)
}

/// One line naming why herbstluftwm couldn't be asked and what fixes it. herbstclient prints `Error: Cannot open
/// display.` and `Error: herbstluftwm is not running.` (`ipc-client/main.c:352,358` at v0.9.6).
fn explain(e: anyhow::Error) -> anyhow::Error {
    let io = e.root_cause().downcast_ref::<std::io::Error>();
    if io.is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) {
        return anyhow!(
            "herbstclient is not installed: install herbstluftwm (it ships herbstclient) to list herbstluftwm's keys"
        );
    }
    let text = format!("{e:#}");
    if text.contains("herbstluftwm is not running") {
        anyhow!("herbstluftwm is not running on this display (DISPLAY): start keybind-find inside the herbstluftwm session")
    } else if text.contains("Cannot open display") {
        anyhow!("herbstclient can't open the X display: herbstluftwm runs on X11, set DISPLAY to its display")
    } else if text.contains("did not answer") {
        anyhow!("herbstluftwm did not answer within 2 s: it is busy or hung, or the autostart runs keybind-find and waits for it; start it in the background (`&`)")
    } else {
        e.context("asking herbstluftwm (herbstclient list_keybinds)")
    }
}

/// Binds left out, by reason.
#[derive(Debug, Default, PartialEq)]
struct LeftOut {
    /// Mod2, Mod3, Mod5 or Lock: keybind-find can't send them (FR-019).
    unsendable: usize,
    /// A modifier or key name keybind-find doesn't know.
    unknown: usize,
}

impl LeftOut {
    /// The stderr note, empty when nothing was left out.
    fn notes(&self) -> String {
        let parts: Vec<String> = [
            (self.unsendable, "with a Mod2, Mod3, Mod5 or Lock modifier"),
            (
                self.unknown,
                "with a modifier or key name keybind-find doesn't know",
            ),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, why)| format!("{n} {why}"))
        .collect();
        if parts.is_empty() {
            String::new()
        } else {
            format!("leaving out keybinds: {}", parts.join(", "))
        }
    }
}

/// The sheet from `list_keybinds`' output, and what was left out. An empty reply is an empty sheet; output where no
/// line has a key combination is an error.
fn parse(out: &str) -> anyhow::Result<(Sheet, LeftOut)> {
    let mut sheet = Sheet {
        title: "herbstluftwm".into(),
        provider: "herbstluftwm".into(),
        binds: Default::default(),
    };
    let mut left = LeftOut::default();
    let mut lines = 0;
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        lines += 1;
        let (combo, cmd) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let key = match translate(combo) {
            Ok(key) => key,
            Err(Why::Unsendable) => {
                left.unsendable += 1;
                continue;
            }
            Err(Why::Unknown) => {
                left.unknown += 1;
                continue;
            }
        };
        // ponytail: TAB-joined arguments shown space-joined; an argument with a space or TAB reads as two. A
        // description, not a replay.
        let cmd = cmd.split_whitespace().collect::<Vec<_>>().join(" ");
        sheet
            .binds
            .entry("herbstluftwm".into())
            .or_default()
            .push(Bind {
                key,
                desc: cmd.clone(),
                action: cmd,
                when: Default::default(),
                run: Vec::new(),
            });
    }
    if lines > 0 && left.unknown == lines {
        let first = out
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        anyhow::bail!(
            "unexpected output from herbstclient list_keybinds (no line starts with a key combination): {} (please report it)",
            first.chars().take(200).collect::<String>()
        );
    }
    Ok((sheet, left))
}

#[derive(Debug, PartialEq)]
enum Why {
    Unsendable,
    Unknown,
}

/// A key combination (`Mod4+Shift+Return`, `Mod1-x`, `Release+Mod4+p`) in the key notation. A `Release` bind runs
/// when the key is let go with the modifiers still held (`src/xkeygrabber.cpp:46-69`), which a sent chord does too,
/// so it is listed as the chord.
// ponytail: herbstluftwm matches the keysym in column 0 of the keymap (`xkeygrabber.cpp:48`), so a bind on an
// upper-case or shifted keysym (`Mod4-X`, `Mod4-exclam`) never fires; listed as reported all the same.
fn translate(combo: &str) -> Result<String, Why> {
    let mut parts: Vec<&str> = combo.split(['+', '-']).collect();
    if parts.len() > 1 && parts[0] == "Release" {
        parts.remove(0);
    }
    let Some((key, mods)) = parts.split_last() else {
        return Err(Why::Unknown);
    };
    let mods = mods
        .iter()
        .map(|m| match *m {
            "Mod4" | "Super" => Ok("super"),
            "Mod1" | "Alt" => Ok("alt"),
            "Shift" => Ok("shift"),
            "Control" | "Ctrl" => Ok("ctrl"),
            "Mod2" | "Mod3" | "Mod5" | "Lock" => Err(Why::Unsendable),
            _ => Err(Why::Unknown),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !super::openbox::is_keysym(key) {
        return Err(Why::Unknown);
    }
    Ok(chord(&mods, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(sheet: &Sheet) -> Vec<(&str, &str)> {
        sheet
            .binds
            .values()
            .flatten()
            .map(|b| (b.key.as_str(), b.desc.as_str()))
            .collect()
    }

    /// `list_keybinds.txt`: herbstclient's output from herbstluftwm 0.9.6 (the e2e image, Arch snapshot 2026/10/30)
    /// running tests/e2e/home/.config/herbstluftwm/autostart.
    #[test]
    fn real_output() {
        let out = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/herbstluftwm/list_keybinds.txt"
        ))
        .unwrap();
        let (sheet, left) = parse(&out).unwrap();
        assert_eq!(
            (sheet.title.as_str(), sheet.provider.as_str()),
            ("herbstluftwm", "herbstluftwm")
        );
        // The Mod2 and Mod5 binds left out.
        assert_eq!(
            left,
            LeftOut {
                unsendable: 2,
                unknown: 0
            }
        );
        assert_eq!(
            sheet.binds.values().flatten().count(),
            out.lines().count() - 2
        );
        let k = keys(&sheet);
        assert!(
            k.contains(&("super+shift+x", "spawn echo e2e quit")),
            "{k:?}"
        );
        assert!(k.contains(&("super+Return", "spawn xterm")), "{k:?}");
        assert!(
            k.contains(&("super+shift+Return", "spawn xterm -e zsh")),
            "{k:?}"
        );
        assert!(k.contains(&("ctrl+alt+Delete", "quit")), "{k:?}");
        assert!(
            k.contains(&("super+shift+p", "spawn echo e2e release")),
            "{k:?}"
        );
        let b = &sheet.binds["herbstluftwm"][0];
        assert_eq!(b.action, b.desc);
        assert!(b.run.is_empty() && b.when.is_empty());
    }

    #[test]
    fn synthetic_lines() {
        let out = "Mod4-x\tclose\r\nMod4+y\tspawn\txterm\n\nMod1+Shift+z   cycle   +1\nSuper-Alt-Control-a\tquit\n\
                   Ctrl+b\treload\nF5\tspawn\tfoo\nMod2-x\ta\nMod3-x\ta\nMod5-x\ta\nLock-x\ta\nQ-x\ta\nMod4-return\ta\n\
                   Release+Mod4+p\tspawn\tscrot\n";
        let (sheet, left) = parse(out).unwrap();
        assert_eq!(
            keys(&sheet),
            [
                ("super+x", "close"),
                ("super+y", "spawn xterm"),
                ("alt+shift+z", "cycle +1"),
                ("super+ctrl+alt+a", "quit"),
                ("ctrl+b", "reload"),
                ("F5", "spawn foo"),
                ("super+p", "spawn scrot"),
            ]
        );
        assert_eq!(
            left,
            LeftOut {
                unsendable: 4,
                unknown: 2
            }
        );
        assert_eq!(
            left.notes(),
            "leaving out keybinds: 4 with a Mod2, Mod3, Mod5 or Lock modifier, 2 with a modifier or key name keybind-find doesn't know"
        );
        // An empty reply, or only blank lines: an empty sheet, nothing to say.
        for out in ["", "\n \n"] {
            let (sheet, left) = parse(out).unwrap();
            assert!(sheet.binds.is_empty() && left == LeftOut::default());
            assert_eq!(left.notes(), "");
        }
        // Nothing that is a key combination: an error, not an empty sheet.
        let e = parse("Usage: herbstclient\n\nfoo bar\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("unexpected output") && e.contains("Usage: herbstclient"),
            "{e}"
        );
        // Only unsendable binds: an empty sheet with a note.
        let (sheet, left) = parse("Mod2-x\tclose\n").unwrap();
        assert!(sheet.binds.is_empty() && left.unsendable == 1);
    }

    #[test]
    fn combos() {
        for (combo, want) in [
            ("Mod4+Shift+Return", Ok("super+shift+Return")),
            ("Mod4-Shift-Return", Ok("super+shift+Return")),
            ("x", Ok("x")),
            ("1", Ok("1")),
            ("Mod4+minus", Ok("super+minus")),
            ("XF86AudioMute", Ok("XF86AudioMute")),
            ("Release+Mod1+p", Ok("alt+p")),
            ("Release", Err(Why::Unknown)),
            ("Mod4+?", Err(Why::Unknown)),
            ("Mod4+", Err(Why::Unknown)),
            ("", Err(Why::Unknown)),
            ("mod4+x", Err(Why::Unknown)),
            ("Mod4+Mod2+x", Err(Why::Unsendable)),
        ] {
            assert_eq!(translate(combo), want.map(String::from), "{combo}");
        }
    }

    /// herbstclient's failures, through `run_for` as the real call goes: one line each, naming the fix.
    #[test]
    fn errors_name_the_fix() {
        let fail = |stderr: &str| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "printf '%s\\n' \"$1\" >&2; exit 1", "sh", stderr]);
            let e = format!("{:#}", read(cmd).unwrap_err());
            assert!(!e.contains('\n'), "{e}");
            e
        };
        assert!(fail("Error: herbstluftwm is not running.")
            .contains("herbstluftwm is not running on this display"));
        assert!(fail("Error: Cannot open display.").contains("set DISPLAY"));
        let e = fail("something else");
        assert!(
            e.contains("herbstclient list_keybinds") && e.contains("something else"),
            "{e}"
        );
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 5"]);
        let e = format!("{:#}", read(cmd).unwrap_err());
        assert!(e.contains("did not answer within 2 s"), "{e}");
        let mut cmd = command();
        cmd.env("PATH", "/nonexistent");
        let e = read(cmd).unwrap_err().to_string();
        assert!(e.contains("herbstclient is not installed"), "{e}");
    }

    #[test]
    fn the_command() {
        assert_eq!(TIMEOUT, Duration::from_secs(2));
        let cmd = command();
        assert_eq!(cmd.get_program(), "herbstclient");
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["list_keybinds"]);
    }
}
