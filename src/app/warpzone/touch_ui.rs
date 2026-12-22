//! *(Warpzone fork)* Android's touch controls for the original
//! sidebar (Jan, 2026-12-01 and 2026-12-05), beside the two-finger pan and
//! pinch:
//!
//! - One finger dragged up or down over the build strip scrolls it, a row
//!   for each cameo height the finger travels (the wheel's SidebarUp and
//!   SidebarDown, `SidebarClass::Scroll @ 0x006A6A00`).
//! - Swiped left from a cameo it opens that cameo's quantity menu: build 1,
//!   5 or 10, endlessly, hold or cancel (`input::cameo_menu`). A tap on a row
//!   chooses it; a tap anywhere else closes the menu. Swiped left from a
//!   finished building it takes the building out onto the map instead.
//! - Placing a building: a finger on the battlefield carries the building's
//!   outline with it, and lifting it there places the building; lifted over
//!   the sidebar it puts the building back (the right click's cancel).
//! - A finger on the radar always moves the view there, also with units
//!   selected, and drags it along; it never gives an order.
//! - Team buttons down the battlefield's left edge, one for each team that
//!   has units, showing the cameo of its most frequent type, and a "+" while
//!   units are selected: a tap recalls the team (a second tap centres it, as
//!   the key does twice), holding one half a second puts the selection in
//!   that team, and "+" makes the selection the first empty team (the
//!   TeamSelect and TeamCreate keys). The "+" has its place below the teams
//!   whether it shows or not, so selecting does not move them
//!   (2026-12-20). A team's frame blinks yellow while its units fire and red
//!   while they take damage: a thick ring over the picture, with a tint,
//!   that blinks only in brightness and stays inside the button
//!   (2026-12-21).
//!
//! A tap or a long press on a cameo stays the mouse's left or right click.
//! A second finger makes any finger taken here part of the pan and pinch.
//! The touch HUD (`[VERA] TouchHud=`) has its own (`TouchHud.kt`), so none
//! of this runs while it is on, and none of it runs off Android.

use std::cell::RefCell;

use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, Touch, TouchPhase, WindowEvent};

use crate::app::input::cameo_menu::{self, ACTIONS, CameoMenuAction};
use crate::app::state::AppState;
use crate::app::warpzone::panel_overlay::{OverlayPanel, PanelImage, PanelQuad, PanelText};
use crate::app::warpzone::text::t;
use crate::render::snapshot::SnapshotObject;
use crate::ui::game_screen::GameScreen;
use crate::util::time::{Duration, Instant};

/// The touch mapper's long press (`input::touch`): a cameo held this long
/// right-clicks.
const LONG_PRESS: Duration = Duration::from_millis(400);
/// A team button held this long takes the selection.
const ASSIGN_PRESS: Duration = Duration::from_millis(500);
/// Finger travel, in logical pixels, that makes a touch a drag or a swipe
/// (the touch mapper's threshold).
const DRAG_LOGICAL_PX: f64 = 15.0;
/// A team button's frame blinks this long after its units last fired or
/// took damage.
const PULSE: Duration = Duration::from_millis(1200);
/// One on or off phase of that blink.
const BLINK_PHASE: Duration = Duration::from_millis(200);

/// What a finger the touch controls took is doing.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// On a cameo of the build strip; `type_id` is `None` on a superweapon.
    Strip {
        type_id: Option<String>,
        /// A finished building, which a swipe takes onto the map.
        ready_building: bool,
        scrolling: bool,
        /// Finger travel not yet turned into rows, in window pixels.
        travel: f64,
        row: f64,
    },
    /// On a team button.
    Team(TeamButton),
    /// On a row of the open menu, or beside it (`None`: closes it).
    Menu(Option<CameoMenuAction>),
    /// On the radar: the view follows the finger.
    Radar,
    /// Carrying the building being placed.
    Place,
    /// Swiped: the rest of the touch does nothing.
    Spent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TeamButton {
    Team(usize),
    New,
}

#[derive(Clone, Debug)]
struct Finger {
    id: u64,
    kind: Kind,
    origin: PhysicalPosition<f64>,
    last: PhysicalPosition<f64>,
    started: Instant,
}

/// The open quantity menu.
#[derive(Clone, Debug)]
struct Menu {
    type_id: String,
    category: crate::sim::production::ProductionCategory,
    /// The cameo, in window pixels `x, y, w, h`.
    cameo: [f32; 4],
}

#[derive(Default)]
struct TouchUi {
    menu: Option<Menu>,
    finger: Option<Finger>,
    /// Fingers passed on to the touch mapper, which plays them.
    passed: Vec<u64>,
    /// Where the team buttons and the menu's rows were drawn last frame, in
    /// window pixels.
    teams: Vec<(TeamButton, [f32; 4])>,
    rows: Vec<(CameoMenuAction, [f32; 4])>,
    pulse: TeamPulse,
}

/// What the teams' units did lately, read from frame to frame.
#[derive(Default)]
struct TeamPulse {
    /// Each member's last shot frame and health when last read, by team.
    seen: [std::collections::BTreeMap<u64, (i64, i32)>; 10],
    /// When a member of the team last fired or lost health.
    fired: [Option<Instant>; 10],
    hurt: [Option<Instant>; 10],
}

impl TeamPulse {
    /// The frame colour team `n` blinks in at `now`, if it does: red while
    /// hurt (it outranks firing), yellow while firing; bright every other
    /// phase, dimmed in between, so the ring stays while it blinks.
    fn blink(&self, n: usize, now: Instant) -> Option<([f32; 4], bool)> {
        let age = |at: Option<Instant>| {
            at.map(|at| now.saturating_duration_since(at))
                .filter(|age| *age < PULSE)
        };
        let (rgb, age) = if let Some(age) = age(self.hurt[n]) {
            ([1.0, 0.15, 0.1], age)
        } else if let Some(age) = age(self.fired[n]) {
            ([1.0, 0.85, 0.1], age)
        } else {
            return None;
        };
        let bright = (age.as_millis() / BLINK_PHASE.as_millis()) % 2 == 0;
        let [r, g, b] = rgb;
        Some(([r, g, b, if bright { 1.0 } else { 0.5 }], bright))
    }
}

thread_local! {
    static UI: RefCell<TouchUi> = RefCell::default();
}

fn ui<T>(f: impl FnOnce(&mut TouchUi) -> T) -> T {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

/// Whether the touch controls play: a match of the original sidebar with no
/// menu over it.
fn playing(state: &AppState) -> bool {
    // Android only (Jan, 2026-12-05).
    if !cfg!(target_os = "android") {
        return false;
    }
    #[cfg(target_os = "android")]
    if crate::app::mobile_hud::active() {
        return false;
    }
    *state.frontend.chrome.screen() == GameScreen::InGame
        && state.match_state.sim_runtime.runtime().is_some()
        && !state.match_state.menus.is_open()
        && !super::menu_open()
        && !state.match_state.match_diagnostics.is_replay_playback()
}

/// A touch, before the touch mapper: `Some` takes it, with the mouse events
/// it means (a click on a cameo), `None` leaves it to the mapper.
pub(crate) fn touch(state: &mut AppState, touch: &Touch) -> Option<Vec<WindowEvent>> {
    let ended = matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled);
    let owned = ui(|ui| ui.finger.as_ref().is_some_and(|f| f.id == touch.id));
    if !owned {
        if touch.phase == TouchPhase::Started {
            let first = ui(|ui| ui.passed.is_empty() && ui.finger.is_none());
            if first
                && playing(state)
                && let Some(kind) = take(state, touch.location)
            {
                let events = landed(state, &kind, touch);
                ui(|ui| {
                    ui.finger = Some(Finger {
                        id: touch.id,
                        kind,
                        origin: touch.location,
                        last: touch.location,
                        started: Instant::now(),
                    })
                });
                return Some(events);
            }
            hand_over(state, touch);
            ui(|ui| ui.passed.push(touch.id));
        } else if ended {
            ui(|ui| ui.passed.retain(|id| *id != touch.id));
        }
        return None;
    }
    if touch.phase == TouchPhase::Moved {
        return Some(moved(state, touch));
    }
    if !ended {
        return Some(Vec::new());
    }
    let Some(finger) = ui(|ui| ui.finger.take()) else {
        return Some(Vec::new());
    };
    if touch.phase == TouchPhase::Cancelled || !playing(state) {
        return Some(Vec::new());
    }
    Some(lifted(state, finger, touch))
}

/// *(Warpzone fork, 2026-12-09)* The command bar's buttons
/// take a finger that lands or moves up to five logical pixels above the bar,
/// as if it had landed on the bar: the touch comes back moved onto the bar's
/// top row. Sideways the slots already meet halfway between the symbols,
/// and the bar sits on the screen's bottom edge.
pub(crate) fn snap_to_command_bar(state: &AppState, touch: &Touch) -> Touch {
    if !matches!(touch.phase, TouchPhase::Started | TouchPhase::Moved) || !playing(state) {
        return *touch;
    }
    let screen = state.frontend.chrome.screen();
    let places = crate::app::input::chrome_input::command_bar_places(
        &state.platform,
        &state.renderer,
        screen,
        state.match_state.presentation_view(),
        super::rules(state),
        &state.settings,
    );
    let zoom = state.renderer.tactical_zoom(screen);
    let to_window = |x: f32, y: f32| zoom.map_or((x, y), |zoom| zoom.source_to_window(x, y));
    let (mut left, mut top, mut right) = (f32::MAX, f32::MAX, f32::MIN);
    for rect in places
        .rects
        .iter()
        .take(crate::ui::sidebar::command_bar::COMMAND_NAMES.len())
        .flatten()
    {
        let (x0, y0) = to_window(rect.x as f32, rect.y as f32);
        let (x1, _) = to_window((rect.x + rect.w) as f32, (rect.y + rect.h) as f32);
        left = left.min(x0);
        top = top.min(y0);
        right = right.max(x1);
    }
    if top == f32::MAX {
        return *touch;
    }
    let reach = 5.0 * state.platform.window.scale_factor() as f32;
    let (x, y) = (touch.location.x as f32, touch.location.y as f32);
    if x >= left && x < right && y >= top - reach && y < top {
        return Touch {
            location: PhysicalPosition::new(touch.location.x, f64::from(top) + 1.0),
            ..*touch
        };
    }
    *touch
}

/// A second finger while one is taken here: the two pan and pinch, so the
/// touch mapper gets the first where it is now, and its gesture ends.
fn hand_over(state: &mut AppState, second: &Touch) {
    let Some(finger) = ui(|ui| ui.finger.take()) else {
        return;
    };
    ui(|ui| ui.passed.push(finger.id));
    let first = Touch {
        device_id: second.device_id,
        phase: TouchPhase::Started,
        location: finger.last,
        force: None,
        id: finger.id,
    };
    let scale = state.platform.window.scale_factor() * crate::util::display_insets::render_scale();
    let in_game = *state.frontend.chrome.screen() == GameScreen::InGame;
    let _ = state
        .match_state
        .input
        .touch_mapper_mut()
        .translate(&first, Instant::now(), in_game, scale);
}

/// What a finger that was just taken does as it lands.
fn landed(state: &mut AppState, kind: &Kind, touch: &Touch) -> Vec<WindowEvent> {
    match kind {
        Kind::Radar => {
            centre_on_radar(state, touch.location);
            Vec::new()
        }
        Kind::Place => vec![cursor_at(touch.device_id, touch.location)],
        _ => Vec::new(),
    }
}

/// What a finger landing at `at` takes, if anything.
fn take(state: &mut AppState, at: PhysicalPosition<f64>) -> Option<Kind> {
    let point = [at.x as f32, at.y as f32];
    if ui(|ui| ui.menu.is_some()) {
        let row = ui(|ui| {
            ui.rows
                .iter()
                .find(|(_, rect)| inside(*rect, point))
                .map(|(action, _)| *action)
        });
        return Some(Kind::Menu(row));
    }
    if let Some(button) = ui(|ui| {
        ui.teams
            .iter()
            .find(|(_, rect)| inside(*rect, point))
            .map(|(button, _)| *button)
    }) {
        return Some(Kind::Team(button));
    }
    if over_radar(state, at) {
        return Some(Kind::Radar);
    }
    let Some((item, rect)) = cameo_at(state, point) else {
        return (placing(state) && inside(battlefield_rect(state), point)).then_some(Kind::Place);
    };
    let ready_building = !item.is_superweapon
        && item.is_ready
        && matches!(
            item.queue_category,
            crate::sim::production::ProductionCategory::Building
                | crate::sim::production::ProductionCategory::Defense
        );
    Some(Kind::Strip {
        type_id: (!item.is_superweapon).then_some(item.type_id),
        ready_building,
        scrolling: false,
        travel: 0.0,
        row: f64::from(rect[3].max(8.0)),
    })
}

fn moved(state: &mut AppState, touch: &Touch) -> Vec<WindowEvent> {
    let threshold = drag_threshold(state);
    let Some(mut finger) = ui(|ui| ui.finger.clone()) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    let from_origin = (
        touch.location.x - finger.origin.x,
        touch.location.y - finger.origin.y,
    );
    let step = touch.location.y - finger.last.y;
    finger.last = touch.location;
    match finger.kind {
        Kind::Radar => centre_on_radar(state, touch.location),
        Kind::Place => events.push(cursor_at(touch.device_id, touch.location)),
        _ => {}
    }
    if let Kind::Strip {
        type_id,
        ready_building,
        scrolling,
        travel,
        row: _,
    } = &mut finger.kind
    {
        if !*scrolling {
            let left = -from_origin.0;
            if left > threshold && left > from_origin.1.abs() && *ready_building {
                // The cameo's click arms the placement; the finger carries
                // the building from here.
                events.extend(click_at(touch.device_id, finger.origin, MouseButton::Left));
                events.push(cursor_at(touch.device_id, touch.location));
                finger.kind = Kind::Place;
            } else if left > threshold && left > from_origin.1.abs() {
                if let Some(type_id) = type_id.clone() {
                    open_menu(state, &type_id, finger.origin);
                }
                finger.kind = Kind::Spent;
            } else if from_origin.1.abs() > threshold {
                *scrolling = true;
                *travel = from_origin.1;
            }
        } else {
            *travel += step;
        }
        if let Kind::Strip {
            scrolling: true,
            travel,
            row,
            ..
        } = &mut finger.kind
        {
            // The finger moves the cameos with it: up shows the rows below.
            while travel.abs() >= *row {
                let down = *travel < 0.0;
                *travel -= row.copysign(*travel);
                scroll_strip(state, down);
            }
        }
    }
    ui(|ui| ui.finger = Some(finger));
    events
}

fn lifted(state: &mut AppState, finger: Finger, touch: &Touch) -> Vec<WindowEvent> {
    let held = finger.started.elapsed();
    match finger.kind {
        Kind::Strip {
            scrolling: false, ..
        } => {
            let still = distance(touch.location, finger.origin) <= drag_threshold(state);
            let button = if held >= LONG_PRESS && still {
                MouseButton::Right
            } else {
                MouseButton::Left
            };
            click_at(touch.device_id, finger.origin, button).to_vec()
        }
        Kind::Place => {
            let point = [touch.location.x as f32, touch.location.y as f32];
            // The swipe's click may not have armed the placement (power
            // lost, the building gone): then the lift gives no order.
            if !placing(state) {
                Vec::new()
            } else if inside(battlefield_rect(state), point) {
                click_at(touch.device_id, touch.location, MouseButton::Left).to_vec()
            } else {
                // Put back over the sidebar.
                state.match_state.input.cancel_building_placement();
                Vec::new()
            }
        }
        Kind::Menu(row) => {
            // A finger slid off its row chooses nothing; the menu stays.
            let slop = drag_threshold(state) as f32;
            let at = [touch.location.x as f32, touch.location.y as f32];
            if let Some(action) = row
                && !ui(|ui| {
                    ui.rows
                        .iter()
                        .any(|(a, rect)| *a == action && inside(grown(*rect, slop), at))
                })
            {
                return Vec::new();
            }
            let menu = ui(|ui| ui.menu.take());
            if let (Some(action), Some(menu)) = (row, menu)
                && cameo_menu::offers(menu.category, action)
            {
                cameo_menu::apply(state, &menu.type_id, action);
            }
            Vec::new()
        }
        Kind::Team(button) => {
            // A finger slid off the button does nothing.
            let slop = drag_threshold(state) as f32;
            let at = [touch.location.x as f32, touch.location.y as f32];
            if !ui(|ui| {
                ui.teams
                    .iter()
                    .any(|(b, rect)| *b == button && inside(grown(*rect, slop), at))
            }) {
                return Vec::new();
            }
            let assign = held >= ASSIGN_PRESS;
            let command = match button {
                TeamButton::Team(n) if assign => {
                    crate::app::input::hotkeys::HotkeyCommand::TeamCreate(n)
                }
                TeamButton::Team(n) => crate::app::input::hotkeys::HotkeyCommand::TeamSelect(n),
                TeamButton::New => match first_empty_team(state) {
                    Some(n) => crate::app::input::hotkeys::HotkeyCommand::TeamCreate(n),
                    None => return Vec::new(),
                },
            };
            crate::app::in_game_dispatch::hotkeys::dispatch_hud_hotkey(state, command);
            Vec::new()
        }
        Kind::Strip { .. } | Kind::Radar | Kind::Spent => Vec::new(),
    }
}

fn open_menu(state: &AppState, type_id: &str, at: PhysicalPosition<f64>) {
    let Some(category) = cameo_menu::category(state, type_id) else {
        return;
    };
    let Some((_, cameo)) = cameo_at(state, [at.x as f32, at.y as f32]) else {
        return;
    };
    ui(|ui| {
        ui.menu = Some(Menu {
            type_id: type_id.to_string(),
            category,
            cameo,
        })
    });
}

fn cursor_at(device_id: winit::event::DeviceId, position: PhysicalPosition<f64>) -> WindowEvent {
    WindowEvent::CursorMoved {
        device_id,
        position,
    }
}

/// The mouse's click of `button` at `position`.
fn click_at(
    device_id: winit::event::DeviceId,
    position: PhysicalPosition<f64>,
    button: MouseButton,
) -> [WindowEvent; 3] {
    [
        cursor_at(device_id, position),
        WindowEvent::MouseInput {
            device_id,
            state: ElementState::Pressed,
            button,
        },
        WindowEvent::MouseInput {
            device_id,
            state: ElementState::Released,
            button,
        },
    ]
}

/// Whether a building waits to be placed.
fn placing(state: &AppState) -> bool {
    state
        .match_state
        .input
        .targeting_mode()
        .and_then(crate::app::types::TargetingMode::as_building_placement)
        .is_some()
}

/// Moves the cursor to window point `at`.
fn cursor_to(state: &mut AppState, at: PhysicalPosition<f64>) {
    crate::app::state::set_cursor_from_window(
        &state.platform,
        &state.renderer,
        state.frontend.chrome.screen(),
        &mut state.match_state.input,
        at.x as f32,
        at.y as f32,
    );
}

/// Whether window point `at` is on the radar's picture while it is online.
fn over_radar(state: &mut AppState, at: PhysicalPosition<f64>) -> bool {
    let saved = state.match_state.input.saved_cursor();
    cursor_to(state, at);
    let rules = crate::app::shell_rules::active_rules(
        crate::app::shell_rules::RulesSource::of(
            state.frontend.chrome.shell_route(),
            state.frontend.chrome.screen(),
        ),
        &state.shell_rules,
        state.match_state.sim_runtime.rules(),
    );
    let over = crate::app::presentation::sidebar_render::is_cursor_over_minimap(
        &state.platform,
        &state.renderer,
        state.frontend.chrome.screen(),
        &state.match_state.sim_runtime,
        &state.match_state.input,
        &state.match_state.match_presentation,
        rules,
        &state.settings,
    );
    if !over {
        state.match_state.input.restore_cursor(saved);
    }
    over
}

/// The view centres on the radar point under window point `at`, whatever
/// the selection could do there (the radar's right press).
fn centre_on_radar(state: &mut AppState, at: PhysicalPosition<f64>) {
    cursor_to(state, at);
    let rules_source = crate::app::shell_rules::RulesSource::of(
        state.frontend.chrome.shell_route(),
        state.frontend.chrome.screen(),
    );
    state.match_state.centre_view_from_minimap_cursor(
        &state.platform,
        &mut state.renderer,
        &state.frontend,
        rules_source,
        &state.shell_rules,
        &state.settings,
    );
}

/// SidebarUp / SidebarDown on the shown strip, a row.
fn scroll_strip(state: &mut AppState, down: bool) {
    let sidebar = state.match_state.match_presentation.sidebar_mut();
    let Some(rows) = sidebar
        .projection()
        .view()
        .map(|view| view.layout.side2_tile_count)
    else {
        return;
    };
    let tab = sidebar.active_tab();
    sidebar
        .projection_mut()
        .model
        .queue_scroll(tab, down, rows, 1);
}

/// The build cameo under window point `point`, with its rect in window
/// pixels.
fn cameo_at(
    state: &AppState,
    point: [f32; 2],
) -> Option<(crate::ui::sidebar::SidebarItem, [f32; 4])> {
    let screen = state.frontend.chrome.screen();
    let zoom = state.renderer.tactical_zoom(screen);
    let (x, y) = zoom.map_or((point[0], point[1]), |zoom| {
        zoom.window_to_source(point[0], point[1])
    });
    let frame = crate::app::presentation::sidebar_surface::sidebar_frame(
        &state.platform,
        &state.settings,
        &state.renderer,
        screen,
        &state.match_state.match_presentation.sidebar_layout_spec(),
    );
    let (lx, ly) = frame.point_to_layout(x, y);
    let view = state
        .match_state
        .match_presentation
        .sidebar()
        .projection()
        .view()?;
    if view.observer.is_some() {
        return None;
    }
    let item = view.items.iter().find(|item| item.rect.contains(lx, ly))?;
    let rect = frame.rect_to_frame(item.rect);
    let to_window = |x: f32, y: f32| zoom.map_or((x, y), |zoom| zoom.source_to_window(x, y));
    let (x0, y0) = to_window(rect.x, rect.y);
    let (x1, y1) = to_window(rect.x + rect.w, rect.y + rect.h);
    Some((item.clone(), [x0, y0, x1 - x0, y1 - y0]))
}

/// The local player's team sizes, 0 to 9. Read from the presentation frame:
/// while a tick is lent to the simulation thread, the runtime drawing sees
/// is a world copy without its objects, so its own groups read empty.
fn team_sizes(state: &AppState) -> [usize; 10] {
    let mut sizes = [0; 10];
    if let Some(frame) = state
        .match_state
        .match_presentation
        .frame(&state.match_state.sim_runtime)
    {
        for (size, team) in sizes.iter_mut().zip(frame.control_groups()) {
            *size = team.len();
        }
    }
    sizes
}

/// Each team's most frequent live type, 0 to 9; a tie goes to the dearer
/// type, then the first name.
fn team_faces(state: &AppState) -> [Option<String>; 10] {
    let mut faces: [Option<String>; 10] = Default::default();
    let (Some(runtime), Some(frame)) = (
        state.match_state.sim_runtime.runtime(),
        state
            .match_state
            .match_presentation
            .frame(&state.match_state.sim_runtime),
    ) else {
        return faces;
    };
    let interner = runtime.simulation.interner();
    let rules = &runtime.resources.rules;
    for (face, team) in faces.iter_mut().zip(frame.control_groups()) {
        let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
        for &id in team {
            if let Some(record) = frame.object(id)
                && record.is_object_alive()
            {
                *counts
                    .entry(interner.resolve(record.type_ref()))
                    .or_default() += 1;
            }
        }
        *face = counts
            .into_iter()
            .max_by(|a, b| {
                let cost = |name: &str| rules.object(name).map_or(0, |t| t.cost);
                a.1.cmp(&b.1)
                    .then(cost(a.0).cmp(&cost(b.0)))
                    .then(b.0.cmp(a.0))
            })
            .map(|(name, _)| name.to_string());
    }
    faces
}

/// Read what the teams' units did since the last frame: a member whose last
/// shot is newer fired, one with less health than before, or one that left
/// its team dead (still in the frame), was hit. Read from the presentation frame, as the team
/// sizes are; nothing changes while there is none.
fn watch_teams(state: &AppState, now: Instant) {
    let Some(frame) = state
        .match_state
        .match_presentation
        .frame(&state.match_state.sim_runtime)
    else {
        return;
    };
    ui(|ui| {
        let pulse = &mut ui.pulse;
        for (n, team) in frame.control_groups().iter().enumerate() {
            let mut seen = std::collections::BTreeMap::new();
            for &id in team {
                let Some(record) = frame.object(id) else {
                    continue;
                };
                let (health, shot) = record.health_and_last_shot();
                let health = if record.is_object_alive() { health } else { 0 };
                seen.insert(id, (shot, health));
            }
            for (id, &(fired, health)) in &seen {
                if let Some(&(was_fired, was_health)) = pulse.seen[n].get(id) {
                    if fired > was_fired {
                        pulse.fired[n] = Some(now);
                    }
                    if health < was_health {
                        pulse.hurt[n] = Some(now);
                    }
                }
            }
            // Only a member the frame still holds, dead: one that left it
            // (an MCV deployed, an engineer went into a building) was not hit.
            let died = pulse.seen[n].keys().any(|id| {
                !seen.contains_key(id)
                    && frame
                        .object(*id)
                        .is_some_and(|record| !record.is_object_alive())
            });
            if died {
                pulse.hurt[n] = Some(now);
            }
            pulse.seen[n] = seen;
        }
    });
}

/// The first team, 1 to 9 then 0, without units.
fn first_empty_team(state: &AppState) -> Option<usize> {
    let sizes = team_sizes(state);
    (1..=9).chain([0]).find(|&n| sizes[n] == 0)
}

fn drag_threshold(state: &AppState) -> f64 {
    DRAG_LOGICAL_PX
        * (state.platform.window.scale_factor() * crate::util::display_insets::render_scale())
            .max(1.0)
}

/// `rect` (`x, y, w, h`) grown by `by` on every side.
fn grown(rect: [f32; 4], by: f32) -> [f32; 4] {
    [
        rect[0] - by,
        rect[1] - by,
        rect[2] + 2.0 * by,
        rect[3] + 2.0 * by,
    ]
}

fn inside(rect: [f32; 4], point: [f32; 2]) -> bool {
    point[0] >= rect[0]
        && point[0] < rect[0] + rect[2]
        && point[1] >= rect[1]
        && point[1] < rect[1] + rect[3]
}

fn distance(a: PhysicalPosition<f64>, b: PhysicalPosition<f64>) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The menu and the team buttons over the match, `width` x `height` window
/// pixels; also where taps find them next.
pub(crate) fn panels(state: &AppState, width: f32, height: f32) -> Vec<OverlayPanel> {
    if !playing(state) {
        ui(|ui| {
            ui.menu = None;
            ui.teams.clear();
            ui.rows.clear();
            ui.pulse = TeamPulse::default();
        });
        return Vec::new();
    }
    // One unit is a pixel of a 480 pixel high picture, the Android surface.
    let unit = (height / 480.0).max(1.0);
    let scale = unit.round().max(1.0);
    let font = &state.renderer.bit_font;
    let line = font.cell_height() * scale;
    let mut panels = Vec::new();
    let held = ui(|ui| {
        ui.finger.as_ref().and_then(|finger| match finger.kind {
            Kind::Team(button) => Some((button, finger.started.elapsed())),
            _ => None,
        })
    });

    // Team buttons.
    let observer = state
        .match_state
        .match_presentation
        .sidebar()
        .projection()
        .view()
        .is_none_or(|view| view.observer.is_some());
    let mut teams = Vec::new();
    if !observer {
        let sizes = team_sizes(state);
        let faces = team_faces(state);
        let atlas = state
            .match_state
            .match_presentation
            .atlases()
            .sidebar_cameo_atlas();
        // The input's own ledger: the selection read from the world goes
        // empty with the objects while a tick is lent.
        let selected = !state.match_state.input.selection_order().is_empty();
        let now = Instant::now();
        watch_teams(state, now);
        let mut buttons: Vec<TeamButton> = (1..=9)
            .chain([0])
            .filter(|&n| sizes[n] > 0)
            .map(TeamButton::Team)
            .collect();
        // The "+" keeps its place below the teams while nothing is selected,
        // so the column does not move when a selection comes or goes.
        let new_slot = first_empty_team(state).is_some();
        // A cameo's shape (60 x 48).
        let size = (40.0 * unit).round();
        let wide = (50.0 * unit).round();
        let gap = (4.0 * unit).round();
        let fit = ((height - 2.0 * gap) / (size + gap)).floor().max(0.0) as usize;
        buttons.truncate(fit.saturating_sub(usize::from(new_slot)).max(1).min(fit));
        let slots = (buttons.len() + usize::from(new_slot)).min(fit);
        if new_slot && selected && buttons.len() < slots {
            buttons.push(TeamButton::New);
        }
        let total = slots as f32 * (size + gap) - gap;
        // Clear of a camera cutout or rounded corner at the screen's left.
        let inset = crate::util::display_insets::get().left.max(0) as f32;
        let left = battlefield_left(state).max(inset) + gap;
        let mut y = ((height - total) / 2.0).max(gap);
        let mut panel = OverlayPanel {
            scale,
            ..OverlayPanel::default()
        };
        for button in buttons {
            let rect = [left, y, wide, size];
            let held_long = held.is_some_and(|(b, t)| b == button && t >= ASSIGN_PRESS);
            let pressed = held.is_some_and(|(b, _)| b == button);
            let rgba = if held_long {
                [0.75, 0.55, 0.1, 0.85]
            } else if pressed {
                [0.25, 0.45, 0.6, 0.85]
            } else {
                [0.05, 0.1, 0.15, 0.6]
            };
            let blink = match button {
                TeamButton::Team(n) => ui(|ui| ui.pulse.blink(n, now)),
                TeamButton::New => None,
            };
            frame(&mut panel, rect, rgba, unit);
            if let Some((edge, bright)) = blink {
                // To be seen at a glance: a ring three units thick over the
                // picture, tinting it while bright. Only its brightness
                // blinks; it stays within the button, so nothing seems to
                // move (Jan, 2026-12-21).
                ring(&mut panel, rect, edge, 3.0 * unit);
                if bright {
                    let [r, g, b, _] = edge;
                    panel.over_quads.push(PanelQuad {
                        x: rect[0],
                        y: rect[1],
                        w: rect[2],
                        h: rect[3],
                        rgba: [r, g, b, 0.3],
                    });
                }
            }
            let face = match button {
                TeamButton::Team(n) => faces[n]
                    .as_deref()
                    .and_then(|name| atlas.and_then(|atlas| atlas.cameo(name, false))),
                TeamButton::New => None,
            };
            if let Some(entry) = face {
                let edge = unit.round().max(1.0);
                let inner = [left + edge, y + edge, wide - 2.0 * edge, size - 2.0 * edge];
                panel
                    .images
                    .push(cameo_image(entry, inner, if pressed { 0.7 } else { 1.0 }));
            }
            let (label, count) = match button {
                TeamButton::Team(n) => (n.to_string(), Some(sizes[n])),
                TeamButton::New => ("+".to_string(), None),
            };
            let w = font.text_width(&label) as f32 * scale;
            let (label_x, label_y) = if face.is_some() {
                // The number in the top left corner, over the picture.
                (left + 2.0 * unit, y + unit)
            } else if count.is_some() {
                (left + (wide - w) / 2.0, y + size * 0.42 - line / 2.0)
            } else {
                (left + (wide - w) / 2.0, y + (size - line) / 2.0)
            };
            panel.texts.push(PanelText {
                x: label_x,
                y: label_y,
                text: label,
                rgb: [1.0, 1.0, 1.0],
            });
            if let Some(count) = count {
                let text = count.to_string();
                let w = font.text_width(&text) as f32 * scale;
                let x = if face.is_some() {
                    left + wide - w - 2.0 * unit
                } else {
                    left + (wide - w) / 2.0
                };
                panels.push(OverlayPanel {
                    texts: vec![PanelText {
                        x,
                        y: y + size - line - unit,
                        text,
                        rgb: [0.7, 0.9, 0.7],
                    }],
                    scale,
                    ..OverlayPanel::default()
                });
            }
            teams.push((button, rect));
            y += size + gap;
        }
        panels.insert(0, panel);
    }

    // The quantity menu, left of its cameo.
    let mut rows = Vec::new();
    if let Some(menu) = ui(|ui| ui.menu.clone()) {
        let row_h = (34.0 * unit).round();
        let menu_w = (120.0 * unit).round();
        let gap = (2.0 * unit).round();
        let total = ACTIONS.len() as f32 * (row_h + gap) - gap;
        let x = (menu.cameo[0] - menu_w - gap).max(0.0);
        let y = (menu.cameo[1] + menu.cameo[3] / 2.0 - total / 2.0)
            .clamp(0.0, (height - total).max(0.0));
        let mut panel = OverlayPanel {
            scale,
            ..OverlayPanel::default()
        };
        let endless = state
            .match_state
            .input
            .build_repeat()
            .is_repeating(&menu.type_id, menu.category);
        for (i, action) in ACTIONS.into_iter().enumerate() {
            let rect = [x, y + i as f32 * (row_h + gap), menu_w, row_h];
            let offered = cameo_menu::offers(menu.category, action);
            let on = action == CameoMenuAction::Endless && endless;
            let rgba = if on {
                [0.2, 0.45, 0.2, 0.92]
            } else {
                [0.05, 0.1, 0.15, 0.92]
            };
            frame(&mut panel, rect, rgba, unit);
            let label = match action {
                CameoMenuAction::Build(n) => n.to_string(),
                CameoMenuAction::Endless => t("Endless"),
                CameoMenuAction::Hold => t("Hold"),
                CameoMenuAction::Cancel => t("Cancel"),
            };
            let w = font.text_width(&label) as f32 * scale;
            let rgb = if offered {
                [1.0, 1.0, 1.0]
            } else {
                [0.45, 0.45, 0.45]
            };
            panel.texts.push(PanelText {
                x: rect[0] + (menu_w - w) / 2.0,
                y: rect[1] + (row_h - line) / 2.0,
                text: label,
                rgb,
            });
            if offered {
                rows.push((action, rect));
            }
        }
        panels.push(panel);
    }
    let _ = width;
    ui(|ui| {
        ui.teams = teams;
        ui.rows = rows;
    });
    panels
}

/// A cameo fitted into `rect`, keeping its shape.
fn cameo_image(
    entry: &crate::render::sidebar_cameo_atlas::SidebarCameoEntry,
    [x, y, w, h]: [f32; 4],
    alpha: f32,
) -> PanelImage {
    let scale = (w / entry.canvas_size[0]).min(h / entry.canvas_size[1]);
    let cx = x + (w - entry.canvas_size[0] * scale) / 2.0 + entry.crop_origin[0] * scale;
    let cy = y + (h - entry.canvas_size[1] * scale) / 2.0 + entry.crop_origin[1] * scale;
    PanelImage {
        x: cx.round(),
        y: cy.round(),
        w: (entry.pixel_size[0] * scale).round(),
        h: (entry.pixel_size[1] * scale).round(),
        uv_origin: entry.uv_origin,
        uv_size: entry.uv_size,
        alpha,
    }
}

/// A ring `width` wide just inside the rectangle, over the pictures.
fn ring(panel: &mut OverlayPanel, [x, y, w, h]: [f32; 4], rgba: [f32; 4], width: f32) {
    let edge = width.round().max(1.0);
    for (x, y, w, h) in [
        (x, y, w, edge),
        (x, y + h - edge, w, edge),
        (x, y + edge, edge, h - 2.0 * edge),
        (x + w - edge, y + edge, edge, h - 2.0 * edge),
    ] {
        panel.over_quads.push(PanelQuad { x, y, w, h, rgba });
    }
}

/// A button: its fill and a one-unit light edge.
fn frame(panel: &mut OverlayPanel, [x, y, w, h]: [f32; 4], rgba: [f32; 4], unit: f32) {
    let edge = unit.round().max(1.0);
    let light = [0.55, 0.75, 0.8, 0.9];
    panel.quads.push(PanelQuad { x, y, w, h, rgba });
    for (x, y, w, h) in [
        (x, y, w, edge),
        (x, y + h - edge, w, edge),
        (x, y, edge, h),
        (x + w - edge, y, edge, h),
    ] {
        panel.quads.push(PanelQuad {
            x,
            y,
            w,
            h,
            rgba: light,
        });
    }
}

/// The battlefield's left edge in window pixels.
fn battlefield_left(state: &AppState) -> f32 {
    battlefield_rect(state)[0]
}

/// The battlefield in window pixels, `x, y, w, h`.
fn battlefield_rect(state: &AppState) -> [f32; 4] {
    let screen = state.frontend.chrome.screen();
    let (frame_w, frame_h) = state.renderer.render_size(screen);
    let (x, y, w, h) = crate::app::presentation::sidebar_surface::sidebar_frame_for(
        &state.platform,
        &state.settings,
        &state.match_state.match_presentation.sidebar_layout_spec(),
        frame_w,
        frame_h,
    )
    .tactical_rect();
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let to_window = |x: f32, y: f32| {
        state
            .renderer
            .tactical_zoom(screen)
            .map_or((x, y), |zoom| zoom.source_to_window(x, y))
    };
    let (x0, y0) = to_window(x0, y0);
    let (x1, y1) = to_window(x1, y1);
    [x0, y0, x1 - x0, y1 - y0]
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    /// The blink ring stays inside its button, so the column never seems to
    /// move, and it shows through the whole pulse, bright every other phase.
    #[test]
    fn blink_ring_stays_inside_and_only_its_brightness_blinks() {
        let rect = [10.0, 20.0, 50.0, 40.0];
        let mut panel = OverlayPanel::default();
        ring(&mut panel, rect, [1.0; 4], 3.0);
        assert_eq!(panel.over_quads.len(), 4);
        for q in &panel.over_quads {
            assert!(q.x >= rect[0] && q.y >= rect[1]);
            assert!(q.x + q.w <= rect[0] + rect[2] && q.y + q.h <= rect[1] + rect[3]);
        }

        let start = Instant::now();
        let pulse = TeamPulse {
            fired: [Some(start); 10],
            ..TeamPulse::default()
        };
        let mut phases = Vec::new();
        let mut at = Duration::ZERO;
        while at < PULSE {
            let (rgba, bright) = pulse.blink(0, start + at).expect("ring through the pulse");
            assert_eq!(rgba[3], if bright { 1.0 } else { 0.5 });
            phases.push(bright);
            at += BLINK_PHASE;
        }
        assert!(phases.contains(&true) && phases.contains(&false));
        assert!(pulse.blink(0, start + PULSE).is_none());
    }
}
