//! Cinnamon and MATE: the window manager's, the desktop's and the media keys' shortcuts and the custom shortcuts, from
//! `gsettings`, read as GNOME's are (`gnome.rs`); MATE's custom shortcuts are found with `dconf list`. Commands are
//! shown, never run.

use super::gnome::{accel_key, describe, list_recursively, settings, strings};
use crate::context::run_for;
use crate::sheet::{Bind, Sheet};
use anyhow::{anyhow, Context as _};
use std::process::Command;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

/// One desktop's settings: its schemas and categories, and where its custom shortcuts are.
pub struct Desktop {
    name: &'static str,
    label: &'static str,
    schemas: &'static [(&'static str, &'static str)],
    /// The key listing the custom shortcuts' names (in whichever schema has it); `None`: `dconf list` the directory.
    list_key: Option<&'static str>,
    /// The relocatable schema each custom shortcut is read with, at `<dir><name>/`.
    custom: &'static str,
    dir: &'static str,
    /// The custom shortcut's command key, its description when it has no name.
    command: &'static str,
}

/// Cinnamon: the schemas its Keyboard settings show (cinnamon-settings' `KeybindingTable.py` at 6.6.9).
pub const CINNAMON: Desktop = Desktop {
    name: "cinnamon",
    label: "Cinnamon",
    schemas: &[
        ("org.cinnamon.desktop.keybindings", "cinnamon"),
        ("org.cinnamon.desktop.keybindings.wm", "window manager"),
        ("org.cinnamon.desktop.keybindings.media-keys", "media keys"),
    ],
    list_key: Some("custom-list"),
    custom: "org.cinnamon.desktop.keybindings.custom-keybinding",
    dir: "/org/cinnamon/desktop/keybindings/custom-keybindings/",
    command: "command",
};

/// MATE: Marco's keys and mate-settings-daemon's media keys; custom shortcuts have no list key, so mate-settings-daemon
/// lists the directory (`dconf_util_list_subdirs`) and so does this.
pub const MATE: Desktop = Desktop {
    name: "mate",
    label: "MATE",
    schemas: &[
        ("org.mate.Marco.global-keybindings", "window manager"),
        ("org.mate.Marco.window-keybindings", "window manager"),
        ("org.mate.SettingsDaemon.plugins.media-keys", "media keys"),
    ],
    list_key: None,
    custom: "org.mate.control-center.keybinding",
    dir: "/org/mate/desktop/keybindings/",
    command: "action",
};

pub fn sheet(d: Desktop) -> anyhow::Result<Sheet> {
    let (sheet, notes) = read(&d, |_| {})?;
    if !notes.is_empty() {
        eprintln!("keybind-find: {}: {}", d.name, notes.join("; "));
    }
    Ok(sheet)
}

/// `dconf list <dir>`'s names that are directories, without their `/`.
fn dconf_dirs(dir: &str, setup: impl Fn(&mut Command)) -> anyhow::Result<Vec<String>> {
    let mut cmd = Command::new("dconf");
    cmd.args(["list", dir])
        .env("LC_ALL", "C.UTF-8")
        .env("MISE_NOT_FOUND_AUTO_INSTALL", "0");
    setup(&mut cmd);
    let out = run_for(cmd, TIMEOUT).with_context(|| format!("running dconf list {dir}"))?;
    if out.trim().is_empty() {
        anyhow::bail!("dconf list {dir} printed nothing");
    }
    Ok(out
        .lines()
        .filter_map(|l| l.strip_suffix('/'))
        .map(str::to_string)
        .collect())
}

/// The sheet and the notes for stderr. An error when no schema could be read (`gsettings` missing, or every schema
/// failing).
fn read(d: &Desktop, setup: impl Fn(&mut Command)) -> anyhow::Result<(Sheet, Vec<String>)> {
    let mut sheet = Sheet {
        title: d.name.into(),
        provider: d.name.into(),
        binds: Default::default(),
    };
    let mut left_out = 0;
    let (mut missing, mut failed) = (Vec::<String>::new(), Vec::new());
    let mut first_err = None;
    let mut read_any = false;
    let mut names = Vec::new();
    let mut push =
        |category: &str, accel: &str, desc: String, action: String, left_out: &mut u32| {
            match accel_key(accel) {
                Some(Some(key)) => sheet.binds.entry(category.into()).or_default().push(Bind {
                    key,
                    desc,
                    action,
                    when: Default::default(),
                    run: Vec::new(),
                }),
                Some(None) => {}
                None => *left_out += 1,
            }
        };
    // Notes the failure; true when the program hung (a stuck dconf or D-Bus), which every later run would too.
    let mut fail = |schema: &str, e: anyhow::Error| {
        let why = format!("{e:#}");
        if why.contains("No such schema") {
            if !missing.iter().any(|m| m == schema) {
                missing.push(schema.to_string());
            }
            return false;
        }
        let hung = why.contains("did not answer within");
        failed.push(if hung {
            format!("{why} (stopped reading {}'s settings there)", d.label)
        } else {
            why
        });
        first_err.get_or_insert(e);
        hung
    };
    let mut hung = false;
    for &(schema, category) in d.schemas {
        let text = match list_recursively(schema, &setup) {
            Ok(t) => t,
            Err(e) => {
                hung = fail(schema, e);
                if hung {
                    break;
                }
                continue;
            }
        };
        read_any = true;
        // A child schema's lines carry the child's id.
        for (_, key, value) in settings(&text).into_iter().filter(|(s, ..)| s == schema) {
            if Some(key.as_str()) == d.list_key {
                names = strings(&value).unwrap_or_default();
                continue;
            }
            for accel in strings(&value).unwrap_or_default() {
                push(category, &accel, describe(&key), key.clone(), &mut left_out);
            }
        }
    }
    if !read_any {
        return Err(first_err.unwrap_or_else(|| {
            anyhow!(
                "gsettings: no {} keybinding schema is installed ({})",
                d.label,
                missing.join(", ")
            )
        }));
    }
    let mut no_list = None;
    if !hung && d.list_key.is_none() {
        names = dconf_dirs(d.dir, &setup).unwrap_or_else(|e| {
            no_list = Some(format!("no custom shortcuts: {e:#}"));
            Vec::new()
        });
    }
    for (i, name) in names.iter().enumerate() {
        if hung {
            break;
        }
        // A name listed twice is one shortcut; `__dummy__` is none: Cinnamon's settings toggle it in to signal a
        // change, and Cinnamon skips it (js/ui/keybindings.js).
        if names[..i].contains(name) || name == "__dummy__" {
            continue;
        }
        if name.is_empty() || name.contains('/') {
            left_out += 1;
            continue;
        }
        let text = match list_recursively(&format!("{}:{}{name}/", d.custom, d.dir), &setup) {
            Ok(t) => t,
            Err(e) => {
                hung = fail(d.custom, e);
                continue;
            }
        };
        let get = |key: &str| {
            settings(&text)
                .into_iter()
                .find(|(s, k, _)| s == d.custom && k == key)
                .and_then(|(_, _, v)| strings(&v))
                .unwrap_or_default()
        };
        let first = |key| get(key).into_iter().next().unwrap_or_default();
        let (title, command) = (first("name"), first(d.command));
        let desc = [&title, &command]
            .into_iter()
            .find(|t| !t.is_empty())
            .map_or_else(|| "custom shortcut".into(), |t| t.clone());
        // Cinnamon's `binding` is a list, MATE's one string.
        for accel in get("binding") {
            push(
                "custom",
                &accel,
                desc.clone(),
                command.clone(),
                &mut left_out,
            );
        }
    }
    let mut notes = Vec::new();
    if !missing.is_empty() {
        notes.push(format!("schema not installed: {}", missing.join(", ")));
    }
    notes.extend(failed);
    notes.extend(no_list);
    if left_out > 0 {
        let shortcuts = if left_out == 1 {
            "shortcut"
        } else {
            "shortcuts"
        };
        notes.push(format!(
            "leaving out {left_out} {shortcuts} keybind-find can't send (Above_Tab, a modifier other than ctrl, \
             shift, alt and super, a key not shaped like a keysym name, or a custom shortcut name that isn't one)"
        ));
    }
    Ok((sheet, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/cinnamon")
            .join(name)
    }

    fn rows<'a>(s: &'a Sheet, category: &str) -> Vec<(&'a str, &'a str)> {
        s.binds
            .get(category)
            .map(|b| {
                b.iter()
                    .map(|b| (b.key.as_str(), b.desc.as_str()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Stand-in tools (`gsettings`, `dconf`) each running its body, in their own directory; returns the directory.
    fn fake(name: &str, tools: &[(&str, &str)]) -> PathBuf {
        let bin = crate::test_tmp().join(format!("kbf-cinnamon-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        for (tool, body) in tools {
            // Written by `sh`, not by this process (ETXTBSY: see `xfce.rs`'s `fake`).
            let ok = Command::new("sh")
                .args([
                    "-c",
                    "printf '#!/bin/sh\\n%s\\n' \"$2\" > \"$1\" && chmod 755 \"$1\"",
                    "sh",
                ])
                .arg(bin.join(tool))
                .arg(body)
                .status()
                .unwrap();
            assert!(ok.success());
        }
        bin
    }

    fn path(bin: &Path) -> impl Fn(&mut Command) {
        let bin = bin.to_path_buf();
        move |c: &mut Command| {
            c.env("PATH", &bin);
        }
    }

    /// A `gsettings` answering `list-recursively <schema>` with each fixture file, then the `case` lines `extra`
    /// gives, else `No such schema`, exit 1. It checks it runs with `LC_ALL=C.UTF-8`.
    fn gsettings(files: &[(&str, &str)], extra: &str) -> String {
        let arms: String = files
            .iter()
            .map(|(schema, file)| {
                format!(
                    "'list-recursively {schema}') /bin/cat '{}';;\n",
                    fixture(file).display()
                )
            })
            .collect();
        format!(
            "[ \"$LC_ALL\" = C.UTF-8 ] || exit 9\ncase \"$*\" in\n{arms}{extra}\n\
             *) echo \"No such schema “$2”\" >&2; exit 1;;\nesac"
        )
    }

    const CINNAMON_FILES: [(&str, &str); 3] = [
        ("org.cinnamon.desktop.keybindings", "list-cinnamon.txt"),
        (
            "org.cinnamon.desktop.keybindings.wm",
            "list-cinnamon-wm.txt",
        ),
        (
            "org.cinnamon.desktop.keybindings.media-keys",
            "list-cinnamon-media-keys.txt",
        ),
    ];
    const MATE_FILES: [(&str, &str); 3] = [
        ("org.mate.Marco.global-keybindings", "list-marco-global.txt"),
        ("org.mate.Marco.window-keybindings", "list-marco-window.txt"),
        (
            "org.mate.SettingsDaemon.plugins.media-keys",
            "list-mate-media-keys.txt",
        ),
    ];
    const CC: &str = "org.cinnamon.desktop.keybindings.custom-keybinding";
    const CP: &str = "/org/cinnamon/desktop/keybindings/custom-keybindings";
    const MC: &str = "org.mate.control-center.keybinding";
    const MP: &str = "/org/mate/desktop/keybindings";

    /// Every accelerator set in the fixtures, `''` and `disabled` aside.
    fn accelerators(files: &[(&str, &str)]) -> usize {
        files
            .iter()
            .flat_map(|(_, f)| settings(&std::fs::read_to_string(fixture(f)).unwrap()))
            .filter_map(|(_, _, v)| strings(&v))
            .flatten()
            .filter(|a| !a.is_empty() && a != "disabled")
            .count()
    }

    fn total(s: &Sheet) -> usize {
        s.binds.values().map(Vec::len).sum()
    }

    #[test]
    fn upstream_cinnamon_defaults() {
        let bin = fake("cin", &[("gsettings", &gsettings(&CINNAMON_FILES, ""))]);
        let (s, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert_eq!(
            (s.title.as_str(), s.provider.as_str()),
            ("cinnamon", "cinnamon")
        );
        assert!(rows(&s, "window manager").contains(&("alt+F4", "close")));
        assert!(rows(&s, "window manager").contains(&("ctrl+alt+Left", "switch to workspace left")));
        assert!(rows(&s, "cinnamon").contains(&("super+l", "looking glass keybinding")));
        assert!(rows(&s, "media keys").contains(&("XF86AudioRaiseVolume", "volume up")));
        assert!(rows(&s, "custom").is_empty());
        // Every accelerator is listed but muffin's two Above_Tab ones (switch-group and its backward).
        assert_eq!(total(&s), accelerators(&CINNAMON_FILES) - 2);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("leaving out 2 shortcuts"), "{notes:?}");
    }

    #[test]
    fn upstream_mate_defaults() {
        let bin = fake(
            "mate",
            &[
                ("gsettings", &gsettings(&MATE_FILES, "")),
                (
                    "dconf",
                    "[ \"$*\" = 'list /org/mate/desktop/keybindings/' ] || exit 9",
                ),
            ],
        );
        let (s, notes) = read(&MATE, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert_eq!((s.title.as_str(), s.provider.as_str()), ("mate", "mate"));
        let wm = rows(&s, "window manager");
        assert!(wm.contains(&("alt+F4", "close")), "{wm:?}");
        assert!(wm.contains(&("alt+F2", "panel run dialog")), "{wm:?}");
        assert!(rows(&s, "media keys").contains(&("ctrl+alt+l", "screensaver")));
        assert_eq!(total(&s), accelerators(&MATE_FILES));
        // No custom shortcuts in dconf: one note, the rest listed.
        assert_eq!(
            notes,
            ["no custom shortcuts: dconf list /org/mate/desktop/keybindings/ printed nothing"]
        );
    }

    #[test]
    fn mixed_values() {
        let bin = fake(
            "mixed",
            &[(
                "gsettings",
                &gsettings(
                    &[("org.cinnamon.desktop.keybindings", "list-mixed.txt")],
                    "",
                ),
            )],
        );
        let (s, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        // `@as []`, `['']`, `disabled` and the non-strings list nothing; a key bound twice is two rows; the child
        // schema's line and `custom-list` are no rows.
        assert_eq!(
            rows(&s, "cinnamon"),
            [
                ("super+t", "mod4"),
                ("super+apostrophe", "quoted"),
                ("super+F1", "twice"),
                ("ctrl+alt+F1", "twice"),
                ("super+3", "run command 3"),
            ]
        );
        assert_eq!(s.binds.len(), 1);
        // The other schemas (and the custom shortcuts' schema, for `custom-list`'s names) missing; `<Hyper>` and
        // Above_Tab counted.
        assert_eq!(
            notes[0],
            "schema not installed: org.cinnamon.desktop.keybindings.wm, \
             org.cinnamon.desktop.keybindings.media-keys, org.cinnamon.desktop.keybindings.custom-keybinding"
        );
        assert!(notes[1].starts_with("leaving out 2 shortcuts"), "{notes:?}");
    }

    #[test]
    fn cinnamon_custom_shortcuts() {
        let list = "org.cinnamon.desktop.keybindings custom-list ['custom0', 'custom1', '__dummy__', 'a/b', '', \
                    'custom0', 'gone']\norg.cinnamon.desktop.keybindings show-desklets ['<Super>s']";
        let custom = |name: &str, binding: &str, command: &str| {
            format!(
                "echo \"{CC} binding {binding}\"; echo \"{CC} command '{command}'\"; echo \"{CC} name '{name}'\";;"
            )
        };
        let bin = fake(
            "cincustom",
            &[(
                "gsettings",
                &gsettings(
                    &[],
                    &format!(
                        "'list-recursively org.cinnamon.desktop.keybindings') printf '%s\\n' \"{list}\";;\n\
                         'list-recursively {CC}:{CP}/custom0/') {}\n\
                         'list-recursively {CC}:{CP}/custom1/') {}\n\
                         'list-recursively {CC}:{CP}/gone/') echo 'dconf: boom' >&2; exit 1;;",
                        custom("Terminal", "['<Super>Return', '<Primary><Alt>t']", "gnome-terminal"),
                        custom("", "['<Super>F9']", "firefox --new-window"),
                    ),
                ),
            )],
        );
        let (s, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert_eq!(
            rows(&s, "custom"),
            [
                ("super+Return", "Terminal"),
                ("ctrl+alt+t", "Terminal"),
                ("super+F9", "firefox --new-window"),
            ]
        );
        assert_eq!(s.binds["custom"][0].action, "gnome-terminal");
        assert_eq!(rows(&s, "cinnamon"), [("super+s", "show desklets")]);
        // `a/b` and `''` counted; `__dummy__` and the repeat skipped; the one gsettings refused a note.
        assert!(notes.iter().any(|n| n.contains("dconf: boom")), "{notes:?}");
        assert!(
            notes.last().unwrap().starts_with("leaving out 2 shortcuts"),
            "{notes:?}"
        );
    }

    #[test]
    fn mate_custom_shortcuts() {
        let custom = |name: &str, binding: &str, action: &str| {
            format!(
                "echo \"{MC} action '{action}'\"; echo \"{MC} binding '{binding}'\"; echo \"{MC} name '{name}'\";;"
            )
        };
        let g = gsettings(
            &MATE_FILES[..1],
            &format!(
                "'list-recursively {MC}:{MP}/custom0/') {}\n\
                 'list-recursively {MC}:{MP}/custom1/') {}\n\
                 'list-recursively {MC}:{MP}/other/') {}",
                custom("Terminal", "<Mod4>t", "mate-terminal"),
                custom("", "<Control><Alt>c", "caja"),
                custom("", "", ""),
            ),
        );
        let bin = fake(
            "matecustom",
            &[
                ("gsettings", &g),
                (
                    "dconf",
                    "[ \"$LC_ALL\" = C.UTF-8 ] || exit 9\n\
                     [ \"$*\" = 'list /org/mate/desktop/keybindings/' ] || exit 9\n\
                     printf 'custom0/\\ncustom1/\\nfile\\nother/\\n'",
                ),
            ],
        );
        let (s, notes) = read(&MATE, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert_eq!(
            rows(&s, "custom"),
            [("super+t", "Terminal"), ("ctrl+alt+c", "caja")]
        );
        assert_eq!(s.binds["custom"][1].action, "caja");
        // Only the two schemas not given are a note.
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("schema not installed"), "{notes:?}");
        // dconf absent, failing or printing nothing: no custom shortcuts, one note, the rest still listed.
        for (name, dconf, why) in [
            ("nodconf", None, "running dconf list"),
            (
                "dconf1",
                Some("echo 'error: boom' >&2; exit 1"),
                "error: boom",
            ),
            ("dconfempty", Some("exit 0"), "printed nothing"),
        ] {
            let mut tools = vec![("gsettings", g.as_str())];
            tools.extend(dconf.map(|d| ("dconf", d)));
            let bin = fake(name, &tools);
            let (s, notes) = read(&MATE, path(&bin)).unwrap();
            let _ = std::fs::remove_dir_all(&bin);
            assert!(rows(&s, "custom").is_empty(), "{name}");
            assert!(!rows(&s, "window manager").is_empty(), "{name}");
            let custom: Vec<_> = notes
                .iter()
                .filter(|n| n.contains("no custom shortcuts"))
                .collect();
            assert_eq!(custom.len(), 1, "{name}: {notes:?}");
            assert!(custom[0].contains(why), "{name}: {notes:?}");
        }
    }

    #[test]
    fn failures() {
        // gsettings not installed: one error.
        let none = crate::test_tmp().join(format!("kbf-cinnamon-none-{}", std::process::id()));
        let e = read(&CINNAMON, path(&none)).unwrap_err();
        assert!(format!("{e:#}").contains("running gsettings"), "{e:#}");
        // No schema installed: one error naming them.
        let bin = fake("noschema", &[("gsettings", &gsettings(&[], ""))]);
        for (d, label) in [(&CINNAMON, "Cinnamon"), (&MATE, "MATE")] {
            let e = read(d, path(&bin)).unwrap_err();
            assert!(
                format!("{e:#}").contains(&format!("no {label} keybinding schema is installed")),
                "{e:#}"
            );
        }
        let _ = std::fs::remove_dir_all(&bin);
        // Only the window manager's schema installed: its keys listed, the others named.
        let bin = fake(
            "wmonly",
            &[("gsettings", &gsettings(&CINNAMON_FILES[1..2], ""))],
        );
        let (s, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert!(rows(&s, "window manager").contains(&("alt+F4", "close")));
        assert_eq!(
            notes[0],
            "schema not installed: org.cinnamon.desktop.keybindings, org.cinnamon.desktop.keybindings.media-keys"
        );
        // Another failure is a note, the rest still listed.
        let bin = fake(
            "other",
            &[(
                "gsettings",
                &gsettings(
                    &CINNAMON_FILES[1..],
                    "'list-recursively org.cinnamon.desktop.keybindings') echo boom >&2; exit 1;;",
                ),
            )],
        );
        let (s, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert!(!rows(&s, "media keys").is_empty());
        assert!(notes.iter().any(|n| n.contains("boom")), "{notes:?}");
        // A gsettings that hangs stops the reading: no later run (nor dconf) waits its 2 s too.
        let bin = fake(
            "hang",
            &[
                (
                    "gsettings",
                    &gsettings(
                        &MATE_FILES[..1],
                        "'list-recursively org.mate.Marco.window-keybindings') exec /bin/sleep 10;;\n\
                         'list-recursively org.mate.SettingsDaemon.plugins.media-keys') exec /bin/sleep 10;;",
                    ),
                ),
                ("dconf", "exec /bin/sleep 10"),
            ],
        );
        let start = std::time::Instant::now();
        let (s, notes) = read(&MATE, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert!(start.elapsed() >= TIMEOUT && start.elapsed() < TIMEOUT * 2);
        assert!(!rows(&s, "window manager").is_empty());
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].ends_with("(stopped reading MATE's settings there)"),
            "{notes:?}"
        );
        // A hang on a custom shortcut stops it too.
        let bin = fake(
            "hangcustom",
            &[(
                "gsettings",
                &gsettings(
                    &[],
                    &format!(
                        "'list-recursively org.cinnamon.desktop.keybindings') \
                         echo \"org.cinnamon.desktop.keybindings custom-list ['a', 'b']\";;\n\
                         'list-recursively {CC}:'*) exec /bin/sleep 10;;"
                    ),
                ),
            )],
        );
        let start = std::time::Instant::now();
        let (_, notes) = read(&CINNAMON, path(&bin)).unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        assert!(start.elapsed() >= TIMEOUT && start.elapsed() < TIMEOUT * 2);
        assert!(
            notes
                .iter()
                .any(|n| n.contains("stopped reading Cinnamon's")),
            "{notes:?}"
        );
    }

    /// The real `gsettings` on trimmed upstream schemas compiled into a temp dir, with the memory backend. Skipped,
    /// with a message, without `gsettings` or `glib-compile-schemas`.
    #[test]
    fn real_gsettings() {
        let has = |p: &str, arg: &str| {
            Command::new(p)
                .arg(arg)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !has("gsettings", "--version") || !has("glib-compile-schemas", "--version") {
            eprintln!("skipping: gsettings or glib-compile-schemas is not installed");
            return;
        }
        let tmp = crate::test_tmp().join(format!("kbf-cinnamon-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let schemas = tmp.join("schemas");
        std::fs::create_dir_all(&schemas).unwrap();
        for f in std::fs::read_dir(fixture("schemas")).unwrap() {
            let f = f.unwrap().path();
            std::fs::copy(&f, schemas.join(f.file_name().unwrap())).unwrap();
        }
        let ok = Command::new("glib-compile-schemas")
            .args(["--strict"])
            .arg(&schemas)
            .status()
            .unwrap();
        assert!(ok.success());
        std::fs::write(tmp.join("dconf-profile"), "").unwrap();
        let env = |backend: &'static str| {
            let (schemas, tmp) = (schemas.clone(), tmp.clone());
            move |c: &mut Command| {
                c.env("GSETTINGS_SCHEMA_DIR", &schemas)
                    .env("GSETTINGS_BACKEND", backend)
                    .env("HOME", tmp.join("home"))
                    .env("XDG_CONFIG_HOME", tmp.join("config"))
                    .env("XDG_DATA_HOME", tmp.join("data"))
                    .env("XDG_DATA_DIRS", tmp.join("dirs"))
                    .env("XDG_RUNTIME_DIR", tmp.join("run"))
                    // An empty dconf profile: no system database of the host's under MATE's custom shortcuts.
                    .env("DCONF_PROFILE", tmp.join("dconf-profile"));
            }
        };
        let (s, notes) = read(&CINNAMON, env("memory")).unwrap();
        assert_eq!(
            rows(&s, "window manager"),
            [
                ("alt+F4", "close"),
                ("ctrl+alt+Left", "switch to workspace left"),
                ("alt+F5", "unmaximize"),
            ]
        );
        assert!(rows(&s, "cinnamon").contains(&("super+l", "looking glass keybinding")));
        assert_eq!(
            rows(&s, "media keys"),
            [
                ("XF86Calculator", "calculator"),
                ("ctrl+alt+l", "screensaver"),
                ("XF86ScreenSaver", "screensaver"),
                ("ctrl+alt+t", "terminal"),
                ("XF86AudioRaiseVolume", "volume up"),
            ]
        );
        // Only the Above_Tab default is left out.
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("leaving out 1 shortcut "), "{notes:?}");
        let (s, notes) = read(&MATE, env("memory")).unwrap();
        assert_eq!(
            rows(&s, "window manager"),
            [
                ("alt+F2", "panel run dialog"),
                ("ctrl+alt+Left", "switch to workspace left"),
                ("alt+space", "activate window menu"),
                ("alt+F7", "begin move"),
                ("alt+F4", "close"),
                ("alt+F10", "toggle maximized"),
            ]
        );
        assert_eq!(rows(&s, "media keys").len(), 4, "{s:?}");
        // Nothing in dconf (or no dconf): one note.
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("no custom shortcuts"), "{notes:?}");
        // A custom shortcut, set through the keyfile backend (the memory one forgets between runs), read back.
        let p = format!("{CP}/custom0/");
        for args in [
            vec![
                "set",
                "org.cinnamon.desktop.keybindings",
                "custom-list",
                "['custom0']",
            ],
            vec!["set", &format!("{CC}:{p}"), "binding", "['<Super>Return']"],
            vec!["set", &format!("{CC}:{p}"), "command", "it's"],
        ] {
            let mut cmd = Command::new("gsettings");
            cmd.args(&args);
            env("keyfile")(&mut cmd);
            assert!(cmd.status().unwrap().success(), "{args:?}");
        }
        let (s, _) = read(&CINNAMON, env("keyfile")).unwrap();
        assert_eq!(rows(&s, "custom"), [("super+Return", "it's")]);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
