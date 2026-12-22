//! *(VERA, Warpzone fork)* Splitscreen: 2-12 players on one machine,
//! one controller each.
//!
//! Each player gets a VERA process of their own, started here as a `-SPAWN`
//! client of a direct-UDP match on 127.0.0.1 with the others: every player
//! has their own House, view, sidebar, radar, money, selection and fog
//! through the ordinary multiplayer owners, and the lockstep keeps the worlds
//! identical. Player k reads only controller k (`gamepad::Pads`), so no
//! window needs the focus. Only player 1's process plays sound.
//!
//! One window: on X11 (also gamescope, the Steam Deck's Game mode, which
//! shows one window of a game) a host process (`split_host`) opens one black
//! full-screen window and each player's window is an X11 child of it, laid
//! out in a grid (`region`); a tile smaller than 640x480 shows the game
//! drawn at 640x480 or more, scaled down (`min_frame`). Elsewhere (Wayland only, Windows,
//! macOS, or `VERA_SPLIT_WINDOWS=1`) the players' own windows tile the
//! screen.
//!
//! The warp menu's Change mode page sets the player count
//! (`Settings::local_players`); its Enter starts the match. This (warp)
//! process hides, silent, while the players' processes run, and ends the warp
//! session when they have all ended (after their score screens).

use std::cell::RefCell;
use std::process::{Child, Command};

use anyhow::{Context, Result};

use super::warp_state::Settings;
use crate::app::state::AppState;

/// `VERA_SPLIT=k/n`: this process is player k of n (k from 0).
const SPLIT_ENV: &str = "VERA_SPLIT";
/// `VERA_SPLIT_PARENT=<window> <width> <height>`: the host window this
/// player's window goes into, and its size.
const PARENT_ENV: &str = "VERA_SPLIT_PARENT";

/// The most players on one screen.
pub(crate) const MAX_PLAYERS: u32 = 12;

struct Session {
    children: Vec<Child>,
    /// The one window's process; its stdin open while the session runs.
    host: Option<Child>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// This process's place in a splitscreen match started by another VERA.
pub(crate) fn child_seat() -> Option<(u32, u32)> {
    let text = std::env::var(SPLIT_ENV).ok()?;
    let (k, n) = text.split_once('/')?;
    let (k, n) = (k.trim().parse().ok()?, n.trim().parse().ok()?);
    (k < n && (2..=MAX_PLAYERS).contains(&n)).then_some((k, n))
}

/// This (warp) process waits, hidden, for its splitscreen players.
pub(crate) fn waiting() -> bool {
    SESSION.with(|s| s.borrow().is_some())
}

/// Whether the window is placed by the split (not remembered as the player's).
pub(crate) fn active() -> bool {
    child_seat().is_some() || waiting()
}

/// In a splitscreen player's window: a pointer event from outside its client
/// area (the pointer is over another player's window, or a grab sends it
/// here), which must neither move this player's cursor nor scroll the map.
pub(crate) fn foreign_pointer(state: &AppState, event: &winit::event::WindowEvent) -> bool {
    use winit::event::WindowEvent as E;
    if child_seat().is_none() {
        return false;
    }
    match event {
        E::CursorMoved { position, .. } => {
            let size = state.platform.window.inner_size();
            position.x < 0.0
                || position.y < 0.0
                || position.x >= f64::from(size.width)
                || position.y >= f64::from(size.height)
        }
        E::CursorLeft { .. } => true,
        _ => false,
    }
}

/// The rectangle of player `k` of `n` on a screen at `pos` of `size`: a grid
/// of `cols` = ceil(sqrt(n)) columns (side by side for two, quadrants for
/// three and four, 3x2 for six, 4x3 for twelve), its last row centred.
pub(crate) fn region(
    pos: (i32, i32),
    size: (u32, u32),
    k: u32,
    n: u32,
) -> ((i32, i32), (u32, u32)) {
    let n = n.max(1);
    let cols = (1..=n).find(|c| c * c >= n).unwrap_or(n);
    let rows = n.div_ceil(cols);
    let (w, h) = (size.0 / cols, size.1 / rows);
    let (col, row) = (k % cols, k / cols);
    let in_row = if row + 1 == rows {
        n - row * cols
    } else {
        cols
    };
    let left = (size.0 - in_row * w) / 2;
    (
        (pos.0 + (left + col * w) as i32, pos.1 + (row * h) as i32),
        (w, h),
    )
}

/// The title of player `k`'s window, by which the host lays it out.
pub(crate) fn child_title(k: u32) -> String {
    format!("{} player {}", crate::app::WINDOW_TITLE, k + 1)
}

/// Player k from a window title of `child_title`.
pub(crate) fn player_from_title(title: &str) -> Option<u32> {
    let rest = title.strip_prefix(crate::app::WINDOW_TITLE)?;
    let k: u32 = rest.strip_prefix(" player ")?.trim().parse().ok()?;
    k.checked_sub(1)
}

/// In a splitscreen player's process with one window: the host window this
/// player's window goes into, and this player's tile of it.
pub fn embed_parent() -> Option<(u32, ((i32, i32), (u32, u32)))> {
    let (k, n) = child_seat()?;
    let text = std::env::var(PARENT_ENV).ok()?;
    let mut parts = text.split_whitespace().map(|p| p.parse::<u32>().ok());
    let (window, width, height) = (parts.next()??, parts.next()??, parts.next()??);
    Some((window, region((0, 0), (width, height), k, n)))
}

/// The smallest frame a splitscreen player's process draws, gamemd's
/// smallest mode: a smaller tile shows it scaled down
/// (`GpuContext::set_min_frame`).
pub(crate) fn min_frame() -> Option<(u32, u32)> {
    child_seat().map(|_| (640, 480))
}

/// Memory a player's process takes in a match, at least (measured: 1.2 to
/// 1.5 GB with its textures).
const PLAYER_MEMORY_MB: u64 = 1_100;

/// Refuses `n` players where the free memory clearly cannot hold them
/// (Linux; elsewhere nothing is checked).
fn enough_memory(n: u32) -> Result<()> {
    let Ok(info) = std::fs::read_to_string("/proc/meminfo") else {
        return Ok(());
    };
    let Some(free_mb) = info
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        .map(|kb| kb / 1024)
    else {
        return Ok(());
    };
    let fits = (free_mb / PLAYER_MEMORY_MB).min(u64::from(MAX_PLAYERS));
    anyhow::ensure!(
        u64::from(n) <= fits,
        "{n} players need about {:.0} GB of free memory, this computer has {:.1} GB free: \
         at most {fits} players here",
        (u64::from(n) * PLAYER_MEMORY_MB) as f64 / 1024.0,
        free_mb as f64 / 1024.0
    );
    Ok(())
}

/// Whether the players' windows can go into one window here.
fn one_window() -> bool {
    cfg!(all(
        unix,
        not(any(target_os = "macos", target_os = "android"))
    )) && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
        && std::env::var_os("VERA_SPLIT_WINDOWS").is_none_or(|v| v != "1")
}

/// Starts the one window's process: its id and size, or `None` (then the
/// players open windows of their own).
fn start_host(exe: &std::path::Path, n: u32) -> Option<(Child, String)> {
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
    {
        use std::io::BufRead;
        let mut command = super::split_host::command(exe, n);
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        let mut host = match command.spawn() {
            Ok(host) => host,
            Err(error) => {
                log::warn!("Splitscreen: no window process: {error}");
                return None;
            }
        };
        let mut line = String::new();
        let read = host
            .stdout
            .take()
            .map(|out| std::io::BufReader::new(out).read_line(&mut line));
        if !matches!(read, Some(Ok(k)) if k > 0) {
            log::warn!("Splitscreen: the window process did not open a window");
            let _ = host.kill();
            let _ = host.wait();
            return None;
        }
        log::info!("Splitscreen: one window {}", line.trim());
        Some((host, line.trim().to_owned()))
    }
    #[cfg(not(all(unix, not(any(target_os = "macos", target_os = "android")))))]
    {
        let _ = (exe, n);
        None
    }
}

/// Moves a window to player `k` of `n`'s part of its screen.
pub(crate) fn place_window(window: &winit::window::Window, k: u32, n: u32) {
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return;
    };
    let pos = monitor.position();
    let size = monitor.size();
    let ((x, y), (w, h)) = region((pos.x, pos.y), (size.width, size.height), k, n);
    window.set_fullscreen(None);
    window.set_maximized(false);
    window.set_decorations(false);
    let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
    log::info!("Splitscreen: player {} of {n} at {x},{y} {w}x{h}", k + 1);
}

/// Starts a splitscreen match of `settings` (`local_players` > 1): the other
/// players' processes, then this one's match.
pub(crate) fn start(state: &mut AppState, settings: &Settings, name: &str) -> Result<()> {
    let n = settings.local_players.clamp(2, MAX_PLAYERS);
    enough_memory(n)?;
    let ports = (0..n)
        .map(|_| super::net::free_port())
        .collect::<std::io::Result<Vec<u16>>>()?;
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32);
    let names: Vec<String> = (0..n)
        .map(|k| {
            if k == 0 {
                super::warp_state::clean_name(name)
            } else {
                format!("Player {}", k + 1)
            }
        })
        .collect();
    let file = |k: u32| -> String {
        let s = settings;
        let mut text = format!(
            "[Warpzone]\nName={}\nSeat={k}\nPort={}\nSeed={seed}\nMap={}\nMode={}\nAI={}\n\
             AILevel={}\nCredits={}\nUnits=0\nSpeed={}\n{}AvoidMap={}\n",
            names[k as usize],
            ports[k as usize],
            s.map,
            // Teams need a mode that has them.
            if s.split_together && s.ai > 0 {
                "Battle"
            } else {
                s.mode.as_str()
            },
            s.ai,
            s.ai_level,
            s.credits,
            s.speed,
            s.rule_lines(),
            s.last_map
        );
        if s.split_together {
            text += "Teams=Players vs AI\n";
        }
        // The first player's side choice; the others draw theirs.
        text += &format!("Side0={}\n", s.side);
        for (i, other) in (0..n).filter(|&o| o != k).enumerate() {
            text += &format!(
                "[Peer{}]\nName={}\nSeat={other}\nPort={}\n",
                i + 1,
                names[other as usize],
                ports[other as usize]
            );
        }
        text
    };
    let base = crate::util::config::default_settings_dir()
        .context("no settings folder")?
        .join("warpzone")
        .join("split");
    let exe = std::env::current_exe()?;
    let ra2 = state
        .config
        .game_config()
        .map(|config| config.paths.ra2_dir.clone())
        .context("no game folder")?;
    let host = one_window().then(|| start_host(&exe, n)).flatten();
    let threads = std::thread::available_parallelism()
        .map_or(2, |c| c.get() as u32)
        .div_ceil(n)
        .max(2);
    let mut children = Vec::new();
    for k in 0..n {
        let dir = base.join(format!("player{}", k + 1));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("spawn.ini"), file(k))?;
        let mut command = Command::new(&exe);
        command.arg("-SPAWN");
        if k > 0 {
            command.arg("-NOAUDIO");
        }
        command
            .current_dir(&dir)
            .env(SPLIT_ENV, format!("{k}/{n}"))
            .env("WARPZONE_DATA_RA2", &ra2)
            // The players share the machine's cores.
            .env("RAYON_NUM_THREADS", threads.to_string());
        if let Some((_, parent)) = &host {
            // gamescope's Vulkan layer would show the player's frames as the
            // whole game's instead of inside the one window.
            command
                .env(PARENT_ENV, parent)
                .env("ENABLE_GAMESCOPE_WSI", "0")
                .env("DISABLE_GAMESCOPE_WSI", "1");
        }
        // A test's virtual pads: player k reads `<script>.<k+1>`.
        if let Some(script) = std::env::var_os("VERA_PAD_SCRIPT") {
            let mut script = script;
            script.push(format!(".{}", k + 1));
            command.env("VERA_PAD_SCRIPT", script);
        }
        match command.spawn() {
            Ok(child) => {
                log::info!("Splitscreen: player {} is process {}", k + 1, child.id());
                children.push(child);
            }
            Err(error) => {
                for mut child in children.into_iter().chain(host.map(|(h, _)| h)) {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                return Err(error).with_context(|| format!("cannot start player {}", k + 1));
            }
        }
    }
    SESSION.with(|s| {
        *s.borrow_mut() = Some(Session {
            children,
            host: host.map(|(h, _)| h),
        })
    });
    let window = &state.platform.window;
    window.set_fullscreen(None);
    window.set_visible(false);
    Ok(())
}

/// Each frame while the players play: `true` once they have all ended.
pub(crate) fn poll() -> bool {
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        let Some(session) = s.as_mut() else {
            return false;
        };
        session
            .children
            .retain_mut(|child| child.try_wait().ok().flatten().is_none());
        // The one window closed: the players' windows went with it.
        let host_gone = session
            .host
            .as_mut()
            .is_some_and(|host| host.try_wait().ok().flatten().is_some());
        if host_gone {
            log::info!("Splitscreen: the window was closed");
            for child in &mut session.children {
                let _ = child.kill();
                let _ = child.wait();
            }
            session.children.clear();
        }
        if session.children.is_empty() {
            log::info!("Splitscreen: every player has ended");
            if let Some(mut host) = session.host.take() {
                drop(host.stdin.take());
                let _ = host.wait();
            }
            *s = None;
            return true;
        }
        false
    })
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn two_side_by_side_and_four_in_quadrants() {
        assert_eq!(region((0, 0), (1920, 1080), 1, 2), ((960, 0), (960, 1080)));
        assert_eq!(
            region((100, 0), (1920, 1080), 0, 2),
            ((100, 0), (960, 1080))
        );
        assert_eq!(region((0, 0), (1920, 1080), 2, 3), ((480, 540), (960, 540)));
        assert_eq!(region((0, 0), (1920, 1080), 3, 4), ((960, 540), (960, 540)));
    }

    #[test]
    fn twelve_in_a_four_by_three_grid_and_a_short_last_row_centred() {
        assert_eq!(
            region((0, 0), (1280, 800), 11, 12),
            ((960, 532), (320, 266))
        );
        // Five: three above, two centred below.
        assert_eq!(region((0, 0), (1200, 800), 3, 5), ((200, 400), (400, 400)));
        assert_eq!(player_from_title(&child_title(11)), Some(11));
        assert_eq!(player_from_title(crate::app::WINDOW_TITLE), None);
    }
}
