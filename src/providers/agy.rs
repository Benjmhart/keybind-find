//! Antigravity CLI (`agy`): its default keys (`data/agy/`; no command prints them) with the user's `keybindings.json`
//! laid over them. Which panel is open can't be read, so a key that works only in one is tagged `[agy_context=…]`.
//! It is closed source: its rules here are what agy 1.5.22 made of test files when `/keybindings` wrote them back.

use super::opencode::{bind, stroke, tag};
use super::pinned::{self, parse_version};
use crate::context::run_for;
use crate::sheet::{Sheet, Source};
use anyhow::Context as _;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const VERSION: &str = "1.5.22";

const DEFAULTS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/agy/1.5.22.toml"));

const MAX_FILE: u64 = 1 << 20;

/// Where an action works, by the start of its name; the rest work at the prompt.
const CONTEXTS: [(&str, &str); 6] = [
    ("agent_view.", "agent_view"),
    ("confirm.", "confirm"),
    ("item.", "conversations"),
    ("navigation.", "menu"),
    ("vim.insert.", "vim_insert"),
    ("vim.normal.", "vim_normal"),
];

/// Agent View's actions that work from anywhere, but not on a key that types text.
const LAYOUT: [&str; 4] = [
    "agent_view.conversation_only",
    "agent_view.focus_left",
    "agent_view.focus_right",
    "agent_view.only",
];

/// Keys `keybindings.json` can't change.
const FIXED: [(&str, &str, &str); 8] = [
    ("slash", "Run a command (at the start of the prompt)", ""),
    ("ctrl+a", "Move to the start of the line", ""),
    ("ctrl+e", "Move to the end of the line", ""),
    (
        "ctrl+d",
        "Delete the next character (when the prompt isn't empty)",
        "",
    ),
    ("ctrl+g", "Edit the pending shell command", "confirm"),
    (
        "shift+a",
        "Approve all artifacts in the Review panel",
        "confirm",
    ),
    ("1", "Allow the docked approval once", "agent_view"),
    ("2", "Deny the docked approval", "agent_view"),
];

/// agy's key names, in any case, besides `f1` to `f63` and single characters.
const NAMES: [&str; 14] = [
    "enter",
    "tab",
    "esc",
    "space",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pgup",
    "pgdown",
];

/// The first version with Agent View.
const AGENT_VIEW: [u64; 2] = [1, 6];

/// The last minor version whose documentation was compared with the defaults.
const DOCUMENTED: [u64; 2] = [1, 6];

const VERSION_TIMEOUT: Duration = Duration::from_secs(2);

type Keys = BTreeMap<String, Vec<String>>;

pub fn sheet() -> anyhow::Result<(Sheet, Option<Source>)> {
    let dir = crate::context::agent_dir("agy");
    let own = |k: &str| std::env::var_os(k);
    let home = super::session_env(dir.as_deref(), &own)("HOME").map(PathBuf::from);
    let read = |name: &str| {
        let path = home.as_ref()?.join(".gemini/antigravity-cli").join(name);
        super::read_capped(&path, MAX_FILE).unwrap_or_else(|e| {
            eprintln!("keybind-find: agy: {name}: {e}; leaving it out");
            None
        })
    };
    let exe = dir
        .as_deref()
        .and_then(|d| std::fs::read_link(d.join("exe")).ok());
    let mut cmd = Command::new(exe.filter(|e| e.is_file()).unwrap_or("agy".into()));
    cmd.arg("--version");
    let version = run_for(cmd, VERSION_TIMEOUT).ok();
    let version = version
        .as_deref()
        .map(str::trim)
        .filter(|v| parse_version(v).is_some());
    let (sheet, notes) = parse(
        read("keybindings.json").as_deref(),
        read("settings.json").as_deref(),
        has_agent_view(version),
    )?;
    for note in notes {
        eprintln!("keybind-find: agy: {note}");
    }
    Ok((sheet, Some(source(version))))
}

fn has_agent_view(version: Option<&str>) -> bool {
    version
        .and_then(parse_version)
        .is_none_or(|v| v[..] >= AGENT_VIEW[..])
}

fn source(version: Option<&str>) -> Source {
    let minor = |v: &str| parse_version(v).map(|v| v.into_iter().take(2).collect::<Vec<_>>());
    let known = |v: Vec<u64>| Some(&v) >= minor(VERSION).as_ref() && v[..] <= DOCUMENTED[..];
    pinned::source(
        VERSION,
        version,
        !version.and_then(minor).is_some_and(known),
    )
}

/// The defaults with `config` (the text of `keybindings.json`) laid over them, vim's when `settings` (`settings.json`)
/// turns them on, Agent View's if the version has it, and the notes for stderr.
fn parse(
    config: Option<&str>,
    settings: Option<&str>,
    agent_view: bool,
) -> anyhow::Result<(Sheet, Vec<String>)> {
    let mut defaults: BTreeMap<String, (Vec<String>, String)> =
        toml::from_str(DEFAULTS).context("reading data/agy")?;
    let mut notes = Vec::new();
    // One value of the wrong type and agy reads none of the file.
    let user: BTreeMap<String, Option<Vec<String>>> = serde_json::from_str(config.unwrap_or("{}"))
        .unwrap_or_else(|e| {
            notes.push(format!("keybindings.json: {e}; showing the default keys"));
            BTreeMap::new()
        });
    let settings: Value = serde_json::from_str(settings.unwrap_or("{}")).unwrap_or_else(|e| {
        notes.push(format!("settings.json: {e}; taking vim mode to be off"));
        Value::Null
    });
    let vim = settings["editorMode"] == "vim";
    // Enter then submits in insert mode too.
    if settings["vimInsertFirst"] == true {
        if let Some((keys, _)) = defaults.get_mut("vim.insert.insert_newline") {
            keys.retain(|k| k != "enter");
        }
    }
    let mut left_out = Vec::new();
    // The file's keys, in the order of their actions' names: the first to name a key has it.
    let mut keys = Keys::new();
    for (action, own) in &user {
        if !defaults.contains_key(action) {
            left_out.push(format!("action {action:?}"));
            continue;
        }
        let mut list = Vec::new();
        // `null` unbinds, as `[]`.
        for key in own.iter().flatten() {
            let typed = LAYOUT.contains(&action.as_str()) && types_text(key);
            match notation(key).filter(|_| !typed) {
                Some(key) if list.contains(&key) || taken(&keys, action, &key) => {}
                Some(key) => list.push(key),
                None => left_out.push(format!("key {key:?}")),
            }
        }
        keys.insert(action.clone(), list);
    }
    // An action the file doesn't name keeps the default keys that the file gives to no other.
    for (action, (own, _)) in &defaults {
        if !user.contains_key(action) {
            let list: Option<Vec<String>> = own.iter().map(|k| notation(k)).collect();
            let mut list = list.with_context(|| format!("data/agy: {action}"))?;
            list.retain(|k| {
                !user
                    .keys()
                    .any(|u| same_scope(u, action) && keys.get(u).is_some_and(|l| l.contains(k)))
            });
            keys.insert(action.clone(), list);
        }
    }
    // By its documentation, Agent View ignores a layout key that a list action has by default, and a list key that is a
    // layout's or moves the selection.
    let all_keys = keys.clone();
    let has = |a: &String, key: &String| all_keys[a].contains(key);
    for (action, list) in keys
        .iter_mut()
        .filter(|(a, _)| user.contains_key(*a) && a.starts_with("agent_view."))
    {
        let layout = |a: &String| LAYOUT.contains(&a.as_str());
        list.retain(|key| {
            let clash = |a: &String| match layout(action) {
                true => a.starts_with("agent_view.") && !layout(a) && !user.contains_key(a),
                false => layout(a) || a.starts_with("navigation."),
            };
            let free = !all_keys.keys().any(|a| clash(a) && has(a, key));
            if !free {
                left_out.push(format!("{action} = {key:?}"));
            }
            free
        });
    }
    if !left_out.is_empty() {
        notes.push(format!(
            "leaving out keybindings.json entries keybind-find doesn't know or agy can't read: {}",
            left_out.join(", ")
        ));
    }
    let mut sheet = Sheet {
        title: "Antigravity CLI".into(),
        provider: "agy".into(),
        binds: BTreeMap::new(),
    };
    for (action, list) in &keys {
        if action.starts_with("vim.") && !vim || action.starts_with("agent_view.") && !agent_view {
            continue;
        }
        let context = CONTEXTS
            .iter()
            .find(|(start, _)| action.starts_with(start) && !LAYOUT.contains(&action.as_str()));
        let when = tag("agy_context", context.map_or("", |(_, c)| c))?;
        let category = action.split('.').next().unwrap_or(action);
        for key in list {
            let binds = sheet.binds.entry(category.into()).or_default();
            binds.push(bind(key.clone(), &defaults[action].1, action, when.clone()));
        }
    }
    let fixed: anyhow::Result<Vec<_>> = FIXED
        .iter()
        .filter(|(.., context)| agent_view || *context != "agent_view")
        .map(|(key, desc, context)| Ok(bind((*key).into(), desc, "", tag("agy_context", context)?)))
        .collect();
    sheet.binds.insert("fixed".into(), fixed?);
    Ok((sheet, notes))
}

/// Whether an action of the same scope as `action` has `key`.
fn taken(keys: &Keys, action: &str, key: &String) -> bool {
    keys.iter()
        .any(|(a, l)| same_scope(a, action) && l.contains(key))
}

/// Whether two actions can't have the same key: vim's modes are apart from each other and the rest, and Agent View's
/// actions take no key from any other.
fn same_scope(a: &str, b: &str) -> bool {
    let scope = |action: &str| match action {
        a if a.starts_with("vim.insert.") => 1,
        a if a.starts_with("vim.normal.") => 2,
        _ => 0,
    };
    !a.starts_with("agent_view.") && !b.starts_with("agent_view.") && scope(a) == scope(b)
}

/// A printable character or space, alone or with shift.
fn types_text(key: &str) -> bool {
    let key = key.to_lowercase();
    let name = key.strip_prefix("shift+").unwrap_or(&key);
    name == "space" || name.chars().count() == 1
}

/// A key of `keybindings.json` in key notation; `None` for one agy can't read, or that has no name in the notation.
fn notation(key: &str) -> Option<String> {
    let mut rest = key.to_string();
    let mut mods = Vec::new();
    while let Some((m, name)) = rest.split_once('+').filter(|(_, name)| !name.is_empty()) {
        let m = ["ctrl", "alt", "shift"]
            .into_iter()
            .find(|k| m.eq_ignore_ascii_case(k))?;
        if mods.contains(&m) {
            return None;
        }
        mods.push(m);
        rest = name.to_string();
    }
    let name = rest.to_ascii_lowercase();
    if name.chars().count() == 1 {
        // `alt+B` is alt+shift+b; after ctrl the case doesn't count.
        if name != rest && !mods.contains(&"ctrl") && !mods.contains(&"shift") {
            mods.push("shift");
        }
    } else {
        let f = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
        let known = f.is_some_and(|n| (1..=63).contains(&n) && name == format!("f{n}"));
        if !known && !NAMES.contains(&name.as_str()) {
            return None;
        }
    }
    // A blank isn't agy's name for space.
    stroke(&mods, &name).filter(|_| name != " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Bind;

    const CONFIG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/agy/keybindings.json"
    ));

    fn all(sheet: &Sheet) -> impl Iterator<Item = &Bind> {
        sheet.binds.values().flatten()
    }

    fn find<'a>(sheet: &'a Sheet, action: &str) -> Vec<&'a str> {
        let binds = all(sheet).filter(|b| b.action == action);
        binds.map(|b| b.key.as_str()).collect()
    }

    #[test]
    fn the_defaults_are_whole_and_tagged() {
        pinned::assert_data("agy", &format!("{VERSION}.toml"));
        let (sheet, notes) = parse(None, None, true).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(find(&sheet, "cli.escape"), ["ctrl+c", "Escape"]);
        assert_eq!(
            find(&sheet, "edit.undo"),
            ["ctrl+underscore", "ctrl+shift+minus"]
        );
        assert_eq!(find(&sheet, "agent_view.top"), ["g"]);
        let when = |action: &str| {
            all(&sheet)
                .find(|b| b.action == action)
                .unwrap()
                .when
                .clone()
        };
        for (action, context) in [
            ("cli.enter", ""),
            ("agent_view.focus_left", ""),
            ("agent_view.top", "agent_view"),
            ("confirm.yes", "confirm"),
            ("navigation.up", "menu"),
        ] {
            assert_eq!(
                when(action),
                tag("agy_context", context).unwrap(),
                "{action}"
            );
        }
        for b in all(&sheet) {
            assert!(b.key.parse::<keybind_find_sheet::Key>().is_ok(), "{b:?}");
        }
        // vim's keys only in vim mode.
        assert!(find(&sheet, "vim.normal.submit").is_empty());
        let (sheet, _) = parse(None, Some(r#"{"editorMode": "vim"}"#), true).unwrap();
        assert_eq!(find(&sheet, "vim.normal.submit"), ["ctrl+Return", "ctrl+s"]);
        assert_eq!(find(&sheet, "cli.enter"), ["Return"]);
    }

    /// As agy 1.5.22 resolved the same entries (2026-12-29); `agent_view.*` by its documentation.
    #[test]
    fn the_users_file_takes_keys_from_the_defaults() {
        let (sheet, notes) = parse(Some(CONFIG), None, true).unwrap();
        for (action, keys) in [
            ("swarm.board", vec!["ctrl+t"]),
            ("voice.start_dictation", vec![]),
            // Both name f6: the first by name has it.
            ("live.stop", vec!["F6"]),
            ("live.toggle", vec!["F12"]),
            // An unreadable key leaves the action without one.
            ("edit.undo", vec![]),
            ("confirm.yes", vec!["ctrl+g"]),
            ("edit.open_editor", vec![]),
            // Agent View's keys take none from the rest.
            ("agent_view.top", vec!["F2"]),
            ("item.rename", vec!["F2"]),
            ("agent_view.only", vec!["alt+o"]),
        ] {
            assert_eq!(find(&sheet, action), keys, "{action}");
        }
        assert_eq!(notes.len(), 1, "{notes:?}");
        for what in ["\"no.such\"", "\"nope+x\"", "\"a\""] {
            assert!(notes[0].contains(what), "{what}: {notes:?}");
        }
        for bad in [
            "{",
            "// c\n{}",
            r#"{"swarm.board": ["f9"], "edit.undo": "f8"}"#,
        ] {
            let (sheet, notes) = parse(Some(bad), None, true).unwrap();
            assert_eq!(
                (find(&sheet, "swarm.board"), notes.len()),
                (vec!["alt+s"], 1),
                "{bad}"
            );
        }
        let vim = r#"{"vim.insert.submit": ["enter"]}"#;
        let (sheet, _) = parse(Some(vim), Some(r#"{"editorMode": "vim"}"#), true).unwrap();
        assert_eq!(
            find(&sheet, "vim.insert.insert_newline"),
            ["alt+Return", "ctrl+j", "shift+Return"]
        );
        assert_eq!(find(&sheet, "cli.enter"), ["Return"]);
    }

    #[test]
    fn agent_view_and_vim_follow_the_version_and_settings() {
        for (version, there) in [
            (Some("1.5.22"), false),
            (Some("1.6.0"), true),
            (Some("2.0.1"), true),
            (None, true),
        ] {
            let (sheet, _) = parse(None, None, has_agent_view(version)).unwrap();
            assert_eq!(
                !find(&sheet, "agent_view.pin").is_empty(),
                there,
                "{version:?}"
            );
        }
        for (version, mismatch) in [
            ("1.4.9", true),
            ("1.5.30", false),
            ("1.6.5", false),
            ("1.7.0", true),
        ] {
            assert_eq!(source(Some(version)).mismatch, mismatch, "{version}");
        }
        // f3 archives; up moves; pin's own key is given up all the same.
        let clash =
            r#"{"agent_view.only": ["f3", "alt+o"], "agent_view.pin": ["up"], "edit.yank": null}"#;
        let (sheet, notes) = parse(Some(clash), None, true).unwrap();
        assert_eq!(find(&sheet, "agent_view.only"), ["alt+o"]);
        assert!(find(&sheet, "agent_view.pin").is_empty() && find(&sheet, "edit.yank").is_empty());
        assert!(
            notes[0].contains("agent_view.pin") && !notes[0].contains("yank"),
            "{notes:?}"
        );
        let first = r#"{"editorMode": "vim", "vimInsertFirst": true}"#;
        let (sheet, _) = parse(None, Some(first), true).unwrap();
        assert!(!find(&sheet, "vim.insert.insert_newline").contains(&"Return"));
    }

    /// As agy 1.5.22 kept or dropped them.
    #[test]
    fn keys_are_read_as_agy_reads_them() {
        for (key, want) in [
            ("CTRL+Shift+-", Some("ctrl+shift+minus")),
            ("shift+alt+b", Some("alt+shift+b")),
            ("alt+B", Some("alt+shift+b")),
            ("ctrl++", Some("ctrl+plus")),
            ("pgup", Some("Prior")),
            ("shift+?", Some("shift+question")),
            ("f63", Some("F63")),
            ("f64", None),
            ("control+t", None),
            ("option+u", None),
            ("super+k", None),
            ("pageup", None),
            ("escape", None),
            ("return", None),
            ("del", None),
            ("insert", None),
            ("ctrl + b", None),
            ("ctrl+ctrl+b", None),
            ("ctrl+x ctrl+k", None),
            (" ", None),
            ("", None),
        ] {
            assert_eq!(notation(key).as_deref(), want, "{key:?}");
        }
    }
}
