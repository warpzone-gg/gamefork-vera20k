//! *(VERA, Warpzone fork)* The Android surface size, chosen by what
//! the device's GPU holds.
//!
//! The activity starts the game's surface at the screen's own size
//! (`VeraActivity.renderShortSide`). The battlefield draws on every refresh
//! while anything on it moves; when more than 3% of its frames come over a
//! refresh and a half after the one before, the GPU cannot keep up, and the
//! activity steps the surface's short side down (`lowerRenderSize`: 900,
//! 720, 600, 540, 480), keeping the choice for later starts of the same
//! version. On the 5T a zoomed-out two-finger pan made 73 of 240 frames late
//! at 2160x1080 and up to 11 at 900. (The wait for a free screen image says
//! nothing: at 480 most frames wait ~7 ms for the refresh, none comes late.)
//! A phone whose GPU keeps up keeps its full resolution. Nothing happens
//! where no hook is installed (the desktop) or a test fixed the size.

use std::sync::Mutex;

use crate::util::time::{Duration, Instant};

/// Battlefield frame intervals judged at once, about four seconds of play.
const WINDOW: u32 = 240;
/// Late intervals in a window, in percent, that step the size down.
const LATE_PERCENT: u32 = 3;
/// Longer than a 60 Hz frame and a half: a refresh was missed.
const LATE: Duration = Duration::from_millis(24);
/// An interval this long is a stand, a pause or a hitch, not drawing.
const GAP: Duration = Duration::from_millis(100);
/// Presents ignored after a step, while the new surface settles.
const SETTLE: u32 = 120;

struct Governor {
    last: Option<Instant>,
    intervals: u32,
    late: u32,
    settle: u32,
}

static GOVERNOR: Mutex<Governor> = Mutex::new(Governor {
    last: None,
    intervals: 0,
    late: 0,
    settle: 0,
});

/// One battlefield present at `at`; `game_frame_ms` is the match's frame
/// length (a slow game speed draws a still battlefield once a frame).
pub(crate) fn record_present(at: Instant, game_frame_ms: Option<f32>) {
    if !crate::util::display_insets::can_lower_render_size() {
        return;
    }
    let mut governor = GOVERNOR.lock().unwrap_or_else(|error| error.into_inner());
    let Some(last) = governor.last.replace(at) else {
        return;
    };
    if governor.settle > 0 {
        governor.settle -= 1;
        return;
    }
    let frame = Duration::from_secs_f32(game_frame_ms.unwrap_or(0.0).max(0.0) / 1e3);
    let interval = at.saturating_duration_since(last);
    if interval >= GAP.max(frame * 3) {
        return;
    }
    governor.intervals += 1;
    if interval > LATE.max(frame * 3 / 2) {
        governor.late += 1;
    }
    if governor.intervals < WINDOW {
        return;
    }
    let late = std::mem::take(&mut governor.late);
    governor.intervals = 0;
    log::info!("Render size: {late} of {WINDOW} battlefield frames came late");
    if late * 100 > WINDOW * LATE_PERCENT && crate::util::display_insets::lower_render_size() {
        log::info!("Render size: one step smaller");
        governor.settle = SETTLE;
    }
}

/// Leaving the battlefield (a menu, a load) starts the next interval afresh.
pub(crate) fn reset() {
    GOVERNOR.lock().unwrap_or_else(|error| error.into_inner()).last = None;
}
