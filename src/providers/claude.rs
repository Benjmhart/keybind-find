//! Claude Code: its default keys on Linux (`data/claude/`, from its documentation: no command prints them) with the
//! user's `keybindings.json` laid over them, and the fixed keys that file can't change. Which menu or dialog is open
//! can't be read, so a key of any context but the prompt's is tagged `[claude_context=…]`.

use super::herdr::punctuation;
use super::pinned::parse_version;
use crate::context::run_for;
use crate::sheet::{chord, Bind, Name, Sheet, Source, Values};
use anyhow::Context as _;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const DEFAULTS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/claude/2.1.358.toml"
));

const VERSION_TIMEOUT: Duration = Duration::from_secs(2);

const MAX_FILE: u64 = 1 << 20;

/// The contexts active while the user types at the prompt: their keys get no tag.
const PROMPT: [&str; 3] = ["Global", "Chat", "Task"];

/// Actions the documentation says do nothing, which `keybindings.json` may still name.
const NO_EFFECT: [&str; 3] = [
    "confirm:previousField",
    "footer:dismiss",
    "permission:toggleDebug",
];

/// Keys Claude Code never lets a binding take: it receives the last four as Enter, Escape, Tab and
/// Backspace.
const RESERVED: [&str; 6] = [
    "ctrl+c",
    "ctrl+d",
    "ctrl+m",
    "ctrl+bracketleft",
    "ctrl+i",
    "ctrl+h",
];

#[derive(Deserialize)]
struct Pinned {
    claude_version: String,
    skip: Vec<String>,
    fixed: Vec<Fixed>,
    contexts: BTreeMap<String, BTreeMap<String, Action>>,
}

#[derive(Deserialize)]
struct Fixed {
    key: String,
    desc: String,
}

#[derive(Deserialize)]
struct Action {
    keys: Vec<String>,
    desc: String,
    since: Option<String>,
}

#[derive(Deserialize)]
struct Config {
    bindings: Vec<Block>,
}

#[derive(Deserialize)]
struct Block {
    context: String,
    /// `null` unbinds the key.
    bindings: BTreeMap<String, Option<String>>,
}

pub fn sheet() -> anyhow::Result<(Sheet, Option<Source>)> {
    let dir = crate::context::editor_pid()
        .map(|p| PathBuf::from(format!("/proc/{p}")))
        .filter(|d| {
            std::fs::read_to_string(d.join("comm"))
                .is_ok_and(|c| crate::context::is_claude(c.trim_end()))
        });
    let version = dir.as_deref().and_then(running_version).or_else(|| {
        let mut cmd = Command::new("claude");
        cmd.arg("--version").env("MISE_NOT_FOUND_AUTO_INSTALL", "0");
        version_of(&run_for(cmd, VERSION_TIMEOUT).ok()?)
    });
    let config = config_file(dir.as_deref(), &|k| std::env::var_os(k));
    let text = match config.map(|p| super::read_capped(&p, MAX_FILE)) {
        Some(Ok(text)) => text,
        Some(Err(e)) => {
            eprintln!("keybind-find: claude: keybindings.json: {e}; showing the default keys");
            None
        }
        None => None,
    };
    let (sheet, notes, source) = parse(text.as_deref(), version.as_deref())?;
    for note in notes {
        eprintln!("keybind-find: claude: {note}");
    }
    Ok((sheet, Some(source)))
}

/// The version a running session was started from: the native install's executable is `…/versions/<version>`. A
/// session keeps running its own after `claude` is updated.
fn running_version(dir: &Path) -> Option<String> {
    let exe = std::fs::read_link(dir.join("exe")).ok()?;
    let name = exe.file_name()?.to_str()?;
    let name = name.strip_suffix(" (deleted)").unwrap_or(name);
    parse_version(name).map(|_| name.to_string())
}

/// The version in `claude --version`'s `2.1.358 (Claude Code)`.
fn version_of(text: &str) -> Option<String> {
    let v = text.split_whitespace().next()?;
    parse_version(v).map(|_| v.to_string())
}

/// `keybindings.json` in `$CLAUDE_CONFIG_DIR`, else `~/.claude`: by the environment of the session at `dir`
/// (`/proc/<pid>`) when it can be read, else by keybind-find's own.
fn config_file(dir: Option<&Path>, own: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let session = dir
        .and_then(|d| std::fs::read(d.join("environ")).ok())
        .filter(|e| !e.is_empty());
    let var = |k: &str| {
        match &session {
            Some(e) => e
                .split(|b| *b == 0)
                .find_map(|kv| kv.strip_prefix(k.as_bytes())?.strip_prefix(b"="))
                .map(|v| OsString::from_vec(v.to_vec())),
            None => own(k),
        }
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    };
    let dir = var("CLAUDE_CONFIG_DIR").or_else(|| Some(var("HOME")?.join(".claude")))?;
    Some(dir.join("keybindings.json"))
}

/// The defaults the running `version` has, with `config` (the text of `keybindings.json`) laid over them, and the
/// notes for stderr.
fn parse(
    config: Option<&str>,
    version: Option<&str>,
) -> anyhow::Result<(Sheet, Vec<String>, Source)> {
    let pinned: Pinned = toml::from_str(DEFAULTS).context("reading data/claude")?;
    let running = version.and_then(parse_version);
    let has = |a: &Action| match (&running, a.since.as_deref().and_then(parse_version)) {
        (Some(running), Some(since)) => *running >= since,
        _ => true,
    };
    // Per context, each key (in key notation) and its action, in the order they are listed.
    let mut keys: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    for (context, actions) in &pinned.contexts {
        let list = keys.entry(context).or_default();
        for (name, action) in actions.iter().filter(|(_, a)| has(a)) {
            for key in &action.keys {
                let key = notation(key).with_context(|| format!("data/claude: key {key:?}"))?;
                list.push((key, name.clone()));
            }
        }
    }
    let mut notes = Vec::new();
    // One entry of the wrong type and Claude Code reads none of the file (checked in 2.1.358), so neither does this.
    let config: Config = match config.map(serde_json::from_str) {
        Some(Ok(c)) => c,
        Some(Err(e)) => {
            notes.push(format!("keybindings.json: {e}; showing the default keys"));
            Config { bindings: vec![] }
        }
        None => Config { bindings: vec![] },
    };
    let mut left_out = Vec::new();
    for block in &config.bindings {
        if pinned.skip.contains(&block.context) {
            continue;
        }
        let Some(list) = keys.get_mut(block.context.as_str()) else {
            left_out.push(format!("context {:?}", block.context));
            continue;
        };
        for (key, action) in &block.bindings {
            let Some(key) = notation(key).filter(|k| !RESERVED.contains(&k.as_str())) else {
                left_out.push(format!("key {key:?}"));
                continue;
            };
            let known = |a: &str| match pinned.action(&block.context, a) {
                Some(action) => has(action),
                // A mod's own actions, and those without effect: not listed, but they take the key.
                None => {
                    describe(&pinned, &block.context, a).is_some()
                        || a.starts_with("pane:")
                        || a.starts_with("abovePrompt:")
                        || NO_EFFECT.contains(&a)
                }
            };
            if let Some(a) = action.as_deref().filter(|a| !known(a)) {
                left_out.push(format!("action {a:?}"));
                continue;
            }
            // A key does one thing per context; the action's other keys stay (checked in 2.1.358).
            list.retain(|(k, _)| *k != key);
            if let Some(a) = action {
                list.push((key, a.clone()));
            }
        }
    }
    if !left_out.is_empty() {
        notes.push(format!(
            "leaving out keybindings.json entries keybind-find doesn't know or this Claude Code can't bind: {}",
            left_out.join(", ")
        ));
    }
    let mut sheet = Sheet {
        title: "Claude Code".into(),
        provider: "claude".into(),
        binds: BTreeMap::new(),
    };
    // At the prompt, a key that starts a chord waits for the chord's next key instead of running (checked in 2.1.358).
    let starts_chord = |key: &str| {
        PROMPT
            .iter()
            .filter_map(|c| keys.get(c))
            .flatten()
            .any(|(k, _)| {
                k.strip_prefix(key)
                    .is_some_and(|rest| rest.starts_with(' '))
            })
    };
    let bound = |context: &str, key: &str| {
        keys.get(context)
            .is_some_and(|l| l.iter().any(|(k, _)| k == key))
    };
    // A binding at the prompt takes its key before the text field does.
    let fixed: Vec<Bind> = pinned
        .fixed
        .iter()
        .filter_map(|f| {
            let key = notation(&f.key)?;
            let taken = starts_chord(&key) || PROMPT.iter().any(|c| bound(c, &key));
            (!taken).then(|| bind(key, f.desc.clone(), "", BTreeMap::new()))
        })
        .collect();
    sheet.binds.insert("Fixed".into(), fixed);
    for (&context, list) in &keys {
        let when = when(context)?;
        let binds: Vec<Bind> = list
            .iter()
            // `Global` beats `Chat` on the same key, whichever the user set (checked in 2.1.358).
            .filter(|(key, _)| !(context == "Chat" && bound("Global", key)))
            .filter(|(key, _)| !(PROMPT.contains(&context) && starts_chord(key)))
            .filter_map(|(key, action)| {
                let desc = describe(&pinned, context, action)?;
                Some(bind(key.clone(), desc, action, when.clone()))
            })
            .collect();
        if !binds.is_empty() {
            sheet.binds.insert(context.into(), binds);
        }
    }
    let source = source(&pinned.claude_version, version);
    Ok((sheet, notes, source))
}

fn bind(key: String, desc: String, action: &str, when: BTreeMap<Name, Values>) -> Bind {
    Bind {
        key,
        desc,
        action: action.into(),
        when,
        run: Vec::new(),
    }
}

impl Pinned {
    /// `action` in its own context, else in any (`select:accept` bound in `MessageSelector`).
    fn action(&self, context: &str, action: &str) -> Option<&Action> {
        let own = self.contexts.get(context).and_then(|c| c.get(action));
        own.or_else(|| self.contexts.values().find_map(|c| c.get(action)))
    }
}

/// `action`'s description; `command:<name>` runs `/<name>`. `None` for an action keybind-find doesn't know.
fn describe(pinned: &Pinned, context: &str, action: &str) -> Option<String> {
    if let Some(name) = action.strip_prefix("command:").filter(|n| !n.is_empty()) {
        return Some(format!("Run /{name}"));
    }
    pinned.action(context, action).map(|a| a.desc.clone())
}

/// `[claude_context=history_search]` for a context other than the prompt's.
fn when(context: &str) -> anyhow::Result<BTreeMap<Name, Values>> {
    if PROMPT.contains(&context) {
        return Ok(BTreeMap::new());
    }
    let mut value = String::new();
    for c in context.chars() {
        if c.is_ascii_uppercase() && !value.is_empty() {
            value.push('_');
        }
        value.push(c.to_ascii_lowercase());
    }
    Ok(BTreeMap::from([(
        "claude_context".parse()?,
        Values::from(value.parse::<Name>()?),
    )]))
}

/// Claude Code releases several times a week and its keys change far less often, so only another major or minor
/// version is a mismatch (the header's red line); `ci/outdated-defaults.sh` watches the documented keys themselves.
fn source(defaults: &str, installed: Option<&str>) -> Source {
    let minor = |v: &str| parse_version(v).map(|p| p.into_iter().take(2).collect::<Vec<_>>());
    let mismatch = installed.and_then(minor) != minor(defaults);
    super::pinned::source(defaults, installed, mismatch)
}

/// A keystroke or chord (`ctrl+x ctrl+k`) of `keybindings.json` in key notation; `None` for one Claude Code or
/// keybind-find can't read. Names are read in any case: `K` is `k`, and shift is always written out.
fn notation(keys: &str) -> Option<String> {
    let strokes: Option<Vec<String>> = keys.split_whitespace().map(stroke).collect();
    strokes.filter(|s| !s.is_empty()).map(|s| s.join(" "))
}

fn stroke(s: &str) -> Option<String> {
    let s = s.to_ascii_lowercase();
    let mut parts: Vec<&str> = s.split('+').collect();
    let key = parts.pop()?;
    let mods: Option<Vec<&str>> = parts
        .into_iter()
        .map(|m| match m {
            "ctrl" | "control" => Some("ctrl"),
            "shift" => Some("shift"),
            "alt" | "opt" | "option" | "meta" => Some("alt"),
            "cmd" | "command" | "super" | "win" => Some("super"),
            _ => None,
        })
        .collect();
    let mut chars = key.chars();
    let keysym = match key {
        "escape" | "esc" => "Escape",
        "enter" | "return" => "Return",
        "tab" => "Tab",
        "space" => "space",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "pageup" => "Prior",
        "pagedown" => "Next",
        "home" => "Home",
        "end" => "End",
        "backspace" => "BackSpace",
        "delete" => "Delete",
        _ => match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_alphanumeric() => key,
            (Some(c), None) => punctuation(c)?,
            _ => return None,
        },
    };
    Some(chord(&mods?, keysym))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/claude/keybindings.json"
    ));

    fn find<'a>(sheet: &'a Sheet, context: &str, action: &str) -> Vec<&'a str> {
        sheet.binds.get(context).map_or(vec![], |l| {
            l.iter()
                .filter(|b| b.action == action)
                .map(|b| b.key.as_str())
                .collect()
        })
    }

    #[test]
    fn the_defaults_are_whole_and_tagged() {
        super::super::pinned::assert_data("claude", "2.1.358.toml");
        let (sheet, notes, source) = parse(None, Some("2.1.358")).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert!(!source.mismatch);
        assert_eq!(find(&sheet, "Chat", "chat:killAgents"), ["ctrl+x ctrl+k"]);
        assert_eq!(
            find(&sheet, "Chat", "chat:decreaseEffort"),
            [
                "shift+Down",
                "ctrl+x minus",
                "ctrl+x ctrl+minus",
                "ctrl+x ctrl+underscore"
            ]
        );
        assert_eq!(
            find(&sheet, "DiffDialog", "scroll:bottom"),
            ["shift+g", "End"]
        );
        for (category, binds) in &sheet.binds {
            for b in binds {
                let tag = b
                    .when
                    .get("claude_context")
                    .map(|v| v.iter().next().unwrap().to_string());
                match category.as_str() {
                    "Global" | "Chat" | "Task" | "Fixed" => assert_eq!(tag, None, "{b:?}"),
                    "HistorySearch" => assert_eq!(tag.as_deref(), Some("history_search")),
                    _ => assert!(tag.is_some(), "{category} {b:?}"),
                }
            }
        }
        let fixed = &sheet.binds["Fixed"];
        assert!(fixed.iter().any(|b| b.key == "exclam"));
        assert!(fixed.iter().any(|b| b.key == "Escape Escape"));
        // Every key is one the plugins' stricter notation reads too.
        for b in sheet.binds.values().flatten() {
            assert!(b.key.parse::<keybind_find_sheet::Key>().is_ok(), "{b:?}");
        }
    }

    #[test]
    fn the_users_file_is_laid_over_the_defaults() {
        let (sheet, notes, _) = parse(Some(CONFIG), Some("2.1.358")).unwrap();
        // An action's new key is added to its others; a key moved to another action leaves the first.
        assert_eq!(
            find(&sheet, "Global", "app:toggleTranscript"),
            ["ctrl+o", "ctrl+q"]
        );
        assert_eq!(find(&sheet, "Chat", "chat:submit"), ["alt+Return"]);
        assert_eq!(find(&sheet, "Chat", "chat:newline"), ["ctrl+j", "Return"]);
        // `null` unbinds one key, a chord too.
        assert_eq!(find(&sheet, "Task", "task:background"), ["ctrl+x ctrl+b"]);
        assert!(find(&sheet, "Chat", "chat:killAgents").is_empty());
        // A slash command, another context's action, modifier aliases, an upper-case letter.
        let chat = &sheet.binds["Chat"];
        let compact = chat.iter().find(|b| b.action == "command:compact").unwrap();
        assert_eq!(
            (compact.key.as_str(), compact.desc.as_str()),
            ("alt+g", "Run /compact")
        );
        assert_eq!(find(&sheet, "MessageSelector", "select:first"), ["super+k"]);
        // A key bound at the prompt is no longer the text field's.
        assert_eq!(find(&sheet, "Chat", "chat:stash"), ["ctrl+s", "ctrl+a"]);
        assert!(!sheet.binds["Fixed"].iter().any(|b| b.key == "ctrl+a"));
        // What can't be read leaves the defaults alone, in one note.
        assert_eq!(
            find(&sheet, "Chat", "chat:externalEditor"),
            ["ctrl+g", "ctrl+x ctrl+e"]
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        for what in ["\"chat:nope\"", "\"Nowhere\"", "\"ctrl+c\"", "\"hyper+x\""] {
            assert!(notes[0].contains(what), "{what}: {notes:?}");
        }
        assert!(!notes[0].contains("Pane"), "{notes:?}");
    }

    #[test]
    fn a_broken_file_shows_the_defaults() {
        let (sheet, notes, _) = parse(Some("{"), None).unwrap();
        assert_eq!(find(&sheet, "Chat", "chat:submit"), ["Return"]);
        assert!(notes[0].contains("showing the default keys"), "{notes:?}");
        // As Claude Code does, for one entry of the wrong type too.
        let typo =
            r#"{"bindings": [{"context": "Chat", "bindings": {"ctrl+q": "chat:stash", "f": 5}}]}"#;
        let (sheet, notes, _) = parse(Some(typo), None).unwrap();
        assert_eq!(find(&sheet, "Chat", "chat:stash"), ["ctrl+s"]);
        assert!(notes[0].contains("showing the default keys"), "{notes:?}");
    }

    #[test]
    fn only_keys_that_run_at_the_prompt_are_listed() {
        let config = r#"{"bindings": [
            {"context": "Chat", "bindings": {
                "ctrl+o": "chat:stash", "ctrl+a": "pane:next", "ctrl+k ctrl+s": "chat:stash",
                "ctrl+g ctrl+t": "chat:stash", "ctrl+h": "chat:undo"}},
            {"context": "Global", "bindings": {"ctrl+l": "app:redraw"}},
            {"context": "DiffDialog", "bindings": {"v": "diff:viewDetails"}}
        ]}"#;
        let (sheet, notes, _) = parse(Some(config), Some("2.1.358")).unwrap();
        // `Global` wins a key both bind.
        assert_eq!(find(&sheet, "Global", "app:toggleTranscript"), ["ctrl+o"]);
        assert!(find(&sheet, "Chat", "chat:clearInput").is_empty());
        assert_eq!(
            find(&sheet, "Chat", "chat:stash"),
            ["ctrl+s", "ctrl+g ctrl+t", "ctrl+k ctrl+s"]
        );
        // A chord's first key does nothing alone.
        assert_eq!(
            find(&sheet, "Chat", "chat:externalEditor"),
            ["ctrl+x ctrl+e"]
        );
        // Nor does a fixed key that starts a chord, or that an action not listed took.
        let fixed: Vec<&str> = sheet.binds["Fixed"]
            .iter()
            .map(|b| b.key.as_str())
            .collect();
        assert!(!fixed.contains(&"ctrl+k") && !fixed.contains(&"ctrl+a"));
        assert!(fixed.contains(&"ctrl+e"));
        assert_eq!(find(&sheet, "DiffDialog", "diff:viewDetails"), ["v"]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].ends_with(r#": key "ctrl+h""#), "{notes:?}");
    }

    #[test]
    fn an_older_session_lacks_newer_actions() {
        let (old, _, source) = parse(None, Some("2.1.250")).unwrap();
        assert!(find(&old, "Chat", "chat:sendNow").is_empty());
        assert_eq!(find(&old, "Chat", "chat:queueSubmit"), ["ctrl+x Return"]);
        assert!(!source.mismatch);
        // Nor can its keybindings.json bind them: the key keeps its default.
        let config = r#"{"bindings": [{"context": "Chat", "bindings":
            {"ctrl+s": "chat:sendNow", "ctrl+q": "abovePrompt:toggle"}}]}"#;
        let (old, notes, _) = parse(Some(config), Some("2.1.250")).unwrap();
        assert_eq!(find(&old, "Chat", "chat:stash"), ["ctrl+s"]);
        assert!(find(&old, "Chat", "abovePrompt:toggle").is_empty());
        assert!(notes[0].contains("chat:sendNow") && notes[0].contains("abovePrompt:toggle"));
        let (new, notes, _) = parse(Some(config), Some("2.1.358")).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            find(&new, "Chat", "abovePrompt:toggle"),
            ["ctrl+x ctrl+a", "ctrl+q"]
        );
        let (unknown, _, source) = parse(None, None).unwrap();
        assert_eq!(find(&unknown, "Chat", "chat:sendNow").len(), 2);
        assert!(source.mismatch);
        assert!(super::source("2.1.358", Some("2.2.0")).mismatch);
        assert_eq!(
            version_of("2.1.358 (Claude Code)\n").as_deref(),
            Some("2.1.358")
        );
        assert_eq!(version_of("command not found"), None);
    }

    #[test]
    fn the_sessions_own_version_and_config() {
        let dir = crate::test_tmp().join(format!("kbf-claude-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink("/x/claude/versions/2.1.300 (deleted)", dir.join("exe"))
            .unwrap();
        let own = |k: &str| (k == "HOME").then(|| OsString::from("/own"));
        // No environment to read: keybind-find's own.
        assert_eq!(
            config_file(Some(&dir), &own).unwrap(),
            Path::new("/own/.claude/keybindings.json")
        );
        std::fs::write(dir.join("environ"), "HOME=/h\0CLAUDE_CONFIG_DIR=/c\0").unwrap();
        let found = (
            running_version(&dir),
            config_file(Some(&dir), &own).unwrap(),
        );
        std::fs::write(dir.join("environ"), "HOME=/h\0CLAUDE_CONFIG_DIR=\0").unwrap();
        let empty = config_file(Some(&dir), &own).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.0.as_deref(), Some("2.1.300"));
        assert_eq!(found.1, Path::new("/c/keybindings.json"));
        assert_eq!(empty, Path::new("/h/.claude/keybindings.json"));
    }
}
