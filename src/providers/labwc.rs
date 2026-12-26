//! labwc: the keybinds of the rc.xml labwc reads, over its built-in keys as labwc applies them, each with its actions,
//! grouped under the comments that head them. A port of labwc 0.20.2's config lookup (`src/common/dir.c` `find_dir`,
//! `src/config/rcxml.c` `rcxml_read`), its `<keyboard>` reading (`rcxml.c` `entry`, `fill_keybind`, `parse_action`,
//! `post_processing`, `deduplicate_key_bindings`) and key parsing (`src/config/keybind.c` `keybind_create`), all at
//! tag `0.20.2` (commit 97f28877), with its built-in keys pinned per version (`data/labwc/`). labwc reports nothing of
//! its keybinds, so the file is the source; nothing in it is run. Nothing is run but `labwc --version`. The XML is read
//! by Openbox's reader (`openbox.rs`).

use super::openbox::{collapse, parse_xml, printable, Element, Node, MAX_SIZE};
use super::{pinned, read_capped};
use crate::sheet::{chord, Bind, Sheet, Source};
use anyhow::{ensure, Context as _};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

const REGISTRY: &[(&str, &str)] = &[
    (
        "0.20.2",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/labwc/0.20.2.toml"
        )),
    ),
    (
        "0.20.3",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/labwc/0.20.3.toml"
        )),
    ),
];

/// The category of a file's keybind before any title comment, and of labwc's built-in keys.
const CATEGORY: &str = "labwc";
const DEFAULTS: &str = "labwc defaults";

/// labwc's modifiers (`keybind.c:16-33`, exact case) as bits, with keybind-find's names; `None`: wtype can't send it.
const MODIFIERS: &[(&[&str], Option<&str>)] = &[
    (&["S"], Some("shift")),
    (&["C"], Some("ctrl")),
    (&["A", "Mod1"], Some("alt")),
    (&["W", "Mod4"], Some("super")),
    (&["M", "Mod5"], Some("mod5")),
    // wtype has no Mod3 (`man wtype`).
    (&["H", "Mod3"], None),
];

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Deserialize)]
struct Pin {
    labwc_version: String,
    keybind: Vec<PinKey>,
}

#[derive(Deserialize)]
struct PinKey {
    key: String,
    action: String,
    #[serde(default)]
    args: Vec<(String, String)>,
}

pub fn sheet() -> anyhow::Result<(Sheet, Option<Source>)> {
    let (sheet, notes, source) = read(&|k| std::env::var(k).ok(), |_| {})?;
    for note in notes {
        eprintln!("keybind-find: labwc: {note}");
    }
    Ok((sheet, source))
}

/// The sheet, the stderr notes (printable) and, when labwc's built-in keys were bound, their `Source`. `env`:
/// keybind-find's environment; `setup`: the version probe's test seam.
fn read(
    env: Env,
    setup: impl Fn(&mut Command),
) -> anyhow::Result<(Sheet, Vec<String>, Option<Source>)> {
    let mut notes = Vec::new();
    let root = lookup(env, &mut notes);
    let mut source = None;
    let (sheet, left) = to_sheet(root, || {
        let (keys, note, s) = pinned_keys(setup)?;
        notes.extend(note);
        source = Some(s);
        Ok(keys)
    })?;
    notes.extend(left.note());
    Ok((sheet, notes.iter().map(|n| printable(n)).collect(), source))
}

// --- which file ------------------------------------------------------------------------------------------------------

/// `find_dir` (`dir.c:100-145`): `<prefix>/labwc/rc.xml` for each `:`-entry of `XDG_CONFIG_HOME` (unset:
/// `$HOME/.config`), then of `XDG_CONFIG_DIRS` (unset: `/etc/xdg`). A variable set but empty gives nothing, without
/// its default; empty entries and duplicates are kept, as labwc keeps them.
fn candidates(env: Env) -> Vec<PathBuf> {
    let home = format!("{}/.config", env("HOME").unwrap_or_default());
    [
        ("XDG_CONFIG_HOME", home),
        ("XDG_CONFIG_DIRS", "/etc/xdg".into()),
    ]
    .into_iter()
    .flat_map(|(var, default)| {
        let prefix = env(var).unwrap_or(default);
        // ponytail: labwc also expands `$VAR`s in the value (`buf_expand_shell_variables`); taken as written.
        match prefix.is_empty() {
            true => Vec::new(),
            false => prefix
                .split(':')
                .map(|p| PathBuf::from(format!("{p}/labwc/rc.xml")))
                .collect(),
        }
    })
    .collect()
}

/// The root element of the file labwc reads (`rcxml_read`, `rcxml.c:2025-2052`): the first candidate that reads as a
/// non-empty file, with no fallback after it. `None` when there is none, or when it doesn't load (a note says why):
/// labwc then runs on its defaults (`rcxml.c:1477-1491`).
fn lookup(env: Env, notes: &mut Vec<String>) -> Option<Element> {
    for path in candidates(env) {
        // `buf_from_file` (`src/common/buf.c:208-238`) passes over a file it can't open or that is empty. A file that
        // isn't regular goes on to `read_capped`, whose limits (a regular file, `MAX_SIZE`) are keybind-find's own.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_file() && (meta.len() == 0 || std::fs::File::open(&path).is_err()) {
            continue;
        }
        let fail =
            |why: String| format!("{}: {why}; listing labwc's built-in keys", path.display());
        return match read_capped(&path, MAX_SIZE) {
            // Gone or emptied since.
            Ok(None) => continue,
            Ok(Some(text)) if text.is_empty() => continue,
            Ok(Some(text)) => match parse_xml(&text) {
                Ok(root) => Some(root),
                Err(why) => {
                    notes.push(fail(why));
                    None
                }
            },
            Err(why) => {
                notes.push(fail(why));
                None
            }
        };
    }
    None
}

// --- keybinds --------------------------------------------------------------------------------------------------------

/// A keybind as labwc holds it: its modifier bits and keysyms (lowercase, `keybind.c:173-189`), and, for the sheet,
/// its category and action descriptions. `bound`: it has an action labwc parsed (`parse_action` gave one), so it is
/// kept by `deduplicate_key_bindings`; an action named `""` or unknown is parsed and later dropped (`validate`), so it
/// is bound with no description.
#[derive(Clone)]
struct Key {
    mods: u8,
    syms: Vec<String>,
    category: String,
    actions: Vec<String>,
    bound: bool,
}

/// What a `<keyboard>` brings, in order: a keybind, or a `<default/>`.
enum Item {
    Key(Key),
    Defaults,
}

#[derive(Debug, Default, PartialEq)]
struct LeftOut {
    unknown: usize,
    unnamed: usize,
    several: usize,
    no_key: usize,
    unsendable: usize,
}

impl LeftOut {
    fn note(&self) -> Option<String> {
        let parts: Vec<String> = [
            (
                self.unknown,
                "with an unknown modifier or key name (labwc binds nothing)",
            ),
            (
                self.unnamed,
                "with a key keybind-find has no name for (labwc binds it)",
            ),
            (
                self.several,
                "with several keys (labwc fires on any of them)",
            ),
            (self.no_key, "with no key"),
            (
                self.unsendable,
                "with an H or Mod3 modifier (wtype can't send it)",
            ),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, why)| format!("{n} {why}"))
        .collect();
        (!parts.is_empty()).then(|| format!("leaving out: {}", parts.join(", ")))
    }
}

/// The sheet of `root` (`None`: no file loaded), with labwc's built-in keys from `defaults` where they are bound: at a
/// `<default/>` (`rcxml.c:1127-1129`) and when no keybind was read at all (`post_processing`, `rcxml.c:1778-1783`).
/// Then a chord bound again replaces the earlier binding and one with no action is dropped
/// (`deduplicate_key_bindings`, `rcxml.c:1716-1750`).
fn to_sheet(
    root: Option<Element>,
    defaults: impl FnOnce() -> anyhow::Result<Vec<Key>>,
) -> anyhow::Result<(Sheet, LeftOut)> {
    let mut left = LeftOut::default();
    let mut items = root
        .map(|r| walk(&expand(r), &mut left))
        .unwrap_or_default();
    if items.is_empty() {
        items.push(Item::Defaults);
    }
    let mut keys = Vec::new();
    let mut defaults = Some(defaults);
    let mut pinned: Vec<Key> = Vec::new();
    for item in items {
        match item {
            Item::Key(k) => keys.push(k),
            Item::Defaults => {
                if let Some(load) = defaults.take() {
                    pinned = load()?;
                }
                keys.extend(pinned.iter().cloned());
            }
        }
    }
    // The latest of a chord wins, at its own place.
    let mut seen = HashSet::new();
    let mut kept: Vec<Key> = keys
        .into_iter()
        .rev()
        .filter(|k| seen.insert((k.mods, k.syms.clone())))
        .collect();
    kept.reverse();
    let mut sheet = Sheet {
        title: "labwc".into(),
        provider: "labwc".into(),
        binds: Default::default(),
    };
    for k in kept
        .into_iter()
        .filter(|k| k.bound && !k.actions.is_empty())
    {
        let Some(key) = listed(&k, &mut left) else {
            continue;
        };
        let desc = k.actions.join("; ");
        sheet.binds.entry(k.category).or_default().push(Bind {
            key,
            action: desc.clone(),
            desc,
            when: Default::default(),
            run: Vec::new(),
        });
    }
    Ok((sheet, left))
}

/// `k` in keybind-find's notation; `None` (counted) for a key it can't name or send.
fn listed(k: &Key, left: &mut LeftOut) -> Option<String> {
    let [sym] = k.syms.as_slice() else {
        *if k.syms.is_empty() {
            &mut left.no_key
        } else {
            &mut left.several
        } += 1;
        return None;
    };
    let mut mods = Vec::new();
    for (bit, (_, name)) in MODIFIERS.iter().enumerate() {
        if k.mods & (1 << bit) != 0 {
            match name {
                Some(n) => mods.push(*n),
                None => {
                    left.unsendable += 1;
                    return None;
                }
            }
        }
    }
    // A keysym with no name (`keysym`'s `U+`/`0x` marks): labwc binds it, keybind-find can't send it.
    if sym.starts_with("U+") || sym.starts_with("0x") {
        left.unnamed += 1;
        return None;
    }
    Some(chord(&mods, sym))
}

/// The `<keyboard>`s of `root` (`entry`, `rcxml.c:1098-1129`: the root's name isn't checked, but only
/// `labwc_config` and `openbox_config` are cut from node names, so any other root matches nothing). Node names compare
/// ignoring case (`src/common/nodename.c` lowercases them).
fn walk(root: &Element, left: &mut LeftOut) -> Vec<Item> {
    let mut items = Vec::new();
    let is = |e: &Element, name: &str| e.name.eq_ignore_ascii_case(name);
    if !is(root, "labwc_config") && !is(root, "openbox_config") {
        return items;
    }
    for kb in root.elements().filter(|e| is(e, "keyboard")) {
        let mut category = CATEGORY.to_string();
        for child in &kb.children {
            match child {
                // A title comment heads the keybinds after it; one with `<` is commented-out XML.
                Node::Comment(c) if !c.contains('<') => {
                    let t = collapse(c);
                    if !t.is_empty() {
                        category = t;
                    }
                }
                Node::Element(e) if is(e, "default") => items.push(Item::Defaults),
                Node::Element(e) if is(e, "keybind") => {
                    // `fill_keybind` (`rcxml.c:588-609`): no key, or one `keybind_create` rejects, binds nothing.
                    let Some(key) = get(e, "key") else { continue };
                    let Some((mods, syms)) = parse_key(&key) else {
                        left.unknown += 1;
                        continue;
                    };
                    let parsed: Vec<Option<String>> = e
                        .elements()
                        .filter(|a| is(a, "action") && !leaf(a))
                        .filter_map(action)
                        .collect();
                    items.push(Item::Key(Key {
                        mods,
                        syms,
                        category: category.clone(),
                        bound: !parsed.is_empty(),
                        actions: parsed.into_iter().flatten().collect(),
                    }));
                }
                _ => {}
            }
        }
    }
    items
}

/// `lab_xml_expand_dotted_attributes` (`src/common/xml.c:94-133`), which labwc runs on the root before reading it
/// (`rcxml.c:1487`): every attribute becomes a child element ahead of the element's own children, `a.b.c="x"` as
/// `<c><b><a>x</a></b></c>` and `key="x"` as `<key>x</key>`; one whose path starts as the previous one's is merged into
/// it (`merge_two_trees`), so `name.action="Close"` is `<action><name>Close</name></action>`.
fn expand(mut e: Element) -> Element {
    let mut trees: Vec<Node> = Vec::new();
    for (name, value) in std::mem::take(&mut e.attrs) {
        // `create_attribute_tree`: the parts, outermost first, empty ones skipped.
        let path: Vec<&str> = name.rsplit('.').filter(|p| !p.is_empty()).collect();
        let Some((first, rest)) = path.split_first() else {
            continue;
        };
        match trees.last_mut() {
            Some(Node::Element(prev)) if prev.name.eq_ignore_ascii_case(first) => {
                graft(prev, rest, value)
            }
            _ => trees.push(chain(&path, value)),
        }
    }
    trees.append(&mut e.children);
    e.children = trees
        .into_iter()
        .map(|c| match c {
            Node::Element(c) => Node::Element(expand(c)),
            c => c,
        })
        .collect();
    e
}

/// `merge_two_trees`: down `t`'s last children while they are named as `path` goes on, then the rest of `path` there.
fn graft(t: &mut Element, path: &[&str], value: String) {
    if let (Some((name, more)), Some(Node::Element(c))) =
        (path.split_first(), t.children.last_mut())
    {
        if c.name.eq_ignore_ascii_case(name) {
            return graft(c, more, value);
        }
    }
    t.children.push(chain(path, value));
}

/// `path` as nested elements around `value`.
fn chain(path: &[&str], value: String) -> Node {
    match path.split_first() {
        None => Node::Text(value),
        Some((name, more)) => Node::Element(Element {
            name: name.to_string(),
            attrs: Vec::new(),
            children: vec![chain(more, value)],
        }),
    }
}

/// Whether `e` is a leaf (`lab_xml_node_is_leaf`): no element children.
fn leaf(e: &Element) -> bool {
    e.elements().next().is_none()
}

/// `lab_xml_get_string`: the last leaf child named `key` (any case).
fn get(e: &Element, key: &str) -> Option<String> {
    e.elements()
        .filter(|c| c.name.eq_ignore_ascii_case(key))
        .filter_map(|c| c.text_only())
        .last()
}

/// `parse_action` (`rcxml.c:540-555`): `None` when labwc parses no action (no `name`, or `None`); else its
/// description, `None` inside when labwc's `validate` drops it (an empty name).
/// ponytail: an unknown action name, or one missing a required argument, is listed as written (labwc drops it in
/// `validate_actions`); check against `action_names[]` if that misleads.
fn action(a: &Element) -> Option<Option<String>> {
    let name = get(a, "name")?;
    if name.eq_ignore_ascii_case("None") {
        return None;
    }
    let name = collapse(&name);
    if name.is_empty() {
        return Some(None);
    }
    // `parse_action_args` (`rcxml.c:490-538`): the leaf children, attributes first (`expand` put them there); nested
    // ones (`query`, `then`, `<position><x>`) aren't described.
    let args = a
        .elements()
        .filter_map(|c| Some((c.name.clone(), c.text_only()?)))
        .filter(|(n, _)| !n.eq_ignore_ascii_case("name"));
    Some(Some(describe(&name, args)))
}

/// `Name`, then ` arg=value` per argument; `command` (Execute's, or its alias `execute`, `action.c:307`) as its value
/// alone.
fn describe(name: &str, args: impl Iterator<Item = (String, String)>) -> String {
    let mut out = name.to_string();
    for (n, v) in args {
        let v = collapse(&v);
        if n.eq_ignore_ascii_case("command") || n.eq_ignore_ascii_case("execute") {
            out.push_str(&format!(" {v}"));
        } else {
            out.push_str(&format!(" {n}={v}"));
        }
    }
    out
}

/// `keybind_create` (`keybind.c:120-207`): `key` split on `-`, an empty piece a literal `-` (one for a run of two);
/// each piece a modifier (`parse_modifier`, exact case) or a keysym. `None` when labwc rejects it (a piece that is
/// neither). No chains, no alternatives.
fn parse_key(key: &str) -> Option<(u8, Vec<String>)> {
    // `g_strsplit` gives no pieces for "": a keybind of nothing, which labwc accepts.
    if key.is_empty() {
        return Some((0, Vec::new()));
    }
    let pieces: Vec<&str> = key.split('-').collect();
    let mut mods = 0;
    let mut syms = Vec::new();
    for (i, &piece) in pieces.iter().enumerate() {
        let piece = match piece {
            "" if pieces.get(i + 1) == Some(&"") => continue,
            "" => "-",
            p => p,
        };
        if let Some(bit) = MODIFIERS.iter().position(|(n, _)| n.contains(&piece)) {
            mods |= 1 << bit;
        } else {
            syms.push(keysym(piece)?);
        }
    }
    Some((mods, syms))
}

/// keybind-find's keysym table, for labwc's lookup: each name's value by its lowercase (of names that differ only in
/// case, the one with the fewest capitals: `AGRAVE` is `agrave`), the first name of each value (`Prior`, not
/// `Page_Up`), and the keysym of each code point outside Latin-1 (`U+XXXX` lines).
struct Table {
    by_lower: HashMap<String, (usize, u32)>,
    by_value: HashMap<u32, &'static str>,
    by_char: HashMap<u32, u32>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = Table {
            by_lower: HashMap::new(),
            by_value: HashMap::new(),
            by_char: HashMap::new(),
        };
        for line in crate::portal::KEYSYMS
            .lines()
            .filter(|l| !l.starts_with('#'))
        {
            let Some((name, v)) = line.split_once(' ') else {
                continue;
            };
            let Some(v) = v
                .strip_prefix("0x")
                .and_then(|v| u32::from_str_radix(v, 16).ok())
            else {
                continue;
            };
            if let Some(cp) = name.strip_prefix("U+") {
                if let Ok(cp) = u32::from_str_radix(cp, 16) {
                    t.by_char.insert(cp, v);
                }
                continue;
            }
            t.by_value.entry(v).or_insert(name);
            let caps = name.chars().filter(char::is_ascii_uppercase).count();
            let best = t
                .by_lower
                .entry(name.to_ascii_lowercase())
                .or_insert((caps, v));
            if caps < best.0 {
                *best = (caps, v);
            }
        }
        t
    })
}

/// `xkb_keysym_from_name(name, XKB_KEYSYM_CASE_INSENSITIVE)` (a name, `U<hex>` or `0x<hex>`), else for one character
/// its keysym (`xkb_utf32_to_keysym`), then `xkb_keysym_to_lower` (`keybind.c:173-189`), as the value's first name;
/// `U+XXXX` (a code point) or `0x…` for a keysym with no name. `None`: no keysym (labwc rejects the keybind).
/// ponytail: lowercasing goes through the names (`Odiaeresis` → `odiaeresis`), not Unicode's case tables; a keysym
/// whose lowercase partner is named otherwise stays as it is, and names that differ only in case but aren't a case
/// pair (`kana_A`, `kana_a`) are taken as one.
fn keysym(name: &str) -> Option<String> {
    let t = table();
    // Hex digits only, as libxkbcommon: `from_str_radix` would also take a leading `+`.
    let hex = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then(|| u32::from_str_radix(s, 16).ok())
            .flatten()
    };
    let mut chars = name.chars();
    let v = match (
        t.by_lower.get(&name.to_ascii_lowercase()),
        chars.next(),
        chars.next(),
    ) {
        (Some(&(_, v)), _, _) => v,
        // `U<hex>`: a code point, Latin-1 as itself, no controls.
        (None, Some('U' | 'u'), Some(_)) => match hex(&name[1..])? {
            0..=0x1f | 0x7f..=0x9f | 0x11_0000.. => return None,
            cp @ 0x20..=0xff => cp,
            cp => 0x0100_0000 | cp,
        },
        (None, Some('0'), Some('x' | 'X')) => match hex(&name[2..])? {
            0 | 0x2000_0000.. => return None,
            v => v,
        },
        (None, Some(c), None) => match u32::from(c) {
            cp @ (0x20..=0x7e | 0xa0..=0xff) => cp,
            cp @ (0x08..=0x0b | 0x0d | 0x1b) => 0xff00 | cp,
            0x7f => 0xffff,
            0xfdd0..=0xfdef => return None,
            cp if cp & 0xfffe == 0xfffe => return None,
            cp => t.by_char.get(&cp).copied().unwrap_or(0x0100_0000 | cp),
        },
        _ => return None,
    };
    if !t.by_value.contains_key(&v) {
        return Some(match v.checked_sub(0x0100_0000) {
            Some(cp) if cp <= 0x10_ffff => format!("U+{cp:04X}"),
            _ => format!("0x{v:x}"),
        });
    }
    let lower = t
        .by_value
        .get(&v)
        .and_then(|n| t.by_lower.get(&n.to_ascii_lowercase()))
        .map_or(v, |&(_, l)| l);
    t.by_value.get(&lower).map(|n| n.to_string())
}

// --- the pinned defaults ---------------------------------------------------------------------------------------------

/// labwc's built-in keys for the installed version (`labwc --version`, run with `setup`, the test seam), the note
/// when they are another version's, and their `Source`.
fn pinned_keys(setup: impl Fn(&mut Command)) -> anyhow::Result<(Vec<Key>, Option<String>, Source)> {
    let mut cmd = Command::new("labwc");
    cmd.arg("--version");
    // `labwc 0.20.2 (+xwayland +nls +rsvg +libsfdo) wlroots-0.20.2` (`src/main.c:70-80`): the second word.
    let (_, probed) = pinned::probe("labwc", REGISTRY[0].0, cmd, setup, |t| {
        let v = t
            .lines()
            .next()?
            .strip_prefix("labwc ")?
            .split_whitespace()
            .next()?;
        pinned::parse_version(v).map(|_| v.to_string())
    })?;
    let (v, text, note, source) = pinned::select("labwc", REGISTRY, probed.installed.as_deref())
        .context("no pinned labwc keybinds")?;
    Ok((pin(v, text)?, note, source))
}

/// The keybinds of `data/labwc/<v>.toml` (`text`).
fn pin(v: &str, text: &str) -> anyhow::Result<Vec<Key>> {
    let pin: Pin = toml::from_str(text).with_context(|| format!("reading data/labwc/{v}.toml"))?;
    ensure!(
        pin.labwc_version == v,
        "data/labwc/{v}.toml names labwc {}",
        pin.labwc_version
    );
    pin.keybind
        .into_iter()
        .map(|k| {
            let (mods, syms) = parse_key(&k.key)
                .with_context(|| format!("data/labwc/{v}.toml: labwc rejects {:?}", k.key))?;
            Ok(Key {
                mods,
                syms,
                category: DEFAULTS.into(),
                actions: vec![describe(&k.action, k.args.into_iter())],
                bound: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::pinned::{assert_data, fake_bin, path_of};
    use std::path::Path;

    fn defaults() -> anyhow::Result<Vec<Key>> {
        let (v, text) = REGISTRY.last().unwrap();
        pin(v, text)
    }

    /// The sheet and left-out counts of an rc.xml text.
    fn binds(text: &str) -> (Sheet, LeftOut) {
        to_sheet(Some(parse_xml(text).unwrap()), defaults).unwrap()
    }

    fn kb(body: &str) -> (Sheet, LeftOut) {
        binds(&format!(
            "<labwc_config><keyboard>{body}</keyboard></labwc_config>"
        ))
    }

    /// (category, key, desc) of every row, in sheet order.
    fn rows(sheet: &Sheet) -> Vec<(String, String, String)> {
        sheet
            .binds
            .iter()
            .flat_map(|(c, bs)| {
                bs.iter()
                    .map(move |b| (c.clone(), b.key.clone(), b.desc.clone()))
            })
            .collect()
    }

    fn row(c: &str, k: &str, d: &str) -> (String, String, String) {
        (c.into(), k.into(), d.into())
    }

    /// The keys of a category, in order.
    fn keys_in(sheet: &Sheet, category: &str) -> Vec<String> {
        sheet
            .binds
            .get(category)
            .map_or(Vec::new(), |bs| bs.iter().map(|b| b.key.clone()).collect())
    }

    const DEFAULT_KEYS: [&str; 16] = [
        "alt+Tab",
        "alt+shift+Tab",
        "super+Return",
        "alt+F4",
        "super+a",
        "super+d",
        "super+Left",
        "super+Right",
        "super+Up",
        "super+Down",
        "alt+space",
        "XF86AudioLowerVolume",
        "XF86AudioRaiseVolume",
        "XF86AudioMute",
        "XF86MonBrightnessUp",
        "XF86MonBrightnessDown",
    ];

    #[test]
    fn pinned_defaults_load() {
        for ((v, text), commit) in REGISTRY.iter().zip(["97f28877", "e0a3970b"]) {
            assert_data("labwc", &format!("{v}.toml"));
            assert!(
                text.contains(&format!("at tag {v} (commit {commit}")),
                "{v}"
            );
            assert_eq!(pin(v, text).unwrap().len(), 16, "{v}");
        }
        let keys = defaults().unwrap();
        assert_eq!(keys.len(), 16);
        let (sheet, left) = to_sheet(None, defaults).unwrap();
        assert_eq!(left, LeftOut::default());
        assert_eq!(keys_in(&sheet, DEFAULTS), DEFAULT_KEYS);
        assert_eq!(sheet.binds.len(), 1);
        assert_eq!(
            (sheet.title.as_str(), sheet.provider.as_str()),
            ("labwc", "labwc")
        );
        let desc = |k: &str| {
            sheet.binds[DEFAULTS]
                .iter()
                .find(|b| b.key == k)
                .map(|b| b.desc.clone())
        };
        assert_eq!(
            desc("super+Return").as_deref(),
            Some("Execute lab-sensible-terminal")
        );
        assert_eq!(
            desc("super+Left").as_deref(),
            Some("SnapToEdge direction=left combine=yes")
        );
        assert_eq!(
            desc("alt+space").as_deref(),
            Some("ShowMenu menu=client-menu atCursor=no")
        );
        assert_eq!(
            desc("XF86MonBrightnessDown").as_deref(),
            Some("Execute brightnessctl set 10%-")
        );
        assert!(sheet.binds[DEFAULTS]
            .iter()
            .all(|b| b.action == b.desc && b.run.is_empty()));
    }

    #[test]
    fn version_picks_the_pin() {
        let run = |body: &str| {
            let bin = fake_bin("labwc", body);
            // No candidate file at all, whatever is installed: both XDG variables set but empty.
            let none = |k: &str| k.starts_with("XDG_CONFIG_").then(String::new);
            read(&none, path_of(&bin)).unwrap()
        };
        let (sheet, notes, source) =
            run("echo 'labwc 0.20.2 (+xwayland +nls +rsvg +libsfdo) wlroots-0.20.2'");
        assert_eq!(
            source,
            Some(pinned::source("0.20.2", Some("0.20.2"), false))
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 16);
        let (_, notes, source) = run("echo 'labwc 0.21.0 (+xwayland) wlroots-0.21.0'");
        assert_eq!(source, Some(pinned::source("0.20.3", Some("0.21.0"), true)));
        assert_eq!(
            notes,
            ["labwc 0.21.0: using the defaults of 0.20.3; add data/labwc/0.21.0.toml"]
        );
        let (sheet, notes, source) = run("exit 127");
        assert_eq!(source, Some(pinned::source("0.20.3", None, true)));
        assert_eq!(
            notes,
            ["labwc's version is unknown: using the defaults of 0.20.3"]
        );
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 16);
    }

    #[test]
    fn own_keys_alone_probe_nothing() {
        let root = parse_xml(
            r#"<labwc_config><keyboard><keybind key="W-x"><action name="Close"/></keybind></keyboard></labwc_config>"#,
        )
        .unwrap();
        let (sheet, _) = to_sheet(Some(root), || panic!("defaults loaded")).unwrap();
        assert_eq!(rows(&sheet), [row("labwc", "super+x", "Close")]);
    }

    /// `tests/fixtures/labwc/rc.xml`: synthetic.
    #[test]
    fn fixture() {
        let text = std::fs::read_to_string(format!(
            "{}/tests/fixtures/labwc/rc.xml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let (sheet, left) = binds(&text);
        // `<default/>` after the own keys: the defaults, W-a removed by the action-less keybind after them, A-F4
        // rebound at its later place.
        assert_eq!(
            keys_in(&sheet, "labwc defaults"),
            DEFAULT_KEYS
                .iter()
                .filter(|k| !["super+a", "alt+F4"].contains(k))
                .copied()
                .collect::<Vec<_>>()
        );
        assert_eq!(
            rows(&sheet)
                .into_iter()
                .filter(|(c, _, _)| c != "labwc defaults")
                .collect::<Vec<_>>(),
            [
                row("Launch", "super+e", "Execute foot"),
                row("Launch", "super+shift+e", "Execute foot -e htop"),
                row("Windows", "alt+F4", "Kill"),
                row("labwc", "super+1", "GoToDesktop to=1"),
            ]
        );
        assert_eq!(
            left,
            LeftOut {
                unknown: 2,
                unnamed: 0,
                several: 1,
                no_key: 0,
                unsendable: 1
            }
        );
    }

    #[test]
    fn default_and_own_keys_in_order() {
        let (sheet, _) = kb(r#"<default/><keybind key="W-x"><action name="Close"/></keybind>"#);
        let all = rows(&sheet);
        assert_eq!(all.len(), 17);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+x"]);
        // Own key before `<default/>`.
        let (sheet, _) = kb(r#"<keybind key="W-x"><action name="Close"/></keybind><default/>"#);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+x"]);
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 16);
        // A default rebound after `<default/>` is replaced, not appended, and takes the later place.
        let (sheet, _) =
            kb(r#"<!-- Mine --><default/><keybind key="W-d"><action name="Iconify"/></keybind>"#);
        assert!(!keys_in(&sheet, DEFAULTS).contains(&"super+d".to_string()));
        assert_eq!(keys_in(&sheet, "Mine"), ["super+d"]);
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 15);
        // A default rebound before `<default/>`: the default (later) wins.
        let (sheet, _) = kb(r#"<keybind key="W-d"><action name="Iconify"/></keybind><default/>"#);
        assert_eq!(keys_in(&sheet, "labwc"), Vec::<String>::new());
        assert!(keys_in(&sheet, DEFAULTS).contains(&"super+d".to_string()));
        // An own key bound twice: the later one, alone.
        let (sheet, _) = kb(r#"<keybind key="W-x"><action name="Close"/></keybind>
            <keybind key="W-y"><action name="Lower"/></keybind>
            <keybind key="W-x"><action name="Raise"/></keybind>"#);
        assert_eq!(
            rows(&sheet),
            [
                row("labwc", "super+y", "Lower"),
                row("labwc", "super+x", "Raise")
            ]
        );
    }

    #[test]
    fn an_actionless_keybind_removes_its_chord() {
        for unbind in [
            r#"<keybind key="W-a"/>"#,
            r#"<keybind key="W-a"><action name="None"/></keybind>"#,
            r#"<keybind key="W-a"><action/></keybind>"#,
            r#"<keybind key="W-a"><action command="x"/></keybind>"#,
            r#"<keybind key="W-a"><action name=""/></keybind>"#,
        ] {
            let (sheet, _) = kb(&format!("<default/>{unbind}"));
            let keys = keys_in(&sheet, DEFAULTS);
            assert_eq!(keys.len(), 15, "{unbind}");
            assert!(!keys.contains(&"super+a".to_string()), "{unbind}");
            assert!(keys_in(&sheet, "labwc").is_empty(), "{unbind}");
        }
        // Read, so it keeps the defaults away even with nothing listed.
        let (sheet, _) = kb(r#"<keybind key="W-a"/>"#);
        assert!(sheet.binds.is_empty());
    }

    #[test]
    fn defaults_when_no_keybind_is_read() {
        for text in [
            "<labwc_config/>",
            "<labwc_config><mouse/></labwc_config>",
            "<labwc_config><keyboard/></labwc_config>",
            "<labwc_config><keyboard><repeatRate>25</repeatRate></keyboard></labwc_config>",
            // Only keybinds labwc rejects, or without a key.
            r#"<labwc_config><keyboard><keybind key="Super-x"><action name="Close"/></keybind>
               <keybind><action name="Close"/></keybind></keyboard></labwc_config>"#,
            // Another root matches nothing.
            r#"<foo><keyboard><keybind key="W-x"><action name="Close"/></keybind></keyboard></foo>"#,
        ] {
            let (sheet, _) = binds(text);
            assert_eq!(keys_in(&sheet, DEFAULTS), DEFAULT_KEYS, "{text}");
            assert_eq!(sheet.binds.len(), 1, "{text}");
        }
        // Own keys and no `<default/>`: only them.
        let (sheet, _) = kb(r#"<keybind key="W-x"><action name="Close"/></keybind>"#);
        assert_eq!(rows(&sheet), [row("labwc", "super+x", "Close")]);
        // Every `<keyboard>` is read, and `openbox_config` as `labwc_config`; names in any case.
        let (sheet, _) = binds(
            r#"<OpenBox_Config><Keyboard><KeyBind Key="W-x"><Action Name="Close"/></KeyBind></Keyboard>
               <keyboard><keybind key="W-y"><action name="Lower"/></keybind><Default/></keyboard></OpenBox_Config>"#,
        );
        assert_eq!(keys_in(&sheet, "labwc"), ["super+x", "super+y"]);
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 16);
    }

    #[test]
    fn descriptions() {
        let (sheet, _) = kb(r#"
            <keybind key="W-e"><action name="Execute" command="foot"/></keybind>
            <keybind key="W-f"><action name="Execute"><command>foot  -e
               htop</command></action></keybind>
            <keybind key="W-g"><action name="GoToDesktop" to="right" wrap="no"/></keybind>
            <keybind key="W-h"><action name="MoveTo" x="1"><y>2</y><query><identifier>x</identifier></query></action></keybind>
            <keybind key="W-i"><action name="Close"/><action name="Raise"/></keybind>
            <keybind key="W-j"><action><name>Lower</name></action></keybind>
            <keybind key="W-k"><action name="Execute" execute="foot"/></keybind>
            <keybind key="W-l"><action name="None"/><action name="Raise"/></keybind>
        "#);
        assert_eq!(
            rows(&sheet),
            [
                row("labwc", "super+e", "Execute foot"),
                row("labwc", "super+f", "Execute foot -e htop"),
                row("labwc", "super+g", "GoToDesktop to=right wrap=no"),
                row("labwc", "super+h", "MoveTo x=1 y=2"),
                row("labwc", "super+i", "Close; Raise"),
                row("labwc", "super+j", "Lower"),
                row("labwc", "super+k", "Execute foot"),
                row("labwc", "super+l", "Raise"),
            ]
        );
    }

    /// labwc's own cases for `lab_xml_expand_dotted_attributes` (`t/xml.c` at 0.20.2).
    #[test]
    fn attributes_expand_as_labwc_expands_them() {
        for (before, after) in [
            (
                "<keybind name.action='ShowMenu' menu.action='root-menu' x.position.action='1' y.position.action='2'/>",
                "<keybind><action><name>ShowMenu</name><menu>root-menu</menu><position><x>1</x><y>2</y></position></action></keybind>",
            ),
            ("<AAA aaa='111' bbb='222'/>", "<AAA><aaa>111</aaa><bbb>222</bbb></AAA>"),
            (
                "<AAA aaa.bbb.ccc='111' ddd.ccc='222' eee.bbb.ccc='333'/>",
                "<AAA><ccc><bbb><aaa>111</aaa></bbb><ddd>222</ddd><bbb><eee>333</eee></bbb></ccc></AAA>",
            ),
            (
                "<AAA aaa.bbb.ccc='111' bbb.ccc='222' ddd.bbb.ccc='333'/>",
                "<AAA><ccc><bbb><aaa>111</aaa>222<ddd>333</ddd></bbb></ccc></AAA>",
            ),
            (
                "<AAA aaa.bbb='111' aaa.ddd='222'/>",
                "<AAA><bbb><aaa>111</aaa></bbb><ddd><aaa>222</aaa></ddd></AAA>",
            ),
            (
                "<AAA aaa.bbb='111' bbb='222' ccc.bbb='333'/>",
                "<AAA><bbb><aaa>111</aaa>222<ccc>333</ccc></bbb></AAA>",
            ),
            (
                "<AAA><BBB aaa.bbb='111'/><BBB aaa.bbb='111'/></AAA>",
                "<AAA><BBB><bbb><aaa>111</aaa></bbb></BBB><BBB><bbb><aaa>111</aaa></bbb></BBB></AAA>",
            ),
            (
                "<AAA bbb.ccc='111'><BBB>222</BBB></AAA>",
                "<AAA><ccc><bbb>111</bbb></ccc><BBB>222</BBB></AAA>",
            ),
            (
                "<AAA aaa..bbb.ccc.='111' />",
                "<AAA><ccc><bbb><aaa>111</aaa></bbb></ccc></AAA>",
            ),
        ] {
            assert_eq!(
                expand(parse_xml(before).unwrap()),
                parse_xml(after).unwrap(),
                "{before}"
            );
        }
        // So an action given as dotted attributes binds, and replaces a default.
        let (sheet, _) = kb(r#"<default/>
            <keybind key="W-a" name.action="Close"/>
            <keybind key="W-m" name.action="ShowMenu" menu.action="root-menu" x.position.action="1"/>"#);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+a", "super+m"]);
        assert_eq!(keys_in(&sheet, DEFAULTS).len(), 15);
        assert_eq!(
            rows(&sheet)
                .into_iter()
                .filter(|(c, _, _)| c == "labwc")
                .map(|(_, _, d)| d)
                .collect::<Vec<_>>(),
            ["Close", "ShowMenu menu=root-menu"]
        );
    }

    #[test]
    fn category_comments() {
        let (sheet, _) = kb(r#"
            <keybind key="W-a"><action name="Close"/></keybind>
            <!-- Launch
                 things -->
            <keybind key="W-b"><action name="Close"/></keybind>
            <!-- <keybind key="W-c"><action name="Close"/></keybind> -->
            <keybind key="W-d"><action name="Close"/></keybind>
            <!--   -->
            <keybind key="W-e"><action name="Close"/></keybind>
        "#);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+a"]);
        assert_eq!(
            keys_in(&sheet, "Launch things"),
            ["super+b", "super+d", "super+e"]
        );
        // A second `<keyboard>` starts again under `labwc`.
        let (sheet, _) = binds(
            r#"<labwc_config><keyboard><!-- A --><keybind key="W-a"><action name="Close"/></keybind></keyboard>
               <keyboard><keybind key="W-b"><action name="Close"/></keybind></keyboard></labwc_config>"#,
        );
        assert_eq!(keys_in(&sheet, "A"), ["super+a"]);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+b"]);
    }

    #[test]
    fn key_notation() {
        let k = |key: &str| {
            parse_key(key).map(|(m, s)| {
                let k = Key {
                    mods: m,
                    syms: s,
                    category: String::new(),
                    actions: vec!["x".into()],
                    bound: true,
                };
                listed(&k, &mut LeftOut::default())
            })
        };
        for (key, want) in [
            ("W-e", "super+e"),
            ("Mod4-e", "super+e"),
            ("A-S-Tab", "alt+shift+Tab"),
            ("Mod1-Tab", "alt+Tab"),
            ("C-A-Delete", "ctrl+alt+Delete"),
            ("S-W-x", "super+shift+x"),
            ("M-x", "mod5+x"),
            ("Mod5-x", "mod5+x"),
            // Keysym names ignore case, then lowercase.
            ("W-B", "super+b"),
            ("W-RETURN", "super+Return"),
            ("W-page_up", "super+Prior"),
            ("W-Prior", "super+Prior"),
            ("W-xf86audiomute", "super+XF86AudioMute"),
            ("W-AGRAVE", "super+agrave"),
            ("W-Greek_ALPHA", "super+Greek_alpha"),
            // The one-character fallback.
            ("W-ö", "super+odiaeresis"),
            ("W-Ö", "super+odiaeresis"),
            ("W-\t", "super+Tab"),
            ("W-\u{7f}", "super+Delete"),
            // libxkbcommon's `U<hex>` and `0x<hex>` names.
            ("W-U00C4", "super+adiaeresis"),
            ("W-u61", "super+a"),
            ("W-0x61", "super+a"),
            ("W-0xff0d", "super+Return"),
            // `-` is the minus key: `W--`, and a leading one.
            ("W--", "super+minus"),
            ("-", "minus"),
            ("XF86AudioMute", "XF86AudioMute"),
        ] {
            assert_eq!(k(key), Some(Some(want.to_string())), "{key}");
        }
        // Not keybind-find's to list or send, though labwc binds them.
        for key in ["H-x", "Mod3-x", "W-a-b", "w-a", "W-A", ""] {
            assert_eq!(k(key), Some(None), "{key}");
        }
        // Keysyms with no name: labwc binds them, keybind-find can't name them.
        for (key, sym) in [
            ("W-\u{4e2d}", "U+4E2D"),
            ("W-U4E2D", "U+4E2D"),
            ("W-\u{7}", "U+0007"),
            ("W-0x1234567", "0x1234567"),
        ] {
            assert_eq!(
                parse_key(key).map(|(_, s)| s),
                Some(vec![sym.into()]),
                "{key}"
            );
            assert_eq!(k(key), Some(None), "{key}");
        }
        // Rejected by labwc: long and lowercase modifier names that aren't keysyms, unknown keys.
        for key in [
            "Super-x",
            "Shift-x",
            "Control-x",
            "W-Return2",
            "W-nosuchkey",
            "W-U7",
            "W-U80",
            "W-Uzz",
            "W-0x0",
            "W-0x",
            "W-U+41",
            "W-0x+61",
            "W-\u{fdd0}",
        ] {
            assert_eq!(k(key), None, "{key}");
        }
        // `W-A` is Super+Alt with no key (`A` is a modifier); `W-a` and `W-B`/`W-b` are one chord.
        assert_eq!(parse_key("W-A"), Some((0b1100, vec![])));
        assert_eq!(parse_key("W-B"), parse_key("W-b"));
    }

    #[test]
    fn same_chord_however_written() {
        let (sheet, _) = kb(r#"<keybind key="W-B"><action name="Close"/></keybind>
            <keybind key="Mod4-b"><action name="Lower"/></keybind>"#);
        assert_eq!(rows(&sheet), [row("labwc", "super+b", "Lower")]);
    }

    #[test]
    fn left_out_counts_and_note() {
        let (sheet, left) = kb(r#"
            <keybind key="Super-x"><action name="Close"/></keybind>
            <keybind key="W-Return2"><action name="Close"/></keybind>
            <keybind key="W-a-b"><action name="Close"/></keybind>
            <keybind key="H-x"><action name="Close"/></keybind>
            <keybind key="W-A"><action name="Close"/></keybind>
            <keybind key="W-中"><action name="Close"/></keybind>
            <keybind key="W-z"><action name="Close"/></keybind>
        "#);
        assert_eq!(keys_in(&sheet, "labwc"), ["super+z"]);
        assert_eq!(
            left,
            LeftOut {
                unknown: 2,
                unnamed: 1,
                several: 1,
                no_key: 1,
                unsendable: 1
            }
        );
        assert_eq!(
            left.note().as_deref(),
            Some(
                "leaving out: 2 with an unknown modifier or key name (labwc binds nothing), 1 with a key \
                 keybind-find has no name for (labwc binds it), 1 with several keys \
                 (labwc fires on any of them), 1 with no key, 1 with an H or Mod3 modifier (wtype \
                 can't send it)"
            )
        );
        assert_eq!(LeftOut::default().note(), None);
    }

    // --- which file ------------------------------------------------------------------------------------------------

    fn tmp(name: &str) -> PathBuf {
        let d = crate::test_tmp().join(format!("kbf-labwc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(dir: &Path, body: &str) -> PathBuf {
        std::fs::create_dir_all(dir.join("labwc")).unwrap();
        let p = dir.join("labwc/rc.xml");
        std::fs::write(&p, body).unwrap();
        p
    }

    fn rc(key: &str) -> String {
        format!(
            "<labwc_config><keyboard><keybind key=\"{key}\"><action name=\"Close\"/></keybind></keyboard></labwc_config>"
        )
    }

    /// The own keys (category `labwc`) and notes of the lookup under `vars`.
    fn look(vars: &[(&str, String)]) -> (Vec<String>, Vec<String>) {
        let env = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        let mut notes = Vec::new();
        let root = lookup(&env, &mut notes);
        let (sheet, _) = to_sheet(root, defaults).unwrap();
        let own = keys_in(&sheet, "labwc");
        // No own key here means the built-in keys, all of them.
        if own.is_empty() {
            assert_eq!(keys_in(&sheet, DEFAULTS), DEFAULT_KEYS, "{vars:?}");
        }
        (own, notes)
    }

    #[test]
    fn candidates_from_env() {
        let c = |vars: &[(&str, &str)]| {
            let env = |k: &str| {
                vars.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            };
            candidates(&env)
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            c(&[("HOME", "/h")]),
            ["/h/.config/labwc/rc.xml", "/etc/xdg/labwc/rc.xml"]
        );
        assert_eq!(
            c(&[
                ("HOME", "/h"),
                ("XDG_CONFIG_HOME", "/x"),
                ("XDG_CONFIG_DIRS", "a:b")
            ]),
            ["/x/labwc/rc.xml", "a/labwc/rc.xml", "b/labwc/rc.xml"]
        );
        // Set but empty: nothing from it, no default.
        assert_eq!(
            c(&[
                ("HOME", "/h"),
                ("XDG_CONFIG_HOME", ""),
                ("XDG_CONFIG_DIRS", "")
            ]),
            Vec::<String>::new()
        );
        // `XDG_CONFIG_HOME` is split on `:` too (`find_dir` splits every prefix).
        assert_eq!(
            c(&[("XDG_CONFIG_HOME", "/x:/z"), ("XDG_CONFIG_DIRS", "/y")]),
            ["/x/labwc/rc.xml", "/z/labwc/rc.xml", "/y/labwc/rc.xml"]
        );
        // Empty entries and duplicates kept.
        assert_eq!(
            c(&[("XDG_CONFIG_HOME", "/x"), ("XDG_CONFIG_DIRS", "/x::/y")]),
            [
                "/x/labwc/rc.xml",
                "/x/labwc/rc.xml",
                "/labwc/rc.xml",
                "/y/labwc/rc.xml"
            ]
        );
    }

    #[test]
    fn lookup_takes_the_first_non_empty_file() {
        let d = tmp("lookup");
        let (home, a, b) = (d.join("home"), d.join("a"), d.join("b"));
        let s = |p: &Path| p.display().to_string();
        let vars = |h: &str, dirs: &str| {
            vec![
                ("HOME", s(&d.join("nohome"))),
                ("XDG_CONFIG_HOME", h.to_string()),
                ("XDG_CONFIG_DIRS", dirs.to_string()),
            ]
        };
        let dirs = format!("{}:{}", s(&a), s(&b));
        put(&a, &rc("W-a"));
        put(&b, &rc("W-b"));
        // XDG_CONFIG_HOME set, no file there: the dirs in order.
        assert_eq!(
            look(&vars(&s(&home), &dirs)),
            (vec!["super+a".into()], vec![])
        );
        assert_eq!(
            look(&vars(&s(&home), &format!("{}:{}", s(&b), s(&a)))).0,
            ["super+b"]
        );
        // Unset: $HOME/.config.
        put(&d.join("h2/.config"), &rc("W-h"));
        let unset = vec![
            ("HOME", s(&d.join("h2"))),
            ("XDG_CONFIG_DIRS", dirs.clone()),
        ];
        assert_eq!(look(&unset).0, ["super+h"]);
        // Set but empty: no $HOME/.config fallback; the XDG_CONFIG_DIRS file read.
        let empty = vec![
            ("HOME", s(&d.join("h2"))),
            ("XDG_CONFIG_HOME", String::new()),
            ("XDG_CONFIG_DIRS", s(&a)),
        ];
        assert_eq!(look(&empty).0, ["super+a"]);
        // XDG_CONFIG_DIRS set but empty: nothing, so the defaults (no /etc/xdg).
        let (own, notes) = look(&vars(&s(&home), ""));
        assert!(own.is_empty() && notes.is_empty());
        // A 0-byte home file is passed over, and one that can't be opened (unless root, who opens it anyway).
        let p = put(&home, "");
        assert_eq!(look(&vars(&s(&home), &dirs)).0, ["super+a"]);
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&p, rc("W-h")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::File::open(&p).is_err() {
                assert_eq!(
                    look(&vars(&s(&home), &dirs)),
                    (vec!["super+a".into()], vec![])
                );
            }
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        // A malformed home file wins anyway: the defaults, one note, the next file not read.
        std::fs::write(&p, "<labwc_config><keyboard>").unwrap();
        let (own, notes) = look(&vars(&s(&home), &dirs));
        assert!(own.is_empty());
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].starts_with(&s(&p)) && notes[0].ends_with("; listing labwc's built-in keys"),
            "{notes:?}"
        );
        // `openbox_config` loads as `labwc_config`; another root lists the defaults, silently.
        std::fs::write(&p, rc("W-o").replace("labwc_config", "openbox_config")).unwrap();
        assert_eq!(
            look(&vars(&s(&home), &dirs)),
            (vec!["super+o".into()], vec![])
        );
        std::fs::write(&p, rc("W-o").replace("labwc_config", "foo")).unwrap();
        assert_eq!(look(&vars(&s(&home), &dirs)), (vec![], vec![]));
        // Over keybind-find's 4 MiB, or not a regular file: the defaults and a note, the next file not read.
        let big = format!(
            "<labwc_config><!-- {} --></labwc_config>",
            "x".repeat(4 << 20)
        );
        std::fs::write(&p, big).unwrap();
        let (own, notes) = look(&vars(&s(&home), &dirs));
        assert!(own.is_empty());
        assert!(notes[0].contains("larger than 4 MiB"), "{notes:?}");
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        let (own, notes) = look(&vars(&s(&home), &dirs));
        assert!(own.is_empty());
        assert!(notes[0].contains("not a regular file"), "{notes:?}");
        // Nothing found: the defaults, silently.
        let none = vars(&s(&d.join("x")), &s(&d.join("y")));
        assert_eq!(look(&none), (vec![], vec![]));
        let _ = std::fs::remove_dir_all(&d);
    }
}
