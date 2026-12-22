//! *(VERA, Warpzone fork)* Drop-in, drop-out for launcher-lobby
//! (tier 0) matches.
//!
//! The launcher closes its lobby room when the match starts and only tunnels
//! the game's UDP, so nobody can come into a running tier-0 match through it.
//! VERA therefore gives the match a room of its own once it runs: the host
//! (source 0) hosts a Warpzone room ([`super::online`], listed like an online
//! warp match's) and sends its id to the others as a hidden chat line
//! ([`ROOM_LINE`], repeated until each is in); they join it. The match keeps
//! running on the launcher's tunnel. Somebody joining that room later (a
//! player who dropped, coming back with the launcher's Join, or a newcomer)
//! starts the online session's resync: every machine saves at one frame, the
//! host sends its save to the newcomer, and all restart from it on the
//! room's own bridge — from then on it is an online warp match. A dropped
//! player's House waits under the lobby's "If a player drops" control
//! (`VeraDeparted`, set before the first frame on every machine) and is
//! handed back when they return; a newcomer takes an AI House on the warp
//! menu's Players page.

use super::warp_state::Settings;
use crate::rules::ini_parser::IniFile;

/// The chat line that carries the host's room: never shown.
pub(crate) const ROOM_LINE: &str = "\u{1}wzroom ";

/// A tier-0 match of this process, until it is adopted by a room.
#[derive(Debug, Clone)]
pub(super) struct Launch {
    pub seed: u32,
    pub match_id: String,
    /// The match as warp settings: what a restart from a save starts with.
    pub settings: Settings,
}

impl Launch {
    /// The launcher's file (`lobby`) and its conversion (`launch`, with the
    /// resolved map); `None` for a launch without other players.
    pub(super) fn read(lobby: &str, launch: &str) -> Option<Self> {
        let ini = IniFile::from_str(lobby.trim_start_matches('\u{feff}'));
        let wz = ini.section("Warpzone")?;
        ini.section("Peer1")?;
        let text = |key: &str| Some(wz.read_string(key, "", 512)).filter(|v| !v.is_empty());
        let number = |key: &str| text(key).and_then(|v| v.trim().parse::<u32>().ok());
        let on = |key: &str, default: bool| text(key).map_or(default, |v| v.trim() == "On");
        let seed = number("Seed")?;
        let defaults = Settings::default();
        let settings = Settings {
            map: crate::app::frontend::warpzone_spawn::scenario_of(launch)?.to_owned(),
            ai: number("AI").unwrap_or(0),
            ai_level: text("AILevel").unwrap_or(defaults.ai_level),
            mode: text("Mode").unwrap_or(defaults.mode),
            speed: number("Speed").unwrap_or(defaults.speed),
            credits: number("Credits").unwrap_or(defaults.credits),
            departed: text("Departed").unwrap_or(defaults.departed),
            short_game: on("ShortGame", true),
            super_weapons: on("Superweapons", true),
            crates: on("Crates", false),
            mcv_repacks: on("MCVRedeploy", true),
            build_off_ally: on("BuildOffAlly", false),
            multi_engineer: on("MultiEngineer", false),
            map_code: super::map_code::from_launch(wz),
            ..defaults
        };
        Some(Self {
            seed,
            match_id: format!("t0-{seed:08x}"),
            settings,
        })
    }
}

/// The room id of a [`ROOM_LINE`].
pub(super) fn room_of(line: &str) -> Option<&str> {
    line.strip_prefix(ROOM_LINE)
        .map(str::trim)
        .filter(|r| !r.is_empty())
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    /// A two-player lobby file: the match's settings with the resolved map,
    /// so a restart from a save loads the same map and rules.
    #[test]
    fn a_lobby_match_reads_as_warp_settings() {
        let lobby = "[Warpzone]\nName=Ann\nSeat=0\nPort=1234\nSeed=77\nMap=Random map for player count\n\
                     AI=2\nAILevel=Hard\nCrates=On\nDeparted=Vanguard\nSpeed=3\n\
                     [Peer1]\nName=Bob\nSeat=1\nPort=40001\n";
        let launch = crate::app::frontend::warpzone_spawn::to_cncnet(lobby).unwrap();
        let read = Launch::read(lobby, &launch).unwrap();
        assert_eq!(read.match_id, "t0-0000004d");
        let s = read.settings;
        assert!(
            s.map.ends_with(".yro") || s.map.ends_with(".mmx"),
            "{}",
            s.map
        );
        assert_eq!((s.ai, s.ai_level.as_str(), s.speed), (2, "Hard", 3));
        assert!(s.crates && s.short_game);
        assert_eq!(
            s.departed_control(),
            Some(crate::sim::house_control::HouseControl::Bot(
                crate::sim::bot::kind_by_name("Vanguard").unwrap()
            ))
        );
        assert!(launch.contains("VeraDeparted=Vanguard\n"));
        // Alone (no peer): nothing to come back to.
        let alone = lobby.split("[Peer1]").next().unwrap();
        assert!(Launch::read(alone, &launch).is_none());
        assert_eq!(room_of("\u{1}wzroom abc123"), Some("abc123"));
    }
}
