//! *(VERA, Warpzone fork)* Saving and loading a running network
//! match, and the other requests a frame orders for between two frames
//! (`sim::match_rules::MatchFileAction`).
//!
//! gamemd offers no save or load in a network game (the BBA/FF in-game
//! menus have neither button). VERA's in-game menu gives a network match
//! Save and Load, and both run on every peer alike:
//!
//! - Save sends one ordered event; every peer executes it at the same frame
//!   and, before the next frame, writes its own copy of the match under the
//!   same name (`mp_<seed><frame>.bin`): the same world on every machine.
//! - Load (of such a save of this match) sends one ordered event; at its
//!   frame every peer stops, lets the old timeline's packets be delivered,
//!   restores its copy and restarts the lockstep at the save's frame over
//!   fresh channels under a new scope derived alike on every peer
//!   (`LiveCommandSession::restarted_at`), so nothing of the abandoned
//!   timeline reaches the restored one. The save's queued future events
//!   differ between machines and are dropped on every one.
//!
//! The simulation holds while a request waits (`holds`, also behind an open
//! menu): no peer runs a frame past it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::app::AppState;
use crate::app::match_runtime::state::MatchState;
use crate::sim::match_rules::{MatchFileAction, MatchFileRequest};

/// How long a load waits for the old timeline's sends to be acknowledged.
const DRAIN: Duration = Duration::from_secs(5);

struct PendingLoad {
    path: PathBuf,
    id: u64,
    since: Instant,
}

thread_local! {
    static LOADING: RefCell<Option<PendingLoad>> = const { RefCell::new(None) };
}

/// The match may not run its next frame: a frame ordered a request the app
/// has not carried out, or a load waits for the old timeline to drain.
pub(crate) fn holds(match_state: &MatchState) -> bool {
    crate::app::warpzone::map_change::waiting(match_state)
        || LOADING.with(|l| l.borrow().is_some())
        || match_state
            .sim_runtime
            .runtime()
            .is_some_and(|rt| rt.simulation.pending_match_file().is_some())
}

/// A save of a network match: the match seed and the frame it holds.
pub(crate) fn save_name(id: u64) -> String {
    format!("mp_{id:016x}.bin")
}

pub(crate) fn save_id(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let hex = name.strip_prefix("mp_")?.strip_suffix(".bin")?;
    (hex.len() == 16)
        .then(|| u64::from_str_radix(hex, 16).ok())
        .flatten()
}

fn match_seed(state: &AppState) -> Option<u32> {
    let rt = state.match_state.sim_runtime.runtime()?;
    Some(rt.simulation.session().seed() as u32)
}

/// The in-game menu offers Save and Load in this network match: one over
/// direct UDP (LAN, launcher lobby, warp), whose lockstep can restart.
pub(crate) fn network_saves(state: &AppState) -> bool {
    network_saves_in(&state.match_state)
}

/// [`network_saves`] from the match owner alone.
pub(crate) fn network_saves_in(match_state: &crate::app::match_runtime::state::MatchState) -> bool {
    match_state
        .live_network
        .as_ref()
        .is_some_and(|live| live.lan_scope().is_some() && !live.uses_sequenced_lockstep())
}

fn issue(state: &mut AppState, action: MatchFileAction, id: u64, text: &str) -> bool {
    let Some(rt) = state
        .match_state
        .sim_runtime
        .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
    else {
        return false;
    };
    let sim = &mut rt.simulation;
    let Some(owner) = sim
        .session()
        .current_house()
        .map(|id| sim.interner().resolve(id).to_owned())
    else {
        return false;
    };
    let command = crate::sim::command::Command::MatchFile {
        action,
        id,
        text: crate::sim::match_rules::match_file_text(text),
    };
    log::info!("Match files: {command:?}");
    crate::app::input::commands::schedule_command_in_sim(sim, &owner, command).is_some()
}

/// The save browser's Save in a network match: every peer saves.
pub(crate) fn request_save(state: &mut AppState, description: &str) -> bool {
    issue(state, MatchFileAction::Save, 0, description)
}

/// The save browser's Load in a network match: every peer loads `path`'s
/// save of this match. Err: why not (shown to the player).
pub(crate) fn request_load(state: &mut AppState, path: &Path) -> Result<(), String> {
    let id = save_id(path).ok_or("Only saves made in a network match can be loaded in one.")?;
    if Some((id >> 32) as u32) != match_seed(state) {
        return Err("That save is of another match.".into());
    }
    if !issue(state, MatchFileAction::Load, id, "") {
        return Err("The load could not be sent.".into());
    }
    Ok(())
}

/// Every frame of the app: carries out what the last frame ordered.
pub(crate) fn poll(state: &mut AppState) {
    crate::app::warpzone::map_change::poll(state);
    if LOADING.with(|l| l.borrow().is_some()) {
        let drained = state.match_state.live_network.as_ref().is_none_or(|live| {
            let peers: Vec<i32> = live.connections().peers().map(|(id, _)| id).collect();
            peers.into_iter().all(|id| {
                i8::try_from(id)
                    .ok()
                    .and_then(|house| live.queued_send_count(house))
                    .is_none_or(|n| n == 0)
            })
        });
        let load = LOADING.with(|l| {
            let mut l = l.borrow_mut();
            let due = l
                .as_ref()
                .is_some_and(|p| drained || p.since.elapsed() >= DRAIN);
            if due { l.take() } else { None }
        });
        if let Some(load) = load {
            finish_load(state, load);
        }
        return;
    }
    let request = state
        .match_state
        .sim_runtime
        .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        .and_then(|rt| rt.simulation.take_match_file());
    let Some(request) = request else { return };
    match request.action {
        MatchFileAction::Save => save(state, &request),
        MatchFileAction::Load => begin_load(state, &request),
        MatchFileAction::ChangeMap => crate::app::warpzone::map_change::begin(state, &request),
    }
}

/// A line in the match's message list, as a selection notice posts it.
pub(crate) fn notice(state: &mut AppState, text: &str) {
    let rules_source = crate::app::shell_rules::RulesSource::of(
        state.frontend.chrome.shell_route(),
        state.frontend.chrome.screen(),
    );
    let mut ctx = state.match_state.message_ctx(
        &state.platform,
        &state.renderer,
        &state.diag,
        &mut state.frontend,
        rules_source,
        &state.shell_rules,
        &state.settings,
    );
    crate::app::input::messages::post_selection_navigation_text(&mut ctx, text);
}

fn save(state: &mut AppState, request: &MatchFileRequest) {
    let (Some(seed), Some(frame)) = (
        match_seed(state),
        state
            .match_state
            .sim_runtime
            .runtime()
            .map(|rt| rt.simulation.session().binary_frame()),
    ) else {
        return;
    };
    let id = (u64::from(seed) << 32) | u64::from(frame);
    let description = if request.text.is_empty() {
        "Network game".to_owned()
    } else {
        request.text.clone()
    };
    match crate::app::persistence::commands::save_game_named(state, &description, &save_name(id)) {
        Ok(path) => {
            log::info!("Match files: saved frame {frame} to {}", path.display());
            notice(state, &format!("Game saved: {description}"));
        }
        Err(error) => {
            log::error!("Match files: saving failed: {error}");
            notice(state, &format!("Saving failed: {error}"));
        }
    }
}

fn begin_load(state: &mut AppState, request: &MatchFileRequest) {
    let path = state
        .persistence
        .repository
        .directory()
        .join(save_name(request.id));
    if !path.is_file() || state.match_state.live_network.is_none() {
        // The others load it: this machine cannot follow and leaves.
        log::error!("Match files: no save {} to load", path.display());
        notice(
            state,
            "Load: this machine has no copy of that save; leaving the match.",
        );
        crate::app::match_runtime::network_match::request_leave(
            &mut state.match_state.network_wait,
        );
        return;
    }
    notice(state, "Loading the saved game for every player ...");
    LOADING.with(|l| {
        *l.borrow_mut() = Some(PendingLoad {
            path,
            id: request.id,
            since: Instant::now(),
        })
    });
}

/// The scope of the restored timeline: the running one's, moved on by the
/// load, the same on every peer.
fn next_scope(
    scope: crate::net::lan_messages::SessionScope,
    id: u64,
) -> crate::net::lan_messages::SessionScope {
    let mut epoch = scope.epoch;
    for (n, byte) in id.to_le_bytes().iter().enumerate() {
        epoch[n] ^= byte;
        epoch[n + 8] ^= byte.rotate_left(3);
    }
    crate::net::lan_messages::SessionScope {
        epoch,
        revision: scope.revision.wrapping_add(1).max(1),
    }
}

fn finish_load(state: &mut AppState, load: PendingLoad) {
    let Some(live) = state.match_state.live_network.take() else {
        return;
    };
    let Some(scope) = live.lan_scope() else {
        state.match_state.live_network = Some(live);
        return;
    };
    log::info!("Match files: loading {}", load.path.display());
    let session = state.match_state.session.clone();
    let result = crate::app::persistence::commands::try_load_save_file(state, &load.path);
    state.match_state.session = session;
    if let Err(error) = result {
        log::error!("Match files: load failed: {error}");
        state.match_state.live_network = Some(live);
        notice(state, "Loading failed; leaving the match.");
        crate::app::match_runtime::network_match::request_leave(
            &mut state.match_state.network_wait,
        );
        return;
    }
    let Some(rt) = state
        .match_state
        .sim_runtime
        .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
    else {
        return;
    };
    let frame = rt.simulation.session().binary_frame();
    rt.simulation.clear_pending_network_commands();
    match live.restarted_at(frame, next_scope(scope, load.id)) {
        Ok(live) => {
            state.match_state.live_network = Some(live);
            // Queue_AI_Multiplayer 0x647849: a restart at a nonzero frame
            // clears the checksum history, with its 256-frame grace.
            state
                .match_state
                .sim_runtime
                .reset_frame_checksum_history(frame);
            state.match_state.menus.set_saved_game_browser(None);
            let rules_source =
                crate::app::shell_rules::RulesSource::of(state.frontend.chrome.shell_route(), state.frontend.chrome.screen());
            crate::app::App::enter_in_game_menu_state(
                &mut state.platform,
                &state.config,
                &state.renderer,
                &mut state.shell_art,
                &mut state.frontend,
                &mut state.dialogs,
                &state.shell_layout,
                &mut state.match_state,
                rules_source,
                &state.shell_rules,
                &state.process_assets,
                &state.strings,
                &mut state.audio,
                &state.persistence,
                &mut state.settings,
                crate::ui::pause_menu::InGameMenuState::Closed,
            );
            log::info!("Match files: restarted the lockstep at frame {frame}");
            notice(state, "Saved game loaded.");
        }
        Err(error) => {
            log::error!("Match files: the lockstep could not restart: {error}");
            notice(state, "The network game could not restart after the load.");
        }
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn a_network_save_name_holds_its_id() {
        let id = 0x1234_5678_0000_0abc;
        let name = save_name(id);
        assert_eq!(save_id(Path::new(&name)), Some(id));
        assert_eq!(save_id(Path::new("save_x_tick5_1.bin")), None);
    }

    #[test]
    fn a_load_moves_the_scope_on_alike() {
        let scope = crate::net::lan_messages::SessionScope {
            epoch: [7; 16],
            revision: 3,
        };
        let a = next_scope(scope, 42);
        assert_eq!(a, next_scope(scope, 42));
        assert_ne!(a, scope);
        assert_ne!(a.epoch, next_scope(scope, 43).epoch);
        assert_eq!(a.revision, 4);
    }
}
