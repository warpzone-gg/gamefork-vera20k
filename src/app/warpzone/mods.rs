//! *(VERA, Warpzone fork)* Mods from the Warpzone mod archive.
//!
//! The launcher's Mods tab installs mods and keeps one active set per game in
//! `<warpzone home>/mods/vera20k/active.lock.json` (docs/mods.md; descriptor
//! `[mods] install = "extract"`, `loads_active = true`): every entry's files
//! are unpacked in `<name>/<version>/files/`. VERA reads that set at start:
//!
//! - category `map`: the map files (`.map`, `.mpr`, `.yrm`, `.yro`, `.mmx`)
//!   are copied into VERA's Maps folder (`map::source::downloaded_maps_dir`),
//!   so Choose Map, the warp menu and a lobby's map name find them like a
//!   downloaded map. What a set no longer holds is removed again (only the
//!   copies listed in `warpzone-mods.txt` there, never a player's own map).
//! - category `mod`: the last one in load order is VERA's mod folder
//!   (`app::mods`, docs/modding.md): its files read on top of the game
//!   folder, its maps in the list. `--mod`/`--no-mod` still win; it wins
//!   over config.toml's choice.
//!
//! Online, the host's room carries the set's lockfile hash (`net.rs`
//! `host_options`); a guest with another set syncs the room's
//! (`wz_sync_mods`) before it plays and starts again when the game mod
//! changed, since a mod folder is read once at start.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Deserialize;

/// Map files of a map mod, by extension.
const MAP_EXTENSIONS: [&str; 5] = ["map", "mpr", "yrm", "yro", "mmx"];
/// The list of map copies this module made in the Maps folder.
const MANAGED: &str = "warpzone-mods.txt";
/// The most a map mod's folder is searched below its top.
const MAP_DEPTH: usize = 3;

#[derive(Deserialize, Default, Clone)]
struct Lockfile {
    #[serde(default)]
    mods: Vec<LockEntry>,
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    hash: String,
}

#[derive(Deserialize, Default, Clone)]
struct LockEntry {
    name: String,
    version: String,
    #[serde(default)]
    category: String,
}

/// One installed mod of the active set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WzMod {
    pub name: String,
    pub version: String,
    pub category: String,
    /// Its unpacked files.
    pub dir: PathBuf,
}

/// The active set, in load order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ActiveSet {
    /// The lockfile's hash (what rooms carry); empty without a set.
    pub hash: String,
    pub mods: Vec<WzMod>,
}

impl ActiveSet {
    /// The mod read on top of the game folder: the last `mod` in load order.
    pub(crate) fn game_mod(&self) -> Option<&WzMod> {
        self.mods.iter().rev().find(|m| m.category == "mod")
    }

    /// Every map file of the set's map mods: (file name, path), first in
    /// load order wins a name.
    fn map_files(&self) -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        for m in self.mods.iter().filter(|m| m.category == "map") {
            let mut found = Vec::new();
            collect_maps(&m.dir, MAP_DEPTH, &mut found);
            found.sort();
            for path in found {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                    out.push((name.to_owned(), path));
                }
            }
        }
        out
    }
}

fn collect_maps(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            collect_maps(&path, depth - 1, out);
        } else if kind.is_file() && is_map(&path) {
            out.push(path);
        }
    }
}

fn is_map(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MAP_EXTENSIONS.iter().any(|m| e.eq_ignore_ascii_case(m)))
}

/// `<warpzone home>`: `WARPZONE_HOME`, else the platform's data folder (the
/// launcher's `<data>`).
pub(crate) fn home() -> PathBuf {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("WARPZONE_HOME").unwrap_or_else(|| {
        if cfg!(windows)
            && let Some(appdata) = var("APPDATA")
        {
            return appdata.join("warpzone");
        }
        if cfg!(target_os = "macos")
            && let Some(home) = var("HOME")
        {
            return home.join("Library/Application Support/warpzone");
        }
        if let Some(data) = var("XDG_DATA_HOME") {
            return data.join("warpzone");
        }
        var("HOME").map_or_else(
            || PathBuf::from(".warpzone"),
            |h| h.join(".local/share/warpzone"),
        )
    })
}

fn store() -> PathBuf {
    home().join("mods").join(super::GAME_ID)
}

/// Read the active set of the store at `root`. A missing or broken file, or
/// an entry that is not unpacked, leaves that part out (logged), never the
/// game.
fn read_set(root: &Path) -> ActiveSet {
    let Ok(text) = std::fs::read_to_string(root.join("active.lock.json")) else {
        return ActiveSet::default();
    };
    let lock: Lockfile = match serde_json::from_str(&text) {
        Ok(lock) => lock,
        Err(error) => {
            log::warn!("Warpzone mods: active.lock.json unreadable: {error}");
            return ActiveSet::default();
        }
    };
    let plain = |s: &str| !s.is_empty() && !s.contains(['/', '\\']) && s != "..";
    let mut mods = Vec::new();
    let names: Vec<&str> = if lock.order.is_empty() {
        lock.mods.iter().map(|m| m.name.as_str()).collect()
    } else {
        lock.order.iter().map(String::as_str).collect()
    };
    for name in names {
        let Some(entry) = lock.mods.iter().find(|m| m.name == name) else {
            continue;
        };
        if !plain(&entry.name) || !plain(&entry.version) {
            continue;
        }
        let dir = root.join(&entry.name).join(&entry.version).join("files");
        if !dir.is_dir() {
            log::warn!(
                "Warpzone mods: {} {} is not unpacked in {}",
                entry.name,
                entry.version,
                dir.display()
            );
            continue;
        }
        mods.push(WzMod {
            name: entry.name.clone(),
            version: entry.version.clone(),
            category: entry.category.to_ascii_lowercase(),
            dir,
        });
    }
    ActiveSet {
        hash: lock.hash,
        mods,
    }
}

static ACTIVE: Mutex<Option<ActiveSet>> = Mutex::new(None);

/// The active set (read once, again after [`reload`]).
pub(crate) fn active() -> ActiveSet {
    let mut cell = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    cell.get_or_insert_with(|| {
        let set = read_set(&store());
        if !set.mods.is_empty() {
            let names: Vec<String> = set
                .mods
                .iter()
                .map(|m| format!("{} {} ({})", m.name, m.version, m.category))
                .collect();
            log::info!("Warpzone mods: {}", names.join(", "));
        }
        set
    })
    .clone()
}

/// Read the active set again (a room's set was just synced).
pub(crate) fn reload() -> ActiveSet {
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    active()
}

/// The game mod's folder and shown name, for `app::mods::begin`.
pub(crate) fn game_mod_dir() -> Option<(String, PathBuf)> {
    active()
        .game_mod()
        .map(|m| (format!("{} {}", m.name, m.version), m.dir.clone()))
}

/// The map names the set adds (for the warp menu's list).
pub(crate) fn map_names() -> Vec<String> {
    active()
        .map_files()
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// Copy the active set's maps into `maps_dir` and remove the copies of maps
/// it no longer holds. A player's own map of the same name is left alone.
pub(crate) fn install_maps(maps_dir: &Path) {
    sync_maps(&active(), maps_dir);
}

fn sync_maps(set: &ActiveSet, maps_dir: &Path) {
    let list = maps_dir.join(MANAGED);
    let before: Vec<String> = std::fs::read_to_string(&list)
        .map(|t| {
            t.lines()
                .map(str::to_owned)
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let files = set.map_files();
    if files.is_empty() && before.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(maps_dir);
    let mut kept = Vec::new();
    for (name, path) in &files {
        let target = maps_dir.join(name);
        let ours = before.iter().any(|b| b == name);
        if target.exists() && !ours {
            log::warn!("Warpzone mods: {name} is already a map of the player's; not replaced");
            continue;
        }
        let same = std::fs::read(&target).ok() == std::fs::read(path).ok() && target.exists();
        if !same && let Err(error) = std::fs::copy(path, &target) {
            log::warn!(
                "Warpzone mods: cannot copy {} to {}: {error}",
                path.display(),
                target.display()
            );
            continue;
        }
        kept.push(name.clone());
    }
    for old in before.iter().filter(|b| !kept.contains(b)) {
        if !old.contains(['/', '\\']) && is_map(Path::new(old)) {
            let _ = std::fs::remove_file(maps_dir.join(old));
        }
    }
    let text: String = kept.iter().map(|n| format!("{n}\n")).collect();
    if text.is_empty() {
        let _ = std::fs::remove_file(&list);
    } else if let Err(error) = std::fs::write(&list, text) {
        log::warn!("Warpzone mods: cannot write {}: {error}", list.display());
    }
    if !kept.is_empty() {
        log::info!(
            "Warpzone mods: {} map(s) in {}",
            kept.len(),
            maps_dir.display()
        );
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vera-wzmods-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn install(root: &Path, name: &str, version: &str, files: &[(&str, &str)]) {
        let dir = root.join(name).join(version).join("files");
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    /// A map mod's maps reach the Maps folder, a player's own map of the
    /// same name stays, the game mod is the last `mod`, and a set without
    /// the map mod takes its copies away again.
    #[test]
    fn active_set_maps_and_game_mod() {
        let root = temp("store");
        let maps = temp("maps");
        install(
            &root,
            "duel-pack",
            "1.0.0",
            &[
                ("maps/Canyon.yrm", "a"),
                ("Mine.map", "b"),
                ("readme.txt", "x"),
            ],
        );
        install(&root, "heavy-rhino", "2.1.0", &[("rulesmd.ini", "[Rhino]")]);
        std::fs::write(maps.join("Mine.map"), "player's").unwrap();
        std::fs::write(
            root.join("active.lock.json"),
            r#"{"format":1,"game":"vera20k","mods":[
                {"name":"heavy-rhino","version":"2.1.0","sha256":"","size":1,"category":"mod"},
                {"name":"duel-pack","version":"1.0.0","sha256":"","size":1,"category":"map"}],
              "order":["duel-pack","heavy-rhino"],"hash":"abc"}"#,
        )
        .unwrap();
        let set = read_set(&root);
        assert_eq!(set.hash, "abc");
        assert_eq!(set.game_mod().map(|m| m.name.as_str()), Some("heavy-rhino"));
        sync_maps(&set, &maps);
        assert_eq!(
            std::fs::read_to_string(maps.join("Canyon.yrm")).unwrap(),
            "a"
        );
        assert_eq!(
            std::fs::read_to_string(maps.join("Mine.map")).unwrap(),
            "player's"
        );
        std::fs::write(
            root.join("active.lock.json"),
            r#"{"mods":[],"order":[],"hash":"def"}"#,
        )
        .unwrap();
        sync_maps(&read_set(&root), &maps);
        assert!(!maps.join("Canyon.yrm").exists());
        assert!(maps.join("Mine.map").exists());
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(maps);
    }
}
