//! *(VERA, Warpzone fork)* The one window of a splitscreen match.
//!
//! A compositor that shows only one window of a game (gamescope, the Steam
//! Deck's Game mode) cannot show the players' own windows side by side, so on
//! X11 the players' processes put their windows INTO this one: an X11 child
//! window each (`split::embed_parent`), which the X server draws into this
//! window's picture. This process (`VERA_SPLIT_HOST=<n>`, started by
//! `split::start`) draws nothing itself and needs no GPU: a black, full-screen
//! top-level window that
//! - prints its window id on stdout (the players' processes embed into it),
//! - lays the players' windows out (`split::region`, player k from the
//!   window's title `split::child_title`) whenever they appear or it resizes,
//! - gives the keyboard to the player under the pointer while it has the
//!   focus (embedded windows get none of their own),
//! - ends when its stdin closes (the warp process ended or ended the session)
//!   or the window is closed.

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, InputFocus,
    PropMode, Window, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

const HOST_ENV: &str = "VERA_SPLIT_HOST";

/// `Some(exit code)` when this process is a splitscreen host.
pub fn run_if_host() -> Option<i32> {
    let n: u32 = std::env::var(HOST_ENV).ok()?.trim().parse().ok()?;
    Some(match run(n) {
        Ok(()) => {
            eprintln!("VERA20k splitscreen window: closed");
            0
        }
        Err(error) => {
            eprintln!("VERA20k splitscreen window: {error:#}");
            1
        }
    })
}

/// The environment that starts `exe` as the host of `n` players.
pub(crate) fn command(exe: &std::path::Path, n: u32) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command.env(HOST_ENV, n.to_string());
    command
}

fn atom(conn: &impl Connection, name: &str) -> Result<u32> {
    Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

fn run(n: u32) -> Result<()> {
    let (conn, screen_num) = x11rb::connect(None).context("no X display")?;
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let (mut width, mut height) = (screen.width_in_pixels, screen.height_in_pixels);
    let host = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        host,
        root,
        0,
        0,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new()
            .background_pixel(screen.black_pixel)
            .event_mask(
                EventMask::STRUCTURE_NOTIFY
                    | EventMask::SUBSTRUCTURE_NOTIFY
                    | EventMask::FOCUS_CHANGE
                    | EventMask::EXPOSURE,
            ),
    )?;
    let utf8 = atom(&conn, "UTF8_STRING")?;
    let net_wm_name = atom(&conn, "_NET_WM_NAME")?;
    let protocols = atom(&conn, "WM_PROTOCOLS")?;
    let delete = atom(&conn, "WM_DELETE_WINDOW")?;
    let ping = atom(&conn, "_NET_WM_PING")?;
    let wm_state = atom(&conn, "_NET_WM_STATE")?;
    let fullscreen = atom(&conn, "_NET_WM_STATE_FULLSCREEN")?;
    let pid = atom(&conn, "_NET_WM_PID")?;
    let title = crate::app::WINDOW_TITLE;
    conn.change_property8(
        PropMode::REPLACE,
        host,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    )?;
    conn.change_property8(PropMode::REPLACE, host, net_wm_name, utf8, title.as_bytes())?;
    conn.change_property8(
        PropMode::REPLACE,
        host,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"vera20k\0vera20k\0",
    )?;
    conn.change_property32(
        PropMode::REPLACE,
        host,
        protocols,
        AtomEnum::ATOM,
        &[delete, ping],
    )?;
    conn.change_property32(
        PropMode::REPLACE,
        host,
        wm_state,
        AtomEnum::ATOM,
        &[fullscreen],
    )?;
    conn.change_property32(
        PropMode::REPLACE,
        host,
        pid,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )?;
    conn.map_window(host)?;
    conn.flush()?;

    // The window id and its size, for the players' processes.
    println!("{host} {width} {height}");
    std::io::stdout().flush()?;

    // stdin closing ends the host.
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut sink = [0u8; 64];
            let mut stdin = std::io::stdin();
            while matches!(stdin.read(&mut sink), Ok(k) if k > 0) {}
            stop.store(true, Ordering::Relaxed);
        });
    }

    let mut layout_due = true;
    while !stop.load(Ordering::Relaxed) {
        while let Some(event) = conn.poll_for_event()? {
            match event {
                Event::ConfigureNotify(e) if e.window == host => {
                    if (e.width, e.height) != (width, height) {
                        (width, height) = (e.width, e.height);
                        layout_due = true;
                    }
                }
                Event::CreateNotify(e) if e.parent == host => layout_due = true,
                Event::MapNotify(e) if e.event == host => layout_due = true,
                Event::PropertyNotify(_) => layout_due = true,
                Event::ClientMessage(e) if e.type_ == protocols => {
                    let data = e.data.as_data32();
                    if data[0] == delete {
                        return Ok(());
                    }
                    if data[0] == ping {
                        let mut reply = e;
                        reply.window = root;
                        conn.send_event(
                            false,
                            root,
                            EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                            reply,
                        )?;
                    }
                }
                _ => {}
            }
        }
        // A player's window can go at any moment (its process ended): an
        // error about it ends nothing here.
        if layout_due {
            layout_due = false;
            if let Err(error) = layout(&conn, host, (width, height), n) {
                eprintln!("VERA20k splitscreen window: layout: {error}");
                layout_due = true;
            }
        }
        if let Err(error) = follow_pointer(&conn, host) {
            eprintln!("VERA20k splitscreen window: focus: {error}");
        }
        conn.flush()?;
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

/// Player k's window, from its title.
fn player_of(conn: &impl Connection, window: Window) -> Result<Option<u32>> {
    let name = conn
        .get_property(false, window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64)?
        .reply()?;
    Ok(super::split::player_from_title(&String::from_utf8_lossy(
        &name.value,
    )))
}

fn layout(conn: &impl Connection, host: Window, size: (u16, u16), n: u32) -> Result<()> {
    let tree = conn.query_tree(host)?.reply()?;
    for child in tree.children {
        // A title set later re-runs the layout.
        let _ = conn.change_window_attributes(
            child,
            &x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                .event_mask(EventMask::PROPERTY_CHANGE),
        );
        let Ok(Some(k)) = player_of(conn, child) else {
            continue;
        };
        let ((x, y), (w, h)) =
            super::split::region((0, 0), (u32::from(size.0), u32::from(size.1)), k, n);
        let _ = conn.configure_window(
            child,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(w.max(1))
                .height(h.max(1)),
        );
    }
    Ok(())
}

/// While this window (or a player's window in it) has the keyboard, it goes
/// to the player under the pointer.
fn follow_pointer(conn: &impl Connection, host: Window) -> Result<()> {
    let focus = conn.get_input_focus()?.reply()?.focus;
    let pointer = conn.query_pointer(host)?.reply()?;
    if !pointer.same_screen || pointer.child == x11rb::NONE || pointer.child == focus {
        return Ok(());
    }
    let tree = conn.query_tree(host)?.reply()?;
    if focus == host || tree.children.contains(&focus) {
        let _ = conn.set_input_focus(InputFocus::PARENT, pointer.child, x11rb::CURRENT_TIME);
    }
    Ok(())
}
