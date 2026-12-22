//! *(VERA, Warpzone fork)* VERA's options and map favourites follow
//! the Warpzone account (Warpzone docs/integration.md#sync, settings).
//!
//! Two settings keys of the account's store for `vera20k`:
//! `settings/vera.ini` (VERA.INI without the machine's `[Video]` and
//! `[Audio]`, see `accounts`) and `settings/map-favorites`
//! (`MapFavorites.txt`), each as one JSON string.
//!
//! - At start, once the account's folder is chosen and before anything reads
//!   it ([`pull`]): `wz_sync_fetch` on a thread, waited for up to
//!   [`FETCH_WAIT`] (offline it simply runs out); a value another machine
//!   changed wins by "newest" without asking (settings, not progress). Then
//!   the store's values are written into the files where they differ, and a
//!   file the store does not have yet goes up.
//! - Every write of either file ([`push`]): the store takes the new value
//!   (queued for the server at once, as settings are) and a thread flushes
//!   the journal. Whatever does not get out is sent by the next start or by
//!   the launcher.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use super::ffi::{self, c};

pub(crate) const VERA_INI: &str = "settings/vera.ini";
pub(crate) const FAVORITES: &str = "settings/map-favorites";

/// How long a start waits for the server's values.
const FETCH_WAIT: Duration = Duration::from_secs(3);

/// The account the save folder belongs to (`wz_accounts_save_dir`'s id).
static ACCOUNT: OnceLock<String> = OnceLock::new();

/// The account whose settings sync: `id`, else the current player.
pub(crate) fn set_account(id: Option<&str>) {
    let (Some(api), Some(data)) = (ffi::api(), ffi::data_api()) else {
        return;
    };
    let account = match id {
        Some(id) => Some(id.to_owned()),
        // SAFETY: no arguments; the string is ours to free.
        None => ffi::owned(api, unsafe { (data.wz_accounts_active)() }),
    };
    if let Some(account) = account.filter(|a| !a.is_empty()) {
        let _ = ACCOUNT.set(account);
    }
}

/// The account chosen at start ([`set_account`]).
pub(crate) fn account() -> Option<&'static str> {
    ACCOUNT.get().map(String::as_str)
}

/// VERA.INI as it syncs: without the machine's sections.
pub(crate) fn shared_ini(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut machine = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|r| r.split(']').next()) {
            machine = super::accounts::MACHINE_SECTIONS
                .iter()
                .any(|m| m.eq_ignore_ascii_case(name.trim()));
        }
        if !machine {
            out.push_str(line);
        }
    }
    out
}

fn get(api: &ffi::Api, account: &str, key: &str) -> Option<String> {
    let (account, game, key) = (c(account), c(super::GAME_ID), c(key));
    // SAFETY: valid C strings; the answer is ours to free.
    let value = ffi::owned(api, unsafe {
        (api.wz_sync_get)(account.as_ptr(), game.as_ptr(), key.as_ptr())
    })?;
    match serde_json::from_str::<serde_json::Value>(&value).ok()? {
        serde_json::Value::String(text) => Some(text),
        _ => None,
    }
}

fn set(api: &ffi::Api, account: &str, key: &str, text: &str) -> bool {
    let value = serde_json::Value::String(text.to_owned()).to_string();
    let (account, game, key, value) = (c(account), c(super::GAME_ID), c(key), c(&value));
    // SAFETY: valid C strings.
    unsafe {
        (api.wz_sync_set)(account.as_ptr(), game.as_ptr(), key.as_ptr(), value.as_ptr(), 1) == 0
    }
}

/// At start: the account's settings from the server into its folder `dir`.
pub(crate) fn pull(dir: &Path) {
    let (Some(api), Some(data), Some(account)) = (ffi::api(), ffi::data_api(), ACCOUNT.get())
    else {
        return;
    };
    let (sender, receiver) = std::sync::mpsc::channel();
    let fetching = account.clone();
    let spawned = std::thread::Builder::new()
        .name("wz-sync-fetch".into())
        .spawn(move || {
            let (account, game) = (c(&fetching), c(super::GAME_ID));
            // SAFETY: valid C strings; NULL server = the account's own. BLOCKS.
            let report = ffi::owned(api, unsafe {
                (data.wz_sync_fetch)(account.as_ptr(), game.as_ptr(), std::ptr::null())
            });
            let report = report.and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok());
            if report.as_ref().is_some_and(|r| r["needs_prompt"] == true) {
                let newest = c("newest");
                // SAFETY: valid C strings; NULL key = every pending value.
                unsafe {
                    (data.wz_sync_resolve)(account.as_ptr(), game.as_ptr(), newest.as_ptr(), std::ptr::null())
                };
            }
            let _ = sender.send(report.is_some());
        });
    match spawned.map(|_| receiver.recv_timeout(FETCH_WAIT)) {
        Ok(Ok(true)) => log::info!("Warpzone: settings fetched for the account"),
        Ok(Ok(false)) => log::info!("Warpzone: settings not fetched: {}", ffi::last_error(api)),
        _ => log::info!("Warpzone: settings fetch still running; the stored ones apply"),
    }
    let ini_path = crate::app::persistence::profile_file::path(dir);
    let local_ini = std::fs::read(&ini_path).ok();
    match (get(api, account, VERA_INI), &local_ini) {
        (Some(remote), local) => {
            let local_bytes = local.clone().unwrap_or_default();
            if shared_ini(&local_bytes) != remote {
                // The remote options with this machine's display and sound.
                let merged = super::accounts::copy_sections(&local_bytes, remote.as_bytes());
                match std::fs::write(&ini_path, merged) {
                    Ok(()) => log::info!("Warpzone: VERA.INI options from the account"),
                    Err(error) => log::warn!("Warpzone: VERA.INI from the account: {error}"),
                }
            }
        }
        (None, Some(local)) => push(VERA_INI, &shared_ini(local)),
        (None, None) => {}
    }
    let favorites_path = dir.join(vera20k_app_leaf::app::map_library::FAVORITES_FILE);
    let local_favorites = std::fs::read_to_string(&favorites_path).ok();
    match (get(api, account, FAVORITES), &local_favorites) {
        (Some(remote), local) if local.as_deref() != Some(remote.as_str()) => {
            match std::fs::write(&favorites_path, &remote) {
                Ok(()) => log::info!("Warpzone: map favourites from the account"),
                Err(error) => log::warn!("Warpzone: map favourites from the account: {error}"),
            }
        }
        (None, Some(local)) => push(FAVORITES, local),
        _ => {}
    }
}

/// A file changed: its value into the account's store and out to the server.
pub(crate) fn push(key: &'static str, text: &str) {
    let (Some(api), Some(account)) = (ffi::api(), ACCOUNT.get()) else {
        return;
    };
    if get(api, account, key).as_deref() == Some(text) {
        return;
    }
    if !set(api, account, key, text) {
        log::warn!("Warpzone: storing {key}: {}", ffi::last_error(api));
        return;
    }
    flush();
}

/// Sends the journal on a thread; a push while it runs sends again after.
fn flush() {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static AGAIN: Mutex<bool> = Mutex::new(false);
    let (Some(api), Some(data), Some(account)) = (ffi::api(), ffi::data_api(), ACCOUNT.get())
    else {
        return;
    };
    if let Ok(mut again) = AGAIN.lock() {
        *again = true;
    }
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let account = account.clone();
    let spawned = std::thread::Builder::new()
        .name("wz-sync-flush".into())
        .spawn(move || {
            loop {
                if let Ok(mut again) = AGAIN.lock() {
                    if !*again {
                        RUNNING.store(false, Ordering::Release);
                        return;
                    }
                    *again = false;
                }
                let (account, game) = (c(&account), c(super::GAME_ID));
                // SAFETY: valid C strings; NULL server = the account's own. BLOCKS.
                let report = ffi::owned(api, unsafe {
                    (data.wz_sync_flush)(account.as_ptr(), game.as_ptr(), std::ptr::null())
                });
                log::info!("Warpzone: settings sent: {}", report.as_deref().unwrap_or("-"));
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn display_and_sound_stay_on_the_machine() {
        let ini = b"[Options]\r\nGameSpeed=4\r\n[Video]\r\nScreenWidth=800\r\n[audio]\nVolume=1\n[Skirmish]\nMap=a\n";
        assert_eq!(shared_ini(ini), "[Options]\r\nGameSpeed=4\r\n[Skirmish]\nMap=a\n");
    }
}
