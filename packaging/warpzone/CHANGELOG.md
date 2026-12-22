# VERA20k on Warpzone: what's new

## 0.5.2-wz.61

- VERA20k on Warpzone is now open source: its code is on GitHub as
  warpzone-gg/gamefork-vera20k, and every release is built there.
- New: a macOS version (Apple Silicon and Intel, macOS 11 or newer), built
  from the same code as the others, so it can join their online matches.
  It is new and has not been tried on many Macs yet: please report what
  does not work on GitHub.

## 0.5.2-wz.60

- Team buttons (Android): the yellow (firing) and red (taking damage)
  frames are much easier to see: a thick coloured ring with a tint over the
  picture. Only its brightness blinks; the buttons stay where they are.
- Includes the newest VERA20K changes (5 changes).

## 0.5.2-wz.59

- Team buttons (Android): they no longer jump up and down when you select
  or deselect units. A team's frame blinks yellow while its units fire and
  red while they take damage.
- Superweapons: when one is launched, the line EVA speaks also appears as a
  text message at the top left.
- New option in Skirmish Game Options: "Fire Only in Sight". Your units do
  not pick targets or shoot back at enemies they cannot see (in the black
  area or, with fog of war, outside your sight). Your own orders still
  count.
- Android: the mouse cursor is drawn pixel-sharp, so it no longer looks
  half see-through or jitters at some zoom levels.
- Includes the newest VERA20K changes (about 290 changes).

## 0.5.0-wz.58

- The "Attack buildings" button (next to the attack-move mode) now also
  works for units that stand still: while it is on, idle and guarding
  units attack every enemy building in range on their own, not only
  attack-moving ones. Units you send on a plain move still pass by.
  Defence buildings keep the usual behaviour.
- Includes the newest VERA20K changes (about 30 changes).

## 0.5.0-wz.57

- A new button on the bottom command bar, next to the attack-move mode:
  "Attack-move on buildings". While it is on, your attack-moving units
  also attack every enemy building in range (power plants, refineries,
  factories and the rest), not only enemy units and armed defences.
  Press it again for the usual attack-move. In multiplayer it works for
  your own units only.
- Both attack-move buttons are now on the command bar on every platform,
  not only on Android.
- Game Options: with every rule shown, Promotion Upgrades now sits at the
  top of the second page.
- Includes the newest VERA20K changes (about 240 changes).

## 0.5.0-wz.56

- Touch: two fingers move and zoom the map exactly with your hand again.
  Since 0.4.9-wz.54 every finger movement was applied twice, so the map
  ran away twice as fast as your fingers and zoomed too far.
- Touch: two fingers can take the view past the map's edge, and it stays
  there after you lift them. 0.4.9-wz.55 did not fix this: the view still
  sprang back onto the map at once.
- Touch: the first bit of a pinch is no longer lost, so your fingers stay
  on their map points while zooming.
- Includes the newest VERA20K changes (VERA20K 0.5.0, about 250 changes,
  among them a new "VERA AI" opponent, a VERA20K Pathfinding switch in
  Game Options and optional extra touch gestures for the classic sidebar).

## 0.4.9-wz.55

- Android: when the game lowers its resolution during a match to keep the
  picture smooth, the view no longer jumps. The same part of the map stays
  on screen at the same size, and a two-finger zoom or scroll under way
  goes on without a jump.
- Touch: two fingers can take the view past the map's edge again, so at
  the edge the map stays under your fingers (broken since 0.4.9-wz.54).
- The command bar's attack-move mode no longer stays on into the next
  match.

## 0.4.9-wz.54

- Android: three new buttons on the bottom command bar. "Zoom back to
  normal" puts the view at its usual size. "Attack-move mode" makes every
  new order attack on the way until you press it again (it shows pressed
  while on). "Deselect" lets go of everything you have selected.
- Android: the command bar's buttons are easier to hit. A finger that
  lands a little above the bar still presses the button under it.
- Includes the newest VERA20K changes (over 700, among them a new
  trainer chat and a live AI difficulty tab, Wasm and console groundwork).

## 0.4.7-wz.53

- Upgrades for promotions is now a slider instead of on/off: Off, or how
  much more experience each further promotion past elite needs than the
  last one: 1x (always the same), 1.25x, 1.5x, 2x (as before), 3x, 4x or 5x.
  You find it in the setup rules and in Skirmish's Game Options.
- The upgrade options (upgrade crate limit, extra upgrade crates, upgrades
  for promotions) are now the same ones the main VERA20K game has, so
  Skirmish's Game Options and the setup rules show the same settings.
- Includes the newest VERA20K changes (faster unit movement, Android zoom
  by screen density and more).

## 0.4.7-wz.52

- Touch: scrolling or zooming with two fingers no longer gives your units
  orders or changes your selection, even when one finger lands or lifts a
  moment before the other. The finger left on the screen keeps moving the
  map until you lift it.
- Touch: the team buttons on the left no longer blink out for a frame now
  and then during a match.

## 0.4.7-wz.51

- Smoke no longer shows in the black past the map's edge when you zoom out
  or pan beyond the map.
- Touch: tapping "Build endlessly" again in a build card's menu turns it
  off (it used to add one more). "Build 5" or "Build 10" on a held build
  now adds all five or ten.
- Touch: menu rows and team buttons only act when you lift your finger on
  them; slide off to change your mind.
- Touch: panning with two fingers no longer changes the zoom by accident;
  pinch a little further to zoom. Two fingers do nothing while a menu is
  open.
- Touch: the team buttons keep clear of the camera cutout, and the buttons
  and menus no longer shake with explosions.
- Pen screens: a pen touching down beside a resting finger works as a pen.

## 0.4.7-wz.50

- Upgrades for promotions (Skirmish setup option): every promotion after
  elite now needs twice the kills of the one before, and the unit says
  which upgrade it got, like a crate does.
- Units show their upgrades as small symbols under them (armour, firepower,
  speed, range, rate of fire, hit points, healing; a number for more than
  one level). When a unit gets an upgrade from a crate or a promotion, the
  symbol pops up over it for a moment. The warp menu's "Show unit upgrades"
  turns them off.
- Brought up to date with the latest VERA20k.

## 0.4.7-wz.49

- Android: the game now draws at your screen's full resolution, so menus
  and the battlefield are sharp. Only on a phone whose graphics chip cannot
  keep 60 frames a second there, it lowers the resolution by itself a step
  at a time, and remembers it.
- Skirmish page: the box with the map's name under the preview no longer
  sticks out over the rest of the page on phones.
- Brought up to date with the latest VERA20k (0.4.7).

## 0.4.6-wz.48

- Android: the game now plays with its normal sidebar and command bar by
  default. The big touch overlay is still there: Options, Controls, "Touch
  Controls".
- Android, normal sidebar: hold a finger on the map while placing a
  building and its outline follows the finger; lift it to build there. You
  can also swipe a finished building from the sidebar onto the map. Lift
  the finger over the sidebar to put the building back.
- Android: the team buttons show a picture of the unit the team has most
  of.
- Android: touching the radar always moves the view there (drag to keep
  moving it) and never sends your selected units.
- Android: a second finger always starts the two-finger pan and pinch zoom,
  also when the first one landed on the sidebar or a team button.
- Brought up to date with the latest VERA20k (0.4.6).

## 0.4.4-wz.47

- Phones with an Adreno 540 (OnePlus 5T and others): the score page, the
  menus and the loading screen no longer turn black after a match ends.
  Before, it happened after about every second defeat and stayed until the
  game was restarted.
- Brought up to date with the latest VERA20k (VERA AI, Android touch HUD
  fixes, Delete in Single Player's Load menu and more).

## 0.4.4-wz.46

- Touch screens: two fingers may now push the map past its edge, as far as
  half the screen still shows the map; the rest stays black. The map points
  under your fingers stay under them right up to the edge, so zooming in on
  a corner of the map works like anywhere else. Any other scroll brings the
  view back onto the map.
- Touch screens: team buttons. A button for every team 1 to 9 that has
  units (with their number); tap to select the team, tap again to centre on
  it, hold to make the selected units that team, "+" puts them in the first
  free team.
- Touch screens: drag the build lists on the right with a finger to scroll
  them. Swipe a build button to the left for a menu: build 1, 5, 10 or
  endlessly, hold, or cancel.
- Phones with an Adreno 540 (OnePlus 5T and others) no longer lose the
  graphics device after a few minutes of a match.
- Brought up to date with the latest VERA20k (0.4.4).

## 0.4.3-wz.39

- Android: your player name is your Warpzone account's name in Skirmish too
  (it stayed [New Player] on phones and tablets).
- Android: scrolling and pinch-zooming the map with two fingers is smooth.
  It now runs at 60 frames per second on a OnePlus 5T, where it ran at
  7 to 20 before. The game draws at a lower resolution that the phone
  scales up to the screen.
- All platforms: the battlefield needs much less graphics power, because
  every colour is now worked out by a quick calculation instead of a table
  lookup.
- Brought up to date with the latest VERA20k.

## 0.4.3-wz.38

- The version number now starts with the VERA20k release it holds
  everything of (0.4.3), so it no longer looks older than a VERA20k you
  may have installed before.
- Brought up to date with the latest VERA20k: game speed can be set from the
  Esc menu in online matches, a rejoined game can pause again, the sound
  output list refreshes while Options is open, and pictures from the game
  folder are drawn where a mod has none.

## 0.2.5-wz.37

- The main menu shows the Warpzone version you are playing (for example
  "VERA20K 0.2.5-wz.37"), not the number of the VERA20k code it is built
  on, so you can see that the newest release is the one running.
- Skirmish page: the extra setup rows (Multi engineer, upgrade levels and
  the others) no longer sit on top of the Quick team setup and seat lists.
- Phones and tablets with a pen: fingers still pan and pinch-zoom the map.
- Brought up to date with the latest VERA20k: a crash with Tesla Tank
  bolts fixed, pen gestures on Android, and a choice of sound output in
  Options.

## 0.2.5-wz.36

- Your player name in matches is your Warpzone account's name.
- Smoke from damaged and destroyed vehicles and buildings looks like the
  original again: damaged units smoke at the right height, buildings smoke
  and burn when hit and destroyed, and flying debris trails smoke.
- Two fingers on a phone or tablet: the map stays under both fingers while
  you move and pinch-zoom, whatever the game's zoom in Options.
- Brought up to date with the latest VERA20k: many fixes to the game, the
  menus and online play.

## 0.2.5-wz.35

- Android: the game picks its size by how big the screen really is, not by
  its pixel count. On a phone the battlefield, sidebar, command bar and the
  in-game menus are now large enough to tap; tablets stay as they were.
- Android: the game fills the whole screen. The system bars no longer cover
  the command bar at the bottom; swipe in from the edge to show them.
- Pinch to zoom: two fingers zoom the battlefield smoothly in and out (far
  out for getting around the map) and move it, and the map stays under both
  fingers. Also on Windows touchscreens.

## 0.2.5-wz.34

- Mods from the Warpzone mod archive: maps and rules/art mods you add in the
  launcher's Mods tab are used by the game. Maps show up in Skirmish's map
  list and in the warp menu's Map list; a rules or art mod is read on top of
  your game files like a mod in VERA's own Mods folder. An online game you
  host carries your mods, and players who join get the same ones before the
  match starts.
- Co-op missions: Yuri's Revenge's Cooperative missions (Allied, Soviet,
  Yuri, three each, and World) are in the map list of the launcher lobby and
  of the warp menu. Two players play them together against the map's
  enemies, each with their own House.

## 0.2.5-wz.33

- Ranked 1v1 on the Warpzone ladder: warp menu, Game mode, Online, Ranked
  1v1, Find a match. The server finds an opponent of your rating, the map
  comes from a pool of two-player maps, sides are random, and the result
  counts for both ratings. Quitting a ranked match counts as a loss.
- Archon mode: players can share one House, its army, money and
  production. In the launcher lobby set "Players share Houses" to All
  players or Pairs (needs at least one AI or a second House), in an online
  warp match the same option sits under Online.
- Achievements: win against the Brutal AI, win with the Allies, the
  Soviets and Yuri, the first and last Allied and Soviet missions of Yuri's
  Revenge, a ranked win and a win with a shared House. Every player of the
  House earns them on their own Warpzone account.

## 0.2.5-wz.32

- Replays: every new match is recorded by itself and shows up on the
  launcher's Replays page; Watch plays it back in the game (Esc closes it).
  A match continued from a save is not recorded.
- Your VERA options and favourite maps follow your Warpzone account to
  your other computers (screen and sound settings stay per computer).
- Android: the Back button opens the warp menu during a match.

## 0.2.5-wz.31

- The warp menu and "Who plays?" now look like the game's own menus: the
  game's font in its yellow, its red buttons, the red map background and
  the silver frames of its dialogs. Layout and controls stay the same.

## 0.2.5-wz.30

- The new warp menu, the same as in every Warpzone game: Start (or Esc)
  opens tabs Players · Game mode · Saves · Switch game with Resume,
  Restart, Main menu and Quit game at the bottom. Works with a controller
  alone (every controller has its own cursor), the keyboard or the mouse.
- Players shows each input, who holds it and which House it plays; take
  over an AI House, hand one to the AI or to nobody, add an AI, set up
  every House at once in the figure cards.
- Game mode has every lobby and match option; changes apply at once
  (map changes save first and take your base along).
- Saves: save with a name, rename, load and delete; the game saves by
  itself before a warp, a restart, the main menu or quitting.
- "Who plays?": with two or more controllers every controller presses the
  button of its name on one big drawn controller (Select: the full list
  with new account, guest and link code). VERA remembers the answer and
  passes it on to the next game.

## 0.2.5-wz.29

- Friends: a match you host for friends only stays for friends only while
  it runs, so only your friends can join it or come back into it (with a
  launcher that passes the room's settings on to the game).

## 0.2.5-wz.28

- VERA follows the Warpzone launcher's language: its own menus and the
  warp menu in English, German, French, Spanish, Russian and Chinese
  (French is new). A language picked in VERA's Options still wins.

## 0.2.5-wz.27

- Yuri bots play the way they did before wz.26 again: in test matches
  against Brutal bots their new strategies (disc fleet, Yuri Prime) won
  less often than the old play.

## 0.2.5-wz.26

- The profiler (warp menu, D) shows its numbers again instead of
  "measuring" forever.
- Bots capture every tech building on the map (airports, hospitals,
  derricks ...) and take back the ones an enemy holds. Paratroopers from a
  captured airport land by empty buildings and garrison them.
- Bots' scouts no longer leave black patches along the map's north edge.
- Yuri bots play their own way: they keep the best units their towers and
  Masterminds take over to guard the base and grind the rest, post Viruses
  and Yuri Clones around the base and Gatling Tanks in Tank Bunkers, and
  scout for crates with Initiates. Each match they attack either with a
  fleet of ten Floating Discs (two drain the nearest power plants, the
  rest hunt anti-air, then drain refineries) or with Yuri Prime, who takes
  over and sells one enemy building after another, guarded by Viruses,
  Gatling Tanks and Masterminds.
- Android: the app tells the Warpzone launcher its real version (for
  updates), joins and warp starts from the launcher
  work, it plays as the player picked in the launcher, and the folder
  picker opens where Warpzone puts game files sent from your PC. The Android
  build now has the same online version as the PC builds.

## 0.2.5-wz.25

- Android: the warp menu (Esc) works in the Android app too.
- Bots never build right next to an ore mine, so it has room to grow ore.
- Bots' units shoot enemy buildings in reach instead of walking past them
  deeper into the base.
- Vanguard's army attacks as one block: it stops while anything is in
  reach of its units, lets its long-range units (Prism Tanks, landed
  Siege Choppers, Magnetrons) shell what is in range from outside the
  defences, and steps forward two cells at a time once nothing is left.

## 0.2.5-wz.24

- Setup rules on the Skirmish page and in the warp menu: crates (none,
  fewer, normal, twice, four times as many), superweapons (none, one of
  each, unlimited), build off allies (no, Construction Yards, any
  building), crate upgrade levels per type (0 to 1024), extra crate
  upgrades (range, rate of fire, HP, healing) and upgrades for each
  promotion past elite. Selected units show their upgrades. Upgrades also
  work for soldiers in buildings and transports.
- Diplomacy page: under each House who plays it; click to hand it to the
  AI, a bot or a player, or add a bot House as enemy or ally mid-match.
- Custom AIs (Brutal AI, Extreme AI, Nightmare AI) can play each other in
  the same match.
- Autosave every 3 minutes; the Load page lists the last two.
- Spectating: you hear only the House you watch; panels no longer overlap;
  bigger icons; Yuri's slaves are not counted as soldiers.
- Bots: attack-move and fight the nearest enemy first, step back from fire
  they cannot win, take power plants of defenses first, then the hardest
  hitters, then labs; raid lone miners; a roaming air squad (Rocketeers,
  Siege Choppers or Floating Discs); a 3x3 Prism Tank block that creeps
  forward; Iron Curtain on nine tanks before the assault; several
  superweapons when allowed; capture oil derricks anywhere and defend
  them; garrison buildings (not below half health); deploy every MCV and
  crate Slave Miner; Chrono Miners warp home when hit; shoot their own
  drone-infested vehicles a depot cannot save; spies disguise first;
  crate scouts explore only where it is safe, then wait spread over the
  map; Masterminds' extra captives go to the Grinder.

## 0.2.5-wz.23

- Warp menu: the AI level picked with Z shows as "AI (Brutal)", and a change
  on the Players page shows on the House's tile at once.
- Take and Nobody work again after you handed your own House to the AI.
- Watching a House (Tab while spectating) shows its build menu, what it is
  building and its announcements ("Our base is under attack" etc.).
- Vanguard and Marshal: keep their units, miners and scouts out of the reach
  of enemy units, defenses and garrisoned buildings, also on the way home;
  fetch crates anywhere on the map with whatever unit is nearest; shoot
  Terror Drones near their own and their allies' vehicles and drive drone-
  infested vehicles to the Service Depot; send spies (around dogs) into
  enemy factories, refineries and power plants; build walls in front of
  their defenses; sell buildings for a new miner when the money is gone.
- Vanguard deploys MCVs from crates, puts three Tesla Troopers on each
  Tesla Coil, and gathers a strike group of 9 Apocalypse tanks (with the
  Iron Curtain, power plants first) or 9 Prism Tanks kept at full range.
- Esc, D: a profiler shows where the game's time goes (each bot included).

## 0.2.5-wz.22

- VERA20k now runs on Windows too. Windows and Linux players play the
  same online matches together; install it from the launcher as usual.

## 0.2.5-wz.21

- Drop-in, drop-out for matches started from the launcher's lobby: if a
  player drops out, their House is taken over by the AI (lobby setting
  "If a player drops, their House goes to": AI, Marshal, Vanguard,
  Nobody or Remove). The running match is listed in the launcher: the
  player joins it again and gets their House back; someone new can join
  too and take over an AI's House (Esc, P, pick the House, T). Everybody
  restarts from the same moment for a few seconds when someone comes in.
- Vanguard and Marshal build 2-3 dogs early (and Allies a Chrono
  Legionnaire once they have a Battle Lab) only to look for crates and
  pick them up. The scouts keep away from anything of the enemy they
  have seen and run off when something armed comes close. Only in
  matches with crates on.

## 0.2.5-wz.20

- Spectators: anybody can watch a running online warp match with Watch in
  the launcher. You see the whole map, can follow one player's view (Tab)
  and the statistics (F1-F9), and give no orders. You join at once, a
  second or two behind the players; when a player comes into the match,
  your view restarts with it.
- Matches started from the launcher's own lobby cannot be watched yet.

## 0.2.5-wz.19

- Splitscreen in one window: all players now share a single full-screen
  window, so it also works in the Steam Deck's Game mode.
- Up to 12 players on one screen ("Players on this screen" goes from 2
  to 12), a controller each. Small screen areas show the game scaled
  down. Every player needs about 1.2 GB of memory, so a 16 GB Steam
  Deck manages about 8 players; with too little free memory the warp
  menu says how many fit. Past 8 players the colours repeat.
- With a mouse and keyboard, the keys go to the player under the mouse,
  and no player's window holds the mouse in place any more.

## 0.2.5-wz.18

- Fix: the game crashed when you watched a match and switched the view
  to another player (Tab).
- Vanguard and Marshal repair their buildings every time they are
  damaged (before, a building was repaired only the first time), the
  Construction Yard at any damage.
- Their ore miners no longer stand idle when the ore near them runs out:
  they are sent to the nearest ore field they know.
- They collect crates near their base: their most valuable units gather
  around the crate first, so armor, firepower, speed and veteran crates
  upgrade as many as possible, then one steps on it. Units from crates
  join the army, and an extra MCV (from a crate) becomes another
  Construction Yard.

## 0.2.5-wz.17

- Controllers: play with an Xbox-style pad alone. The left stick moves the
  cursor (faster the longer it is pushed all the way), A clicks (hold and
  move for a selection box), B is the right button, the right stick
  scrolls the map (in menus: the list), X deploys, Y stops, LB/RB switch
  the sidebar tab (and place a finished building), LT selects all combat
  units, RT jumps through your teams, View makes the selection a new
  team, the D-pad goes to your base, centres on the selection and scrolls
  the sidebar (in menus it moves one button), L3/R3 sell and repair, and
  START opens the warp menu. The warp menu shows controller buttons once
  you use a pad.
- Splitscreen: up to 4 players on one screen, a controller each. In the
  warp menu's Change mode, set "Players on this screen" to 2-4 (and
  whether you play together against the AI), then A for the new match.
  Every player has their own view, sidebar, money and fog of war; the
  game ends for everyone after the score screen. On a Steam Deck, Game
  mode may show only one of the windows: use Desktop mode for it.

## 0.2.5-wz.16

- New computer opponent "Marshal", in every AI list (Skirmish,
  multiplayer, the launcher lobby and the warp menu) next to Vanguard,
  which stays as it was. Marshal is built from scratch after the way
  people beat the Brutal AI: a fixed build order for each side, a strong
  economy, one main army of the side's core tank with anti-air and
  long-range units mixed in, raids on enemy miners near its base, and
  attacks that gather, wait outside the enemy base and go in together.
  It is still learning: against one Brutal AI it rarely wins yet.
- The warp menu's "add bot House" keys add Marshal, or the bot last
  picked with B.
- The launcher lobby no longer lists leaderboards or bot training as
  missing: they do not apply to this game.

## 0.2.5-wz.15

- Vanguard as Yuri plays as strongly again as in 0.2.5-wz.13: 0.2.5-wz.14
  had an unfinished experiment on, and it stalled Yuri's economy.

## 0.2.5-wz.14

- The CnCNet client's computer opponents in every AI list (Skirmish,
  multiplayer, the launcher lobby and the warp menu): "Brutal AI",
  "Extreme AI" and "Nightmare AI", each playing at Hard. They need the
  CnCNet version of the game, whose INI\Game Options folder holds them;
  the one picked holds for every computer player of the match.
- The CnCNet client's game options: Auto repair, Engineers dog immune,
  YR Rebalance, Ingame allying, Super weapon set (All, Strategic, Tactical,
  None) and Crate frequency, on the warp menu's Change mode page (they hold
  for Skirmish too) and in the launcher lobby, which also gets MCV repacks,
  Build off ally and Multi engineer.

## 0.2.5-wz.13

- Vanguard (the Warpzone AI) as Soviet builds Kirovs and sends them in
  threes against the enemy Construction Yard, then its factories.
- Vanguard uses the Iron Curtain on its own army in a fight, and Yuri's
  Genetic Mutator on crowds of enemy infantry.
- Units Vanguard builds while its attack is out now follow it as
  reinforcements; an enemy miner near its base no longer holds its whole
  army at home (two tanks go after the miner instead).

## 0.2.5-wz.12

- Rules now > Map takes everything along: veterans stay veteran or elite,
  passengers sit in their transports again, garrisons in their buildings,
  Bio Reactors keep their occupants, building upgrades and spy gains
  (veteran production, stolen technology) stay, Super Weapons keep their
  charge, and what you were building goes on from where it was, queue
  included. Computer players get back what they had paid for builds in
  progress and choose afresh.

## 0.2.5-wz.11

- Save and load in network games: the game's options menu (Esc, then O)
  now has Save Game and Load Game in multiplayer too. Saving stores the
  match on every player's machine at the same moment; loading takes every
  player back to that save together, and the game goes on from there.
- Warp menu, new page R "Rules now": change the running match's game
  speed, Short Game, MCV Repacks, Crates, Super Weapons, Build Off Ally and
  Multi-Engineer while playing, for every player at once. The next match
  starts with them too.
- Rules now > Map: move the running match to another map, alone or online
  (every player still in the match moves along).
  Every House rebuilds its base near its new start, in the same layout as
  before, its units stand by the base, and money, alliances and who plays
  which House stay the same.
- The warp menu has the Warpzone menu's look: a summary, a tile per House,
  key glyphs; P players, M change mode, held Q back to the main menu.
- Spectating: OpenRA-style observer statistics (F1-F9 and the dropdowns):
  economy, production with build clocks, army, earnings and army graphs.
- A warp match saved by an older version can no longer be resumed after an
  update; a new match starts instead of the main menu.

## 0.2.5-wz.10

- Vanguard is now a choice in the AI dropdown: in the Skirmish screen, in
  the Network/Internet host screen, and as "AI difficulty" in the
  launcher's lobby. The Vanguard player starts with normal money (no
  computer bonus).

## 0.2.5-wz.9

- Vanguard bot plays more like a careful human:
  - GIs and Guardian GIs hold posts in front of the base and by the
    Construction Yard, deployed whenever they stand still. Soviet Tesla
    Troopers charge the Tesla Coils; Allied Rocketeers guard the base;
    Prism Towers are built side by side so they boost each other.
  - Attacks are led by long-range units (Prism Tanks, Siege Choppers,
    Magnetrons): they shell the nearest defence from out of its reach,
    step back from enemies that come too close, and the rest of the army
    screens them without driving into tower range. A wave waits until it
    has a few of them.
  - Badly damaged tanks go to the Service Depot and come back repaired.
  - Yuri: Floating Discs drain a power plant (the whole enemy base goes
    dark) and then shoot the anti-air; hurt discs fly home. Psychic Towers
    defend the base and captured units go straight into the Grinder.
    Masterminds join the army.
  - Its own superweapons aim at the enemy's power plants, and the army
    attacks right after. Once it has seen an enemy superweapon it spaces
    its buildings further apart.
- Strength: about as before against a Normal computer (10-14 of 24), a
  little better mid-game against Brutal, which still wins most games.

## 0.2.5-wz.8

- Vanguard bot: attack waves are sized against the defences it has seen at
  the target, the army comes home when the base is under a heavy attack,
  anti-air stays at home and grows with the most aircraft it has seen, and a
  second War Factory goes up from minute 5. It now wins about half its 1v1
  games against a Normal computer; Brutal still beats it most of the time.

## 0.2.5-wz.7

- Spectating: with the bot panel on (F2), the bots' plans are drawn on the
  map too: a line from their units to where they gather, search or attack
  (red tip: attack).
- Vanguard builds a second Construction Yard from minute 5, so one Kirov
  raid no longer ends its building.

## 0.2.5-wz.6

- Spectating: once no House is played by a person (for example after Esc, H,
  B hands yours to the Vanguard bot), you see the whole map. Tab switches to
  what one House sees and back; F2 shows what the bots are doing and why,
  F3 a statistics table (money, power, army worth, buildings, spent, kills,
  losses). Spectators give no orders.
- Bots play fair: they see only what their House could see on screen, and
  must scout to find you. A bot that wanted more (map vision, money) would
  have to declare it, and the game says so in the chat; Vanguard declares
  nothing. Vanguard now sends a scout to the start positions first.
- Houses added during a match get a free colour of their own instead of red.

## 0.2.5-wz.5

- Watch bots play: Play (or "Start with menus"), Single Player, Skirmish:
  one opponent "Brutal Enemy", pick map and sides, Start Game. In the game
  press Esc, then H, then B: your House goes to the Vanguard bot (on the
  computer's row: B for another Vanguard instead). Esc twice and watch.
- While only bots and computers play, the warp menu (Esc) skips ahead:
  1 for one minute, 5 for five minutes, as fast as the computer can.
- Vanguard is still learning: it beats a single Brutal computer about one
  game in four so far, most often as the Soviets.
- Houses page (Esc, H) in every match, also those started from the menus: hand any House to a player, nobody,
  the computer or a bot, add a bot House (= ally, - enemy), remove one (hold X).
- Online: players who leave keep their House under computer control, and can
  rejoin a running match.
- New map choices "Random map for player count" and "... or more": a new
  match with the same settings gets a different map.

## 0.2.5-wz.4

- Every Warpzone player on this computer has their own VERA20k: own options,
  key bindings and savegames. The launcher's current player decides whose
  they are. Screen resolution and volume stay the same for everybody.
- Your earlier options and savegames go to the first player who starts this
  version; the others start fresh.
- Starting VERA20k from the launcher no longer fails with "unknown argument".

## 0.2.5-wz.3

- Online game switching is steadier: the players no longer lose each other for
  a moment while the group switches games, and the host can switch back and
  forth as often as they like.

## 0.2.5-wz.2

- Warp mode: VERA20k starts straight into a match. It continues your last
  unfinished VERA20k match where you left it, or starts a new one against the AI.
- Escape opens the warp menu: resume, switch to another Warpzone game, the game's
  own options (save, settings, surrender), or quit (hold Q).
- Switching between games is seamless: the next game loads in the background
  while you play on, takes over the screen when it is ready, and VERA20k saves
  quietly afterwards. Switching back continues the match where it was.
- Online too: when your group warps into VERA20k, everybody meets in the same
  match (a new one, or the one you left together), and when the host switches
  to another game, every player's VERA20k saves the same moment of the match.

## 0.2.5-wz.1

- VERA20k is now on Warpzone. Install it from the launcher and point it at your own
  Red Alert 2 with Yuri's Revenge (the folder with ra2md.mix). The launcher usually
  finds it by itself.
- Play online through Warpzone: host a game in the launcher and choose the map, the
  game mode, AI opponents and their difficulty, "players vs AI" teams, starting
  money and units, game speed, and each player's side. Others join with the room
  code, and everyone starts together.
- Started on its own, VERA20k has everything from the VERA20k project: skirmish on
  original and random maps, campaign missions, save and load, and its own LAN and
  online lobby.
- Linux only for now.
