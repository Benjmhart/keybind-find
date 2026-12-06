# Cinnamon's or MATE's keys as the desktop's own libraries read them, for tests/e2e/oracle.py:
# `python3 -I oracle-gsettings.py cinnamon|mate`. Every key of the desktop's keybinding schemas through GIO's
# Gio.Settings (not gsettings' text, which keybind-find parses), each accelerator through GTK 3's own parser
# (Gtk.accelerator_parse, as muffin's and marco's settings tools read them). Prints one line per accelerator:
# MASK<TAB>KEYSYM (GdkModifierType bits, Gdk.keyval_name), or `unparsed:ACCEL` for one GTK can't read.
# Custom shortcuts too: Cinnamon's from its `custom-list`, MATE's from the dconf directory (`dconf list`, as
# mate-settings-daemon lists it; it has no list key).
import subprocess
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gio, Gtk  # noqa: E402

SCHEMAS = {
    "cinnamon": ["org.cinnamon.desktop.keybindings", "org.cinnamon.desktop.keybindings.wm",
                 "org.cinnamon.desktop.keybindings.media-keys"],
    "mate": ["org.mate.Marco.global-keybindings", "org.mate.Marco.window-keybindings",
             "org.mate.SettingsDaemon.plugins.media-keys"],
}


def accels(settings, key):
    """The key's accelerators: a string or a string array; nothing for any other type."""
    v = settings.get_value(key)
    t = v.get_type_string()
    return [v.get_string()] if t == "s" else list(v.get_strv()) if t == "as" else []


def show(accel):
    if accel in ("", "disabled"):
        return
    keyval, mask = Gtk.accelerator_parse(accel)
    if not keyval:
        print(f"unparsed:{accel}")
        return
    # GDK names the XF86 vendor keysyms (0x1008FFxx, X11/XF86keysym.h) without X's `XF86` prefix.
    name = Gdk.keyval_name(keyval)
    if keyval >> 8 == 0x1008FF and not name.startswith("XF86"):
        name = "XF86" + name
    print(f"{int(mask)}\t{name}")


def main(desktop):
    for schema in SCHEMAS[desktop]:
        s = Gio.Settings.new(schema)
        for key in s.props.settings_schema.list_keys():
            if key != "custom-list":
                for a in accels(s, key):
                    show(a)
    if desktop == "cinnamon":
        names = Gio.Settings.new("org.cinnamon.desktop.keybindings").get_strv("custom-list")
        schema, base = "org.cinnamon.desktop.keybindings.custom-keybinding", \
            "/org/cinnamon/desktop/keybindings/custom-keybindings/"
    else:
        base = "/org/mate/desktop/keybindings/"
        out = subprocess.run(["dconf", "list", base], capture_output=True, text=True, check=True).stdout
        names = [n[:-1] for n in out.split() if n.endswith("/")]
        schema = "org.mate.control-center.keybinding"
    for name in names:
        if name and "/" not in name and name != "__dummy__":
            for a in accels(Gio.Settings.new_with_path(schema, f"{base}{name}/"), "binding"):
                show(a)


main(sys.argv[1])
