//! *(VERA, Warpzone fork)* Warp mode and seamless game switching.
//!
//! A warp start (`--warpzone-warp`, a hand-off from another game, or the
//! player's "start games in warp mode") skips the menus: it resumes the
//! players' last VERA match from its save, or starts a new one with the last
//! settings. Online (a hand-off room or `--warpzone-join`) the players meet
//! in the room first ([`online`]). In warp mode Escape opens the warp menu,
//! whose "switch game" hands the players to another Warpzone game.
//!
//! Seamless switching (libwarpzone `wz_warp_*`, docs/kit.md "Seamless
//! switching"): as the game switched TO (B) VERA starts hidden, silent and
//! deaf, loads, holds its first frame and takes the screen when told; as the
//! game being left (A) it starts the other game in standby, plays on, and once
//! that game took over hides, saves in the background and exits.
//!
//! Everything here runs on the app thread; the state is a thread-local so the
//! upstream app types stay untouched apart from a few hooks. What those hooks
//! read during a frame is mirrored into a plain cell, so no hook re-enters it.

pub mod accounts;
pub(crate) mod autosave;
pub(crate) mod diplomacy_controls;
mod fault;
pub(crate) mod ffi;
pub(crate) mod gamepad;
pub(crate) mod map_change;
pub(crate) use vera20k_app_services::app::warpzone::map_code;
/// Bots' declared cheats named in the chat.
pub(crate) mod bot_cheats;
mod menu;
pub(crate) mod mods;
mod net;
mod online;
pub(crate) mod panel_overlay;
pub(crate) mod profiler;
pub(crate) mod render_size;
pub mod replays;
mod results;
pub(crate) mod skirmish_options;
pub(crate) mod spectate;
pub mod split;
#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
pub mod split_host;
pub(crate) mod sync;
pub(crate) mod text;
pub(crate) mod touch_ui;
mod tier0;
pub(crate) mod ui;
mod warp_state;
mod watch;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::app::state::AppState;
use crate::ui::game_screen::GameScreen;
use ffi::{Api, c};
pub(crate) use warp_state::WarpState;

pub(crate) const GAME_ID: &str = "vera20k";

/// An online warp match being started to be resumed from a save: the fresh
/// world is replaced by the save before the first frame, so the startup
/// agreement does not compare the fresh world (the plan pins match and frame).
static RESUMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The warp menu's "Show upgrades" option (Jan, 2026-11-12): units show
/// their upgrade levels as small symbols, and a gain as a pop-up
/// (`presentation::upgrade_icons`, Jan 2026-12-06). On by default; kept in the machine's
/// settings folder (`warpzone-hide-upgrades` while off).
static HIDE_UPGRADES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static UPGRADES_READ: std::sync::Once = std::sync::Once::new();

fn upgrades_flag_file() -> Option<std::path::PathBuf> {
    crate::util::config::default_settings_dir()
        .ok()
        .map(|dir| dir.join("warpzone-hide-upgrades"))
}

/// Where the warp code reads its rules from on the current screen
/// (`shell_rules::RulesSource::of`).
pub(crate) fn rules_source(state: &AppState) -> crate::app::shell_rules::RulesSource {
    crate::app::shell_rules::RulesSource::of(state.frontend.chrome.shell_route(), state.frontend.chrome.screen())
}

/// The rules the current screen plays by (`shell_rules::active_rules`).
pub(crate) fn rules(state: &AppState) -> Option<&crate::rules::ruleset::RuleSet> {
    crate::app::shell_rules::active_rules(
        rules_source(state),
        &state.shell_rules,
        state.match_state.sim_runtime.rules(),
    )
}

pub(crate) fn show_upgrades() -> bool {
    UPGRADES_READ.call_once(|| {
        let hidden = upgrades_flag_file().is_some_and(|f| f.exists());
        HIDE_UPGRADES.store(hidden, std::sync::atomic::Ordering::Relaxed);
    });
    !HIDE_UPGRADES.load(std::sync::atomic::Ordering::Relaxed)
}

fn toggle_show_upgrades() -> bool {
    let show = !show_upgrades();
    HIDE_UPGRADES.store(!show, std::sync::atomic::Ordering::Relaxed);
    if let Some(file) = upgrades_flag_file() {
        let _ = if show {
            std::fs::remove_file(&file)
        } else {
            std::fs::write(&file, b"")
        };
    }
    show
}

pub(crate) fn resuming_from_save() -> bool {
    RESUMING.load(std::sync::atomic::Ordering::Relaxed)
}

fn set_resuming(on: bool) {
    RESUMING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `wz_warp_launch_json`.
#[derive(Debug, Default, Deserialize)]
struct LaunchJson {
    #[serde(default)]
    warp: bool,
    #[serde(default)]
    players: Vec<String>,
    #[serde(default)]
    handoff: Option<Handoff>,
    #[serde(default)]
    join: Option<String>,
    #[serde(default)]
    host: bool,
    /// The inputs that already answered "Who plays?" (libwarpzone 0.3.46).
    #[serde(default)]
    inputs: Vec<menu::HandoffInput>,
}

#[derive(Debug, Clone, Deserialize)]
struct Handoff {
    #[serde(default)]
    players: Vec<HandoffPlayer>,
    #[serde(default)]
    room: Option<HandoffRoom>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
struct HandoffPlayer {
    account: String,
    #[serde(default)]
    device: String,
    #[serde(default)]
    seat: u32,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
struct HandoffRoom {
    id: String,
    #[serde(default)]
    host: bool,
}

/// What `main` starts.
pub enum Boot {
    /// A launch file for a new single-player match.
    Spawn(PathBuf),
    /// A single-player save, loaded once the app is up.
    Resume(PathBuf),
    /// An online session: the match starts once the players met.
    Online,
}

struct Standby(*mut c_void);
struct Outgoing {
    ptr: *mut c_void,
    to: String,
    to_name: String,
}

/// Where a seamless start (B) stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StandbyPhase {
    Loading,
    /// Loaded and held at the first frame; waiting for the take-over.
    Ready,
}

struct Warp {
    api: &'static Api,
    /// Local accounts in seat order (at least "primary").
    players: Vec<String>,
    state: WarpState,
    standby: Option<(Standby, StandbyPhase)>,
    /// The match is held at its first frame (standby, until the take-over).
    hold: bool,
    /// After the take-over: the previous game's "saving …" line, polled.
    after: Option<Standby>,
    after_seen: bool,
    /// A single-player switch away from VERA.
    outgoing: Option<Outgoing>,
    online: Option<online::Online>,
    menu: menu::Menu,
    /// The match ran in this process; leaving it ends the warp session.
    was_in_game: bool,
    /// The save loaded at start, applied once the app is up.
    resume: Option<PathBuf>,
    /// A skip ahead runs (sounds muted until it ends): its progress line.
    skip_line: Option<String>,
    /// An ordinary start (the game's menus, a launcher lobby): only the warp
    /// menu (Houses page, skip ahead, switch) in its matches; a match's end
    /// returns to the menus instead of ending the process.
    menus: bool,
    /// A launcher-lobby match with other players, until a room adopts it
    /// (`tier0`).
    tier0: Option<tier0::Launch>,
    /// The House this machine played at the last poll: a newcomer that
    /// takes one (Players page) gets its view moved to that House's base.
    local_owner: Option<String>,
}

/// What the frame's hooks read, updated by [`poll`].
#[derive(Clone, Copy)]
struct Flags {
    active: bool,
    standby: bool,
    hold: bool,
    /// Hold from this frame on (online: the agreed save frame).
    hold_from: Option<u32>,
}

const NO_FLAGS: Flags = Flags {
    active: false,
    standby: false,
    hold: false,
    hold_from: None,
};

thread_local! {
    /// The pointer in window pixels (the warp menu's clicks).
    static POINTER: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    /// Each controller's last state (the warp menu's edges).
    static PAD_FRAMES: RefCell<std::collections::HashMap<String, gamepad::Frame>> = RefCell::new(std::collections::HashMap::new());
    static PADS_SEEN: Cell<bool> = const { Cell::new(false) };
    static WARP: RefCell<Option<Warp>> = const { RefCell::new(None) };
    static FLAGS: Cell<Flags> = const { Cell::new(NO_FLAGS) };
}

fn with<R>(f: impl FnOnce(&mut Warp) -> R) -> Option<R> {
    WARP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

/// This process watches an online match (`watch`).
pub(crate) fn watching() -> bool {
    with(|w| w.online.as_ref().is_some_and(online::Online::spectating)).unwrap_or(false)
}

/// Frames a spectator has received and not played yet (0 when not watching).
pub(crate) fn spectator_backlog(state: &mut AppState) -> usize {
    with(|w| w.online.as_mut().map_or(0, |online| online.backlog(state))).unwrap_or(0)
}

fn flags() -> Flags {
    FLAGS.with(Cell::get)
}

/// A launcher lobby start (no warp): remember its settings for the next warp
/// match of these players. `lobby` is the launcher's file, `launch` the
/// converted one (its resolved map).
pub(crate) fn remember_lobby(lobby: &str, launch_text: &str) {
    // A splitscreen launch file is not a launcher lobby.
    if split::active() {
        return;
    }
    if with(|w| !w.menus).unwrap_or(false) {
        return;
    }
    // A new launcher-lobby match (or one restarted on another map): a room
    // adopts it once it runs.
    // (A restart of the session's own, from inside its poll, finds the warp
    // state borrowed: `with` does nothing then.)
    with(|w| {
        if w.online.as_ref().is_some_and(online::Online::restarting) {
            return;
        }
        if let Some(online) = w.online.take() {
            online.close();
        }
        w.tier0 = tier0::Launch::read(lobby, launch_text);
    });
    let Some(api) = ffi::api() else { return };
    let mut players = launch(api).map(|l| seat_order(&l)).unwrap_or_default();
    if players.is_empty() {
        players.push("primary".into());
    }
    WarpState::load(&players).remember_lobby(lobby, launch_text);
}

/// Hidden standby (B) before the take-over: no window, sound or input.
pub(crate) fn standby_hidden() -> bool {
    flags().standby
}

/// The match may not advance: standby's held first frame, the warp menu of a
/// single-player match, an online match not started yet or at its save frame.
pub(crate) fn sim_held(frame: Option<u32>) -> bool {
    let f = flags();
    f.hold || f.hold_from.is_some_and(|at| frame.is_some_and(|frame| frame >= at))
}

/// Install the hooks the engine's lower layers reach Warpzone through
/// (`app::warpzone_hooks`); once, before the first frame.
pub fn install_hooks() {
    crate::app::warpzone_hooks::install(crate::app::warpzone_hooks::Hooks {
        player_name: accounts::player_name,
        mirror_machine_options: accounts::mirror_machine_options,
        sync_push: sync::push,
        game_mod_dir: mods::game_mod_dir,
        child_seat: split::child_seat,
        sim_held,
        room_line,
        diplomacy_cells: diplomacy_controls::cells_text,
        viewed_house: spectate::viewed_house,
        spectating_view: spectate::spectating_view,
        blocks_orders: spectate::blocks_orders,
        bot_markers: spectate::bot_markers,
        show_upgrades,
        watching,
        panels_message_top,
        resuming_from_save,
        remember_lobby,
        skirmish_row_rects: skirmish_options::row_rects_indexed,
        skirmish_row_label: skirmish_options::row_label_indexed,
        skirmish_checkbox_suffix: skirmish_options::checkbox_suffix,
        skirmish_apply: skirmish_options::apply,
        fire_in_sight: || setup_settings().warp.fire_in_sight,
        set_fire_in_sight: |on| update_setup_settings(|s| s.warp.fire_in_sight = on),
    });
}

fn update_flags(w: &Warp) {
    let online_hold = w.online.as_ref().is_some_and(online::Online::holds_start);
    FLAGS.with(|cell| {
        cell.set(Flags {
            active: true,
            standby: w.standby.is_some(),
            hold: w.hold || w.menu.pauses() || online_hold,
            hold_from: w.online.as_ref().and_then(online::Online::save_frame),
        })
    });
}

/// The Warpzone arguments of this process (`wz_warp_launch_json`).
fn launch(api: &Api) -> Option<LaunchJson> {
    let argv = ffi::Argv::from_env();
    // SAFETY: argv outlives the call.
    let json = ffi::buffered(|buf, cap| unsafe {
        (api.wz_warp_launch_json)(argv.argc(), argv.ptrs.as_ptr(), buf, cap)
    });
    serde_json::from_str(&json)
        .inspect_err(|error| log::warn!("Warpzone: launch {json:?}: {error}"))
        .ok()
}

/// The local accounts in seat order: the hand-off's seats, else
/// `--warpzone-players`; empty when the launch names none.
fn seat_order(launch: &LaunchJson) -> Vec<String> {
    match &launch.handoff {
        Some(handoff) if !handoff.players.is_empty() => {
            let mut players = handoff.players.clone();
            players.sort_by_key(|p| p.seat);
            players.into_iter().map(|p| p.account).collect()
        }
        _ => launch.players.clone(),
    }
}

/// *(Android)* The Warpzone launcher's start (`VeraActivity.launcherExtras`,
/// a JSON object of `args`, `identity`, `players`), before [`boot`]:
/// libwarpzone gets a home in the app's files (`WARPZONE_HOME`; Android has
/// no `HOME`), the arguments follow the empty command line, and the
/// launcher's players become the game's accounts (`wz_adopt_players`, else
/// the key alone by `wz_adopt_identity`), so the game plays as the player
/// picked in the launcher (Warpzone docs, integration: Android).
pub fn android_launch(home: &std::path::Path, extras: &str) {
    install_hooks();
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Extras {
        args: Vec<String>,
        identity: Option<String>,
        players: Option<String>,
    }
    let extras: Extras = serde_json::from_str(extras).unwrap_or_default();
    if let Err(error) = std::fs::create_dir_all(home) {
        log::warn!("Warpzone: home {}: {error}", home.display());
    }
    // SAFETY: called on `android_main`'s thread before the engine, its
    // threads or libwarpzone read the environment.
    unsafe { std::env::set_var("WARPZONE_HOME", home) };
    log::info!("Warpzone: launcher arguments {:?}", extras.args);
    ffi::set_extra_args(extras.args);
    let Some(api) = ffi::api() else { return };
    let adopted = match (&extras.players, &extras.identity) {
        // SAFETY: a valid C string.
        (Some(players), _) => unsafe { (api.wz_adopt_players)(c(players).as_ptr()) },
        // SAFETY: a valid C string.
        (None, Some(seed)) => unsafe { (api.wz_adopt_identity)(c(seed).as_ptr()) },
        (None, None) => 0,
    };
    if adopted < 0 {
        log::warn!(
            "Warpzone: adopting the launcher's player: {}",
            ffi::last_error(api)
        );
    }
}

/// Every start: declare that this build can start in standby, then read the
/// warp arguments. `None`: an ordinary start, nothing of this module runs.
pub fn boot() -> Option<Boot> {
    install_hooks();
    // A splitscreen player's process is a plain `-SPAWN` client (`split`).
    if split::child_seat().is_some() {
        return None;
    }
    // Panics of every start of a Warpzone build go to the fault queue (menu
    // starts too: on Android every start is one).
    fault::install_panic_report();
    let api = ffi::api()?;
    let version = c(env!("CARGO_PKG_VERSION"));
    // SAFETY: two valid C strings.
    if unsafe { (api.wz_warp_seamless_declare)(c(GAME_ID).as_ptr(), version.as_ptr()) } != 0 {
        log::warn!("Warpzone: seamless declare: {}", ffi::last_error(api));
    }
    let argv = ffi::Argv::from_env();
    let launch = launch(api)?;
    if !launch.warp {
        install_menus_only(api, &launch);
        return None;
    }
    log::info!("Warpzone warp start: {launch:?}");
    let standby = {
        // SAFETY: argv outlives the call.
        let ptr = unsafe {
            (api.wz_warp_standby_open)(argv.argc(), argv.ptrs.as_ptr(), c(GAME_ID).as_ptr())
        };
        (!ptr.is_null()).then_some(Standby(ptr))
    };
    let mut players = seat_order(&launch);
    if players.is_empty() {
        players.push("primary".into());
    }
    // Online: a seamless start hosts B's room on the host's machine and joins
    // it on a guest's once the host sent it (libwarpzone 0.3.21; the hand-off's
    // room id is ""); a hand-off naming a room, or the launcher, joins that one.
    let room: Option<online::Entry> = match (&launch.handoff, &launch.join) {
        (
            Some(Handoff {
                room: Some(room), ..
            }),
            _,
        ) if room.id.is_empty() => Some(match &standby {
            // SAFETY: a live standby handle.
            Some(sb) if unsafe { (api.wz_warp_standby_hosts_room)(sb.0) } == 1 => {
                online::Entry::Host
            }
            Some(_) => online::Entry::Later,
            // A classic start: the room is the host's, hosted already.
            None if room.host => online::Entry::Host,
            None => {
                log::warn!("Warpzone: a hand-off without its room");
                return None;
            }
        }),
        (
            Some(Handoff {
                room: Some(room), ..
            }),
            _,
        ) => Some(online::Entry::Join(room.id.clone())),
        // The launcher's Watch: `WARPZONE_SPECTATE=1` next to the join.
        (_, Some(join)) if std::env::var("WARPZONE_SPECTATE").is_ok_and(|v| v == "1") => {
            Some(online::Entry::Watch(join.clone()))
        }
        (_, Some(join)) => Some(online::Entry::Join(join.clone())),
        _ if launch.host => Some(online::Entry::Host),
        // A ranked 1v1 at once (tests; players queue from the warp menu).
        _ if std::env::var("WARPZONE_RANKED").is_ok_and(|v| v == "1") => {
            Some(online::Entry::Ranked)
        }
        _ => None,
    };
    let mut warp = Warp {
        api,
        state: WarpState::load(&players),
        players,
        standby: standby.map(|s| (s, StandbyPhase::Loading)),
        hold: true,
        after: None,
        after_seen: false,
        outgoing: None,
        online: None,
        menu: menu::Menu::default(),
        was_in_game: false,
        resume: None,
        skip_line: None,
        menus: false,
        tier0: None,
        local_owner: None,
    };
    if let Some((standby, _)) = &warp.standby {
        // Switching back: the previous VERA of these players may still be
        // writing the save this start loads.
        let deadline = Instant::now() + Duration::from_secs(150);
        while unsafe { (api.wz_warp_standby_previous_save_pending)(standby.0) } == 1
            && Instant::now() < deadline
        {
            report(api, standby, "waiting_for_save", "", -1.0);
            std::thread::sleep(Duration::from_millis(50));
        }
        let phase = if room.is_some() {
            "connecting"
        } else {
            "loading"
        };
        report(api, standby, phase, "", -1.0);
    }
    let boot = if let Some(room) = room {
        match online::Online::start(api, room, warp.state.settings()) {
            Some(online) => {
                warp.online = Some(online);
                Boot::Online
            }
            None => {
                if let Some((standby, _)) = warp.standby.take() {
                    fail(api, standby, "no Warpzone client");
                }
                return None;
            }
        }
    } else {
        // A save of an older build (another save layout) cannot resume:
        // it goes, and a new match starts instead of the main menu.
        if let Some(save) = warp.state.resumable_save()
            && let Err(error) = std::fs::read(&save)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    crate::sim::snapshot::GameSnapshot::read_header(&bytes)
                        .map(drop)
                        .map_err(|e| e.to_string())
                })
        {
            log::warn!("Warpzone: dropping {}: {error}", save.display());
            warp.state.clear_save();
        }
        match warp.state.resumable_save() {
            Some(save) => {
                log::info!("Warpzone: resuming {}", save.display());
                warp.resume = Some(save.clone());
                Boot::Resume(save)
            }
            None => match warp.state.write_spawn_file() {
                Ok(path) => Boot::Spawn(path),
                Err(error) => {
                    log::error!("Warpzone: cannot start a warp match: {error:#}");
                    if let Some((standby, _)) = warp.standby.take() {
                        fail(api, standby, &format!("{error:#}"));
                    }
                    return None;
                }
            },
        }
    };
    init_menu(&mut warp, &launch);
    update_flags(&warp);
    WARP.with(|cell| *cell.borrow_mut() = Some(warp));
    Some(boot)
}

fn report(api: &Api, standby: &Standby, phase: &str, detail: &str, progress: f32) {
    // SAFETY: a live standby handle and C strings.
    unsafe {
        (api.wz_warp_standby_report)(standby.0, c(phase).as_ptr(), c(detail).as_ptr(), progress)
    };
}

fn fail(api: &Api, standby: Standby, reason: &str) {
    log::warn!("Warpzone standby: cannot get ready: {reason}");
    fault::report(
        "Seamless switch into VERA20k failed".into(),
        format!("The standby start could not get ready: {reason}"),
    );
    // SAFETY: a live handle, freed right after.
    unsafe {
        (api.wz_warp_standby_fail)(standby.0, c(reason).as_ptr());
        (api.wz_warp_standby_free)(standby.0);
    }
}

thread_local! {
    /// The setup's settings without a warp state (no libwarpzone).
    static SETUP: std::cell::RefCell<warp_state::Settings> =
        std::cell::RefCell::new(warp_state::Settings::default());
}

/// The settings the Skirmish page shares with the warp menu's Change mode
/// page (`skirmish_options`).
pub(crate) fn setup_settings() -> warp_state::Settings {
    WARP.with(|w| w.borrow().as_ref().map(|w| w.state.settings()))
        .unwrap_or_else(|| SETUP.with(|s| s.borrow().clone()))
}

/// Change and keep the shared settings.
pub(crate) fn update_setup_settings(f: impl FnOnce(&mut warp_state::Settings)) {
    let mut settings = setup_settings();
    f(&mut settings);
    let kept = WARP.with(|w| {
        let mut w = w.borrow_mut();
        let w = w.as_mut()?;
        w.state.set_settings(settings.clone());
        if !w.menu.editing_mode() {
            w.menu.settings = settings.clone();
        }
        Some(())
    });
    if kept.is_none() {
        SETUP.with(|s| *s.borrow_mut() = settings);
    }
}

/// The app is up: start the resumed save.
/// An ordinary start: the warp menu in its matches, nothing else of warp mode.
fn install_menus_only(api: &'static Api, launch: &LaunchJson) {
    let mut players = seat_order(launch);
    if players.is_empty() {
        players.push("primary".into());
    }
    let warp = Warp {
        api,
        state: WarpState::load(&players),
        players,
        standby: None,
        hold: false,
        after: None,
        after_seen: false,
        outgoing: None,
        online: None,
        menu: menu::Menu::default(),
        was_in_game: false,
        resume: None,
        skip_line: None,
        menus: true,
        tier0: None,
        local_owner: None,
    };
    let mut warp = warp;
    init_menu(&mut warp, launch);
    update_flags(&warp);
    WARP.with(|cell| *cell.borrow_mut() = Some(warp));
}

pub(crate) fn on_initialized(state: &mut AppState) {
    install_hooks();
    if let Some(Some(path)) = with(|w| w.resume.take()) {
        crate::app::persistence::commands::request_saved_game_load(
            &state.platform,
            &mut state.persistence,
            path,
        );
    }
}

/// Every event-loop turn. Returns a wake deadline while something here waits.
pub(crate) fn poll(state: &mut AppState) -> Option<Instant> {
    // Splitscreen: hidden and silent until every player's process has ended,
    // then the warp session ends.
    if split::waiting() {
        silence(state);
        if split::poll() {
            log::logger().flush();
            std::process::exit(0);
        }
        return Some(Instant::now() + Duration::from_millis(250));
    }
    autosave::poll(state);
    let mut exit = false;
    let wake = with(|w| {
        let wake = poll_warp(state, w, &mut exit);
        update_flags(w);
        wake
    })
    .flatten();
    if exit {
        // The match's replay first: this exit skips the app's `exiting`.
        crate::app::match_runtime::sim_tick_driver::flush_replay_log(state);
        with(|w| {
            if let Some(online) = &w.online {
                online.close();
            }
        });
        log::logger().flush();
        std::process::exit(0);
    }
    wake
}

fn poll_warp(state: &mut AppState, w: &mut Warp, exit: &mut bool) -> Option<Instant> {
    let now = Instant::now();
    if let Some(online) = &mut w.online {
        if let Some((standby, _)) = &w.standby {
            if online.awaits_room() {
                let json = ffi::buffered(|buf, cap| unsafe {
                    (w.api.wz_warp_standby_room_json)(standby.0, buf, cap)
                });
                if let Ok(live) = serde_json::from_str::<online::LiveRoom>(&json) {
                    online.join_live(live);
                }
            }
            if let Some(live) = online.take_hosted() {
                let code = live.code.as_deref().map(c);
                let invite = live.invite.as_deref().map(c);
                // SAFETY: a live standby handle and C strings.
                let r = unsafe {
                    (w.api.wz_warp_standby_set_live_room)(
                        standby.0,
                        c(&live.room).as_ptr(),
                        ffi::c_opt(code.as_ref()),
                        ffi::c_opt(invite.as_ref()),
                    )
                };
                if r != 0 {
                    log::warn!("Warpzone standby: set room: {}", ffi::last_error(w.api));
                }
            }
        }
        online.inputs = w.menu.handover_out();
        online.poll(state, &mut w.state);
        if let Some(reason) = online.failed.take() {
            if let Some((standby, _)) = w.standby.take() {
                fail(w.api, standby, &reason);
                *exit = true;
                return None;
            }
            w.menu.notice = Some((reason, now));
            // A ranked queue that failed before its match: the match that
            // ran meanwhile plays on.
            if online.ranked_waiting() {
                online.close();
                w.online = None;
            }
        }
    }
    let in_game = *state.frontend.chrome.screen() == GameScreen::InGame
        && state.match_state.sim_runtime.is_installed()
        && state.persistence.pending_load.is_none()
        && w.online.as_ref().is_none_or(online::Online::ready);
    if w.standby.is_some() {
        silence(state);
    }
    // Standby (B): ready once the match stands at its first frame.
    if let Some((standby, phase)) = &mut w.standby {
        if *phase == StandbyPhase::Loading && in_game {
            *phase = StandbyPhase::Ready;
            // SAFETY: a live standby handle.
            unsafe { (w.api.wz_warp_standby_ready)(standby.0) };
            log::info!("Warpzone standby: ready, held at the first frame");
        }
        match unsafe { (w.api.wz_warp_standby_poll)(standby.0) } {
            1 if *phase == StandbyPhase::Ready => {
                let (standby, _) = w.standby.take().expect("standby");
                take_over(state, w);
                // SAFETY: the same live handle; kept for the status line.
                unsafe { (w.api.wz_warp_standby_active)(standby.0) };
                w.after = Some(standby);
            }
            2 => {
                let reason = ffi::buffered(|buf, cap| unsafe {
                    (w.api.wz_warp_standby_abort_reason)(standby.0, buf, cap)
                });
                log::info!("Warpzone standby aborted: {reason}");
                *exit = true;
                return None;
            }
            _ => {}
        }
        return Some(now + Duration::from_millis(50));
    }
    // A warp start that is no standby plays at once.
    if w.hold && in_game {
        w.hold = false;
    }
    if in_game {
        let owner = crate::app::input::commands::preferred_local_owner(&state.match_state.sim_runtime);
        if w.was_in_game && w.online.is_some() && owner.is_some() && owner != w.local_owner {
            crate::app::in_game_dispatch::hotkeys::jump_camera_to_base_from_app(state);
        }
        w.local_owner = owner;
        w.was_in_game = true;
        if w.menus {
            adopt_lobby_match(state, w);
        }
    } else if w.menus {
        // An adopted launcher-lobby match ended: its room goes with it.
        if w.was_in_game
            && state.persistence.pending_load.is_none()
            && w.online
                .as_ref()
                .is_some_and(|o| o.adopted() && !o.restarting())
        {
            log::info!("Warpzone online: the lobby match ended; closing its room");
            if let Some(online) = w.online.take() {
                online.close();
            }
        }
        w.was_in_game = false;
    } else if w.was_in_game
        && state.persistence.pending_load.is_none()
        && *state.frontend.chrome.screen() != GameScreen::InGame
        && !w.online.as_ref().is_some_and(online::Online::restarting)
    {
        // The match ended (won, lost or left): the next warp starts anew.
        // A spectator's own warp saves are no part of the match it watched.
        if w.online.as_ref().is_some_and(online::Online::spectating) {
        } else if w.online.is_some() {
            w.state.clear_online_save();
        } else {
            w.state.clear_save();
        }
        *exit = true;
        return None;
    }
    if let Some(out) = &mut w.outgoing {
        // SAFETY: a live outgoing handle.
        match unsafe { (w.api.wz_warp_out_poll)(out.ptr) } {
            1 => unsafe { (w.api.wz_warp_out_take_over)(out.ptr) },
            2 => {
                let out = w.outgoing.take().expect("outgoing");
                leave(state, w, out);
                *exit = true;
                return None;
            }
            -1 => {
                let error = ffi::buffered(|buf, cap| unsafe {
                    (w.api.wz_warp_out_error)(out.ptr, buf, cap)
                });
                log::warn!("Warpzone: switch to {} failed: {error}", out.to);
                let out = w.outgoing.take().expect("outgoing");
                unsafe { (w.api.wz_warp_out_done)(out.ptr) };
                w.menu.notice = Some((format!("{}: {error}", out.to_name), now));
            }
            _ => {}
        }
        return Some(now + Duration::from_millis(100));
    }
    let watching = w.online.as_ref().is_some_and(online::Online::spectating);
    spectate::update(state, in_game, in_game && (watching || bots_only(state)));
    if in_game {
        profiler::update(state);
    }
    if w.menu.is_open() {
        refresh_house_rows(state, w);
        let settings = w.state.settings();
        w.menu.online = w.online.is_some();
        if !w.menu.editing_mode() {
            w.menu.settings = settings;
        }
        w.menu.spectating =
            w.online.is_none() && state.match_state.live_network.is_none() && bots_only(state);
        if let Some(rt) = state.match_state.sim_runtime.runtime() {
            let session = rt.simulation.session();
            let options = session.game_options();
            w.menu.live_rules = crate::sim::match_rules::MatchRule::ALL
                .iter()
                .map(|rule| (*rule, rule.get(options)))
                .collect();
            w.menu.live_speed = options.game_speed;
            w.menu.live_map = session.map_name().to_owned();
        }
    }
    match state.match_state.skip_ahead {
        Some((left, total)) => {
            let fps = skip_fps(state);
            let clock = |frames: u32| {
                let s = frames / fps;
                format!("{}:{:02}", s / 60, s % 60)
            };
            w.skip_line = Some(format!(
                "Skipping ahead: {} of {}  [Esc] Stop",
                clock(total - left),
                clock(total)
            ));
        }
        None if w.skip_line.is_some() => {
            w.skip_line = None;
            if let Some(player) = state.audio.sfx_player.as_mut() {
                player.set_focus_output_active(true);
            }
        }
        None => {}
    }
    let action = w.menu.tick(now);
    if w.menu.is_open() {
        // The match stands still under the menu; its picture still changes
        // (a controller's press, "Who plays?"'s countdown, a toast).
        state.platform.window.request_redraw();
    }
    if let Some(action) = action {
        match action {
            menu::Action::Control {
                house,
                control,
                sender,
            } => {
                // The tiles show the change at once (`refresh_house_rows`).
                if let Some(rt) = state.match_state.sim_runtime.runtime() {
                    let sim = &rt.simulation;
                    let label = control_label(sim, control, &[sender], &w.menu.players);
                    let tick = sim.session().tick();
                    w.menu.pending.retain(|(h, _, _)| *h != house);
                    w.menu.pending.push((house, label, tick));
                }
                issue(
                    state,
                    crate::sim::command::Command::SetHouseControl {
                        house,
                        control,
                        sender,
                    },
                );
                refresh_house_rows(state, w);
            }
            menu::Action::AddHouse { ally, control } => add_house(state, ally, control),
            menu::Action::QuitToMenu => {
                // Leaving a ranked match early loses it (docs/ladder.md).
                if let Some(online) = &mut w.online {
                    online.report_ranked(false);
                }
                quit_to_menu(state, w)
            }
            menu::Action::QuitGame => {
                if let Some(online) = &mut w.online {
                    online.report_ranked(false);
                }
                if w.online.is_none() && !w.menus {
                    save_for_later(state, w, "quit");
                }
                log::info!("Warpzone: quit game from the warp menu");
                *exit = true;
            }
            menu::Action::Save { name, auto } => menu_save(state, w, name, auto),
            menu::Action::Load(id) => menu_load(state, w, &id),
            menu::Action::ShowUpgrades => {
                let notice = if toggle_show_upgrades() {
                    "Selected units show their upgrades"
                } else {
                    "Upgrades hidden"
                };
                w.menu.notice = Some((notice.to_owned(), now));
            }
            menu::Action::Profiler => {
                let notice = profiler::toggle(state);
                w.menu.notice = Some((notice, now));
            }
            menu::Action::Skip(minutes) => {
                // Game minutes at the match's speed, as watching would take.
                let frames = minutes * 60 * skip_fps(state);
                log::info!("Warpzone: skip ahead {minutes} min ({frames} frames)");
                state.match_state.skip_ahead = Some((frames, frames));
                if let Some(player) = state.audio.sfx_player.as_mut() {
                    player.set_focus_output_active(false);
                }
                w.skip_line = Some(String::new());
            }
            menu::Action::Settings(settings) => {
                if let Some(online) = &mut w.online {
                    online.set_online_ai(settings.online_ai);
                }
                w.state.set_settings(settings);
            }
            menu::Action::NewMatch(settings) => new_match(state, w, settings),
            menu::Action::Ranked(on) => ranked(w, on, now),
            menu::Action::Rule(rule, value) => {
                issue(
                    state,
                    crate::sim::command::Command::SetMatchRule { rule, value },
                );
                // The next match of these players starts with it too.
                let mut settings = w.state.settings();
                settings.set_rule(rule, value);
                w.state.set_settings(settings);
            }
            menu::Action::Speed(speed) => {
                let command = state.match_state.sim_runtime.runtime().and_then(|rt| {
                    crate::app::persistence::options::in_game_speed_command(
                        &rt.simulation,
                        speed as u8,
                    )
                });
                if let Some(command) = command {
                    issue(state, command);
                }
                let mut settings = w.state.settings();
                settings.speed = speed as u32;
                w.state.set_settings(settings);
            }
            menu::Action::ChangeMap(map) => issue(
                state,
                crate::sim::command::Command::MatchFile {
                    action: crate::sim::match_rules::MatchFileAction::ChangeMap,
                    id: 0,
                    text: map,
                },
            ),
            menu::Action::Switch { id, name } => match {
                let names: Vec<String> = w.menu.players.iter().map(|p| p.1.clone()).collect();
                menu::record_played(&names, &id);
                &mut w.online
            } {
                Some(online) => {
                    if let Err(notice) = online.begin_switch(&id, &name) {
                        w.menu.notice = Some((notice, now));
                    }
                }
                None => begin_switch(state, w, id, name),
            },
        }
    }
    let busy = w.after.is_some()
        || w.skip_line.is_some()
        || spectate::active()
        || w.menu.wants_wake()
        || w.online
            .as_ref()
            .is_some_and(|o| o.status_line().is_some() || o.leaving());
    busy.then(|| now + Duration::from_millis(100))
}

/// The warp menu's Ranked 1v1: queue (the running match stands still until
/// the ranked one replaces it), or leave the queue.
fn ranked(w: &mut Warp, on: bool, now: Instant) {
    let waiting = w.online.as_ref().map(online::Online::ranked_waiting);
    let notice = match (waiting, on) {
        (Some(true), false) => {
            if let Some(online) = w.online.take() {
                online.leave_queue();
                online.close();
            }
            text::t("Left the ranked queue")
        }
        (None, true) => {
            match online::Online::start(w.api, online::Entry::Ranked, w.state.settings()) {
                Some(online) => {
                    w.online = Some(online);
                    text::t("Ranked 1v1: looking for an opponent ...")
                }
                None => text::t("Ranked 1v1 needs the Warpzone client"),
            }
        }
        (Some(_), true) => text::t("Already online: ranked 1v1 starts from an offline match"),
        _ => return,
    };
    w.menu.notice = Some((notice, now));
}

/// The local House won or lost (once per match, from the outcome route):
/// achievements for this machine's players, and a ranked match's report.
pub(crate) fn on_local_outcome(state: &AppState, victory: bool) {
    with(|w| {
        let spectating = w.online.as_ref().is_some_and(online::Online::spectating);
        let ranked = w.online.as_ref().is_some_and(online::Online::ranked);
        if let Some(online) = &mut w.online {
            online.report_ranked(victory);
        }
        if spectating || spectate::active() {
            return;
        }
        let Some(facts) = results::facts(state, victory, ranked) else {
            return;
        };
        let ids = results::earned(&facts);
        log::info!("Warpzone: result {facts:?} earns {ids:?}");
        if ids.is_empty() {
            return;
        }
        let new = results::unlock(&w.menu.playing_accounts(), &ids);
        if !new.is_empty() {
            let line = text::tf("Achievement: {name}", &[("name", &new.join(", "))]);
            w.menu.notice = Some((line, Instant::now()));
        }
    });
}

/// No live House is played by a player: everybody watches the bots and AI.
/// A running launcher-lobby match (`tier0`): its host (source 0) hosts a
/// room for it at once and sends its id to the others until they are in.
fn adopt_lobby_match(state: &mut AppState, w: &mut Warp) {
    let session = &state.match_state.session;
    if let Some(online) = &mut w.online {
        let connected = session.network_connected_source_indices().to_vec();
        if let Some(line) = online.room_line_due(&connected) {
            let local = crate::app::match_runtime::network_match::local_source(session);
            let to: Vec<usize> = connected
                .into_iter()
                .filter(|s| Some(*s) != local)
                .collect();
            if !to.is_empty() {
                state.match_state.session.request_chat(to, line);
            }
        }
        return;
    }
    if state.match_state.live_network.is_none() {
        return;
    }
    let Some(launch) = &w.tier0 else { return };
    if crate::app::match_runtime::network_match::local_source(session) != Some(0) {
        return;
    }
    let names = session
        .network_setup()
        .map(|l| l.humans.iter().map(|h| h.name.clone()).collect())
        .unwrap_or_default();
    let launch = launch.clone();
    w.online = online::Online::adopt(w.api, online::Entry::Host, &launch, names, 0, &mut w.state);
    w.tier0 = None;
}

/// A chat line of the match; `true` when it was the host's room line of a
/// launcher-lobby match (`tier0`), which this machine joins and nobody sees.
pub(crate) fn room_line(from: &str, text: &str, names: Vec<String>, me: Option<usize>) -> bool {
    let Some(room) = tier0::room_of(text) else {
        return false;
    };
    with(|w| {
        let (Some(me), Some(launch)) = (me, w.tier0.clone()) else {
            return;
        };
        // Only the host's (source 0, named first) line counts.
        if names.first().map(String::as_str) != Some(from) || w.online.is_some() {
            return;
        }
        log::info!("Warpzone online: the lobby match's room is {room}");
        w.online = online::Online::adopt(
            w.api,
            online::Entry::Join(room.to_owned()),
            &launch,
            names,
            me,
            &mut w.state,
        );
        w.tier0 = None;
    });
    true
}

fn bots_only(state: &AppState) -> bool {
    let Some(rt) = state.match_state.sim_runtime.runtime() else {
        return false;
    };
    let sim = &rt.simulation;
    sim.houses().order().iter().all(|&id| {
        sim.houses()
            .get(&id)
            .is_none_or(|h| h.multiplay_passive() || h.is_defeated())
            || sim.house_control(id) != Some(crate::sim::house_control::HouseControl::Players)
    })
}

/// Frames per second at the match's game speed.
fn skip_fps(state: &AppState) -> u32 {
    let speed = state.match_state.sim_runtime.runtime().map_or(1, |rt| {
        rt.simulation
            .session()
            .game_options()
            .game_speed
            .clamp(0, 6)
    });
    // The stored speed byte as a rate: 90 Hz, 60 for speed 0, else one frame
    // per `speed` 16 ms buckets (the frame pacer's bucket admission).
    let speed = speed as u32;
    if speed == u32::from(crate::sim::game_options::GAME_SPEED_90_TPS) {
        return 90;
    }
    if speed == 0 {
        return 60;
    }
    let bucket_ms = speed * 16;
    ((1000 + bucket_ms / 2) / bucket_ms).max(1)
}

/// A new House mid-match, `ally`'s ally (a House index; -1: everyone's
/// enemy): any stock country but a random pick, the issuer's choice.
pub(crate) fn add_house(
    state: &mut AppState,
    ally: i8,
    control: crate::sim::house_control::HouseControl,
) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let all = crate::skirmish_launch::LaunchCountry::ALL;
    let country = all[nanos as usize % all.len()].raw_index();
    issue(
        state,
        crate::sim::command::Command::AddHouse {
            country,
            ally,
            control,
            sender: -1,
        },
    );
}

/// Hand House `house` (its House-array index) to `control` (`sender`: the
/// player who takes it), as the warp menu's Players page does.
pub(crate) fn set_house_control(
    state: &mut AppState,
    house: usize,
    control: crate::sim::house_control::HouseControl,
    sender: i8,
) {
    let Ok(house) = u8::try_from(house) else {
        return;
    };
    with(|w| {
        if let Some(rt) = state.match_state.sim_runtime.runtime() {
            let sim = &rt.simulation;
            let players: Vec<(i8, String)> = match &w.online {
                Some(online) => online.player_senders(),
                None => vec![(0, "You".to_owned())],
            };
            let label = control_label(sim, control, &[sender], &players);
            let tick = sim.session().tick();
            w.menu.pending.retain(|(h, _, _)| *h != house);
            w.menu.pending.push((house, label, tick));
        }
    });
    issue(
        state,
        crate::sim::command::Command::SetHouseControl {
            house,
            control,
            sender,
        },
    );
}

/// The local player's sender (0 offline).
pub(crate) fn my_sender() -> i8 {
    with(|w| w.menu.my_sender).unwrap_or(0)
}

/// The House-array index Diplomacy row `row` shows.
pub(crate) fn house_for_diplomacy_row(row: usize, player_index: usize) -> usize {
    match row {
        0 => player_index,
        row if row == player_index => 0,
        row => row,
    }
}

/// Who controls House `index`, as the warp menu's Houses page says it
/// (a change sent but not run yet shows at once).
pub(crate) fn house_control_text(
    rt: &crate::sim::runtime::SimRuntime,
    index: usize,
) -> Option<String> {
    let sim = &rt.simulation;
    let id = *sim.houses().order().get(index)?;
    let control = sim.house_control(id)?;
    if let Some(label) = with(|w| {
        w.menu
            .pending
            .iter()
            .find(|(h, _, _)| usize::from(*h) == index)
            .map(|(_, label, _)| label.clone())
    })
    .flatten()
    {
        return Some(label);
    }
    let count = sim.houses().order().len();
    let senders: Vec<i8> = if sim.session().game_mode().is_network() {
        sim.session()
            .network_sources(count)
            .filter(|&(sender, h)| h == index && !sim.session().sender_muted(sender))
            .map(|(sender, _)| sender)
            .collect()
    } else {
        vec![0]
    };
    let players: Vec<(i8, String)> = with(|w| match &w.online {
        Some(online) => online.player_senders(),
        None => vec![(0, "You".to_owned())],
    })
    .unwrap_or_else(|| vec![(0, "You".to_owned())]);
    Some(control_label(sim, control, &senders, &players))
}

/// A control or rule change from the warp menu, sent as the local player's.
fn issue(state: &mut AppState, command: crate::sim::command::Command) {
    let Some(rt) = state
        .match_state
        .sim_runtime
        .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
    else {
        return;
    };
    let sim = &mut rt.simulation;
    let Some(owner) = sim
        .session()
        .current_house()
        .map(|id| sim.interner().resolve(id).to_owned())
    else {
        return;
    };
    log::info!("Warpzone: {command:?}");
    let _ = crate::app::input::commands::schedule_command_in_sim(sim, &owner, command);
}

/// The Houses page's rows: every playing House and who controls it.
fn refresh_house_rows(state: &AppState, w: &mut Warp) {
    use crate::sim::house_control::HouseControl;
    let Some(rt) = state.match_state.sim_runtime.runtime() else {
        return;
    };
    let sim = &rt.simulation;
    let players: Vec<(i8, String)> = match &w.online {
        Some(online) => online.player_senders(),
        None => vec![(0, "You".to_owned())],
    };
    let current = sim.session().current_house();
    let count = sim.houses().order().len();
    let mut rows = Vec::new();
    for (index, &id) in sim.houses().order().iter().enumerate() {
        let Some(house) = sim.houses().get(&id) else {
            continue;
        };
        if house.multiplay_passive() || house.is_defeated() {
            continue;
        }
        let country = house
            .country()
            .and_then(|c| {
                crate::app::presentation::house_ui::country_display_name(
                    rules(state),
                    state.strings.table(),
                    sim,
                    c,
                )
            })
            .unwrap_or_default();
        let Some(control) = sim.house_control(id) else {
            continue;
        };
        if control == HouseControl::Remove {
            continue;
        }
        let senders: Vec<i8> = if sim.session().game_mode().is_network() {
            sim.session()
                .network_sources(count)
                .filter(|&(sender, h)| h == index && !sim.session().sender_muted(sender))
                .map(|(sender, _)| sender)
                .collect()
        } else {
            vec![0]
        };
        let mut control = control_label(sim, control, &senders, &players);
        // A change sent but not run yet (paused offline, or the lockstep
        // delay online): shown at once; dropped once the House shows it, or
        // when it did not happen within 5 s of game time (refused).
        let tick = sim.session().tick();
        w.menu.pending.retain(|(house, label, sent)| {
            *house as usize != index || (*label != control && tick < sent + 75)
        });
        if let Some((_, label, _)) = w.menu.pending.iter().find(|(h, _, _)| *h as usize == index) {
            control = label.clone();
        }
        let name = sim.interner().resolve(id);
        let color = state
            .match_state
            .match_presentation
            .house_color_map()
            .get(name)
            .map_or([128; 3], |&index| {
                crate::render::palette_light::house_color_rgb(
                    &rt.resources.rules.house_color_ramps,
                    index,
                )
            });
        let colour_index = state
            .match_state
            .match_presentation
            .house_color_map()
            .get(name)
            .map_or(0, |c| usize::from(c.0));
        let colour_scheme = rt
            .resources
            .rules
            .color_schemes
            .get(colour_index)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        rows.push(menu::HouseRow {
            index: index as u8,
            control,
            country,
            color,
            mine: Some(id) == current,
            kind: sim.house_control(id).unwrap_or(HouseControl::Nobody),
            senders: senders.clone(),
            side: house.side_index().clamp(0, 2) as u8,
            colour_index,
            colour_scheme,
        });
    }
    // A removed House has no row left to clear its change.
    let tick = sim.session().tick();
    w.menu.pending.retain(|(_, _, sent)| tick < sent + 75);
    w.menu.houses = rows;
    w.menu.my_sender = match &w.online {
        Some(online) => online.my_sender(),
        None => 0,
    };
    w.menu.players = players;
}

/// The warp menu's word for a stock AI level: the game's own menus call
/// Hard "Brutal".
pub(super) fn ai_label(d: crate::sim::house_state::HouseDifficulty) -> String {
    use crate::sim::house_state::HouseDifficulty as D;
    let word = match d {
        D::Easy => "Easy",
        D::Normal => "Normal",
        D::Hard => "Brutal",
    };
    text::tf("AI ({level})", &[("level", &text::t(word))])
}

/// Who plays a House, as the warp menu's tiles say it.
fn control_label(
    sim: &crate::sim::world::Simulation,
    control: crate::sim::house_control::HouseControl,
    senders: &[i8],
    players: &[(i8, String)],
) -> String {
    use crate::sim::house_control::HouseControl;
    match control {
        HouseControl::Players if sim.session().game_mode().is_network() => senders
            .iter()
            .map(|&sender| {
                players
                    .iter()
                    .find(|(s, _)| *s == sender)
                    .map_or(text::tf("player {n}", &[("n", &sender)]), |(_, n)| {
                        n.clone()
                    })
            })
            .collect::<Vec<_>>()
            .join(", "),
        HouseControl::Players => "You".to_owned(),
        HouseControl::Nobody => text::t("Nobody"),
        HouseControl::StockAi(d) => ai_label(d),
        HouseControl::Bot(kind) => text::tf("{title} bot", &[("title", &crate::sim::bot::info(kind).title)]),
        HouseControl::Remove => text::t("Leaving"),
    }
}

/// Mutes music and effects (standby, and A after the take-over).
fn silence(state: &mut AppState) {
    if let Some(player) = state.audio.music_player.as_mut() {
        player.set_focus_output_active(false);
    }
    if let Some(player) = state.audio.sfx_player.as_mut() {
        player.set_focus_output_active(false);
    }
}

/// B: show the window in the common display mode, take sound and input,
/// unpause.
fn take_over(state: &mut AppState, w: &mut Warp) {
    log::info!("Warpzone standby: taking over");
    w.hold = false;
    let fullscreen = common_display(w.api) != "windowed";
    state.settings.follow_full_screen(fullscreen);
    state.renderer.gpu.present_to_window();
    let window = state.platform.window.clone();
    window.set_visible(true);
    if fullscreen {
        window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
    }
    window.focus_window();
    if let Some(player) = state.audio.music_player.as_mut() {
        player.set_focus_output_active(true);
    }
    if let Some(player) = state.audio.sfx_player.as_mut() {
        player.set_focus_output_active(true);
    }
    state.platform.frame_pacer.reset_for_immediate_frame();
    window.request_redraw();
}

/// The Warpzone launcher's language (`language` of the common settings, such
/// as `de` or `zh-Hans`), or `None` without libwarpzone or when it is "auto"
/// (then VERA follows the system, as the launcher does).
pub(crate) fn launcher_language() -> Option<String> {
    let api = ffi::api()?;
    let json = ffi::buffered(|buf, cap| unsafe { (api.wz_settings_json)(buf, cap) });
    let tag = serde_json::from_str::<serde_json::Value>(&json)
        .ok()?
        .get("language")?
        .as_str()?
        .trim()
        .to_owned();
    (!tag.is_empty() && !tag.eq_ignore_ascii_case("auto")).then_some(tag)
}

/// `display` of the common settings: "borderless", "fullscreen", "windowed".
fn common_display(api: &Api) -> String {
    let json = ffi::buffered(|buf, cap| unsafe { (api.wz_settings_json)(buf, cap) });
    serde_json::from_str::<serde_json::Value>(&json)
        .ok()
        .and_then(|v| v.get("display")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| "borderless".into())
}

/// A (single player): the other game took over. Hide, go silent, save, exit.
fn leave(state: &mut AppState, w: &mut Warp, out: Outgoing) {
    log::info!("Warpzone: {} took over; saving", out.to);
    state.platform.window.set_visible(false);
    silence(state);
    // SAFETY: a live outgoing handle; freed by wz_warp_out_done.
    unsafe { (w.api.wz_warp_out_saving)(out.ptr, c("").as_ptr(), -1.0) };
    save_for_later(state, w, &out.to_name);
    unsafe { (w.api.wz_warp_out_done)(out.ptr) };
}

/// A player save of the running match under `description`.
fn save_game(
    state: &mut AppState,
    description: &str,
) -> Result<PathBuf, crate::app::persistence::commands::SaveCommandError> {
    crate::app::persistence::commands::save_game(
        &state.platform,
        &state.renderer,
        state.frontend.chrome.screen(),
        &mut state.match_state,
        &state.persistence,
        &state.settings,
        &state.audio,
        &state.diag,
        &state.process_assets,
        description,
        None,
    )
}

fn write_save(state: &mut AppState) -> Option<PathBuf> {
    if *state.frontend.chrome.screen() != GameScreen::InGame || !state.match_state.sim_runtime.is_installed()
    {
        return None;
    }
    let map = state
        .match_state
        .sim_runtime
        .runtime()
        .map(|rt| rt.simulation.session().map_name().to_owned())
        .unwrap_or_default();
    match save_game(state, &format!("Warp {map}")) {
        Ok(path) => Some(warp_state::keep_save(
            std::path::absolute(&path).unwrap_or(path),
        )),
        Err(error) => {
            log::error!("Warpzone: saving failed: {error}");
            fault::report("Warp save failed".into(), format!("{error}"));
            None
        }
    }
}

/// Writes the single-player match into the warp save.
fn save_for_later(state: &mut AppState, w: &mut Warp, why: &str) {
    if let Some(path) = write_save(state) {
        log::info!("Warpzone: saved ({why}) to {}", path.display());
        w.state.set_save(path);
    }
}

/// Held Q: leave the match for the game's main menu. A warp match is kept
/// in the warp save first (the next warp start resumes it); an online one
/// is left (the others keep the House under their `departed` control).
/// From then on the process runs as an ordinary start.
fn quit_to_menu(state: &mut AppState, w: &mut Warp) {
    if w.online.is_none() && !w.menus {
        save_for_later(state, w, "quit to menu");
    }
    if let Some(online) = w.online.take() {
        online.close();
    }
    log::info!("Warpzone: quit to the main menu");
    leave_match(state);
    w.menus = true;
    w.was_in_game = false;
    // The main menu itself, not the skirmish setup a skirmish returns to.
    state.frontend.chrome.set_shell_route(crate::app::shell_route::ShellRoute::MainMenu);
    crate::app::App::return_to_main_menu(state);
}

/// Change mode's Enter (offline): a new warp match with these settings in
/// place of the running one, whose warp save goes.
fn new_match(state: &mut AppState, w: &mut Warp, settings: warp_state::Settings) {
    w.state.set_settings(settings.clone());
    w.state.clear_save();
    if settings.local_players > 1 {
        log::info!(
            "Warpzone: splitscreen match, {} players",
            settings.local_players
        );
        crate::app::App::retire_running_scenario(state);
        leave_match(state);
        let name = w.state.player_name().to_owned();
        if let Err(error) = split::start(state, &settings, &name) {
            log::warn!("Warpzone: splitscreen failed: {error:#}");
            w.menu.notice = Some((format!("Splitscreen: {error:#}"), Instant::now()));
            crate::app::App::return_to_main_menu(state);
            w.menus = true;
            return;
        }
        w.menus = false;
        w.was_in_game = false;
        return;
    }
    let request = w
        .state
        .write_spawn_file()
        .and_then(|path| crate::app::frontend::spawn_ini::SpawnRequest::read(&path));
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            w.menu.notice = Some((format!("New match: {error:#}"), Instant::now()));
            return;
        }
    };
    log::info!("Warpzone: new match with the changed mode");
    crate::app::App::retire_running_scenario(state);
    leave_match(state);
    if let Err(error) = crate::app::App::start_spawn_session(state, request) {
        log::warn!("Warpzone: new match failed: {error:#}");
        w.menu.notice = Some((format!("New match: {error:#}"), Instant::now()));
        crate::app::App::return_to_main_menu(state);
        w.menus = true;
        return;
    }
    // A warp match again: its end ends the session.
    w.menus = false;
    w.was_in_game = false;
}

/// Drops the match's network side and its launcher hand-off, so the shell
/// that follows is the game's own (no spawn quit, no lobby return).
fn leave_match(state: &mut AppState) {
    state.match_state.live_network = None;
    crate::app::lan_service::close(
        &mut state.match_state.lan_service,
        state.match_state.live_network.as_mut(),
        &state.match_state.session,
        &state.frontend.multiplayer_shell_runtime.local_participant().name,
    );
    state.match_state.lan_service = None;
    state.match_state.session.leave_network();
    state.external_launch.end_external();
}

/// Writes this machine's save of the online match.
fn save_online(state: &mut AppState, warp: &mut WarpState, mut save: warp_state::OnlineSave) {
    if let Some(path) = write_save(state) {
        log::info!(
            "Warpzone online: saved match {} at frame {} to {}",
            save.match_id,
            save.frame,
            path.display()
        );
        save.save = path;
        warp.set_online_save(save);
    }
}

/// A (single player): the player picked another game.
fn begin_switch(state: &mut AppState, w: &mut Warp, to: String, to_name: String) {
    let players: Vec<HandoffPlayer> = w
        .players
        .iter()
        .enumerate()
        .map(|(seat, account)| HandoffPlayer {
            account: account.clone(),
            device: "keyboard".into(),
            seat: seat as u32,
        })
        .collect();
    let players = serde_json::to_string(&players).expect("json");
    let inputs = w.menu.handover_out();
    let api = w.api;
    // SAFETY: C strings outlive the calls.
    let seamless = unsafe { (api.wz_warp_seamless_supported)(c(&to).as_ptr()) } == 1;
    if seamless {
        let out = ffi::warp_out_begin(api, &to, &players, "null", None, &inputs);
        if !out.is_null() {
            log::info!("Warpzone: seamless switch to {to} started");
            w.outgoing = Some(Outgoing {
                ptr: out,
                to,
                to_name,
            });
            return;
        }
        log::warn!(
            "Warpzone: seamless switch to {to} impossible: {}",
            ffi::last_error(api)
        );
    }
    // The classic switch: save, hand over, exit.
    save_for_later(state, w, &to_name);
    let result = ffi::warp_switch(api, &to, &players, "null", &inputs);
    if result == 0 {
        log::info!("Warpzone: switched to {to}");
        log::logger().flush();
        std::process::exit(0);
    }
    let error = ffi::last_error(api);
    log::warn!("Warpzone: switch to {to} failed: {error}");
    w.menu.notice = Some((format!("{to_name}: {error}"), Instant::now()));
}

/// Window events: everything is swallowed in standby and while leaving; in
/// warp mode Escape opens the warp menu, which then takes keyboard and mouse.
pub(crate) fn window_event(state: &mut AppState, event: &winit::event::WindowEvent) -> bool {
    use winit::event::WindowEvent as E;
    if !flags().active {
        return false;
    }
    let in_game = *state.frontend.chrome.screen() == GameScreen::InGame;
    let window = state.platform.window.clone();
    with(|w| {
        if w.standby.is_some() || w.online.as_ref().is_some_and(online::Online::hidden) {
            return !matches!(
                event,
                E::CloseRequested | E::Resized(_) | E::ScaleFactorChanged { .. }
            );
        }
        match event {
            E::KeyboardInput { event, .. } if in_game && w.outgoing.is_none() => {
                // Android's Back (touch has no Escape) is the warp menu's Escape.
                let back = event.logical_key
                    == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack);
                let code = match event.physical_key {
                    winit::keyboard::PhysicalKey::Code(code) if !back => code,
                    _ if back => winit::keyboard::KeyCode::Escape,
                    _ => return w.menu.is_open(),
                };
                w.menu.pad_hints = false;
                let text = event.text.as_ref().map(|t| t.to_string());
                key_in(
                    w,
                    state,
                    code,
                    event.state.is_pressed(),
                    event.repeat,
                    text.as_deref(),
                )
            }
            E::CursorMoved { position, .. } => {
                spectate::cursor(position.x as f32, position.y as f32);
                POINTER.with(|p| p.set((position.x as f32, position.y as f32)));
                w.menu.is_open()
            }
            E::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } if in_game && w.menu.is_open() => {
                // Window pixels to the frame's (the menu is drawn at frame size).
                let (fw, fh) = (
                    state.renderer.gpu.config().width as f32,
                    state.renderer.gpu.config().height as f32,
                );
                let (ww, wh) = state.renderer.gpu.window_size();
                let (x, y) = POINTER.with(std::cell::Cell::get);
                w.menu
                    .click(x * fw / (ww.max(1) as f32), y * fh / (wh.max(1) as f32));
                window.request_redraw();
                true
            }
            E::MouseWheel { delta, .. } if in_game && w.menu.is_open() => {
                let lines = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => *y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                w.menu.wheel(lines);
                window.request_redraw();
                true
            }
            E::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } if in_game && !w.menu.is_open() && spectate::click(state) => {
                window.request_redraw();
                true
            }
            E::MouseInput { .. } | E::MouseWheel { .. } => w.menu.is_open(),
            _ => false,
        }
    })
    .unwrap_or(false)
}

/// One key edge in a match while warp mode runs: the warp menu's keys, the
/// spectator keys and Escape. `true` when it was taken. The keyboard and the
/// pad (`gamepad`) both come here.
fn key_in(
    w: &mut Warp,
    state: &mut AppState,
    code: winit::keyboard::KeyCode,
    pressed: bool,
    repeat: bool,
    text: Option<&str>,
) -> bool {
    let single_player = state.match_state.live_network.is_none();
    let menu_open = state.match_state.menus.is_open();
    let window = state.platform.window.clone();
    if !w.menu.is_open() {
        // The kit's Esc = resume, also in the game's own options
        // menu the warp menu's O opens (gamemd's B5 has no cancel:
        // `InGameMenuState::on_escape`).
        if code == winit::keyboard::KeyCode::Escape
            && pressed
            && !repeat
            && state.match_state.menus.in_game_menu()
                == crate::ui::pause_menu::InGameMenuState::Menu
        {
            crate::app::menus_driver::resume_from_app(state);
            window.request_redraw();
            return true;
        }
        if pressed && !repeat && spectate::key(state, code) {
            window.request_redraw();
            return true;
        }
        if code == winit::keyboard::KeyCode::Escape
            && pressed
            && state.match_state.skip_ahead.is_some()
        {
            state.match_state.skip_ahead = None;
            return true;
        }
        if code == winit::keyboard::KeyCode::Escape && pressed && !repeat && !menu_open {
            let remote = w
                .online
                .as_ref()
                .and_then(online::Online::remote_playable_json);
            w.menu.open(single_player, remote, None);
            window.request_redraw();
            return true;
        }
        return false;
    }
    w.menu.key(code, pressed, repeat, text);
    window.request_redraw();
    true
}

/// *(pad)* The warp menu is open: the pad drives it.
pub(crate) fn menu_open() -> bool {
    flags().active && with(|w| w.menu.is_open()).unwrap_or(false)
}

/// *(pad)* START in a match: what Escape does in warp mode. `false` when warp
/// mode is off (the game's own Escape then).
pub(crate) fn pad_escape(state: &mut AppState) -> bool {
    if !flags().active || *state.frontend.chrome.screen() != GameScreen::InGame {
        return false;
    }
    with(|w| {
        if w.standby.is_some() || w.outgoing.is_some() {
            return true;
        }
        key_in(
            w,
            state,
            winit::keyboard::KeyCode::Escape,
            true,
            false,
            None,
        )
    })
    .unwrap_or(false)
}

/// *(pad)* A button edge while the warp menu is open (the merged pads, as
/// the keyboard's spare controller).
pub(crate) fn pad_menu(state: &mut AppState, button: gamepad::Button, pressed: bool) {
    let _ = state;
    with(|w| {
        w.menu.pad_hints = true;
        w.menu.pad_button("pad", button, pressed);
    });
}

/// *(pad)* Every controller's state while the warp menu or "Who plays?" is
/// open: each one drives its own cursor. `pads`: (device id, name, frame).
pub(crate) fn pad_frames(
    state: &mut AppState,
    pads: &[(String, String, gamepad::Frame)],
    route: bool,
) {
    use gamepad::Button as B;
    with(|w| {
        if *state.frontend.chrome.screen() == GameScreen::InGame {
            menu_pads(w, pads);
        }
        for (device, _, frame) in pads {
            let before = PAD_FRAMES
                .with_borrow(|m| m.get(device).copied())
                .unwrap_or_default();
            if !route {
                PAD_FRAMES.with_borrow_mut(|m| m.insert(device.clone(), *frame));
                continue;
            }
            for b in [
                B::A,
                B::B,
                B::X,
                B::Y,
                B::LB,
                B::RB,
                B::LT,
                B::RT,
                B::View,
                B::Start,
                B::L3,
                B::R3,
                B::Up,
                B::Down,
                B::Left,
                B::Right,
            ] {
                let (now, was) = (frame.pressed(b), before.pressed(b));
                if now != was {
                    w.menu.pad_hints = true;
                    w.menu.pad_button(device, b, now);
                }
            }
            if frame.left != before.left {
                w.menu.pad_stick(device, true, frame.left.0, frame.left.1);
            }
            if frame.right != before.right {
                w.menu
                    .pad_stick(device, false, frame.right.0, frame.right.1);
            }
            PAD_FRAMES.with_borrow_mut(|m| m.insert(device.clone(), *frame));
        }
    });
    state.platform.window.request_redraw();
}

/// Whether the pads go to the warp menu (or "Who plays?") one by one.
pub(crate) fn menu_takes_pads() -> bool {
    flags().active && with(|w| w.menu.is_open()).unwrap_or(false)
}

/// This machine's controllers changed: plugged in → "Who plays?" for an
/// unanswered one; pulled out → the menu opens on the Players tab (§4).
fn menu_pads(w: &mut Warp, pads: &[(String, String, gamepad::Frame)]) {
    let known: Vec<String> = w
        .menu
        .local
        .iter()
        .filter(|i| i.pad && i.connected)
        .map(|i| i.device.clone())
        .collect();
    let now: Vec<&String> = pads.iter().map(|(d, _, _)| d).collect();
    if known.len() == now.len() && known.iter().all(|k| now.contains(&k)) {
        return;
    }
    let first = !PADS_SEEN.with(std::cell::Cell::get);
    PADS_SEEN.with(|s| s.set(true));
    let mut new = Vec::new();
    for (device, name, _) in pads {
        if let Some(i) = w.menu.local.iter_mut().find(|i| &i.device == device) {
            if !i.connected {
                i.connected = true;
            }
            continue;
        }
        let key = controller_key(device);
        let remembered =
            w.menu
                .handover
                .iter()
                .find(|h| h.key == key)
                .map(|h| match h.plays.as_str() {
                    "account" => h.account.clone().map(ui::who_plays::Pick::Account),
                    "guest" => Some(ui::who_plays::Pick::Guest(None)),
                    _ => None,
                });
        let stored = remembered.clone().or_else(|| controller_holder(&key));
        let answered = remembered.is_some() || stored.is_some();
        let n = w.menu.local.iter().filter(|i| i.pad).count() + 1;
        w.menu.local.push(menu::LocalInput {
            device: device.clone(),
            key: key.clone(),
            label: {
                let _ = name;
                text::tf("Controller {n}", &[("n", &n)])
            },
            pad: true,
            pick: stored.flatten(),
            answered: remembered.is_some(),
            connected: true,
        });
        if !answered || first {
            new.push(key);
        }
    }
    let mut lost = false;
    for i in w.menu.local.iter_mut().filter(|i| i.pad && i.connected) {
        if !now.contains(&&i.device) {
            i.connected = false;
            lost = true;
        }
    }
    let pads_on = w.menu.local.iter().filter(|i| i.pad && i.connected).count();
    let handed = w
        .menu
        .local
        .iter()
        .filter(|i| i.pad && i.connected)
        .all(|i| i.answered);
    if first {
        // The start: two or more controllers are asked once, unless the
        // hand-over answered all of them.
        if pads_on >= 2 && !handed {
            w.menu.ask_who(None, text::t("Game start"));
        }
    } else if !new.is_empty() {
        let unanswered: Vec<String> = new
            .into_iter()
            .filter(|k| !w.menu.local.iter().any(|i| &i.key == k && i.answered))
            .collect();
        if !unanswered.is_empty() {
            w.menu.ask_who(Some(unanswered), text::t("New controller"));
        }
    }
    if lost && !w.menu.is_open() {
        w.menu.open(true, None, Some("players"));
    }
}

/// A controller's stable key (`controllers.json`): its model (SDL GUID).
fn controller_key(device: &str) -> String {
    let guid = device
        .strip_prefix("pad:")
        .and_then(|d| d.split('#').next())
        .unwrap_or(device);
    ffi::ui_api()
        .map(|api| {
            ffi::buffered(|buf, cap| unsafe {
                (api.wz_controller_key)(c(guid).as_ptr(), std::ptr::null(), buf, cap)
            })
        })
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| format!("pad:{guid}"))
}

/// Who this device remembers for a controller.
fn controller_holder(key: &str) -> Option<Option<ui::who_plays::Pick>> {
    let api = ffi::ui_api()?;
    let json = ffi::buffered(|buf, cap| unsafe {
        (api.wz_controller_holder_json)(c(key).as_ptr(), buf, cap)
    });
    let v: serde_json::Value = serde_json::from_str(&json).ok()?;
    match &v {
        serde_json::Value::Object(m) if m.contains_key("account") => Some(Some(
            ui::who_plays::Pick::Account(m["account"].as_str()?.to_owned()),
        )),
        serde_json::Value::String(s) if s == "guest" => {
            Some(Some(ui::who_plays::Pick::Guest(None)))
        }
        serde_json::Value::String(s) if s == "nobody" => Some(None),
        _ => None,
    }
}

/// The menu's start: this machine's accounts and keyboard, the hand-over.
fn init_menu(w: &mut Warp, launch: &LaunchJson) {
    w.menu.settings = w.state.settings();
    w.menu.main_account = w
        .players
        .first()
        .cloned()
        .unwrap_or_else(|| "primary".into());
    let list = ffi::owned(w.api, unsafe { (w.api.wz_accounts_list)() }).unwrap_or_default();
    let accounts: Vec<serde_json::Value> = serde_json::from_str(&list).unwrap_or_default();
    w.menu.accounts = accounts
        .iter()
        .filter_map(|a| {
            let id = a["id"].as_str()?.to_owned();
            let name = a["username"]
                .as_str()
                .or(a["pending_name"].as_str())
                .unwrap_or(&id)
                .to_owned();
            Some((id, name))
        })
        .collect();
    w.menu.local = vec![menu::LocalInput {
        device: "keyboard".into(),
        key: "keyboard".into(),
        label: "Keyboard + mouse".into(),
        pad: false,
        pick: Some(ui::who_plays::Pick::Account(w.menu.main_account.clone())),
        answered: true,
        connected: true,
    }];
    // The hand-over: the inputs answered before this game (the hand-off's,
    // else the launcher's; libwarpzone 0.3.46 `wz_warp_launch_json`).
    let inputs = launch.inputs.clone();
    if !inputs.is_empty() {
        log::info!("Warpzone: {} inputs handed over", inputs.len());
    }
    w.menu.handover = inputs;
}

/// The warp menu's Save (by hand, or automatically before what follows).
fn menu_save(
    state: &mut AppState,
    w: &mut Warp,
    name: Option<String>,
    auto: Option<serde_json::Value>,
) {
    if *state.frontend.chrome.screen() != GameScreen::InGame {
        return;
    }
    let label = name.clone().unwrap_or_else(|| "Warp menu".into());
    let path = match save_game(state, &label) {
        Ok(p) => p,
        Err(error) => {
            log::warn!("Warpzone: menu save failed: {error}");
            w.menu.notice = Some((format!("{error}"), Instant::now()));
            return;
        }
    };
    let bytes = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    let entry = w.menu.save_entry(name, auto.clone());
    if let Some(h) = w.menu.host.as_mut()
        && h.saves_add(&entry, &bytes).is_some()
        && auto.is_none()
    {
        h.toast(&text::t("Saved"));
    }
}

/// Loads a save of the warp menu's list (the current state saved first by the kit).
fn menu_load(state: &mut AppState, w: &mut Warp, id: &str) {
    let Some(bytes) = w.menu.host.as_ref().and_then(|h| h.saves_read(id)) else {
        w.menu.notice = Some((text::t("That save cannot be read"), Instant::now()));
        return;
    };
    let dir = state.persistence.repository.directory().to_owned();
    let path = dir.join("warp-menu-load.sav");
    if let Err(error) = std::fs::write(&path, bytes) {
        w.menu.notice = Some((format!("{error}"), Instant::now()));
        return;
    }
    crate::app::persistence::commands::request_saved_game_load(
        &state.platform,
        &mut state.persistence,
        path,
    );
}

/// *(pad)* Which input the warp menu's hints show.
pub(crate) fn set_pad_hints(pad: bool) {
    with(|w| w.menu.pad_hints = pad);
}

/// The window panels over the match: the open warp menu alone (over the
/// dimmed match), else the spectator's statistics and the profiler, stacked
/// down the battlefield's left edge below upstream's Performance Stats panel
/// (Jan, 2026-11-11: nothing may cover anything else there). The match's
/// messages start below the stack ([`panels_bottom`]).
pub(crate) fn overlay_panels(
    state: &AppState,
    width: f32,
    height: f32,
) -> Vec<panel_overlay::OverlayPanel> {
    let font = &state.renderer.bit_font;
    ui::skin::load(state.process_assets.manager());
    let menu = with(|w| {
        if w.standby.is_some() || w.outgoing.is_some() {
            return (None, false);
        }
        let _ = font;
        (w.menu.panel(width, height), true)
    });
    let panels = match menu {
        Some((Some(menu), _)) => return vec![menu],
        Some((None, false)) => Vec::new(),
        _ => {
            let (field_top, scale) = battlefield_top(state);
            let perf = state.renderer.performance_overlay.message_top();
            let mut top = if perf > 0 {
                field_top + perf as f32 * scale
            } else {
                0.0
            };
            let mut panels = Vec::new();
            for make in [spectate::panel, profiler::panel] {
                if let Some(panel) = make(state, font, top, height) {
                    top = panel_bottom(&panel).max(top) + 4.0;
                    panels.push(panel);
                }
            }
            panels
        }
    };
    // The original sidebar's touch controls, over everything but the warp
    // menu; they do not push the messages down.
    let touch = touch_ui::panels(state, width, height);
    let bottom = panels.iter().map(panel_bottom).fold(0.0, f32::max);
    PANELS_BOTTOM.with(|b| b.set(bottom));
    let mut panels = panels;
    panels.extend(touch);
    panels
}

thread_local! {
    static PANELS_BOTTOM: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// The lowest window pixel the warp panels drawn last frame covered (0: none).
pub(crate) fn panels_bottom_px() -> f32 {
    PANELS_BOTTOM.with(std::cell::Cell::get)
}

/// The lowest window pixel the last drawn warp panels covered (0: none).
fn panel_bottom(panel: &panel_overlay::OverlayPanel) -> f32 {
    let quads = panel
        .quads
        .iter()
        .chain(&panel.over_quads)
        .map(|q| q.y + q.h);
    let images = panel.images.iter().map(|i| i.y + i.h);
    quads.chain(images).fold(0.0, f32::max)
}

/// The battlefield's top in window pixels and window pixels per frame pixel
/// (as upstream's `performance_overlay::match_panel` places its panel).
fn battlefield_top(state: &AppState) -> (f32, f32) {
    let (_, y, _, _) = crate::app::input::camera::tactical_viewport_px(
        &state.platform,
        &state.renderer,
        state.frontend.chrome.screen(),
        state.match_state.match_presentation.sidebar_layout_spec(),
        &state.settings,
    );
    battlefield_top_at(y, state.renderer.tactical_zoom(state.frontend.chrome.screen()))
}

/// [`battlefield_top`] from the tactical viewport's top (frame pixels) and
/// the match zoom.
fn battlefield_top_at(
    tactical_y: u32,
    zoom: Option<crate::ui::main_menu_dialogs::options::ZoomGeometry>,
) -> (f32, f32) {
    let (scale, (_, top)) = zoom.map_or((1.0, (0, 0)), |zoom| {
        (zoom.percent as f32 / 100.0, zoom.origin)
    });
    (top as f32 + tactical_y as f32 * scale, scale)
}

/// Where the match's message list may start, in frame pixels below the
/// battlefield's top: under the warp panels drawn last frame (0: none).
pub(crate) fn panels_message_top(
    tactical_y: u32,
    zoom: Option<crate::ui::main_menu_dialogs::options::ZoomGeometry>,
) -> i32 {
    let bottom = PANELS_BOTTOM.with(std::cell::Cell::get);
    if bottom <= 0.0 {
        return 0;
    }
    let (top, scale) = battlefield_top_at(tactical_y, zoom);
    ((bottom - top) / scale.max(0.01) + 8.0).ceil().max(0.0) as i32
}

/// The line drawn over the match: the warp menu, a switch's progress, the
/// online session's state, or the previous game's saving after a take-over.
pub(crate) fn overlay_text() -> Option<String> {
    with(|w| {
        if w.standby.is_some() {
            return None;
        }
        if let Some(out) = &w.outgoing {
            let line = ffi::buffered(|buf, cap| unsafe {
                (w.api.wz_warp_out_status_line)(out.ptr, buf, cap)
            });
            return (!line.is_empty()).then_some(line);
        }
        if w.menu.is_open() {
            return None;
        }
        if let Some((text, since)) = &w.menu.notice
            && since.elapsed() < Duration::from_secs(6)
        {
            return Some(text.clone());
        }
        let skip = w.skip_line.as_ref().filter(|l| !l.is_empty());
        if let Some(line) = skip {
            return Some(line.clone());
        }
        if let Some(line) = w.online.as_ref().and_then(online::Online::status_line) {
            return Some(line);
        }
        if let Some(after) = &w.after {
            let line = ffi::buffered(|buf, cap| unsafe {
                (w.api.wz_warp_standby_status_line)(after.0, buf, cap)
            });
            if line.is_empty() {
                if w.after_seen {
                    // The previous game is done: stop asking.
                    let after = w.after.take().expect("after");
                    unsafe { (w.api.wz_warp_standby_free)(after.0) };
                }
                return None;
            }
            w.after_seen = true;
            return Some(line);
        }
        None
    })
    .flatten()
}

/// The app for a warp start: its launch file's match, or the menus (a save
/// or an online session follows once they are up).
pub fn app(
    boot: &Boot,
    options: crate::app::frontend::startup_options::RetailStartupOptions,
) -> Result<crate::app::App> {
    match boot {
        Boot::Spawn(path) => crate::app::App::new_spawn_at(path, options)
            .with_context(|| format!("warp launch file {}", path.display())),
        Boot::Resume(_) | Boot::Online => Ok(crate::app::App::new(options)),
    }
}

/// *(Warpzone fork)* A House added during the match
/// (`Command::AddHouse`) gets a player colour nobody wears yet, drawn from
/// its name and the match seed: every peer holds the same colour map (the launch's, and the
/// save's after a resume or resync) and so draws the same colour. All eight
/// taken: any of them.
pub(crate) fn colour_added_houses(state: &mut AppState) -> Option<Instant> {
    use crate::rules::house_colors::HouseColorIndex;
    let rt = state.match_state.sim_runtime.runtime()?;
    let sim = &rt.simulation;
    let mode =
        rules(state)?.skirmish_colors();
    let colors = state.match_state.match_presentation.colors_mut().house_color_map_mut();
    for &id in sim.houses().order() {
        let name = sim.interner().resolve(id);
        if colors.contains_key(name) || sim.houses().get(&id).is_none_or(|h| h.multiplay_passive())
        {
            continue;
        }
        let entries: Vec<HouseColorIndex> = (0..8)
            .map(|priority| HouseColorIndex(mode.entry_for_priority(priority) as u8))
            .collect();
        let free: Vec<HouseColorIndex> = entries
            .iter()
            .copied()
            .filter(|e| !colors.values().any(|c| c == e))
            .collect();
        let pool = if free.is_empty() { &entries } else { &free };
        let seed = sim.session().match_seed() as u32;
        let hash = name.bytes().fold(0x811C_9DC5u32 ^ seed, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        let color = pool[hash as usize % pool.len()];
        log::info!("Warpzone: added House {name} gets colour {}", color.0);
        colors.insert(name.to_owned(), color);
    }
    None
}
