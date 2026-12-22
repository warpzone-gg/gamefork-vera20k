//! A touch screen's quantity menu on a build cameo: build one, five or ten,
//! build endlessly, hold or cancel (Jan, 2026-12-01: a finger swiped left
//! from a cameo opens it). The original sidebar's swipe is
//! `app::warpzone::touch_ui`, the touch HUD's `TouchHud.kt`; both end here.
//!
//! Not native: gamemd's sidebar takes one left or right click at a time
//! (`SelectClass::Action @ 0x006AAD00`). Every choice is made of the same
//! input a mouse gives, so other players, replays and the sync hash see
//! nothing but ordinary clicks: the first copy is the cameo's own left press
//! (it also resumes a held build), more copies are plain PRODUCE events
//! (`commands::queue_build_by_type`, as Shift-Click Batch Queue issues them),
//! endless is the Ctrl + left click repeat (`build_repeat`), hold is SUSPEND
//! and cancel ABANDON_ALL. The factory's own `[General]
//! MaximumQueuedObjects=` and build-limit checks still decide every copy.

use crate::app::input::{commands, sidebar_eva};
use crate::app::state::AppState;
use crate::app::ui_sound::{UiSound, UiSounds};
use crate::sim::production::{BuildQueueState, ProductionCategory};
use crate::ui::sidebar::SidebarAction;

pub(crate) use crate::app::input::cameo_menu_kinds::{ACTIONS, CameoMenuAction, offers};

/// *(Warpzone fork)* The touch HUD's menu row `action` ("1", "5",
/// "10", "endless", "hold" or "cancel") on the cameo `type_id`.
pub(crate) fn apply_hud(state: &mut AppState, type_id: &str, action: &str) {
    let action = match action {
        "1" => CameoMenuAction::Build(1),
        "5" => CameoMenuAction::Build(5),
        "10" => CameoMenuAction::Build(10),
        "endless" => CameoMenuAction::Endless,
        "hold" => CameoMenuAction::Hold,
        "cancel" => CameoMenuAction::Cancel,
        _ => return,
    };
    apply(state, type_id, action);
}

/// The production strip `type_id` builds on, in the scenario's rules.
pub(crate) fn category(state: &AppState, type_id: &str) -> Option<ProductionCategory> {
    crate::app::warpzone::rules(state)
        .and_then(|rules| rules.object(type_id))
        .map(crate::sim::production::category_for_object)
}

/// Carry out `action` on `type_id`'s cameo, which must be on the shown strip
/// (its left press reads it).
pub(crate) fn apply(state: &mut AppState, type_id: &str, action: CameoMenuAction) {
    let Some(category) = category(state, type_id) else {
        return;
    };
    if !offers(category, action) {
        return;
    }
    match action {
        CameoMenuAction::Build(count) => {
            state.match_state.input.build_repeat_mut().stop(type_id, category);
            // On a held build the press only resumes it, so all `count`
            // copies follow as PRODUCE events.
            let held = queue_states(state, type_id).contains(&BuildQueueState::Paused);
            press(state, type_id, category);
            let more = if held { count } else { count - 1 };
            if count > 1 && more > 0 {
                queue(state, type_id, category, more);
            }
        }
        CameoMenuAction::Endless => {
            // The checked row turns the repeat off again, as a second Ctrl +
            // left click does (`dispatch::sidebar`), and builds nothing.
            if state.match_state.input.build_repeat_mut().stop(type_id, category) {
                let mut sounds = UiSounds::default();
                sounds.push(UiSound::GuiBuild);
                play(state, sounds);
                return;
            }
            state.match_state.input.build_repeat_mut().toggle(type_id, category, None);
            // A held build goes on; an idle strip starts the first copy now,
            // and `build_repeat::top_up` keeps one more waiting.
            press(state, type_id, category);
        }
        CameoMenuAction::Hold => {
            state.match_state.input.build_repeat_mut().stop(type_id, category);
            if queue_states(state, type_id).contains(&BuildQueueState::Building) {
                let mut sounds = with_bus(state, |input, bus, sounds| {
                    commands::suspend_build(input, bus, sounds, type_id, category);
                });
                sounds.push(UiSound::GuiBuild);
                play(state, sounds);
                state
                    .match_state
                    .match_audio
                    .push_local_eva(sidebar_eva::EVA_ON_HOLD);
            }
        }
        CameoMenuAction::Cancel => {
            state.match_state.input.build_repeat_mut().stop(type_id, category);
            if !queue_states(state, type_id).is_empty() {
                let mut sounds = with_bus(state, |input, bus, sounds| {
                    commands::cancel_build_by_type(input, bus, sounds, type_id, category, true);
                });
                sounds.push(UiSound::GuiBuild);
                play(state, sounds);
                state
                    .match_state
                    .match_audio
                    .push_local_eva(sidebar_eva::EVA_CANCELED);
            }
        }
    }
}

/// The states of the local player's builds of `type_id`, in queue order.
fn queue_states(state: &AppState, type_id: &str) -> Vec<BuildQueueState> {
    let Some(type_iid) = state
        .match_state
        .sim_runtime
        .runtime()
        .and_then(|runtime| runtime.simulation.interner().get(type_id))
    else {
        return Vec::new();
    };
    crate::app::match_runtime::tactical_queries::local_queue_view_for(
        &state.match_state.sim_runtime,
        crate::app::warpzone::rules(state),
    )
        .into_iter()
        .filter(|item| item.type_id == type_iid)
        .map(|item| item.state)
        .collect()
}

/// The cameo's own left press: it builds, resumes or places as a click does.
fn press(state: &mut AppState, type_id: &str, category: ProductionCategory) {
    let at_build_limit = state
        .match_state
        .match_presentation
        .sidebar()
        .projection()
        .view()
        .and_then(|view| view.items.iter().find(|item| item.type_id == type_id))
        .is_some_and(|item| item.at_build_limit);
    let source = crate::app::warpzone::rules_source(state);
    crate::app::in_game_dispatch::apply_sidebar_action(
        &mut state.platform,
        &state.config,
        &state.renderer,
        &state.diag,
        &mut state.shell_art,
        &mut state.frontend,
        &mut state.dialogs,
        &state.shell_layout,
        &mut state.match_state,
        source,
        &state.shell_rules,
        &state.process_assets,
        &state.strings,
        &mut state.audio,
        &state.persistence,
        &mut state.settings,
        SidebarAction::CameoPress {
            type_id: type_id.to_string(),
            category,
            right: false,
            shift: false,
            endless: false,
            at_build_limit,
        },
    );
}

/// `count` more copies after the press, silently, as Shift-Click Batch Queue
/// adds them.
fn queue(state: &mut AppState, type_id: &str, category: ProductionCategory, count: u32) {
    let sounds = with_bus(state, |input, bus, sounds| {
        commands::queue_build_by_type(input, bus, sounds, type_id, category, count);
    });
    play(state, sounds);
}

/// The input and command bus of the match for one command, as the keys
/// issue theirs; the cues it asked for.
fn with_bus(
    state: &mut AppState,
    f: impl FnOnce(
        &crate::app::input::state::MatchInputState,
        &mut commands::CommandBus<'_>,
        &mut UiSounds,
    ),
) -> UiSounds {
    let mut sounds = UiSounds::default();
    let rules_source = crate::app::warpzone::rules_source(state);
    let (input, _, mut bus) = state.match_state.input_command_bus(
        &state.platform,
        &state.renderer,
        &state.diag,
        &state.frontend,
        rules_source,
        &state.shell_rules,
        &state.settings,
    );
    f(input, &mut bus, &mut sounds);
    sounds
}

fn play(state: &mut AppState, sounds: UiSounds) {
    let rules = crate::app::shell_rules::active_rules(
        crate::app::warpzone::rules_source(state),
        &state.shell_rules,
        state.match_state.sim_runtime.rules(),
    );
    crate::app::ui_sound::play_ui_sounds(
        rules,
        state.process_assets.audio_catalog(),
        &mut state.audio.sfx_player,
        sounds,
    );
}

#[cfg(all(test, tests_app_input_a_c))]
mod tests {
    use super::*;

    #[test]
    fn structures_get_one_at_a_time_and_no_endless_build() {
        for action in ACTIONS {
            assert!(offers(ProductionCategory::Infantry, action), "{action:?}");
        }
        let building = ProductionCategory::Building;
        assert!(offers(building, CameoMenuAction::Build(1)));
        assert!(offers(building, CameoMenuAction::Hold));
        assert!(offers(building, CameoMenuAction::Cancel));
        assert!(!offers(building, CameoMenuAction::Build(5)));
        assert!(!offers(building, CameoMenuAction::Endless));
    }
}
