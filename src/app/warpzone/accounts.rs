//! *(VERA, Warpzone fork)* Save data per Warpzone account
//! (libwarpzone 0.3.24, Warpzone `docs/integration.md` "Accounts per seat").
//!
//! The options, VERA.INI and the other profile files, savegames and the warp
//! state live in `wz_accounts_save_dir(<seat 1's account>, "vera20k")`; seat 1
//! is the first player of a warp hand-off or `--warpzone-players`, else the
//! machine's current player. Machine files stay in the machine's settings
//! folder: downloaded maps and caches, the remembered game folder, updates,
//! and VERA.INI's `[Video]` and `[Audio]` (display, resolution, volume), which
//! every account's VERA.INI takes from there at start and writes back.
//!
//! VERA has no in-game account picker, so the account is fixed for the life
//! of the process; a game switch or another launcher player starts a new one.

use std::ffi::{CString, c_char};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::ffi::{self, c, c_opt};
use crate::app::persistence::profile_file;
use crate::rules::ini_parser::IniFile;
use crate::util::config::PathsConfig;
use crate::util::ini_writer::replace_ini_section;

/// VERA.INI sections that belong to the machine, not the player.
pub(crate) const MACHINE_SECTIONS: [&str; 2] = ["Video", "Audio"];

/// Entries of the machine's settings folder that are not save data.
const MACHINE_ENTRIES: [&str; 6] = [
    "Maps",
    "NetworkMaps",
    "update",
    "logs",
    "warpzone-ra2-dir.txt",
    STAGING,
];

/// Where the old shared files are gathered for `wz_accounts_adopt_legacy_saves`.
const STAGING: &str = ".warpzone-legacy";

static MACHINE_DIR: OnceLock<PathBuf> = OnceLock::new();

/// At start, before anything loads a config: choose the account's folder.
/// Without libwarpzone nothing changes.
pub fn select_save_dir() {
    let Some(api) = ffi::api() else {
        return;
    };
    // The first seat with a local account (a guest's is empty), as the kit's
    // `HomeAccounts::primary_account`; an account not on this machine falls
    // back to the current player.
    let seat_one = seat_one(api);
    let game = c(super::GAME_ID);
    let save_dir = |id: Option<&CString>| {
        // SAFETY: NULL or a valid C string, and a valid C string.
        let dir = unsafe { (api.wz_accounts_save_dir)(c_opt(id), game.as_ptr()) };
        ffi::owned(api, dir).map(PathBuf::from)
    };
    let mut id = seat_one.as_deref().map(c);
    let mut dir = save_dir(id.as_ref());
    if dir.is_none() && id.is_some() {
        log::warn!(
            "Warpzone: no save folder for {seat_one:?}: {}",
            ffi::last_error(api)
        );
        id = None;
        dir = save_dir(None);
    }
    let Some(dir) = dir else {
        log::warn!("Warpzone: no save folder: {}", ffi::last_error(api));
        return;
    };
    let machine = crate::util::config::GameConfig::load()
        .map(|config| config.paths.settings_dir().to_owned())
        .or_else(|_| crate::util::config::default_settings_dir());
    if let Ok(machine) = machine {
        adopt_legacy(
            api,
            id.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            &dir,
            &machine,
        );
        let _ = MACHINE_DIR.set(machine);
    }
    log::info!(
        "Warpzone: save data of {} in {}",
        id.as_ref()
            .map_or("the current player".into(), |id| id.to_string_lossy()),
        dir.display()
    );
    // The account's options from the server before anything reads them.
    super::sync::set_account(id.as_ref().map(|id| id.to_string_lossy()).as_deref());
    super::sync::pull(&dir);
    crate::util::config::use_account_settings_dir(dir);
}

/// The first seat with a local account (a guest's is empty), as the kit's
/// `HomeAccounts::primary_account`.
fn seat_one(api: &ffi::Api) -> Option<String> {
    super::launch(api).and_then(|launch| {
        super::seat_order(&launch)
            .into_iter()
            .find(|account| !account.is_empty())
    })
}

/// A local account's username, else its name still to be claimed.
pub(crate) fn username(account: &str) -> Option<String> {
    let api = ffi::api()?;
    // SAFETY: no arguments; the string is ours to free.
    let json = ffi::owned(api, unsafe { (api.wz_accounts_list)() })?;
    let list: Vec<serde_json::Value> = serde_json::from_str(&json).ok()?;
    let entry = list
        .iter()
        .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(account))?;
    ["username", "pending_name"]
        .iter()
        .find_map(|k| entry.get(*k)?.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// The player name of the account this process plays as (the one whose save
/// folder [`select_save_dir`] chose): the menus' Handle takes it, so a
/// Warpzone player is called by their account name, not `[New Player]`.
pub(crate) fn player_name() -> Option<String> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        // Android never picks a save folder (`select_save_dir` is the desktop
        // start's): its player is seat 1's account, else the launcher's
        // adopted one, the current player.
        let account = super::sync::account().map(str::to_owned).or_else(|| {
            let api = ffi::api()?;
            seat_one(api).or_else(|| {
                let data = ffi::data_api()?;
                // SAFETY: no arguments; the string is ours to free.
                ffi::owned(api, unsafe { (data.wz_accounts_active)() })
            })
        });
        let name = account.as_deref().and_then(username);
        log::info!("Warpzone: player {account:?} is called {name:?}");
        name
    })
    .clone()
}

/// The launch arguments without `--warpzone-players <ids>`: the desktop
/// launcher names its current player on an ordinary start too, which only
/// [`select_save_dir`] reads.
pub fn without_player_args(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    let mut kept = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--warpzone-players" {
            args.next();
        } else if !arg.to_string_lossy().starts_with("--warpzone-players=") {
            kept.push(arg);
        }
    }
    kept
}

/// The first account gets a copy of what earlier versions kept for everybody:
/// the machine's settings folder (without its machine entries) and the
/// savegames of the game folder.
fn adopt_legacy(api: &ffi::Api, id: *const c_char, dir: &Path, machine: &Path) {
    let has_files = std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some());
    // `<home>/saves/.legacy/<game>`: the library's once-only marker. Seen,
    // the copy below would be thrown away.
    let adopted = dir
        .parent()
        .and_then(Path::parent)
        .is_some_and(|saves| saves.join(".legacy").join(super::GAME_ID).exists());
    if has_files || adopted {
        return;
    }
    let staging = machine.join(STAGING);
    let _ = std::fs::remove_dir_all(&staging);
    let mut gathered = copy_tree(machine, &staging, &MACHINE_ENTRIES);
    if let Ok(cwd) = std::env::current_dir()
        && cwd != machine
        && cwd.join("saves").is_dir()
    {
        gathered =
            gathered.and_then(|()| copy_tree(&cwd.join("saves"), &staging.join("saves"), &[]));
    }
    match gathered {
        Ok(()) => {
            let game = c(super::GAME_ID);
            let legacy = c(&staging.to_string_lossy());
            // SAFETY: NULL or a valid C string, and two valid C strings.
            let copied =
                unsafe { (api.wz_accounts_adopt_legacy_saves)(id, game.as_ptr(), legacy.as_ptr()) };
            match copied {
                1 => log::info!("Warpzone: earlier save data adopted into {}", dir.display()),
                0 => {}
                _ => log::warn!("Warpzone: adopting saves: {}", ffi::last_error(api)),
            }
        }
        Err(error) => log::warn!("Warpzone: gathering earlier save data: {error}"),
    }
    let _ = std::fs::remove_dir_all(&staging);
}

fn copy_tree(from: &Path, to: &Path, skip: &[&str]) -> std::io::Result<()> {
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(());
    };
    std::fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if skip
            .iter()
            .any(|s| name.to_string_lossy().eq_ignore_ascii_case(s))
        {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &to.join(&name), &[])?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// After the VERA.INI import, before its owners read it: the account's
/// VERA.INI takes the machine's display and sound sections.
pub(crate) fn take_machine_options(paths: &PathsConfig) {
    if paths.machine_settings_dir() == paths.settings_dir() {
        return;
    }
    let Ok(machine) = std::fs::read(profile_file::path(paths.machine_settings_dir())) else {
        return;
    };
    let account = profile_file::path(paths.settings_dir());
    let Ok(bytes) = std::fs::read(&account) else {
        return;
    };
    let merged = copy_sections(&machine, &bytes);
    if merged != bytes
        && let Err(error) = std::fs::write(&account, merged)
    {
        log::warn!(
            "Warpzone: display settings into {}: {error}",
            account.display()
        );
    }
}

/// Every VERA.INI write in the account's folder: its display and sound
/// sections go to the machine's VERA.INI too.
pub(crate) fn mirror_machine_options(directory: &Path, bytes: &[u8]) {
    if crate::util::config::account_settings_dir() == Some(directory) {
        super::sync::push(super::sync::VERA_INI, &super::sync::shared_ini(bytes));
    }
    let (Some(account), Some(machine)) = (
        crate::util::config::account_settings_dir(),
        MACHINE_DIR.get(),
    ) else {
        return;
    };
    if directory != account {
        return;
    }
    let path = profile_file::path(machine);
    let old = std::fs::read(&path).unwrap_or_default();
    let merged = copy_sections(bytes, &old);
    if merged != old
        && let Err(error) =
            std::fs::create_dir_all(machine).and_then(|()| std::fs::write(&path, merged))
    {
        log::warn!(
            "Warpzone: display settings into {}: {error}",
            path.display()
        );
    }
}

/// `into` with the machine sections that `from` has replaced by `from`'s.
pub(crate) fn copy_sections(from: &[u8], into: &[u8]) -> Vec<u8> {
    let Ok(ini) = IniFile::from_bytes(from) else {
        return into.to_vec();
    };
    let mut out = into.to_vec();
    for name in MACHINE_SECTIONS {
        if let Some(section) = ini.section(name) {
            out = replace_ini_section(&out, name, &section.raw_entries().collect::<Vec<_>>());
        }
    }
    out
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn only_display_and_sound_sections_cross_between_profiles() {
        let machine =
            b"[Video]\nScreenWidth=1920\n[Audio]\nSoundVolume=0.3\n[Options]\nGameSpeed=1\n";
        let account = b"[Options]\nGameSpeed=4\n[Video]\nScreenWidth=800\n";
        let merged = copy_sections(machine, account);
        let ini = IniFile::from_bytes(&merged).unwrap();
        assert_eq!(
            ini.section("Video").unwrap().read_int("ScreenWidth", 0),
            1920
        );
        assert_eq!(ini.section("Audio").unwrap().raw_entries().count(), 1);
        assert_eq!(ini.section("Options").unwrap().read_int("GameSpeed", 0), 4);
    }

    #[test]
    fn player_arguments_do_not_reach_the_launch_parser() {
        let args = [
            "-SPAWN",
            "--warpzone-players",
            "288308f2",
            "--warpzone-players=primary",
        ];
        let kept = without_player_args(args.into_iter().map(Into::into));
        assert_eq!(kept, ["-SPAWN"]);
    }

    #[test]
    fn legacy_gathering_leaves_machine_entries_out() {
        let root = std::env::temp_dir().join(format!("vera-wz-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("machine/Maps")).unwrap();
        std::fs::create_dir_all(root.join("machine/warpzone/saves")).unwrap();
        std::fs::write(root.join("machine/Maps/a.map"), b"map").unwrap();
        std::fs::write(root.join("machine/VERA.INI"), b"[Options]\n").unwrap();
        std::fs::write(root.join("machine/warpzone/saves/w.sav"), b"save").unwrap();
        std::fs::write(root.join("machine/warpzone-ra2-dir.txt"), b"/ra2").unwrap();
        copy_tree(
            &root.join("machine"),
            &root.join("staging"),
            &MACHINE_ENTRIES,
        )
        .unwrap();
        assert!(root.join("staging/VERA.INI").is_file());
        assert!(root.join("staging/warpzone/saves/w.sav").is_file());
        assert!(!root.join("staging/Maps").exists());
        assert!(!root.join("staging/warpzone-ra2-dir.txt").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
