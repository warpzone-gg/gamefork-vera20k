//! *(VERA, Warpzone fork)* Xbox-style controllers.
//!
//! RA2 is a mouse game, so a pad drives the same paths the mouse does: the
//! left stick moves the cursor (`CursorMoved`, accelerating while held far
//! out), A is the left button (click, or hold and move for a select box), B
//! the right button (deselect / cancel). The rest calls the game's own
//! hotkey commands (`dispatch::handle_hotkey_pressed`), never a key binding:
//!
//! | Pad | In a match |
//! |---|---|
//! | Right stick | scrolls the map (in menus: the mouse wheel) |
//! | X / Y | Deploy / Stop |
//! | LB / RB | previous / next sidebar tab (a ready building: place it) |
//! | LT | select all combat units (`CombatantSelect`) |
//! | RT | next team (1-0, skipping empty ones) |
//! | View | make the selection the first empty team |
//! | D-pad | up: base, down: centre on the selection, left/right: sidebar scroll |
//!
//! In menus the D-pad moves the cursor one menu button (42 shell pixels).
//! | L3 / R3 | sell / repair mode |
//! | START | Escape: the warp menu, or resume |
//!
//! In the warp menu the pad drives the menu itself (`Menu::pad`).
//!
//! Every connected pad drives the one local player; in splitscreen
//! (`split`) player k reads only the k-th controller. `VERA_PAD_SCRIPT=<file>`
//! adds a virtual pad for tests under Xvfb: each line appended to the file
//! (`lx ly rx ry buttons`, sticks -1..1 with y down, buttons comma-separated
//! names or `-`) is the pad's state from then on.

use std::io::{BufRead, Seek};
use std::time::Instant;

/// One pad's buttons as bits (`Button as u32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Button {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LT,
    RT,
    View,
    Start,
    L3,
    R3,
    Up,
    Down,
    Left,
    Right,
}

const BUTTONS: [(Button, &str); 16] = [
    (Button::A, "a"),
    (Button::B, "b"),
    (Button::X, "x"),
    (Button::Y, "y"),
    (Button::LB, "lb"),
    (Button::RB, "rb"),
    (Button::LT, "lt"),
    (Button::RT, "rt"),
    (Button::View, "view"),
    (Button::Start, "start"),
    (Button::L3, "l3"),
    (Button::R3, "r3"),
    (Button::Up, "up"),
    (Button::Down, "down"),
    (Button::Left, "left"),
    (Button::Right, "right"),
];

impl Button {
    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// The pad's state this frame. Sticks are -1..1, y pointing down.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Frame {
    pub buttons: u32,
    pub left: (f32, f32),
    pub right: (f32, f32),
}

impl Frame {
    pub(crate) fn pressed(&self, b: Button) -> bool {
        self.buttons & b.bit() != 0
    }

    /// A script line: `lx ly rx ry buttons`.
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split_whitespace();
        let mut axis = || {
            parts
                .next()?
                .parse::<f32>()
                .ok()
                .map(|v| v.clamp(-1.0, 1.0))
        };
        let left = (axis()?, axis()?);
        let right = (axis()?, axis()?);
        let mut buttons = 0;
        for name in parts.next().unwrap_or("-").split(',') {
            if let Some((button, _)) = BUTTONS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
                buttons |= button.bit();
            }
        }
        Some(Self {
            buttons,
            left,
            right,
        })
    }

    fn merge(self, other: Self) -> Self {
        let bigger = |a: (f32, f32), b: (f32, f32)| {
            if a.0.hypot(a.1) >= b.0.hypot(b.1) {
                a
            } else {
                b
            }
        };
        Self {
            buttons: self.buttons | other.buttons,
            left: bigger(self.left, other.left),
            right: bigger(self.right, other.right),
        }
    }
}

/// What the screen is doing, for the mapping.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Context {
    pub in_game: bool,
    /// The warp menu is open: the pad drives it.
    pub warp_menu: bool,
    /// The cursor in window pixels, and the window size.
    pub cursor: (f32, f32),
    pub size: (f32, f32),
}

/// What the pad did this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Out {
    /// The cursor moves here (window pixels).
    Cursor(f32, f32),
    /// Left (`false`) or right (`true`) mouse button.
    Mouse { right: bool, pressed: bool },
    /// Mouse wheel lines (menus).
    Wheel(f32),
    /// The map scrolls by this many screen pixels.
    Pan(f32, f32),
    /// A game command (in a match).
    Command(Command),
    /// The warp menu's input.
    Menu(Button, bool),
    /// START: Escape.
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    Deploy,
    Stop,
    Tab(i8),
    Combatants,
    NextTeam,
    NewTeam,
    Base,
    CenterSelection,
    SidebarUp,
    SidebarDown,
    Sell,
    Repair,
}

const DEAD_ZONE: f32 = 0.2;
/// Cursor speed in window heights per second: slow at a small push, fast at
/// full, faster still after `RAMP` seconds held far out.
const CURSOR_SLOW: f32 = 0.45;
const CURSOR_FAST: f32 = 1.6;
const RAMP: f32 = 0.6;
/// Map scroll in window heights per second at full push.
const PAN_SPEED: f32 = 1.5;
/// Menu wheel: lines per second at full push.
const WHEEL_SPEED: f32 = 12.0;

fn shaped(stick: (f32, f32)) -> (f32, f32) {
    let len = stick.0.hypot(stick.1);
    if len < DEAD_ZONE {
        return (0.0, 0.0);
    }
    let m = ((len.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE)).powi(2);
    (stick.0 / len * m, stick.1 / len * m)
}

/// Turns pad frames into [`Out`]s; owns no game state.
#[derive(Debug, Default)]
pub(crate) struct Mapper {
    prev: u32,
    held_far: f32,
    /// Sub-pixel cursor position the mapper drives (window pixels).
    cursor: Option<(f32, f32)>,
    wheel: f32,
}

impl Mapper {
    pub(crate) fn step(&mut self, frame: Frame, dt: f32, ctx: Context) -> Vec<Out> {
        let mut out = Vec::new();
        let pressed = frame.buttons & !self.prev;
        let released = self.prev & !frame.buttons;
        self.prev = frame.buttons;
        let edge = |b: Button| (pressed & b.bit() != 0, released & b.bit() != 0);

        if ctx.warp_menu {
            for (button, _) in BUTTONS {
                let (down, up) = edge(button);
                if down || up {
                    out.push(Out::Menu(button, down));
                }
            }
            self.cursor = None;
            return out;
        }

        // Left stick: the cursor. A real mouse may have moved it since.
        if self
            .cursor
            .is_some_and(|c| (c.0 - ctx.cursor.0).abs() >= 1.5 || (c.1 - ctx.cursor.1).abs() >= 1.5)
        {
            self.cursor = None;
        }
        let (sx, sy) = shaped(frame.left);
        let far = frame.left.0.hypot(frame.left.1) > 0.9;
        self.held_far = if far { self.held_far + dt } else { 0.0 };
        if sx != 0.0 || sy != 0.0 {
            let ramp = (self.held_far / RAMP).min(1.0);
            let speed = ctx.size.1 * (CURSOR_SLOW + (CURSOR_FAST - CURSOR_SLOW) * ramp);
            let (cx, cy) = self.cursor.unwrap_or(ctx.cursor);
            let x = (cx + sx * speed * dt).clamp(0.0, ctx.size.0 - 1.0);
            let y = (cy + sy * speed * dt).clamp(0.0, ctx.size.1 - 1.0);
            self.cursor = Some((x, y));
            out.push(Out::Cursor(x, y));
        }

        for (button, right) in [(Button::A, false), (Button::B, true)] {
            let (down, up) = edge(button);
            if down {
                out.push(Out::Mouse {
                    right,
                    pressed: true,
                });
            }
            if up {
                out.push(Out::Mouse {
                    right,
                    pressed: false,
                });
            }
        }
        if edge(Button::Start).0 {
            out.push(Out::Escape);
        }

        let (rx, ry) = shaped(frame.right);
        if !ctx.in_game {
            // The D-pad steps one menu button (42 of the shell's 600 rows).
            let step = ctx.size.1 * 42.0 / 600.0;
            let mut nudge = (0.0, 0.0);
            for (button, d) in [
                (Button::Up, (0.0, -step)),
                (Button::Down, (0.0, step)),
                (Button::Left, (-step, 0.0)),
                (Button::Right, (step, 0.0)),
            ] {
                if edge(button).0 {
                    nudge = (nudge.0 + d.0, nudge.1 + d.1);
                }
            }
            if nudge != (0.0, 0.0) {
                let (cx, cy) = self.cursor.unwrap_or(ctx.cursor);
                let x = (cx + nudge.0).clamp(0.0, ctx.size.0 - 1.0);
                let y = (cy + nudge.1).clamp(0.0, ctx.size.1 - 1.0);
                self.cursor = Some((x, y));
                out.push(Out::Cursor(x, y));
            }
            self.wheel += -ry * WHEEL_SPEED * dt;
            let lines = self.wheel.trunc();
            if lines != 0.0 {
                self.wheel -= lines;
                out.push(Out::Wheel(lines));
            }
            return out;
        }
        self.wheel = 0.0;
        if rx != 0.0 || ry != 0.0 {
            let speed = ctx.size.1 * PAN_SPEED * dt;
            out.push(Out::Pan(rx * speed, ry * speed));
        }
        for (button, command) in [
            (Button::X, Command::Deploy),
            (Button::Y, Command::Stop),
            (Button::LB, Command::Tab(-1)),
            (Button::RB, Command::Tab(1)),
            (Button::LT, Command::Combatants),
            (Button::RT, Command::NextTeam),
            (Button::View, Command::NewTeam),
            (Button::Up, Command::Base),
            (Button::Down, Command::CenterSelection),
            (Button::Left, Command::SidebarUp),
            (Button::Right, Command::SidebarDown),
            (Button::L3, Command::Sell),
            (Button::R3, Command::Repair),
        ] {
            if edge(button).0 {
                out.push(Out::Command(command));
            }
        }
        out
    }
}

thread_local! {
    /// Splitscreen: this process reads only this controller (by connection
    /// order); `None` reads them all.
    static PAD_INDEX: std::cell::Cell<Option<usize>> = std::cell::Cell::new(
        super::split::child_seat().map(|(k, _)| k as usize),
    );
}

fn pad_index() -> Option<usize> {
    PAD_INDEX.with(std::cell::Cell::get)
}

/// The pads: gilrs for real ones, the script for a virtual one.
pub(crate) struct Pads {
    gilrs: Option<gilrs::Gilrs>,
    /// Virtual pads: `VERA_PAD_SCRIPT`, `VERA_PAD_SCRIPT2` .. `4`.
    script: Vec<(std::io::BufReader<std::fs::File>, Frame)>,
    /// Each pad's state this poll: (device id, name, frame); the warp menu
    /// reads them one by one (a cursor per controller).
    pub(crate) each: Vec<(String, String, Frame)>,
    pub(crate) mapper: Mapper,
    last: Option<Instant>,
    /// The pad was the last input used: the warp menu shows pad glyphs.
    pub(crate) active: bool,
}

impl Pads {
    pub(crate) fn new() -> Self {
        let gilrs = match gilrs::Gilrs::new() {
            Ok(g) => Some(g),
            Err(gilrs::Error::NotImplemented(g)) => Some(g),
            Err(err) => {
                log::warn!("Controllers unavailable: {err}");
                None
            }
        };
        if let Some(g) = &gilrs {
            for (_, pad) in g.gamepads() {
                log::info!("Controller: {}", pad.name());
            }
        }
        let script: Vec<_> = [
            "VERA_PAD_SCRIPT",
            "VERA_PAD_SCRIPT2",
            "VERA_PAD_SCRIPT3",
            "VERA_PAD_SCRIPT4",
        ]
        .iter()
        .filter_map(|var| {
            std::env::var_os(var).and_then(|path| {
                let file = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&path)
                    .ok()?;
                let mut reader = std::io::BufReader::new(file);
                // Only lines written from now on count.
                reader.seek(std::io::SeekFrom::End(0)).ok()?;
                log::info!("Virtual pad: {}", std::path::Path::new(&path).display());
                Some((reader, Frame::default()))
            })
        })
        .collect();
        Self {
            gilrs,
            script,
            each: Vec::new(),
            mapper: Mapper::default(),
            last: None,
            active: false,
        }
    }

    /// Whether any pad is there to poll.
    pub(crate) fn present(&self) -> bool {
        !self.script.is_empty()
            || self
                .gilrs
                .as_ref()
                .is_some_and(|g| g.gamepads().next().is_some())
    }

    /// This frame's merged pad state and the seconds since the last poll.
    pub(crate) fn poll(&mut self) -> (Frame, f32) {
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.0, |l| now.duration_since(l).as_secs_f32().min(0.1));
        self.last = Some(now);
        let mut frame = Frame::default();
        self.each.clear();
        if let Some(g) = &mut self.gilrs {
            while let Some(event) = g.next_event() {
                match event.event {
                    gilrs::EventType::Connected => {
                        log::info!("Controller connected: {}", g.gamepad(event.id).name());
                    }
                    gilrs::EventType::Disconnected => log::info!("Controller disconnected"),
                    gilrs::EventType::ButtonPressed(..) => self.active = true,
                    _ => {}
                }
            }
            let mut pads: Vec<_> = g.gamepads().collect();
            pads.sort_by_key(|(id, _)| usize::from(*id));
            let only = pad_index();
            let mut seen: Vec<String> = Vec::new();
            for (n, (_, pad)) in pads.iter().enumerate() {
                if only.is_none_or(|i| i == n) {
                    let f = read_gilrs(pad);
                    frame = frame.merge(f);
                    let guid: String = pad.uuid().iter().map(|b| format!("{b:02x}")).collect();
                    let instance = seen.iter().filter(|g| **g == guid).count();
                    seen.push(guid.clone());
                    self.each
                        .push((format!("pad:{guid}#{instance}"), pad.name().to_owned(), f));
                }
            }
        }
        for (k, (reader, state)) in self.script.iter_mut().enumerate() {
            // One line per frame, so a press and its release written between
            // two frames still make an edge each.
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                if line.ends_with('\n') {
                    if let Some(f) = Frame::parse(&line) {
                        *state = f;
                        self.active = true;
                    }
                } else {
                    // A half-written line: read it again next time.
                    let _ = reader.seek_relative(-(line.len() as i64));
                }
            }
            frame = frame.merge(*state);
            self.each.push((
                format!("pad:virtual{}#0", k + 1),
                format!("Virtual pad {}", k + 1),
                *state,
            ));
        }
        if frame.buttons != 0 || shaped(frame.left) != (0.0, 0.0) {
            self.active = true;
        }
        (frame, dt)
    }
}

fn read_gilrs(pad: &gilrs::Gamepad<'_>) -> Frame {
    use gilrs::{Axis, Button as G};
    let mut buttons = 0;
    for (g, b) in [
        (G::South, Button::A),
        (G::East, Button::B),
        (G::West, Button::X),
        (G::North, Button::Y),
        (G::LeftTrigger, Button::LB),
        (G::RightTrigger, Button::RB),
        (G::Select, Button::View),
        (G::Start, Button::Start),
        (G::LeftThumb, Button::L3),
        (G::RightThumb, Button::R3),
        (G::DPadUp, Button::Up),
        (G::DPadDown, Button::Down),
        (G::DPadLeft, Button::Left),
        (G::DPadRight, Button::Right),
    ] {
        if pad.is_pressed(g) {
            buttons |= b.bit();
        }
    }
    // Triggers are analog on most pads: past half way is a press.
    for (g, b) in [
        (G::LeftTrigger2, Button::LT),
        (G::RightTrigger2, Button::RT),
    ] {
        if pad.button_data(g).is_some_and(|d| d.value() > 0.5) {
            buttons |= b.bit();
        }
    }
    Frame {
        buttons,
        left: (pad.value(Axis::LeftStickX), -pad.value(Axis::LeftStickY)),
        right: (pad.value(Axis::RightStickX), -pad.value(Axis::RightStickY)),
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    fn ctx(in_game: bool) -> Context {
        Context {
            in_game,
            warp_menu: false,
            cursor: (100.0, 100.0),
            size: (1000.0, 800.0),
        }
    }

    #[test]
    fn a_is_the_left_button_and_the_stick_moves_the_cursor() {
        let mut m = Mapper::default();
        let a = Frame::parse("1 0 0 0 a\n").unwrap();
        let out = m.step(a, 0.1, ctx(true));
        let Out::Cursor(x, y) = out[0] else {
            panic!("{out:?}")
        };
        assert!(x > 100.0 && x < 1000.0 && y == 100.0);
        assert_eq!(
            out[1],
            Out::Mouse {
                right: false,
                pressed: true
            }
        );
        // Held: no second press; released: the button comes up.
        assert!(!m.step(a, 0.1, ctx(true)).contains(&Out::Mouse {
            right: false,
            pressed: true
        }));
        let up = m.step(Frame::default(), 0.1, ctx(true));
        assert_eq!(
            up,
            vec![Out::Mouse {
                right: false,
                pressed: false
            }]
        );
    }

    #[test]
    fn small_pushes_are_dead_and_menus_get_the_buttons() {
        let mut m = Mapper::default();
        assert!(
            m.step(Frame::parse("0.1 0.1 0 0 -\n").unwrap(), 0.1, ctx(true))
                .is_empty()
        );
        let mut menu = ctx(true);
        menu.warp_menu = true;
        let out = m.step(Frame::parse("1 0 0 0 y\n").unwrap(), 0.1, menu);
        assert_eq!(out, vec![Out::Menu(Button::Y, true)]);
        // Commands only in a match; menus scroll with the right stick.
        let out = m.step(Frame::parse("0 0 0 1 x\n").unwrap(), 0.5, ctx(false));
        assert!(
            matches!(out.as_slice(), [Out::Wheel(l)] if *l < 0.0),
            "{out:?}"
        );
    }
}

impl crate::app::App {
    /// Reads the pads and plays what they did through the window's own input
    /// paths. The wake time while a pad is there (pads are polled, not
    /// woken on).
    pub(crate) fn poll_gamepad(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
    ) -> Option<Instant> {
        use winit::application::ApplicationHandler;
        use winit::event::WindowEvent as E;
        use winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase};

        let state = self.state.as_mut()?;
        if state.persistence.pending_load.is_some()
            || super::standby_hidden()
            || super::split::waiting()
        {
            return None;
        }
        let pads = self.pads.get_or_insert_with(Pads::new);
        if !pads.present() {
            // The last controller pulled out still counts (the warp menu notices).
            super::pad_frames(state, &[], false);
            return None;
        }
        let (frame, dt) = pads.poll();
        let was_active = pads.active;
        // The battlefield takes the pad; a menu over it is a menu.
        let in_game = *state.frontend.chrome.screen() == crate::ui::game_screen::GameScreen::InGame
            && !state.match_state.menus.is_open();
        // Frame pixels, like the cursor; a frame drawn larger than the
        // window (a small splitscreen tile) is not the window's size.
        let frame_size = (
            state.renderer.gpu.config().width,
            state.renderer.gpu.config().height,
        );
        let window_size = state.renderer.gpu.window_size();
        let ctx = Context {
            in_game,
            warp_menu: super::menu_open(),
            cursor: state
                .match_state
                .input
                .window_cursor_position(state.renderer.tactical_zoom(state.frontend.chrome.screen())),
            size: (frame_size.0.max(1) as f32, frame_size.1.max(1) as f32),
        };
        // Window events carry window pixels.
        let to_window = (
            window_size.0 as f64 / frame_size.0.max(1) as f64,
            window_size.1 as f64 / frame_size.1.max(1) as f64,
        );
        // The warp menu (and "Who plays?") take every controller one by one;
        // the mapper still runs so its edges stay in step, its output unused.
        let menu_had = super::menu_takes_pads();
        let each = pads.each.clone();
        super::pad_frames(state, &each, menu_had);
        let out = pads.mapper.step(frame, dt, ctx);
        let wake = Some(Instant::now() + std::time::Duration::from_millis(15));
        if menu_had || super::menu_takes_pads() {
            return wake;
        }
        if out.is_empty() {
            return wake;
        }
        if was_active {
            super::set_pad_hints(true);
        }
        // The pad's cursor is the game's, wherever the OS pointer is.
        if out.iter().any(|o| matches!(o, Out::Cursor(..))) {
            state.platform.pointer.enter_client();
        }
        let id = state.platform.window.id();
        let device_id = DeviceId::dummy();
        for o in out {
            match o {
                Out::Cursor(x, y) => self.window_event(
                    event_loop,
                    id,
                    E::CursorMoved {
                        device_id,
                        position: winit::dpi::PhysicalPosition::new(
                            x as f64 * to_window.0,
                            y as f64 * to_window.1,
                        ),
                    },
                ),
                Out::Mouse { right, pressed } => self.window_event(
                    event_loop,
                    id,
                    E::MouseInput {
                        device_id,
                        state: if pressed {
                            ElementState::Pressed
                        } else {
                            ElementState::Released
                        },
                        button: if right {
                            MouseButton::Right
                        } else {
                            MouseButton::Left
                        },
                    },
                ),
                Out::Wheel(lines) => self.window_event(
                    event_loop,
                    id,
                    E::MouseWheel {
                        device_id,
                        delta: MouseScrollDelta::LineDelta(0.0, lines),
                        phase: TouchPhase::Moved,
                    },
                ),
                Out::Pan(dx, dy) => {
                    let Some(state) = self.state.as_mut() else {
                        break;
                    };
                    let input = &mut state.match_state.input;
                    let zoom = input.zoom_level().max(0.01);
                    let (x, y) = (input.camera_x(), input.camera_y());
                    crate::app::input::camera::set_camera_position(
                        input,
                        (x + dx / zoom, y + dy / zoom),
                    );
                }
                Out::Command(command) => {
                    let Some(state) = self.state.as_mut() else {
                        break;
                    };
                    run_command(state, command);
                }
                Out::Menu(button, pressed) => {
                    let Some(state) = self.state.as_mut() else {
                        break;
                    };
                    super::pad_menu(state, button, pressed);
                }
                Out::Escape => {
                    let Some(state) = self.state.as_mut() else {
                        break;
                    };
                    pad_escape(state);
                }
            }
        }
        if let Some(state) = self.state.as_mut() {
            state.platform.redraw_gate.note_input();
            state.platform.window.request_redraw();
        }
        wake
    }
}

/// START without warp mode: the game's own Escape (close a dialog, open the
/// options menu), and resume from the options menu.
fn pad_escape(state: &mut crate::app::state::AppState) {
    if super::pad_escape(state) {
        return;
    }
    if *state.frontend.chrome.screen() != crate::ui::game_screen::GameScreen::InGame {
        return;
    }
    // The options menu has no cancel of its own (B5): START resumes, as the
    // warp mode's Escape does.
    if state.match_state.menus.in_game_menu()
        == crate::ui::pause_menu::InGameMenuState::Menu
    {
        crate::app::menus_driver::resume_from_app(state);
    } else if crate::app::App::in_game_menu_owns_escape(&state.match_state.menus) {
        let rules_source = crate::app::warpzone::rules_source(state);
        crate::app::App::route_in_game_menu_escape(
            &mut state.platform,
            &state.config,
            &mut state.renderer,
            &state.diag,
            &mut state.shell_art,
            &mut state.frontend,
            &mut state.dialogs,
            &state.shell_layout,
            &mut state.maps,
            &mut state.match_state,
            rules_source,
            &state.shell_rules,
            &mut state.process_assets,
            &mut state.strings,
            &mut state.audio,
            &state.persistence,
            &mut state.settings,
        );
    } else {
        crate::app::in_game_dispatch::hotkeys::open_pause_menu_from_app(state);
    }
}

fn run_command(state: &mut crate::app::state::AppState, command: Command) {
    use crate::app::input::hotkeys::{HotkeyCommand as H, HotkeyResolution};
    if state.match_state.menus.is_open() || state.match_state.paused() {
        return;
    }
    let hotkey = match command {
        Command::Deploy => H::DeployObject,
        Command::Stop => H::StopObject,
        Command::Combatants => H::CombatantSelect,
        Command::Base => H::CenterBase,
        Command::CenterSelection => H::CenterView,
        Command::SidebarUp => H::SidebarUp,
        Command::SidebarDown => H::SidebarDown,
        Command::Sell => H::ToggleSell,
        Command::Repair => H::ToggleRepair,
        Command::Tab(step) => {
            let sidebar = state.match_state.match_presentation.sidebar();
            let current = sidebar.active_tab() as i32;
            let Some(index) = (1..=4)
                .map(|n| (current + step as i32 * n).rem_euclid(4))
                .find(|&i| sidebar.projection().model.selectable_tab(i).is_some())
            else {
                return;
            };
            [H::StructureTab, H::DefenseTab, H::InfantryTab, H::UnitTab][index as usize]
        }
        Command::NextTeam | Command::NewTeam => {
            let Some(rt) = state.match_state.sim_runtime.runtime() else {
                return;
            };
            let groups = rt.simulation.projected_control_groups();
            // Teams 1..9, 0 in key order; group index = the key's digit.
            let order = [1usize, 2, 3, 4, 5, 6, 7, 8, 9, 0];
            if command == Command::NewTeam {
                let Some(&slot) = order.iter().find(|&&i| groups[i].is_empty()) else {
                    return;
                };
                H::TeamCreate(slot)
            } else {
                let last = state
                    .match_state
                    .input
                    .last_control_group_press()
                    .map(|(slot, _)| slot);
                let at = last
                    .and_then(|s| order.iter().position(|&i| i == s))
                    .unwrap_or(order.len() - 1);
                let Some(slot) = (1..=order.len())
                    .map(|n| order[(at + n) % order.len()])
                    .find(|&i| !groups[i].is_empty())
                else {
                    return;
                };
                H::TeamSelect(slot)
            }
        }
    };
    crate::app::in_game_dispatch::hotkeys::handle_hotkey_pressed(
        &mut state.platform,
        &state.config,
        &mut state.renderer,
        &mut state.diag,
        &mut state.shell_art,
        &mut state.frontend,
        &mut state.dialogs,
        &state.shell_layout,
        &mut state.maps,
        &mut state.match_state,
        &state.shell_rules,
        &state.process_assets,
        &mut state.strings,
        &mut state.audio,
        &mut state.persistence,
        &mut state.settings,
        HotkeyResolution::Command(hotkey),
        winit::keyboard::KeyCode::F24,
    );
}
