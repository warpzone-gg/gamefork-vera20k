//! *(VERA, Warpzone fork)* The Warpzone room of an online warp
//! session, on its own thread (libwarpzone wants every client call on one
//! thread; this one also keeps the lockstep traffic moving whatever the frame
//! rate).
//!
//! VERA's lockstep is direct UDP between the players' ports. Every machine
//! runs it against 127.0.0.1: VERA's own port, and one local socket per other
//! player that stands for that player. This thread carries the datagrams
//! between those sockets and the room. Warpzone rooms are a star (guests
//! reach the host only), so the host forwards guest-to-guest datagrams.
//! One process of an identity per room: this client only ever hosts or joins
//! its own VERA's room, never the room of the game being switched to.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use super::ffi::{self, Api, c};

/// Lockstep datagrams: `[to seat][from seat]` + VERA's UDP payload.
const CHANNEL_GAME: u8 = 1;
/// VERA's warp control messages (JSON, reliable).
pub(crate) const CHANNEL_CONTROL: u8 = 2;
/// A resync's save for a player coming in (binary chunks, reliable).
pub(crate) const CHANNEL_FILE: u8 = 3;
/// A spectator's stream from the host: the save, then the recorded frames
/// (`super::watch`, binary chunks, reliable).
pub(crate) const CHANNEL_STREAM: u8 = 4;
/// Warpzone's warp channel (prepare / ready / go / abort, playable).
pub(crate) const CHANNEL_WARP: u8 = 255;

pub(crate) enum ToNet {
    /// Join the room (`code` / `secret` for an unlisted room).
    Join {
        room: String,
        code: Option<String>,
        secret: Option<String>,
    },
    /// Watch the room (`wz_join_spectator`): no seat, the host streams
    /// the match.
    Spectate {
        room: String,
        code: Option<String>,
        secret: Option<String>,
    },
    /// Host a new room of this game.
    Host,
    /// Enter the ranked queue (`wz_queue`, ruleset "stock"); the library
    /// joins the match's room by itself once the server found one.
    Queue(String),
    /// Leave the ranked queue.
    LeaveQueue,
    /// A ranked match's result (`wz_report_match`): match id, report JSON.
    Report(String, String),
    /// A message to one peer, or to every peer with `None`.
    Send {
        peer: Option<u32>,
        channel: u8,
        data: Vec<u8>,
    },
    /// Close (host) or leave the room and stop; answers once the server has
    /// it (`wz_destroy`, at most 3 s).
    Close(Sender<()>),
    /// The lockstep seats: who sits where, and which local socket stands for
    /// whom. Starts the bridge.
    Bridge {
        my_seat: u8,
        /// Seat -> account, every seat of the match.
        seats: Vec<i64>,
        game_port: u16,
        /// Seat -> the local socket standing for that seat (not ours).
        sockets: Vec<(u8, UdpSocket)>,
    },
}

#[derive(Debug)]
pub(crate) enum FromNet {
    LoggedIn {
        account: i64,
        name: String,
    },
    Joined {
        host: bool,
        room: String,
        /// Hosted: the room's join code and invite (ROOM_HOSTED).
        code: Option<String>,
        invite: Option<String>,
    },
    PeerUp {
        peer: u32,
        account: i64,
        name: String,
    },
    PeerLeft {
        peer: u32,
    },
    /// Host: somebody watches (a spectator peer, never a player).
    SpectatorUp {
        peer: u32,
        account: i64,
        name: String,
    },
    SpectatorLeft {
        peer: u32,
    },
    Message {
        peer: u32,
        channel: u8,
        data: Vec<u8>,
    },
    /// The ranked queue's state (`QueueStatus`).
    Queued(serde_json::Value),
    /// The server made a ranked match; its room is joined next.
    MatchFound { match_id: String },
    /// A reported ranked match: rated, disputed or abandoned.
    MatchFinished(serde_json::Value),
    /// The room's mod set was synced and its game mod differs from the one
    /// this process read at start: start again into `room`.
    Restart { room: String },
    Error(String),
}

pub(crate) struct Net {
    pub to: Sender<ToNet>,
    pub from: Receiver<FromNet>,
}

impl Net {
    /// `ranked`: the client joins the rooms of ranked matches by itself.
    pub(crate) fn start(ranked: bool) -> Option<Self> {
        let api = ffi::api()?;
        let (to_tx, to_rx) = channel();
        let (from_tx, from_rx) = channel();
        std::thread::Builder::new()
            .name("warpzone-net".into())
            .spawn(move || run(api, to_rx, from_tx, ranked))
            .ok()?;
        Some(Self {
            to: to_tx,
            from: from_rx,
        })
    }

    pub(crate) fn send(&self, msg: ToNet) {
        let _ = self.to.send(msg);
    }

    /// Closes or leaves the room before the process exits, so the server
    /// does not count it against the host (three rooms at most).
    pub(crate) fn close(&self) {
        let (tx, rx) = channel();
        if self.to.send(ToNet::Close(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(4));
        }
    }

    pub(crate) fn control(&self, peer: Option<u32>, value: &serde_json::Value) {
        self.send(ToNet::Send {
            peer,
            channel: CHANNEL_CONTROL,
            data: value.to_string().into_bytes(),
        });
    }
}

struct Client {
    ptr: *mut ffi::Client,
}

impl Client {
    fn create(api: &Api, game: &str, ranked: bool) -> Option<Self> {
        let game = c(game);
        let version = c(env!("CARGO_PKG_VERSION"));
        let config = ffi::Config {
            abi: 1,
            server: std::ptr::null(),
            game: game.as_ptr(),
            game_version: version.as_ptr(),
            home: std::ptr::null(),
            auto_join_matches: i32::from(ranked),
        };
        // SAFETY: the strings live through the call; the library copies them.
        let ptr = unsafe { (api.wz_create)(&config) };
        (!ptr.is_null()).then_some(Self { ptr })
    }
}

struct Bridge {
    my_seat: u8,
    seats: Vec<i64>,
    game: SocketAddr,
    sockets: HashMap<u8, UdpSocket>,
}

struct Peer {
    account: i64,
}

fn run(api: &'static Api, rx: Receiver<ToNet>, tx: Sender<FromNet>, ranked: bool) {
    let Some(client) = Client::create(api, super::GAME_ID, ranked) else {
        let _ = tx.send(FromNet::Error(format!(
            "Warpzone client: {}",
            ffi::last_error(api)
        )));
        return;
    };
    let mut logged_in = false;
    let mut pending: Vec<ToNet> = Vec::new();
    let mut host = false;
    let mut my_account: i64 = -1;
    let mut peers: HashMap<u32, Peer> = HashMap::new();
    let mut bridge: Option<Bridge> = None;
    let mut buf = vec![0u8; 2048];
    // A ranked result went out and its answer has not come yet: a close
    // waits a little for it, so the report leaves before the process.
    let mut report_open = false;
    // A guest's Joined while the room's mod set is synced first.
    let mut held_join: Option<FromNet> = None;
    loop {
        // App requests.
        loop {
            match rx.try_recv() {
                Ok(msg)
                    if !logged_in
                        && matches!(
                            msg,
                            ToNet::Join { .. }
                                | ToNet::Spectate { .. }
                                | ToNet::Host
                                | ToNet::Queue(_)
                        ) =>
                {
                    pending.push(msg)
                }
                Ok(ToNet::Close(done)) => {
                    if report_open {
                        finish_report(api, &client);
                    }
                    // SAFETY: our client, on its one thread; not used again.
                    unsafe { (api.wz_destroy)(client.ptr) };
                    let _ = done.send(());
                    return;
                }
                Ok(msg) => {
                    report_open |= matches!(msg, ToNet::Report(..));
                    handle(api, &client, msg, &mut bridge, &peers)
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // The app is gone (it exits): stop.
                    return;
                }
            }
        }
        // SAFETY: our client, on its one thread.
        unsafe { (api.wz_poll)(client.ptr) };
        let mut event = ffi::RawEvent {
            kind: 0,
            peer: 0,
            channel: 0,
            reliable: 0,
            data: std::ptr::null(),
            len: 0,
            json: std::ptr::null(),
        };
        while unsafe { (api.wz_next_event)(client.ptr, &mut event) } == 1 {
            let json = if event.json.is_null() {
                String::new()
            } else {
                unsafe { std::ffi::CStr::from_ptr(event.json) }
                    .to_string_lossy()
                    .into_owned()
            };
            let value: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            match event.kind {
                1 => {
                    // LOGGED_IN
                    let account = value["account"]["id"].as_i64().unwrap_or(-1);
                    let name = value["account"]["username"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    my_account = account;
                    if !logged_in {
                        logged_in = true;
                        for msg in pending.drain(..) {
                            handle(api, &client, msg, &mut bridge, &peers);
                        }
                    }
                    let _ = tx.send(FromNet::LoggedIn { account, name });
                }
                ffi::EVENT_ROOM_HOSTED | ffi::EVENT_ROOM_JOINED => {
                    host = event.kind == ffi::EVENT_ROOM_HOSTED
                        || value["host"].as_bool() == Some(true);
                    let room = value["room"]["id"].as_str().unwrap_or("").to_owned();
                    let text = |key: &str| value[key].as_str().map(str::to_owned);
                    let joined = FromNet::Joined {
                        host,
                        room,
                        code: text("code"),
                        invite: text("invite"),
                    };
                    // The room's mod set (`super::mods`): a guest with another
                    // one installs the room's before it plays.
                    let lockfile = value["room"]["lockfile"].as_str().unwrap_or("");
                    let ours = super::mods::active().hash;
                    match ffi::mods_api() {
                        Some(mods) if !host && !lockfile.is_empty() && lockfile != ours => {
                            log::info!("Warpzone mods: syncing the room's set {lockfile} (ours: {ours:?})");
                            unsafe { (mods.wz_sync_mods)(client.ptr, c(lockfile).as_ptr()) };
                            held_join = Some(joined);
                        }
                        _ => {
                            let _ = tx.send(joined);
                        }
                    }
                }
                ffi::EVENT_MODS_SYNCED => {
                    let Some(FromNet::Joined { host, room, code, invite }) = held_join.take() else {
                        continue;
                    };
                    let before = super::mods::active();
                    let after = super::mods::reload();
                    log::info!("Warpzone mods: room set synced ({} mods)", after.mods.len());
                    if let Some(maps) = crate::map::source::downloaded_maps_dir() {
                        super::mods::install_maps(maps);
                    }
                    if before.game_mod() != after.game_mod() {
                        let _ = tx.send(FromNet::Restart { room });
                    } else {
                        let _ = tx.send(FromNet::Joined { host, room, code, invite });
                    }
                }
                ffi::EVENT_PEER_JOINED | ffi::EVENT_PEER_CONNECTED => {
                    if event.kind == ffi::EVENT_PEER_JOINED {
                        let account = value["account"].as_i64().unwrap_or(-1);
                        // Our own account in the room can only be another
                        // process of this identity (a game switching the old
                        // way, before libwarpzone 0.3.20, sits in the room it
                        // made for its B): one process per identity, so it is
                        // no player, and counting it would make the next
                        // switch wait for it forever.
                        if account >= 0 && account == my_account {
                            log::info!("Warpzone: ignoring peer {} (our own account)", event.peer);
                            continue;
                        }
                        peers.insert(event.peer, Peer { account });
                    }
                    if event.kind == ffi::EVENT_PEER_CONNECTED
                        && let Some(peer) = peers.get(&event.peer)
                    {
                        let name = ffi::buffered(|b, cap| unsafe {
                            (api.wz_peer_name)(client.ptr, event.peer, b, cap)
                        });
                        let _ = tx.send(FromNet::PeerUp {
                            peer: event.peer,
                            account: peer.account,
                            name,
                        });
                    }
                }
                ffi::EVENT_SPECTATOR_JOINED => {
                    let account = value["account"].as_i64().unwrap_or(-1);
                    let name = value["username"].as_str().unwrap_or("").to_owned();
                    log::info!("Warpzone: spectator {} {name} ({account})", event.peer);
                    let _ = tx.send(FromNet::SpectatorUp {
                        peer: event.peer,
                        account,
                        name,
                    });
                }
                ffi::EVENT_SPECTATOR_LEFT => {
                    let _ = tx.send(FromNet::SpectatorLeft { peer: event.peer });
                }
                ffi::EVENT_SPECTATOR_CONNECTED => {}
                ffi::EVENT_PEER_LEFT => {
                    if peers.remove(&event.peer).is_some() {
                        let _ = tx.send(FromNet::PeerLeft { peer: event.peer });
                    }
                }
                ffi::EVENT_PEER_DATA => {
                    let data = if event.data.is_null() {
                        &[][..]
                    } else {
                        unsafe { std::slice::from_raw_parts(event.data, event.len) }
                    };
                    if event.channel == CHANNEL_GAME {
                        route_in(api, &client, &bridge, &peers, host, data);
                    } else {
                        let _ = tx.send(FromNet::Message {
                            peer: event.peer,
                            channel: event.channel,
                            data: data.to_vec(),
                        });
                    }
                }
                ffi::EVENT_ROOM_CLOSED | ffi::EVENT_KICKED => {
                    let _ = tx.send(FromNet::Error(format!("room ended: {json}")));
                }
                ffi::EVENT_QUEUED => {
                    let _ = tx.send(FromNet::Queued(value));
                }
                ffi::EVENT_MATCH_FOUND => {
                    let match_id = value["match_id"].as_str().unwrap_or("").to_owned();
                    log::info!("Warpzone ranked: match found {json}");
                    let _ = tx.send(FromNet::MatchFound { match_id });
                }
                ffi::EVENT_MATCH_FINISHED => {
                    report_open = false;
                    log::info!("Warpzone ranked: match finished {json}");
                    let _ = tx.send(FromNet::MatchFinished(value));
                }
                ffi::EVENT_MATCH_REPORTED => {
                    report_open = false;
                    log::info!("Warpzone ranked: result reported {json}");
                }
                ffi::EVENT_ERROR => {
                    let _ = tx.send(FromNet::Error(json));
                }
                _ => {}
            }
        }
        // VERA's lockstep datagrams out.
        if let Some(bridge) = &bridge {
            for (&seat, socket) in &bridge.sockets {
                while let Ok((len, from)) = socket.recv_from(&mut buf[2..]) {
                    if from != bridge.game {
                        continue;
                    }
                    buf[0] = seat;
                    buf[1] = bridge.my_seat;
                    send_to_seat(api, &client, bridge, &peers, host, seat, &buf[..len + 2]);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn handle(
    api: &Api,
    client: &Client,
    msg: ToNet,
    bridge: &mut Option<Bridge>,
    peers: &HashMap<u32, Peer>,
) {
    match msg {
        ToNet::Join { room, code, secret } => {
            let code = code.map(|s| c(&s));
            let secret = secret.map(|s| c(&s));
            unsafe {
                (api.wz_join)(
                    client.ptr,
                    c(&room).as_ptr(),
                    ffi::c_opt(code.as_ref()),
                    ffi::c_opt(secret.as_ref()),
                )
            };
        }
        ToNet::Spectate { room, code, secret } => {
            let code = code.map(|s| c(&s));
            let secret = secret.map(|s| c(&s));
            unsafe {
                (api.wz_join_spectator)(
                    client.ptr,
                    c(&room).as_ptr(),
                    ffi::c_opt(code.as_ref()),
                    ffi::c_opt(secret.as_ref()),
                )
            };
        }
        ToNet::Host => {
            let mods = super::mods::active().hash;
            let options = host_options(
                std::env::var("WARPZONE_HOST_OPTIONS").ok().as_deref(),
                Some(mods.as_str()).filter(|h| !h.is_empty()),
            );
            log::info!("Warpzone online: host options {options}");
            unsafe { (api.wz_host)(client.ptr, c(&options).as_ptr()) }
        }
        ToNet::Send {
            peer,
            channel,
            data,
        } => match peer {
            Some(peer) => unsafe {
                (api.wz_send)(
                    client.ptr,
                    peer,
                    channel,
                    data.as_ptr().cast(),
                    data.len(),
                    1,
                );
            },
            None => {
                for peer in peers.keys() {
                    unsafe {
                        (api.wz_send)(
                            client.ptr,
                            *peer,
                            channel,
                            data.as_ptr().cast(),
                            data.len(),
                            1,
                        );
                    }
                }
            }
        },
        ToNet::Queue(queue) => {
            if let Some(kit) = ffi::kit_api() {
                log::info!("Warpzone ranked: queueing for {queue}");
                unsafe { (kit.wz_queue)(client.ptr, c(&queue).as_ptr(), std::ptr::null()) };
            }
        }
        ToNet::LeaveQueue => {
            if let Some(kit) = ffi::kit_api() {
                unsafe { (kit.wz_leave_queue)(client.ptr) };
            }
        }
        ToNet::Report(match_id, report) => {
            if let Some(kit) = ffi::kit_api() {
                log::info!("Warpzone ranked: reporting {match_id}: {report}");
                unsafe {
                    (kit.wz_report_match)(client.ptr, c(&match_id).as_ptr(), c(&report).as_ptr())
                };
            }
        }
        ToNet::Close(_) => unreachable!("handled by the loop"),
        ToNet::Bridge {
            my_seat,
            seats,
            game_port,
            sockets,
        } => {
            for (_, socket) in &sockets {
                let _ = socket.set_nonblocking(true);
            }
            *bridge = Some(Bridge {
                my_seat,
                seats,
                game: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, game_port)),
                sockets: sockets.into_iter().collect(),
            });
        }
    }
}

/// Before a close: polls up to 3 s until the server answered the ranked
/// report (`MATCH_REPORTED` or `MATCH_FINISHED`).
fn finish_report(api: &Api, client: &Client) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        // SAFETY: our client, on its one thread.
        unsafe { (api.wz_poll)(client.ptr) };
        let mut event = ffi::RawEvent {
            kind: 0,
            peer: 0,
            channel: 0,
            reliable: 0,
            data: std::ptr::null(),
            len: 0,
            json: std::ptr::null(),
        };
        while unsafe { (api.wz_next_event)(client.ptr, &mut event) } == 1 {
            if matches!(event.kind, ffi::EVENT_MATCH_REPORTED | ffi::EVENT_MATCH_FINISHED) {
                log::info!("Warpzone ranked: report answered before closing");
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    log::warn!("Warpzone ranked: no answer to the report before closing");
}

/// The `wz_host` options of VERA's room: public, 8 players, anybody may watch
/// (`super::watch`), unless the player chose otherwise when hosting
/// (`WARPZONE_HOST_OPTIONS`, the launcher's visibility/entry/spectators). A
/// friends-only room has no code, so its entry is `open`; `approve` is taken
/// as `open` too, as VERA has no screen to let a knocking player in.
/// `lockfile`: the hash of the host's active mod set, so the room is marked
/// modded and joining players sync it (docs/mods.md).
fn host_options(chosen: Option<&str>, lockfile: Option<&str>) -> String {
    let chosen: serde_json::Value = chosen
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let pick = |key: &str, allowed: &[&'static str], default: &'static str| {
        let v = chosen.get(key).and_then(|v| v.as_str()).unwrap_or(default);
        allowed.iter().copied().find(|a| *a == v).unwrap_or(default)
    };
    let visibility = pick("visibility", &["public", "unlisted", "friends"], "public");
    let entry = match pick("entry", &["open", "code"], "open") {
        "code" if visibility != "friends" => "code",
        _ => "open",
    };
    let spectators = pick("spectators", &["nobody", "friends", "everyone"], "everyone");
    let mut options = serde_json::json!({
        "visibility": visibility,
        "entry": entry,
        "max_players": 8,
        "spectators": spectators,
    });
    if let Some(lockfile) = lockfile {
        options["lockfile"] = serde_json::json!(lockfile);
    }
    options.to_string()
}

/// The room peer that carries datagrams for `seat`: that player when we can
/// reach them (the host reaches everybody), else the host.
fn peer_for_seat(bridge: &Bridge, peers: &HashMap<u32, Peer>, host: bool, seat: u8) -> Option<u32> {
    let account = *bridge.seats.get(usize::from(seat))?;
    if let Some((&peer, _)) = peers.iter().find(|(_, p)| p.account == account) {
        return Some(peer);
    }
    // A guest reaches only the host.
    (!host).then(|| peers.keys().next().copied()).flatten()
}

fn send_to_seat(
    api: &Api,
    client: &Client,
    bridge: &Bridge,
    peers: &HashMap<u32, Peer>,
    host: bool,
    seat: u8,
    packet: &[u8],
) {
    if let Some(peer) = peer_for_seat(bridge, peers, host, seat) {
        unsafe {
            (api.wz_send)(
                client.ptr,
                peer,
                CHANNEL_GAME,
                packet.as_ptr().cast(),
                packet.len(),
                0,
            )
        };
    }
}

/// A lockstep datagram from the room: ours to hand to VERA, or (host) one to
/// pass on to another guest.
fn route_in(
    api: &Api,
    client: &Client,
    bridge: &Option<Bridge>,
    peers: &HashMap<u32, Peer>,
    host: bool,
    data: &[u8],
) {
    let (Some(bridge), [to, from, payload @ ..]) = (bridge, data) else {
        return;
    };
    if *to == bridge.my_seat {
        if let Some(socket) = bridge.sockets.get(from) {
            let _ = socket.send_to(payload, bridge.game);
        }
    } else if host {
        send_to_seat(api, client, bridge, peers, host, *to, data);
    }
}

/// A free local UDP port and its socket, for the bridge.
pub(crate) fn local_socket() -> std::io::Result<UdpSocket> {
    UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
}

/// A free local port for VERA's own lockstep socket.
pub(crate) fn free_port() -> std::io::Result<u16> {
    let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))?;
    Ok(socket.local_addr()?.port())
}

#[allow(dead_code)]

#[cfg(all(test, tests_app))]
mod tests {
    use super::host_options;

    #[test]
    fn host_options_follow_the_players_choice() {
        let default =
            r#"{"entry":"open","max_players":8,"spectators":"everyone","visibility":"public"}"#;
        assert_eq!(host_options(None, None), default);
        assert_eq!(host_options(Some("not json"), None), default);
        assert_eq!(
            host_options(Some(
                r#"{"visibility":"friends","entry":"code","spectators":"friends"}"#
            ), None),
            r#"{"entry":"open","max_players":8,"spectators":"friends","visibility":"friends"}"#
        );
        assert_eq!(
            host_options(Some(
                r#"{"visibility":"unlisted","entry":"code","spectators":"nobody"}"#
            ), None),
            r#"{"entry":"code","max_players":8,"spectators":"nobody","visibility":"unlisted"}"#
        );
        // A modded host's room carries its mod set.
        assert_eq!(
            host_options(None, Some("ab12")),
            r#"{"entry":"open","lockfile":"ab12","max_players":8,"spectators":"everyone","visibility":"public"}"#
        );
    }
}
