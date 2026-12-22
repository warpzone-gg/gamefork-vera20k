//! *(Warpzone fork)* What the engine's lower client layers ask of
//! the Warpzone integration (`app::warpzone`, in the root crate), reached
//! through function pointers the root sets once at start (`install`), as
//! `util::display_insets` and the Android bridge reach their shells.
//!
//! Every hook has a default that means "no Warpzone": a build or test that
//! never installs them behaves as upstream VERA20k.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::sim::runtime::SimRuntime;
use crate::skirmish_launch::SkirmishLaunchOptions;
use crate::ui::shell::diplomacy::{DiplomacyLayout, DiplomacyView};
use crate::ui::main_menu_dialogs::options::ZoomGeometry;
use crate::ui::shell::geom::RectPx;
use crate::ui::skirmish_shell::{SkirmishCheckboxId, SkirmishShellLayout, SkirmishShellState};

/// The hooks; each field is one question or notice.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Seat 1's account name, for the Skirmish page's player name.
    pub player_name: fn() -> Option<String>,
    /// A profile file was written: mirror the machine's own options.
    pub mirror_machine_options: fn(&Path, &[u8]),
    /// A settings file changed: push it to the account's cloud sync.
    pub sync_push: fn(&'static str, &str),
    /// The Warpzone mod the launcher asked for: its name and folder.
    pub game_mod_dir: fn() -> Option<(String, PathBuf)>,
    /// A split-screen child's seat, which never confines the pointer.
    pub child_seat: fn() -> Option<(u32, u32)>,
    /// The match may not advance (standby, warp menu, online hold); the
    /// argument is the live simulation's binary frame.
    pub sim_held: fn(Option<u32>) -> bool,
    /// A chat line `from` with `text`: true when it was the launcher-lobby
    /// host's room line, which nobody sees. `names` are the lobby's humans in
    /// seat order and `me` this machine's source index.
    pub room_line: fn(&str, &str, Vec<String>, Option<usize>) -> bool,
    /// The Diplomacy page's House control cells: their text and rect.
    pub diplomacy_cells: fn(&SimRuntime, &DiplomacyLayout, &DiplomacyView) -> Vec<(String, RectPx)>,
    /// The House a spectator watches through.
    pub viewed_house: fn() -> Option<String>,
    /// Spectating: `Some(None)` the whole map, `Some(Some(house))` one view.
    pub spectating_view: fn() -> Option<Option<String>>,
    /// A spectator gives no orders.
    pub blocks_orders: fn() -> bool,
    /// The bots' plan markers to draw: `Some(None)` all, `Some(Some(h))` one.
    pub bot_markers: fn() -> Option<Option<String>>,
    /// Upgrade symbols under units are on.
    pub show_upgrades: fn() -> bool,
    /// This process follows a match as a spectator.
    pub watching: fn() -> bool,
    /// Where the message list may start below the warp panels.
    pub panels_message_top: fn(u32, Option<ZoomGeometry>) -> i32,
    /// A resumed match's world is the shared save's.
    pub resuming_from_save: fn() -> bool,
    /// A launcher lobby file was converted to a CnCNet spawn.
    pub remember_lobby: fn(&str, &str),
    /// The setup rule rows on the Skirmish page: `(row index, rect)`.
    pub skirmish_row_rects: fn(&SkirmishShellLayout) -> Vec<(usize, RectPx)>,
    /// A setup rule row's label.
    pub skirmish_row_label: fn(&SkirmishShellState, usize) -> String,
    /// What a level checkbox's label gets appended.
    pub skirmish_checkbox_suffix: fn(&SkirmishShellState, SkirmishCheckboxId) -> String,
    /// The setup's rules into a launch's options.
    pub skirmish_apply: fn(&mut SkirmishLaunchOptions),
    /// The setup's Fire Only in Sight, which Skirmish's Game Options box
    /// shows and sets.
    pub fire_in_sight: fn() -> bool,
    pub set_fire_in_sight: fn(bool),
}

const NONE: Hooks = Hooks {
    player_name: || None,
    mirror_machine_options: |_, _| {},
    sync_push: |_, _| {},
    game_mod_dir: || None,
    child_seat: || None,
    sim_held: |_| false,
    room_line: |_, _, _, _| false,
    diplomacy_cells: |_, _, _| Vec::new(),
    viewed_house: || None,
    spectating_view: || None,
    blocks_orders: || false,
    bot_markers: || None,
    show_upgrades: || true,
    watching: || false,
    panels_message_top: |_, _| 0,
    resuming_from_save: || false,
    remember_lobby: |_, _| {},
    skirmish_row_rects: |_| Vec::new(),
    skirmish_row_label: |_, _| String::new(),
    skirmish_checkbox_suffix: |_, _| String::new(),
    skirmish_apply: |_| {},
    fire_in_sight: || false,
    set_fire_in_sight: |_| {},
};

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Install the hooks, once, before the first frame.
pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

fn hooks() -> &'static Hooks {
    HOOKS.get().unwrap_or(&NONE)
}

pub fn player_name() -> Option<String> {
    (hooks().player_name)()
}
pub fn mirror_machine_options(directory: &Path, bytes: &[u8]) {
    (hooks().mirror_machine_options)(directory, bytes)
}
pub fn sync_push(key: &'static str, text: &str) {
    (hooks().sync_push)(key, text)
}
pub fn game_mod_dir() -> Option<(String, PathBuf)> {
    (hooks().game_mod_dir)()
}
pub fn child_seat() -> Option<(u32, u32)> {
    (hooks().child_seat)()
}
pub fn sim_held(frame: Option<u32>) -> bool {
    (hooks().sim_held)(frame)
}
pub fn room_line(from: &str, text: &str, names: Vec<String>, me: Option<usize>) -> bool {
    (hooks().room_line)(from, text, names, me)
}
pub fn diplomacy_cells(
    runtime: &SimRuntime,
    layout: &DiplomacyLayout,
    view: &DiplomacyView,
) -> Vec<(String, RectPx)> {
    (hooks().diplomacy_cells)(runtime, layout, view)
}
pub fn viewed_house() -> Option<String> {
    (hooks().viewed_house)()
}
pub fn spectating_view() -> Option<Option<String>> {
    (hooks().spectating_view)()
}
pub fn blocks_orders() -> bool {
    (hooks().blocks_orders)()
}
pub fn bot_markers() -> Option<Option<String>> {
    (hooks().bot_markers)()
}
pub fn show_upgrades() -> bool {
    (hooks().show_upgrades)()
}
pub fn watching() -> bool {
    (hooks().watching)()
}
pub fn panels_message_top(tactical_y: u32, zoom: Option<ZoomGeometry>) -> i32 {
    (hooks().panels_message_top)(tactical_y, zoom)
}
pub fn resuming_from_save() -> bool {
    (hooks().resuming_from_save)()
}
pub fn remember_lobby(lobby: &str, launch_text: &str) {
    (hooks().remember_lobby)(lobby, launch_text)
}
pub fn skirmish_row_rects(layout: &SkirmishShellLayout) -> Vec<(usize, RectPx)> {
    (hooks().skirmish_row_rects)(layout)
}
pub fn skirmish_row_label(shell: &SkirmishShellState, row: usize) -> String {
    (hooks().skirmish_row_label)(shell, row)
}
pub fn skirmish_checkbox_suffix(shell: &SkirmishShellState, id: SkirmishCheckboxId) -> String {
    (hooks().skirmish_checkbox_suffix)(shell, id)
}
pub fn skirmish_apply(options: &mut SkirmishLaunchOptions) {
    (hooks().skirmish_apply)(options)
}
pub fn fire_in_sight() -> bool {
    (hooks().fire_in_sight)()
}
pub fn set_fire_in_sight(on: bool) {
    (hooks().set_fire_in_sight)(on)
}
