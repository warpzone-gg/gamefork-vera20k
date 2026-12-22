//! The part of the screen the game must keep clear on Android: the rounded
//! corners and the display cutout that cover the tactical view's top-left.
//!
//! The battle view fills the window, so its messages start a few units from
//! the physical edge; a phone's punch-hole (120 px on the left in landscape) and
//! the corner arc would hide them. The activity measures both from the window
//! insets and reports them in screen pixels; `app::input::messages` moves the
//! message list in by that much, scaled to the render frame.
//!
//! The hooks stay uninstalled everywhere else, so [`get`] is zero and the
//! desktop and browser keep their native layout.

use std::sync::OnceLock;

/// How far the screen's top-left corner hides the game, in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
}

/// What the Android crate reports for this module.
pub struct Hooks {
    /// The cutout and corner radius at the window's top-left, in screen pixels.
    pub insets: fn() -> Insets,
    /// *(VERA, Warpzone fork)* Window pixels per screen pixel: the
    /// Android activity draws into a smaller surface the compositor scales up
    /// ([`render_scale`]).
    pub render_scale: fn() -> f64,
    /// *(VERA, Warpzone fork)* Asks the activity for a smaller
    /// surface ([`lower_render_size`]); false when it has none.
    pub lower_render_size: fn() -> bool,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Install the activity hook. The Android crate calls this once, before the
/// event loop.
pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

/// [`get`]'s insets in the render frame's own units: the frame is the window
/// scaled by the zoom, so screen pixels scale by frame / window.
pub fn frame_offset(render: (u32, u32), window: (u32, u32)) -> (i32, i32) {
    let insets = get();
    let sx = if window.0 > 0 {
        f64::from(render.0) / f64::from(window.0)
    } else {
        1.0
    };
    let sy = if window.1 > 0 {
        f64::from(render.1) / f64::from(window.1)
    } else {
        1.0
    };
    (
        (f64::from(insets.left) * sx).round() as i32,
        (f64::from(insets.top) * sy).round() as i32,
    )
}

/// *(VERA, Warpzone fork)* Window pixels per screen pixel, 1 when
/// no hook is installed. Android may draw the game into a surface smaller than
/// the screen and let the compositor scale it up, where the GPU cannot hold
/// 60 fps at the screen's size (`app::warpzone::render_size`): on a OnePlus
/// 5T a two-finger pan and pinch ran at 42 fps at the full 2160x1080 and
/// holds 60 fps at 960x480. The screen's density (`scale_factor`) is in screen
/// pixels, so whatever reads it per window pixel multiplies by this.
pub fn render_scale() -> f64 {
    HOOKS
        .get()
        .map(|hooks| (hooks.render_scale)())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

/// *(VERA, Warpzone fork)* Whether [`lower_render_size`] can ask
/// anybody (the Android activity's hooks are installed).
pub fn can_lower_render_size() -> bool {
    HOOKS.get().is_some()
}

/// *(VERA, Warpzone fork)* One step smaller surface
/// (`app::warpzone::render_size`); false where there is none or no hook.
pub fn lower_render_size() -> bool {
    HOOKS
        .get()
        .is_some_and(|hooks| (hooks.lower_render_size)())
}

/// The screen's top-left insets, zero when no hook is installed.
pub fn get() -> Insets {
    HOOKS
        .get()
        .map(|hooks| (hooks.insets)())
        .unwrap_or_default()
}
