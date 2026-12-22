//! *(VERA, Warpzone fork)* The warp menu's Rules now > Map: the
//! running match moves to another map, its Houses with it.
//!
//! At the frame that executed the `ChangeMap` request
//! (`app::match_files`), every peer captures the same carry
//! ([`crate::sim::map_carry`]), starts the new map with the same Houses
//! through a Warpzone launch file and, before the new world's first frame,
//! rebuilds them (`Simulation::apply_map_carry`) and gives each its colour
//! again.
//!
//! - Offline: a fresh launch file, the player first (`Side0=`), then each
//!   other House with its country and AI level (`AISides=` / `AILevels=`).
//! - Online (a direct-UDP match from a Warpzone launch file: launcher lobby
//!   or warp online): that launch file again, with the new map, a seed of
//!   the old one and the frame, each player's House's country and the
//!   computer Houses. Every peer closes its match and opens the new direct
//!   spawn on the same ports; its admission scope comes from seed and map,
//!   so nothing of the old match crosses over. Every player must still be
//!   in the match.

use std::cell::RefCell;

use crate::app::AppState;
use crate::app::frontend::warpzone_spawn::SIDES;
use crate::rules::house_colors::HouseColorIndex;
use crate::rules::ini_parser::IniFile;
use crate::sim::house_control::HouseControl;
use crate::sim::house_state::HouseDifficulty;
use crate::sim::map_carry::{CarriedHouse, MapCarry};
use crate::sim::match_rules::MatchFileRequest;

struct Pending {
    carry: MapCarry,
    colours: Vec<Option<HouseColorIndex>>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

fn notice(state: &mut AppState, text: &str) {
    crate::app::match_files::notice(state, text);
}

fn level(control: HouseControl) -> &'static str {
    match control {
        HouseControl::StockAi(HouseDifficulty::Easy) => "Easy",
        HouseControl::StockAi(HouseDifficulty::Hard) => "Hard",
        // A bot's AI level is its title ("Vanguard", "Marshal").
        HouseControl::Bot(kind) if crate::sim::bot::info(kind).name != "idle" => crate::sim::bot::info(kind).title,
        _ => "Normal",
    }
}

fn side(house: Option<&CarriedHouse>) -> String {
    house
        .and_then(|h| SIDES.get(usize::from(h.country)))
        .map(|side| *side)
        .unwrap_or("Random")
        .to_owned()
}

/// The launch file's seats, lowest first: the players in source order.
fn seats(launch: &str) -> Vec<u32> {
    let ini = IniFile::from_str(launch.trim_start_matches('\u{feff}'));
    let seat = |section: &str| {
        ini.section(section)
            .and_then(|s| s.read_string("Seat", "", 16).trim().parse::<u32>().ok())
    };
    let peers = (1..).map_while(|n| {
        let name = format!("Peer{n}");
        ini.section(&name).map(|_| seat(&name))
    });
    let mut seats: Vec<u32> = std::iter::once(seat("Warpzone"))
        .chain(peers)
        .flatten()
        .collect();
    seats.sort_unstable();
    seats
}

/// `launch` with its `[Warpzone]` section's match keys replaced by `lines`.
fn rewrite(launch: &str, lines: &str) -> String {
    const KEYS: [&str; 13] = [
        "Map",
        "Seed",
        "AI",
        "AISides",
        "AILevels",
        "AvoidMap",
        "ShortGame",
        "Superweapons",
        "Crates",
        "MCVRedeploy",
        "BuildOffAlly",
        "MultiEngineer",
        "Teams",
    ];
    let mut out = String::new();
    let mut in_warpzone = false;
    for line in launch.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_warpzone = trimmed.eq_ignore_ascii_case("[Warpzone]");
            out += line;
            out += "\n";
            if in_warpzone {
                out += lines;
            }
            continue;
        }
        let key = trimmed.split('=').next().unwrap_or("").trim();
        let side_key =
            key.len() > 4 && key.is_char_boundary(4) && key[..4].eq_ignore_ascii_case("Side");
        let dropped = in_warpzone && (KEYS.iter().any(|k| k.eq_ignore_ascii_case(key)) || side_key);
        if !dropped {
            out += line;
            out += "\n";
        }
    }
    out
}

/// The frame ordered a map change: capture and restart.
pub(crate) fn begin(state: &mut AppState, request: &MatchFileRequest) {
    let network = state.match_state.live_network.is_some();
    let launch = crate::app::frontend::warpzone_spawn::last_launch();
    let seats = launch.as_deref().map(seats).unwrap_or_default();
    if network {
        let present = state
            .match_state
            .live_network
            .as_ref()
            .map_or(0, |live| live.connections().peers().count() + 1);
        let reason = if launch.is_none() {
            Some("Map change online needs a match started from Warpzone.")
        } else if present != seats.len() {
            Some("Map change online needs every player still in the match.")
        } else {
            None
        };
        if let Some(reason) = reason {
            notice(state, reason);
            return;
        }
    }
    let Some(rt) = state.match_state.sim_runtime.runtime() else {
        return;
    };
    let sim = &rt.simulation;
    let humans = if network { seats.len() } else { 1 };
    let mut order = if network {
        sim.carry_order_network(humans)
    } else {
        sim.carry_order_offline()
    };
    // A launch takes eight Houses at most.
    order.truncate(8);
    if order.len() < 2 {
        notice(state, "Map change: a match needs two Houses.");
        return;
    }
    let carry = sim.capture_map_carry(&rt.resources.rules, &order);
    let options = sim.session().game_options();
    let mut rules = super::warp_state::Settings::default();
    for rule in crate::sim::match_rules::MatchRule::ALL {
        rules.set_rule(rule, rule.get(options));
    }
    let speed = options.game_speed.clamp(0, 6);
    let seed = (sim.session().match_seed() as u32)
        .rotate_left(7)
        .wrapping_add(sim.session().binary_frame());
    let computers = &carry.houses[humans..];
    let ai_lines = format!(
        "AI={}\nAISides={}\nAILevels={}\n",
        computers.len(),
        computers
            .iter()
            .map(|h| side(h.as_ref()))
            .collect::<Vec<_>>()
            .join(","),
        computers
            .iter()
            .map(|h| level(h.as_ref().map_or(HouseControl::Nobody, |h| h.control)))
            .collect::<Vec<_>>()
            .join(","),
    );
    let text = if network {
        let sides: String = seats
            .iter()
            .enumerate()
            .map(|(rank, seat)| format!("Side{seat}={}\n", side(carry.houses[rank].as_ref())))
            .collect();
        rewrite(
            launch.as_deref().unwrap_or_default(),
            &format!(
                "Map={}\nSeed={seed}\n{ai_lines}{}{sides}",
                request.text,
                rules.rule_lines()
            ),
        )
    } else {
        let name = super::warp_state::clean_name(
            state
                .match_state
                .session
                .local_player_name()
                .unwrap_or("Commander"),
        );
        format!(
            "[Warpzone]\nName={name}\nSeat=0\nPort=1234\nSeed={seed}\nMap={}\nMode=Battle\n\
             {ai_lines}AILevel=Normal\nCredits=10000\nUnits=0\nSpeed={speed}\n{}Side0={}\n",
            request.text,
            rules.rule_lines(),
            side(carry.houses[0].as_ref()),
        )
    };
    let colours = carry
        .houses
        .iter()
        .map(|h| {
            let h = h.as_ref()?;
            state
                .match_state
                .match_presentation
                .house_color_map()
                .get(&h.name)
                .copied()
        })
        .collect();
    let request = super::warp_state::write_launch_file("spawn-map.ini", &text)
        .and_then(|path| crate::app::frontend::spawn_ini::SpawnRequest::read(&path));
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            log::warn!("Map change: {error:#}");
            notice(state, &format!("Map change: {error:#}"));
            if network {
                // The others move on; this machine cannot follow.
                crate::app::match_runtime::network_match::request_leave(
                    &mut state.match_state.network_wait,
                );
            }
            return;
        }
    };
    log::info!(
        "Map change: {} Houses to {} ({})",
        carry.houses.len(),
        request_map(&text),
        if network { "online" } else { "offline" }
    );
    let map = request_map(&text).to_owned();
    // The warp session goes on with the new match: its end is not this one's.
    super::with(|w| {
        w.was_in_game = false;
        let mut settings = w.state.settings();
        settings.last_map = map;
        w.state.set_settings(settings);
    });
    crate::app::App::retire_running_scenario(state);
    super::leave_match(state);
    PENDING.with(|p| *p.borrow_mut() = Some(Pending { carry, colours }));
    if let Err(error) = crate::app::App::start_spawn_session(state, request) {
        log::warn!("Map change: new match failed: {error:#}");
        PENDING.with(|p| p.borrow_mut().take());
        crate::app::App::return_to_main_menu(state);
    }
}

fn request_map(text: &str) -> &str {
    text.lines()
        .find_map(|l| l.strip_prefix("Map="))
        .unwrap_or("")
}

/// The new world stands and has not run a frame: it waits for its carry.
pub(crate) fn waiting(match_state: &crate::app::match_runtime::state::MatchState) -> bool {
    PENDING.with(|p| p.borrow().is_some())
        && match_state
            .sim_runtime
            .runtime()
            .is_some_and(|rt| rt.simulation.session().binary_frame() == 0)
}

/// Before the new world's first frame: rebuild the carried Houses.
pub(crate) fn poll(state: &mut AppState) {
    if !waiting(&state.match_state)
        || *state.frontend.chrome.screen() != crate::ui::game_screen::GameScreen::InGame
    {
        return;
    }
    let Some(pending) = PENDING.with(|p| p.borrow_mut().take()) else {
        return;
    };
    let Some(rt) = state
        .match_state
        .sim_runtime
        .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
    else {
        return;
    };
    let pairs = rt.simulation.apply_map_carry(
        &pending.carry,
        &rt.resources.rules,
        Some(rt.resources.rules.overlay_registry()),
    );
    let names: Vec<(String, String)> = pairs
        .iter()
        .map(|(old, id)| {
            (
                old.clone(),
                rt.simulation.interner().resolve(*id).to_owned(),
            )
        })
        .collect();
    let colours = state.match_state.match_presentation.colors_mut().house_color_map_mut();
    for (old, new) in names {
        let k = pending
            .carry
            .houses
            .iter()
            .position(|h| h.as_ref().is_some_and(|h| h.name == old));
        if let Some(Some(colour)) = k.and_then(|k| pending.colours.get(k)) {
            colours.insert(new, *colour);
        }
    }
    notice(state, "The match moved to the new map.");
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    const LAUNCH: &str = "[Warpzone]\nName=Bravo\nSeat=3\nPort=2\nSeed=4\nMap=A.yro\nAI=1\n\
                          Side3=Cuba\nCrates=Off\n[Peer1]\nName=Alpha\nSeat=1\nPort=1\n";

    #[test]
    fn a_launch_file_moves_to_the_new_map_and_keeps_its_players() {
        assert_eq!(seats(LAUNCH), vec![1, 3]);
        let out = rewrite(LAUNCH, "Map=B.yro\nSeed=9\nSide1=Yuri\n");
        let ini = IniFile::from_str(&out);
        let wz = ini.section("Warpzone").unwrap();
        let get = |k: &str| wz.read_string(k, "", 64);
        assert_eq!(
            (get("Map"), get("Seed"), get("Side1"), get("Name")),
            ("B.yro".into(), "9".into(), "Yuri".into(), "Bravo".into())
        );
        assert_eq!(
            (get("Side3"), get("Crates"), get("AI")),
            ("".into(), "".into(), "".into())
        );
        assert_eq!(
            ini.section("Peer1").unwrap().read_string("Port", "", 8),
            "1"
        );
    }
}
