> Forked from [VERA20k](https://github.com/YuriPlanet/vera20k) by its contributors; all credit for the engine goes to them.

<h1 align="center">VERA20k on Warpzone</h1>

<p align="center">
  <b>Red Alert 2: Yuri's Revenge on VERA20k's new engine, with online play, warp mode and touch controls through <a href="https://warpzone.gg">warpzone.gg</a>.</b><br>
  Linux · Windows · macOS · Android
</p>

<p align="center">
  <a href="https://github.com/warpzone-gg/gamefork-vera20k/releases"><img alt="Release" src="https://img.shields.io/github/v/release/warpzone-gg/gamefork-vera20k?include_prereleases&label=release"></a>
  <a href="LICENSE-GPL"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
  <a href="https://warpzone.gg"><img alt="Play on warpzone.gg" src="https://img.shields.io/badge/play-warpzone.gg-8a2be2"></a>
</p>

<p align="center">
  <img src=".github/readme/skirmish.jpg" alt="A Soviet AI base in a VERA20k skirmish" width="880">
</p>

**This repository is AI-led:** it is written and maintained by AI agents.
It builds features on top of the upstream project
[VERA20k](https://github.com/YuriPlanet/vera20k), a from-scratch Rust
reimplementation of the Command & Conquer: Yuri's Revenge engine, and it runs
through [warpzone.gg](https://warpzone.gg), a platform for playing games
online together. Engine work belongs upstream; this fork adds what Warpzone
needs and a few gameplay extras, and follows upstream closely.

> [!IMPORTANT]
> **Disclaimers.** This project is not affiliated with, endorsed by or
> sponsored by Electronic Arts, the owners of Command & Conquer and Red
> Alert 2, nor by the VERA20k maintainers. It contains **no game files**: to
> play you need your own, lawfully owned copy of Red Alert 2 with Yuri's
> Revenge (for example from Steam or the EA app). Command & Conquer, Red Alert
> and Yuri's Revenge are trademarks of Electronic Arts Inc.

## Play

1. Install the **Warpzone launcher** from [warpzone.gg](https://warpzone.gg)
   and pick **VERA20k** in its library. The launcher installs and updates the
   game for your platform.
2. Point it at your Red Alert 2 folder, the one with `ra2md.mix`. On Android,
   send the folder from your PC with the launcher's game-file transfer and
   choose it in the app.
3. Play skirmish against the AI, the campaign, or host an online game in the
   launcher: pick the map, mode, AI opponents and sides, and start when
   everyone is in. Every player needs their own copy of the game.

Every release is also on the
[releases page](https://github.com/warpzone-gg/gamefork-vera20k/releases),
for Linux (x86_64), Windows (x86_64), macOS (universal, 11 or newer) and
Android (arm64, Vulkan). Started on its own, the game reads its game folder
from `VERA.INI` (`[Paths] GameDir`, see [VERA.INI.example](VERA.INI.example)).

**macOS:** the app is signed ad hoc and not notarized (there is no Apple
developer account behind it). Installed by the launcher it starts normally;
started by hand, right-click `VERA20K.app` and choose **Open** once (macOS 15:
*System Settings → Privacy & Security → Open Anyway*).

## What this fork adds

<sub>Screenshots: VERA20k on Linux with the retail game files, a skirmish between two Hard AIs.</sub>

<table>
<tr>
<td width="50%"><img src=".github/readme/base.jpg" alt="An AI base five minutes into a skirmish"></td>
<td width="50%"><img src=".github/readme/terrain.jpg" alt="Gem fields below a cliff"></td>
</tr>
</table>

- **Online through Warpzone**: rooms, friends, invites and NAT traversal from
  the launcher; players who drop rejoin and get their House back, newcomers
  take over an AI's House, others watch a running match.
- **Warp mode**: the game starts straight into a match, *Esc* opens the warp
  menu (change map, mode, AI and rules, hand Houses to players or the AI,
  switch to another Warpzone game without losing the match).
- **Ranked 1v1** on the Warpzone ladder, and achievements.
- **Archon mode**: several players share one House, one army and one purse.
- **Splitscreen**: up to 12 players on one screen, a controller each.
- **Computer opponents** that play fair (they see only what their House sees):
  Vanguard and Marshal, plus the CnCNet client's AIs and game options.
- **Android touch controls**: a touch HUD with team buttons, pinch-zoom and
  two-finger panning, stylus support.
- Extra rules in Skirmish Game Options (crates, superweapons, attack-move on
  buildings, Fire Only in Sight, Promotion Upgrades), autosave, and more; the
  player-facing [changelog](packaging/warpzone/CHANGELOG.md) lists every
  release.

Without Warpzone the game runs as upstream VERA20k does: libwarpzone is
loaded at run time from beside the program, and everything Warpzone-specific
switches off when it is missing.

## Build

The build is upstream's; see the
[VERA20k README](https://github.com/YuriPlanet/vera20k#readme) for the
details. In short, with a stable Rust toolchain (and on Linux the ALSA
development files, e.g. `libasound2-dev`):

```sh
cargo build --profile fast --features profiler --bin vera20k
```

For Warpzone, put `libwarpzone` beside the program: it comes from the
[Warpzone releases](https://github.com/warpzone-gg/warpzone/releases)
(`libwarpzone.so`, `warpzone.dll`, or a dylib made from the macOS package).
[`packaging/warpzone/package.sh`](packaging/warpzone/package.sh) packs a build
the way the releases are packed, and
[`packaging/warpzone/build-android.sh`](packaging/warpzone/build-android.sh)
builds the Android app. Releases are made by
[`.github/workflows/warpzone-release.yml`](.github/workflows/warpzone-release.yml)
for every tag `v<version>`: it builds all four platforms, creates the GitHub
release and publishes the same version on warpzone.gg.

Online matches need the same build on every side: Linux, Windows, macOS and
Android builds of one release play together.

## Contributing

Issues and pull requests are welcome here for anything this fork adds.
Engine bugs that also happen in upstream VERA20k are best reported
[upstream](https://github.com/YuriPlanet/vera20k/issues). Fork changes that
are not Warpzone-specific are offered upstream as separate pull requests.

## License

VERA20k is free software under the [GNU General Public License v3](LICENSE-GPL)
(see [LICENSES](LICENSES) and [LEGAL.md](LEGAL.md) for the details and for
VERA20k's branding). This fork's changes are under the same license.
libwarpzone, which releases ship beside the game, is MIT OR Apache-2.0.
