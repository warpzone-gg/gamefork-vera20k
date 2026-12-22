//! *(VERA, Warpzone fork)* The Warpzone launcher's tier-0 lobby
//! writes a short `spawn.ini` with a `[Warpzone]` section (see
//! `packaging/warpzone/vera20k.toml`): who sits where, the host's choices and
//! the local tunnel port of every other player. This turns it into the
//! ordinary direct-UDP CnCNet launch file that [`super::spawn_ini`] reads,
//! so the match runs through the existing direct spawn owners unchanged.
//!
//! The launcher only knows seats and the host's settings, so this adapter
//! decides what a client lobby would otherwise ask each player: seats are
//! ranked into SourceIndex order (seats can have gaps after someone left),
//! colours follow that order, and a "Random" side or AI country is drawn from
//! the shared seed, identically on every machine.

use anyhow::{Context, Result, ensure};

use crate::rules::ini_parser::{IniFile, IniSection};

/// Country array order of the stock YR `[Countries]` list.
pub const SIDES: [&str; 10] = [
    "America",
    "Korea",
    "France",
    "Germany",
    "Great Britain",
    "Libya",
    "Iraq",
    "Cuba",
    "Russia",
    "Yuri",
];

/// The maps of a Yuri's Revenge install (YR .yro first, then RA2 .mmx) and
/// their start positions (`vera20k --probe`), in the lobby's order.
/// `packaging/warpzone/gen_descriptor.py` reads this table for the lobby's
/// map list.
pub const MAPS: &[(&str, usize)] = &[
    ("Ice_Age.yro", 6),
    ("CrctBrd.yro", 4),
    ("DeepFrze.yro", 4),
    ("HighExpR.yro", 6),
    ("IrvineCa.yro", 8),
    ("IsleLand.yro", 6),
    ("MojoSprt.yro", 4),
    ("MonsterM.yro", 8),
    ("MoonPatr.yro", 4),
    ("RiverRam.yro", 2),
    ("SinkSwim.yro", 4),
    ("Transylv.yro", 6),
    ("Unrepent.yro", 6),
    ("amazon.mmx", 4),
    ("Arena.mmx", 4),
    ("Barrel.mmx", 2),
    ("BayOPigs.mmx", 6),
    ("Bermuda.mmx", 6),
    ("Break.mmx", 3),
    ("Carville.mmx", 4),
    ("Deadman.mmx", 2),
    ("Death.mmx", 8),
    ("Disaster.mmx", 4),
    ("Dustbowl.mmx", 2),
    ("EB1.mmx", 4),
    ("EB2.mmx", 4),
    ("EB3.mmx", 2),
    ("EB4.mmx", 4),
    ("EB5.mmx", 4),
    ("GoldSt.mmx", 6),
    ("Grinder.mmx", 2),
    ("HailMary.mmx", 2),
    ("Hills.mmx", 4),
    ("invasion.mmx", 4),
    ("Kaliforn.mmx", 6),
    ("Killer.mmx", 3),
    ("Lostlake.mmx", 4),
    ("NewHghts.mmx", 2),
    ("Oceansid.mmx", 4),
    ("Pacific.mmx", 4),
    ("Potomac.mmx", 6),
    ("PowdrKeg.mmx", 8),
    ("Rockets.mmx", 4),
    ("Roulette.mmx", 8),
    ("Round.mmx", 4),
    ("SeaofIso.mmx", 4),
    ("Shrapnel.mmx", 4),
    ("Tanyas.mmx", 4),
    ("Tower.mmx", 4),
    ("Tsunami.mmx", 4),
    ("Valley.mmx", 4),
    ("xmas.mmx", 2),
    ("YuriPlot.mmx", 3),
];

/// *(co-op campaign)* YR's Cooperative missions (`CoopCampMD.ini`
/// `[Campaigns]`: Allied, Soviet, Yuri, World; `MapN=` of each), as lobby
/// maps: choosing one plays it in the Cooperative mode (`MPModesMD.ini`
/// `[Cooperative]` 3) with the players allied against the AI Houses the map
/// has room for. The countries are the stage's `CampaignPlayerN` /
/// `CampaignEnemyN` (indexes into [`SIDES`]: Americans 0, Alliance 1,
/// French 2, Germans 3, British 4, Africans 5, Arabs 6, Confederation 7,
/// Russians 8, YuriCountry 9). `gen_descriptor.py` reads this table too.
/// (file, label, player countries, enemy countries, AI Houses)
pub const COOP_MISSIONS: &[(&str, &str, &[usize], &[usize], usize)] = &[
    ("C1A01MD.MAP", "Co-op Allied 1", &[0], &[8, 7], COOP_AI[0]),
    (
        "C1A02MD.MAP",
        "Co-op Allied 2",
        &[0, 4, 2],
        &[9],
        COOP_AI[1],
    ),
    (
        "C1A03MD.MAP",
        "Co-op Allied 3",
        &[0, 1, 3, 2, 4],
        &[8, 9],
        COOP_AI[2],
    ),
    (
        "C2S01MD.MAP",
        "Co-op Soviet 1",
        &[8, 6, 7],
        &[0],
        COOP_AI[3],
    ),
    ("C2S02MD.MAP", "Co-op Soviet 2", &[6, 5], &[9], COOP_AI[4]),
    ("C2S03MD.MAP", "Co-op Soviet 3", &[8], &[3, 9], COOP_AI[5]),
    ("C3Y01MD.MAP", "Co-op Yuri 1", &[9], &[0], COOP_AI[6]),
    ("C3Y02MD.MAP", "Co-op Yuri 2", &[9], &[7, 8], COOP_AI[7]),
    ("C3Y03MD.MAP", "Co-op Yuri 3", &[9], &[8, 4], COOP_AI[8]),
    (
        "C4W01MD.MAP",
        "Co-op World",
        &[0, 1, 2, 3, 4, 5, 6, 7, 8],
        &[9],
        COOP_AI[9],
    ),
];
/// AI Houses of each mission: the map's `[Header] NumberStartingPoints`
/// less its `NumCoopHumanStartSpots` (Cooperative mode+68, `0x005C30C0`).
const COOP_AI: [usize; 10] = [2, 2, 2, 2, 2, 2, 2, 2, 2, 2];
/// `MPModesMD.ini` `[Cooperative]`'s row.
const COOPERATIVE_MODE_ID: i32 = 3;

/// The co-op mission a lobby map choice names, if any.
pub fn coop_mission(
    map: &str,
) -> Option<&'static (
    &'static str,
    &'static str,
    &'static [usize],
    &'static [usize],
    usize,
)> {
    let name = map.split(" (").next().unwrap_or_default().trim();
    COOP_MISSIONS
        .iter()
        .find(|m| m.0.eq_ignore_ascii_case(name) || m.1.eq_ignore_ascii_case(name))
}

/// Lobby map entries that pick a map from the shared seed.
pub const RANDOM_EXACT: &str = "Random map for player count";
pub const RANDOM_AT_LEAST: &str = "Random map for player count or more";

/// The map of a lobby choice: a named map, or a random one with exactly
/// (or at least) `players` starts, drawn from `seed`, other than `avoid`
/// when there is a choice. Every machine of a match draws the same.
pub fn pick_map(choice: &str, players: usize, seed: u32, avoid: &str) -> String {
    let choice = choice.trim();
    let exact = choice.eq_ignore_ascii_case(RANDOM_EXACT);
    if !exact && !choice.eq_ignore_ascii_case(RANDOM_AT_LEAST) {
        // The lobby lists maps as "Ice_Age.yro (6 players)".
        return choice
            .split(" (")
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
    }
    let fits = |want_exact: bool| -> Vec<&str> {
        MAPS.iter()
            .filter(|(_, starts)| {
                if want_exact {
                    *starts == players
                } else {
                    *starts >= players
                }
            })
            .map(|(name, _)| *name)
            .collect()
    };
    let mut maps = fits(exact);
    if maps.is_empty() {
        maps = fits(false);
    }
    if maps.is_empty() {
        // More players than any map has starts: the largest maps.
        let most = MAPS.iter().map(|(_, s)| *s).max().unwrap_or(0);
        maps = MAPS
            .iter()
            .filter(|(_, s)| *s == most)
            .map(|(n, _)| *n)
            .collect();
    }
    if maps.len() > 1 {
        maps.retain(|name| !name.eq_ignore_ascii_case(avoid.trim()));
    }
    let mut x = seed ^ 0x5bd1_e995;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    maps[x as usize % maps.len()].to_owned()
}

/// The `Scenario=` map of a converted launch file.
pub fn scenario_of(cncnet: &str) -> Option<&str> {
    cncnet
        .lines()
        .find_map(|line| line.strip_prefix("Scenario="))
        .map(str::trim)
}

/// The map pool of the ranked 1v1 ladder (`app::warpzone::online`): the
/// two-player maps of [`MAPS`] (no holiday map).
pub const RANKED_MAPS: &[&str] = &[
    "RiverRam.yro",
    "Barrel.mmx",
    "Deadman.mmx",
    "Dustbowl.mmx",
    "Grinder.mmx",
    "HailMary.mmx",
    "NewHghts.mmx",
];

/// Archon mode (`[Warpzone] Archon=`): the House group of each human, by
/// rank, or `None` when every human plays their own House. "All players"
/// puts everybody on one House, "Pairs" two by two; either needs at least
/// two Houses in the match, so it is off without enough AI.
pub fn archon_groups(mode: &str, humans: usize, ai: usize) -> Option<Vec<usize>> {
    let groups: Vec<usize> = match mode.trim().to_ascii_lowercase().as_str() {
        "all players" | "all" => vec![0; humans],
        "pairs" => (0..humans).map(|rank| rank / 2).collect(),
        _ => return None,
    };
    let houses = groups.iter().max().map_or(0, |g| g + 1);
    (humans >= 2 && houses < humans && houses + ai >= 2).then_some(groups)
}

/// The eight stock multiplayer colours; a ninth player and on repeat them.
const COLORS: usize = crate::skirmish_launch::HOUSE_COLOR_COUNT;
/// Players and AI opponents of one match (the spawn reader's house slots).
const MAX_HOUSES: usize = crate::skirmish_launch::NETWORK_PLAYER_SLOT_COUNT;

struct Player {
    name: String,
    seat: u32,
    /// The local tunnel port that reaches this player; `None` for us.
    port: Option<u16>,
}

thread_local! {
    /// The last Warpzone launch file this process started (`map_change`
    /// restarts a network match from it on another map).
    static LAST_LAUNCH: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn remember_launch(text: &str) {
    LAST_LAUNCH.with(|l| *l.borrow_mut() = Some(text.to_owned()));
}

pub fn last_launch() -> Option<String> {
    LAST_LAUNCH.with(|l| l.borrow().clone())
}

/// Whether `text` is a Warpzone launcher file rather than a CnCNet one.
pub fn is_warpzone(text: &str) -> bool {
    IniFile::from_str(text.trim_start_matches('\u{feff}'))
        .section("Warpzone")
        .is_some()
}

/// The CnCNet direct-spawn text for a Warpzone launcher file.
pub fn to_cncnet(text: &str) -> Result<String> {
    let ini = IniFile::from_str(text.trim_start_matches('\u{feff}'));
    let wz = ini.section("Warpzone").context("missing [Warpzone]")?;
    let seed: u32 = value(wz, "Seed")?
        .parse()
        .context("[Warpzone] Seed is not a number")?;

    let mut players = vec![Player {
        name: value(wz, "Name")?,
        seat: number(wz, "Seat")?,
        port: None,
    }];
    let local_port: u16 = number(wz, "Port")?;
    for n in 1.. {
        let Some(peer) = ini.section(&format!("Peer{n}")) else {
            break;
        };
        players.push(Player {
            name: value(peer, "Name")?,
            seat: number(peer, "Seat")?,
            port: Some(number(peer, "Port")?),
        });
    }
    let mut seats: Vec<u32> = players.iter().map(|p| p.seat).collect();
    seats.sort_unstable();
    seats.dedup();
    ensure!(seats.len() == players.len(), "two players share a seat");
    let rank = |seat: u32| seats.iter().position(|s| *s == seat).expect("listed seat");

    let humans = players.len();
    let coop = coop_mission(&value(wz, "Map")?);
    let ai = match coop {
        Some(mission) => mission.4,
        None => number::<usize>(wz, "AI").unwrap_or(0),
    };
    ensure!(
        humans + ai >= 2,
        "a match needs at least two players or an AI opponent"
    );
    ensure!(
        humans + ai <= MAX_HOUSES,
        "at most {MAX_HOUSES} players and AI opponents together"
    );
    let ai_level = match value(wz, "AILevel").unwrap_or_default().as_str() {
        "Easy" => 2,
        "Hard" => 0,
        "Vanguard" => crate::skirmish_launch::AiDifficulty::Vanguard.as_i32(),
        "Marshal" => crate::skirmish_launch::AiDifficulty::Marshal.as_i32(),
        "Brutal AI" => crate::skirmish_launch::AiDifficulty::CncBrutal.as_i32(),
        "Extreme AI" => crate::skirmish_launch::AiDifficulty::CncExtreme.as_i32(),
        "Nightmare AI" => crate::skirmish_launch::AiDifficulty::CncNightmare.as_i32(),
        _ => 1,
    };
    let mode = match value(wz, "Mode").unwrap_or_default().as_str() {
        _ if coop.is_some() => COOPERATIVE_MODE_ID,
        "Free for all" => 2,
        _ => crate::skirmish_launch::BATTLE_MODE_ID,
    };
    let versus_ai = value(wz, "Teams").is_ok_and(|v| v == "Players vs AI") && ai > 0;
    let archon =
        archon_groups(&wz.read_string("Archon", "", 64), humans, ai).filter(|_| coop.is_none());
    let houses = archon
        .as_ref()
        .map_or(humans, |g| g.iter().max().map_or(0, |m| m + 1))
        + ai;
    let map = match coop {
        Some(mission) => mission.0.to_owned(),
        None => pick_map(
            &value(wz, "Map")?,
            houses,
            seed,
            &wz.read_string("AvoidMap", "", 512),
        ),
    };
    ensure!(
        !map.contains(['/', '\\']) && !map.contains(".."),
        "[Warpzone] Map must be a map name"
    );
    // A side drawn from the shared seed: the same on every machine.
    let draw = |salt: u32| -> usize {
        let mut x = seed ^ salt.wrapping_mul(0x9E37_79B9);
        x ^= x >> 16;
        x = x.wrapping_mul(0x7FEB_352D);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846C_A68B);
        x ^= x >> 16;
        x as usize % SIDES.len()
    };
    let side_for_seat = |seat: u32| -> usize {
        let chosen = value(wz, &format!("Side{seat}")).unwrap_or_default();
        let chosen = SIDES.iter().position(|s| s.eq_ignore_ascii_case(&chosen));
        match coop {
            // A co-op stage admits only its own countries (`0x005C17B0`).
            Some((_, _, countries, _, _)) => chosen
                .filter(|c| countries.contains(c))
                .unwrap_or_else(|| countries[draw(seat + 1) % countries.len()]),
            None => chosen.unwrap_or_else(|| draw(seat + 1)),
        }
    };

    // The setup's rules (`sim::match_rules`): choice names, or On/Off.
    let mut rules = crate::sim::game_options::GameOptions::default();
    for rule in crate::sim::match_rules::MatchRule::ALL {
        use crate::sim::match_rules::MatchRule as R;
        let fallback = match rule {
            R::Crates | R::BuildOffAlly | R::MultiEngineer => 0,
            _ => rule.default_value(),
        };
        let v = value(wz, rule.key())
            .ok()
            .and_then(|v| rule.parse_value(&v))
            .unwrap_or(fallback);
        rule.set(&mut rules, v);
    }
    let yes = |v: bool| if v { "Yes" } else { "No" };

    let mut out = String::new();
    let me = &players[0];
    out += "[Settings]\n";
    out += &format!("Name={}\n", me.name);
    out += &format!("SourceIndex={}\n", rank(me.seat));
    out += &format!("Side={}\n", side_for_seat(me.seat));
    out += &format!("Color={}\n", rank(me.seat) % COLORS);
    out += &format!("Port={local_port}\n");
    // `$` hex: the spawn reader's decimal form stops at i32::MAX.
    out += &format!("Seed=${seed:08X}\n");
    out += &format!("PlayerCount={humans}\n");
    out += &format!("AIPlayers={ai}\n");
    out += &format!("GameMode={mode}\n");
    out += &format!("Scenario={map}\n");
    out += &format!("GameSpeed={}\n", number::<i32>(wz, "Speed").unwrap_or(0));
    out += &format!(
        "Credits={}\n",
        number::<i32>(wz, "Credits").unwrap_or(10000)
    );
    out += &format!("UnitCount={}\n", number::<i32>(wz, "Units").unwrap_or(0));
    out += &format!("ShortGame={}\n", yes(rules.short_game));
    out += &format!("Superweapons={}\n", yes(rules.super_weapons));
    out += &format!("Crates={}\n", yes(rules.crates));
    out += &format!("MCVRedeploy={}\n", yes(rules.mcv_redeploy));
    out += &format!("BuildOffAlly={}\n", yes(rules.build_off_ally));
    out += &format!("MultiEngineer={}\n", yes(rules.multi_engineer));
    // VERA: the setup's extra rules (`sim::game_options::WarpRules`).
    if rules.warp != crate::sim::game_options::WarpRules::default() {
        out += &format!("VeraRules={}\n", rules.warp.to_text());
    }
    // VERA's upgrade options, in their own spawn keys.
    if rules.upgrade_crate_limit != 0 {
        out += &format!("UpgradeCrateLimit={}\n", rules.upgrade_crate_limit);
    }
    if rules.extra_upgrade_crates {
        out += "ExtraUpgradeCrates=yes\n";
    }
    if rules.promotion_upgrades != 0 {
        out += &format!("PromotionUpgrades={}\n", rules.promotion_upgrades);
    }
    // VERA: the CnCNet client's map-code options (`app::warpzone::map_code`).
    let map_code = crate::app::warpzone::map_code::from_launch(wz);
    if !map_code.is_empty() {
        out += &format!("VeraMapCode={}\n", map_code.join("|"));
    }
    if map_code.iter().any(|f| f == "Allies Allowed.ini") {
        out += "AlliesAllowed=Yes\n";
    }
    // VERA: who keeps a dropped player's House (rejoin, `warpzone::tier0`);
    // a launch file without the key keeps gamemd's own (the House goes).
    if humans > 1
        && let Ok(departed) = value(wz, "Departed")
    {
        out += &format!("VeraDeparted={departed}\n");
        out += &format!("VeraAILevel={}\n", value(wz, "AILevel").unwrap_or_default());
    }
    out += "SpecialHouseIsAlly=No\n";
    if archon.is_some() {
        out += "VeraShareStarts=Yes\n";
    }
    for (house, other) in players.iter().enumerate().skip(1) {
        out += &format!("[Other{house}]\n");
        out += &format!("Name={}\n", other.name);
        out += &format!("SourceIndex={}\n", rank(other.seat));
        out += &format!("Side={}\n", side_for_seat(other.seat));
        out += &format!("Color={}\n", rank(other.seat) % COLORS);
        out += "Ip=127.0.0.1\n";
        out += &format!("Port={}\n", other.port.expect("peer port"));
    }
    // *(map change)* `AISides=` / `AILevels=`: each AI House's country and
    // level, in order (a running match moving to another map keeps them).
    let list = |key: &str| -> Vec<String> {
        wz.read_string(key, "", 512)
            .split(',')
            .map(|v| v.trim().to_owned())
            .collect()
    };
    let (ai_sides, ai_levels) = (list("AISides"), list("AILevels"));
    if ai > 0 {
        let houses = humans..humans + ai;
        out += "[HouseHandicaps]\n";
        for house in houses.clone() {
            let level = match ai_levels.get(house - humans).map(String::as_str) {
                Some("Easy") => 2,
                Some("Normal") => 1,
                Some("Hard") => 0,
                Some("Vanguard") => crate::skirmish_launch::AiDifficulty::Vanguard.as_i32(),
                Some("Marshal") => crate::skirmish_launch::AiDifficulty::Marshal.as_i32(),
                Some("Brutal AI") => crate::skirmish_launch::AiDifficulty::CncBrutal.as_i32(),
                Some("Extreme AI") => crate::skirmish_launch::AiDifficulty::CncExtreme.as_i32(),
                Some("Nightmare AI") => crate::skirmish_launch::AiDifficulty::CncNightmare.as_i32(),
                _ => ai_level,
            };
            out += &format!("Multi{}={level}\n", house + 1);
        }
        out += "[HouseCountries]\n";
        for house in houses.clone() {
            let side = match coop {
                Some((_, _, _, enemies, _)) => enemies[draw(100 + house as u32) % enemies.len()],
                None => ai_sides
                    .get(house - humans)
                    .and_then(|name| SIDES.iter().position(|s| s.eq_ignore_ascii_case(name)))
                    .unwrap_or_else(|| draw(100 + house as u32)),
            };
            out += &format!("Multi{}={side}\n", house + 1);
        }
        out += "[HouseColors]\n";
        for house in houses.clone() {
            out += &format!("Multi{}={}\n", house + 1, house % COLORS);
        }
        if versus_ai {
            out += "[HouseTeams]\n";
            for house in 0..humans + ai {
                out += &format!("Multi{}={}\n", house + 1, usize::from(house >= humans));
            }
        }
    }
    // Archon: the humans of one group name the same start, so they share
    // its House (group g starts at waypoint g).
    if let Some(groups) = &archon {
        out += "[SpawnLocations]\n";
        for (house, player) in players.iter().enumerate() {
            out += &format!("Multi{}={}\n", house + 1, groups[rank(player.seat)]);
        }
    }
    Ok(out)
}

fn value(section: &IniSection, key: &str) -> Result<String> {
    let text = section.read_string(key, "", 512);
    ensure!(!text.is_empty(), "[{}] {key} is required", section.name);
    Ok(text)
}

fn number<T: std::str::FromStr>(section: &IniSection, key: &str) -> Result<T> {
    value(section, key)?
        .trim()
        .parse()
        .ok()
        .with_context(|| format!("[{}] {key} is not a number", section.name))
}

#[cfg(all(test, tests_app_services))]
mod tests {
    use super::*;
    use crate::app::frontend::spawn_ini::{SpawnGame, SpawnRequest, SpawnTransport};

    fn file(name: &str, seat: u32, peers: &[(&str, u32, u16)], extra: &str) -> String {
        let mut text = format!(
            "[Warpzone]\nName={name}\nSeat={seat}\nPort=1234\nSeed=4000000000\nMap=Ice_Age.yro (6 players)\n\
             Mode=Battle\nSpeed=1\nCredits=10000\nUnits=0\nSide0=Russia\nSide2=Random\n{extra}"
        );
        for (n, (peer, seat, port)) in peers.iter().enumerate() {
            text += &format!("[Peer{}]\nName={peer}\nSeat={seat}\nPort={port}\n", n + 1);
        }
        text
    }

    /// Archon "All players": both humans of a lobby name the same start
    /// and share one House against the AI, on both machines alike.
    #[test]
    fn archon_players_share_one_house() {
        let extra = "AI=1\nAILevel=Hard\nArchon=All players\n";
        for text in [
            file("Ann", 0, &[("Bob", 2, 40001)], extra),
            file("Bob", 2, &[("Ann", 0, 40002)], extra),
        ] {
            let SpawnGame::Network(network) = SpawnRequest::parse(&to_cncnet(&text).unwrap())
                .unwrap()
                .game
            else {
                panic!("network launch")
            };
            let session = &network.session;
            assert_eq!(session.humans.len(), 2);
            let leaders: Vec<usize> = session
                .humans_with_house_leaders()
                .map(|(_, _, leader)| leader)
                .collect();
            assert_eq!(leaders, vec![0, 0]);
        }
        // Without an AI the match would have one House: archon stays off.
        assert!(archon_groups("All players", 2, 0).is_none());
        assert_eq!(archon_groups("Pairs", 4, 0), Some(vec![0, 0, 1, 1]));
    }

    /// Twelve players on one screen: past the eight colours they repeat,
    /// and the spawn reader takes them all.
    #[test]
    fn twelve_players_make_one_direct_session() {
        let names: Vec<String> = (1..12).map(|k| format!("P{k}")).collect();
        let peers: Vec<(&str, u32, u16)> = names
            .iter()
            .enumerate()
            .map(|(k, n)| (n.as_str(), k as u32 + 1, 40001 + k as u16))
            .collect();
        let text = to_cncnet(&file("P0", 0, &peers, "")).unwrap();
        assert!(text.contains("[Other11]\nName=P11\nSourceIndex=11\n"));
        assert!(text.contains("Color=3\nIp=127.0.0.1\nPort=40011"));
        let SpawnGame::Network(network) = SpawnRequest::parse(&text).unwrap().game else {
            panic!("network launch")
        };
        assert_eq!(network.session.humans.len(), 12);
    }

    /// Two machines of one launcher lobby, seats 0 and 2 (seat 1 left), with a
    /// seed above i32::MAX: both derive one session that differs only in
    /// which source is local.
    #[test]
    fn launcher_seats_become_one_shared_direct_session() {
        let host = file("Ann", 0, &[("Bob", 2, 40001)], "");
        let guest = file("Bob", 2, &[("Ann", 0, 40002)], "");
        let parse = |text: &str| {
            let request = SpawnRequest::parse(&to_cncnet(text).unwrap()).unwrap();
            assert_eq!(request.seed, Some(4_000_000_000));
            let SpawnGame::Network(network) = request.game else {
                panic!("network launch")
            };
            network
        };
        let (a, b) = (parse(&host), parse(&guest));
        assert_eq!(a.session.local_player_index, 0);
        assert_eq!(b.session.local_player_index, 1);
        for network in [&a, &b] {
            let names: Vec<_> = network
                .session
                .humans
                .iter()
                .map(|h| h.name.as_str())
                .collect();
            assert_eq!(names, ["Ann", "Bob"]);
        }
        let sides = |n: &crate::app::frontend::spawn_ini::NetworkSpawn| {
            n.session
                .humans
                .iter()
                .map(|h| h.slot.country)
                .collect::<Vec<_>>()
        };
        assert_eq!(sides(&a), sides(&b), "Random resolves the same everywhere");
        let SpawnTransport::Direct(direct) = &b.transport else {
            panic!("direct transport")
        };
        assert_eq!(direct.local_port, 1234);
        assert_eq!(direct.peers[0].unwrap().port(), 40002);
        assert!(direct.peers[1].is_none());
    }

    #[test]
    fn players_versus_ai_puts_the_ai_on_the_other_team() {
        let text = file(
            "Ann",
            0,
            &[("Bob", 1, 40001)],
            "AI=2\nTeams=Players vs AI\nAILevel=Hard\n",
        );
        let SpawnGame::Network(network) = SpawnRequest::parse(&to_cncnet(&text).unwrap())
            .unwrap()
            .game
        else {
            panic!("network launch")
        };
        assert_eq!(network.session.opponents.len(), 2);
        assert!(
            network
                .session
                .opponents
                .iter()
                .all(|ai| ai.team != network.session.humans[0].slot.team)
        );
    }

    /// A co-op mission as the lobby's map: Cooperative mode on that map,
    /// both players on the stage's countries, the map's AI Houses on its
    /// enemy countries, whatever the lobby's AI count and mode say.
    #[test]
    fn a_coop_mission_plays_in_cooperative_mode() {
        let text = file(
            "Ann",
            0,
            &[("Bob", 1, 40001)],
            "AI=5
",
        )
        .replace(
            "Map=Ice_Age.yro (6 players)",
            "Map=C2S01MD.MAP (Co-op Soviet 1)",
        );
        let SpawnGame::Network(network) = SpawnRequest::parse(&to_cncnet(&text).unwrap())
            .unwrap()
            .game
        else {
            panic!("network launch")
        };
        let session = &network.session;
        assert_eq!(session.mode.id, COOPERATIVE_MODE_ID);
        assert_eq!(session.selected_map_file.as_deref(), Some("C2S01MD.MAP"));
        assert_eq!(session.opponents.len(), COOP_AI[3]);
        let index = |c: crate::skirmish_launch::LaunchCountry| usize::from(u16::from(c));
        // Ann asked for Russia (a Soviet 1 country); Bob's Random draws one.
        assert_eq!(index(session.humans[0].slot.country), 8);
        assert!([8, 6, 7].contains(&index(session.humans[1].slot.country)));
        assert!(session.opponents.iter().all(|ai| index(ai.country) == 0));
    }

    /// The lobby's AI difficulty "Vanguard": the AI opponents are the bot.
    #[test]
    fn vanguard_ai_level_launches_the_bot() {
        let text = file("Ann", 0, &[("Bob", 1, 40001)], "AI=1\nAILevel=Vanguard\n");
        let SpawnGame::Network(network) = SpawnRequest::parse(&to_cncnet(&text).unwrap())
            .unwrap()
            .game
        else {
            panic!("network launch")
        };
        assert_eq!(
            network.session.opponents[0].difficulty,
            crate::skirmish_launch::AiDifficulty::Vanguard
        );
    }

    /// The CnCNet client's custom AI and map-code options reach the session:
    /// Extreme AI plays at Hard with its INI, Auto repair and the super weapon
    /// set load theirs.
    #[test]
    fn cncnet_ai_and_options_reach_the_session() {
        let text = file(
            "Ann",
            0,
            &[("Bob", 1, 40001)],
            "AI=1\nAILevel=Extreme AI\nAutoRepair=On\nSuperWeaponSet=Tactical\n",
        );
        let SpawnGame::Network(network) = SpawnRequest::parse(&to_cncnet(&text).unwrap())
            .unwrap()
            .game
        else {
            panic!("network launch")
        };
        let session = &network.session;
        assert_eq!(
            session.opponents[0].difficulty,
            crate::skirmish_launch::AiDifficulty::CncExtreme
        );
        assert_eq!(
            session.map_code_files(),
            [
                "Auto Repair.ini",
                "SuperWeapons/Defensive.ini",
                "AI/Extreme AI.ini"
            ]
        );
    }

    /// A random map choice: a map with exactly (or at least) as many starts
    /// as players, the same on every machine, never the previous one.
    #[test]
    fn random_map_choice_fits_the_player_count_and_changes() {
        let starts = |name: &str| MAPS.iter().find(|(n, _)| *n == name).unwrap().1;
        for seed in [1, 7, 4_000_000_000] {
            let exact = pick_map(RANDOM_EXACT, 2, seed, "");
            assert_eq!(starts(&exact), 2);
            assert_ne!(pick_map(RANDOM_EXACT, 2, seed, &exact), exact);
            assert!(starts(&pick_map(RANDOM_AT_LEAST, 5, seed, "")) >= 5);
        }
        // No map has exactly 7 starts: the larger ones.
        assert_eq!(starts(&pick_map(RANDOM_EXACT, 7, 3, "")), 8);
        let text = file("Ann", 0, &[("Bob", 2, 40001)], "").replace(
            "Map=Ice_Age.yro (6 players)",
            &format!("Map={RANDOM_EXACT}"),
        );
        let launch = to_cncnet(&text).unwrap();
        assert_eq!(starts(scenario_of(&launch).unwrap()), 2);
        assert_eq!(pick_map("Tower.mmx (4 players)", 2, 1, ""), "Tower.mmx");
    }
}
