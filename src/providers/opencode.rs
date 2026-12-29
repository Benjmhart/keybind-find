//! opencode 2: its default keys (`data/opencode/`, its own table: no command prints them) with `keybinds` of the user's
//! `cli.json` laid over them. Which dialog is open can't be read, so a key that works only in one is tagged
//! `[opencode_context=…]`.

use super::herdr::punctuation;
use super::micro::strip_jsonc;
use super::pinned::{self, parse_version};
use crate::sheet::{chord, Bind, Name, Sheet, Source, Values};
use anyhow::Context as _;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const VERSION: &str = "2.7.0";

const DEFAULTS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/opencode/2.7.0.toml"
));

const MAX_FILE: u64 = 1 << 20;

/// Actions in the table that no code of 2.7.0 runs (`app.clear`: only `opencode mini`'s; `which-key.*` too): a key does
/// nothing. Some have no default key, but a file may still bind them.
const UNUSED: [&str; 14] = [
    "app.clear",
    "app.scrap",
    "diff.collapse",
    "diff.expand",
    "diff.expand_all",
    "diff.switch_focus",
    "diff.toggle",
    "model.dialog.usage",
    "session.child.next",
    "session.child.previous",
    "session.share",
    "session.tab.history.back",
    "session.tab.history.forward",
    "session.unshare",
];

/// Where an action works, by the start of its name; the rest work at the prompt or in the session behind it.
const CONTEXTS: [(&str, &str); 14] = [
    ("composer.", "composer"),
    ("dialog.", "dialog"),
    ("diff.", "diff"),
    ("media.pip.", "picture_in_picture"),
    ("model.dialog.", "dialog"),
    ("permission.", "permission"),
    ("plugins.toggle", "dialog"),
    ("prompt.autocomplete.", "autocomplete"),
    ("queued_prompt.", "dialog"),
    ("session.delete", "dialog"),
    ("session.parent", "subagent"),
    ("session.pin.", "dialog"),
    ("session.side.", "side_thread"),
    ("stash.delete", "dialog"),
];

/// Keys written in opencode's code, which `cli.json` can't change.
const FIXED: [(&str, &str, &str); 5] = [
    ("exclam", "Run a shell command (in an empty prompt)", ""),
    ("slash", "Run a command (at the start of the prompt)", ""),
    ("at", "Mention a file or agent", ""),
    ("Escape", "Close dialog", "dialog"),
    ("ctrl+c", "Close dialog", "dialog"),
];

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// The parts of `cli.json` that decide its keys.
/// ponytail: opencode reads none of a file with a value of the wrong type anywhere; here only these parts are checked.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Config {
    keybinds: BTreeMap<String, Value>,
    tabs: Tabs,
    experimental: BTreeMap<String, Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tabs {
    mode: Option<String>,
    enabled: Option<bool>,
}

pub fn sheet() -> anyhow::Result<(Sheet, Option<Source>)> {
    let dir = crate::context::agent_dir("opencode");
    let own = |k: &str| std::env::var_os(k);
    let env = super::session_env(dir.as_deref(), &own);
    let text = match config_file(&env).map(|p| super::read_capped(&p, MAX_FILE)) {
        Some(Ok(text)) => text,
        Some(Err(e)) => {
            eprintln!("keybind-find: opencode: cli.json: {e}; showing the default keys");
            None
        }
        None => None,
    };
    let (sheet, notes) = parse(text.as_deref(), &env)?;
    for note in notes {
        eprintln!("keybind-find: opencode: {note}");
    }
    let version = dir.as_deref().and_then(npm_version);
    Ok((sheet, Some(source(version.as_deref()))))
}

/// `cli.json` in `$OPENCODE_CONFIG_DIR`, else in `opencode/` of `$XDG_CONFIG_HOME`, else of `~/.config`.
fn config_file(env: Env) -> Option<PathBuf> {
    if let Some(dir) = env("OPENCODE_CONFIG_DIR") {
        return Some(PathBuf::from(dir).join("cli.json"));
    }
    let home = || Some(PathBuf::from(env("HOME")?).join(".config"));
    let config = env("XDG_CONFIG_HOME").map(PathBuf::from).or_else(home)?;
    Some(config.join("opencode/cli.json"))
}

/// An npm install's version, from its package's `package.json` (the session at `dir` runs `<package>/bin/opencode.exe`).
/// Another install's isn't checked: `opencode --version` takes over half a second, on every press.
fn npm_version(dir: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Package {
        version: String,
    }
    let exe = std::fs::read_link(dir.join("exe")).ok()?;
    let package = exe.parent()?.parent()?.join("package.json");
    let text = super::read_capped(&package, MAX_FILE).ok()??;
    let version = serde_json::from_str::<Package>(&text).ok()?.version;
    parse_version(&version).map(|_| version)
}

/// Its keys change in a few places at most between patch releases, so another major or minor version is a mismatch.
fn source(installed: Option<&str>) -> Source {
    let Some(installed) = installed else {
        return Source::unchecked(VERSION);
    };
    let minor = |v: &str| parse_version(v).map(|p| p.into_iter().take(2).collect::<Vec<_>>());
    pinned::source(VERSION, Some(installed), minor(installed) != minor(VERSION))
}

/// The defaults with `config` (the text of `cli.json`), then `$OPENCODE_CLI_CONFIG_CONTENT`, laid over them, and the
/// notes for stderr.
fn parse(config: Option<&str>, env: Env) -> anyhow::Result<(Sheet, Vec<String>)> {
    let defaults: BTreeMap<String, (String, String)> =
        toml::from_str(DEFAULTS).context("reading data/opencode")?;
    let mut notes = Vec::new();
    let content = env("OPENCODE_CLI_CONFIG_CONTENT").and_then(|c| c.into_string().ok());
    let mut user = Config::default();
    for (name, text) in [
        ("cli.json", config),
        ("OPENCODE_CLI_CONFIG_CONTENT", content.as_deref()),
    ] {
        let Some(text) = text else { continue };
        match read_config(text, &defaults) {
            Ok(c) => {
                user.keybinds.extend(c.keybinds);
                user.experimental.extend(c.experimental);
                // `enabled` is the old name of `mode`, whichever of the two texts has it.
                let old = c.tabs.enabled.map(|on| if on { "on" } else { "off" });
                let mode = c.tabs.mode.or(old.map(Into::into));
                user.tabs.mode = mode.or(user.tabs.mode);
            }
            Err(e) => notes.push(format!("{name}: {e:#}; leaving it out, as opencode does")),
        }
    }
    let mut left_out: Vec<String> = user
        .keybinds
        .keys()
        .filter(|k| !defaults.contains_key(*k))
        .map(|k| format!("action {k:?}"))
        .collect();
    // An action's own keys replace its defaults.
    let value = |action: &str, default: &str| match user.keybinds.get(action) {
        Some(v) => v.clone(),
        None => Value::from(default),
    };
    let leader = defaults
        .get("leader")
        .and_then(|(keys, _)| keys_of(&value("leader", keys), None).into_iter().next())
        .and_then(Result::ok);
    let tabs = tabs_on(user.tabs.mode.as_deref(), env);
    let find = user.experimental.get("session-find") == Some(&Value::Bool(true));
    let mut sheet = Sheet {
        title: "opencode".into(),
        provider: "opencode".into(),
        binds: BTreeMap::new(),
    };
    for (action, (keys, desc)) in &defaults {
        let other_slots = if tabs {
            "session.quick_switch."
        } else {
            "session.tab."
        };
        if action == "leader"
            || action.starts_with(other_slots)
            || action.starts_with("which-key.")
            || UNUSED.contains(&action.as_str())
            || (action == "session.find" && !find)
        {
            continue;
        }
        let when = when(action)?;
        for key in keys_of(&value(action, keys), leader.as_deref()) {
            match key {
                Ok(key) => {
                    let category = action.split('.').next().unwrap_or(action);
                    let list = sheet.binds.entry(category.into()).or_default();
                    list.push(bind(key, desc, action, when.clone()));
                }
                Err(key) if user.keybinds.contains_key(action) => {
                    left_out.push(format!("key {key:?}"));
                }
                // A default of an unbound leader.
                Err(_) => {}
            }
        }
    }
    let fixed: anyhow::Result<Vec<Bind>> = FIXED
        .iter()
        .map(|(key, desc, context)| Ok(bind((*key).into(), desc, "", tag(context)?)))
        .collect();
    sheet.binds.insert("fixed".into(), fixed?);
    if !left_out.is_empty() {
        notes.push(format!(
            "leaving out keybinds keybind-find doesn't know or opencode can't read: {}",
            left_out.join(", ")
        ));
    }
    Ok((sheet, notes))
}

/// `text` as opencode reads it: JSON with comments and trailing commas, none of it used when a key's value has the
/// wrong type.
fn read_config(
    text: &str,
    defaults: &BTreeMap<String, (String, String)>,
) -> anyhow::Result<Config> {
    let config: Config = serde_json::from_str(&strip_jsonc(text))?;
    for (action, value) in &config.keybinds {
        let items = value.as_array().map_or(std::slice::from_ref(value), |a| a);
        let typed = |v: &Value| match v {
            Value::String(_) => true,
            Value::Object(o) => match o.get("key").unwrap_or(v) {
                Value::String(_) => true,
                stroke => stroke["name"].is_string(),
            },
            _ => false,
        };
        let off = *value == Value::Bool(false);
        if defaults.contains_key(action) && !off && !items.iter().all(typed) {
            anyhow::bail!("{action}: not a key");
        }
    }
    Ok(config)
}

/// Whether the session has tabs, whose keys (`<leader>1`) replace the pinned sessions': by default everywhere but in
/// herdr, which has its own.
fn tabs_on(mode: Option<&str>, env: Env) -> bool {
    match mode {
        Some("on") => true,
        Some("off") => false,
        _ => env("HERDR_ENV").is_none_or(|v| v != "1") && env("HC_TERMINAL_ID").is_none(),
    }
}

fn bind(key: String, desc: &str, action: &str, when: BTreeMap<Name, Values>) -> Bind {
    Bind {
        key,
        desc: desc.into(),
        action: action.into(),
        when,
        run: Vec::new(),
    }
}

/// `[opencode_context=dialog]` for an action that works only there.
fn when(action: &str) -> anyhow::Result<BTreeMap<Name, Values>> {
    // `diff.open` opens the viewer, from the prompt.
    let context = CONTEXTS
        .iter()
        .find(|(start, _)| action != "diff.open" && action.starts_with(start));
    tag(context.map_or("", |(_, c)| c))
}

fn tag(context: &str) -> anyhow::Result<BTreeMap<Name, Values>> {
    if context.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(BTreeMap::from([(
        "opencode_context".parse()?,
        Values::from(context.parse::<Name>()?),
    )]))
}

/// The keys of a `keybinds` value in key notation, each that can't be read as an `Err` of its text. `false` and
/// `"none"` have none; `leader` is what `<leader>` stands for.
fn keys_of(value: &Value, leader: Option<&str>) -> Vec<Result<String, String>> {
    match value {
        Value::Array(items) => items.iter().flat_map(|v| keys_of(v, leader)).collect(),
        Value::String(s) if s == "none" => vec![],
        // opencode reads none of a list with an empty entry (`f1,`).
        Value::String(s) if s.contains(',') && s.split(',').any(|k| k.trim().is_empty()) => {
            vec![Err(s.clone())]
        }
        Value::String(s) => s
            .split(',')
            .map(|k| sequence(k.trim(), leader).ok_or_else(|| k.trim().to_string()))
            .collect(),
        Value::Object(o) => match o.get("key") {
            Some(key) => keys_of(key, leader),
            None => {
                let mut mods = vec!["ctrl", "shift", "meta", "super", "hyper"];
                mods.retain(|m| o.get(*m).and_then(Value::as_bool) == Some(true));
                let name = o.get("name").and_then(Value::as_str).unwrap_or_default();
                vec![stroke(&mods, name).ok_or_else(|| name.to_string())]
            }
        },
        _ => vec![],
    }
}

/// A key string as opencode's parser (@opentui/keymap 0.9.18) reads it: strokes written together (`gg`,
/// `<leader>left`), so a space is the space key, and a string with both a space and a `+` is one stroke.
fn sequence(keys: &str, leader: Option<&str>) -> Option<String> {
    let lower = keys.to_ascii_lowercase();
    if lower.contains('+') && lower.contains(char::is_whitespace) {
        let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
        let name = parts.pop()?;
        return stroke(&parts, name);
    }
    let mut rest = lower.as_str();
    let mut strokes = Vec::new();
    while !rest.is_empty() {
        if let Some((token, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
            strokes.push(leader.filter(|_| token == "leader")?.to_string());
            rest = after;
            continue;
        }
        let mut mods = Vec::new();
        while let Some((m, after)) = MODS
            .iter()
            .find_map(|m| Some((*m, rest.strip_prefix(m)?.strip_prefix('+')?)))
        {
            mods.push(m);
            rest = after;
        }
        let len = named_length(rest).or_else(|| rest.chars().next().map(char::len_utf8))?;
        strokes.push(stroke(&mods, &rest[..len])?);
        rest = &rest[len..];
    }
    (!strokes.is_empty()).then(|| strokes.join(" "))
}

const MODS: [&str; 8] = [
    "ctrl", "control", "shift", "meta", "alt", "option", "super", "hyper",
];

/// The length of the key name `s` starts with, the longest that fits: `f1`–`f99`, one of `NAMES`, or one that `stroke`
/// refuses (`UNSENT`, a bare modifier).
fn named_length(s: &str) -> Option<usize> {
    let digits = s.strip_prefix('f').map_or(0, |r| {
        r.bytes().take(2).take_while(u8::is_ascii_digit).count()
    });
    if digits > 0 {
        return Some(1 + digits);
    }
    let names = NAMES.iter().map(|(n, _)| n).chain(&MODS).chain(&UNSENT);
    names.filter(|n| s.starts_with(**n)).map(|n| n.len()).max()
}

/// opencode's key names and their keysyms (`enter`, `esc`, `pgup` and `pgdown` are its aliases).
const NAMES: [(&str, &str); 61] = [
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("escape", "Escape"),
    ("esc", "Escape"),
    ("return", "Return"),
    ("enter", "Return"),
    ("tab", "Tab"),
    ("backspace", "BackSpace"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "Prior"),
    ("pgup", "Prior"),
    ("pagedown", "Next"),
    ("pgdown", "Next"),
    ("space", "space"),
    ("lt", "less"),
    ("gt", "greater"),
    ("plus", "plus"),
    ("minus", "minus"),
    ("equal", "equal"),
    ("comma", "comma"),
    ("period", "period"),
    ("slash", "slash"),
    ("backslash", "backslash"),
    ("semicolon", "semicolon"),
    ("quote", "apostrophe"),
    ("backquote", "grave"),
    ("leftbracket", "bracketleft"),
    ("rightbracket", "bracketright"),
    ("kpenter", "KP_Enter"),
    ("kphome", "KP_Home"),
    ("kpend", "KP_End"),
    ("kppageup", "KP_Prior"),
    ("kppagedown", "KP_Next"),
    ("kpdecimal", "KP_Decimal"),
    ("kpdivide", "KP_Divide"),
    ("kpmultiply", "KP_Multiply"),
    ("kpminus", "KP_Subtract"),
    ("kpplus", "KP_Add"),
    ("kpequal", "KP_Equal"),
    ("kpseparator", "KP_Separator"),
    ("kpleft", "KP_Left"),
    ("kpright", "KP_Right"),
    ("kpup", "KP_Up"),
    ("kpdown", "KP_Down"),
    ("kpinsert", "KP_Insert"),
    ("kpdelete", "KP_Delete"),
    ("kp0", "KP_0"),
    ("kp1", "KP_1"),
    ("kp2", "KP_2"),
    ("kp3", "KP_3"),
    ("kp4", "KP_4"),
    ("kp5", "KP_5"),
    ("kp6", "KP_6"),
    ("kp7", "KP_7"),
    ("kp8", "KP_8"),
    ("kp9", "KP_9"),
];

/// opencode's other key names, whole keys to its parser too, which keybind-find doesn't list.
const UNSENT: [&str; 36] = [
    "clear",
    "linefeed",
    "capslock",
    "numlock",
    "scrolllock",
    "printscreen",
    "pause",
    "menu",
    "apps",
    "mediaplay",
    "mediapause",
    "mediaplaypause",
    "mediareverse",
    "mediastop",
    "mediafastforward",
    "mediarewind",
    "medianext",
    "mediaprev",
    "mediarecord",
    "volumedown",
    "volumeup",
    "mute",
    "leftshift",
    "leftctrl",
    "leftalt",
    "leftsuper",
    "lefthyper",
    "leftmeta",
    "rightshift",
    "rightctrl",
    "rightalt",
    "rightsuper",
    "righthyper",
    "rightmeta",
    "iso_level3_shift",
    "iso_level5_shift",
];

fn stroke(mods: &[&str], name: &str) -> Option<String> {
    let mods: Option<Vec<&str>> = mods
        .iter()
        .map(|m| match *m {
            "ctrl" | "control" => Some("ctrl"),
            "meta" | "alt" | "option" => Some("alt"),
            "shift" | "super" | "hyper" => Some(*m),
            _ => None,
        })
        .collect();
    let name = name.to_ascii_lowercase();
    let mut chars = name.chars();
    let keysym = match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => name,
        (Some(' '), None) => "space".into(),
        (Some('+'), None) => "plus".into(),
        (Some(c), None) => punctuation(c)?.into(),
        (Some('f'), Some(d)) if d.is_ascii_digit() => name.to_ascii_uppercase(),
        _ => NAMES.iter().find(|(n, _)| *n == name)?.1.into(),
    };
    Some(chord(&mods?, &keysym))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/opencode/cli.json"
    ));

    fn no_env(_: &str) -> Option<OsString> {
        None
    }

    fn all(sheet: &Sheet) -> impl Iterator<Item = &Bind> {
        sheet.binds.values().flatten()
    }

    fn find<'a>(sheet: &'a Sheet, action: &str) -> Vec<&'a str> {
        let binds = all(sheet).filter(|b| b.action == action);
        binds.map(|b| b.key.as_str()).collect()
    }

    #[test]
    fn the_defaults_are_whole_and_tagged() {
        pinned::assert_data("opencode", &format!("{VERSION}.toml"));
        let (sheet, notes) = parse(None, &no_env).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        // Every key that isn't "none" is read: an unread default is dropped without a note.
        let defaults: BTreeMap<String, (String, String)> = toml::from_str(DEFAULTS).unwrap();
        for (action, (keys, _)) in &defaults {
            for key in keys_of(&Value::from(keys.as_str()), Some("ctrl+x")) {
                assert!(key.is_ok(), "{action}: {key:?}");
            }
        }
        assert_eq!(find(&sheet, "app.exit"), ["ctrl+c", "ctrl+d", "ctrl+x q"]);
        assert_eq!(find(&sheet, "diff.first"), ["g g", "Home"]);
        assert_eq!(find(&sheet, "terminal.close"), ["ctrl+x Up"]);
        assert_eq!(find(&sheet, "prompt.paste"), ["ctrl+v"]);
        assert_eq!(
            find(&sheet, "session.page.up"),
            ["Prior", "ctrl+alt+b", "KP_Prior"]
        );
        for unlisted in [
            "leader",
            "app.debug",
            "app.clear",
            "which-key.toggle",
            "session.find",
        ] {
            assert!(find(&sheet, unlisted).is_empty(), "{unlisted}");
        }
        assert_eq!(when("diff.open").unwrap(), BTreeMap::new());
        for (start, context) in CONTEXTS {
            assert!(
                defaults.keys().any(|a| a.starts_with(start)),
                "{start}: no such action"
            );
            for b in all(&sheet).filter(|b| b.action.starts_with(start)) {
                assert_eq!(b.when, tag(context).unwrap(), "{b:?}");
            }
        }
        for unused in UNUSED {
            assert!(defaults.contains_key(unused), "{unused}");
        }
        for b in all(&sheet) {
            assert!(b.key.parse::<keybind_find_sheet::Key>().is_ok(), "{b:?}");
        }
    }

    #[test]
    fn the_users_file_replaces_an_actions_keys() {
        let (sheet, notes) = parse(Some(CONFIG), &no_env).unwrap();
        // The leader is the user's, in the defaults too; an action's own keys are its only ones.
        assert_eq!(find(&sheet, "session.new"), ["ctrl+o n"]);
        assert_eq!(find(&sheet, "session.list"), ["alt+l", "ctrl+o Return"]);
        for unbound in ["model.list", "agent.list"] {
            assert!(find(&sheet, unbound).is_empty(), "{unbound}");
        }
        // An array, a stroke, a binding object; an action without a default key.
        assert_eq!(find(&sheet, "command.palette.show"), ["F1", "ctrl+alt+p"]);
        assert_eq!(find(&sheet, "help.show"), ["F2"]);
        // What can't be read is named in one note.
        assert_eq!(notes.len(), 1, "{notes:?}");
        for what in ["\"no.such\"", "\"ctrl+a ctrl+b\""] {
            assert!(notes[0].contains(what), "{what}: {notes:?}");
        }
    }

    #[test]
    fn an_invalid_file_shows_the_defaults() {
        for bad in [
            "{",
            r#"{"keybinds": {"help.show": "f1", "app.exit": 5}}"#,
            r#"{"keybinds": {"help.show": "f1", "app.exit": true}}"#,
            r#"{"keybinds": {"help.show": "f1"}, "tabs": 1}"#,
        ] {
            let (sheet, notes) = parse(Some(bad), &no_env).unwrap();
            assert!(find(&sheet, "help.show").is_empty(), "{bad}");
            assert_eq!(find(&sheet, "session.new"), ["ctrl+x n"]);
            assert_eq!(notes.len(), 1, "{bad}: {notes:?}");
        }
        // Without a leader, its keys are gone.
        let off = r#"{"keybinds": {"leader": "none"}}"#;
        let (sheet, notes) = parse(Some(off), &no_env).unwrap();
        assert!(find(&sheet, "session.new").is_empty() && notes.is_empty());
    }

    #[test]
    fn the_environment_decides_too() {
        let env = |set: &'static [(&str, &str)]| {
            move |k: &str| {
                let v = set.iter().find(|(n, _)| *n == k)?;
                Some(OsString::from(v.1))
            }
        };
        let content = env(&[(
            "OPENCODE_CLI_CONFIG_CONTENT",
            r#"{"keybinds": {"session.list": "f5"}}"#,
        )]);
        let (sheet, _) = parse(Some(CONFIG), &content).unwrap();
        assert_eq!(find(&sheet, "session.list"), ["F5"]);
        assert_eq!(find(&sheet, "session.new"), ["ctrl+o n"]);
        // Tabs have the number keys, except in herdr, or as the file says.
        let slots = |config, env: Env| {
            let (sheet, _) = parse(config, env).unwrap();
            let on = |a| !find(&sheet, a).is_empty();
            (on("session.tab.select.1"), on("session.quick_switch.1"))
        };
        let herdr = env(&[("HERDR_ENV", "1")]);
        assert_eq!(slots(None, &no_env), (true, false));
        assert_eq!(slots(None, &herdr), (false, true));
        let on = Some(r#"{"tabs": {"mode": "on"}}"#);
        assert_eq!(slots(on, &herdr), (true, false));
        let off = Some(r#"{"tabs": {"enabled": false}}"#);
        assert_eq!(slots(off, &no_env), (false, true));
        let content = env(&[(
            "OPENCODE_CLI_CONFIG_CONTENT",
            r#"{"tabs": {"enabled": false}}"#,
        )]);
        assert_eq!(slots(on, &content), (false, true));
        let find_on = Some(r#"{"experimental": {"session-find": true}}"#);
        let (sheet, _) = parse(find_on, &no_env).unwrap();
        assert_eq!(find(&sheet, "session.find"), ["ctrl+x f", "super+f"]);

        let path = |env: Env| config_file(env).unwrap();
        assert_eq!(
            path(&env(&[("HOME", "/h")])),
            Path::new("/h/.config/opencode/cli.json")
        );
        assert_eq!(
            path(&env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/c")])),
            Path::new("/c/opencode/cli.json")
        );
        assert_eq!(
            path(&env(&[
                ("XDG_CONFIG_HOME", "/c"),
                ("OPENCODE_CONFIG_DIR", "/o")
            ])),
            Path::new("/o/cli.json")
        );
    }

    #[test]
    fn an_npm_installs_version_is_read() {
        let dir = crate::test_tmp().join(format!("kbf-opencode-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::os::unix::fs::symlink(dir.join("bin/opencode.exe"), dir.join("exe")).unwrap();
        let none = npm_version(&dir);
        std::fs::write(dir.join("package.json"), r#"{"version": "1.19.6"}"#).unwrap();
        let v = npm_version(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((none, v.as_deref()), (None, Some("1.19.6")));
        assert!(source(v.as_deref()).mismatch);
        assert!(!source(Some("2.7.3")).mismatch);
        assert!(!source(None).checked);
    }

    /// As @opentui/keymap's own parser read them (run on 2026-12-29).
    #[test]
    fn keys_are_read_as_opencode_reads_them() {
        for (keys, want) in [
            ("G", Some("g")),
            ("shift+g", Some("shift+g")),
            ("g g", Some("g space g")),
            ("ctrl+xk", Some("ctrl+x k")),
            ("ctrl+x ctrl+k", None),
            ("ctrl + k", Some("ctrl+k")),
            ("<LEADER>esc", Some("ctrl+x Escape")),
            ("<nope>x", None),
            ("ctrl++", Some("ctrl+plus")),
            ("ctrl+-", Some("ctrl+minus")),
            ("ctrl+f12", Some("ctrl+F12")),
            ("f", Some("f")),
            ("foo", Some("f o o")),
            ("ctrl+shift", None),
            ("kpplus", Some("KP_Add")),
            ("kp5", Some("KP_5")),
            ("menu", None),
        ] {
            assert_eq!(sequence(keys, Some("ctrl+x")).as_deref(), want, "{keys:?}");
        }
        assert_eq!(keys_of(&Value::from("f1,"), None), [Err("f1,".to_string())]);
    }
}
