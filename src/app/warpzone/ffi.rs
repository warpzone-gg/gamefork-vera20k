//! *(VERA, Warpzone fork)* libwarpzone, loaded at run time.
//!
//! The Warpzone release ships `libwarpzone.so` / `warpzone.dll` beside the
//! binary; a build without it simply has no Warpzone features. Only the calls
//! VERA uses are bound (declarations: `include/warpzone.h`, libwarpzone 0.3.24).
//! Every call is made from the app thread, as the library requires.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::sync::OnceLock;

pub(crate) type Peer = u32;

#[repr(C)]
pub(crate) struct Config {
    pub abi: u32,
    pub server: *const c_char,
    pub game: *const c_char,
    pub game_version: *const c_char,
    pub home: *const c_char,
    pub auto_join_matches: c_int,
}

#[repr(C)]
pub(crate) struct RawEvent {
    pub kind: c_int,
    pub peer: Peer,
    pub channel: u8,
    pub reliable: u8,
    pub data: *const u8,
    pub len: usize,
    pub json: *const c_char,
}

pub(crate) const EVENT_ROOM_HOSTED: c_int = 3;
pub(crate) const EVENT_ROOM_JOINED: c_int = 4;
pub(crate) const EVENT_PEER_JOINED: c_int = 8;
pub(crate) const EVENT_PEER_CONNECTED: c_int = 9;
pub(crate) const EVENT_PEER_DATA: c_int = 11;
pub(crate) const EVENT_PEER_LEFT: c_int = 12;
pub(crate) const EVENT_ROOM_CLOSED: c_int = 13;
pub(crate) const EVENT_KICKED: c_int = 14;
pub(crate) const EVENT_QUEUED: c_int = 16;
pub(crate) const EVENT_MATCH_FOUND: c_int = 17;
pub(crate) const EVENT_MATCH_FINISHED: c_int = 18;
pub(crate) const EVENT_MATCH_REPORTED: c_int = 19;
pub(crate) const EVENT_ERROR: c_int = 26;
pub(crate) const EVENT_SPECTATOR_JOINED: c_int = 27;
pub(crate) const EVENT_SPECTATOR_CONNECTED: c_int = 28;
pub(crate) const EVENT_SPECTATOR_LEFT: c_int = 29;

macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        api!(Api { $($name: fn($($arg),*) $(-> $ret)?;)* });
    };
    ($api:ident { $($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)* }) => {
        #[allow(non_snake_case)]
        pub(crate) struct $api {
            _lib: libloading::Library,
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }
        impl $api {
            fn load(lib: libloading::Library) -> Result<Self, libloading::Error> {
                // SAFETY: the signatures are those of warpzone.h; the symbols
                // live as long as `_lib`, which the struct keeps.
                unsafe {
                    $(let $name = *lib.get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(
                        concat!(stringify!($name), "\0").as_bytes())?;)*
                    Ok(Self { _lib: lib, $($name,)* })
                }
            }
        }
    };
}

type Out = c_void;
type Standby = c_void;
type Group = c_void;
pub(crate) type Client = c_void;

api! {
    wz_version: fn() -> *const c_char;
    wz_last_error: fn() -> *const c_char;
    wz_string_free: fn(*mut c_char);
    wz_create: fn(*const Config) -> *mut Client;
    wz_destroy: fn(*mut Client);
    wz_poll: fn(*mut Client);
    wz_next_event: fn(*mut Client, *mut RawEvent) -> c_int;
    wz_host: fn(*mut Client, *const c_char);
    wz_join: fn(*mut Client, *const c_char, *const c_char, *const c_char);
    wz_join_spectator: fn(*mut Client, *const c_char, *const c_char, *const c_char);
    wz_set_closed: fn(*mut Client, c_int);
    wz_leave: fn(*mut Client);
    wz_is_host: fn(*mut Client) -> c_int;
    wz_send: fn(*mut Client, Peer, u8, *const c_void, usize, c_int) -> c_int;
    wz_peer_name: fn(*mut Client, Peer, *mut c_char, usize) -> usize;
    wz_peer_account: fn(*mut Client, Peer) -> i64;
    wz_settings_json: fn(*mut c_char, usize) -> usize;
    wz_accounts_list: fn() -> *mut c_char;
    wz_accounts_save_dir: fn(*const c_char, *const c_char) -> *mut c_char;
    wz_accounts_adopt_legacy_saves: fn(*const c_char, *const c_char, *const c_char) -> c_int;
    wz_sync_get: fn(*const c_char, *const c_char, *const c_char) -> *mut c_char;
    wz_sync_set: fn(*const c_char, *const c_char, *const c_char, *const c_char, c_int) -> c_int;
    wz_warp_launch_json: fn(c_int, *const *const c_char, *mut c_char, usize) -> usize;
    wz_adopt_identity: fn(*const c_char) -> c_int;
    wz_adopt_players: fn(*const c_char) -> c_int;
    wz_warp_switchable_json: fn(*const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_warp_playable_json: fn(*mut c_char, usize) -> usize;
    wz_warp_switch: fn(*const c_char, *const c_char, *const c_char, *const c_char) -> c_int;
    wz_warp_player_set_key: fn(*const c_char, *mut c_char, usize) -> usize;
    wz_warp_seamless_declare: fn(*const c_char, *const c_char) -> c_int;
    wz_warp_seamless_supported: fn(*const c_char) -> c_int;
    wz_warp_out_begin: fn(*const c_char, *const c_char, *const c_char, *const c_char, *const c_char) -> *mut Out;
    wz_warp_out_poll: fn(*mut Out) -> c_int;
    wz_warp_out_error: fn(*const Out, *mut c_char, usize) -> usize;
    wz_warp_out_id: fn(*const Out, *mut c_char, usize) -> usize;
    wz_warp_out_take_over: fn(*mut Out);
    wz_warp_out_abort: fn(*mut Out, *const c_char);
    wz_warp_out_saving: fn(*mut Out, *const c_char, c_float);
    wz_warp_out_status_line: fn(*const Out, *mut c_char, usize) -> usize;
    wz_warp_out_done: fn(*mut Out);
    wz_warp_out_room_json: fn(*const Out, *mut c_char, usize) -> usize;
    wz_warp_out_room_message: fn(*mut Out, *const u8, usize) -> c_int;
    wz_warp_standby_open: fn(c_int, *const *const c_char, *const c_char) -> *mut Standby;
    wz_warp_standby_report: fn(*mut Standby, *const c_char, *const c_char, c_float) -> c_int;
    wz_warp_standby_previous_save_pending: fn(*const Standby) -> c_int;
    wz_warp_standby_ready: fn(*mut Standby);
    wz_warp_standby_fail: fn(*mut Standby, *const c_char);
    wz_warp_standby_poll: fn(*mut Standby) -> c_int;
    wz_warp_standby_abort_reason: fn(*const Standby, *mut c_char, usize) -> usize;
    wz_warp_standby_active: fn(*mut Standby);
    wz_warp_standby_status_line: fn(*const Standby, *mut c_char, usize) -> usize;
    wz_warp_standby_free: fn(*mut Standby);
    wz_warp_standby_hosts_room: fn(*const Standby) -> c_int;
    wz_warp_standby_room_json: fn(*const Standby, *mut c_char, usize) -> usize;
    wz_warp_standby_set_live_room: fn(*mut Standby, *const c_char, *const c_char, *const c_char) -> c_int;
    wz_warp_group_new: fn(*const c_char, *const c_char, *const c_char, *mut c_char, usize) -> *mut Group;
    wz_warp_group_id: fn(*const Group, *mut c_char, usize) -> usize;
    wz_warp_group_message: fn(*mut Group, *const c_char, *const u8, usize) -> c_int;
    wz_warp_group_local_ready: fn(*mut Group) -> c_int;
    wz_warp_group_peer_left: fn(*mut Group, *const c_char) -> c_int;
    wz_warp_group_go_json: fn(*const Group, *mut c_char, usize) -> usize;
    wz_warp_group_abort_json: fn(*mut Group, *const c_char, *mut c_char, usize) -> usize;
    wz_warp_group_status_line: fn(*const Group, *mut c_char, usize) -> usize;
    wz_warp_group_free: fn(*mut Group);
    wz_warp_group_send_room: fn(*mut Group, *const c_char, *const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_warp_ready_json: fn(*const c_char, c_int, *mut c_char, usize) -> usize;
}

/// The warp menu of libwarpzone 0.3.41 and later (docs/kit.md#the-warp-menu):
/// optional, so an older library still runs the rest.
pub(crate) type WarpUi = c_void;
pub(crate) type WarpSaves = c_void;

api!(UiApi {
    wz_warpui_new: fn(*const c_char) -> *mut WarpUi;
    wz_warpui_free: fn(*mut WarpUi);
    wz_warpui_set_json: fn(*mut WarpUi, *const c_char, *const c_char) -> c_int;
    wz_warpui_apply_option: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_open: fn(*mut WarpUi, i64, *const c_char) -> c_int;
    wz_warpui_is_open: fn(*mut WarpUi) -> c_int;
    wz_warpui_input: fn(*mut WarpUi, *const c_char, *const c_char, c_int) -> c_int;
    wz_warpui_click: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_type_text: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_backspace: fn(*mut WarpUi) -> c_int;
    wz_warpui_tick: fn(*mut WarpUi, u32) -> c_int;
    wz_warpui_toast: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_remap_press: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_remap_button: fn(*mut WarpUi, *const c_char) -> c_int;
    wz_warpui_show_main_switch: fn(*mut WarpUi, u32, *const c_char, c_int) -> c_int;
    wz_warpui_cards_focus: fn(*mut WarpUi, *const c_char, u32) -> c_int;
    wz_warpui_view_json: fn(*mut WarpUi, *mut c_char, usize) -> usize;
    wz_warpui_next_event: fn(*mut WarpUi, *mut c_char, usize) -> usize;
    wz_warpui_switch_list_json: fn(*const c_char, *const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_warpui_recent_json: fn(*const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_warpui_record_played_json: fn(*const c_char, *const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_warp_saves_open: fn(*const c_char) -> *mut WarpSaves;
    wz_warp_saves_free: fn(*mut WarpSaves);
    wz_warp_saves_list_json: fn(*mut WarpSaves, *mut c_char, usize) -> usize;
    wz_warp_saves_add: fn(*mut WarpSaves, *const c_char, *const u8, usize, *mut c_char, usize) -> c_int;
    wz_warp_saves_read: fn(*mut WarpSaves, *const c_char, *mut u8, usize) -> i64;
    wz_warp_saves_rename: fn(*mut WarpSaves, *const c_char, *const c_char) -> c_int;
    wz_warp_saves_delete: fn(*mut WarpSaves, *const c_char) -> c_int;
    wz_controller_key: fn(*const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_controller_holder_json: fn(*const c_char, *mut c_char, usize) -> usize;
    wz_controller_assign: fn(*const c_char, *const c_char, *const c_char) -> c_int;
    wz_controller_set_remap: fn(*const c_char, *const c_char) -> c_int;
    wz_i18n_text: fn(*const c_char, *const c_char, *mut c_char, usize) -> usize;
    wz_accounts_create: fn(*const c_char) -> *mut c_char;
    wz_accounts_link: fn(*const c_char, *const c_char) -> *mut c_char;
});

/// "Who plays?" and the input hand-over of libwarpzone 0.3.46 and later
/// (include/warpzone.h "Who plays? as one big controller"): optional, so an
/// older library still runs the rest, without "Who plays?".
pub(crate) type WhoPlaysHandle = c_void;

api!(WhoApi {
    wz_whoplays_new: fn(*const c_char, *const c_char, *const c_char) -> *mut WhoPlaysHandle;
    wz_whoplays_free: fn(*mut WhoPlaysHandle);
    wz_whoplays_press: fn(*mut WhoPlaysHandle, *const c_char, *const c_char) -> c_int;
    wz_whoplays_tick: fn(*mut WhoPlaysHandle, u32) -> c_int;
    wz_whoplays_choose: fn(*mut WhoPlaysHandle, *const c_char, *const c_char) -> c_int;
    wz_whoplays_add_account: fn(*mut WhoPlaysHandle, *const c_char) -> c_int;
    wz_whoplays_set_columns: fn(*mut WhoPlaysHandle, u32) -> c_int;
    wz_whoplays_type_text: fn(*mut WhoPlaysHandle, *const c_char, *const c_char) -> c_int;
    wz_whoplays_view_json: fn(*mut WhoPlaysHandle, *mut c_char, usize) -> usize;
    wz_whoplays_next_event: fn(*mut WhoPlaysHandle, *mut c_char, usize) -> usize;
    wz_whoplays_fit_list: fn(u32, c_float, c_float, c_float, *mut u32, *mut u32, *mut c_float);
    wz_whoplays_stick_button: fn(c_int, c_float, c_float, *mut c_char, usize) -> usize;
    wz_whoplays_spread_labels: fn(*const c_float, usize, c_float, c_float, c_float, *mut c_float);
    wz_warp_switch_with_inputs: fn(*const c_char, *const c_char, *const c_char, *const c_char, *const c_char) -> c_int;
    wz_warp_out_begin_with_inputs: fn(*const c_char, *const c_char, *const c_char, *const c_char, *const c_char, *const c_char) -> *mut c_void;
});

/// Replays and settings sync (libwarpzone 0.3.31 and later; include/warpzone.h
/// "replays" and "sync"): optional, so an older library still runs the rest.
pub(crate) type ReplayWriter = c_void;
pub(crate) type Replay = c_void;

#[repr(C)]
pub(crate) struct ReplayInput {
    pub seat: u32,
    pub data: *const u8,
    pub len: usize,
}

/// `wz_replay_game`: the callbacks run on this thread, inside the calls.
#[repr(C)]
pub(crate) struct ReplayGame {
    pub user: *mut c_void,
    pub snapshot: unsafe extern "C" fn(*mut c_void, *mut u8, usize) -> usize,
    pub restore: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> c_int,
    pub step: unsafe extern "C" fn(*mut c_void, u64, *const ReplayInput, usize),
    pub checksum: unsafe extern "C" fn(*mut c_void) -> u64,
    pub seats_changed: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
}

api!(DataApi {
    wz_replay_writer_create: fn(*const c_char, *const c_char, *const c_char, *const ReplayGame, *const c_void) -> *mut ReplayWriter;
    wz_replay_writer_input: fn(*mut ReplayWriter, u32, *const c_void, usize) -> c_int;
    wz_replay_writer_end_tick: fn(*mut ReplayWriter, *const ReplayGame, *const c_void) -> c_int;
    wz_replay_writer_finish: fn(*mut ReplayWriter) -> *mut c_char;
    wz_replay_open: fn(*const c_char) -> *mut Replay;
    wz_replay_close: fn(*mut Replay);
    wz_replay_header: fn(*mut Replay) -> *mut c_char;
    wz_replay_start: fn(*mut Replay, *const ReplayGame) -> c_int;
    wz_replay_step: fn(*mut Replay, *const ReplayGame) -> c_int;
    wz_replay_launch_json: fn(c_int, *const *const c_char, *mut c_char, usize) -> usize;
    wz_accounts_active: fn() -> *mut c_char;
    wz_sync_fetch: fn(*const c_char, *const c_char, *const c_char) -> *mut c_char;
    wz_sync_resolve: fn(*const c_char, *const c_char, *const c_char, *const c_char) -> c_int;
    wz_sync_flush: fn(*const c_char, *const c_char, *const c_char) -> *mut c_char;
});

/// Replays and sync, from the library [`api`] loaded.
pub(crate) fn data_api() -> Option<&'static DataApi> {
    static DATA: OnceLock<Option<DataApi>> = OnceLock::new();
    DATA.get_or_init(|| {
        api()?;
        let path = LOADED_FROM.get()?;
        // SAFETY: the library is loaded already; this only takes another handle.
        match unsafe { libloading::Library::new(path) }.map(DataApi::load) {
            Ok(Ok(data)) => Some(data),
            Ok(Err(error)) | Err(error) => {
                log::warn!("Warpzone: no replays/sync in {} ({error})", path.display());
                None
            }
        }
    })
    .as_ref()
}

static LOADED_FROM: OnceLock<std::path::PathBuf> = OnceLock::new();

// Ranked queues and achievements (include/warpzone.h "ladder & leaderboards",
// "friends and achievements"; achievements need libwarpzone 0.3.35 and
// later): optional, so an older library still runs the rest.
api!(KitApi {
    wz_queue: fn(*mut Client, *const c_char, *const c_char);
    wz_leave_queue: fn(*mut Client);
    wz_report_match: fn(*mut Client, *const c_char, *const c_char);
    wz_achievement_unlock: fn(*const c_char, *const c_char, *const c_char) -> c_int;
    wz_achievements_mute: fn(*const c_char, c_int);
});

// Mod sync (include/warpzone.h "mods"): a room's lockfile installed and
// activated before playing. Optional like the others.
api!(ModsApi {
    wz_sync_mods: fn(*mut Client, *const c_char);
});

pub(crate) const EVENT_MODS_SYNCED: c_int = 25;

/// The mod sync call, from the library [`api`] loaded.
pub(crate) fn mods_api() -> Option<&'static ModsApi> {
    static MODS: OnceLock<Option<ModsApi>> = OnceLock::new();
    MODS.get_or_init(|| {
        api()?;
        let path = LOADED_FROM.get()?;
        // SAFETY: the library is loaded already; this only takes another handle.
        match unsafe { libloading::Library::new(path) }.map(ModsApi::load) {
            Ok(Ok(mods)) => Some(mods),
            Ok(Err(error)) | Err(error) => {
                log::warn!("Warpzone: no mod sync in {} ({error})", path.display());
                None
            }
        }
    })
    .as_ref()
}

/// The ladder and achievement calls, from the library [`api`] loaded.
pub(crate) fn kit_api() -> Option<&'static KitApi> {
    static KIT: OnceLock<Option<KitApi>> = OnceLock::new();
    KIT.get_or_init(|| {
        api()?;
        let path = LOADED_FROM.get()?;
        // SAFETY: the library is loaded already; this only takes another handle.
        match unsafe { libloading::Library::new(path) }.map(KitApi::load) {
            Ok(Ok(kit)) => Some(kit),
            Ok(Err(error)) | Err(error) => {
                log::warn!("Warpzone: no ladder/achievements in {} ({error})", path.display());
                None
            }
        }
    })
    .as_ref()
}

/// The warp menu's functions, from the library [`api`] loaded.
pub(crate) fn ui_api() -> Option<&'static UiApi> {
    static UI: OnceLock<Option<UiApi>> = OnceLock::new();
    UI.get_or_init(|| {
        api()?;
        let path = LOADED_FROM.get()?;
        // SAFETY: the library is loaded already; this only takes another handle.
        match unsafe { libloading::Library::new(path) }.map(UiApi::load) {
            Ok(Ok(ui)) => Some(ui),
            Ok(Err(error)) | Err(error) => {
                log::warn!("Warpzone: no warp menu in {} ({error}); libwarpzone 0.3.41 or newer has it", path.display());
                None
            }
        }
    })
    .as_ref()
}

/// "Who plays?" and the input hand-over, from the library [`api`] loaded.
pub(crate) fn who_api() -> Option<&'static WhoApi> {
    static WHO: OnceLock<Option<WhoApi>> = OnceLock::new();
    WHO.get_or_init(|| {
        api()?;
        let path = LOADED_FROM.get()?;
        // SAFETY: the library is loaded already; this only takes another handle.
        match unsafe { libloading::Library::new(path) }.map(WhoApi::load) {
            Ok(Ok(who)) => Some(who),
            Ok(Err(error)) | Err(error) => {
                log::warn!("Warpzone: no \"Who plays?\" in {} ({error}); libwarpzone 0.3.46 or newer has it", path.display());
                None
            }
        }
    })
    .as_ref()
}

/// `wz_warp_out_begin`, handing this machine's answered inputs on
/// (`inputs`: the hand-over JSON) when the library can (0.3.46).
pub(crate) fn warp_out_begin(api: &Api, to: &str, players: &str, room: &str, switch: Option<&str>, inputs: &str) -> *mut c_void {
    let (from, to, players, room, inputs) = (c(super::GAME_ID), c(to), c(players), c(room), c(inputs));
    let switch = switch.map(c);
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe {
        match who_api() {
            Some(who) => (who.wz_warp_out_begin_with_inputs)(from.as_ptr(), to.as_ptr(), players.as_ptr(), room.as_ptr(), c_opt(switch.as_ref()), inputs.as_ptr()),
            None => (api.wz_warp_out_begin)(from.as_ptr(), to.as_ptr(), players.as_ptr(), room.as_ptr(), c_opt(switch.as_ref())),
        }
    }
}

/// `wz_warp_switch`, handing the answered inputs on as [`warp_out_begin`] does.
pub(crate) fn warp_switch(api: &Api, to: &str, players: &str, room: &str, inputs: &str) -> c_int {
    let (from, to, players, room, inputs) = (c(super::GAME_ID), c(to), c(players), c(room), c(inputs));
    // SAFETY: as above.
    unsafe {
        match who_api() {
            Some(who) => (who.wz_warp_switch_with_inputs)(from.as_ptr(), to.as_ptr(), players.as_ptr(), room.as_ptr(), inputs.as_ptr()),
            None => (api.wz_warp_switch)(from.as_ptr(), to.as_ptr(), players.as_ptr(), room.as_ptr()),
        }
    }
}

/// The library, or `None` when it is not installed beside the binary.
pub(crate) fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let file = if cfg!(windows) {
            "warpzone.dll"
        } else if cfg!(target_os = "macos") {
            "libwarpzone.dylib"
        } else {
            "libwarpzone.so"
        };
        let mut candidates = Vec::new();
        if let Some(path) = std::env::var_os("VERA_LIBWARPZONE") {
            candidates.push(std::path::PathBuf::from(path));
        }
        // Android: the app's own native-library folder, by name (the APK's
        // jniLibs; `current_exe` is the zygote's app_process there).
        if cfg!(target_os = "android") {
            candidates.push(std::path::PathBuf::from(file));
        }
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Into::into))
        {
            let dir: std::path::PathBuf = dir;
            candidates.push(dir.join(file));
        }
        for path in candidates {
            // SAFETY: loading libwarpzone runs only its Rust static
            // initialisers, which have no preconditions.
            match unsafe { libloading::Library::new(&path) }.map(Api::load) {
                Ok(Ok(api)) => {
                    log::info!("Warpzone: {} {}", path.display(), version(&api));
                    let _ = LOADED_FROM.set(path.clone());
                    return Some(api);
                }
                Ok(Err(error)) | Err(error) if path.exists() || cfg!(target_os = "android") => {
                    log::warn!("Warpzone: cannot use {}: {error}", path.display());
                }
                _ => {}
            }
        }
        None
    })
    .as_ref()
}

fn version(api: &Api) -> String {
    // SAFETY: a static NUL-terminated string.
    unsafe { CStr::from_ptr((api.wz_version)()) }
        .to_string_lossy()
        .into_owned()
}

/// A C string argument (interior NULs are dropped, never sent truncated).
pub(crate) fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("no NUL")
}

/// The library's last error on this thread.
pub(crate) fn last_error(api: &Api) -> String {
    // SAFETY: NULL or a NUL-terminated string owned by the library.
    let ptr = unsafe { (api.wz_last_error)() };
    if ptr.is_null() {
        return String::from("unknown error");
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

/// Calls a `size_t f(..., char *buf, size_t cap)` function, growing the
/// buffer when the answer did not fit.
pub(crate) fn buffered(mut call: impl FnMut(*mut c_char, usize) -> usize) -> String {
    let mut cap = 4096;
    loop {
        let mut buf = vec![0u8; cap];
        let len = call(buf.as_mut_ptr().cast(), cap);
        if len < cap {
            buf.truncate(len);
            return String::from_utf8_lossy(&buf).into_owned();
        }
        cap = len + 1;
    }
}

/// An optional C string argument: NULL for `None`.
pub(crate) fn c_opt(text: Option<&CString>) -> *const c_char {
    text.map_or(std::ptr::null(), |s| s.as_ptr())
}

/// Takes a library-allocated string.
pub(crate) fn owned(api: &Api, ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated string the library allocated for us.
    let text = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { (api.wz_string_free)(ptr) };
    Some(text)
}

/// The process arguments as C strings, for the launch parsers.
pub(crate) struct Argv {
    _owned: Vec<CString>,
    pub ptrs: Vec<*const c_char>,
}

/// *(Android)* The Warpzone launcher's `warpzone.args`: Android passes no
/// command line, so they follow the process arguments ([`Argv::from_env`]).
static EXTRA_ARGS: OnceLock<Vec<String>> = OnceLock::new();

pub(crate) fn set_extra_args(args: Vec<String>) {
    let _ = EXTRA_ARGS.set(args);
}

impl Argv {
    pub(crate) fn from_env() -> Self {
        let mut args: Vec<String> = std::env::args_os()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if let Some(extra) = EXTRA_ARGS.get().filter(|e| !e.is_empty()) {
            if args.is_empty() {
                args.push("vera20k".into());
            }
            args.extend(extra.iter().cloned());
        }
        let owned: Vec<CString> = args.iter().map(|a| c(a)).collect();
        let ptrs = owned.iter().map(|s| s.as_ptr()).collect();
        Self {
            _owned: owned,
            ptrs,
        }
    }

    pub(crate) fn argc(&self) -> c_int {
        self.ptrs.len() as c_int
    }
}
