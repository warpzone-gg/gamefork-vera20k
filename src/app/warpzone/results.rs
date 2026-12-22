//! *(VERA, Warpzone fork)* What the local House's result earns:
//! Warpzone achievements (descriptor `[[achievements]]`, unlocked per player
//! through libwarpzone) and a ranked ladder match's report (`online`).
//!
//! Called once per match from the outcome route
//! (`match_runtime::sim_tick::drive_local_player_outcome_exit`), on every
//! machine for its own players: the process's account and every local
//! account a controller here was given to ("Who plays?"), all on the one
//! House a VERA process plays. Spectators and replays earn nothing.

use crate::app::state::AppState;
use crate::sim::house_state::HouseDifficulty;

/// The achievements of `packaging/warpzone/vera20k.toml.in`: id, English name.
pub(super) const ACHIEVEMENTS: &[(&str, &str)] = &[
    ("win-brutal", "Brutal beaten"),
    ("win-allied", "Allied victory"),
    ("win-soviet", "Soviet victory"),
    ("win-yuri", "Yuri's victory"),
    ("allied-first", "Back in time"),
    ("allied-campaign", "Allied campaign"),
    ("soviet-first", "First strike"),
    ("soviet-campaign", "Soviet campaign"),
    ("ranked-win", "Ranked winner"),
    ("archon-win", "Shared command"),
];

/// Campaign milestones: the scenario file and the achievement it earns.
const MISSIONS: &[(&str, &str)] = &[
    ("ALL01UMD.MAP", "allied-first"),
    ("ALL07SMD.MAP", "allied-campaign"),
    ("SOV01UMD.MAP", "soviet-first"),
    ("SOV07TMD.MAP", "soviet-campaign"),
];

/// What the result says about the match, read from the simulation.
#[derive(Debug, Default, Clone)]
pub(super) struct Facts {
    pub victory: bool,
    pub campaign: bool,
    /// Side of the local House: 0 Allied, 1 Soviet, 2 Yuri.
    pub side: i32,
    pub map: String,
    /// An enemy computer House at the hardest level (Brutal).
    pub brutal_enemy: bool,
    /// An enemy House played by people or a bot.
    pub human_enemy: bool,
    /// Several players command the local House (archon).
    pub shared: bool,
    pub ranked: bool,
}

/// The achievements a result earns.
pub(super) fn earned(f: &Facts) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !f.victory {
        return out;
    }
    if f.campaign {
        out.extend(
            MISSIONS
                .iter()
                .filter(|(map, _)| f.map.eq_ignore_ascii_case(map))
                .map(|(_, id)| *id),
        );
        return out;
    }
    if f.brutal_enemy && !f.human_enemy {
        out.push("win-brutal");
    }
    match f.side {
        0 => out.push("win-allied"),
        1 => out.push("win-soviet"),
        2 => out.push("win-yuri"),
        _ => {}
    }
    if f.ranked {
        out.push("ranked-win");
    }
    if f.shared {
        out.push("archon-win");
    }
    out
}

/// The facts of the local House's result; `None` when no House of this
/// machine's players finished (spectating, a replay, bots only).
pub(super) fn facts(state: &AppState, victory: bool, ranked: bool) -> Option<Facts> {
    if state.match_state.match_diagnostics.is_replay_playback() {
        return None;
    }
    let rt = state.match_state.sim_runtime.runtime()?;
    let sim = &rt.simulation;
    let session = sim.session();
    let owner = session.current_house()?;
    if session.is_observer_house(owner) {
        return None;
    }
    let house = sim.houses().get(&owner)?;
    if !house.is_human() {
        return None;
    }
    let order = sim.houses().order();
    let index = sim.houses().index_of(owner)?;
    let shared = session.game_mode().is_network()
        && session
            .network_sources(order.len())
            .filter(|&(sender, h)| h == index && !session.sender_muted(sender))
            .count()
            >= 2;
    let mut facts = Facts {
        victory,
        campaign: !session.game_mode().is_nonzero(),
        side: house.side_index(),
        map: session.map_name().to_owned(),
        shared,
        ranked,
        ..Facts::default()
    };
    let alliances = sim.house_alliances();
    for &id in order {
        if id == owner || session.is_observer_house(id) {
            continue;
        }
        let Some(other) = sim.houses().get(&id) else { continue };
        if other.multiplay_passive() || alliances.is_allied(sim.interner(), owner, id) {
            continue;
        }
        if other.is_human() {
            facts.human_enemy = true;
        } else if other.difficulty() == HouseDifficulty::Hard {
            facts.brutal_enemy = true;
        }
    }
    Some(facts)
}

/// Unlocks `ids` for every account in `accounts` (`None` = the machine's
/// primary). Returns the names of those new for somebody here.
pub(super) fn unlock(accounts: &[Option<String>], ids: &[&str]) -> Vec<String> {
    let Some(kit) = super::ffi::kit_api() else {
        return Vec::new();
    };
    let game = super::ffi::c(super::GAME_ID);
    let mut new = Vec::new();
    for id in ids {
        let cid = super::ffi::c(id);
        let mut fresh = false;
        for account in accounts {
            let account = account.as_deref().map(super::ffi::c);
            // SAFETY: valid C strings; nothing is kept.
            let r = unsafe {
                (kit.wz_achievement_unlock)(
                    game.as_ptr(),
                    super::ffi::c_opt(account.as_ref()),
                    cid.as_ptr(),
                )
            };
            log::info!("Warpzone achievement {id} for {account:?}: {r}");
            fresh |= r == 1;
        }
        if fresh && let Some((_, name)) = ACHIEVEMENTS.iter().find(|(a, _)| a == id) {
            new.push(super::text::t(name));
        }
    }
    new
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn a_win_against_brutal_ai_as_yuri_earns_both() {
        let f = Facts { victory: true, side: 2, brutal_enemy: true, ..Facts::default() };
        assert_eq!(earned(&f), ["win-brutal", "win-yuri"]);
        // A person among the enemies: not a win against the AI.
        let f = Facts { human_enemy: true, ..f };
        assert_eq!(earned(&f), ["win-yuri"]);
        assert!(earned(&Facts { victory: false, ..f }).is_empty());
    }

    #[test]
    fn campaign_milestones_follow_the_mission_file() {
        let f = Facts { victory: true, campaign: true, map: "all07smd.map".into(), ..Facts::default() };
        assert_eq!(earned(&f), ["allied-campaign"]);
        let f = Facts { map: "SOV02SMD.MAP".into(), ..f };
        assert!(earned(&f).is_empty());
    }

    #[test]
    fn every_earned_id_is_declared_in_the_descriptor() {
        let descriptor = include_str!("../../../packaging/warpzone/vera20k.toml.in");
        for (id, _) in ACHIEVEMENTS {
            assert!(descriptor.contains(&format!("id = \"{id}\"")), "{id}");
        }
        for (_, id) in MISSIONS {
            assert!(ACHIEVEMENTS.iter().any(|(a, _)| a == id));
        }
    }
}
