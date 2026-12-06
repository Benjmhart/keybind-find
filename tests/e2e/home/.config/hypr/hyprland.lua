-- The e2e's Hyprland config (0.57.0 reads Lua; tests/e2e/harness.sh's hyprland phase). The case's key (super+Return),
-- binds keybind-find keeps (a shifted symbol, a Lua function, a submap it can scope), and one bind of each kind it
-- leaves out, so each of oracle.py's KNOWN differences for hyprland matches something.
hl.config({ xwayland = { enabled = false } })

hl.bind("SUPER + Return", hl.dsp.exec_cmd("foot"), { description = "e2e terminal" })
hl.bind("SUPER + SHIFT + exclam", hl.dsp.exec_cmd("true"), { description = "e2e shifted symbol" })
hl.bind("CTRL + ALT + Delete", hl.dsp.exit())
hl.bind("ALT + Tab", hl.dsp.exec_cmd("true"), { description = "e2e alt" })
hl.bind("CTRL + F5", hl.dsp.exec_cmd("true"), { description = "e2e ctrl" })
hl.bind("SUPER + T", function() end)
hl.bind("SUPER + R", hl.dsp.submap("resize"))
hl.define_submap("resize", function()
  hl.bind("H", hl.dsp.exec_cmd("true"), { description = "e2e submap key" })
  hl.bind("catchall", hl.dsp.exec_cmd("true"))
  hl.bind("Escape", hl.dsp.submap("reset"))
end)

-- Left out by keybind-find: a mouse bind, a keycode bind, a long press, the catch-all in resize above, and a bind in a
-- submap whose name (a space) can't be a scope.
hl.bind("SUPER + mouse:272", hl.dsp.window.drag(), { mouse = true })
hl.bind("SUPER + code:10", hl.dsp.exec_cmd("true"), { description = "e2e keycode" })
hl.bind("SUPER + L", hl.dsp.exec_cmd("true"), { long_press = true, description = "e2e long press" })
hl.bind("SUPER + G", hl.dsp.submap("e2e grab"))
hl.define_submap("e2e grab", function()
  hl.bind("Escape", hl.dsp.submap("reset"))
end)
