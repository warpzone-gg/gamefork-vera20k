VERA20k @VERSION@ for Warpzone (macOS 11 or newer, Apple Silicon and Intel)

VERA20k is a free, open-source reimplementation of Command & Conquer: Yuri's
Revenge by the VERA20k project, https://github.com/YuriPlanet/vera20k. It
contains no game files: you need your own Red Alert 2 with Yuri's Revenge.
Not affiliated with or endorsed by Electronic Arts.

This build is installed and started by the Warpzone launcher, which hands it
your game folder (the one with ra2md.mix). VERA20K.app is signed ad hoc and
not notarized: if you start it yourself and macOS refuses, right-click it and
choose Open once (macOS 15: System Settings, Privacy & Security, Open Anyway).
Settings, logs, saves and replays are kept in
~/Library/Application Support/VERA20k.

Online through Warpzone: host a game in the launcher, choose the settings,
and start when everyone is in. The match runs over VERA20k's direct UDP
protocol, tunnelled by the launcher.

Warp mode (started with --warpzone-warp by the launcher or another Warpzone
game): VERA20k goes straight into a match, Escape opens the warp menu, and
switching between Warpzone games is seamless. This uses libwarpzone.dylib
(MIT OR Apache-2.0, see licenses/libwarpzone) inside the app.

SOURCE
VERA20k is licensed under the GNU GPL version 3 (LICENSE-GPL). This build is
made from https://github.com/warpzone-gg/gamefork-vera20k: VERA20k's source at
commit @UPSTREAM@ of https://github.com/YuriPlanet/vera20k with the changes in
warpzone.patch (in this folder) applied.
