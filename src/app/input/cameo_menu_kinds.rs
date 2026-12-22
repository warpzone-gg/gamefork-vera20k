//! *(Warpzone fork)* The cameo quantity menu's choices and which a
//! production strip offers; the menu itself is `input::cameo_menu`.

use crate::app::input::build_repeat;
use crate::sim::production::ProductionCategory;

/// One choice of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameoMenuAction {
    /// Build this many more.
    Build(u32),
    /// Keep building until held or cancelled (`build_repeat`).
    Endless,
    /// Hold the running build and end an endless one.
    Hold,
    /// Cancel every build of the type and end an endless one.
    Cancel,
}

/// The menu's rows, top to bottom.
pub const ACTIONS: [CameoMenuAction; 6] = [
    CameoMenuAction::Build(1),
    CameoMenuAction::Build(5),
    CameoMenuAction::Build(10),
    CameoMenuAction::Endless,
    CameoMenuAction::Hold,
    CameoMenuAction::Cancel,
];

/// Whether the menu offers `action` for a type of `category`: a structure
/// strip builds one at a time, so more than one and endless are the mobile
/// strips' (ships too, which Ctrl + left click does not repeat).
pub fn offers(category: ProductionCategory, action: CameoMenuAction) -> bool {
    let mobile = build_repeat::repeats(category) || category == ProductionCategory::Ship;
    match action {
        CameoMenuAction::Build(n) if n > 1 => mobile,
        CameoMenuAction::Endless => mobile,
        _ => true,
    }
}

