//! *(VERA, Warpzone fork)* An online warp session: the players'
//! Warpzone room, the match plan, and the online half of game switching.
//!
//! Starting (B): the host's B hosts a new room and hands it to its A, which
//! passes it to the guests' A, whose B join it (libwarpzone 0.3.21: a room
//! closes with the client that hosted it, and one process of an identity per
//! room, so A never hosts or joins B's room). Guests say hello with the
//! save they hold; the host decides: resume when everybody of its saved match
//! is there with the same save, else a new match of everybody present. Every
//! machine then starts the same direct-UDP match through the room bridge
//! ([`super::net`]); a resumed one restores its own save before the first
//! frame and starts the lockstep at the saved frame.
//!
//! Leaving (A): the host leads the switch with `wz_warp_group_*` on the warp
//! channel, passes its B's room on to the guests, and names a frame
//! a little ahead. Once the target took over, every VERA plays on hidden to
//! exactly that frame and saves there, so the saves are the same match at the
//! same frame on every machine.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::ffi::{self, Api, c};
use super::net::{self, FromNet, Net, ToNet};
use super::warp_state::{OnlineSave, Settings, WarpState};
use super::watch;
use crate::app::state::AppState;

/// How long the host waits for the players of its saved match.
const RESUME_WAIT: Duration = Duration::from_secs(20);
/// A new match starts once nobody joined for this long, and not before the
/// others' standby starts could have joined.
const QUIET: Duration = Duration::from_secs(3);
const GATHER_MIN: Duration = Duration::from_secs(8);
/// Frames between the switch and the frame every VERA saves at: more than the
/// lockstep's lead and the message's way.
const SAVE_LEAD_FRAMES: u32 = 90;
/// Leaving: the latest wait for the save frame, and the host's wait for the
/// guests' saves (it carries their lockstep traffic).
const SAVE_WAIT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone)]
struct Player {
    account: i64,
    name: String,
}

#[derive(Debug, Clone)]
struct PeerInfo {
    account: i64,
    name: String,
    hello: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    Connecting,
    Gathering,
    Loading { resume: Option<u32> },
    Playing,
}

struct Group(*mut c_void);

/// The online part of a switch away from VERA.
struct Leaving {
    /// The seamless switch; null for a machine that switches the classic
    /// way once everybody saved.
    out: *mut c_void,
    to: String,
    /// The target's room, for the classic switch.
    room: String,
    /// Host: its B's room went out to the guests.
    room_sent: bool,
    switch: Option<String>,
    group: Option<Group>,
    /// My target game is ready (told the host once).
    ready_sent: bool,
    /// The target took over: VERA is hidden and runs to `save_at`.
    hidden_since: Option<Instant>,
    save_at: Option<u32>,
    saved: bool,
    /// Host: guests that have saved.
    guests_saved: Vec<u32>,
}

/// A running match that everybody reloads from one save so that players can
/// come in (a player back after a disconnect, or a new one): the host names
/// a frame, every machine holds and saves there, the host sends its save to
/// the newcomers and a plan with the new seats, and all of them start again
/// from that save. Seats (senders) are renumbered; the save's sender map and
/// queued records follow (`apply_remap`).
struct Resync {
    frame: u32,
    saved: bool,
    since: Instant,
    /// Host: guests of the match that have saved.
    guests_saved: Vec<u32>,
    /// Host: the peers coming in.
    joiners: Vec<u32>,
    /// Host: the save went out (when), and who confirmed it.
    sent: Option<Instant>,
    got: Vec<u32>,
}

/// A ranked 1v1 of the Warpzone ladder (descriptor `[[ladder]] id = "1v1"`):
/// queued, matched, played like any online match on a map of the pool,
/// and reported by both machines at its end.
#[derive(Debug, Default)]
struct Ranked {
    /// The ladder's match id, once the server made the match.
    match_id: Option<String>,
    reported: bool,
}

/// The ladder queue VERA plays.
pub(super) const RANKED_QUEUE: &str = "1v1";

/// A newcomer receiving the host's save.
struct Incoming {
    frame: u32,
    total: u32,
    chunks: BTreeMap<u32, Vec<u8>>,
}

/// Bytes of one save chunk on [`net::CHANNEL_FILE`].
/// libwarpzone carries at most 1100 bytes per message (WZ_MAX_DATAGRAM).
const FILE_CHUNK: usize = 1024;
/// How long the host waits for newcomers to confirm the save.
const FILE_WAIT: Duration = Duration::from_secs(90);

pub(super) struct Online {
    api: &'static Api,
    net: Net,
    me: Option<Player>,
    host: Option<bool>,
    joined_at: Option<Instant>,
    last_join: Instant,
    peers: BTreeMap<u32, PeerInfo>,
    phase: Phase,
    match_id: String,
    players: Vec<Player>,
    settings: Settings,
    /// Playable game lists of the guests (host).
    playable: BTreeMap<u32, Vec<String>>,
    /// Hosted: the room for the standby (`wz_warp_standby_set_live_room`).
    hosted: Option<LiveRoom>,
    /// B: no room yet; it comes from the standby (the host's "room" message).
    awaits_room: bool,
    leaving: Option<Leaving>,
    /// The match frame at the last poll.
    current_frame: Option<u32>,
    last_ask: Instant,
    resync: Option<Resync>,
    /// Host: the House each departed player had (account -> House index),
    /// handed back when they come in again.
    departed: BTreeMap<i64, u8>,
    incoming: Option<Incoming>,
    /// Host: the peers (connections) that play the current match; anybody
    /// else saying hello while it runs comes in (a reconnect is a new peer).
    match_peers: Vec<u32>,
    /// A newcomer's plan that waits for its save.
    pending_plan: Option<Value>,
    /// A newcomer: the save a resync sent (frame, file), until its plan.
    received: Option<(u32, PathBuf)>,
    /// The plan's seat remap, applied once the save is restored.
    remap: Option<Value>,
    /// The match is being restarted from a resync: leaving the match screen
    /// is not the end of the session.
    restarting: bool,
    /// Host: the spectators of the match (`watch`).
    feed: watch::Feed,
    /// This process watches the room's match instead of playing (`watch`).
    follow: Option<watch::Follow>,
    /// A launcher-lobby match this room adopted (`tier0`): this machine's
    /// seat in it. Its players' accounts arrive with their hellos.
    adopted: Option<usize>,
    /// This machine came into a running match (a resync sent it the save):
    /// its view goes to its House's base once restored.
    came_in: bool,
    /// Host of an adopted match: when the room line last went out.
    room_line_at: Option<Instant>,
    /// A ranked ladder match (queued, or found).
    ranked: Option<Ranked>,
    /// A line about what the session waits for.
    pub status: Option<String>,
    /// This machine's answered inputs, handed to the next game on a switch.
    pub inputs: String,
    /// The session cannot go on (a failed start): the reason.
    pub failed: Option<String>,
}

/// A room with what an unlisted room needs to get in.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub(super) struct LiveRoom {
    pub room: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub invite: Option<String>,
}

/// How a session gets into its room.
pub(super) enum Entry {
    /// A room to join (`id`, `id#secret` or an invite link).
    Join(String),
    /// Host a new room.
    Host,
    /// A guest's B: the room arrives later ([`Online::join_live`]).
    Later,
    /// Watch the room's match (`wz_join_spectator`, [`watch`]).
    Watch(String),
    /// Queue for a ranked 1v1 ([`RANKED_QUEUE`]); the server's match room
    /// is joined by the library.
    Ranked,
}

/// `"id"`, `"id#secret"`, `"warpzone://join/id#secret"`, `"server/id"`.
pub(super) fn parse_room(room: &str) -> (String, Option<String>) {
    let room = room.trim().trim_start_matches("warpzone://join/");
    match room.split_once('#') {
        Some((id, secret)) => (id.to_owned(), Some(secret.to_owned())),
        None => (room.to_owned(), None),
    }
}

impl Online {
    pub(super) fn start(api: &'static Api, entry: Entry, settings: Settings) -> Option<Self> {
        let net = Net::start(matches!(entry, Entry::Ranked))?;
        let awaits_room = matches!(entry, Entry::Later);
        match &entry {
            Entry::Join(room) => {
                let (room, secret) = parse_room(room);
                log::info!("Warpzone online: joining room {room}");
                net.send(ToNet::Join {
                    room,
                    code: None,
                    secret,
                });
            }
            Entry::Host => {
                log::info!("Warpzone online: hosting a room");
                net.send(ToNet::Host);
            }
            Entry::Later => log::info!("Warpzone online: waiting for the host's room"),
            Entry::Ranked => {
                log::info!("Warpzone online: ranked {RANKED_QUEUE}");
                net.send(ToNet::Queue(RANKED_QUEUE.to_owned()));
            }
            Entry::Watch(room) => {
                let (room, secret) = parse_room(room);
                log::info!("Warpzone online: watching room {room}");
                net.send(ToNet::Spectate {
                    room,
                    code: None,
                    secret,
                });
            }
        }
        let follow = matches!(entry, Entry::Watch(_)).then(watch::Follow::new);
        let ranked = matches!(entry, Entry::Ranked).then(Ranked::default);
        Some(Self {
            api,
            net,
            me: None,
            host: None,
            joined_at: None,
            last_join: Instant::now(),
            peers: BTreeMap::new(),
            phase: Phase::Connecting,
            match_id: String::new(),
            players: Vec::new(),
            settings,
            playable: BTreeMap::new(),
            hosted: None,
            awaits_room,
            leaving: None,
            current_frame: None,
            last_ask: Instant::now(),
            resync: None,
            match_peers: Vec::new(),
            departed: BTreeMap::new(),
            incoming: None,
            pending_plan: None,
            received: None,
            remap: None,
            restarting: false,
            feed: watch::Feed::default(),
            status: Some(if follow.is_some() {
                "Connecting to the match ...".into()
            } else if ranked.is_some() {
                super::text::t("Ranked 1v1: looking for an opponent ...")
            } else {
                "Connecting to the other players ...".into()
            }),
            follow,
            ranked,
            adopted: None,
            came_in: false,
            room_line_at: None,
            failed: None,
            inputs: String::new(),
        })
    }

    /// A running launcher-lobby match gets this room (`tier0`): the host
    /// hosts it, the others join it once the host's room line came. The
    /// match plays on as it is; the session is in it from the start.
    pub(super) fn adopt(
        api: &'static Api,
        entry: Entry,
        launch: &super::tier0::Launch,
        names: Vec<String>,
        my_seat: usize,
        warp: &mut WarpState,
    ) -> Option<Self> {
        let mut online = Self::start(api, entry, launch.settings.clone())?;
        online.phase = Phase::Playing;
        online.status = None;
        online.match_id = launch.match_id.clone();
        online.players = names
            .into_iter()
            .map(|name| Player { account: -1, name })
            .collect();
        online.adopted = Some(my_seat);
        warp.set_online_seed(launch.seed);
        log::info!(
            "Warpzone online: launcher-lobby match {} adopted, seat {my_seat}",
            launch.match_id
        );
        Some(online)
    }

    /// Host of an adopted match: the room line is due for the seats in
    /// `connected` not in the room yet (every 3 s); its text.
    pub(super) fn room_line_due(&mut self, connected: &[usize]) -> Option<String> {
        let me = self.adopted?;
        if !self.is_host() || self.phase != Phase::Playing {
            return None;
        }
        let room = self.hosted.as_ref()?;
        let missing = connected
            .iter()
            .any(|seat| *seat != me && self.players.get(*seat).is_some_and(|p| p.account < 0));
        let due = self
            .room_line_at
            .is_none_or(|t| t.elapsed() > Duration::from_secs(3));
        if !missing || !due {
            return None;
        }
        self.room_line_at = Some(Instant::now());
        let secret = room.invite.as_deref().and_then(|i| parse_room(i).1);
        Some(match secret {
            Some(secret) => format!("{}{}#{secret}", super::tier0::ROOM_LINE, room.room),
            None => format!("{}{}", super::tier0::ROOM_LINE, room.room),
        })
    }

    /// An adopted match (`tier0`): its room ends with the match.
    pub(super) fn adopted(&self) -> bool {
        self.adopted.is_some()
    }

    /// A guest's B still waits for the room from its standby.
    pub(super) fn awaits_room(&self) -> bool {
        self.awaits_room
    }

    /// A guest's B: the host's B's room, from the standby.
    pub(super) fn join_live(&mut self, live: LiveRoom) {
        self.awaits_room = false;
        let secret = live.invite.as_deref().and_then(|i| parse_room(i).1);
        log::info!("Warpzone online: joining room {}", live.room);
        self.net.send(ToNet::Join {
            room: live.room,
            code: live.code,
            secret,
        });
    }

    /// The room this session hosted, once (for the standby).
    pub(super) fn take_hosted(&mut self) -> Option<LiveRoom> {
        self.hosted.take()
    }

    /// Closes or leaves the room; before the process exits.
    pub(super) fn close(&self) {
        self.net.close();
    }

    /// Every machine of the match sets the same before its first frame: a
    /// player who leaves keeps their House, under the settings' control.
    fn set_departed_control(&self, state: &mut AppState) {
        if let Some(rt) = state
            .match_state
            .sim_runtime
            .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        {
            rt.simulation
                .set_departed_house_control(self.settings.departed_control());
        }
    }

    pub(super) fn set_online_ai(&mut self, ai: u32) {
        self.settings.online_ai = ai;
    }

    /// The match's players by sender (their seat in the plan).
    pub(super) fn player_senders(&self) -> Vec<(i8, String)> {
        self.players
            .iter()
            .enumerate()
            .map(|(seat, p)| (seat as i8, p.name.clone()))
            .collect()
    }

    pub(super) fn my_sender(&self) -> i8 {
        let me = self.me.as_ref().map(|m| m.account);
        self.players
            .iter()
            .position(|p| Some(p.account) == me)
            .map_or(-1, |seat| seat as i8)
    }

    /// A ranked ladder session (queued or playing).
    pub(super) fn ranked(&self) -> bool {
        self.ranked.is_some()
    }

    /// Still in the queue or meeting the opponent: no ranked match runs yet.
    pub(super) fn ranked_waiting(&self) -> bool {
        self.ranked.is_some() && self.phase != Phase::Playing
    }

    /// Leaves the ranked queue (before a match was found).
    pub(super) fn leave_queue(&self) {
        self.net.send(ToNet::LeaveQueue);
    }

    /// The local House's result of a ranked match, reported once:
    /// placements by account, the winner first (Warpzone docs/ladder.md).
    pub(super) fn report_ranked(&mut self, victory: bool) {
        let Some(ranked) = &mut self.ranked else {
            return;
        };
        let (Some(match_id), Some(me)) = (ranked.match_id.clone(), self.me.as_ref()) else {
            return;
        };
        if ranked.reported || self.phase != Phase::Playing {
            return;
        }
        ranked.reported = true;
        let others: Vec<i64> = self
            .players
            .iter()
            .map(|p| p.account)
            .filter(|a| *a != me.account)
            .collect();
        let report = ranked_report(me.account, &others, victory);
        self.net.send(ToNet::Report(match_id, report.to_string()));
    }

    pub(super) fn is_host(&self) -> bool {
        self.host == Some(true)
    }

    /// The match may not start yet: the players have not met, or it is
    /// still loading (and restoring).
    pub(super) fn holds_start(&self) -> bool {
        self.phase != Phase::Playing
    }

    /// Leaving or a resync: the frame every VERA of the match saves at.
    pub(super) fn save_frame(&self) -> Option<u32> {
        self.leaving
            .as_ref()
            .and_then(|l| l.save_at)
            .or(self.resync.as_ref().map(|r| r.frame))
    }

    /// A resync restarts the match: the match screen goes for a moment.
    pub(super) fn restarting(&self) -> bool {
        self.restarting
    }

    /// Leaving, after the target took over: hidden, no input.
    pub(super) fn hidden(&self) -> bool {
        self.leaving
            .as_ref()
            .is_some_and(|l| l.hidden_since.is_some())
    }

    /// A spectator's frames received and not played yet.
    pub(super) fn backlog(&mut self, state: &mut AppState) -> usize {
        self.follow.as_mut().map_or(0, |follow| {
            follow.hand_over(state);
            follow.behind(state)
        })
    }

    /// This process only watches the room's match.
    pub(super) fn spectating(&self) -> bool {
        self.follow.is_some()
    }

    /// Loaded (and restored) and connected: the take-over may come.
    pub(super) fn ready(&self) -> bool {
        self.phase == Phase::Playing
    }

    pub(super) fn leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// The other players' game lists, for the switch list.
    pub(super) fn remote_playable_json(&self) -> Option<String> {
        (!self.playable.is_empty()).then(|| {
            serde_json::to_string(&self.playable.values().collect::<Vec<_>>()).expect("json")
        })
    }

    /// Every event-loop turn.
    pub(super) fn poll(&mut self, state: &mut AppState, warp: &mut WarpState) {
        while let Ok(event) = self.net.from.try_recv() {
            self.on_event(state, warp, event);
        }
        let now = Instant::now();
        if self.phase == Phase::Gathering && self.is_host() {
            self.try_plan(state, warp, now);
        }
        if let Phase::Loading { resume } = self.phase.clone()
            && state.match_state.live_network.is_some()
            && *state.frontend.chrome.screen() == crate::ui::game_screen::GameScreen::InGame
            && state.persistence.pending_load.is_none()
        {
            match resume {
                Some(frame) => self.restore(state, warp, frame),
                None => {
                    log::info!("Warpzone online: new match ready");
                    self.restarting = false;
                    self.set_departed_control(state);
                    self.phase = Phase::Playing;
                    self.status = None;
                }
            }
        }
        if self.leaving.is_some() {
            self.poll_leaving(state, warp, now);
        }
        if self.resync.is_some() && self.phase == Phase::Playing {
            self.poll_resync(state, warp, now);
        }
        if self.is_host()
            && self.phase == Phase::Playing
            && self.feed.count() > 0
            && self.resync.is_none()
            && self.leaving.is_none()
            && state.match_state.live_network.is_some()
        {
            let seed = warp.online_seed();
            self.feed
                .poll(state, &self.net, &self.match_id, &self.settings, seed);
        }
        if let Some(follow) = &mut self.follow {
            self.restarting = follow.poll(state, warp);
            if follow.relaunch {
                relaunch(&self.net);
            }
            // A launcher-lobby match (tier 0) has nobody in its room who
            // streams it; only matches VERA's own room hosts do.
            if !follow.following
                && !self.restarting
                && self.phase == Phase::Gathering
                && self
                    .joined_at
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(30))
            {
                self.status = Some(
                    "Nothing to watch yet: only online warp matches stream to spectators.".into(),
                );
            }
            if follow.following
                && *state.frontend.chrome.screen() == crate::ui::game_screen::GameScreen::InGame
            {
                self.phase = Phase::Playing;
                let behind = follow.behind(state);
                if self.last_ask.elapsed() > Duration::from_secs(20) {
                    self.last_ask = Instant::now();
                    log::info!(
                        "Warpzone online: watching at frame {:?}, {behind} frames behind",
                        state
                            .match_state
                            .sim_runtime
                            .runtime()
                            .map(|rt| rt.simulation.session().binary_frame())
                    );
                }
                // More than a few seconds of frames waiting: the
                // playback catches up through the frame loop's own catch-up.
                self.status = (behind > 3 * crate::app::types::SIM_TICK_HZ as usize)
                    .then(|| "Watching (catching up) ...".to_owned());
            }
            if let Some(reason) = follow.failed.take() {
                log::error!("Warpzone online: {reason}");
                self.status = Some(reason.clone());
                self.failed = Some(reason);
            }
        }
    }

    fn on_event(&mut self, state: &mut AppState, warp: &mut WarpState, event: FromNet) {
        match event {
            FromNet::LoggedIn { account, name } => {
                log::info!("Warpzone online: signed in as {name} ({account})");
                if let Some(seat) = self.adopted
                    && let Some(player) = self.players.get_mut(seat)
                {
                    player.account = account;
                }
                self.me = Some(Player { account, name });
            }
            FromNet::Joined {
                host,
                room,
                code,
                invite,
            } => {
                if self.host.is_some() {
                    return;
                }
                log::info!("Warpzone online: in room {room}, host={host}");
                if host {
                    self.hosted = Some(LiveRoom {
                        room: room.clone(),
                        code,
                        invite,
                    });
                }
                self.host = Some(host);
                self.joined_at = Some(Instant::now());
                self.last_join = Instant::now();
                if self.phase == Phase::Connecting {
                    self.phase = Phase::Gathering;
                }
                self.status = Some(if self.follow.is_some() {
                    "Waiting for the host's match ...".into()
                } else if host {
                    "Waiting for the other players ...".into()
                } else {
                    "Waiting for the host ...".into()
                });
            }
            FromNet::PeerUp {
                peer,
                account,
                name,
            } => {
                log::info!("Warpzone online: peer {peer} {name} ({account}) connected");
                self.last_join = Instant::now();
                self.peers.insert(
                    peer,
                    PeerInfo {
                        account,
                        name,
                        hello: None,
                    },
                );
                if !self.is_host() && self.follow.is_none() {
                    self.send_hello(warp, peer);
                    self.send_playable(peer);
                }
            }
            FromNet::SpectatorUp { peer, name, .. } => {
                if self.is_host() {
                    self.feed.add(peer, name);
                }
            }
            FromNet::SpectatorLeft { peer } => self.feed.remove(peer),
            FromNet::PeerLeft { peer } => {
                log::info!("Warpzone online: peer {peer} left");
                if self.follow.is_some() {
                    self.status = Some("The host left; the match is over.".into());
                }
                if self.phase == Phase::Playing
                    && let Some(info) = self.peers.get(&peer)
                    && let Some(seat) = self.players.iter().position(|p| p.account == info.account)
                    && let Some(rt) = state.match_state.sim_runtime.runtime()
                {
                    let session = rt.simulation.session();
                    let seat = seat as i8;
                    let house = if session.sender_muted(seat) {
                        None
                    } else {
                        session.network_source_house(seat)
                    };
                    if let Some(house) = house {
                        log::info!(
                            "Warpzone online: {} left; their House {house} waits for them",
                            info.name
                        );
                        self.departed.insert(info.account, house as u8);
                    }
                }
                if let Some(resync) = &mut self.resync {
                    resync.joiners.retain(|p| *p != peer);
                }
                self.peers.remove(&peer);
                self.playable.remove(&peer);
                if let Some(leaving) = &mut self.leaving
                    && let Some(group) = &leaving.group
                {
                    let r = unsafe {
                        (self.api.wz_warp_group_peer_left)(group.0, c(&peer.to_string()).as_ptr())
                    };
                    self.group_result(r);
                }
            }
            FromNet::Message {
                peer,
                channel,
                data,
            } => {
                if channel == net::CHANNEL_WARP {
                    self.on_warp_message(peer, &data);
                    return;
                }
                if channel == net::CHANNEL_FILE {
                    self.on_file_chunk(state, warp, &data);
                    return;
                }
                if channel == net::CHANNEL_STREAM {
                    let dir = warp.online_save_dir();
                    if let Some(follow) = &mut self.follow {
                        follow.on_chunk(&data, &dir);
                    }
                    return;
                }
                let Ok(msg) = serde_json::from_slice::<Value>(&data) else {
                    return;
                };
                self.on_control(state, warp, peer, msg);
            }
            FromNet::Queued(status) => {
                if self.ranked.as_ref().is_some_and(|r| r.match_id.is_none()) {
                    let waiting = status["waiting"].as_u64().unwrap_or(0);
                    log::info!("Warpzone ranked: queued {status}");
                    self.status = Some(super::text::tf(
                        "Ranked 1v1: in the queue ({n} waiting) ...",
                        &[("n", &waiting)],
                    ));
                }
            }
            FromNet::MatchFound { match_id } => {
                if let Some(ranked) = &mut self.ranked {
                    ranked.match_id = Some(match_id);
                    self.status = Some(super::text::t("Ranked 1v1: opponent found, joining ..."));
                }
            }
            FromNet::MatchFinished(result) => {
                log::info!("Warpzone ranked: {result}");
            }
            FromNet::Restart { room } => {
                // The room's mod set has another game mod: a mod folder is
                // read once at start, so this process starts again into the
                // room (`super::mods`).
                log::info!("Warpzone online: the room's mods differ; starting again into {room}");
                let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
                if !args.iter().any(|a| a == "--warpzone-join") {
                    args.extend([
                        "--warpzone-warp".into(),
                        "--warpzone-join".into(),
                        room.into(),
                    ]);
                }
                self.net.close();
                match std::env::current_exe()
                    .and_then(|exe| std::process::Command::new(exe).args(&args).spawn())
                {
                    Ok(_) => {
                        log::logger().flush();
                        std::process::exit(0);
                    }
                    Err(error) => {
                        self.failed =
                            Some(format!("cannot start again with the room's mods: {error}"));
                    }
                }
            }
            FromNet::Error(error) => {
                log::warn!("Warpzone online: {error}");
                if matches!(self.phase, Phase::Connecting | Phase::Gathering) {
                    self.failed = Some(error);
                }
            }
        }
    }

    /// A guest's hello: the save it holds, and its seat when it plays the
    /// adopted launcher-lobby match already.
    fn send_hello(&self, warp: &WarpState, peer: u32) {
        let save = warp
            .online_save()
            .map(|s| json!({"match": s.match_id, "frame": s.frame}));
        let mut hello = json!({"type": "hello", "save": save});
        if let Some(seat) = self.adopted {
            hello["adopt"] = json!(self.match_id);
            hello["seat"] = json!(seat);
        }
        self.net.control(Some(peer), &hello);
    }

    fn send_playable(&self, peer: u32) {
        // A scan of the game folders: not on the frame loop.
        let to = self.net.to.clone();
        std::thread::spawn(move || {
            let Some(api) = ffi::api() else { return };
            let json = ffi::buffered(|buf, cap| unsafe { (api.wz_warp_playable_json)(buf, cap) });
            let games: Value = serde_json::from_str(&json).unwrap_or(json!([]));
            let _ = to.send(ToNet::Send {
                peer: Some(peer),
                channel: net::CHANNEL_CONTROL,
                data: json!({"type": "playable", "games": games})
                    .to_string()
                    .into_bytes(),
            });
        });
    }

    fn on_control(&mut self, state: &mut AppState, warp: &mut WarpState, peer: u32, msg: Value) {
        match msg["type"].as_str().unwrap_or("") {
            "hello?" if !self.is_host() => self.send_hello(warp, peer),
            "hello" if self.is_host() => {
                // A player of the adopted launcher-lobby match: in the room
                // now, in the match already.
                if self.adopted.is_some()
                    && msg["adopt"].as_str() == Some(self.match_id.as_str())
                    && let Some(seat) = msg["seat"].as_u64()
                    && let Some(info) = self.peers.get(&peer)
                    && let Some(player) = self.players.get_mut(seat as usize)
                {
                    log::info!(
                        "Warpzone online: {} (seat {seat}) of the lobby match is in the room",
                        info.name
                    );
                    player.account = info.account;
                    if !self.match_peers.contains(&peer) {
                        self.match_peers.push(peer);
                    }
                    if let Some(info) = self.peers.get_mut(&peer) {
                        info.hello = Some(msg);
                    }
                    return;
                }
                if let Some(info) = self.peers.get_mut(&peer) {
                    info.hello = Some(msg);
                }
                // Somebody comes into the running match.
                if self.phase == Phase::Playing
                    && self.leaving.is_none()
                    && !self.match_peers.contains(&peer)
                {
                    self.current_frame = state
                        .match_state
                        .sim_runtime
                        .runtime()
                        .map(|rt| rt.simulation.session().binary_frame());
                    self.begin_resync(peer);
                }
            }
            "resync" if !self.is_host() && self.phase == Phase::Playing => {
                if let Some(frame) = msg["frame"].as_u64() {
                    log::info!("Warpzone online: resync at frame {frame}");
                    self.resync = Some(Resync {
                        frame: frame as u32,
                        saved: false,
                        since: Instant::now(),
                        guests_saved: Vec::new(),
                        joiners: Vec::new(),
                        sent: None,
                        got: Vec::new(),
                    });
                    self.status = Some("A player comes in; the match restarts ...".into());
                }
            }
            "plan" if !self.is_host() && self.phase == Phase::Playing => {
                self.restart(state, warp, &msg);
            }
            "playable" => {
                let games = msg["games"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|g| g.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                self.playable.insert(peer, games);
            }
            "plan" if !self.is_host() && self.phase == Phase::Gathering => {
                // A newcomer's resumed plan waits for the host's save.
                let resume = msg["resume"].as_u64().map(|f| f as u32);
                if let (Some(frame), Some((got, path))) = (resume, self.received.take()) {
                    if got == frame {
                        let players = msg["players"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|p| {
                                (
                                    p["account"].as_i64().unwrap_or(-1),
                                    p["name"].as_str().unwrap_or("Player").to_owned(),
                                )
                            })
                            .collect();
                        warp.set_online_save(OnlineSave {
                            save: path,
                            match_id: msg["match"].as_str().unwrap_or("").to_owned(),
                            frame,
                            seed: msg["seed"].as_u64().unwrap_or(1) as u32,
                            players,
                            settings: serde_json::from_value(msg["settings"].clone())
                                .unwrap_or_default(),
                        });
                    }
                }
                let have = resume.is_none_or(|frame| {
                    warp.online_save().is_some_and(|s| {
                        s.frame == frame && Some(s.match_id.as_str()) == msg["match"].as_str()
                    })
                });
                if have {
                    self.apply_plan(state, warp, &msg);
                } else {
                    log::info!("Warpzone online: plan waits for the save");
                    self.pending_plan = Some(msg);
                    self.status = Some("Receiving the match ...".into());
                }
            }
            "save_at" => {
                if let Some(leaving) = &mut self.leaving {
                    leaving.save_at = msg["frame"].as_u64().map(|f| f as u32);
                }
            }
            "got_save" if self.is_host() => {
                if let Some(resync) = &mut self.resync {
                    resync.got.push(peer);
                }
            }
            "saved" if self.is_host() => {
                if let Some(leaving) = &mut self.leaving {
                    leaving.guests_saved.push(peer);
                }
                if let Some(resync) = &mut self.resync {
                    resync.guests_saved.push(peer);
                }
            }
            _ => {}
        }
    }

    /// Host: decide the match once everybody is here.
    fn try_plan(&mut self, state: &mut AppState, warp: &mut WarpState, now: Instant) {
        let Some(me) = self.me.clone() else { return };
        let Some(joined) = self.joined_at else { return };
        let all_hello = self.peers.values().all(|p| p.hello.is_some());
        // A guest's hello can reach another process of the host's identity
        // while the room changes hands: ask again.
        if !all_hello && now.duration_since(self.last_ask) > Duration::from_secs(2) {
            self.last_ask = now;
            for (peer, info) in &self.peers {
                if info.hello.is_none() {
                    self.net.control(Some(*peer), &json!({"type": "hello?"}));
                }
            }
        }
        // Ranked: the two players the server matched, on a map of the pool.
        if let Some(ranked) = &self.ranked {
            let Some(match_id) = ranked.match_id.clone() else {
                return;
            };
            if !all_hello || self.peers.len() != 1 {
                return;
            }
            let mut players = vec![me];
            players.extend(self.peers.values().map(|p| Player {
                account: p.account,
                name: p.name.clone(),
            }));
            let seed = match_seed(&match_id);
            let plan = json!({
                "type": "plan",
                "match": match_id,
                "seed": seed,
                "players": players_json(&players),
                "settings": ranked_settings(seed),
                "resume": null,
            });
            self.net.control(None, &plan);
            self.apply_plan(state, warp, &plan);
            return;
        }
        // Resume: everybody of the saved match, holding the same save.
        if let Some(save) = warp.online_save() {
            let same = |p: &PeerInfo| {
                p.hello.as_ref().is_some_and(|h| {
                    h["save"]["match"].as_str() == Some(&save.match_id)
                        && h["save"]["frame"].as_u64() == Some(u64::from(save.frame))
                })
            };
            let others: Vec<i64> = save
                .players
                .iter()
                .map(|p| p.0)
                .filter(|a| *a != me.account)
                .collect();
            let here = others
                .iter()
                .all(|a| self.peers.values().any(|p| p.account == *a && same(p)));
            let only_them = self.peers.values().all(|p| others.contains(&p.account));
            let includes_me = save.players.iter().any(|p| p.0 == me.account);
            if includes_me && here && only_them && all_hello {
                let players: Vec<Player> = save
                    .players
                    .iter()
                    .map(|(account, name)| Player {
                        account: *account,
                        name: name.clone(),
                    })
                    .collect();
                let plan = json!({
                    "type": "plan",
                    "match": save.match_id,
                    "seed": save.seed,
                    "players": players_json(&players),
                    "settings": save.settings,
                    "resume": save.frame,
                });
                self.net.control(None, &plan);
                self.apply_plan(state, warp, &plan);
                return;
            }
            if includes_me && now.duration_since(joined) < RESUME_WAIT {
                self.status = Some("Waiting for the players of the saved match ...".into());
                return;
            }
        }
        if !all_hello
            || now.duration_since(joined) < GATHER_MIN
            || now.duration_since(self.last_join) < QUIET
        {
            return;
        }
        let mut players = vec![me];
        players.extend(self.peers.values().map(|p| Player {
            account: p.account,
            name: p.name.clone(),
        }));
        let mut settings = self.settings.clone();
        if players.len() > 1 {
            settings.ai = settings
                .online_ai
                .min(8u32.saturating_sub(players.len() as u32));
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| {
                d.subsec_nanos() ^ (d.as_secs() as u32).rotate_left(13)
            });
        let match_id = format!("{:x}-{seed:08x}", self.me.as_ref().map_or(0, |m| m.account));
        let plan = json!({
            "type": "plan",
            "match": match_id,
            "seed": seed,
            "players": players_json(&players),
            "settings": settings,
            "resume": null,
        });
        self.net.control(None, &plan);
        self.apply_plan(state, warp, &plan);
    }

    /// Both: set up the bridge and start the planned match.
    fn apply_plan(&mut self, state: &mut AppState, warp: &mut WarpState, plan: &Value) {
        log::info!("Warpzone online: plan {plan}");
        let result = (|| -> anyhow::Result<Option<u32>> {
            let me = self
                .me
                .clone()
                .ok_or_else(|| anyhow::anyhow!("not signed in"))?;
            let players: Vec<Player> = plan["players"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| Player {
                    account: p["account"].as_i64().unwrap_or(-1),
                    name: p["name"].as_str().unwrap_or("Player").to_owned(),
                })
                .collect();
            let my_seat = players
                .iter()
                .position(|p| p.account == me.account)
                .ok_or_else(|| anyhow::anyhow!("not in the plan"))?;
            let settings: Settings = serde_json::from_value(plan["settings"].clone())?;
            let seed = plan["seed"].as_u64().unwrap_or(1) as u32;
            let resume = plan["resume"].as_u64().map(|f| f as u32);
            let match_id = plan["match"].as_str().unwrap_or("").to_owned();
            if let Some(frame) = resume {
                let ok = warp
                    .online_save()
                    .is_some_and(|s| s.match_id == match_id && s.frame == frame);
                anyhow::ensure!(ok, "this machine has no save of the planned match");
            }
            // A ranked match found while another match ran (queued from
            // the warp menu): that one goes.
            if self.ranked.is_some() && state.match_state.sim_runtime.is_installed() {
                self.restarting = true;
                crate::app::App::retire_running_scenario(state);
                state.match_state.live_network = None;
                crate::app::lan_service::close(
        &mut state.match_state.lan_service,
        state.match_state.live_network.as_mut(),
        &state.match_state.session,
        &state.frontend.multiplayer_shell_runtime.local_participant().name,
    );
                state.match_state.lan_service = None;
            }
            let game_port = net::free_port()?;
            let mut sockets = Vec::new();
            let mut peers_text = String::new();
            let mut n = 0;
            for (seat, player) in players.iter().enumerate() {
                if seat == my_seat {
                    continue;
                }
                let socket = net::local_socket()?;
                let port = socket.local_addr()?.port();
                n += 1;
                peers_text += &format!(
                    "[Peer{n}]\nName={}\nSeat={seat}\nPort={port}\n",
                    super::warp_state::clean_name(&player.name)
                );
                sockets.push((seat as u8, socket));
            }
            let path = warp.write_online_spawn_file(
                // The plan's name, as the others write it for this seat (an
                // adopted lobby match keeps its lobby names).
                &super::warp_state::clean_name(&players[my_seat].name),
                my_seat,
                game_port,
                seed,
                &settings,
                &peers_text,
            )?;
            self.net.send(ToNet::Bridge {
                my_seat: my_seat as u8,
                seats: players.iter().map(|p| p.account).collect(),
                game_port,
                sockets,
            });
            let request = crate::app::frontend::spawn_ini::SpawnRequest::read(&path)?;
            crate::app::App::start_spawn_session(state, request)?;
            self.players = players;
            self.settings = settings;
            self.match_id = match_id;
            self.remap = plan.get("remap").filter(|r| !r.is_null()).cloned();
            self.match_peers = self.peers.keys().copied().collect();
            warp.set_online_seed(seed);
            Ok(resume)
        })();
        match result {
            Ok(resume) => {
                super::set_resuming(resume.is_some());
                self.phase = Phase::Loading { resume };
                self.status = Some("Loading ...".into());
            }
            Err(error) => {
                log::error!("Warpzone online: cannot start the match: {error:#}");
                self.failed = Some(format!("{error:#}"));
            }
        }
    }

    /// A resumed match: the fresh world gives way to this machine's save of
    /// the same match, and the lockstep starts at the saved frame.
    fn restore(&mut self, state: &mut AppState, warp: &mut WarpState, frame: u32) {
        super::set_resuming(false);
        let Some(save) = warp.online_save() else {
            log::error!("Warpzone online: resume failed: the save is gone");
            self.failed = Some("the save is gone".into());
            self.phase = Phase::Playing;
            return;
        };
        log::info!(
            "Warpzone online: restoring {} at frame {frame}",
            save.save.display()
        );
        let live = state.match_state.live_network.take();
        let session = state.match_state.session.clone();
        let result = crate::app::persistence::commands::try_load_save_file(state, &save.save);
        state.match_state.session = session;
        state.match_state.live_network = live;
        let restored = state
            .match_state
            .sim_runtime
            .runtime()
            .map(|rt| rt.simulation.session().binary_frame());
        match result {
            Ok(()) if restored == Some(frame) => {
                let started = state
                    .match_state
                    .live_network
                    .as_mut()
                    .is_some_and(|live| live.set_start_frame(frame));
                if started {
                    // Queue_AI_Multiplayer 0x647849: a restart at a nonzero
                    // frame clears the checksum history, with its 256-frame
                    // grace before the next comparison.
                    state
                        .match_state
                        .sim_runtime
                        .reset_frame_checksum_history(frame);
                    log::info!("Warpzone online: resumed at frame {frame}");
                    if let Some(remap) = self.remap.take() {
                        self.apply_remap(state, &remap);
                    }
                    // A newcomer's camera stood at the fresh spawn's start.
                    if std::mem::take(&mut self.came_in) {
                        crate::app::in_game_dispatch::hotkeys::jump_camera_to_base_from_app(state);
                    }
                    self.restarting = false;
                    self.set_departed_control(state);
                    self.phase = Phase::Playing;
                    self.status = None;
                } else {
                    self.failed = Some("the lockstep had already started".into());
                }
            }
            Ok(()) => {
                self.failed = Some(format!("the save is at frame {restored:?}, not {frame}"));
            }
            Err(error) => {
                self.failed = Some(format!("loading the save failed: {error}"));
            }
        }
        // A save that cannot be resumed (an older build's) is dropped, and
        // the fresh match plays on instead of trying again every turn.
        if let Some(reason) = &self.failed {
            log::error!("Warpzone online: resume failed: {reason}");
            warp.clear_online_save();
            self.restarting = false;
            self.phase = Phase::Playing;
            self.status = None;
        }
    }

    /// Host: the player picked a game. Its room comes from the host's B.
    pub(super) fn begin_switch(&mut self, to: &str, to_name: &str) -> Result<(), String> {
        if !self.is_host() {
            return Err("The host picks the next game.".into());
        }
        if self.leaving.is_some() {
            return Err("A switch is already under way.".into());
        }
        if unsafe { (self.api.wz_warp_seamless_supported)(c(to).as_ptr()) } != 1 {
            return Err(format!(
                "{to_name} cannot take over seamlessly on this machine."
            ));
        }
        self.begin_group_switch(to);
        Ok(())
    }

    fn players_handoff(&self) -> String {
        json!([{"account": "primary", "device": "keyboard", "seat": 0}]).to_string()
    }

    /// Host: B's room is "": the host's own B hosts it, and
    /// [`Self::poll_leaving`] passes it on (`wz_warp_group_send_room`).
    fn begin_group_switch(&mut self, to: &str) {
        let room = "";
        let peers: Vec<String> = self.peers.keys().map(u32::to_string).collect();
        let mut prepare = String::new();
        let group = {
            let mut buf = vec![0u8; 4096];
            let ptr = unsafe {
                (self.api.wz_warp_group_new)(
                    c(to).as_ptr(),
                    c(room).as_ptr(),
                    c(&peers.join(",")).as_ptr(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                )
            };
            if let Some(end) = buf.iter().position(|b| *b == 0) {
                prepare = String::from_utf8_lossy(&buf[..end]).into_owned();
            }
            ptr
        };
        if group.is_null() {
            self.status = Some(format!("Switch failed: {}", ffi::last_error(self.api)));
            return;
        }
        let switch =
            ffi::buffered(|buf, cap| unsafe { (self.api.wz_warp_group_id)(group, buf, cap) });
        log::info!("Warpzone online: switch {switch} to {to}: {prepare}");
        self.net.send(ToNet::Send {
            peer: None,
            channel: net::CHANNEL_WARP,
            data: prepare.into_bytes(),
        });
        let room_json = json!({"id": room, "host": true}).to_string();
        let out = ffi::warp_out_begin(
            self.api,
            to,
            &self.players_handoff(),
            &room_json,
            Some(&switch),
            &self.inputs,
        );
        if out.is_null() {
            let error = ffi::last_error(self.api);
            let abort = ffi::buffered(|buf, cap| unsafe {
                (self.api.wz_warp_group_abort_json)(group, c(&error).as_ptr(), buf, cap)
            });
            self.net.send(ToNet::Send {
                peer: None,
                channel: net::CHANNEL_WARP,
                data: abort.into_bytes(),
            });
            unsafe { (self.api.wz_warp_group_free)(group) };
            self.status = Some(format!("Switch failed: {error}"));
            return;
        }
        self.leaving = Some(Leaving {
            out,
            to: to.to_owned(),
            room: String::new(),
            room_sent: false,
            switch: Some(switch),
            group: Some(Group(group)),
            ready_sent: false,
            hidden_since: None,
            save_at: None,
            saved: false,
            guests_saved: Vec::new(),
        });
    }

    fn on_warp_message(&mut self, peer: u32, data: &[u8]) {
        let Ok(msg) = serde_json::from_slice::<Value>(data) else {
            return;
        };
        log::info!("Warpzone online: warp message from {peer}: {msg}");
        if self.is_host() {
            if let Some(leaving) = &self.leaving
                && let Some(group) = &leaving.group
            {
                let r = unsafe {
                    (self.api.wz_warp_group_message)(
                        group.0,
                        c(&peer.to_string()).as_ptr(),
                        data.as_ptr(),
                        data.len(),
                    )
                };
                self.group_result(r);
            }
            return;
        }
        match msg["type"].as_str().unwrap_or("") {
            "prepare" if self.leaving.is_none() => {
                let to = msg["to"].as_str().unwrap_or("").to_owned();
                let switch = msg["switch"].as_str().unwrap_or("").to_owned();
                let room = msg["room"].as_str().unwrap_or("").to_owned();
                let seamless =
                    unsafe { (self.api.wz_warp_seamless_supported)(c(&to).as_ptr()) } == 1;
                let room_json = json!({"id": room, "host": false}).to_string();
                let out = seamless
                    .then(|| {
                        ffi::warp_out_begin(
                            self.api,
                            &to,
                            &self.players_handoff(),
                            &room_json,
                            Some(&switch),
                            &self.inputs,
                        )
                    })
                    .filter(|p| !p.is_null());
                match out {
                    Some(out) => {
                        self.leaving = Some(Leaving {
                            out,
                            to,
                            room: room.clone(),
                            room_sent: false,
                            switch: Some(switch),
                            group: None,
                            ready_sent: false,
                            hidden_since: None,
                            save_at: None,
                            saved: false,
                            guests_saved: Vec::new(),
                        });
                    }
                    None => {
                        // Not here: say so at once; on "go" this machine
                        // saves with the others and switches the classic way.
                        let ready = ffi::buffered(|buf, cap| unsafe {
                            (self.api.wz_warp_ready_json)(c(&switch).as_ptr(), 0, buf, cap)
                        });
                        self.net.send(ToNet::Send {
                            peer: Some(peer),
                            channel: net::CHANNEL_WARP,
                            data: ready.into_bytes(),
                        });
                        self.leaving = Some(Leaving {
                            out: std::ptr::null_mut(),
                            to,
                            room,
                            room_sent: false,
                            switch: Some(switch),
                            group: None,
                            ready_sent: true,
                            hidden_since: None,
                            save_at: None,
                            saved: false,
                            guests_saved: Vec::new(),
                        });
                    }
                }
            }
            "room" => {
                // The host's B hosted B's room: to my B, and for a classic
                // switch.
                if let Some(leaving) = &mut self.leaving
                    && msg["switch"].as_str() == leaving.switch.as_deref()
                {
                    leaving.room = msg["room"].as_str().unwrap_or("").to_owned();
                    if !leaving.out.is_null()
                        && unsafe {
                            (self.api.wz_warp_out_room_message)(
                                leaving.out,
                                data.as_ptr(),
                                data.len(),
                            )
                        } != 0
                    {
                        log::warn!(
                            "Warpzone online: room message: {}",
                            ffi::last_error(self.api)
                        );
                    }
                }
            }
            "go" => {
                if let Some(leaving) = &mut self.leaving {
                    if leaving.out.is_null() {
                        // Classic: no game takes over here; hide and save
                        // with the others, then switch.
                        leaving.hidden_since = Some(Instant::now());
                    } else {
                        unsafe { out::take_over(self.api, leaving.out) };
                    }
                }
            }
            "abort" => {
                if let Some(leaving) = self.leaving.take() {
                    let reason = msg["reason"].as_str().unwrap_or("aborted");
                    unsafe {
                        out::abort(self.api, leaving.out, c(reason).as_ptr());
                        out::done(self.api, leaving.out);
                    }
                    self.status = Some(format!("Switch aborted: {reason}"));
                }
            }
            _ => {}
        }
    }

    /// Host: the group's answer: 1 everybody ready, 2 aborted.
    fn group_result(&mut self, r: i32) {
        let Some(leaving) = &mut self.leaving else {
            return;
        };
        let Some(group) = &leaving.group else { return };
        match r {
            1 => {
                let go = ffi::buffered(|buf, cap| unsafe {
                    (self.api.wz_warp_group_go_json)(group.0, buf, cap)
                });
                log::info!("Warpzone online: everybody ready, go");
                // The save frame first, on the same reliable path.
                let frame = self.current_frame.unwrap_or(0) + SAVE_LEAD_FRAMES;
                leaving.save_at = Some(frame);
                self.net
                    .control(None, &json!({"type": "save_at", "frame": frame}));
                self.net.send(ToNet::Send {
                    peer: None,
                    channel: net::CHANNEL_WARP,
                    data: go.into_bytes(),
                });
                unsafe { out::take_over(self.api, leaving.out) };
            }
            2 => {
                let abort = ffi::buffered(|buf, cap| unsafe {
                    (self.api.wz_warp_group_abort_json)(group.0, c("aborted").as_ptr(), buf, cap)
                });
                self.net.send(ToNet::Send {
                    peer: None,
                    channel: net::CHANNEL_WARP,
                    data: abort.into_bytes(),
                });
                let leaving = self.leaving.take().expect("leaving");
                unsafe {
                    out::abort(self.api, leaving.out, c("aborted").as_ptr());
                    out::done(self.api, leaving.out);
                    if let Some(group) = leaving.group {
                        (self.api.wz_warp_group_free)(group.0);
                    }
                }
                self.status = Some("Switch aborted".into());
            }
            _ => {}
        }
    }

    pub(super) fn status_line(&self) -> Option<String> {
        if let Some(leaving) = &self.leaving {
            if leaving.hidden_since.is_some() {
                return None;
            }
            if let Some(group) = &leaving.group {
                let line = ffi::buffered(|buf, cap| unsafe {
                    (self.api.wz_warp_group_status_line)(group.0, buf, cap)
                });
                if !line.is_empty() {
                    return Some(line);
                }
            }
            let line = ffi::buffered(|buf, cap| unsafe {
                out::status_line(self.api, leaving.out, buf, cap)
            });
            return (!line.is_empty()).then_some(line);
        }
        self.status.clone()
    }

    fn poll_leaving(&mut self, state: &mut AppState, warp: &mut WarpState, now: Instant) {
        let frame = state
            .match_state
            .sim_runtime
            .runtime()
            .map(|rt| rt.simulation.session().binary_frame());
        self.current_frame = frame;
        let api = self.api;
        let host = self.is_host();
        let Some(leaving) = &mut self.leaving else {
            return;
        };
        if host
            && !leaving.room_sent
            && let Some(group) = &leaving.group
        {
            let json =
                ffi::buffered(|buf, cap| unsafe { out::room_json(api, leaving.out, buf, cap) });
            if let Ok(live) = serde_json::from_str::<LiveRoom>(&json) {
                leaving.room_sent = true;
                leaving.room = live.room.clone();
                let code = live.code.as_deref().map(c);
                let invite = live.invite.as_deref().map(c);
                let msg = ffi::buffered(|buf, cap| unsafe {
                    (api.wz_warp_group_send_room)(
                        group.0,
                        c(&live.room).as_ptr(),
                        ffi::c_opt(code.as_ref()),
                        ffi::c_opt(invite.as_ref()),
                        buf,
                        cap,
                    )
                });
                log::info!("Warpzone online: B's room {}: {msg}", live.room);
                self.net.send(ToNet::Send {
                    peer: None,
                    channel: net::CHANNEL_WARP,
                    data: msg.into_bytes(),
                });
            }
        }
        if leaving.hidden_since.is_none() {
            match unsafe { out::poll(api, leaving.out) } {
                1 if !leaving.ready_sent => {
                    leaving.ready_sent = true;
                    if host {
                        let r = leaving
                            .group
                            .as_ref()
                            .map_or(0, |g| unsafe { (api.wz_warp_group_local_ready)(g.0) });
                        self.group_result(r);
                        return;
                    } else if let Some(switch) = &leaving.switch {
                        let ready = ffi::buffered(|buf, cap| unsafe {
                            (api.wz_warp_ready_json)(c(switch).as_ptr(), 1, buf, cap)
                        });
                        let host_peer = self.peers.keys().next().copied();
                        self.net.send(ToNet::Send {
                            peer: host_peer,
                            channel: net::CHANNEL_WARP,
                            data: ready.into_bytes(),
                        });
                    }
                }
                2 => {
                    log::info!(
                        "Warpzone online: {} took over; playing on hidden",
                        leaving.to
                    );
                    leaving.hidden_since = Some(now);
                    state.platform.window.set_visible(false);
                    let _ = state.platform.focus.visibility_edge(true);
                    super::silence(state);
                    unsafe { out::saving(api, leaving.out, c("").as_ptr(), -1.0) };
                }
                -1 => {
                    let error = ffi::buffered(|buf, cap| unsafe {
                        (api.wz_warp_out_error)(leaving.out, buf, cap)
                    });
                    log::warn!("Warpzone online: switch failed: {error}");
                    // "<game>: ..." is the target game's own refusal (it
                    // cannot join online this way): shown, not a fault here.
                    let refused = error.starts_with(&format!("{}:", leaving.to));
                    if !refused {
                        super::fault::report(
                            format!("Online switch from VERA20k to {} failed", leaving.to),
                            error.clone(),
                        );
                    }
                    let leaving = self.leaving.take().expect("leaving");
                    if let Some(group) = &leaving.group {
                        let abort = ffi::buffered(|buf, cap| unsafe {
                            (api.wz_warp_group_abort_json)(group.0, c(&error).as_ptr(), buf, cap)
                        });
                        self.net.send(ToNet::Send {
                            peer: None,
                            channel: net::CHANNEL_WARP,
                            data: abort.into_bytes(),
                        });
                        unsafe { (api.wz_warp_group_free)(group.0) };
                    }
                    unsafe { out::done(api, leaving.out) };
                    self.status = Some(format!("Switch failed: {error}"));
                }
                _ => {}
            }
            return;
        }
        // Hidden: keep the library informed, run to the save frame, save.
        if leaving.out.is_null() && state.platform.window.is_visible() != Some(false) {
            state.platform.window.set_visible(false);
            let _ = state.platform.focus.visibility_edge(true);
            super::silence(state);
        }
        unsafe { out::saving(api, leaving.out, c("").as_ptr(), -1.0) };
        let since = leaving.hidden_since.expect("hidden");
        if !leaving.saved {
            let reached = leaving.save_at.zip(frame).is_some_and(|(at, f)| f >= at);
            if !reached && now.duration_since(since) < SAVE_WAIT {
                return;
            }
            if !reached {
                log::warn!(
                    "Warpzone online: save frame {:?} not reached (at {frame:?}); saving anyway",
                    leaving.save_at
                );
            }
            leaving.saved = true;
            let save = OnlineSave {
                save: PathBuf::new(),
                match_id: self.match_id.clone(),
                frame: frame.unwrap_or(0),
                seed: warp.online_seed(),
                players: self
                    .players
                    .iter()
                    .map(|p| (p.account, p.name.clone()))
                    .collect(),
                settings: self.settings.clone(),
            };
            super::save_online(state, warp, save);
            if !host {
                let host_peer = self.peers.keys().next().copied();
                self.net.control(host_peer, &json!({"type": "saved"}));
            }
        }
        // The host carries the guests' lockstep: it stays until they saved.
        let guests_done = !host || self.peers.keys().all(|p| leaving.guests_saved.contains(p));
        if guests_done || now.duration_since(since) > SAVE_WAIT * 2 {
            let leaving = self.leaving.take().expect("leaving");
            unsafe { out::done(api, leaving.out) };
            if leaving.out.is_null() {
                // This machine cannot keep the target in standby: start it
                // the classic way, into the same room.
                let room = json!({"id": leaving.room, "host": false}).to_string();
                let result = ffi::warp_switch(
                    api,
                    &leaving.to,
                    &self.players_handoff(),
                    &room,
                    &self.inputs,
                );
                if result != 0 {
                    log::warn!("Warpzone online: classic switch: {}", ffi::last_error(api));
                }
            }
            if !host {
                // Give the "saved" message a moment on its way.
                std::thread::sleep(Duration::from_millis(300));
            }
            log::info!("Warpzone online: saved, leaving");
            self.net.close();
            log::logger().flush();
            std::process::exit(0);
        }
    }
}

impl Online {
    /// Host: somebody came in; the match restarts from a save at a frame a
    /// little ahead.
    fn begin_resync(&mut self, joiner: u32) {
        if let Some(resync) = &mut self.resync {
            if !resync.saved && !resync.joiners.contains(&joiner) {
                resync.joiners.push(joiner);
            }
            return;
        }
        let Some(now) = self.current_frame else {
            return;
        };
        let frame = now + SAVE_LEAD_FRAMES;
        log::info!("Warpzone online: peer {joiner} comes in; resync at frame {frame}");
        for peer in self.peers.keys() {
            if self.match_peers.contains(peer) {
                self.net
                    .control(Some(*peer), &json!({"type": "resync", "frame": frame}));
            }
        }
        self.resync = Some(Resync {
            frame,
            saved: false,
            since: Instant::now(),
            guests_saved: Vec::new(),
            joiners: vec![joiner],
            sent: None,
            got: Vec::new(),
        });
        self.status = Some("A player comes in; the match restarts ...".into());
    }

    fn poll_resync(&mut self, state: &mut AppState, warp: &mut WarpState, now: Instant) {
        let frame = state
            .match_state
            .sim_runtime
            .runtime()
            .map(|rt| rt.simulation.session().binary_frame());
        self.current_frame = frame;
        let host = self.is_host();
        let Some(resync) = &mut self.resync else {
            return;
        };
        if !resync.saved {
            let reached = frame.is_some_and(|f| f >= resync.frame);
            if !reached && now.duration_since(resync.since) < SAVE_WAIT {
                return;
            }
            resync.saved = true;
            let save = OnlineSave {
                save: PathBuf::new(),
                match_id: self.match_id.clone(),
                frame: frame.unwrap_or(0),
                seed: warp.online_seed(),
                players: self
                    .players
                    .iter()
                    .map(|p| (p.account, p.name.clone()))
                    .collect(),
                settings: self.settings.clone(),
            };
            super::save_online(state, warp, save);
            if !host {
                let host_peer = self.peers.keys().next().copied();
                self.net.control(host_peer, &json!({"type": "saved"}));
            }
            return;
        }
        if !host {
            return;
        }
        let guests: Vec<u32> = self
            .peers
            .keys()
            .copied()
            .filter(|peer| self.match_peers.contains(peer))
            .collect();
        let all = guests.iter().all(|p| resync.guests_saved.contains(p));
        if !all && now.duration_since(resync.since) < SAVE_WAIT * 2 {
            return;
        }
        let Some(save) = warp.online_save().cloned() else {
            log::warn!("Warpzone online: resync without a save");
            self.resync = None;
            return;
        };
        if resync.sent.is_none() {
            resync.sent = Some(now);
            // The save goes deflated to everybody coming in.
            let bytes = match std::fs::read(&save.save) {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!(
                        "Warpzone online: resync save {}: {error}",
                        save.save.display()
                    );
                    return;
                }
            };
            let packed = {
                use std::io::Write;
                let mut encoder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
                let _ = encoder.write_all(&bytes);
                encoder.finish().unwrap_or_default()
            };
            let total = packed.len().div_ceil(FILE_CHUNK) as u32;
            log::info!(
                "Warpzone online: sending the save ({} bytes, {} packed, {total} chunks) to {:?}",
                bytes.len(),
                packed.len(),
                resync.joiners
            );
            for &peer in &resync.joiners {
                for (index, chunk) in packed.chunks(FILE_CHUNK).enumerate() {
                    let mut data = Vec::with_capacity(chunk.len() + 12);
                    data.extend_from_slice(&save.frame.to_le_bytes());
                    data.extend_from_slice(&(index as u32).to_le_bytes());
                    data.extend_from_slice(&total.to_le_bytes());
                    data.extend_from_slice(chunk);
                    self.net.send(ToNet::Send {
                        peer: Some(peer),
                        channel: net::CHANNEL_FILE,
                        data,
                    });
                }
            }
            self.status = Some("Sending the match to the new player ...".into());
            return;
        }
        // The newcomers that have the save come in; the others are left
        // out once the wait is over.
        let waited = resync
            .sent
            .is_some_and(|t| now.duration_since(t) > FILE_WAIT);
        if !waited && !resync.joiners.iter().all(|p| resync.got.contains(p)) {
            return;
        }
        let mut resync = self.resync.take().expect("resync");
        let got = resync.got.clone();
        resync.joiners.retain(|p| got.contains(p));
        // The new seats: everybody still here in their order, then the
        // newcomers. Each new seat's old seat, and the Houses handed back.
        let me = self.me.clone().expect("signed in");
        let connected = |account: i64| {
            account == me.account
                || self
                    .peers
                    .iter()
                    .any(|(peer, p)| p.account == account && self.match_peers.contains(peer))
        };
        let mut players: Vec<Player> = self
            .players
            .iter()
            .filter(|p| connected(p.account))
            .cloned()
            .collect();
        for peer in &resync.joiners {
            if let Some(info) = self.peers.get(peer)
                && !players.iter().any(|p| p.account == info.account)
            {
                players.push(Player {
                    account: info.account,
                    name: info.name.clone(),
                });
            }
        }
        let old: Vec<Value> = players
            .iter()
            .map(|p| {
                self.players
                    .iter()
                    .position(|q| q.account == p.account)
                    .map_or(Value::Null, |seat| json!(seat))
            })
            .collect();
        let assign: Vec<Value> = players
            .iter()
            .enumerate()
            .filter_map(|(seat, p)| {
                let house = self.departed.get(&p.account)?;
                Some(json!([seat, house]))
            })
            .collect();
        for p in &players {
            self.departed.remove(&p.account);
        }
        let plan = json!({
            "type": "plan",
            "match": self.match_id,
            "seed": warp.online_seed(),
            "players": players_json(&players),
            "settings": self.settings,
            "resume": save.frame,
            "remap": {"old": old, "assign": assign},
        });
        self.net.control(None, &plan);
        self.restart(state, warp, &plan);
    }

    /// A newcomer: one chunk of the host's save; the last one stores it and
    /// starts the plan that waited for it.
    fn on_file_chunk(&mut self, state: &mut AppState, warp: &mut WarpState, data: &[u8]) {
        if data.len() < 12 {
            return;
        }
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes"));
        let (frame, index, total) = (word(0), word(4), word(8));
        let incoming = self.incoming.get_or_insert_with(|| Incoming {
            frame,
            total,
            chunks: BTreeMap::new(),
        });
        if incoming.frame != frame {
            *incoming = Incoming {
                frame,
                total,
                chunks: BTreeMap::new(),
            };
        }
        incoming.chunks.insert(index, data[12..].to_vec());
        self.status = Some(format!(
            "Receiving the match ... {}%",
            incoming.chunks.len() * 100 / incoming.total.max(1) as usize
        ));
        if incoming.chunks.len() < incoming.total as usize {
            return;
        }
        let incoming = self.incoming.take().expect("incoming");
        let packed: Vec<u8> = incoming.chunks.into_values().flatten().collect();
        let bytes = {
            use std::io::Read;
            let mut out = Vec::new();
            match flate2::read::DeflateDecoder::new(&packed[..]).read_to_end(&mut out) {
                Ok(_) => out,
                Err(error) => {
                    self.failed = Some(format!("the match's save arrived broken: {error}"));
                    return;
                }
            }
        };
        let path = warp
            .online_save_dir()
            .join(format!("save_resync_{frame}_{}.bin", std::process::id()));
        if let Err(error) = std::fs::create_dir_all(warp.online_save_dir())
            .and_then(|()| std::fs::write(&path, &bytes))
        {
            self.failed = Some(format!("cannot store the match's save: {error}"));
            return;
        }
        log::info!("Warpzone online: got the match's save at frame {frame}");
        self.received = Some((frame, path));
        self.came_in = true;
        let host_peer = self.peers.keys().next().copied();
        self.net.control(host_peer, &json!({"type": "got_save"}));
        let _ = state;
    }

    /// Everybody of a resync: leave the running match and start the plan,
    /// which restores the save.
    fn restart(&mut self, state: &mut AppState, warp: &mut WarpState, plan: &Value) {
        log::info!("Warpzone online: restarting the match for the new seats");
        self.restarting = true;
        self.feed.restart();
        self.resync = None;
        crate::app::App::retire_running_scenario(state);
        state.match_state.live_network = None;
        // The direct spawn opens its own service; the old one goes with the
        // old match (its sockets are the old bridge's).
        crate::app::lan_service::close(
        &mut state.match_state.lan_service,
        state.match_state.live_network.as_mut(),
        &state.match_state.session,
        &state.frontend.multiplayer_shell_runtime.local_participant().name,
    );
        state.match_state.lan_service = None;
        self.phase = Phase::Gathering;
        self.apply_plan(state, warp, plan);
    }

    /// After a resync's restore, on every machine alike: the save's senders
    /// become the new seats, the timing roster is the new seats', and the
    /// Houses of returning players are theirs again.
    fn apply_remap(&self, state: &mut AppState, remap: &Value) {
        let Some(rt) = state
            .match_state
            .sim_runtime
            .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        else {
            return;
        };
        let my_seat = self.my_sender();
        let old: Vec<Option<i8>> = remap["old"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| v.as_i64().map(|s| s as i8))
            .collect();
        let sim = &mut rt.simulation;
        let houses: Vec<Option<u8>> = old
            .iter()
            .map(|seat| {
                let seat = (*seat)?;
                let session = sim.session();
                (!session.sender_muted(seat))
                    .then(|| session.network_source_house(seat))
                    .flatten()
                    .map(|h| h as u8)
            })
            .collect();
        sim.remap_pending_senders(|sender| {
            old.iter()
                .position(|s| *s == Some(sender))
                .map(|seat| seat as i8)
        });
        sim.install_resync_senders(&houses, (my_seat >= 0).then_some(my_seat));
        sim.reinstall_network_senders(0, (0..old.len()).map(|s| s as i8));
        for pair in remap["assign"].as_array().into_iter().flatten() {
            if let (Some(seat), Some(house)) = (pair[0].as_i64(), pair[1].as_u64()) {
                sim.resync_assign(house as u8, seat as i8, &rt.resources.rules);
            }
        }
        log::info!("Warpzone online: seats remapped {old:?} -> houses {houses:?}");
    }
}

/// A spectator whose host restarted the match: the same start again (same
/// arguments and environment), which joins the room anew and gets the new
/// match; this process leaves the room and ends.
fn relaunch(net: &Net) {
    net.close();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match std::env::current_exe().map(|exe| std::process::Command::new(exe).args(args).spawn()) {
        Ok(Ok(_)) => log::info!("Warpzone online: started again to watch the new match"),
        Ok(Err(error)) | Err(error) => log::error!("Warpzone online: cannot start again: {error}"),
    }
    log::logger().flush();
    std::process::exit(0);
}

/// The seed of a ranked match: from the ladder's match id, the same on both
/// machines.
fn match_seed(match_id: &str) -> u32 {
    match_id.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// A ranked 1v1: no AI, stock rules, a map of the pool drawn from the seed,
/// sides random; a player who leaves loses (their House goes).
fn ranked_settings(seed: u32) -> Settings {
    let pool = crate::app::frontend::warpzone_spawn::RANKED_MAPS;
    Settings {
        map: pool[seed as usize % pool.len()].to_owned(),
        ai: 0,
        online_ai: 0,
        mode: "Battle".into(),
        credits: 10000,
        speed: 1,
        departed: "Remove".into(),
        ..Settings::default()
    }
}

/// `wz_report_match`'s JSON: the winner's team first.
fn ranked_report(me: i64, others: &[i64], victory: bool) -> Value {
    let mine = json!([me]);
    let theirs = json!(others);
    if victory {
        json!({"placements": [mine, theirs]})
    } else {
        json!({"placements": [theirs, mine]})
    }
}

fn players_json(players: &[Player]) -> Value {
    Value::Array(
        players
            .iter()
            .map(|p| json!({"account": p.account, "name": p.name}))
            .collect(),
    )
}

/// The outgoing switch's calls; a classic switch has none (null).
mod out {
    use std::ffi::{c_char, c_void};

    use super::Api;

    pub(super) unsafe fn poll(api: &Api, out: *mut c_void) -> i32 {
        if out.is_null() {
            0
        } else {
            unsafe { (api.wz_warp_out_poll)(out) }
        }
    }
    pub(super) unsafe fn abort(api: &Api, out: *mut c_void, reason: *const c_char) {
        if !out.is_null() {
            unsafe { (api.wz_warp_out_abort)(out, reason) }
        }
    }
    pub(super) unsafe fn done(api: &Api, out: *mut c_void) {
        if !out.is_null() {
            unsafe { (api.wz_warp_out_done)(out) }
        }
    }
    pub(super) unsafe fn saving(api: &Api, out: *mut c_void, detail: *const c_char, progress: f32) {
        if !out.is_null() {
            unsafe { (api.wz_warp_out_saving)(out, detail, progress) }
        }
    }
    pub(super) unsafe fn status_line(
        api: &Api,
        out: *mut c_void,
        buf: *mut c_char,
        cap: usize,
    ) -> usize {
        if out.is_null() {
            0
        } else {
            unsafe { (api.wz_warp_out_status_line)(out, buf, cap) }
        }
    }
    pub(super) unsafe fn room_json(
        api: &Api,
        out: *mut c_void,
        buf: *mut c_char,
        cap: usize,
    ) -> usize {
        if out.is_null() {
            0
        } else {
            unsafe { (api.wz_warp_out_room_json)(out, buf, cap) }
        }
    }
    pub(super) unsafe fn take_over(api: &Api, out: *mut c_void) {
        if !out.is_null() {
            unsafe { (api.wz_warp_out_take_over)(out) }
        }
    }
}
