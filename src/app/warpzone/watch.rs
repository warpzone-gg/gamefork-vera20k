//! *(VERA, Warpzone fork)* Spectators of an online warp match.
//!
//! The host's room lets anybody watch (`"spectators": "everyone"`). A
//! spectator (the launcher's Watch: `--warpzone-warp --warpzone-join <room>`
//! with `WARPZONE_SPECTATE=1`) joins with `wz_join_spectator`: it holds no
//! seat and nothing it sends reaches the host. The host sends it a save of
//! the running match, then every frame's recorded commands (its replay log,
//! `sim::replay::ReplayTick`) on [`net::CHANNEL_STREAM`]. The spectator
//! restores the save and plays the frames as a replay
//! (`ReplayPlayback::follow`): the whole map in view ([`super::spectate`]),
//! no orders (playback takes none), and a state hash that differs from the
//! host's stops it, as in any replay. When the host's match restarts (a
//! player comes in), every spectator gets a new save.
//!
//! The stream is VERA's own, not libwarpzone's `wz_spectator_feed`: that
//! one drives the game through callbacks on the client's thread, and VERA's
//! client lives on [`super::net`]'s thread, away from the simulation.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::net::{self, Net, ToNet};
use super::warp_state::{Settings, WarpState};
use crate::app::state::AppState;
use crate::sim::replay::{ReplayHeader, ReplayTick};

/// Bytes of one stream chunk (libwarpzone carries at most 1100 per message).
const CHUNK: usize = 1024;
const KIND_SAVE: u8 = 0;
const KIND_TICKS: u8 = 1;

/// Sends one stream message, deflated, in chunks: `[kind][total u32][index
/// u32]` + data. Chunks of a message go out back to back on one reliable,
/// ordered channel, so they arrive whole and in order.
fn send(net: &Net, peer: u32, kind: u8, bytes: &[u8]) {
    let packed = {
        use std::io::Write;
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
        let _ = encoder.write_all(bytes);
        encoder.finish().unwrap_or_default()
    };
    let total = packed.len().div_ceil(CHUNK).max(1) as u32;
    let mut chunks: Vec<&[u8]> = packed.chunks(CHUNK).collect();
    if chunks.is_empty() {
        chunks.push(&[]);
    }
    for (index, chunk) in chunks.into_iter().enumerate() {
        let mut data = Vec::with_capacity(chunk.len() + 9);
        data.push(kind);
        data.extend_from_slice(&total.to_le_bytes());
        data.extend_from_slice(&(index as u32).to_le_bytes());
        data.extend_from_slice(chunk);
        net.send(ToNet::Send {
            peer: Some(peer),
            channel: net::CHANNEL_STREAM,
            data,
        });
    }
}

struct Watcher {
    peer: u32,
    name: String,
    /// The next frame (replay tick) to send; `None`: needs a save first.
    next: Option<u64>,
}

/// Host: the spectators and what each still needs.
#[derive(Default)]
pub(super) struct Feed {
    watchers: Vec<Watcher>,
}

impl Feed {
    pub(super) fn add(&mut self, peer: u32, name: String) {
        log::info!("Warpzone online: {name} watches (peer {peer})");
        self.watchers.retain(|w| w.peer != peer);
        self.watchers.push(Watcher {
            peer,
            name,
            next: None,
        });
    }

    pub(super) fn remove(&mut self, peer: u32) {
        self.watchers.retain(|w| {
            if w.peer == peer {
                log::info!("Warpzone online: {} stops watching", w.name);
            }
            w.peer != peer
        });
    }

    /// The match restarts: everybody watching needs its new save.
    pub(super) fn restart(&mut self) {
        for w in &mut self.watchers {
            w.next = None;
        }
    }

    pub(super) fn count(&self) -> usize {
        self.watchers.len()
    }

    /// Between frames of the running match: saves for new spectators, the
    /// recorded frames for the others.
    pub(super) fn poll(
        &mut self,
        state: &mut AppState,
        net: &Net,
        match_id: &str,
        settings: &Settings,
        seed: u32,
    ) {
        if self.watchers.iter().any(|w| w.next.is_none())
            && let Some((bytes, next)) = snapshot(state, match_id, settings, seed)
        {
            for w in self.watchers.iter_mut().filter(|w| w.next.is_none()) {
                log::info!(
                    "Warpzone online: sending the match to spectator {} ({} bytes, frames from {next})",
                    w.name,
                    bytes.len()
                );
                send(net, w.peer, KIND_SAVE, &bytes);
                w.next = Some(next);
            }
        }
        let Some(log) = state.match_state.match_diagnostics.replay_log() else {
            return;
        };
        // The newest frame may still get its scenario services
        // (`ReplayLog::apply_scenario_service`): it goes with the next poll.
        let end = log.ticks.len().saturating_sub(1);
        for w in &mut self.watchers {
            let Some(next) = w.next else { continue };
            let start = log.ticks.partition_point(|t| t.tick < next);
            if start >= end {
                continue;
            }
            if log.ticks[start].tick != next {
                log::warn!(
                    "Warpzone online: frame {next} is not in the log (it has {}): a new save for {}",
                    log.ticks[start].tick,
                    w.name
                );
                w.next = None;
                continue;
            }
            let batch = &log.ticks[start..end];
            match serde_json::to_vec(batch) {
                Ok(bytes) => {
                    send(net, w.peer, KIND_TICKS, &bytes);
                    w.next = Some(batch[batch.len() - 1].tick + 1);
                }
                Err(error) => log::warn!("Warpzone online: frames for spectators: {error}"),
            }
        }
    }
}

/// The running match as a save, with what a spectator needs to play on
/// from it: `[meta length u32][meta JSON][save]`, and the first frame after
/// it.
fn snapshot(
    state: &mut AppState,
    match_id: &str,
    settings: &Settings,
    seed: u32,
) -> Option<(Vec<u8>, u64)> {
    if *state.frontend.chrome.screen() != crate::ui::game_screen::GameScreen::InGame {
        return None;
    }
    let rt = state.match_state.sim_runtime.runtime()?;
    // Only between whole frames: a frame suspended in a network wait (or a
    // modal) would be saved halfway.
    let sim = &rt.simulation;
    if sim.pending_network_wait()
        || sim.pending_network_failure().is_some()
        || sim.pending_network_interruption().is_some()
        || sim.pending_outcome_wait().is_some()
    {
        return None;
    }
    let log = state.match_state.match_diagnostics.replay_log()?;
    // Every frame up to now is in the log; the save is the state after the
    // last one.
    let next = log
        .ticks
        .last()
        .map_or(rt.simulation.session().tick() + 1, |t| t.tick + 1);
    let meta = json!({
        "match": match_id,
        "settings": settings,
        "seed": seed,
        "header": log.header,
        "rules_hash": rt.resources.rules.simulation_config_hash(),
        "dummy": rt.simulation.effective_shared_cell_dummy().live_words(),
        "state_hash": rt.simulation.state_hash(),
        "hash_owners": rt
            .simulation
            .state_hash_owners()
            .iter()
            .map(|(n, h)| json!([n, h]))
            .collect::<Vec<_>>(),
        "next": next,
        "every_frame_network": state
            .match_state
            .live_network
            .as_ref()
            .is_some_and(|live| live.dispatches_every_frame()),
    });
    let path = match crate::app::persistence::commands::save_game_named(
        state,
        "Spectators",
        "warpzone_spectate.bin",
    ) {
        Ok(path) => path,
        Err(error) => {
            log::warn!("Warpzone online: save for spectators: {error}");
            return None;
        }
    };
    let save = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    let save = save.ok()?;
    let meta = meta.to_string().into_bytes();
    let mut bytes = Vec::with_capacity(4 + meta.len() + save.len());
    bytes.extend_from_slice(&(meta.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&meta);
    bytes.extend_from_slice(&save);
    Some((bytes, next))
}

/// A spectator: the host's stream, and the followed match.
pub(super) struct Follow {
    /// The message being received: kind, chunks so far.
    incoming: Option<(u8, Vec<u8>)>,
    /// A save that arrived: (meta, file), to load between frames.
    save: Option<(Value, PathBuf)>,
    /// Its spawn is loading; then the save is restored.
    spawned: Option<(Value, PathBuf)>,
    /// Frames before the playback is there.
    pending: Vec<ReplayTick>,
    /// The next frame the stream should bring.
    next: Option<u64>,
    /// The followed match runs (its save is loaded).
    pub(super) following: bool,
    /// Its playback stopped (told once).
    stopped: bool,
    /// The host restarted its match: start this process again.
    pub(super) relaunch: bool,
    pub(super) failed: Option<String>,
}

impl Follow {
    pub(super) fn new() -> Self {
        Self {
            incoming: None,
            save: None,
            spawned: None,
            pending: Vec::new(),
            next: None,
            following: false,
            stopped: false,
            relaunch: false,
            failed: None,
        }
    }

    /// One chunk of the host's stream.
    pub(super) fn on_chunk(&mut self, data: &[u8], save_dir: &std::path::Path) {
        let [kind, rest @ ..] = data else { return };
        if rest.len() < 8 {
            return;
        }
        let total = u32::from_le_bytes(rest[0..4].try_into().expect("4 bytes"));
        let index = u32::from_le_bytes(rest[4..8].try_into().expect("4 bytes"));
        if index == 0 {
            self.incoming = Some((*kind, Vec::new()));
        }
        let Some((_, buf)) = &mut self.incoming else {
            return;
        };
        buf.extend_from_slice(&rest[8..]);
        if index + 1 < total {
            return;
        }
        let (kind, packed) = self.incoming.take().expect("incoming");
        let bytes = {
            use std::io::Read;
            let mut out = Vec::new();
            if let Err(error) = flate2::read::DeflateDecoder::new(&packed[..]).read_to_end(&mut out)
            {
                log::warn!("Warpzone online: a broken stream message: {error}");
                return;
            }
            out
        };
        match kind {
            KIND_SAVE => self.on_save(&bytes, save_dir),
            KIND_TICKS => match serde_json::from_slice::<Vec<ReplayTick>>(&bytes) {
                Ok(ticks) => {
                    if let (Some(next), Some(first)) = (self.next, ticks.first())
                        && first.tick != next
                    {
                        log::warn!(
                            "Warpzone online: stream frame {} where {next} was due",
                            first.tick
                        );
                    }
                    self.next = ticks.last().map(|t| t.tick + 1).or(self.next);
                    self.pending.extend(ticks);
                }
                Err(error) => log::warn!("Warpzone online: stream frames: {error}"),
            },
            _ => {}
        }
    }

    fn on_save(&mut self, bytes: &[u8], save_dir: &std::path::Path) {
        let Some(len) = bytes
            .get(..4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")) as usize)
        else {
            return;
        };
        let (Some(meta), Some(save)) = (bytes.get(4..4 + len), bytes.get(4 + len..)) else {
            return;
        };
        let Ok(meta) = serde_json::from_slice::<Value>(meta) else {
            return;
        };
        let path = save_dir.join(format!("spectate_{}.bin", std::process::id()));
        if let Err(error) =
            std::fs::create_dir_all(save_dir).and_then(|()| std::fs::write(&path, save))
        {
            self.failed = Some(format!("cannot store the match: {error}"));
            return;
        }
        log::info!(
            "Warpzone online: the host's match arrived ({} bytes), frames from {}",
            save.len(),
            meta["next"]
        );
        // Frames of an earlier save do not belong to this one.
        self.pending.clear();
        self.next = meta["next"].as_u64();
        self.save = Some((meta, path));
    }

    /// Between frames: start the host's match for a save that arrived, hand
    /// the playback its frames. `true` while the match is being set up (the
    /// match screen goes for a moment).
    pub(super) fn poll(&mut self, state: &mut AppState, warp: &mut WarpState) -> bool {
        if let Some((meta, path)) = self.save.take() {
            self.spawn(state, warp, meta, path);
            return true;
        }
        if let Some((meta, path)) = self.spawned.take() {
            let loaded = *state.frontend.chrome.screen() == crate::ui::game_screen::GameScreen::InGame
                && state.match_state.sim_runtime.is_installed()
                && state.persistence.pending_load.is_none();
            if !loaded {
                self.spawned = Some((meta, path));
                return true;
            }
            self.load(state, &meta, &path);
            let _ = std::fs::remove_file(&path);
            return true;
        }
        self.hand_over(state);
        false
    }

    /// The frames received so far go to the playback.
    pub(super) fn hand_over(&mut self, state: &mut AppState) {
        if !self.following {
            return;
        }
        match state.match_state.match_diagnostics.live_playback_mut() {
            Ok(Some(playback)) => {
                if !self.pending.is_empty() {
                    playback.extend(self.pending.drain(..));
                }
            }
            Ok(None) => {}
            Err(error) => {
                if !self.stopped {
                    self.stopped = true;
                    self.failed = Some(format!("watching stopped: {error}"));
                }
            }
        }
    }

    /// The host's match as this machine's spawn, a lone seat without
    /// lockstep: the same map, rules and options (the map code and rule
    /// switches go into the rules) as the players', which the save then
    /// replaces, as for a player who comes in (`Online::restore`).
    fn spawn(&mut self, state: &mut AppState, warp: &mut WarpState, meta: Value, path: PathBuf) {
        self.following = false;
        self.stopped = false;
        // The host restarted its match (a player came in): this process
        // starts again and watches the new one. A lone seat's spawn starts
        // like a skirmish, from the fresh shell of a new process.
        if state.match_state.sim_runtime.is_installed() {
            log::info!("Warpzone online: the host restarted the match; watching it anew");
            let _ = std::fs::remove_file(&path);
            self.relaunch = true;
            return;
        }
        let result = (|| -> anyhow::Result<()> {
            let mut settings: Settings = serde_json::from_value(meta["settings"].clone())?;
            // A lone seat needs an opponent to start; the save brings the
            // match's own Houses.
            settings.ai = settings.ai.max(1);
            let seed = meta["seed"].as_u64().unwrap_or(1) as u32;
            let name = super::warp_state::clean_name(warp.player_name());
            let spawn =
                warp.write_online_spawn_file(&name, 0, net::free_port()?, seed, &settings, "")?;
            let request = crate::app::frontend::spawn_ini::SpawnRequest::read(&spawn)?;
            crate::app::App::start_spawn_session(state, request)?;
            Ok(())
        })();
        match result {
            Ok(()) => self.spawned = Some((meta, path)),
            Err(error) => self.failed = Some(format!("cannot start the host's match: {error:#}")),
        }
    }

    fn load(&mut self, state: &mut AppState, meta: &Value, path: &std::path::Path) {
        let header: ReplayHeader = match serde_json::from_value(meta["header"].clone()) {
            Ok(header) => header,
            Err(error) => {
                self.failed = Some(format!("the host's match: {error}"));
                return;
            }
        };
        // A load refuses a network match; this one has no lockstep.
        let live = state.match_state.live_network.take();
        let session = state.match_state.session.clone();
        let result = crate::util::spectator_load::with_running_state_kept(|| {
            crate::app::persistence::commands::try_load_save_file(state, path)
        });
        state.match_state.session = session;
        drop(live);
        if let Err(error) = result {
            self.failed = Some(format!("loading the host's match failed: {error}"));
            return;
        }
        let Some(rt) = state
            .match_state
            .sim_runtime
            .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        else {
            self.failed = Some("loading the host's match failed".into());
            return;
        };
        // The process-wide fallback cell, as the host's lookups left it.
        if let Ok(words) = serde_json::from_value::<[u64; 8]>(meta["dummy"].clone()) {
            rt.simulation
                .effective_shared_cell_dummy()
                .set_live_words(words);
        }
        let every_frame_network = meta["every_frame_network"].as_bool().unwrap_or(false);
        let rules = rt.resources.rules.simulation_config_hash();
        if meta["rules_hash"].as_u64() != Some(rules) {
            log::warn!(
                "Warpzone online: the host's rules hash {} differs from ours {rules}",
                meta["rules_hash"]
            );
        }
        match state
            .match_state
            .match_diagnostics
            .follow_live(rt, header, every_frame_network)
        {
            Ok(()) => {
                log::info!(
                    "Warpzone online: watching from frame {} (tick {}), state hash {} (host {})",
                    rt.simulation.session().binary_frame(),
                    rt.simulation.session().tick(),
                    rt.simulation.state_hash(),
                    meta["state_hash"]
                );
                for (name, hash) in rt.simulation.state_hash_owners() {
                    let host = meta["hash_owners"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|o| o[0].as_str() == Some(name))
                        .and_then(|o| o[1].as_u64());
                    if host != Some(hash) {
                        log::warn!("Warpzone online: state part {name} differs from the host's");
                    }
                }
                self.following = true;
            }
            Err(error) => self.failed = Some(format!("watching failed: {error:#}")),
        }
    }

    /// Frames received and not played yet.
    pub(super) fn behind(&mut self, state: &mut AppState) -> usize {
        let buffered = match state.match_state.match_diagnostics.live_playback_mut() {
            Ok(Some(playback)) => playback.buffered(),
            _ => 0,
        };
        buffered + self.pending.len()
    }
}
