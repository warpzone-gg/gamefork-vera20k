//! *(VERA, Warpzone fork)* Warpzone replays: every match's lockstep
//! log as a `.wzreplay` (Warpzone docs/kit.md#replays), and the launcher's
//! Watch (`--warpzone-replay <file>`) played through VERA's own replay viewer.
//!
//! VERA already records each authored match's orders and state hashes
//! (`sim::replay::ReplayLog`, `replays/*.json`). When that log is written, this
//! module writes it again through libwarpzone's replay writer into
//! `<warpzone home>/replays/vera20k/`, where the launcher's Replays page lists
//! it:
//!
//! - the one keyframe (tick 0) is the log's start: header, the resolved launch
//!   and the frame-zero session, with every player's name replaced by
//!   `Player <n>` (names live in the header's `participants` only);
//! - every frame is one input on seat 0: that frame's `ReplayTick` (its
//!   orders, the state hash when the frame hashed, scenario services), JSON;
//! - the checksum is the newest recorded state hash, the same on both sides,
//!   so the library's checksums are VERA's own state hashes.
//!
//! Watching reads it back the same way (restore takes the start, step collects
//! the frames), puts the names back from `participants`, and opens VERA's
//! `--replay` viewer on the rebuilt log; that viewer checks every recorded
//! state hash on the way and the final one at the end.

use std::ffi::{OsString, c_int, c_void};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::ffi::{self, ReplayGame, ReplayInput, c};
use crate::sim::replay::{ReplayLog, ReplayTick};

/// Replay files of VERA this machine keeps (newest first; the rest go).
const KEPT: usize = 50;

/// What the callbacks work on: the start (the only keyframe) and the frames.
#[derive(Default)]
struct Tape {
    start: Vec<u8>,
    ticks: Vec<ReplayTick>,
    hash: u64,
    bad_input: bool,
}

unsafe extern "C" fn snapshot(user: *mut c_void, buf: *mut u8, cap: usize) -> usize {
    // SAFETY: `user` is the `Tape` the caller passed, alive during the call.
    let tape = unsafe { &*(user as *const Tape) };
    if !buf.is_null() && cap >= tape.start.len() {
        // SAFETY: the library gave `cap` writable bytes at `buf`.
        unsafe { std::ptr::copy_nonoverlapping(tape.start.as_ptr(), buf, tape.start.len()) };
    }
    tape.start.len()
}

unsafe extern "C" fn restore(user: *mut c_void, state: *const u8, len: usize) -> c_int {
    // SAFETY: as in `snapshot`; `state` holds `len` bytes.
    let tape = unsafe { &mut *(user as *mut Tape) };
    tape.start = if state.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(state, len) }.to_vec()
    };
    tape.ticks.clear();
    tape.hash = 0;
    0
}

unsafe extern "C" fn step(user: *mut c_void, _tick: u64, inputs: *const ReplayInput, n: usize) {
    // SAFETY: as in `snapshot`; `inputs` holds `n` entries.
    let tape = unsafe { &mut *(user as *mut Tape) };
    let inputs = if inputs.is_null() {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(inputs, n) }
    };
    for input in inputs
        .iter()
        .filter(|input| input.seat == 0 && !input.data.is_null())
    {
        let data = unsafe { std::slice::from_raw_parts(input.data, input.len) };
        match serde_json::from_slice::<ReplayTick>(data) {
            Ok(tick) => {
                if let Some(hash) = tick.state_hash {
                    tape.hash = hash;
                }
                tape.ticks.push(tick);
            }
            Err(_) => tape.bad_input = true,
        }
    }
}

unsafe extern "C" fn checksum(user: *mut c_void) -> u64 {
    // SAFETY: as in `snapshot`.
    unsafe { &*(user as *const Tape) }.hash
}

fn game(tape: &mut Tape) -> ReplayGame {
    ReplayGame {
        user: (tape as *mut Tape).cast(),
        snapshot,
        restore,
        step,
        checksum,
        seats_changed: None,
    }
}

/// `<home>/replays/vera20k`, the kit's `replay::local_dir` (the launcher's
/// Replays page reads it): `WARPZONE_HOME`, else the platform's data folder.
fn local_dir() -> PathBuf {
    let home = super::mods::home();
    home.join("replays").join(super::GAME_ID)
}

/// `Player <n>` for the n-th human of the launch.
fn placeholder(index: usize) -> String {
    format!("Player {}", index + 1)
}

/// Every string of `value` that `map` knows becomes its mapping.
fn rename(value: &mut Value, map: &dyn Fn(&str) -> Option<String>) {
    match value {
        Value::String(text) => {
            if let Some(new) = map(text) {
                *text = new;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| rename(item, map)),
        Value::Object(fields) => fields.values_mut().for_each(|item| rename(item, map)),
        _ => {}
    }
}

/// A token of the header (`game_version`, `build`): 1-64 of `A-Z a-z 0-9 . _ - +`.
fn token(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+'))
        .take(64)
        .collect();
    if kept.is_empty() { "0".into() } else { kept }
}

pub(crate) fn game_version() -> &'static str {
    option_env!("VERA_WZ_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// The keyframe and the header of a log, or why it cannot be a replay.
fn prepare(log: &ReplayLog, now: i64) -> Result<(Vec<u8>, Value)> {
    let startup = log.standalone_startup()?;
    let (names, bots) = startup
        .blueprint()
        .slot_roster()
        .ok_or_else(|| anyhow::anyhow!("a map-House campaign has no seats to publish"))?;
    let mut start = ReplayLog::new(log.header.clone());
    start.startup = log.startup.clone();
    start.initial_scenario_services = log.initial_scenario_services.clone();
    let mut value = serde_json::to_value(&start)?;
    rename(&mut value, &|text| {
        names.iter().position(|n| n == text).map(placeholder)
    });
    let humans = names.len();
    let seats: Vec<Value> = (0..humans + bots)
        .map(|seat| json!({ "seat": seat, "bot": seat >= humans }))
        .collect();
    let participants: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(seat, name)| {
            let name: String = name
                .chars()
                .filter(|ch| !ch.is_control())
                .take(32)
                .collect();
            json!({ "seat": seat, "name": name })
        })
        .collect();
    let seconds = log.ticks.len() as i64 / i64::from(log.header.tick_hz.max(1));
    let header = json!({
        "game": super::GAME_ID,
        "game_version": token(game_version()),
        "build": token(env!("VERA20K_NETWORK_BUILD")),
        "seed": log.header.seed,
        "tick_rate": log.header.tick_hz.clamp(1, 10_000),
        "started": (now - seconds).max(0),
        "seats": seats,
        "participants": participants,
    });
    Ok((serde_json::to_vec(&value)?, header))
}

/// Writes `log` as a `.wzreplay` when libwarpzone is there and the log can
/// be played back (a fresh authored match). Never fails the caller.
pub(crate) fn export(log: &ReplayLog) {
    let (Some(api), Some(data)) = (ffi::api(), ffi::data_api()) else {
        return;
    };
    if log.ticks.is_empty() {
        return;
    }
    let now = crate::util::time::SystemTime::now()
        .duration_since(crate::util::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (start, header) = match prepare(log, now) {
        Ok(prepared) => prepared,
        Err(error) => {
            log::info!("Warpzone: no replay of this match: {error:#}");
            return;
        }
    };
    let dir = local_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        log::warn!("Warpzone: replay folder {}: {error}", dir.display());
        return;
    }
    let started = header["started"].as_i64().unwrap_or(now);
    let mut path = dir.join(format!("{started}.wzreplay"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{started}-{n}.wzreplay"));
        n += 1;
    }
    match write(api, data, &path, &header, start, &log.ticks) {
        Ok(()) => {
            log::info!(
                "Warpzone: replay of {} frames -> {}",
                log.ticks.len(),
                path.display()
            );
            prune(&dir);
        }
        Err(error) => {
            log::warn!("Warpzone: replay {}: {error:#}", path.display());
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn write(
    api: &ffi::Api,
    data: &ffi::DataApi,
    path: &Path,
    header: &Value,
    start: Vec<u8>,
    ticks: &[ReplayTick],
) -> Result<()> {
    let mut tape = Tape {
        start,
        ..Tape::default()
    };
    let game = game(&mut tape);
    // One keyframe (the start): later ones would be the start again.
    let options = c(r#"{"keyframe_ticks":1000000000000}"#);
    let (cpath, cheader) = (c(&path.to_string_lossy()), c(&header.to_string()));
    // SAFETY: valid C strings, `game` points at `tape`, which outlives the writer.
    let writer = unsafe {
        (data.wz_replay_writer_create)(
            cpath.as_ptr(),
            cheader.as_ptr(),
            options.as_ptr(),
            &game,
            std::ptr::null(),
        )
    };
    if writer.is_null() {
        bail!("{}", ffi::last_error(api));
    }
    let mut failed = None;
    for tick in ticks {
        let bytes = serde_json::to_vec(tick)?;
        // SAFETY: a live writer and `bytes.len()` bytes.
        if unsafe { (data.wz_replay_writer_input)(writer, 0, bytes.as_ptr().cast(), bytes.len()) }
            != 0
        {
            failed = Some(ffi::last_error(api));
            break;
        }
        if let Some(hash) = tick.state_hash {
            // SAFETY: `game.user` is `tape`; nothing else holds it now.
            unsafe { (*(game.user as *mut Tape)).hash = hash };
        }
        // SAFETY: as above.
        if unsafe { (data.wz_replay_writer_end_tick)(writer, &game, std::ptr::null()) } != 0 {
            failed = Some(ffi::last_error(api));
            break;
        }
    }
    // SAFETY: frees the writer.
    let done = ffi::owned(api, unsafe { (data.wz_replay_writer_finish)(writer) });
    match (failed, done) {
        (Some(error), _) => bail!("{error}"),
        (None, None) => bail!("{}", ffi::last_error(api)),
        (None, Some(_)) => Ok(()),
    }
}

/// Keep the newest [`KEPT`] files.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "wzreplay"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(KEPT) {
        let _ = std::fs::remove_file(path);
    }
}

/// Reads a `.wzreplay` back into VERA's log, the names from `participants`.
fn read(api: &ffi::Api, data: &ffi::DataApi, file: &Path) -> Result<(ReplayLog, Value)> {
    let cfile = c(&file.to_string_lossy());
    // SAFETY: a valid C string.
    let replay = unsafe { (data.wz_replay_open)(cfile.as_ptr()) };
    if replay.is_null() {
        bail!("{}", ffi::last_error(api));
    }
    let mut tape = Tape::default();
    let game = game(&mut tape);
    let result = (|| {
        // SAFETY: a live replay; `game` points at `tape`.
        let header =
            ffi::owned(api, unsafe { (data.wz_replay_header)(replay) }).context("replay header")?;
        let header: Value = serde_json::from_str(&header)?;
        if unsafe { (data.wz_replay_start)(replay, &game) } != 0 {
            bail!("{}", ffi::last_error(api));
        }
        loop {
            match unsafe { (data.wz_replay_step)(replay, &game) } {
                1 => {}
                0 => break,
                _ => bail!("{}", ffi::last_error(api)),
            }
        }
        Ok(header)
    })();
    // SAFETY: closes the replay; the callbacks are done.
    unsafe { (data.wz_replay_close)(replay) };
    let header = result?;
    if tape.bad_input {
        bail!("frames that are not VERA's");
    }
    let names: Vec<(String, String)> = header["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let seat = p["seat"].as_u64()? as usize;
            Some((placeholder(seat), p["name"].as_str()?.to_owned()))
        })
        .collect();
    let mut start: Value = serde_json::from_slice(&tape.start).context("replay start")?;
    rename(&mut start, &|text| {
        names
            .iter()
            .find(|(from, _)| from == text)
            .map(|(_, to)| to.clone())
    });
    let mut log: ReplayLog = serde_json::from_value(start).context("replay start")?;
    log.ticks = std::mem::take(&mut tape.ticks);
    Ok((log, header))
}

/// The launcher's Watch: `--warpzone-replay <file>` becomes VERA's
/// `--replay <log.json> --ra2-dir <game folder>` on the log read back from it.
/// Other arguments pass unchanged.
pub fn watch_args(args: Vec<OsString>) -> Result<Vec<OsString>> {
    let mut file = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if text == "--warpzone-replay" {
            file = iter.next().map(PathBuf::from);
        } else if let Some(path) = text.strip_prefix("--warpzone-replay=") {
            file = Some(PathBuf::from(path));
        }
    }
    let Some(file) = file else {
        return Ok(args);
    };
    let (Some(api), Some(data)) = (ffi::api(), ffi::data_api()) else {
        bail!("watching a Warpzone replay needs libwarpzone beside the game");
    };
    let (log, header) =
        read(api, data, &file).with_context(|| format!("Warpzone replay {}", file.display()))?;
    if header["build"].as_str() != Some(&token(env!("VERA20K_NETWORK_BUILD"))) {
        log::warn!(
            "Warpzone: replay of build {} ({}), this is {}: it may not play the same",
            header["game_version"],
            header["build"],
            game_version()
        );
    }
    let config = crate::util::config::GameConfig::load()?;
    let out = config
        .paths
        .machine_settings_dir()
        .join("replays")
        .join("warpzone");
    std::fs::create_dir_all(&out)?;
    let json = out.join(format!(
        "{}.json",
        file.file_stem()
            .map_or("replay".into(), |s| s.to_string_lossy())
    ));
    let mut bytes = Vec::new();
    log.write_json(&mut bytes)?;
    std::fs::write(&json, bytes)?;
    log::info!(
        "Warpzone: watching {} ({} frames) as {}",
        file.display(),
        log.ticks.len(),
        json.display()
    );
    Ok(vec![
        "--replay".into(),
        json.into(),
        "--ra2-dir".into(),
        config.paths.ra2_dir.clone().into(),
    ])
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn names_go_and_come_back() {
        let names = ["Ada".to_string(), "Bob".to_string()];
        let mut value = json!({ "launch": { "humans": [{ "name": "Ada" }, { "name": "Bob" }] } });
        rename(&mut value, &|t| {
            names.iter().position(|n| n == t).map(placeholder)
        });
        assert!(!value.to_string().contains("Ada") && !value.to_string().contains("Bob"));
        let back = [
            (placeholder(0), "Ada".to_string()),
            (placeholder(1), "Bob".to_string()),
        ];
        rename(&mut value, &|t| {
            back.iter().find(|(f, _)| f == t).map(|(_, n)| n.clone())
        });
        assert_eq!(value["launch"]["humans"][1]["name"], "Bob");
    }

    #[test]
    fn header_tokens_are_valid() {
        assert_eq!(token("0.2.5-wz.32"), "0.2.5-wz.32");
        assert_eq!(token("a b/c"), "abc");
        assert_eq!(token(""), "0");
    }
}
