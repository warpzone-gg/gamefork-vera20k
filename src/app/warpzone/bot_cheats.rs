//! *(Warpzone fork)* A bot that declares cheats is named in the
//! chat when it takes a House, and once in every process that joins or
//! resumes the match later (`sim::bot::BotInfo::announcement`).

use crate::app::state::AppState;
use crate::sim::intern::InternedId;

thread_local! {
    /// Bot Houses whose declared cheats this process has named in the chat.
    static BOT_CHEATS_NAMED: std::cell::RefCell<Vec<(InternedId, u8)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A poll of the frame loop: names every bot's cheats not named yet.
pub(crate) fn announce(state: &mut AppState) -> Option<std::time::Instant> {
    let Some(rt) = state.match_state.sim_runtime.runtime() else {
        BOT_CHEATS_NAMED.with(|named| named.borrow_mut().clear());
        return None;
    };
    let sim = &rt.simulation;
    let lines: Vec<(InternedId, u8, String)> = sim
        .house_bots()
        .announcements()
        .filter(|(house, kind, _)| {
            BOT_CHEATS_NAMED.with(|named| !named.borrow().contains(&(*house, kind.0)))
        })
        .map(|(house, kind, line)| (house, kind.0, line))
        .collect();
    if lines.is_empty() {
        return None;
    }
    let rules_source = crate::app::shell_rules::RulesSource::of(
        state.frontend.chrome.shell_route(),
        state.frontend.chrome.screen(),
    );
    let mut sounds = crate::app::ui_sound::UiSounds::default();
    for (house, kind, line) in lines {
        BOT_CHEATS_NAMED.with(|named| named.borrow_mut().push((house, kind)));
        let name = state
            .match_state
            .sim_runtime
            .runtime()
            .map(|rt| rt.simulation.interner().resolve(house).to_owned())
            .unwrap_or_default();
        log::info!("Bot cheats: {name}: {line}");
        let mut ctx = state.match_state.message_ctx(
            &state.platform,
            &state.renderer,
            &state.diag,
            &mut state.frontend,
            rules_source,
            &state.shell_rules,
            &state.settings,
        );
        let rgb = crate::app::input::messages::player_line_rgb(
            ctx.sim_runtime,
            ctx.house_colors,
            ctx.rules,
            house,
        );
        crate::app::input::messages::post_chat_line(&mut ctx, &mut sounds, &name, &line, rgb);
    }
    crate::app::ui_sound::play_ui_sounds(
        crate::app::shell_rules::active_rules(
            rules_source,
            &state.shell_rules,
            state.match_state.sim_runtime.rules(),
        ),
        state.process_assets.audio_catalog(),
        &mut state.audio.sfx_player,
        sounds,
    );
    None
}
