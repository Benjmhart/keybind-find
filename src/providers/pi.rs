//! pi (the coding agent): its default keys (`data/pi/`, its own tables: no command prints them) with the user's
//! `keybindings.json` laid over them. Which menu is open can't be read, so a key that works only in one is tagged
//! `[pi_context=…]`.

use super::opencode::{bind, stroke, tag};
use super::pinned;
use crate::sheet::{Sheet, Source};
use anyhow::Context as _;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const VERSION: &str = "1.12.0";

const DEFAULTS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/pi/1.12.0.toml"));

const MAX_FILE: u64 = 1 << 20;

/// Where an action works, by the start of its name; the rest work at the prompt.
const CONTEXTS: [(&str, &str); 12] = [
    ("app.models.", "models"),
    ("app.session.delete", "sessions"),
    ("app.session.rename", "sessions"),
    ("app.session.toggleNamedFilter", "sessions"),
    ("app.session.togglePath", "sessions"),
    ("app.session.toggleSort", "sessions"),
    ("app.thinking.save", "thinking"),
    ("app.tree.", "tree"),
    ("tui.altScreen.searchClose", "search"),
    ("tui.altScreen.searchNext", "search"),
    ("tui.altScreen.searchPrevious", "search"),
    ("tui.select.", "menu"),
];

/// The prompt's actions in the order pi tries them on a key, so the first that has it runs: binding a key doesn't take it
/// from its default action. `tui.altScreen.*` are there in fullscreen mode only.
const ORDER: [&str; 57] = [
    "tui.altScreen.search",
    "tui.altScreen.pageUp",
    "tui.altScreen.pageDown",
    "tui.altScreen.halfPageUp",
    "tui.altScreen.halfPageDown",
    "tui.altScreen.lineUp",
    "tui.altScreen.lineDown",
    "tui.altScreen.previousPrompt",
    "tui.altScreen.nextPrompt",
    "tui.altScreen.top",
    "tui.altScreen.bottom",
    "app.clipboard.pasteImage",
    "app.interrupt",
    "app.exit",
    "app.message.followUp",
    "app.clear",
    "app.suspend",
    "app.thinking.cycle",
    "app.model.cycleForward",
    "app.model.cycleBackward",
    "app.model.select",
    "app.tools.expand",
    "app.thinking.toggle",
    "app.editor.external",
    "app.message.copy",
    "app.message.dequeue",
    "app.session.new",
    "app.session.tree",
    "app.session.fork",
    "app.session.resume",
    UNUSED,
    "tui.editor.undo",
    "tui.input.tab",
    "tui.editor.deleteToLineEnd",
    "tui.editor.deleteToLineStart",
    "tui.editor.deleteWordBackward",
    "tui.editor.deleteWordForward",
    "tui.editor.deleteCharBackward",
    "tui.editor.deleteCharForward",
    "tui.editor.yank",
    "tui.editor.yankPop",
    "tui.editor.historyPrevious",
    "tui.editor.historyNext",
    "tui.editor.cursorLineStart",
    "tui.editor.cursorLineEnd",
    "tui.editor.cursorWordLeft",
    "tui.editor.cursorWordRight",
    "tui.input.newLine",
    "tui.input.submit",
    "tui.editor.cursorUp",
    "tui.editor.cursorDown",
    "tui.editor.cursorRight",
    "tui.editor.cursorLeft",
    "tui.editor.pageUp",
    "tui.editor.pageDown",
    "tui.editor.jumpForward",
    "tui.editor.jumpBackward",
];

/// A key of one of these goes straight to the editor, past the `is_handler` actions.
const HISTORY: [&str; 2] = ["tui.editor.historyPrevious", "tui.editor.historyNext"];

/// `app.` actions of the prompt that pi tries after looking for `HISTORY`.
fn is_handler(action: &str) -> bool {
    let first = ["app.clipboard.pasteImage", "app.interrupt", "app.exit"];
    action.starts_with("app.") && !first.contains(&action)
}

/// Tried before every action but the viewport's, wherever the focus is.
const DEBUG: &str = "ctrl+shift+d";

/// The editor swallows this action's key and does nothing with it.
const UNUSED: &str = "tui.input.copy";

/// Keys written in pi's code, which `keybindings.json` can't change.
const FIXED: [(&str, &str); 4] = [
    ("exclam", "Run a shell command (at the start of the prompt)"),
    ("slash", "Run a command (at the start of the prompt)"),
    ("at", "Mention a file"),
    (DEBUG, "Write a debug log"),
];

/// pi's key names besides letters, digits and symbols, in the only case it takes them.
const NAMES: [&str; 18] = [
    "clear",
    "escape",
    "esc",
    "enter",
    "return",
    "tab",
    "space",
    "backspace",
    "delete",
    "insert",
    "home",
    "end",
    "pageUp",
    "pageDown",
    "up",
    "down",
    "left",
    "right",
];

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

#[derive(Deserialize)]
struct Pinned {
    keys: BTreeMap<String, (Vec<String>, String)>,
    renamed: BTreeMap<String, String>,
}

pub fn sheet() -> anyhow::Result<(Sheet, Option<Source>)> {
    let dir = crate::context::agent_dir("pi");
    let own = |k: &str| std::env::var_os(k);
    let env = super::session_env(dir.as_deref(), &own);
    let cwd = dir
        .as_deref()
        .and_then(|d| std::fs::read_link(d.join("cwd")).ok());
    let read = |name: &str| match config_dir(&env, cwd.as_deref())
        .map(|d| super::read_capped(&d.join(name), MAX_FILE))
    {
        Some(Ok(text)) => text,
        Some(Err(e)) => {
            eprintln!("keybind-find: pi: {name}: {e}; leaving it out");
            None
        }
        None => None,
    };
    let fullscreen = fullscreen(read("settings.json").as_deref()).unwrap_or_else(|e| {
        eprintln!("keybind-find: pi: settings.json: {e}; taking pi to be in fullscreen mode");
        true
    });
    let (sheet, notes) = parse(read("keybindings.json").as_deref(), fullscreen)?;
    for note in notes {
        eprintln!("keybind-find: pi: {note}");
    }
    let version = dir.as_deref().and_then(|d| version(d, &env));
    Ok((
        sheet,
        Some(pinned::source_by_minor(VERSION, version.as_deref())),
    ))
}

/// `$PI_CODING_AGENT_DIR` (a relative one from `cwd`, the session's directory), else `~/.pi/agent`. `--agent-dir` can't be seen: pi writes its title over its arguments.
fn config_dir(env: Env, cwd: Option<&Path>) -> Option<PathBuf> {
    let home = || env("HOME").map(PathBuf::from);
    let Some(dir) = env("PI_CODING_AGENT_DIR").map(PathBuf::from) else {
        return Some(home()?.join(".pi/agent"));
    };
    match dir.strip_prefix("~") {
        Ok(rest) => Some(home()?.join(rest)),
        Err(_) => Some(cwd.unwrap_or(Path::new("")).join(dir)),
    }
}

/// The version in pi's `package.json`: beside a standalone build's executable, else (`node` runs it) above the `pi` on
/// the session's PATH. `pi --version` takes half a second.
fn version(dir: &Path, env: Env) -> Option<String> {
    #[derive(Deserialize)]
    struct Package {
        name: String,
        version: String,
    }
    let exe = std::fs::read_link(dir.join("exe")).ok();
    let on_path = || {
        let path = env("PATH")?;
        let pi = std::env::split_paths(&path)
            .map(|d| d.join("pi"))
            .find(|p| p.is_file())?;
        pi.canonicalize().ok()
    };
    let program = exe
        .filter(|e| e.file_name().is_some_and(|n| n == "pi"))
        .or_else(on_path)?;
    program.ancestors().skip(1).find_map(|d| {
        let text = super::read_capped(&d.join("package.json"), MAX_FILE).ok()??;
        let package = serde_json::from_str::<Package>(&text).ok()?;
        (package.name == "@earendil-works/pi-coding-agent").then_some(package.version)
    })
}

/// pi's mode by `settings.json`: fullscreen unless it says `regular`.
/// ponytail: a project's own `.pi/settings.json` and `--tui-mode` aren't read.
fn fullscreen(settings: Option<&str>) -> serde_json::Result<bool> {
    let settings: Value = serde_json::from_str(strip_bom(settings.unwrap_or("{}")))?;
    Ok(settings["tuiMode"] != "regular")
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The defaults with `config` (the text of `keybindings.json`) laid over them, and the notes for stderr.
fn parse(config: Option<&str>, fullscreen: bool) -> anyhow::Result<(Sheet, Vec<String>)> {
    let pinned: Pinned = toml::from_str(DEFAULTS).context("reading data/pi")?;
    let mut notes = Vec::new();
    let user: BTreeMap<String, Value> = match config.map(|t| serde_json::from_str(strip_bom(t))) {
        Some(Ok(user)) => user,
        Some(Err(e)) => {
            notes.push(format!("keybindings.json: {e}; showing the default keys"));
            BTreeMap::new()
        }
        None => BTreeMap::new(),
    };
    let mut keys = BTreeMap::new();
    for (action, (defaults, _)) in &pinned.keys {
        let list: Option<Vec<String>> = defaults.iter().map(|k| notation(k)).collect();
        keys.insert(
            action.as_str(),
            list.with_context(|| format!("data/pi: {action}"))?,
        );
    }
    let mut left_out = Vec::new();
    for (name, value) in &user {
        let action = match pinned.renamed.get(name) {
            // An old name doesn't count beside the new one.
            Some(new) if user.contains_key(new) => continue,
            Some(new) => new,
            None => name,
        };
        let Some(list) = keys.get_mut(action.as_str()) else {
            if name != "$schema" {
                left_out.push(format!("action {name:?}"));
            }
            continue;
        };
        // The keys replace the action's defaults, unless pi can't read one of them.
        match keys_of(value) {
            Some(own) => *list = own,
            None => left_out.push(format!("{name} = {value}")),
        }
    }
    if !left_out.is_empty() {
        notes.push(format!(
            "leaving out keybindings.json entries keybind-find doesn't know or pi can't read: {}",
            left_out.join(", ")
        ));
    }
    let mut sheet = Sheet {
        title: "pi".into(),
        provider: "pi".into(),
        binds: BTreeMap::new(),
    };
    // At the prompt a key runs the first action that has it; ctrl+d exits only from an empty prompt.
    let has = |action: &str, key: &String| keys.get(action).is_some_and(|l| l.contains(key));
    let taken = |action: &str, key: &String| {
        if key == DEBUG && !action.starts_with("tui.altScreen.") {
            return true;
        }
        let Some(place) = ORDER.iter().position(|a| *a == action) else {
            return false;
        };
        let history = HISTORY.iter().any(|a| has(a, key));
        let tried = |a: &str| listed(a, fullscreen) && !(history && is_handler(a));
        let mut earlier = ORDER[..place].iter().filter(|a| **a != "app.exit");
        !tried(action) || earlier.any(|a| tried(a) && has(a, key))
    };
    for (&action, list) in &keys {
        if action == UNUSED || !listed(action, fullscreen) {
            continue;
        }
        let context = CONTEXTS.iter().find(|(start, _)| action.starts_with(start));
        let when = tag("pi_context", context.map_or("", |(_, c)| c))?;
        let parts: Vec<&str> = action.split('.').collect();
        for key in list.iter().filter(|k| !taken(action, k)) {
            // `app.clear` is of `app`, `app.tree.filter.all` of `tree`.
            let category = parts[parts.len().min(3) - 2];
            let desc = &pinned.keys[action].1;
            let binds = sheet.binds.entry(category.into()).or_default();
            binds.push(bind(key.clone(), desc, action, when.clone()));
        }
    }
    let fixed = FIXED.map(|(key, desc)| bind(key.into(), desc, "", BTreeMap::new()));
    sheet.binds.insert("fixed".into(), fixed.into());
    Ok((sheet, notes))
}

/// Whether pi looks at the action's keys in this mode.
fn listed(action: &str, fullscreen: bool) -> bool {
    fullscreen || !action.starts_with("tui.altScreen.")
}

/// A key or a list of keys, less those no key press sends; `None` when pi would skip the whole value.
fn keys_of(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array().map_or(std::slice::from_ref(value), |a| a);
    let keys: Option<Vec<String>> = items.iter().map(|v| notation(v.as_str()?)).collect();
    let mut seen = BTreeSet::new();
    let mut keys = keys?;
    keys.retain(|k| !k.is_empty() && seen.insert(k.clone()));
    Some(keys)
}

/// A key of `keybindings.json` in key notation; `None` for one pi can't read. Empty for one it reads but that no key
/// press matches: `clear`, and escape with a modifier.
fn notation(key: &str) -> Option<String> {
    let mut rest = key;
    let mut mods = Vec::new();
    while let Some((m, after)) = ["ctrl", "shift", "alt", "super"]
        .iter()
        .find_map(|m| Some((*m, rest.strip_prefix(m)?.strip_prefix('+')?)))
    {
        if mods.contains(&m) {
            return None;
        }
        mods.push(m);
        rest = after;
    }
    let mut chars = rest.chars();
    let known = match (chars.next(), chars.next()) {
        (Some(c), None) => !c.is_ascii_uppercase() && c != '"' && c != ' ',
        _ => {
            let f = rest.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
            NAMES.contains(&rest)
                || f.is_some_and(|n| (1..=12).contains(&n) && rest == format!("f{n}"))
        }
    };
    match rest {
        _ if !known => None,
        "clear" => Some(String::new()),
        "escape" | "esc" if !mods.is_empty() => Some(String::new()),
        _ => stroke(&mods, rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Bind;

    const CONFIG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pi/keybindings.json"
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
        pinned::assert_data("pi", &format!("{VERSION}.toml"));
        let pinned: Pinned = toml::from_str(DEFAULTS).unwrap();
        let (sheet, notes) = parse(None, true).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        // Every action is in one context or has its place at the prompt, and no name is of another version.
        for action in pinned.keys.keys().filter(|a| *a != UNUSED) {
            let tagged = CONTEXTS.iter().any(|(start, _)| action.starts_with(start));
            assert_ne!(tagged, ORDER.contains(&action.as_str()), "{action}");
        }
        for name in ORDER
            .into_iter()
            .chain(pinned.renamed.values().map(String::as_str))
        {
            assert!(pinned.keys.contains_key(name), "{name}");
        }
        for (start, context) in CONTEXTS {
            let binds: Vec<&Bind> = all(&sheet)
                .filter(|b| b.action.starts_with(start))
                .collect();
            assert!(!binds.is_empty(), "{start}");
            for b in binds {
                assert_eq!(b.when, tag("pi_context", context).unwrap(), "{b:?}");
            }
        }
        assert_eq!(
            find(&sheet, "tui.editor.jumpForward"),
            ["ctrl+bracketright"]
        );
        assert_eq!(find(&sheet, "app.model.cycleBackward"), ["ctrl+shift+p"]);
        // Both, by whether the prompt is empty.
        assert_eq!(find(&sheet, "app.exit"), ["ctrl+d"]);
        assert_eq!(
            find(&sheet, "tui.editor.deleteCharForward"),
            ["Delete", "shift+Delete", "ctrl+d"]
        );
        for (category, action) in [
            ("app", "app.clear"),
            ("tree", "app.tree.filter.all"),
            ("editor", "tui.editor.yank"),
        ] {
            assert!(
                sheet.binds[category].iter().any(|b| b.action == action),
                "{action}"
            );
        }
        for b in all(&sheet) {
            assert!(b.key.parse::<keybind_find_sheet::Key>().is_ok(), "{b:?}");
        }
    }

    #[test]
    fn fullscreen_takes_the_page_keys() {
        for (settings, page_up, viewport) in [
            (None, vec!["ctrl+Prior"], vec!["Prior"]),
            (
                Some(r#"{"tuiMode": "regular"}"#),
                vec!["Prior", "ctrl+Prior"],
                vec![],
            ),
        ] {
            let (sheet, _) = parse(None, fullscreen(settings).unwrap()).unwrap();
            assert_eq!(find(&sheet, "tui.editor.pageUp"), page_up);
            assert_eq!(find(&sheet, "tui.altScreen.pageUp"), viewport);
        }
    }

    #[test]
    fn the_users_file_replaces_an_actions_keys() {
        let (sheet, notes) = parse(Some(CONFIG), true).unwrap();
        assert_eq!(find(&sheet, "app.session.new"), ["ctrl+n"]);
        // ctrl+t still toggles thinking, which pi tries first.
        assert_eq!(find(&sheet, "app.session.tree"), ["F2"]);
        assert_eq!(find(&sheet, "app.thinking.toggle"), ["ctrl+t"]);
        assert!(find(&sheet, "app.model.select").is_empty());
        // An old name counts, unless the new one is there too.
        assert_eq!(find(&sheet, "app.model.cycleForward"), ["alt+m"]);
        assert_eq!(find(&sheet, "tui.editor.undo"), ["ctrl+shift+minus"]);
        // One bad key and the action keeps its defaults.
        assert_eq!(find(&sheet, "tui.editor.pageUp"), ["ctrl+Prior"]);
        assert_eq!(find(&sheet, "app.tools.expand"), ["ctrl+o"]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        for what in ["\"no.such\"", "tui.editor.pageUp", "app.tools.expand"] {
            assert!(notes[0].contains(what), "{what}: {notes:?}");
        }
        for bad in ["{", "[]", "// c\n{}"] {
            let (sheet, notes) = parse(Some(bad), true).unwrap();
            assert_eq!(
                (find(&sheet, "app.clear"), notes.len()),
                (vec!["ctrl+c"], 1),
                "{bad}"
            );
        }
        let bom = "\u{feff}{\"app.clear\": \"f1\"}";
        assert_eq!(
            find(&parse(Some(bom), true).unwrap().0, "app.clear"),
            ["F1"]
        );
    }

    #[test]
    fn a_key_runs_the_action_pi_tries_first() {
        let runs = |config: &str, key: &str| {
            let (sheet, notes) = parse(Some(config), true).unwrap();
            assert!(notes.is_empty(), "{notes:?}");
            let prompt = all(&sheet).filter(|b| b.key == key && b.when.is_empty());
            prompt.map(|b| b.action.clone()).collect::<Vec<_>>()
        };
        let history = |key: &str| format!(r#"{{"tui.editor.historyPrevious": "{key}"}}"#);
        assert_eq!(
            runs(&history("ctrl+p"), "ctrl+p"),
            ["tui.editor.historyPrevious"]
        );
        assert_eq!(runs(&history("up"), "Up"), ["tui.editor.historyPrevious"]);
        assert_eq!(
            runs(&history("ctrl+k"), "ctrl+k"),
            ["tui.editor.deleteToLineEnd"]
        );
        // The editor swallows it.
        assert!(runs(&history("ctrl+c"), "ctrl+c").is_empty());
        // pi's debug key; `""` is the action of a fixed key.
        assert_eq!(
            runs(r#"{"app.session.new": "ctrl+shift+d"}"#, "ctrl+shift+d"),
            [""]
        );
        // Keys no press sends still replace the defaults; a repeated key is one.
        assert!(runs(r#"{"app.tools.expand": ["f5", "clear"]}"#, "ctrl+o").is_empty());
        let twice = r#"{"app.session.new": ["f5", "f5"]}"#;
        assert_eq!(runs(twice, "F5"), ["app.session.new"]);
    }

    #[test]
    fn keys_are_read_as_pi_reads_them() {
        for (key, want) in [
            ("shift+ctrl+p", Some("ctrl+shift+p")),
            ("ctrl++", Some("ctrl+plus")),
            ("ctrl+-", Some("ctrl+minus")),
            ("super+pageDown", Some("super+Next")),
            ("?", Some("question")),
            ("f12", Some("F12")),
            ("ctrl+clear", Some("")),
            ("shift+esc", Some("")),
            ("f13", None),
            ("f01", None),
            ("pagedown", None),
            ("K", None),
            ("\"", None),
            ("ctrl+ctrl+a", None),
            ("meta+a", None),
            ("ctrl+", None),
            ("", None),
        ] {
            assert_eq!(notation(key).as_deref(), want, "{key:?}");
        }
    }

    #[test]
    fn the_sessions_environment_finds_its_files() {
        let env = |set: &'static [(&str, &str)]| {
            move |k: &str| {
                set.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        for (set, want) in [
            (&[("HOME", "/h")][..], "/h/.pi/agent"),
            (&[("HOME", "/h"), ("PI_CODING_AGENT_DIR", "~/p")], "/h/p"),
            (&[("PI_CODING_AGENT_DIR", "/p")], "/p"),
            (&[("PI_CODING_AGENT_DIR", ".p")], "/w/.p"),
        ] {
            assert_eq!(
                config_dir(&env(set), Some(Path::new("/w"))).unwrap(),
                Path::new(want)
            );
        }
        // npm's layout: `pi` on the PATH links into the package.
        let dir = crate::test_tmp().join(format!("kbf-pi-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pkg/dist")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("pkg/dist/cli.js"), "").unwrap();
        std::os::unix::fs::symlink("../pkg/dist/cli.js", dir.join("bin/pi")).unwrap();
        std::os::unix::fs::symlink("/usr/bin/node", dir.join("exe")).unwrap();
        let path = |k: &str| (k == "PATH").then(|| dir.join("bin").into());
        let none = version(&dir, &path);
        let package = r#"{"name": "@earendil-works/pi-coding-agent", "version": "1.5.2"}"#;
        std::fs::write(dir.join("pkg/package.json"), package).unwrap();
        let found = version(&dir, &path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((none, found.as_deref()), (None, Some("1.5.2")));
    }
}
