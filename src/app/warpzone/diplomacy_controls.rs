//! *(Warpzone fork)* Who plays each House, on the in-game
//! Diplomacy page (Jan, 2026-11-14: "changing the ai while playing ...
//! add them to the normal player overview ... so they work with and without
//! warp UI"). Under each House's name a line says who controls it (the
//! player, the stock AI, a bot, nobody); a click steps it to the next one,
//! as the warp menu's Players page does (`Command::SetHouseControl`). The
//! first free row offers a new bot House, as an enemy or as an ally
//! (`Command::AddHouse`).

use crate::app::AppState;
use crate::sim::house_control::HouseControl;
use crate::sim::house_state::HouseDifficulty;
use crate::ui::shell::diplomacy::{
    DIPLOMACY_ROWS, DiplomacyControl, DiplomacyLayout, DiplomacyView,
};
use crate::ui::shell::geom::RectPx;

/// What a cell does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    /// The House at this House-array index and who controls it now.
    Control { house: usize, label: String },
    /// A new bot House: an ally of the player's, or an enemy of all.
    Add { ally: bool },
}

thread_local! {
    /// The last change asked for per House: (House index, its control when
    /// asked, the control asked for).
    static REQUESTED: std::cell::RefCell<Vec<(usize, Option<HouseControl>, HouseControl)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The controls in the order a click steps through them.
fn cycle(my_sender: i8) -> Vec<(HouseControl, i8)> {
    let mut out = vec![
        (HouseControl::Players, my_sender),
        (HouseControl::StockAi(HouseDifficulty::Easy), -1),
        (HouseControl::StockAi(HouseDifficulty::Normal), -1),
        (HouseControl::StockAi(HouseDifficulty::Hard), -1),
    ];
    // The idle bot (kind 0) plays nothing.
    for kind in 1..crate::sim::bot::BOTS.len() {
        if let Some(kind) = crate::sim::bot::kind_new(kind as u8) {
            out.push((HouseControl::Bot(kind), -1));
        }
    }
    out.push((HouseControl::Nobody, -1));
    out
}

/// The cells on the page shown, with their rects (window pixels).
pub(crate) fn cells(
    rt: &crate::sim::runtime::SimRuntime,
    layout: &DiplomacyLayout,
    view: &DiplomacyView,
) -> Vec<(Cell, RectPx)> {
    let sim = &rt.simulation;
    let Some(player_index) = sim
        .session()
        .current_house()
        .and_then(|id| sim.houses().index_of(id))
    else {
        return Vec::new();
    };
    let below = |rect: RectPx| RectPx::new(rect.x, rect.y + rect.h, rect.w + rect.w / 2, rect.h);
    let mut out = Vec::new();
    // The add lines go on the first free row below the last House.
    let free = view
        .rows
        .iter()
        .rposition(Option::is_some)
        .map(|last| last + 1)
        .filter(|&slot| slot < DIPLOMACY_ROWS)
        .map(|slot| layout.control_rect(DiplomacyControl::Name(slot)));
    for slot in 0..DIPLOMACY_ROWS {
        let name = layout.control_rect(DiplomacyControl::Name(slot));
        if view.rows[slot].is_none() {
            continue;
        }
        let row = view.first_row + slot;
        let house = super::house_for_diplomacy_row(row, player_index);
        let Some(label) = super::house_control_text(rt, house) else {
            continue;
        };
        out.push((Cell::Control { house, label }, below(name)));
    }
    if let Some(name) = free {
        out.push((Cell::Add { ally: false }, name));
        out.push((Cell::Add { ally: true }, below(name)));
    }
    out
}

/// [`cells`] with each cell's text, for the hooks.
pub(crate) fn cells_text(
    rt: &crate::sim::runtime::SimRuntime,
    layout: &DiplomacyLayout,
    view: &DiplomacyView,
) -> Vec<(String, RectPx)> {
    cells(rt, layout, view)
        .into_iter()
        .map(|(cell, rect)| (text(&cell), rect))
        .collect()
}

/// The text a cell shows.
pub(crate) fn text(cell: &Cell) -> String {
    match cell {
        Cell::Control { label, .. } => format!("  {label}"),
        Cell::Add { ally: false } => "+ Add bot House (enemy)".to_owned(),
        Cell::Add { ally: true } => "+ Add bot House (ally)".to_owned(),
    }
}

/// A click at (x, y) on the page; `true` when it was one of the cells.
pub(crate) fn click(state: &mut AppState, x: i32, y: i32) -> bool {
    let rules = crate::app::warpzone::rules(state);
    let Some(layout) = crate::app::input::diplomacy::layout(
        &state.platform,
        &state.renderer,
        state.frontend.chrome.screen(),
        &state.match_state.sim_runtime,
        &state.match_state.match_presentation,
        &state.match_state.menus,
        rules,
        &state.settings,
    ) else {
        return false;
    };
    let view = crate::app::input::diplomacy::view(
        &state.match_state.session,
        &state.match_state.sim_runtime,
        &state.match_state.messages,
        &state.match_state.match_presentation,
        &state.match_state.menus,
        &state.maps,
        rules,
        &state.strings,
        None,
        None,
    );
    let Some(rt) = state.match_state.sim_runtime.runtime() else {
        return false;
    };
    let Some((cell, _)) = cells(rt, &layout, &view)
        .into_iter()
        .find(|(_, rect)| rect.contains(x, y))
    else {
        return false;
    };
    match cell {
        Cell::Control { house, .. } => {
            let Some(rt) = state.match_state.sim_runtime.runtime() else {
                return true;
            };
            let sim = &rt.simulation;
            let Some(&id) = sim.houses().order().get(house) else {
                return true;
            };
            // A change sent but not run yet (a paused match runs it on
            // resume) counts as the current control, so clicks step on.
            let sim_control = sim.house_control(id);
            let current = REQUESTED
                .with(|r| {
                    r.borrow()
                        .iter()
                        .find(|(h, before, _)| *h == house && *before == sim_control)
                        .map(|(_, _, wanted)| Some(*wanted))
                })
                .unwrap_or(sim_control);
            let options = cycle(super::my_sender());
            let at = options
                .iter()
                .position(|(c, _)| Some(*c) == current)
                .unwrap_or(options.len() - 1);
            let (control, sender) = options[(at + 1) % options.len()];
            REQUESTED.with(|r| {
                let mut r = r.borrow_mut();
                r.retain(|(h, _, _)| *h != house);
                r.push((house, sim_control, control));
            });
            super::set_house_control(state, house, control, sender);
        }
        Cell::Add { ally } => {
            let ally = if ally {
                state
                    .match_state
                    .sim_runtime
                    .runtime()
                    .and_then(|rt| {
                        let sim = &rt.simulation;
                        sim.session()
                            .current_house()
                            .and_then(|id| sim.houses().index_of(id))
                    })
                    .map_or(-1, |i| i as i8)
            } else {
                -1
            };
            let kind = crate::sim::bot::kind_by_name("marshal");
            if let Some(kind) = kind {
                super::add_house(state, ally, HouseControl::Bot(kind));
            }
        }
    }
    true
}
