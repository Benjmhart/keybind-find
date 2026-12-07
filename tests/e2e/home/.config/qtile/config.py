# keybind-find's e2e config for qtile (0.37.1 at the image's snapshot): the least qtile starts with (groups, layouts,
# screens) and keys of our own. qtile's stock keys are not copied here; the unit tests read them from a fixture.
from libqtile import layout
from libqtile.config import Group, Key, KeyChord, Screen
from libqtile.lazy import lazy

keys = [
    Key(["mod4", "shift"], "x", lazy.function(lambda qtile: None), desc="e2e quit"),
    Key(["mod4"], "Return", lazy.spawn("xterm"), desc="Launch terminal"),
    # No description, and a modifier keybind-find leaves out.
    Key(["mod4", "control"], "r", lazy.reload_config()),
    Key(["mod4", "mod5"], "y", lazy.layout.up(), desc="e2e mod5"),
    # A chord, with one inside it: listed as key sequences.
    KeyChord(
        ["mod4"],
        "z",
        [
            Key([], "k", lazy.layout.up(), desc="e2e chord up"),
            KeyChord(["shift"], "n", [Key([], "j", lazy.layout.down(), desc="e2e nested down")], name="inner"),
        ],
        name="e2e chord",
    ),
]
groups = [Group("1")]
layouts = [layout.Max()]
screens = [Screen()]
