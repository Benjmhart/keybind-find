# keybind-find's end-to-end harness: the programs keybind-find reads, as Arch packages them on one date, plus a
# display to run them in. Run through `tests/e2e/run`, not by hand.
#
# Pinned: the base image by its dated tag and digest, and every package by the Arch Linux Archive's snapshot of
# SNAPSHOT (`YYYY/MM/DD`): the same values give the same versions on every build. (keybind-find's crates come from
# crates.io, pinned by Cargo.lock.) To move to newer programs, set SNAPSHOT to a later date and BASE to a base image
# close before it: the snapshot's packages are checked against the base image's keyring, which a base far older than
# the snapshot may not have every packager key of.
ARG BASE=archlinux:base-20261025.0.616225@sha256:e82623936fa1a69700b48e98b058df6eaab18b737c27473a7234a40fdecb9413
FROM ${BASE}
ARG SNAPSHOT=2026/10/30

# -Syyuu: refresh against the snapshot and move every package to its version there, up or down.
RUN echo "Server = https://archive.archlinux.org/repos/${SNAPSHOT}/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist \
 && pacman -Syyuu --noconfirm --needed \
      rust gcc python util-linux \
      xorg-server-xvfb xorg-xprop xdotool i3-wm sxhkd awesome sway niri dbus mesa vulkan-swrast ttf-dejavu \
      ffmpeg grim fzf wtype xorg-xmodmap \
      xterm alacritty kitty ghostty foot xfce4-terminal gnome-terminal rxvt-unicode terminator wezterm konsole \
      zsh bash fish tmux screen less \
      helix vim neovim nano micro mc ranger ncmpcpp yazi emacs-nox \
      zathura mpv code obsidian zed xfconf glib2 \
 && pacman -Scc --noconfirm
# PyGObject for tests/e2e/fake_portal.py, from the same snapshot (its own layer, so the one above stays cached).
RUN pacman -S --noconfirm --needed python-gobject && pacman -Scc --noconfirm
# lf for the lf cases (Epic 9's programs get their own layers, so the big one above stays cached).
RUN pacman -S --noconfirm --needed lf && pacman -Scc --noconfirm
# lazygit for the lazygit case.
RUN pacman -S --noconfirm --needed lazygit && pacman -Scc --noconfirm
# nnn for the nnn cases.
RUN pacman -S --noconfirm --needed nnn && pacman -Scc --noconfirm
# Kakoune for the kakoune cases.
RUN pacman -S --noconfirm --needed kakoune && pacman -Scc --noconfirm
# Openbox for the openbox phase.
RUN pacman -S --noconfirm --needed openbox && pacman -Scc --noconfirm
# qutebrowser for the qutebrowser cases (QtWebEngine and PyYAML come with it).
RUN pacman -S --noconfirm --needed qutebrowser && pacman -Scc --noconfirm
# GIMP for the gimp cases (its dependencies; 3.2.8 itself below).
RUN pacman -S --noconfirm --needed gimp && pacman -Scc --noconfirm
# Inkscape for the inkscape cases.
RUN pacman -S --noconfirm --needed inkscape && pacman -Scc --noconfirm
# LibreOffice (fresh) for the libreoffice cases.
RUN pacman -S --noconfirm --needed libreoffice-fresh && pacman -Scc --noconfirm
# labwc for the labwc phase.
RUN pacman -S --noconfirm --needed labwc && pacman -Scc --noconfirm
# Hyprland (0.57.0 at the snapshot; aquamarine 0.15.1) for the hyprland phase. It renders only through a GPU render
# node, which tests/e2e/run passes in when the host has one.
RUN pacman -S --noconfirm --needed hyprland && pacman -Scc --noconfirm
# herbstluftwm (0.9.6 at the snapshot) for the herbstluftwm phase.
RUN pacman -S --noconfirm --needed herbstluftwm && pacman -Scc --noconfirm
# Cinnamon's keybinding schemas (cinnamon-desktop 6.6.2 at the snapshot) for the cinnamon cases: the schemas only, no
# Cinnamon session (it can't run here). dconf keeps what the cases set (mate's custom shortcuts are listed from it).
RUN pacman -S --noconfirm --needed cinnamon-desktop dconf && pacman -Scc --noconfirm
# MATE's (marco 1.29.0, mate-settings-daemon 1.28.0, mate-control-center 1.28.2 at the snapshot) for the mate cases.
RUN pacman -S --noconfirm --needed marco mate-settings-daemon mate-control-center && pacman -Scc --noconfirm
# qtile (0.37.1 at the snapshot) for the qtile phase, on the X11 display.
RUN pacman -S --noconfirm --needed qtile && pacman -Scc --noconfirm
# sway ships with cap_sys_nice, which a container's capability set doesn't allow: its exec fails with EPERM.
RUN setcap -r /usr/bin/sway
# zellij 0.46.0, newer than the snapshot (which has 0.45.1): its keybinding presets are what keybind-find reads now; 0.45
# is covered by unit tests. Pinned by file name, its signature checked by pacman; its dependencies are in the snapshot.
RUN pacman -U --noconfirm https://archive.archlinux.org/packages/z/zellij/zellij-0.46.0-1-x86_64.pkg.tar.zst \
 && pacman -Scc --noconfirm
# GIMP 3.2.8, newer than the snapshot (which has 3.2.6), pinned the same way. 3.2.8-1, not -2: -2 is a rebuild for a
# libjxl newer than the snapshot's.
RUN pacman -U --noconfirm https://archive.archlinux.org/packages/g/gimp/gimp-3.2.8-1-x86_64.pkg.tar.zst \
 && pacman -Scc --noconfirm

# Programs that refuse to run as root (and a home that looks like a user's). The cache directories are created here
# so the named volumes `run` mounts on them start out owned by this user.
RUN useradd -m -s /bin/bash tester \
 && install -d -o tester -g tester /target /home/tester/.cargo/registry
USER tester
WORKDIR /home/tester
