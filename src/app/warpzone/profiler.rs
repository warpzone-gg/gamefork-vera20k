//! *(Warpzone fork)* In-game profiler: the warp menu's [D] shows,
//! once a second, where the last second's simulation time went: the frame's
//! phases (the sim's opt-in ledger, `sim::frame_profile`) and each Rust bot
//! House's thinking. The stock AI is its own phases (`team_ai`, `late_ai`).
//!
//! Off, nothing is measured: the simulation reads no clock (its ledger and
//! the bots' timing both check one flag), and this module does nothing.
//! Builds without the `profiler` cargo feature have no ledger at all; the
//! menu then says so.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::app::AppState;
use crate::app::warpzone::panel_overlay::{OverlayPanel, PanelQuad, PanelText};
use crate::render::bit_font::BitFont;

#[derive(Default)]
struct Profiler {
    on: bool,
    since: Option<Instant>,
    lines: Vec<(String, [f32; 3])>,
}

thread_local! {
    static PROFILER: RefCell<Profiler> = RefCell::new(Profiler::default());
}

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const GREY: [f32; 3] = [0.7, 0.7, 0.7];
const HOT: [f32; 3] = [1.0, 0.55, 0.35];

/// Turn the profiler on or off; the notice the menu shows.
pub(super) fn toggle(state: &mut AppState) -> String {
    #[cfg(not(feature = "profiler"))]
    {
        let _ = state;
        "This build has no profiler".to_owned()
    }
    #[cfg(feature = "profiler")]
    PROFILER.with(|p| {
        let mut p = p.borrow_mut();
        p.on = !p.on;
        p.since = None;
        p.lines.clear();
        if let Some(rt) = state
            .match_state
            .sim_runtime
            .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        {
            rt.simulation.set_frame_profiling(p.on);
        }
        if p.on { "Profiler on" } else { "Profiler off" }.to_owned()
    })
}

/// Whether the profiler is on: the tick keeps the sim's ledger running for it
/// (`sim_tick`, which otherwise turns it off unless the performance panel
/// shows; 2026-11-14 that switched it off every tick and the panel stayed at
/// "measuring ..").
pub(crate) fn is_on() -> bool {
    PROFILER.with(|p| p.borrow().on)
}

/// Every frame in a match: once a second, read and restart the window.
pub(super) fn update(state: &mut AppState) {
    #[cfg(not(feature = "profiler"))]
    let _ = state;
    #[cfg(feature = "profiler")]
    PROFILER.with(|p| {
        let mut p = p.borrow_mut();
        if !p.on {
            return;
        }
        let Some(rt) = state
            .match_state
            .sim_runtime
            .write_sim(crate::app::match_runtime::sim_host::SimWrite::Command)
        else {
            return;
        };
        let sim = &mut rt.simulation;
        // A new match (or a load) starts with measurement off.
        if !sim.frame_profiling() {
            sim.set_frame_profiling(true);
            p.since = Some(Instant::now());
            return;
        }
        let now = Instant::now();
        let since = *p.since.get_or_insert(now);
        if now.duration_since(since) < Duration::from_secs(1) {
            return;
        }
        let Some(report) = sim.frame_profile().report() else {
            return;
        };
        let secs = now.duration_since(since).as_secs_f64();
        let frames = report.frames as f64;
        let mut lines = vec![(
            format!(
                "Simulation {:.1} frames/s, {:.2} ms a frame (peak {:.1}), {:.1}% of the time",
                frames / secs,
                report.mean_frame_ms,
                report.peak_frame_ms,
                report.mean_frame_ms * frames / (secs * 10.0),
            ),
            WHITE,
        )];
        let mut parts: Vec<(String, f64)> = crate::sim::frame_profile::PHASE_KEYS
            .iter()
            .zip(report.phases_ms)
            .map(|(k, ms)| ((*k).to_owned(), ms))
            .collect();
        let bots: Vec<(String, f64)> = sim
            .bot_profile()
            .iter()
            .map(|&(house, ns)| {
                let kind = sim
                    .house_bots()
                    .kind_of(house)
                    .map_or("bot", |k| crate::sim::bot::info(k).title);
                (
                    format!("{kind} bot ({})", sim.interner().resolve(house)),
                    ns as f64 / 1e6 / frames,
                )
            })
            .collect();
        // Bot time is part of late_ai: show that phase without it.
        let bot_ms: f64 = bots.iter().map(|b| b.1).sum();
        if let Some(late) = parts.iter_mut().find(|(k, _)| k == "late_ai") {
            late.1 = (late.1 - bot_ms).max(0.0);
            late.0 = "late_ai (stock AI)".to_owned();
        }
        if let Some(team) = parts.iter_mut().find(|(k, _)| k == "team_ai") {
            team.0 = "team_ai (stock AI teams)".to_owned();
        }
        parts.extend(bots);
        // The object pass's parts (UNIT_AI..=EFFECTS: "objects" needs
        // its sublayers) under one "objects" line, each indented below it.
        use crate::sim::frame_profile::phase;
        let object_keys = &crate::sim::frame_profile::PHASE_KEYS[phase::UNIT_AI..=phase::EFFECTS];
        let (mut objects, mut rest): (Vec<_>, Vec<_>) = parts
            .into_iter()
            .partition(|(k, _)| object_keys.contains(&k.as_str()));
        let objects_ms: f64 = objects.iter().map(|o| o.1).sum();
        objects.sort_by(|a, b| b.1.total_cmp(&a.1));
        rest.push(("objects".to_owned(), objects_ms));
        rest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total = report.mean_frame_ms.max(1e-9);
        let line = |name: &str, ms: f64| {
            let share = ms * 100.0 / total;
            (
                format!("{share:5.1}%  {ms:7.3} ms  {name}"),
                if share >= 20.0 { HOT } else { GREY },
            )
        };
        for (name, ms) in rest.into_iter().take(12) {
            if ms < 0.005 {
                continue;
            }
            lines.push(line(&name, ms));
            if name == "objects" {
                for (part, ms) in &objects {
                    if *ms >= 0.005 {
                        lines.push(line(&format!("    {part}"), *ms));
                    }
                }
            }
        }
        p.lines = lines;
        p.since = Some(now);
        sim.reset_frame_profile();
    })
}

/// The profiler's lines, top left, while it is on.
pub(super) fn panel(
    state: &crate::app::AppState,
    font: &BitFont,
    top: f32,
    height: f32,
) -> Option<OverlayPanel> {
    let _ = state;
    PROFILER.with(|p| {
        let p = p.borrow();
        if !p.on {
            return None;
        }
        let s = (height / 1080.0).floor().max(1.0);
        let line = font.cell_height() * s + 2.0 * s;
        let mut lines = vec![("PROFILER  (warp menu D: off)".to_owned(), WHITE)];
        if p.lines.is_empty() {
            lines.push(("measuring ..".to_owned(), GREY));
        }
        lines.extend(p.lines.iter().cloned());
        let w = lines
            .iter()
            .map(|(t, _)| font.text_width(t) as f32 * s)
            .fold(0.0, f32::max)
            + 16.0 * s;
        let (x, y) = (8.0 * s, top + 4.0 * s);
        let mut panel = OverlayPanel {
            scale: s,
            ..Default::default()
        };
        panel.quads.push(PanelQuad {
            x,
            y,
            w,
            h: line * lines.len() as f32 + 12.0 * s,
            rgba: [0.0, 0.0, 0.0, 0.7],
        });
        for (n, (text, rgb)) in lines.into_iter().enumerate() {
            panel.texts.push(PanelText {
                x: x + 8.0 * s,
                y: y + 6.0 * s + n as f32 * line,
                text,
                rgb,
            });
        }
        Some(panel)
    })
}
