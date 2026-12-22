//! *(Warpzone fork)* Autosave (Jan, 2026-11-12: "autosave games
//! periodically in the background. If there is a crash, I want to be able to
//! fix the problem and then load the last autosave in the fixed version and
//! continue").
//!
//! Every [`INTERVAL`] of wall time in a running match (offline, spectating
//! or online; not while following a host as a Watch spectator) the match is
//! written to one of two slots in the saves folder, `autosave-a.sav` and
//! `autosave-b.sav`, the older one replaced, so a crash during a write
//! leaves the other. The game's Load page lists them ("Autosave <map>").
//! The save is the ordinary snapshot: a later build loads it as long as the
//! saved layout did not change.

use std::cell::RefCell;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::app::state::AppState;
use crate::ui::game_screen::GameScreen;

/// Wall time between two autosaves.
const INTERVAL: Duration = Duration::from_secs(180);
const SLOTS: [&str; 2] = ["autosave-a.sav", "autosave-b.sav"];

#[derive(Default)]
struct Autosave {
    /// When the running match was first seen or last saved.
    since: Option<Instant>,
    /// The frame of the last save (no save while the match stands still).
    frame: Option<u32>,
}

thread_local! {
    static AUTOSAVE: RefCell<Autosave> = RefCell::new(Autosave::default());
}

/// Every event-loop turn.
pub(crate) fn poll(state: &mut AppState) {
    let frame = state
        .match_state
        .sim_runtime
        .runtime()
        .map(|rt| rt.simulation.session().binary_frame());
    let running = *state.frontend.chrome.screen() == GameScreen::InGame
        && frame.is_some_and(|f| f > 0)
        && !super::watching()
        && !super::standby_hidden()
        && state.match_state.skip_ahead.is_none();
    let now = Instant::now();
    let due = AUTOSAVE.with_borrow_mut(|a| {
        if !running {
            if *state.frontend.chrome.screen() != GameScreen::InGame {
                *a = Autosave::default();
            }
            return false;
        }
        let since = *a.since.get_or_insert(now);
        // `VERA_AUTOSAVE_SECS` shortens it for tests.
        let interval = std::env::var("VERA_AUTOSAVE_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or(INTERVAL, Duration::from_secs);
        now.duration_since(since) >= interval && a.frame != frame
    });
    if !due {
        return;
    }
    let dir = state.persistence.repository.directory().to_owned();
    let slot = older_slot(&dir);
    let path = dir.join(slot);
    if path.exists() {
        if let Err(error) = std::fs::remove_file(&path) {
            log::warn!("Autosave: cannot replace {}: {error}", path.display());
        }
    }
    let map = state
        .match_state
        .sim_runtime
        .runtime()
        .map(|rt| rt.simulation.session().map_name().to_owned())
        .unwrap_or_default();
    let map = map.rsplit_once('.').map_or(map.as_str(), |(stem, _)| stem);
    let started = Instant::now();
    match crate::app::persistence::commands::save_game_named(
        state,
        &format!("Autosave {map}"),
        slot,
    ) {
        Ok(path) => log::info!(
            "Autosave: frame {} to {} in {} ms",
            frame.unwrap_or(0),
            path.display(),
            started.elapsed().as_millis()
        ),
        Err(error) => log::warn!("Autosave failed: {error}"),
    }
    AUTOSAVE.with_borrow_mut(|a| {
        a.since = Some(Instant::now());
        a.frame = frame;
    });
}

/// The slot to write: a missing one, else the one written longer ago.
fn older_slot(dir: &Path) -> &'static str {
    let written = |name: &str| {
        std::fs::metadata(dir.join(name))
            .and_then(|m| m.modified())
            .ok()
    };
    match (written(SLOTS[0]), written(SLOTS[1])) {
        (None, _) => SLOTS[0],
        (_, None) => SLOTS[1],
        (Some(a), Some(b)) if a <= b => SLOTS[0],
        _ => SLOTS[1],
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn the_older_slot_is_replaced() {
        let dir = std::env::temp_dir().join(format!("vera-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(older_slot(&dir), SLOTS[0]);
        std::fs::write(dir.join(SLOTS[0]), b"a").unwrap();
        assert_eq!(older_slot(&dir), SLOTS[1]);
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.join(SLOTS[1]), b"b").unwrap();
        assert_eq!(older_slot(&dir), SLOTS[0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
