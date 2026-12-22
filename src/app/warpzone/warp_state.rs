//! *(VERA, Warpzone fork)* The warp state of one player set: the
//! settings of its last VERA match and, while that match is unfinished, the
//! local save to resume. Kept on this machine only (savegames stay local), in
//! `<settings dir>/warpzone/<player set>.json`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::ffi::{self, c};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub map: String,
    pub ai: u32,
    pub ai_level: String,
    pub mode: String,
    pub speed: u32,
    pub credits: u32,
    pub side: String,
    /// AI opponents of a match with several humans.
    pub online_ai: u32,
    /// Who takes the House of a player who leaves an online match until
    /// they come back: "AI" (the stock AI at `ai_level`), a bot's name
    /// ("Vanguard"), "Nobody", or "Remove" (gamemd: the House goes).
    pub departed: String,
    /// The map the last match of these settings played; a random map
    /// choice (`warpzone_spawn::pick_map`) draws another one next time.
    pub last_map: String,
    /// The setup's options (Rules now page; `sim::match_rules`).
    pub short_game: bool,
    pub mcv_repacks: bool,
    pub crates: bool,
    pub super_weapons: bool,
    pub build_off_ally: bool,
    pub multi_engineer: bool,
    /// The setup's extra rules (crate amount, super weapon and Build Off Ally
    /// modes, crate upgrades).
    pub warp: crate::sim::game_options::WarpRules,
    /// The CnCNet client's map-code options (`map_code::OPTIONS`): their
    /// INIs under `INI/Game Options/`.
    pub map_code: Vec<String>,
    /// Players on this machine, one controller each (`split`): 1 = no split.
    pub local_players: u32,
    /// A splitscreen match: the local players together against the AI.
    pub split_together: bool,
    /// Archon mode of an online match: "Off", "All players" (one House for
    /// every player) or "Pairs" (`warpzone_spawn::archon_groups`).
    pub archon: String,
}

impl Settings {
    /// The setup's options as a simulation's would hold them.
    fn options(&self) -> crate::sim::game_options::GameOptions {
        crate::sim::game_options::GameOptions {
            short_game: self.short_game,
            mcv_redeploy: self.mcv_repacks,
            crates: self.crates,
            super_weapons: self.super_weapons,
            build_off_ally: self.build_off_ally,
            multi_engineer: self.multi_engineer,
            warp: self.warp,
            ..Default::default()
        }
    }

    /// A rule's value (`MatchRule::choices` index).
    pub(crate) fn rule_value(&self, rule: crate::sim::match_rules::MatchRule) -> u8 {
        rule.get(&self.options())
    }

    pub(crate) fn set_rule(&mut self, rule: crate::sim::match_rules::MatchRule, value: u8) {
        let mut o = self.options();
        rule.set(&mut o, value);
        self.short_game = o.short_game;
        self.mcv_repacks = o.mcv_redeploy;
        self.crates = o.crates;
        self.super_weapons = o.super_weapons;
        self.build_off_ally = o.build_off_ally;
        self.multi_engineer = o.multi_engineer;
        self.warp = o.warp;
    }

    /// The options as `[Warpzone]` launch file lines: each rule's key and
    /// choice name (`MatchRule::parse_value` reads them).
    pub(crate) fn rule_lines(&self) -> String {
        let mut out = String::new();
        for rule in crate::sim::match_rules::MatchRule::ALL {
            let value = self.rule_value(rule);
            let name = rule
                .choices()
                .get(usize::from(value))
                .cloned()
                .unwrap_or_default();
            out += &format!("{}={}\n", rule.key(), name);
        }
        out + &format!("MapCode={}\n", self.map_code.join("|"))
    }

    /// The house control a departed player's House goes to.
    pub(crate) fn departed_control(&self) -> Option<crate::sim::house_control::HouseControl> {
        crate::sim::house_control::departed_by_name(&self.departed, &self.ai_level)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            map: "Ice_Age.yro".into(),
            ai: 1,
            ai_level: "Normal".into(),
            mode: "Battle".into(),
            speed: 1,
            credits: 10000,
            side: "Random".into(),
            online_ai: 2,
            departed: "AI".into(),
            last_map: String::new(),
            short_game: true,
            mcv_repacks: true,
            crates: false,
            super_weapons: true,
            build_off_ally: false,
            multi_engineer: false,
            warp: Default::default(),
            map_code: Vec::new(),
            local_players: 1,
            split_together: true,
            archon: "Off".into(),
        }
    }
}

/// The save of an unfinished online match: every machine of it holds its
/// own, of the same frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct OnlineSave {
    pub save: PathBuf,
    pub match_id: String,
    pub frame: u32,
    pub seed: u32,
    /// Seat order: (account, name).
    pub players: Vec<(i64, String)>,
    pub settings: Settings,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    settings: Settings,
    save: Option<PathBuf>,
    online: Option<OnlineSave>,
    updated_at: u64,
    #[serde(skip)]
    online_seed: u32,
}

pub(crate) struct WarpState {
    path: Option<PathBuf>,
    stored: Stored,
    player_name: String,
}

impl WarpState {
    pub(crate) fn load(players: &[String]) -> Self {
        let path = state_path(players);
        let stored = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path,
            stored,
            player_name: player_name(players.first().map(String::as_str).unwrap_or("primary")),
        }
    }

    /// The unfinished match's save, when it is still there.
    pub(crate) fn resumable_save(&self) -> Option<PathBuf> {
        self.stored.save.clone().filter(|p| p.is_file())
    }

    pub(crate) fn set_save(&mut self, save: PathBuf) {
        if let Some(old) = self.stored.save.replace(save.clone())
            && old != save
        {
            let _ = std::fs::remove_file(old);
        }
        self.write();
    }

    pub(crate) fn online_save(&self) -> Option<&OnlineSave> {
        self.stored.online.as_ref().filter(|s| s.save.is_file())
    }

    pub(crate) fn set_online_save(&mut self, save: OnlineSave) {
        if let Some(old) = self.stored.online.replace(save.clone())
            && old.save != save.save
        {
            let _ = std::fs::remove_file(old.save);
        }
        self.write();
    }

    /// Where a newcomer stores the save a resync sends it.
    pub(crate) fn online_save_dir(&self) -> PathBuf {
        state_dir().unwrap_or_else(std::env::temp_dir).join("saves")
    }

    pub(crate) fn clear_online_save(&mut self) {
        if let Some(old) = self.stored.online.take() {
            let _ = std::fs::remove_file(old.save);
            self.write();
        }
    }

    pub(crate) fn set_online_seed(&mut self, seed: u32) {
        self.stored.online_seed = seed;
    }

    pub(crate) fn online_seed(&self) -> u32 {
        self.stored.online_seed
    }

    /// The warp menu's Change mode page: the settings of the next match.
    pub(crate) fn set_settings(&mut self, settings: Settings) {
        self.stored.settings = settings;
        self.write();
    }

    pub(crate) fn player_name(&self) -> &str {
        &self.player_name
    }

    pub(crate) fn settings(&self) -> Settings {
        self.stored.settings.clone()
    }

    /// The launch file of an online match: every player and the local
    /// sockets that stand for them.
    pub(crate) fn write_online_spawn_file(
        &mut self,
        name: &str,
        seat: usize,
        port: u16,
        seed: u32,
        s: &Settings,
        peers: &str,
    ) -> Result<PathBuf> {
        let dir = state_dir().context("no settings folder")?;
        std::fs::create_dir_all(&dir)?;
        let text = format!(
            "[Warpzone]\nName={name}\nSeat={seat}\nPort={port}\nSeed={seed}\nMap={}\nMode={}\nAI={}\n\
             AILevel={}\nCredits={}\nUnits=0\nSpeed={}\n{}AvoidMap={}\nArchon={}\n{peers}",
            s.map,
            s.mode,
            s.ai,
            s.ai_level,
            s.credits,
            s.speed,
            s.rule_lines(),
            s.last_map,
            s.archon
        );
        let launch = crate::app::frontend::warpzone_spawn::to_cncnet(&text)?;
        self.remember_map(&launch);
        let path = dir.join("spawn-online.ini");
        std::fs::write(&path, text)?;
        Ok(path)
    }

    fn remember_map(&mut self, launch: &str) {
        if let Some(map) = crate::app::frontend::warpzone_spawn::scenario_of(launch) {
            self.stored.settings.last_map = map.to_owned();
            self.write();
        }
    }

    /// A launcher lobby match: its settings become those of the next warp
    /// match of these players (a random map choice stays random).
    pub(crate) fn remember_lobby(&mut self, lobby: &str, launch: &str) {
        let ini = crate::rules::ini_parser::IniFile::from_str(lobby.trim_start_matches('\u{feff}'));
        let Some(wz) = ini.section("Warpzone") else {
            return;
        };
        let text = |key: &str| Some(wz.read_string(key, "", 512)).filter(|v| !v.is_empty());
        let number = |key: &str| text(key).and_then(|v| v.trim().parse::<u32>().ok());
        let s = &mut self.stored.settings;
        if let Some(map) = text("Map") {
            s.map = map;
        }
        if let Some(mode) = text("Mode") {
            s.mode = mode;
        }
        if let Some(level) = text("AILevel") {
            s.ai_level = level;
        }
        if let Some(archon) = text("Archon") {
            s.archon = archon;
        }
        s.map_code = super::map_code::from_launch(wz);
        for rule in crate::sim::match_rules::MatchRule::ALL {
            if let Some(v) = text(rule.key()).and_then(|v| rule.parse_value(&v)) {
                s.set_rule(rule, v);
            }
        }
        if let Some(n) = number("Speed") {
            s.speed = n;
        }
        if let Some(n) = number("Credits") {
            s.credits = n;
        }
        let peers = (1..)
            .take_while(|n| ini.section(&format!("Peer{n}")).is_some())
            .count();
        if let Some(n) = number("AI") {
            // Alone: the warp match's opponents; with others: online ones.
            if peers == 0 {
                s.ai = n.max(1);
            } else {
                s.online_ai = n;
            }
        }
        if let Some(seat) = text("Seat")
            && let Some(side) = text(&format!("Side{}", seat.trim()))
        {
            s.side = side;
        }
        self.remember_map(launch);
    }

    pub(crate) fn clear_save(&mut self) {
        if let Some(old) = self.stored.save.take() {
            let _ = std::fs::remove_file(old);
            self.write();
        }
    }

    fn write(&mut self) {
        let Some(path) = &self.path else { return };
        self.stored.updated_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let text = serde_json::to_string_pretty(&self.stored).expect("json");
        let tmp = path.with_extension("json.tmp");
        if let Err(error) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)) {
            log::warn!("Warpzone: cannot write {}: {error}", path.display());
        }
    }

    /// A launch file for a new single-player match with the last settings.
    pub(crate) fn write_spawn_file(&mut self) -> Result<PathBuf> {
        let dir = state_dir().context("no settings folder")?;
        std::fs::create_dir_all(&dir)?;
        let s = &self.stored.settings;
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32);
        let text = format!(
            "[Warpzone]\nName={}\nSeat=0\nPort=1234\nSeed={seed}\nMap={}\nMode={}\nAI={}\n\
             AILevel={}\nCredits={}\nUnits=0\nSpeed={}\n{}Side0={}\nAvoidMap={}\n",
            self.player_name,
            s.map,
            s.mode,
            s.ai.max(1),
            s.ai_level,
            s.credits,
            s.speed,
            s.rule_lines(),
            s.side,
            s.last_map
        );
        // The launch reader converts it and finds the map in the game folder.
        let launch = crate::app::frontend::warpzone_spawn::to_cncnet(&text)?;
        self.remember_map(&launch);
        let path = dir.join("spawn.ini");
        std::fs::write(&path, text)?;
        self.write();
        Ok(path)
    }
}

/// A launch file of this machine's own (`map_change`), in the warp folder.
pub(crate) fn write_launch_file(name: &str, text: &str) -> Result<PathBuf> {
    let dir = state_dir().context("no settings folder")?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, text)?;
    Ok(path)
}

/// Moves a save written into the game folder's `saves` into the settings
/// folder, which stays when the launcher installs a new version.
pub(crate) fn keep_save(path: PathBuf) -> PathBuf {
    let Some(dir) = state_dir().map(|d| d.join("saves")) else {
        return path;
    };
    let Some(name) = path.file_name() else {
        return path;
    };
    let target = dir.join(name);
    let moved = std::fs::create_dir_all(&dir).and_then(|()| {
        std::fs::rename(&path, &target).or_else(|_| {
            std::fs::copy(&path, &target)?;
            std::fs::remove_file(&path)
        })
    });
    match moved {
        Ok(()) => target,
        Err(error) => {
            log::warn!("Warpzone: keeping {} in place: {error}", path.display());
            path
        }
    }
}

pub(crate) fn state_dir() -> Option<PathBuf> {
    // The Warpzone account's folder (`accounts`), else the settings folder.
    crate::util::config::account_settings_dir()
        .map(Path::to_path_buf)
        .or_else(|| crate::util::config::default_settings_dir().ok())
        .map(|d| d.join("warpzone"))
}

fn state_path(players: &[String]) -> Option<PathBuf> {
    let api = ffi::api()?;
    let csv = players.join(",");
    let key = ffi::buffered(|buf, cap| unsafe {
        (api.wz_warp_player_set_key)(c(&csv).as_ptr(), buf, cap)
    });
    let key: String = key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    let key = if key.is_empty() {
        "primary".into()
    } else {
        key
    };
    let dir = state_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join(format!("{key}.json")))
}

/// The account's username, else a neutral name.
/// A name fit for a launch file line.
pub(crate) fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '[' | ']' | '='))
        .take(20)
        .collect();
    if name.trim().is_empty() {
        "Commander".into()
    } else {
        name
    }
}

fn player_name(account: &str) -> String {
    clean_name(&super::accounts::username(account).unwrap_or_default())
}
