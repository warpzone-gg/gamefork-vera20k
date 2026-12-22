VERA20k @VERSION@ for Warpzone (Windows x86_64)

VERA20k is a free, open-source reimplementation of Command & Conquer: Yuri's
Revenge by the VERA20k project, https://github.com/YuriPlanet/vera20k. It
contains no game files: you need your own Red Alert 2 with Yuri's Revenge.
Not affiliated with or endorsed by Electronic Arts.

This build is installed and started by the Warpzone launcher. The launcher
finds your game folder (the one with ra2md.mix) and hands it to VERA20k, which
remembers it in %LOCALAPPDATA%\VERA20k\warpzone-ra2-dir.txt for matches the
launcher's lobby starts. Without the launcher, the game folder set in VERA.INI
([Paths] GameDir, see VERA.INI.example) is used, as in every VERA20k build.
Settings, logs, saves and replays are kept in %LOCALAPPDATA%\VERA20k.

Online through Warpzone: host a game in the launcher, choose the settings,
and start when everyone is in. The launcher writes spawn.ini here and starts
VERA20k with -SPAWN; the match runs over VERA20k's direct UDP protocol,
tunnelled by the launcher.

Warp mode (started with --warpzone-warp by the launcher or another Warpzone
game): VERA20k goes straight into a match, Escape opens the warp menu, and
switching between Warpzone games is seamless. This uses warpzone.dll
(MIT OR Apache-2.0, see licenses/libwarpzone), loaded from this folder.

Needs a Direct3D 12 or Vulkan capable graphics driver (Windows 10 or newer).

SOURCE
VERA20k is licensed under the GNU GPL version 3 (LICENSE-GPL). This build is
made from https://github.com/warpzone-gg/gamefork-vera20k: VERA20k's source at
commit @UPSTREAM@ of https://github.com/YuriPlanet/vera20k with the changes in
warpzone.patch (in this folder) applied.
