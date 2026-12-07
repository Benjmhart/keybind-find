//! qtile: the running qtile's keys, asked through qtile's own command interface (`qtile cmd-obj -o root -f
//! display_kb`, qtile 0.37.1). The Python config is never read or run here: it can build its keys any way Python can,
//! and only qtile knows what it bound.
//!
//! `display_kb` (`libqtile/core/manager.py:1158-1248` at v0.37.1) walks `config.keys` and returns a text table: a
//! `Mode KeySym Mod Command Desc` header, a row of dashes, then one row per key, sorted, each column padded to its
//! widest value plus two and the columns joined by a space. A `KeyChord` is a row in its parent's mode (no command,
//! `Enter NAME mode`) and its keys are rows in its own mode: its name under the root (`""` when unnamed), else
//! `PARENT>NAME` (`_` when unnamed). A `Key` with no command (the `Escape` every chord gets, `config.py:110`) is no row.
//! `cmd-obj` prints the returned string as JSON (`libqtile/scripts/cmd_obj.py:176-178`).

use crate::context::{run_for_status, Context};
use crate::sheet::{chord, Bind, Sheet};
use anyhow::anyhow;
use std::collections::HashMap;
use std::process::{Command, ExitStatus};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

pub fn sheet(_ctx: &Context) -> anyhow::Result<Sheet> {
    let (sheet, notes) = read(command())?;
    if let Some(note) = notes {
        eprintln!("keybind-find: qtile: {note}");
    }
    Ok(sheet)
}

/// The fixed, read-only call: nothing is interpolated into it.
fn command() -> Command {
    let mut cmd = Command::new("qtile");
    cmd.args(["cmd-obj", "-o", "root", "-f", "display_kb"]);
    cmd
}

/// The sheet and the stderr note from running `cmd` (the call, with the environment the caller gives it).
fn read(cmd: Command) -> anyhow::Result<(Sheet, Option<String>)> {
    let (status, out, err) = run_for_status(cmd, TIMEOUT).map_err(explain)?;
    if !status.success() {
        return Err(failed(status, &out, &err));
    }
    parse(&out)
}

/// One line for a call that couldn't run or didn't answer.
fn explain(e: anyhow::Error) -> anyhow::Error {
    let io = e.root_cause().downcast_ref::<std::io::Error>();
    if io.is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) {
        return anyhow!(
            "qtile is not installed (no `qtile` on PATH): install qtile to list qtile's keys"
        );
    }
    if format!("{e:#}").contains("did not answer") {
        anyhow!("qtile did not answer within 2 s: it is busy or hung, or a config function waits for keybind-find (start it with lazy.spawn)")
    } else {
        e.context("asking qtile (qtile cmd-obj)")
    }
}

/// One line for a call that exited non-zero. With no qtile to talk to, `cmd-obj` dies with a traceback ending in
/// `libqtile.ipc.IPCError: Could not find socket file.` (no socket for this display) or `… Could not open PATH` (none
/// there, or no one listening; `libqtile/ipc.py:66,162`); its own errors are one `error: …` line on stdout
/// (`cmd_obj.py:131-139`).
fn failed(status: ExitStatus, out: &str, err: &str) -> anyhow::Error {
    let last = |s: &str| {
        s.lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(str::trim)
            .map(str::to_string)
    };
    if let Some(ipc) = err.lines().rev().find(|l| l.contains("IPCError")) {
        let ipc = one_line(ipc);
        return anyhow!(
            "qtile isn't running; start it, or run keybind-find inside its session ({ipc})"
        );
    }
    let line = one_line(&last(err).or_else(|| last(out)).unwrap_or_default());
    if line.starts_with("error:") {
        anyhow!("qtile refused the query: {line} (keybind-find's query expects qtile 0.37; please report it)")
    } else {
        anyhow!("qtile cmd-obj failed ({status}): {line} (check that `qtile cmd-obj -o root -f display_kb` works in this session)")
    }
}

#[derive(Default)]
struct LeftOut {
    mods: usize,
    names: usize,
    /// Keys in a chord that is itself left out, or whose mode name another chord shares.
    chords: usize,
    /// Rows not in the table's layout (a description holding a newline splits its row).
    rows: usize,
}

impl LeftOut {
    fn note(&self) -> Option<String> {
        let parts: Vec<String> = [
            (
                self.mods,
                "with a modifier other than mod4, mod1, control or shift",
            ),
            (self.names, "with a key name keybind-find can't send"),
            (self.chords, "in a chord keybind-find can't list"),
            (self.rows, "on rows it can't read"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, why)| format!("{n} {why}"))
        .collect();
        (!parts.is_empty()).then(|| format!("leaving out keys: {}", parts.join(", ")))
    }
}

struct Row {
    mode: String,
    key: String,
    mods: String,
    command: String,
    desc: String,
}

impl Row {
    /// The mode a chord's row enters, as its keys' rows name it; `None` for a key's row.
    fn enters(&self) -> Option<String> {
        if !self.command.is_empty() {
            return None;
        }
        // The keys' Mode column is trimmed, so a name ending in spaces must be too.
        let name = self
            .desc
            .strip_prefix("Enter ")?
            .strip_suffix(" mode")?
            .trim_end();
        Some(match (self.mode.as_str(), name) {
            ("<root>", "<unnamed>") => String::new(),
            ("<root>", _) => name.into(),
            (_, "<unnamed>") => format!("{}>_", self.mode),
            _ => format!("{}>{name}", self.mode),
        })
    }
}

/// The sheet from `cmd-obj`'s output and the stderr note (only when anything was left out).
fn parse(out: &str) -> anyhow::Result<(Sheet, Option<String>)> {
    let table: String =
        serde_json::from_str(out.trim()).map_err(|_| unexpected(out, "not one JSON string"))?;
    let mut lines = table.lines();
    if lines
        .next()
        .map(|h| h.split_whitespace().collect::<Vec<_>>())
        != Some(vec!["Mode", "KeySym", "Mod", "Command", "Desc"])
    {
        return Err(unexpected(
            &table,
            "no `Mode KeySym Mod Command Desc` header",
        ));
    }
    // Each column starts where its run of dashes does.
    let dashes: Vec<char> = lines.next().unwrap_or_default().chars().collect();
    let starts: Vec<usize> = (0..dashes.len())
        .filter(|&i| dashes[i] == '-' && (i == 0 || dashes[i - 1] == ' '))
        .collect();
    if starts.len() != 5 || dashes.iter().any(|c| *c != '-' && *c != ' ') {
        return Err(unexpected(&table, "no row of dashes under the header"));
    }
    let mut left = LeftOut::default();
    let mut rows = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() != dashes.len() {
            left.rows += 1;
            continue;
        }
        let field = |i: usize| {
            let end = starts.get(i + 1).copied().unwrap_or(chars.len());
            chars[starts[i]..end]
                .iter()
                .collect::<String>()
                .trim_end()
                .to_string()
        };
        rows.push(Row {
            mode: field(0),
            key: field(1),
            mods: field(2),
            command: field(3),
            desc: field(4),
        });
    }
    // Each chord by the mode it enters; a mode two chords enter is `None`.
    let mut chords: HashMap<String, Option<&Row>> = HashMap::new();
    for row in &rows {
        if let Some(mode) = row.enters() {
            chords
                .entry(mode)
                .and_modify(|c| *c = None)
                .or_insert(Some(row));
        }
    }
    let mut sheet = Sheet {
        title: "qtile".into(),
        provider: "qtile".into(),
        binds: Default::default(),
    };
    for row in &rows {
        let key = match translate(&row.mods, &row.key) {
            Ok(k) => k,
            Err(why) => {
                *match why {
                    Why::Modifier => &mut left.mods,
                    Why::Name => &mut left.names,
                } += 1;
                continue;
            }
        };
        let Some(prefix) = prefix(&row.mode, &chords) else {
            left.chords += 1;
            continue;
        };
        let desc = match (row.desc.as_str(), row.mode.as_str()) {
            ("", "<root>") => "no description".to_string(),
            (d, "<root>") => d.to_string(),
            (d, mode) => format!(
                "{}: {}",
                if mode.is_empty() { "<unnamed>" } else { mode },
                if d.is_empty() { "no description" } else { d }
            ),
        };
        // Duplicates are kept: qtile lists every key of the config.
        sheet.binds.entry("qtile".into()).or_default().push(Bind {
            key: prefix
                .into_iter()
                .chain([key])
                .collect::<Vec<_>>()
                .join(" "),
            desc,
            action: String::new(),
            when: Default::default(),
            run: Vec::new(),
        });
    }
    Ok((sheet, left.note()))
}

/// The chords pressed to reach `mode`, in order; `None` when a chord on the way is left out or shared. Each step is
/// to a shorter mode name (`A>B` to `A`) or to the root, so the walk ends.
fn prefix(mode: &str, chords: &HashMap<String, Option<&Row>>) -> Option<Vec<String>> {
    if mode == "<root>" {
        return Some(Vec::new());
    }
    let row = (*chords.get(mode)?)?;
    let mut keys = prefix(&row.mode, chords)?;
    keys.push(translate(&row.mods, &row.key).ok()?);
    Some(keys)
}

fn unexpected(out: &str, why: &str) -> anyhow::Error {
    anyhow!(
        "unexpected output from qtile cmd-obj display_kb ({why}): {} (keybind-find expects qtile 0.37's table; please report it)",
        one_line(out)
    )
}

/// `text` on one line, cut to 200 characters.
fn one_line(text: &str) -> String {
    let mut s = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((cut, _)) = s.char_indices().nth(200) {
        s.truncate(cut);
        s.push('…');
    }
    s
}

#[derive(Debug, PartialEq)]
enum Why {
    Modifier,
    Name,
}

/// A row's `Mod` (qtile's names joined by `, `) and `KeySym` in the key notation. qtile takes both ignoring case
/// (`libqtile/backend/x11/xcbq.py:36-45,862-872`, `core.py:502-507`), so `H` binds h and `f1` binds F1.
fn translate(mods: &str, key: &str) -> Result<String, Why> {
    let mut out = Vec::new();
    for m in mods.split(", ").filter(|m| !m.is_empty()) {
        out.push(match m.to_ascii_lowercase().as_str() {
            "mod4" => "super",
            "mod1" => "alt",
            "control" => "ctrl",
            "shift" => "shift",
            // mod2 (num lock), mod3, mod5, lock, or a name qtile refuses to bind.
            _ => return Err(Why::Modifier),
        });
    }
    let mut chars = key.chars();
    let sym = match (chars.next(), chars.next()) {
        // ponytail: a symbol (`/`) is taken by its name as the story says, though qtile only knows `slash` and
        // binds nothing for `/`. Count it as left out if a report shows one.
        (Some(c), None) => super::nvim::single(c)
            .ok_or(Why::Name)?
            .to_ascii_lowercase(),
        // A key given as a keycode prints as hex (`0x26`): no name to send.
        _ => keysym_name(key).ok_or(Why::Name)?,
    };
    Ok(chord(&out, &sym))
}

/// `name` as an X keysym name, ignoring case as qtile does (`keysyms.get(key.lower())`, `core.py:505`). `None` when
/// names that differ only in case are different keys (`Aacute`/`aacute`, `dead_a`/`dead_A`): qtile binds whichever its
/// own table (`xkeysyms.py`) lists last, which keybind-find's table can't tell.
fn keysym_name(name: &str) -> Option<String> {
    let found: Vec<(&str, &str)> = crate::portal::KEYSYMS
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("U+"))
        .filter_map(|l| l.split_once(' '))
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .collect();
    let (first, value) = *found.first()?;
    if found.iter().any(|(_, v)| *v != value) {
        return None;
    }
    let exact = found.iter().find(|(n, _)| *n == name).map(|(n, _)| *n);
    Some(exact.unwrap_or(first).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/qtile/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    /// `cmd-obj`'s output for a table of `rows` (mode, key, mods, command, desc), laid out as `display_kb` lays it.
    fn table(rows: &[[&str; 5]]) -> String {
        let all: Vec<[&str; 5]> = [["Mode", "KeySym", "Mod", "Command", "Desc"]]
            .into_iter()
            .chain(rows.iter().copied())
            .collect();
        let widths: Vec<usize> = (0..5)
            .map(|i| all.iter().map(|r| r[i].chars().count()).max().unwrap())
            .collect();
        let line = |r: [String; 5]| {
            let cols: Vec<String> = (0..5)
                .map(|i| format!("{:<w$}", r[i], w = widths[i] + 2))
                .collect();
            cols.join(" ") + "\n"
        };
        let mut text = line(all[0].map(String::from));
        text += &line(std::array::from_fn(|i| "-".repeat(widths[i])));
        for r in &all[1..] {
            text += &line(r.map(String::from));
        }
        serde_json::to_string(&text).unwrap() + "\n"
    }

    fn rows(sheet: &Sheet) -> Vec<(&str, &str)> {
        sheet
            .binds
            .values()
            .flatten()
            .map(|b| (b.key.as_str(), b.desc.as_str()))
            .collect()
    }

    fn one<'a>(sheet: &'a Sheet, key: &str) -> &'a str {
        let found: Vec<_> = rows(sheet).into_iter().filter(|(k, _)| *k == key).collect();
        assert_eq!(found.len(), 1, "{key}: {found:?}");
        found[0].1
    }

    /// `stock.txt`: `qtile cmd-obj -o root -f display_kb` from qtile 0.37.1 (the e2e image, Arch snapshot 2026/10/30)
    /// running its default config (`libqtile/resources/default_config.py`).
    #[test]
    fn stock_config() {
        let (sheet, note) = parse(&fixture("stock.txt")).unwrap();
        assert_eq!(
            (sheet.title.as_str(), sheet.provider.as_str()),
            ("qtile", "qtile")
        );
        assert_eq!(sheet.binds.keys().collect::<Vec<_>>(), ["qtile"]);
        assert_eq!(rows(&sheet).len(), 48);
        assert_eq!(note, None);
        assert_eq!(one(&sheet, "super+Return"), "Launch terminal");
        assert_eq!(one(&sheet, "super+h"), "Move focus to left");
        assert_eq!(one(&sheet, "super+shift+h"), "Move window to the left");
        assert_eq!(one(&sheet, "super+ctrl+r"), "Reload the config");
        assert_eq!(
            one(&sheet, "super+shift+1"),
            "Switch to & move focused window to group 1"
        );
        // `f1` in the config: qtile binds F1.
        assert_eq!(one(&sheet, "ctrl+alt+F1"), "Switch to VT1");
        assert!(sheet
            .binds
            .values()
            .flatten()
            .all(|b| b.run.is_empty() && b.action.is_empty()));
    }

    /// `chord.txt`: the same call on tests/e2e/home/.config/qtile/config.py: a chord with a chord inside it.
    #[test]
    fn chord_config() {
        let (sheet, note) = parse(&fixture("chord.txt")).unwrap();
        assert_eq!(
            rows(&sheet),
            [
                ("super+Return", "Launch terminal"),
                ("super+ctrl+r", "no description"),
                ("super+shift+x", "e2e quit"),
                ("super+z", "Enter e2e chord mode"),
                ("super+z k", "e2e chord: e2e chord up"),
                ("super+z shift+n", "e2e chord: Enter inner mode"),
                ("super+z shift+n j", "e2e chord>inner: e2e nested down"),
            ]
        );
        assert_eq!(
            note.as_deref(),
            Some("leaving out keys: 1 with a modifier other than mod4, mod1, control or shift")
        );
    }

    #[test]
    fn edge_tables() {
        // An empty table: no keys, no note.
        let (sheet, note) = parse(&table(&[])).unwrap();
        assert!(sheet.binds.is_empty() && note.is_none());
        let (sheet, note) = parse(&table(&[
            ["<root>", "a", "mod4", "up()", ""],
            ["<root>", "a", "mod4", "down()", "again"],
            ["<root>", "b", "mod4, mod3", "up()", "mod3"],
            ["<root>", "c", "lock", "up()", "lock"],
            ["<root>", "d", "Mod4, Hyper", "up()", "unknown"],
            ["<root>", "0x26", "mod4", "up()", "keycode"],
            ["<root>", "é", "mod4", "up()", "accent"],
            ["<root>", "nosuchkey", "mod4", "up()", "typo"],
            ["<root>", "XF86AudioMute", "", "spawn('m')", "mute"],
            [
                "<root>",
                "return",
                "Mod4, SHIFT",
                "spawn('x')",
                "lower-case",
            ],
            ["<root>", "H", "mod4", "up()", "upper-case"],
            ["<root>", "/", "mod4", "up()", "slash"],
            // A chord left out (mod3), and its key with it; an unnamed chord at the root and inside a chord.
            ["<root>", "m", "mod3", "", "Enter gone mode"],
            ["gone", "k", "", "up()", "in gone"],
            ["<root>", "u", "mod4", "", "Enter <unnamed> mode"],
            ["", "a", "", "up()", "unnamed a"],
            ["", "b", "", "", "Enter <unnamed> mode"],
            ["_", "c", "", "up()", "wrong mode"],
            [">_", "c", "", "up()", "nested unnamed"],
            // Two chords entering one mode: its keys are left out, the chords listed.
            ["<root>", "v", "mod4", "", "Enter twin mode"],
            ["<root>", "w", "mod4", "", "Enter twin mode"],
            ["twin", "k", "", "up()", "in twin"],
            // A key's own row whose description looks like a chord's is a key.
            ["<root>", "e", "mod4", "spawn('x')", "Enter my mode"],
            // A chord name ending in a space: its keys' Mode column is trimmed.
            ["<root>", "r", "mod4", "", "Enter resize  mode"],
            ["resize", "k", "", "up()", "in resize"],
        ]))
        .unwrap();
        assert_eq!(
            rows(&sheet),
            [
                ("super+a", "no description"),
                ("super+a", "again"),
                ("XF86AudioMute", "mute"),
                ("super+shift+Return", "lower-case"),
                ("super+h", "upper-case"),
                ("super+slash", "slash"),
                ("super+u", "Enter <unnamed> mode"),
                ("super+u a", "<unnamed>: unnamed a"),
                ("super+u b", "<unnamed>: Enter <unnamed> mode"),
                ("super+u b c", ">_: nested unnamed"),
                ("super+v", "Enter twin mode"),
                ("super+w", "Enter twin mode"),
                ("super+e", "Enter my mode"),
                ("super+r", "Enter resize  mode"),
                ("super+r k", "resize: in resize"),
            ]
        );
        assert_eq!(
            note.as_deref(),
            Some("leaving out keys: 4 with a modifier other than mod4, mod1, control or shift, 3 with a key name keybind-find can't send, 3 in a chord keybind-find can't list")
        );
        // A row split by a newline in its description: both pieces left out, the rest kept.
        let text: String = serde_json::from_str(&table(&[
            ["<root>", "a", "mod4", "up()", "two\nlines"],
            ["<root>", "b", "mod4", "up()", "one"],
        ]))
        .unwrap();
        let (sheet, note) = parse(&serde_json::to_string(&text).unwrap()).unwrap();
        assert_eq!(rows(&sheet), [("super+b", "one")]);
        assert_eq!(
            note.as_deref(),
            Some("leaving out keys: 2 on rows it can't read")
        );
        // Not the table: each an error naming what it saw.
        for (out, why) in [
            ("", "not one JSON string"),
            ("Mode KeySym", "not one JSON string"),
            ("null\n", "not one JSON string"),
            ("[\"a\"]", "not one JSON string"),
            ("\"\"", "no `Mode KeySym"),
            ("\"Mode KeySym Mod\\n\"", "no `Mode KeySym"),
            ("\"Mode KeySym Mod Command Desc\\n\"", "no row of dashes"),
            (
                "\"Mode KeySym Mod Command Desc\\n----  ---\\n\"",
                "no row of dashes",
            ),
            (
                "\"Mode KeySym Mod Command Desc\\n- - - - x\\n\"",
                "no row of dashes",
            ),
        ] {
            let e = parse(out).unwrap_err().to_string();
            assert!(
                e.contains(why) && e.contains("please report it") && !e.contains('\n'),
                "{out}: {e}"
            );
        }
    }

    #[test]
    fn key_table() {
        for (mods, key, want) in [
            ("mod4", "Return", Ok("super+Return")),
            ("mod4, shift", "h", Ok("super+shift+h")),
            ("shift, mod4", "h", Ok("super+shift+h")),
            ("mod4, control", "r", Ok("super+ctrl+r")),
            ("control, mod1", "Delete", Ok("ctrl+alt+Delete")),
            ("MOD4", "F1", Ok("super+F1")),
            ("", "XF86AudioRaiseVolume", Ok("XF86AudioRaiseVolume")),
            ("mod4", "page_up", Ok("super+Page_Up")),
            ("mod4", "1", Ok("super+1")),
            ("mod4", "J", Ok("super+j")),
            ("mod4", "space", Ok("super+space")),
            ("mod2", "a", Err(Why::Modifier)),
            ("mod3", "a", Err(Why::Modifier)),
            ("mod5", "a", Err(Why::Modifier)),
            ("lock", "a", Err(Why::Modifier)),
            ("mod4, super", "a", Err(Why::Modifier)),
            ("mod4", "0x26", Err(Why::Name)),
            ("mod4", "10", Err(Why::Name)),
            ("mod4", "é", Err(Why::Name)),
            ("mod4", "", Err(Why::Name)),
            ("mod4", "a+b", Err(Why::Name)),
            // Names that differ only in case for different keys: qtile's table decides, so left out.
            ("mod4", "Aacute", Err(Why::Name)),
            ("mod4", "aacute", Err(Why::Name)),
            ("mod4", "dead_a", Err(Why::Name)),
            ("mod4", "XF86Screensaver", Err(Why::Name)),
            ("mod4", "prior", Ok("super+Prior")),
        ] {
            assert_eq!(
                translate(mods, key),
                want.map(String::from),
                "{mods:?} {key}"
            );
        }
    }

    /// `cmd-obj`'s failures, through `run_for_status` as the real call goes: one line each, naming the fix.
    #[test]
    fn errors_name_the_fix() {
        let fail = |stdout: &str, stderr: &str| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args([
                "-c",
                "printf %s \"$1\"; printf %s \"$2\" >&2; exit 1",
                "sh",
                stdout,
                stderr,
            ]);
            let e = format!("{:#}", read(cmd).unwrap_err());
            assert!(!e.contains('\n'), "{e}");
            e
        };
        // Captured from qtile 0.37.1 with no qtile running: no socket for the display, and none at its path.
        for name in ["no-socket.txt", "not-running.txt"] {
            let e = fail("", &fixture(name));
            assert!(
                e.starts_with("qtile isn't running; start it, or run keybind-find inside its session (libqtile.ipc.IPCError: Could"),
                "{name}: {e}"
            );
        }
        let e = fail("error: Sorry no function  display_kb\n", "");
        assert_eq!(e, "qtile refused the query: error: Sorry no function display_kb (keybind-find's query expects qtile 0.37; please report it)");
        let e = fail("", "something else\n\n");
        assert_eq!(e, "qtile cmd-obj failed (exit status: 1): something else (check that `qtile cmd-obj -o root -f display_kb` works in this session)");
        // The traceback's cause is found though a line follows it.
        let e = fail("", &(fixture("not-running.txt") + "a warning at exit\n"));
        assert!(e.starts_with("qtile isn't running"), "{e}");
        // run_for's own limit: a qtile that never answers.
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 5"]);
        let start = std::time::Instant::now();
        let e = format!("{:#}", read(cmd).unwrap_err());
        assert!(
            e.contains("did not answer within 2 s") && e.contains("lazy.spawn"),
            "{e}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{:?}",
            start.elapsed()
        );
        let mut cmd = command();
        cmd.env("PATH", "/nonexistent");
        let e = read(cmd).unwrap_err().to_string();
        assert!(e.contains("qtile is not installed"), "{e}");
        // A zero exit with output that isn't the table.
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "echo '\"hello\"'"]);
        assert!(read(cmd)
            .unwrap_err()
            .to_string()
            .contains("unexpected output"));
    }

    #[test]
    fn the_call_is_fixed() {
        assert_eq!(TIMEOUT, Duration::from_millis(2000));
        let cmd = command();
        assert_eq!(cmd.get_program(), "qtile");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["cmd-obj", "-o", "root", "-f", "display_kb"]
        );
    }

    fn on_path(program: &str) -> bool {
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(program).is_file()))
    }

    /// A real qtile on its own Xvfb, with a config of one key; skipped unless qtile and Xvfb are installed.
    #[test]
    fn real_qtile() {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;
        if !["qtile", "Xvfb"].iter().all(|p| on_path(p)) {
            eprintln!("skipping: qtile or Xvfb not installed");
            return;
        }
        struct KillOnDrop(std::process::Child);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        struct RemoveOnDrop(std::path::PathBuf);
        impl Drop for RemoveOnDrop {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let mut xvfb = KillOnDrop(
            Command::new("Xvfb")
                .args(["-displayfd", "1", "-nolisten", "tcp"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let mut line = String::new();
        let _ = BufReader::new(xvfb.0.stdout.take().unwrap()).read_line(&mut line);
        let display = format!(":{}", line.trim());
        if display == ":" {
            eprintln!("skipping: no X display came up");
            return;
        }
        let dir =
            RemoveOnDrop(std::env::temp_dir().join(format!("kbf-qtile-{}", std::process::id())));
        let dir = &dir.0;
        std::fs::create_dir_all(dir).unwrap();
        let config = dir.join("config.py");
        std::fs::write(
            &config,
            r#"from libqtile import layout
from libqtile.config import Group, Key, Screen
from libqtile.lazy import lazy
keys = [Key(["mod4", "shift"], "x", lazy.layout.up(), desc="real test")]
groups = [Group("1")]
layouts = [layout.Max()]
screens = [Screen()]
"#,
        )
        .unwrap();
        // Its socket goes under HOME's .cache, named for the display: both sides get the same environment.
        let env = |cmd: &mut Command| {
            cmd.env("DISPLAY", &display)
                .env("HOME", dir)
                .env_remove("XDG_CACHE_HOME")
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("XDG_DATA_HOME")
                .env_remove("XDG_STATE_HOME")
                .env_remove("WAYLAND_DISPLAY");
        };
        let mut start = Command::new("qtile");
        start
            .arg("start")
            .arg("-c")
            .arg(&config)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        env(&mut start);
        let mut wm = KillOnDrop(start.spawn().unwrap());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let got = loop {
            let mut cmd = command();
            env(&mut cmd);
            let got = read(cmd);
            if got.is_ok() || std::time::Instant::now() > deadline {
                break got;
            }
            if let Ok(Some(status)) = wm.0.try_wait() {
                panic!("qtile exited: {status}");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let (sheet, note) = got.unwrap();
        assert_eq!(rows(&sheet), [("super+shift+x", "real test")]);
        assert_eq!(note, None);
    }
}
