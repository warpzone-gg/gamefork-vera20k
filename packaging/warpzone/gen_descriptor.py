#!/usr/bin/env python3
"""Writes packaging/warpzone/vera20k.toml (Warpzone fork).

The tier-0 lobby settings are long lists (a side per seat, the maps), so they
are generated here instead of kept by hand. Run: python3 gen_descriptor.py
"""
import json, pathlib, re

# The maps and their start positions: the table in
# src/app/frontend/warpzone_spawn.rs (`MAPS`), which also resolves the two
# random entries; both read the same list.
_here = pathlib.Path(__file__).parent
_rust = (_here / "../../src/app/frontend/warpzone_spawn.rs").read_text()
_table = _rust[_rust.index("const MAPS:"):]
_table = _table[:_table.index("];")]
MAPS = ["Random map for player count", "Random map for player count or more"] + [
    f"{name} ({starts} players)" for name, starts in re.findall(r'\(\s*"([^"]+)",\s*(\d+)\s*\)', _table)]
# YR's co-op missions (`COOP_MISSIONS` there): choosing one plays it in the
# Cooperative mode, two players against the map's AI.
_coop = _rust[_rust.index("const COOP_MISSIONS"):]
_coop = _coop[:_coop.index("];")]
MAPS += [f"{name} ({label})" for name, label in re.findall(r'\(\s*"([^"]+)",\s*"([^"]+)"', _coop)]
SIDES = ["Random", "America", "Korea", "France", "Germany", "Great Britain",
         "Libya", "Iraq", "Cuba", "Russia", "Yuri"]

def q(s): return json.dumps(s)

def setting(key, label, options, default):
    opts = ", ".join(q(o) for o in options)
    return f'  {{ key = {q(key)}, label = {q(label)}, options = [{opts}], default = {q(default)} }},'

settings = [
    setting("map", "Map", MAPS, MAPS[2]),
    setting("mode", "Game mode", ["Battle", "Free for all"], "Battle"),
    setting("ai", "AI opponents", [str(n) for n in range(8)], "0"),
    setting("ai_level", "AI difficulty", ["Easy", "Normal", "Hard", "Marshal", "Vanguard", "Brutal AI", "Extreme AI", "Nightmare AI"], "Normal"),
    # Who keeps a dropped player's House until they rejoin (src/app/warpzone/tier0.rs).
    setting("departed", "If a player drops, their House goes to", ["AI", "Marshal", "Vanguard", "Nobody", "Remove"], "AI"),
    setting("teams", "Teams", ["None", "Players vs AI"], "None"),
    # Archon mode (src/app/frontend/warpzone_spawn.rs: archon_groups).
    setting("archon", "Players share Houses (archon)", ["Off", "All players", "Pairs"], "Off"),
    setting("credits", "Starting money", ["2500", "5000", "7500", "10000", "15000", "20000", "30000"], "10000"),
    setting("units", "Starting units", [str(n) for n in range(11)], "0"),
    setting("speed", "Game speed (0 fastest, 6 slowest)", [str(n) for n in range(7)], "1"),
    setting("short_game", "Short game", ["On", "Off"], "On"),
    # The setup's rules (src/sim/match_rules.rs: MatchRule::choices).
    setting("superweapons", "Super weapons", ["Unlimited", "One of each", "None"], "Unlimited"),
    setting("crates", "Crates", ["None", "Fewer", "Normal", "Twice as many", "Four times as many"], "None"),
    setting("upgrade_levels", "Crate upgrade levels per type", ["0", "1", "2", "4", "8", "16", "32", "64", "128", "256", "512", "1024"], "1"),
    setting("extra_upgrades", "Extra crate upgrades (range, rate of fire, HP, healing)", ["Off", "On"], "Off"),
    setting("promotion_upgrades", "Upgrade for every promotion past elite", ["Off", "On"], "Off"),
    setting("mcv_repacks", "MCV repacks", ["On", "Off"], "On"),
    setting("build_off_ally", "Build off ally", ["No", "Construction Yards", "Any building"], "No"),
    setting("multi_engineer", "Multi engineer", ["On", "Off"], "Off"),
    setting("fire_in_sight", "Units fire only at what you see", ["Off", "On"], "Off"),
    # The CnCNet client's map-code options (src/app/warpzone/map_code.rs).
    setting("auto_repair", "Auto repair", ["Off", "On"], "Off"),
    setting("engi_dog_immune", "Engineers dog immune", ["Off", "On"], "Off"),
    setting("rebalance", "YR Rebalance", ["Off", "On"], "Off"),
    setting("ingame_allying", "Ingame allying", ["Off", "On"], "Off"),
    setting("superweapon_set", "Super weapon set", ["All", "Strategic", "Tactical", "None"], "All"),
] + [setting(f"side{n}", f"Side of player {n + 1}", SIDES, "Random") for n in range(8)]

sides = "".join(f"Side{n}={{{{setting.side{n}}}}}\n" for n in range(8))
spawn = f"""[Warpzone]
Name={{{{self.name}}}}
Seat={{{{self.seat}}}}
Port={{{{game_port}}}}
Seed={{{{seed}}}}
Map={{{{setting.map}}}}
Mode={{{{setting.mode}}}}
AI={{{{setting.ai}}}}
AILevel={{{{setting.ai_level}}}}
Teams={{{{setting.teams}}}}
Archon={{{{setting.archon}}}}
Departed={{{{setting.departed}}}}
Credits={{{{setting.credits}}}}
Units={{{{setting.units}}}}
Speed={{{{setting.speed}}}}
ShortGame={{{{setting.short_game}}}}
Superweapons={{{{setting.superweapons}}}}
Crates={{{{setting.crates}}}}
MCVRedeploy={{{{setting.mcv_repacks}}}}
BuildOffAlly={{{{setting.build_off_ally}}}}
MultiEngineer={{{{setting.multi_engineer}}}}
FireInSight={{{{setting.fire_in_sight}}}}
UpgradeLevels={{{{setting.upgrade_levels}}}}
ExtraUpgrades={{{{setting.extra_upgrades}}}}
PromotionUpgrades={{{{setting.promotion_upgrades}}}}
AutoRepair={{{{setting.auto_repair}}}}
EngiDogImmune={{{{setting.engi_dog_immune}}}}
Rebalance={{{{setting.rebalance}}}}
IngameAllying={{{{setting.ingame_allying}}}}
SuperWeaponSet={{{{setting.superweapon_set}}}}
{sides}{{{{#each others}}}}
[Peer{{{{n}}}}]
Name={{{{name}}}}
Seat={{{{seat}}}}
Port={{{{port}}}}
{{{{/each}}}}
"""

here = pathlib.Path(__file__).parent
text = (here / "vera20k.toml.in").read_text()
text = text.replace("@SETTINGS@", "\n".join(settings)).replace("@SPAWN@", spawn)
(here / "vera20k.toml").write_text(text)
print("wrote", here / "vera20k.toml")
