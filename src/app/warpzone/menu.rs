//! *(VERA, Warpzone fork)* The warp menu (Start / Escape), as every
//! Warpzone game has it since 2026-11-17 (docs/warp-menu.md): tabs Players
//! · Game mode · Saves · Switch game, the footer Resume · Restart · Main
//! menu · Quit game, and "Who plays?" as one big controller. The kit's model
//! (`ui::Host`) decides what it shows and does; this file tells it about
//! the match (Houses as seats, this machine's inputs and accounts, VERA's
//! options as the option tree, the saves, the games to switch to) and turns
//! its events into [`Action`]s the owner carries out.
//!
//! VERA's Houses are the kit's seats (seat id = House index). A House a
//! player commands is `Control::Players` with the senders on it (offline:
//! the local player and every local account a controller was given to:
//! they all drive the one House, archon style); the stock AI levels and the
//! Rust bots are the AI strengths (Easy, Normal, Brutal, then the bots).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

use super::ffi::{self, c};
use super::text::{t, tf};
use super::ui::canvas::{Rgba, hex};
use super::ui::draw::{InputLook, PlayerLook, SeatLook};
use super::ui::who_plays::{Pick, WpAccount, WpButton, WpEvent, WpInput};
use super::ui::{self, Host, Source};
use super::warp_state::Settings;
use crate::app::frontend::warpzone_spawn::{COOP_MISSIONS, MAPS, RANDOM_AT_LEAST, RANDOM_EXACT, SIDES};
use crate::app::warpzone::panel_overlay::OverlayPanel;
use crate::sim::house_control::HouseControl;
use crate::sim::house_state::HouseDifficulty;

const NOTICE: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Game {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub installed: bool,
}

/// One House of the match.
#[derive(Debug, Clone)]
pub(super) struct HouseRow {
    pub index: u8,
    /// Who plays it, as a word ("You", a player's name, "AI (Brutal)").
    pub control: String,
    pub country: String,
    pub color: [u8; 3],
    pub mine: bool,
    /// Its control and the senders commanding it.
    pub kind: HouseControl,
    pub senders: Vec<i8>,
    /// 0 Allies, 1 Soviets, 2 Yuri.
    pub side: u8,
    pub colour_index: usize,
    /// The `[Colors]` scheme's name ("DarkRed").
    pub colour_scheme: String,
}

pub(super) enum Action {
    /// Main menu: leave the match for the game's main menu.
    QuitToMenu,
    /// Quit game: close VERA (back to the launcher).
    QuitGame,
    /// Hand House `house` to `control` (with a sender for players).
    Control {
        house: u8,
        control: HouseControl,
        sender: i8,
    },
    /// A new House played by `control`, allied with House `ally` (-1: none).
    AddHouse { ally: i8, control: HouseControl },
    /// Selected units' upgrade crate levels shown or hidden.
    ShowUpgrades,
    /// Debug: the in-game profiler on or off (`profiler`).
    Profiler,
    /// The settings of the next match changed: keep them.
    Settings(Settings),
    /// Restart: a new match with these settings now.
    NewMatch(Settings),
    /// A match option of the running match changes.
    Rule(crate::sim::match_rules::MatchRule, u8),
    /// The running match's game speed (0 fastest .. 6 slowest).
    Speed(i32),
    /// The running match moves to this map, its Houses with it.
    ChangeMap(String),
    /// Run this many game minutes as fast as possible (bots-only match).
    Skip(u32),
    Switch { id: String, name: String },
    /// Save now; `auto`: the kit's automatic reason (JSON), `name`: the player's.
    Save { name: Option<String>, auto: Option<Value> },
    /// Load the save with this id of the save list.
    Load(String),
    /// Ranked 1v1 of the Warpzone ladder: queue (true) or leave the queue.
    Ranked(bool),
}

/// One input of this machine.
#[derive(Debug, Clone)]
pub(super) struct LocalInput {
    /// "keyboard", or a controller's "pad:<guid>#<n>".
    pub device: String,
    /// Its stable key (`controllers.json`).
    pub key: String,
    pub label: String,
    pub pad: bool,
    /// Who holds it (`None`: nobody yet / not playing).
    pub pick: Option<Pick>,
    /// Answered (here, in the hand-over, or remembered on this device).
    pub answered: bool,
    pub connected: bool,
}

/// The launcher's / previous game's answer for one input (kit `HandoffInput`).
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub(super) struct HandoffInput {
    #[serde(default)]
    pub device: String,
    pub key: String,
    #[serde(default)]
    pub label: String,
    pub plays: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

#[derive(Default)]
pub(super) struct Menu {
    pub host: Option<Host>,
    host_failed: bool,
    /// The menu pauses a single-player match while it is open.
    single_player: bool,
    games: Option<Vec<Game>>,
    loading: Option<mpsc::Receiver<Vec<Game>>>,
    actions: VecDeque<Action>,
    /// A short message for the toast.
    pub notice: Option<(String, Instant)>,
    pub summary: String,
    /// The settings the next match starts with (the warp state's).
    pub settings: Settings,
    pub online: bool,
    pub houses: Vec<HouseRow>,
    pub players: Vec<(i8, String)>,
    pub pending: Vec<(u8, String, u64)>,
    pub my_sender: i8,
    pub spectating: bool,
    pub live_rules: Vec<(crate::sim::match_rules::MatchRule, u8)>,
    pub live_speed: i32,
    pub live_map: String,
    /// The pad was used last.
    pub pad_hints: bool,
    /// This machine's inputs, keyboard first.
    pub local: Vec<LocalInput>,
    /// This machine's Warpzone accounts (id, name), primary first.
    pub accounts: Vec<(String, String)>,
    /// The process's own account (its settings and saves).
    pub main_account: String,
    /// Houses whose AI has its own strength ("AI · like all" otherwise).
    own_ai: BTreeSet<u8>,
    /// Houses that go to the AI when their last player lets go.
    idle_ai: BTreeMap<u8, bool>,
    /// The inputs answered before this game (hand-over).
    pub handover: Vec<HandoffInput>,
    /// Text typed into the save name field with the keyboard.
    pub typing_save: bool,
    last_options: String,
}

/// The AI strengths: the stock AI's three levels, then the bots.
fn ai_levels() -> Vec<String> {
    let mut v = vec![t("Easy"), t("Normal"), t("Brutal")];
    for k in 1..crate::sim::bot::BOTS.len() {
        v.push(crate::sim::bot::BOTS[k].title.to_owned());
    }
    v
}

fn level_of(control: HouseControl) -> Option<u16> {
    match control {
        HouseControl::StockAi(d) => Some(match d {
            HouseDifficulty::Easy => 0,
            HouseDifficulty::Normal => 1,
            HouseDifficulty::Hard => 2,
        }),
        HouseControl::Bot(k) if k.0 > 0 => Some(2 + u16::from(k.0)),
        _ => None,
    }
}

fn control_of(level: u16) -> HouseControl {
    match level {
        0 => HouseControl::StockAi(HouseDifficulty::Easy),
        1 => HouseControl::StockAi(HouseDifficulty::Normal),
        2 => HouseControl::StockAi(HouseDifficulty::Hard),
        n => crate::sim::bot::kind_new((n - 2) as u8).map_or(HouseControl::StockAi(HouseDifficulty::Hard), HouseControl::Bot),
    }
}

/// The settings' AI level as a strength.
fn shared_level(s: &Settings) -> u16 {
    match s.ai_level.to_ascii_lowercase().as_str() {
        "easy" => 0,
        "normal" => 1,
        "marshal" => 4,
        "vanguard" => 3,
        _ => 2,
    }
}

fn level_name(level: u16) -> &'static str {
    match level {
        0 => "Easy",
        1 => "Normal",
        3 => "Vanguard",
        4 => "Marshal",
        _ => "Hard",
    }
}

/// The game modes of the launcher lobby.
const GAME_MODES: [&str; 2] = ["Battle", "Free for all"];
const CREDITS: [u32; 7] = [2500, 5000, 7500, 10000, 15000, 20000, 30000];
/// A House colour's name: by its `[Colors]` scheme, else the nearest of the
/// lobby's eight colours.
fn colour_name(scheme: &str, rgb: [u8; 3]) -> String {
    let n = scheme.to_ascii_lowercase();
    let by_name = [("sky", "Sky blue"), ("teal", "Sky blue"), ("cyan", "Sky blue"), ("red", "Red"), ("gold", "Gold"), ("yellow", "Gold"), ("blue", "Blue"), ("green", "Green"), ("orange", "Orange"), ("purple", "Purple"), ("violet", "Purple"), ("magenta", "Pink"), ("pink", "Pink")];
    if let Some((_, name)) = by_name.iter().find(|(k, _)| n.contains(k)) {
        return t(name);
    }
    const NAMED: [(&str, [i32; 3]); 8] = [
        ("Gold", [222, 190, 40]),
        ("Red", [200, 30, 30]),
        ("Blue", [40, 60, 220]),
        ("Green", [40, 170, 40]),
        ("Orange", [240, 130, 20]),
        ("Sky blue", [60, 190, 230]),
        ("Purple", [140, 40, 200]),
        ("Pink", [230, 100, 180]),
    ];
    let c = rgb.map(i32::from);
    let d = |n: &[i32; 3]| (0..3).map(|k| (n[k] - c[k]).pow(2)).sum::<i32>();
    t(NAMED.iter().min_by_key(|(_, n)| d(n)).map_or("Gold", |(name, _)| name))
}

fn map_label(map: &str) -> String {
    if map.eq_ignore_ascii_case(RANDOM_EXACT) {
        t("Random (exact player count)")
    } else if map.eq_ignore_ascii_case(RANDOM_AT_LEAST) {
        t("Random (player count or more)")
    } else {
        map.rsplit_once('.').map_or(map, |(stem, _)| stem).replace('_', " ")
    }
}

fn speed_word(speed: u32) -> String {
    let w = match speed {
        0 => "fastest",
        1..=2 => "fast",
        3 => "normal",
        _ => "slow",
    };
    format!("{} ({})", 6u32.saturating_sub(speed), t(w))
}

fn choice(id: impl Into<String>, label: impl Into<String>) -> Value {
    json!({"id": id.into(), "label": label.into()})
}

fn option(id: &str, label: &str, help: &str, values: Vec<Value>, default: &str, applies: &str) -> Value {
    json!({"option": {"id": id, "label": label, "help": help, "values": values, "default": default, "applies": applies}})
}

/// The option tree: VERA's lobby and match options (the Change mode and
/// Rules now pages of the earlier warp menu), most important first.
fn setup_json(s: &Settings) -> String {
    use crate::sim::match_rules::MatchRule;
    let mut maps = vec![choice(RANDOM_EXACT, map_label(RANDOM_EXACT)), choice(RANDOM_AT_LEAST, map_label(RANDOM_AT_LEAST))];
    maps.extend(MAPS.iter().map(|(m, _)| choice(*m, map_label(m))));
    // YR's co-op missions, then the maps of the player's Warpzone mods.
    maps.extend(COOP_MISSIONS.iter().map(|m| choice(m.0, t(m.1))));
    maps.extend(super::mods::map_names().into_iter().map(|m| {
        let label = map_label(&m);
        choice(m, label)
    }));
    let mut map = option("map", &t("Map"), &t("Changes at once. The game saves first; buildings are rebuilt in their old layout (moved only as far as needed), units, money and upgrades come along."), maps, &s.map, "now");
    map["option"]["map"] = json!(true);
    let mut nodes = vec![
        option("mode", &t("Game mode"), &t("Applies from the next restart."), GAME_MODES.iter().map(|m| choice(*m, t(m))).collect(), &s.mode, "at_start"),
        map,
        option("credits", &t("Starting money"), &t("Applies from the next restart."), CREDITS.iter().map(|c| choice(c.to_string(), format!("${c}"))).collect(), &s.credits.to_string(), "at_start"),
        option("speed", &t("Game speed"), &t("The same for everybody."), (0..=6).rev().map(|v| choice(v.to_string(), speed_word(v))).collect(), &s.speed.to_string(), "now"),
    ];
    for (i, r) in MatchRule::ALL.iter().enumerate() {
        let values = r.choices().into_iter().enumerate().map(|(k, l)| choice(k.to_string(), t(&l))).collect();
        nodes.push(option(&format!("rule{i}"), &t(r.label()), &t("Applies at once to the running match."), values, &s.rule_value(*r).to_string(), "now"));
    }
    let split = json!({"submenu": {"id": "split", "label": t("Splitscreen"), "children": [
        option("local_players", &t("Players on this screen"), &t("Applies from the next restart."), (1..=super::split::MAX_PLAYERS).map(|n| choice(n.to_string(), n.to_string())).collect(), &s.local_players.clamp(1, super::split::MAX_PLAYERS).to_string(), "at_start"),
        option("split_together", &t("Splitscreen teams"), "", vec![choice("0", t("Everyone for themselves")), choice("1", t("Together against the AI"))], if s.split_together { "1" } else { "0" }, "at_start"),
    ]}});
    let online = json!({"submenu": {"id": "online", "label": t("Online"), "children": [
        option("online_ai", &t("AI opponents online"), &t("Used by the next online match"), (0..=3).map(|n| choice(n.to_string(), n.to_string())).collect(), &s.online_ai.to_string(), "at_start"),
        option("archon", &t("Players share Houses"), &t("Archon mode: several players command one House, its money and production together. Used by the next online match."), ARCHON.iter().map(|a| choice(*a, t(a))).collect(), archon_value(&s.archon), "at_start"),
        option("ranked", &t("Ranked 1v1"), &t("Find an opponent on the Warpzone ladder. The result counts for both players' rating."), vec![choice("off", "–"), choice("queue", t("Find a match"))], "off", "now"),
    ]}});
    let cncnet: Vec<Value> = super::map_code::OPTIONS
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let values = o.choices.iter().map(|(n, _)| choice(*n, t(n))).collect();
            option(&format!("code{i}"), &t(o.label), &t("Applies from the next restart."), values, super::map_code::choice(o, &s.map_code), "at_start")
        })
        .collect();
    let mut vera = vec![option("upgrades", &t("Show unit upgrades"), "", vec![choice("off", t("Off")), choice("on", t("On"))], if super::show_upgrades() { "on" } else { "off" }, "now")];
    if cfg!(feature = "profiler") {
        vera.push(option("profiler", &t("Debug profiler"), "", vec![choice("off", t("Off")), choice("on", t("On"))], "off", "now"));
    }
    vera.push(option("skip", &t("Skip ahead"), &t("Only while no player plays a House."), vec![choice("0", "–"), choice("1", t("1 minute")), choice("5", t("5 minutes"))], "0", "now"));
    nodes.push(split);
    nodes.push(online);
    nodes.push(json!({"submenu": {"id": "cncnet", "label": t("CnCNet options"), "children": cncnet}}));
    nodes.push(json!({"submenu": {"id": "vera", "label": "VERA", "children": vera}}));
    let mut sides = vec![choice("Random", t("Random"))];
    sides.extend(SIDES.iter().map(|s| choice(*s, t(s))));
    json!({
        "game": super::GAME_ID,
        "tree": {"nodes": nodes, "summary": ["mode", "map"]},
        "figure_options": [{"id": "side", "label": t("Country"), "values": sides, "place": "main", "unique": false}],
        "ai_levels": ai_levels(),
        "main_account_holds": [t("Campaign"), t("Last used game settings")],
        "machine": 0
    })
    .to_string()
}

/// The option values of these settings (the kit's `OptionState`).
fn options_json(s: &Settings, live_speed: Option<i32>, live_rules: &[(crate::sim::match_rules::MatchRule, u8)]) -> String {
    use crate::sim::match_rules::MatchRule;
    let mut v = serde_json::Map::new();
    v.insert("mode".into(), json!(s.mode));
    v.insert("map".into(), json!(s.map));
    v.insert("credits".into(), json!(s.credits.to_string()));
    v.insert("speed".into(), json!(live_speed.map_or(s.speed, |x| x.max(0) as u32).to_string()));
    for (i, r) in MatchRule::ALL.iter().enumerate() {
        let value = live_rules.iter().find(|(x, _)| x == r).map_or(s.rule_value(*r), |(_, v)| *v);
        v.insert(format!("rule{i}"), json!(value.to_string()));
    }
    v.insert("local_players".into(), json!(s.local_players.clamp(1, super::split::MAX_PLAYERS).to_string()));
    v.insert("split_together".into(), json!(if s.split_together { "1" } else { "0" }));
    v.insert("online_ai".into(), json!(s.online_ai.to_string()));
    v.insert("archon".into(), json!(archon_value(&s.archon)));
    for (i, o) in super::map_code::OPTIONS.iter().enumerate() {
        v.insert(format!("code{i}"), json!(super::map_code::choice(o, &s.map_code)));
    }
    v.insert("upgrades".into(), json!(if super::show_upgrades() { "on" } else { "off" }));
    json!({"values": v, "overrides": {}}).to_string()
}

/// Archon choices (`warpzone_spawn::archon_groups`).
const ARCHON: [&str; 3] = ["Off", "All players", "Pairs"];

fn archon_value(v: &str) -> &'static str {
    ARCHON.iter().copied().find(|a| a.eq_ignore_ascii_case(v)).unwrap_or("Off")
}

fn side_of(country: &str) -> u8 {
    match country.to_ascii_lowercase().as_str() {
        "russia" | "cuba" | "iraq" | "libya" | "russians" | "confederation" | "arabs" | "africans" => 1,
        "yuri" | "yuricountry" => 2,
        c if c.contains("sowjet") || c.contains("soviet") || c.contains("russ") || c.contains("libya") || c.contains("iraq") || c.contains("cuba") => 1,
        c if c.contains("yuri") => 2,
        _ => 0,
    }
}

impl HouseRow {
    pub(super) fn side_of(country: &str) -> u8 {
        side_of(country)
    }
}

impl Menu {
    pub(super) fn is_open(&self) -> bool {
        self.host.as_ref().is_some_and(|h| h.is_open() || h.who.is_some())
    }

    pub(super) fn pauses(&self) -> bool {
        self.is_open() && self.single_player
    }

    pub(super) fn wants_wake(&self) -> bool {
        self.is_open() || self.notice.is_some()
    }

    /// The menu keeps no edits of its own: every change applies at once.
    pub(super) fn editing_mode(&self) -> bool {
        false
    }

    fn host(&mut self) -> Option<&mut Host> {
        if self.host.is_none() && !self.host_failed {
            let dir = super::warp_state::state_dir().unwrap_or_else(std::env::temp_dir).join("menu-saves");
            self.host = Host::new(&setup_json(&self.settings), &dir);
            self.host_failed = self.host.is_none();
        }
        self.host.as_mut()
    }

    /// Start / Escape in the match: the menu opens (on `tab`, or where it was).
    pub(super) fn open(&mut self, single_player: bool, remote: Option<String>, tab: Option<&str>) {
        self.single_player = single_player;
        self.refresh_games(remote);
        let me = self.my_sender.max(0) as u32;
        if let Some(h) = self.host() {
            h.open(Some(me), tab);
            log::info!("Warpzone: warp menu open ({:?})", tab);
        } else {
            log::warn!("Warpzone: no warp menu (libwarpzone without wz_warpui)");
        }
    }

    /// The switch list scans for game data: off the frame loop.
    fn refresh_games(&mut self, remote: Option<String>) {
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        std::thread::spawn(move || {
            let Some(api) = ffi::api() else { return };
            let remote_c = remote.as_deref().map(c);
            let json = ffi::buffered(|buf, cap| unsafe {
                (api.wz_warp_switchable_json)(c(super::GAME_ID).as_ptr(), remote_c.as_ref().map_or(std::ptr::null(), |r| r.as_ptr()), buf, cap)
            });
            let games: Vec<Game> = serde_json::from_str(&json).unwrap_or_else(|error| {
                log::warn!("Warpzone: switch list {json:?}: {error}");
                Vec::new()
            });
            let _ = tx.send(games.into_iter().filter(|g| g.id != super::GAME_ID).collect());
        });
    }

    // ---- what the kit is told ----------------------------------------------

    /// The kit's player id of a sender (online) or of a local account.
    fn player_of_pick(&self, pick: &Option<Pick>) -> Option<u32> {
        let me = self.my_sender.max(0) as u32;
        match pick {
            None => None,
            Some(Pick::Account(a)) if *a == self.main_account || self.main_account.is_empty() => Some(me),
            Some(p) => {
                let others: Vec<Pick> = self.local_picks().into_iter().filter(|q| !matches!(q, Pick::Account(a) if *a == self.main_account)).collect();
                others.iter().position(|q| q == p).map(|i| 100 + i as u32)
            }
        }
    }

    /// The distinct picks of this machine's inputs, in input order.
    /// The accounts playing this machine's House: the process's own (None:
    /// the primary) and every local account a controller was given to.
    pub(super) fn playing_accounts(&self) -> Vec<Option<String>> {
        let mut out = vec![(!self.main_account.is_empty()).then(|| self.main_account.clone())];
        for p in self.local_picks() {
            if let Pick::Account(a) = p
                && a != self.main_account
                && !a.is_empty()
            {
                out.push(Some(a));
            }
        }
        out
    }

    fn local_picks(&self) -> Vec<Pick> {
        let mut out: Vec<Pick> = Vec::new();
        for i in &self.local {
            if let Some(p) = &i.pick
                && !out.contains(p)
            {
                out.push(p.clone());
            }
        }
        out
    }

    fn account_name(&self, id: &str) -> String {
        self.accounts.iter().find(|(a, _)| a == id).map(|(_, n)| n.clone()).unwrap_or_else(|| id.to_owned())
    }

    /// Tells the kit everything it shows; `extra` what VERA adds to its view.
    fn sync(&mut self) {
        if self.host.is_none() {
            return;
        }
        let me = self.my_sender.max(0) as u32;
        let shared = shared_level(&self.settings);
        // Players: the senders online, the local accounts.
        let mut players = serde_json::Map::new();
        let mut looks: BTreeMap<u32, PlayerLook> = BTreeMap::new();
        let main_name = if self.main_account.is_empty() { None } else { Some(self.account_name(&self.main_account)) };
        if self.online {
            for (sender, name) in &self.players {
                let id = *sender as u32;
                let account = if id == me { Some(self.main_account.clone()) } else { None };
                players.insert(id.to_string(), json!({"id": id, "machine": id, "slot": 0, "account": account, "name": name, "connected": true}));
                looks.insert(id, PlayerLook { colour: ui::account_colour(name), main: id == me, remote: id != me, ..Default::default() });
            }
        } else {
            let name = main_name.clone().unwrap_or_else(|| self.players.first().map(|p| p.1.clone()).unwrap_or_else(|| t("You")));
            players.insert(me.to_string(), json!({"id": me, "machine": 0, "slot": 0, "account": if self.main_account.is_empty() { Value::Null } else { json!(self.main_account) }, "name": name, "connected": true}));
            looks.insert(me, PlayerLook { colour: ui::account_colour(&self.main_account), main: true, ..Default::default() });
        }
        let picks = self.local_picks();
        let mut extra_ids = Vec::new();
        for p in &picks {
            if matches!(p, Pick::Account(a) if *a == self.main_account) {
                continue;
            }
            let Some(id) = self.player_of_pick(&Some(p.clone())) else { continue };
            let (account, name, guest) = match p {
                Pick::Account(a) => (json!(a), self.account_name(a), false),
                Pick::Guest(n) => (Value::Null, n.clone().unwrap_or_else(|| t("Guest")), true),
            };
            players.insert(id.to_string(), json!({"id": id, "machine": 0, "slot": extra_ids.len() + 1, "account": account, "name": name, "connected": true}));
            looks.insert(id, PlayerLook { colour: ui::account_colour(&name), guest, ..Default::default() });
            extra_ids.push(id);
        }
        // Seats: one per House.
        let mut seats = Vec::new();
        let mut seat_looks = BTreeMap::new();
        let mut order = Vec::new();
        for (place, h) in self.houses.iter().enumerate() {
            let id = u32::from(h.index);
            let control = match h.kind {
                HouseControl::Players => {
                    let mut ps: Vec<u32> = if self.online { h.senders.iter().map(|s| *s as u32).collect() } else if h.mine { vec![me] } else { Vec::new() };
                    if h.mine {
                        ps.extend(extra_ids.iter().copied());
                    }
                    if ps.is_empty() { json!("idle") } else { json!({"players": ps}) }
                }
                HouseControl::Nobody | HouseControl::Remove => json!("idle"),
                other => json!({"ai": {"level": level_of(other).unwrap_or(2)}}),
            };
            let is_ai = level_of(h.kind).is_some();
            let idle_ai = self.idle_ai.get(&h.index).copied().unwrap_or(is_ai);
            let ai = if self.own_ai.contains(&h.index) { json!({"own": level_of(h.kind).unwrap_or(shared)}) } else { json!("shared") };
            seats.push(json!({"id": id, "control": control, "merge": "any_press", "last_writer": null, "reserved": [], "when_idle": if idle_ai { "ai" } else { "stand_still" }, "ai": ai}));
            for ps in [&control["players"]] {
                if let Some(arr) = ps.as_array() {
                    for p in arr {
                        if let Some(l) = p.as_u64().and_then(|p| looks.get_mut(&(p as u32))) {
                            l.figures += 1;
                        }
                    }
                }
            }
            seat_looks.insert(
                id,
                SeatLook {
                    colour: [h.color[0], h.color[1], h.color[2], 255],
                    colour_name: colour_name(&h.colour_scheme, h.color),
                    faction: h.side,
                    faction_name: h.country.clone(),
                    team: String::new(),
                    place: place + 1,
                    ai: is_ai,
                    nobody: matches!(h.kind, HouseControl::Nobody) || (h.kind == HouseControl::Players && control == json!("idle")),
                    ai_shared: is_ai && !self.own_ai.contains(&h.index),
                    ai_takes_over: idle_ai,
                    own_rules: 0,
                },
            );
            order.push(id);
        }
        let next_seat = self.houses.iter().map(|h| u32::from(h.index) + 1).max().unwrap_or(0);
        let state = json!({
            "config": {"max_seats": 8, "max_players": 0, "pause_on_lost": true, "lost_policy": "wait", "join_takes_ai": true, "join_adds_seats": false, "default_merge": "any_press", "ai_level": shared},
            "seats": seats, "players": players, "pause": [], "next_seat": next_seat, "next_player": 200
        });
        // Inputs: this machine's, then one per remote player.
        let mut inputs = Vec::new();
        let mut input_looks = Vec::new();
        let device_here = t("Laptop (here)");
        let mut pad_n = 0;
        for i in &self.local {
            let player = self.player_of_pick(&i.pick);
            let label = if i.pad {
                pad_n += 1;
                tf("Controller {n}", &[("n", &pad_n)])
            } else {
                t("Keyboard + mouse")
            };
            inputs.push(json!({"key": i.key, "machine": 0, "device": device_here, "label": label, "kind": if i.pad { "pad" } else { "keyboard_mouse" }, "main": !i.pad, "here": true, "player": player, "remembered": i.answered && i.pick.is_some(), "remapped": false, "connected": i.connected}));
            input_looks.push(InputLook { kind: if i.pad { "pad".into() } else { "keyboard_mouse".into() }, main: !i.pad, remembered: i.answered && i.pick.is_some(), remapped: false, connected: i.connected });
        }
        if self.online {
            for (sender, name) in &self.players {
                if *sender as u32 == me {
                    continue;
                }
                inputs.push(json!({"key": format!("remote-{sender}"), "machine": *sender as u32, "device": tf("{name}'s device", &[("name", name)]), "label": t("Keyboard + mouse"), "kind": "keyboard_mouse", "main": true, "here": false, "player": *sender as u32, "remembered": true, "connected": true}));
                input_looks.push(InputLook { kind: "keyboard_mouse".into(), main: true, remembered: true, remapped: false, connected: true });
            }
        }
        let accounts: Vec<Value> = self.accounts.iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
        // Figures: the colour's name and the country, place.
        let mut figures = serde_json::Map::new();
        let mut figure_values = serde_json::Map::new();
        for (place, h) in self.houses.iter().enumerate() {
            let look = &seat_looks[&u32::from(h.index)];
            figures.insert(h.index.to_string(), json!({"name": look.colour_name, "stats": [format!("{} · {}", h.country, tf("Seat {n}", &[("n", &(place + 1))]))]}));
            let side = SIDES.iter().find(|s| t(s) == h.country || s.eq_ignore_ascii_case(&h.country)).copied().unwrap_or("Random");
            figure_values.insert(h.index.to_string(), json!({"side": side}));
        }
        let saves = self.host.as_ref().map(|h| h.saves_list()).unwrap_or_else(|| "[]".into());
        let saves_v: Vec<Value> = serde_json::from_str(&saves).unwrap_or_default();
        // The switch list.
        let names: Vec<String> = if self.online { self.players.iter().map(|p| p.1.clone()).collect() } else { picks.iter().map(|p| match p { Pick::Account(a) => self.account_name(a), Pick::Guest(n) => n.clone().unwrap_or_else(|| t("Guest")) }).collect() };
        let names = if names.is_empty() { vec![main_name.clone().unwrap_or_else(|| t("You"))] } else { names };
        let machines = json!([{"players": names}]).to_string();
        let switch = ffi::ui_api().map(|api| {
            ffi::buffered(|buf, cap| unsafe { (api.wz_warpui_switch_list_json)(c(&machines).as_ptr(), c(super::GAME_ID).as_ptr(), c(&recent_json(&names)).as_ptr(), buf, cap) })
        });
        let options = options_json(&self.settings, (!self.live_map.is_empty()).then_some(self.live_speed), &self.live_rules);
        let main = me;
        let save_hint = self.save_summary();
        let width = 1180.0 - 32.0;
        let columns = (((width + 12.0) / (150.0 + 12.0)) as usize).max(1);
        let host = self.host.as_mut().expect("checked");
        host.set("seats", state.to_string());
        host.set("inputs", Value::Array(inputs).to_string());
        host.set("accounts", Value::Array(accounts).to_string());
        host.set("main", json!(main).to_string());
        host.set("figures", Value::Object(figures).to_string());
        host.set("figure_values", Value::Object(figure_values).to_string());
        host.set("saves", saves.clone());
        if let Some(sw) = switch {
            host.set("switch", format!("{{\"list\":{sw},\"columns\":{columns}}}"));
        }
        if options != self.last_options {
            host.set("options", options.clone());
            self.last_options = options;
        }
        // What the kit's view leaves to VERA.
        let x = &mut host.extra;
        x.game = t("Yuri's Revenge");
        x.subtitle = if self.online { t("Online") } else { map_label(if self.live_map.is_empty() { &self.settings.map } else { &self.live_map }) };
        x.seats = seat_looks;
        x.seat_order = order;
        x.players = looks;
        x.inputs = input_looks;
        x.max_seats = 8;
        x.devices = if self.online { self.players.len().max(1) } else { 1 };
        x.players_in_round = names;
        x.crest_names = [t("ALLIED"), t("SOVIET"), t("YURI")];
        x.switch_columns = columns;
        x.cover_detail = catalog_players().iter().map(|(id, n)| (id.clone(), tf("up to {n} players", &[("n", n)]))).collect();
        x.save_seats.clear();
        x.save_sub.clear();
        for s in &saves_v {
            let id = s["id"].as_str().unwrap_or_default().to_owned();
            let seats: Vec<(Rgba, u8)> = s["seats"].as_array().map(|a| a.iter().map(|p| (parse_rgb(p["colour"].as_str().unwrap_or("")), p["variant"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0))).collect()).unwrap_or_default();
            x.save_seats.insert(id.clone(), seats);
            let when = s["created"].as_i64().map(time_text).unwrap_or_default();
            let sub = if s["name"].is_string() { format!("{} · {when}", s["summary"].as_str().unwrap_or_default()) } else { when };
            x.save_sub.insert(id, sub);
        }
        x.save_hint = save_hint;
        x.saves_newest = saves_v.iter().filter_map(|s| s["created"].as_i64()).max().map(time_text).unwrap_or_default();
        let typing = self.typing_save;
        x.save_text = typing.then(|| host.view.rows.iter().flat_map(|r| &r.cells).find(|c| c.kind == "name_field").map(|c| c.label.clone()).unwrap_or_default());
    }

    /// The automatic name of a save now: mode · map · players + AI.
    fn save_summary(&self) -> String {
        let humans = self.houses.iter().filter(|h| h.kind == HouseControl::Players).count();
        let ai = self.houses.iter().filter(|h| level_of(h.kind).is_some()).count();
        let map = map_label(if self.live_map.is_empty() { &self.settings.map } else { &self.live_map });
        let who = if ai > 0 { tf("{p} players + {a} AI", &[("p", &humans), ("a", &ai)]) } else { tf("{p} players", &[("p", &humans)]) };
        format!("{} · {map} · {who}", t(&self.settings.mode))
    }

    /// The seats of a save's preview (colour as "#rrggbb", faction as variant).
    pub(super) fn preview_seats(&self) -> Vec<Value> {
        self.houses
            .iter()
            .map(|h| json!({"colour": format!("#{:02x}{:02x}{:02x}", h.color[0], h.color[1], h.color[2]), "variant": h.side.to_string(), "ai": level_of(h.kind).is_some()}))
            .collect()
    }

    pub(super) fn save_entry(&self, name: Option<String>, auto: Option<Value>) -> String {
        let created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut e = json!({"summary": self.save_summary(), "created": created, "seats": self.preview_seats(), "player_set": ""});
        if let Some(n) = name {
            e["name"] = json!(n);
        }
        if let Some(a) = auto {
            e["auto"] = a;
        }
        e.to_string()
    }

    // ---- input --------------------------------------------------------------

    /// A key in the match while the menu is open (the keyboard is a spare
    /// controller: arrows, Enter, Esc, Q/E). `text`: what the key types.
    pub(super) fn key(&mut self, code: KeyCode, pressed: bool, repeat: bool, text: Option<&str>) {
        let Some(h) = self.host.as_mut() else { return };
        if h.who.is_some() {
            if pressed && !repeat {
                let input = h.who.as_ref().map(|w| w.active.clone()).unwrap_or_default();
                let typing = h.who.as_ref().is_some_and(|w| w.model.typing().iter().any(|(k, _)| *k == input));
                if typing && let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control()) && !t.is_empty()) {
                    // Typed letters go to the shared keyboard's text directly.
                    if let Some(w) = h.who.as_mut() {
                        let events = w.model.type_text(&input, t);
                        WHO_PENDING.with_borrow_mut(|p| p.extend(events));
                    }
                    return;
                }
                let b = match code {
                    KeyCode::ArrowUp => Some(WpButton::DUp),
                    KeyCode::ArrowDown => Some(WpButton::DDown),
                    KeyCode::ArrowLeft => Some(WpButton::DLeft),
                    KeyCode::ArrowRight => Some(WpButton::DRight),
                    KeyCode::Enter | KeyCode::Space => Some(WpButton::A),
                    KeyCode::Tab => Some(WpButton::View),
                    KeyCode::Escape => Some(if typing { WpButton::B } else { WpButton::Start }),
                    KeyCode::Backspace if typing => Some(WpButton::X),
                    _ => None,
                };
                if let Some(b) = b {
                    h.who_press(&input, b);
                }
            }
            return;
        }
        if !h.is_open() {
            return;
        }
        let field = h.focused_kind() == Some("name_field");
        if pressed && field {
            if code == KeyCode::Backspace {
                h.backspace();
                self.typing_save = true;
                return;
            }
            if let Some(t) = text.filter(|t| !t.is_empty() && t.chars().all(|c| !c.is_control())) {
                h.type_text(t);
                self.typing_save = true;
                return;
            }
        }
        let intent = match code {
            KeyCode::ArrowUp => ui::UP,
            KeyCode::ArrowDown => ui::DOWN,
            KeyCode::ArrowLeft => ui::LEFT,
            KeyCode::ArrowRight => ui::RIGHT,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => ui::ACCEPT,
            KeyCode::Escape => ui::BACK,
            KeyCode::KeyQ | KeyCode::PageUp => "prev_tab",
            KeyCode::KeyE | KeyCode::PageDown => "next_tab",
            _ => return,
        };
        if matches!(intent, "up" | "down" | "left" | "right") {
            if !repeat {
                h.hold("keyboard", intent, pressed, Source::Keyboard);
            }
        } else if pressed && !repeat {
            if intent == ui::ACCEPT && field {
                // Enter in the name field saves (as the prototype).
                self.typing_save = false;
            }
            h.input("keyboard", intent, Source::Keyboard);
        }
        if !matches!(h.focused_kind(), Some("name_field")) {
            self.typing_save = false;
        }
    }

    /// A button edge of one controller (`device` its instance id).
    pub(super) fn pad_button(&mut self, device: &str, button: super::gamepad::Button, pressed: bool) {
        use super::gamepad::Button as B;
        let key = self.local.iter().find(|i| i.device == device).map(|i| i.key.clone()).unwrap_or_else(|| device.to_owned());
        let Some(h) = self.host.as_mut() else { return };
        if h.who.is_some() {
            if pressed {
                let b = match button {
                    B::A => WpButton::A,
                    B::B => WpButton::B,
                    B::X => WpButton::X,
                    B::Y => WpButton::Y,
                    B::LB => WpButton::Lb,
                    B::RB => WpButton::Rb,
                    B::LT => WpButton::Lt,
                    B::RT => WpButton::Rt,
                    B::L3 => WpButton::L3,
                    B::R3 => WpButton::R3,
                    B::Up => WpButton::DUp,
                    B::Down => WpButton::DDown,
                    B::Left => WpButton::DLeft,
                    B::Right => WpButton::DRight,
                    B::Start => WpButton::Start,
                    B::View => WpButton::View,
                };
                h.who_press(&key, b);
            }
            return;
        }
        if h.view.remap.is_some() {
            if pressed {
                h.remap_press(&format!("{button:?}").to_ascii_lowercase());
            }
            return;
        }
        let intent: &'static str = match button {
            B::Up => ui::UP,
            B::Down => ui::DOWN,
            B::Left => ui::LEFT,
            B::Right => ui::RIGHT,
            B::A => ui::ACCEPT,
            B::B => ui::BACK,
            B::X => "restart",
            B::Y => "main_menu",
            B::LB => "prev_tab",
            B::RB => "next_tab",
            B::Start => "start",
            B::View => "view",
            _ => return,
        };
        self.typing_save = false;
        if matches!(intent, "up" | "down" | "left" | "right") {
            h.hold(&key, intent, pressed, Source::Pad);
        } else if pressed {
            h.input(&key, intent, Source::Pad);
        }
    }

    /// A stick of one controller (-1..1, y down).
    pub(super) fn pad_stick(&mut self, device: &str, left: bool, x: f32, y: f32) {
        let key = self.local.iter().find(|i| i.device == device).map(|i| i.key.clone()).unwrap_or_else(|| device.to_owned());
        let Some(h) = self.host.as_mut() else { return };
        if h.who.is_some() {
            h.who_stick(&key, left, x, y);
            return;
        }
        if !left {
            return;
        }
        // The left stick is the d-pad from 60 % on.
        let dir = if x.abs() >= y.abs() && x.abs() >= ui::STICK_THRESHOLD {
            Some(if x > 0.0 { ui::RIGHT } else { ui::LEFT })
        } else if y.abs() >= ui::STICK_THRESHOLD {
            Some(if y > 0.0 { ui::DOWN } else { ui::UP })
        } else {
            None
        };
        let skey = format!("{key}/stick");
        STICKS.with_borrow_mut(|m| {
            let was = m.get(&skey).copied().flatten();
            if was != dir {
                if let Some(w) = was {
                    h.hold(&key, w, false, Source::Pad);
                }
                if let Some(d) = dir {
                    h.hold(&key, d, true, Source::Pad);
                }
                m.insert(skey.clone(), dir);
            }
        });
    }

    /// A left click at window pixels; `true` when the menu took it.
    pub(super) fn click(&mut self, x: f32, y: f32) -> bool {
        let Some(h) = self.host.as_mut() else { return false };
        if !h.is_open() && h.who.is_none() {
            return false;
        }
        let Some(target) = h.click(x, y) else { return true };
        self.typing_save = false;
        let v: Value = serde_json::from_str(&target).unwrap_or(Value::Null);
        if h.who.is_some() {
            let active = h.who.as_ref().map(|w| w.active.clone()).unwrap_or_default();
            if let Some(b) = v.get("wp").and_then(|b| serde_json::from_value::<WpButton>(b.clone()).ok()) {
                h.who_press(&active, b);
            } else if let Some(j) = v.get("wp_item").and_then(Value::as_u64) {
                // A tap on an entry chooses it for the active input.
                if let Some(w) = &mut h.who {
                    let item = w.model.list().get(j as usize).cloned();
                    let events = match item {
                        Some(super::ui::who_plays::ListItem::Account(i)) => {
                            let id = w.model.accounts().get(i).map(|a| a.id.clone()).unwrap_or_default();
                            w.model.choose(&active, Some(Pick::Account(id)))
                        }
                        _ => {
                            // Move this input's cursor there, then A.
                            let mut out = Vec::new();
                            for _ in 0..64 {
                                match w.model.cursor(&active) {
                                    Some(c) if c == j as usize => break,
                                    Some(c) if c > j as usize => out.extend(w.model.press(&active, WpButton::DLeft)),
                                    Some(_) => out.extend(w.model.press(&active, WpButton::DRight)),
                                    None => break,
                                }
                            }
                            out.extend(w.model.press(&active, WpButton::A));
                            out
                        }
                    };
                    for e in events {
                        WHO_PENDING.with_borrow_mut(|p| p.push(e));
                    }
                }
            }
            return true;
        }
        if let Some(tab) = v.get("tab") {
            h.kit_click(&json!({"tab": tab}).to_string());
        } else if v.get("footer").is_some() || v.get("choice").is_some() || v.get("step").is_some() {
            h.kit_click(&target);
        } else if v.get("back").is_some() {
            // "‹ Overview": everybody's cursor is done.
            for _ in 0..4 {
                if h.view.cards.is_none() {
                    break;
                }
                h.input("keyboard", ui::BACK, Source::Keyboard);
            }
        } else if let Some(seat) = v.get("card").and_then(Value::as_u64) {
            // A card row: the keyboard's cursor goes there; a second click acts.
            let row = v["row"].as_u64().unwrap_or(0) as usize;
            let cur = h.view.cards.as_ref().and_then(|c| c.cursors.iter().find(|c| c.controller == "keyboard").map(|c| (c.seat, c.row)));
            if cur.is_some_and(|(s, _)| s != seat as u32) {
                h.cards_focus("keyboard", seat as u32);
            }
            if let Some(item) = v.get("item").and_then(Value::as_u64) {
                let sel = h.view.cards.as_ref().and_then(|c| c.cursors.iter().find(|c| c.controller == "keyboard")).and_then(|c| c.list.as_ref()).map_or(0, |l| l.selected);
                let (n, dir) = if item as usize >= sel { (item as usize - sel, ui::DOWN) } else { (sel - item as usize, ui::UP) };
                for _ in 0..n {
                    h.input("keyboard", dir, Source::Keyboard);
                }
                h.input("keyboard", ui::ACCEPT, Source::Keyboard);
            } else {
                let now = h.view.cards.as_ref().and_then(|c| c.cursors.iter().find(|c| c.controller == "keyboard")).map_or(0, |c| c.row);
                if now == row && cur.is_some_and(|(s, _)| s == seat as u32) {
                    h.input("keyboard", ui::ACCEPT, Source::Keyboard);
                } else {
                    let (n, dir) = if row >= now { (row - now, ui::DOWN) } else { (now - row, ui::UP) };
                    for _ in 0..n {
                        h.input("keyboard", dir, Source::Keyboard);
                    }
                }
            }
        } else if v.get("row").is_some() {
            h.kit_click(&target);
            if h.focused_kind() == Some("name_field") {
                self.typing_save = true;
            }
        }
        true
    }

    pub(super) fn wheel(&mut self, lines: f32) {
        if let Some(h) = self.host.as_mut() {
            h.wheel(lines);
        }
    }

    // ---- every frame --------------------------------------------------------

    /// Time, the kit's events turned into actions; the next action to carry out.
    pub(super) fn tick(&mut self, now: Instant) -> Option<Action> {
        if let Some(rx) = &self.loading
            && let Ok(games) = rx.try_recv()
        {
            self.games = Some(games);
            self.loading = None;
        }
        if let Some((text, since)) = self.notice.take() {
            if now.duration_since(since) < NOTICE {
                if let Some(h) = self.host.as_mut() {
                    h.toast(&text);
                }
            }
        }
        if self.host.is_some() && self.is_open() {
            self.sync();
        }
        let (events, mut who) = match self.host.as_mut() {
            Some(h) => {
                h.tick();
                (h.events(), h.who_events())
            }
            None => (Vec::new(), Vec::new()),
        };
        for e in events {
            self.event(e);
        }
        who.extend(WHO_PENDING.with_borrow_mut(std::mem::take));
        for e in who {
            self.who_event(e);
        }
        self.actions.pop_front()
    }

    fn toast(&mut self, text: &str) {
        if let Some(h) = self.host.as_mut() {
            h.toast(text);
        }
    }

    fn house_of_seat(&self, seat: u64) -> Option<u8> {
        u8::try_from(seat).ok().filter(|s| self.houses.iter().any(|h| h.index == *s))
    }

    fn sender_of(&self, player: u64) -> i8 {
        if self.online && player < 100 { player as i8 } else { self.my_sender }
    }

    fn control(&mut self, house: u8, control: HouseControl, sender: i8) {
        self.actions.push_back(Action::Control { house, control, sender });
    }

    /// One seat command of the kit, as VERA's House control.
    fn seat(&mut self, cmd: &Value) {
        let (name, a) = match cmd {
            Value::String(s) => (s.as_str(), &Value::Null),
            Value::Object(m) => match m.iter().next() {
                Some((k, v)) => (k.as_str(), v),
                None => return,
            },
            _ => return,
        };
        let seat = a.get("seat").and_then(Value::as_u64).and_then(|s| self.house_of_seat(s));
        let shared = shared_level(&self.settings);
        match name {
            "take" | "take_also" | "share" => {
                if let (Some(h), Some(p)) = (seat, a.get("player").and_then(Value::as_u64)) {
                    let sender = self.sender_of(p);
                    if p >= 100 && !self.online {
                        // A second local account: VERA plays one House per process.
                        self.toast(&t("Every controller here plays the same House: VERA runs one player per window"));
                    }
                    self.control(h, HouseControl::Players, sender);
                }
            }
            "let_go" => {
                if let Some(h) = seat {
                    let ai = self.idle_ai.get(&h).copied().unwrap_or(false);
                    self.control(h, if ai { control_of(shared) } else { HouseControl::Nobody }, -1);
                }
            }
            "set_when_idle" => {
                if let Some(h) = seat {
                    self.idle_ai.insert(h, a["when"] == "ai");
                }
            }
            "add_shared_ai" => self.actions.push_back(Action::AddHouse { ally: -1, control: control_of(shared) }),
            "add_seat" => {
                let control = match &a["control"] {
                    Value::Object(m) if m.contains_key("ai") => control_of(a["control"]["ai"]["level"].as_u64().unwrap_or(2) as u16),
                    _ => HouseControl::Nobody,
                };
                self.actions.push_back(Action::AddHouse { ally: -1, control });
            }
            "set_ai_shared" => {
                if let Some(h) = seat {
                    self.own_ai.remove(&h);
                    self.control(h, control_of(shared), -1);
                }
            }
            "set_ai_all" => {
                let level = a["level"].as_u64().unwrap_or(2) as u16;
                self.settings.ai_level = level_name(level).to_owned();
                self.actions.push_back(Action::Settings(self.settings.clone()));
                let houses: Vec<u8> = self.houses.iter().filter(|h| level_of(h.kind).is_some() && !self.own_ai.contains(&h.index)).map(|h| h.index).collect();
                for h in houses {
                    self.control(h, control_of(level), -1);
                }
            }
            "set_ai" => {
                if let Some(h) = seat {
                    self.own_ai.insert(h);
                    self.control(h, control_of(a["level"].as_u64().unwrap_or(2) as u16), -1);
                }
            }
            "set_idle" => {
                if let Some(h) = seat {
                    self.control(h, HouseControl::Nobody, -1);
                }
            }
            "remove_seat" => {
                if let Some(h) = seat {
                    self.control(h, HouseControl::Remove, -1);
                }
            }
            "release" => {
                let p = a["player"].as_u64().unwrap_or(0);
                let sender = self.sender_of(p);
                let houses: Vec<u8> = self.houses.iter().filter(|h| h.kind == HouseControl::Players && (h.senders.contains(&sender) || (!self.online && h.mine))).map(|h| h.index).collect();
                for h in houses {
                    self.control(h, HouseControl::Nobody, -1);
                }
            }
            "swap" => {
                let (Some(x), Some(y)) = (a["a"].as_u64().and_then(|s| self.house_of_seat(s)), a["b"].as_u64().and_then(|s| self.house_of_seat(s))) else { return };
                let cx = self.houses.iter().find(|h| h.index == x).map(|h| (h.kind, h.senders.first().copied().unwrap_or(-1)));
                let cy = self.houses.iter().find(|h| h.index == y).map(|h| (h.kind, h.senders.first().copied().unwrap_or(-1)));
                if let (Some(cx), Some(cy)) = (cx, cy) {
                    self.control(x, cy.0, cy.1);
                    self.control(y, cx.0, cx.1);
                }
            }
            _ => {}
        }
    }

    fn option(&mut self, id: &str, value: &str) {
        use crate::sim::match_rules::MatchRule;
        let s = &mut self.settings;
        let mut next_match = true;
        match id {
            "mode" => s.mode = value.to_owned(),
            "map" => s.map = value.to_owned(),
            "credits" => s.credits = value.parse().unwrap_or(s.credits),
            "speed" => {
                let v: u32 = value.parse().unwrap_or(s.speed).min(6);
                s.speed = v;
                self.actions.push_back(Action::Speed(v as i32));
            }
            "local_players" => s.local_players = value.parse().unwrap_or(1),
            "split_together" => s.split_together = value == "1",
            "online_ai" => s.online_ai = value.parse().unwrap_or(s.online_ai),
            "archon" => s.archon = value.to_owned(),
            "ranked" => {
                next_match = false;
                self.actions.push_back(Action::Ranked(value == "queue"));
            }
            "upgrades" => {
                next_match = false;
                if (value == "on") != super::show_upgrades() {
                    self.actions.push_back(Action::ShowUpgrades);
                }
            }
            "profiler" => {
                next_match = false;
                self.actions.push_back(Action::Profiler);
            }
            "skip" => {
                next_match = false;
                if let Ok(m) = value.parse::<u32>()
                    && m > 0
                {
                    self.actions.push_back(Action::Skip(m));
                }
            }
            other => {
                if let Some(i) = other.strip_prefix("rule").and_then(|i| i.parse::<usize>().ok())
                    && let Some(r) = MatchRule::ALL.get(i)
                {
                    let v: u8 = value.parse().unwrap_or(0);
                    s.set_rule(*r, v);
                    self.actions.push_back(Action::Rule(*r, v));
                } else if let Some(i) = other.strip_prefix("code").and_then(|i| i.parse::<usize>().ok())
                    && let Some(o) = super::map_code::OPTIONS.get(i)
                {
                    super::map_code::set_choice(o, &mut s.map_code, value);
                }
            }
        }
        if next_match {
            self.actions.push_back(Action::Settings(self.settings.clone()));
        }
    }

    /// One event of the kit.
    fn event(&mut self, e: Value) {
        let (name, a) = match &e {
            Value::String(s) => (s.clone(), Value::Null),
            Value::Object(m) => match m.iter().next() {
                Some((k, v)) => (k.clone(), v.clone()),
                None => return,
            },
            _ => return,
        };
        match name.as_str() {
            "resume" => {}
            "seat" => self.seat(&a),
            "option" => {
                if let Some(g) = a.get("game") {
                    let (id, value) = (g["id"].as_str().unwrap_or_default().to_owned(), g["value"].as_str().unwrap_or_default().to_owned());
                    self.option(&id, &value);
                    if let Some(h) = self.host.as_mut() {
                        h.apply_option(&a.to_string());
                    }
                    self.last_options.clear();
                } else if let Some(h) = self.host.as_mut() {
                    h.apply_option(&a.to_string());
                }
            }
            "figure" => {
                let seat = a["seat"].as_u64().and_then(|s| self.house_of_seat(s));
                if a["id"] == "side" {
                    let mine = seat.is_some_and(|s| self.houses.iter().any(|h| h.index == s && h.mine));
                    if mine {
                        self.settings.side = a["value"].as_str().unwrap_or("Random").to_owned();
                        self.actions.push_back(Action::Settings(self.settings.clone()));
                    }
                    self.toast(&t("The country changes from the next match: a running base cannot change sides"));
                }
            }
            "autosave" => self.actions.push_back(Action::Save { name: None, auto: Some(a) }),
            "map_change" => {
                let map = a["value"].as_str().unwrap_or_default().to_owned();
                if map == RANDOM_EXACT || map == RANDOM_AT_LEAST {
                    self.toast(&t("A random map is drawn at the next restart"));
                } else {
                    self.actions.push_back(Action::ChangeMap(map));
                }
            }
            "restart" => self.actions.push_back(Action::NewMatch(self.settings.clone())),
            "main_menu" => self.actions.push_back(Action::QuitToMenu),
            "quit" => self.actions.push_back(Action::QuitGame),
            "save" => self.actions.push_back(Action::Save { name: a["name"].as_str().map(str::to_owned), auto: None }),
            "load" => self.actions.push_back(Action::Load(a["save"].as_str().unwrap_or_default().to_owned())),
            "rename" => {
                if let Some(h) = self.host.as_mut() {
                    h.saves_rename(a["save"].as_str().unwrap_or_default(), a["name"].as_str().unwrap_or_default());
                }
            }
            "delete" => {
                if let Some(h) = self.host.as_mut() {
                    h.saves_delete(a["save"].as_str().unwrap_or_default());
                }
            }
            "warp" => {
                let id = a["game"].as_str().unwrap_or_default().to_owned();
                let name = self.games.as_ref().and_then(|g| g.iter().find(|g| g.id == id).map(|g| g.name.clone())).unwrap_or_else(|| id.clone());
                self.actions.push_back(Action::Switch { id, name });
            }
            "remove_seat" => {
                if let Some(h) = a["seat"].as_u64().and_then(|s| self.house_of_seat(s)) {
                    self.control(h, HouseControl::Remove, -1);
                }
            }
            "remapped" => {
                if let Some(api) = ffi::ui_api() {
                    let input = a["input"].as_str().unwrap_or_default();
                    // SAFETY: NUL-terminated strings.
                    unsafe { (api.wz_controller_set_remap)(c(input).as_ptr(), c(&a["remap"].to_string()).as_ptr()) };
                }
            }
            "action" => self.action(&a),
            other => log::debug!("Warpzone: warp menu event {other} not used"),
        }
    }

    /// A Players-tab action (kit `roster::Action`).
    fn action(&mut self, a: &Value) {
        let (name, v) = match a {
            Value::String(s) => (s.as_str(), &Value::Null),
            Value::Object(m) => match m.iter().next() {
                Some((k, v)) => (k.as_str(), v),
                None => return,
            },
            _ => return,
        };
        match name {
            "seat" => self.seat(v),
            "assign_input" => {
                let input = v["input"].as_str().unwrap_or_default().to_owned();
                let pick = match &v["holder"] {
                    Value::Object(m) if m.contains_key("account") => Some(Pick::Account(m["account"].as_str().unwrap_or_default().to_owned())),
                    Value::String(s) if s == "guest" => Some(Pick::Guest(None)),
                    _ => None,
                };
                self.assign(&input, pick);
            }
            "new_account" | "link_code" => {
                // The list of "Who plays?" has both, typed on its shared keyboard.
                let input = v["input"].as_str().unwrap_or_default().to_owned();
                self.ask_who(Some(vec![input.clone()]), t("Who plays?"));
                if let Some(h) = self.host.as_mut() {
                    h.who_press(&input, WpButton::View);
                }
            }
            "give_figure" => {
                let p = v["player"].as_u64().unwrap_or(0);
                if p >= 100 && !self.online {
                    self.toast(&t("Every controller here plays the same House: VERA runs one player per window"));
                } else {
                    let sender = self.sender_of(p);
                    self.actions.push_back(Action::AddHouse { ally: -1, control: HouseControl::Players });
                    let _ = sender;
                }
            }
            "ask_main" => {
                let p = v["player"].as_u64().unwrap_or(0) as u32;
                let main = self.account_name(&self.main_account);
                let rows = json!([[t("Saves and settings"), main, "–"]]).to_string();
                if let Some(h) = self.host.as_mut() {
                    h.show_main_switch(p, &rows, false);
                }
            }
            "switch_main" => self.toast(&t("The main account is the one VERA was started with; start VERA as the other account to switch")),
            "invite" => self.toast(&t("Invite online from the Warpzone launcher: VERA joins the room's next match")),
            "remap" | "open_cards" | "close" => {}
            other => log::debug!("Warpzone: warp menu action {other} not used"),
        }
    }

    // ---- who plays ----------------------------------------------------------

    /// Stores who holds an input (this device's `controllers.json`).
    fn assign(&mut self, key: &str, pick: Option<Pick>) {
        let label = self.local.iter().find(|i| i.key == key).map(|i| i.label.clone()).unwrap_or_default();
        if let Some(api) = ffi::ui_api() {
            let holder = match &pick {
                Some(Pick::Account(a)) => json!({"account": a}),
                Some(Pick::Guest(_)) => json!("guest"),
                None => json!("nobody"),
            };
            // SAFETY: NUL-terminated strings.
            unsafe { (api.wz_controller_assign)(c(key).as_ptr(), c(&holder.to_string()).as_ptr(), c(&label).as_ptr()) };
        }
        if let Some(i) = self.local.iter_mut().find(|i| i.key == key) {
            i.pick = pick;
            i.answered = true;
        }
    }

    /// Opens "Who plays?" for this machine's inputs (`ask`: who must answer).
    pub(super) fn ask_who(&mut self, ask: Option<Vec<String>>, why: String) {
        let accounts: Vec<WpAccount> = self.accounts.iter().map(|(id, name)| WpAccount { id: id.clone(), name: name.clone() }).collect();
        let mut n = 0;
        let inputs: Vec<WpInput> = self
            .local
            .iter()
            .filter(|i| i.connected)
            .map(|i| {
                let tag = if i.pad {
                    n += 1;
                    format!("🎮{n}")
                } else {
                    "⌨".into()
                };
                WpInput { key: i.key.clone(), tag, pad: i.pad, current: i.pick.clone() }
            })
            .collect();
        if let Some(h) = self.host() {
            h.who_open(inputs, ask, accounts, why);
        }
    }

    fn who_event(&mut self, e: WpEvent) {
        match e {
            WpEvent::Notice(n) => {
                use super::ui::who_plays::Notice;
                let text = match n {
                    Notice::Moved { account, to, from } => tf("{account} moved to {to} · {from} has nobody", &[("account", &account), ("to", &to), ("from", &from)]),
                    Notice::ButtonFree(b) => {
                        let glyph = self.host.as_ref().and_then(|h| h.who.as_ref()).map(|w| w.model.glyph(b).to_owned()).unwrap_or_default();
                        tf("{button} is free · create a new account under ⧉ List", &[("button", &glyph)])
                    }
                    Notice::NameTaken(name) => tf("{name} exists already · just choose it in the list", &[("name", &name)]),
                    Notice::LinkCodeShort => t("The link code has 6 characters"),
                    Notice::NoButtons(i) => tf("{input} has no buttons to remap", &[("input", &i)]),
                };
                self.toast_who(&text);
            }
            WpEvent::NewAccount { input, name } => {
                let created = ffi::api().zip(ffi::ui_api()).and_then(|(api, ui)| {
                    // SAFETY: a NUL-terminated name; NULL or an owned string.
                    let ptr = unsafe { (ui.wz_accounts_create)(c(&name).as_ptr()) };
                    ffi::owned(api, ptr)
                });
                match created.and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
                    Some(acc) => {
                        let id = acc["id"].as_str().unwrap_or_default().to_owned();
                        self.accounts.push((id.clone(), name.clone()));
                        if let Some(w) = self.host.as_mut().and_then(|h| h.who.as_mut()) {
                            w.model.add_account(WpAccount { id: id.clone(), name: name.clone() });
                            w.model.choose(&input, Some(Pick::Account(id.clone())));
                            let button = w.model.button_of(&id).map(|b| w.model.glyph(b).to_owned());
                            let text = match button {
                                Some(b) => tf("New account {name} · button {b}", &[("name", &name), ("b", &b)]),
                                None => tf("New account {name} · in the list only", &[("name", &name)]),
                            };
                            self.toast_who(&text);
                        }
                    }
                    None => self.toast_who(&tf("Could not create {name}", &[("name", &name)])),
                }
            }
            WpEvent::LinkCode { input, code } => {
                // Checking a code asks the server: off the frame loop would be
                // better; it is short and only on demand.
                let linked = ffi::api().zip(ffi::ui_api()).and_then(|(api, ui)| {
                    // SAFETY: as above; NULL server = the default one.
                    let ptr = unsafe { (ui.wz_accounts_link)(c(&code).as_ptr(), std::ptr::null()) };
                    ffi::owned(api, ptr)
                });
                match linked.and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
                    Some(acc) => {
                        let id = acc["id"].as_str().unwrap_or_default().to_owned();
                        let name = acc["username"].as_str().or(acc["pending_name"].as_str()).unwrap_or(&id).to_owned();
                        self.accounts.push((id.clone(), name.clone()));
                        if let Some(w) = self.host.as_mut().and_then(|h| h.who.as_mut()) {
                            w.model.add_account(WpAccount { id: id.clone(), name: name.clone() });
                            w.model.choose(&input, Some(Pick::Account(id)));
                        }
                        self.toast_who(&tf("Code {code} ✓ · {name}'s account is on this device now", &[("code", &code), ("name", &name)]));
                    }
                    None => {
                        let why = ffi::api().map(ffi::last_error).unwrap_or_default();
                        self.toast_who(&tf("Code {code} did not work: {why}", &[("code", &code), ("why", &why)]));
                    }
                }
            }
            WpEvent::Remap { input } => {
                if let Some(h) = self.host.as_mut() {
                    h.who = None;
                }
                self.toast(&tf("Remap {input}: press each button as asked", &[("input", &input)]));
            }
            WpEvent::Started { picks } => {
                let mut out = Vec::new();
                for (key, pick) in picks {
                    self.assign(&key, pick.clone());
                    if let Some(p) = pick {
                        let name = match p {
                            Pick::Account(a) => self.account_name(&a),
                            Pick::Guest(n) => n.unwrap_or_else(|| t("Guest")),
                        };
                        out.push(name);
                    }
                }
                if let Some(h) = self.host.as_mut() {
                    h.who = None;
                }
                let line = if out.is_empty() { t("nobody") } else { out.join(", ") };
                self.notice = Some((tf("Off we go · {who} · remembered", &[("who", &line)]), Instant::now()));
                self.actions.push_back(Action::Settings(self.settings.clone()));
            }
        }
    }

    fn toast_who(&mut self, text: &str) {
        match self.host.as_mut() {
            Some(h) if h.who.is_some() => h.who_toast(text),
            _ => self.toast(text),
        }
    }

    /// The answered inputs to hand to the next game (kit `HandoffInput`).
    pub(super) fn handover_out(&self) -> String {
        let mut out: Vec<HandoffInput> = self.handover.iter().filter(|h| !self.local.iter().any(|i| i.key == h.key)).cloned().collect();
        for i in self.local.iter().filter(|i| i.answered) {
            let (plays, account) = match &i.pick {
                Some(Pick::Account(a)) => ("account", Some(a.clone())),
                Some(Pick::Guest(_)) => ("guest", None),
                None => ("nobody", None),
            };
            out.push(HandoffInput { device: i.device.clone(), key: i.key.clone(), label: i.label.clone(), plays: plays.into(), account });
        }
        serde_json::to_string(&out).unwrap_or_else(|_| "[]".into())
    }

    /// The menu (or "Who plays?") as the window's top panel.
    pub(super) fn panel(&mut self, width: f32, height: f32) -> Option<OverlayPanel> {
        let h = self.host.as_mut()?;
        let layer = h.layer(width as u32, height as u32)?;
        Some(OverlayPanel { canvas: Some(layer), scale: 1.0, ..Default::default() })
    }
}

thread_local! {
    static STICKS: std::cell::RefCell<BTreeMap<String, Option<&'static str>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static WHO_PENDING: std::cell::RefCell<Vec<WpEvent>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn parse_rgb(s: &str) -> Rgba {
    u32::from_str_radix(s.trim_start_matches('#'), 16).map_or(hex(0x43a047), hex)
}

/// "heute 23:11" / "Di., 17.11. 21:15" (local time).
fn time_text(unix: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let offset = local_offset();
    let day = |t: i64| (t + offset).div_euclid(86_400);
    let secs = (unix + offset).rem_euclid(86_400);
    let hm = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    if day(unix) == day(now) {
        return format!("{} {hm}", t("today"));
    }
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = day(unix) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][day(unix).rem_euclid(7) as usize];
    format!("{}, {d}.{m}. {hm}", t(wd))
}

/// Days since 1970 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year of a day since 1970.
fn year_of(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    yoe + era * 400 + i64::from(mp >= 10)
}

/// Seconds east of UTC for the save list's times: `VERA_UTC_OFFSET_MINUTES`,
/// else Central European time with its summer time (the players' zone;
/// there is no portable, thread-safe way to ask the system).
fn local_offset() -> i64 {
    if let Some(m) = std::env::var("VERA_UTC_OFFSET_MINUTES").ok().and_then(|m| m.parse::<i64>().ok()) {
        return m * 60;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let y = year_of(now.div_euclid(86_400));
    // The last Sundays of March and October, 01:00 UTC.
    let last_sunday = |m: i64| {
        let last = days_from_civil(y, m, 31);
        last - (last + 4).rem_euclid(7)
    };
    let start = last_sunday(3) * 86_400 + 3600;
    let end = last_sunday(10) * 86_400 + 3600;
    if (start..end).contains(&now) { 7200 } else { 3600 }
}

/// Most players per game, from the launcher's catalog cache (`<home>/catalog.json`).
fn catalog_players() -> &'static BTreeMap<String, u64> {
    static PLAYERS: std::sync::OnceLock<BTreeMap<String, u64>> = std::sync::OnceLock::new();
    PLAYERS.get_or_init(|| {
        let home = std::env::var_os("WARPZONE_HOME").map(std::path::PathBuf::from).or_else(|| {
            if cfg!(windows) {
                std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("warpzone"))
            } else {
                std::env::var_os("XDG_DATA_HOME")
                    .map(std::path::PathBuf::from)
                    .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
                    .map(|d| d.join("warpzone"))
            }
        });
        let list: Vec<Value> = home.and_then(|h| std::fs::read(h.join("catalog.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        list.iter()
            .filter_map(|g| {
                let f = &g["features"];
                let n = f["online_players"].as_u64().or(f["local_players"].as_u64()).or(g["local_players"].as_u64())?;
                Some((g["id"].as_str()?.to_owned(), n))
            })
            .collect()
    })
}

/// The games these players played last (VERA's own record, newest first).
fn recent_json(names: &[String]) -> String {
    let path = super::warp_state::state_dir().map(|d| d.join("recent.json"));
    let value: Value = path.and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let Some(api) = ffi::ui_api() else { return "[]".into() };
    let csv = names.join(",");
    let values = json!([value]).to_string();
    ffi::buffered(|buf, cap| unsafe { (api.wz_warpui_recent_json)(c(&csv).as_ptr(), c(&values).as_ptr(), buf, cap) })
}

/// Remembers that these players play `game` now (the switch list's "played last").
pub(super) fn record_played(names: &[String], game: &str) {
    let Some(path) = super::warp_state::state_dir().map(|d| d.join("recent.json")) else { return };
    let value: Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let Some(api) = ffi::ui_api() else { return };
    let csv = names.join(",");
    let values = json!([value]).to_string();
    let out = ffi::buffered(|buf, cap| unsafe { (api.wz_warpui_record_played_json)(c(&csv).as_ptr(), c(&values).as_ptr(), c(game).as_ptr(), buf, cap) });
    if !out.is_empty() {
        let _ = std::fs::write(path, out);
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn ai_strengths_round_trip_and_colours_have_names() {
        for level in 0..ai_levels().len() as u16 {
            assert_eq!(level_of(control_of(level)), Some(level));
        }
        assert_eq!(level_of(HouseControl::Players), None);
        assert_eq!(colour_name("DarkRed", [0, 0, 0]), t("Red"));
        assert_eq!(colour_name("", [230, 200, 40]), t("Gold"));
    }

    #[test]
    fn the_setup_parses_as_json_with_every_option_value_present() {
        let s = Settings::default();
        let setup: Value = serde_json::from_str(&setup_json(&s)).unwrap();
        assert_eq!(setup["tree"]["nodes"][1]["option"]["map"], json!(true));
        let state: Value = serde_json::from_str(&options_json(&s, None, &[])).unwrap();
        assert!(state["values"]["rule0"].is_string());
    }
}
