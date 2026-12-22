//! *(VERA, Warpzone fork)* The warp menu in the look of the game's
//! own menus (Jan, 2026-11-19: "It's supposed to look like the game's
//! menus"; warp-menu.md rule 5: background, frames, font and colours from
//! the game's main menu). Read once from the player's game files:
//!
//! * GAME.FNT, the shell's font, through the same outline the text engine
//!   draws (`BitFont::outline`);
//! * MNBTTN.SHP in MAINBTTN.PAL, the owner-draw button of the shell's
//!   dialogs (frame 0 up, 1 pressed, 2 highlighted, as
//!   `ui::shell::button::owner_button_frame`);
//! * MNSCRNL.SHP in SHELL.PAL, the red map behind the shell's pages.
//!
//! Without game files (or any piece of them) the menu keeps its flat
//! colours; nothing here stops the game.

use std::sync::OnceLock;

use tiny_skia::{IntSize, Pixmap};

use crate::assets::asset_manager::AssetManager;
use crate::assets::fnt_file::FntFile;
use crate::assets::pal_file::Palette;
use crate::assets::shp_file::ShpFile;

pub(crate) struct Skin {
    /// GAME.FNT as TrueType, as designed.
    pub font: Option<&'static [u8]>,
    /// MNBTTN frames 0 (up), 1 (pressed), 2 (highlighted).
    pub button: Vec<Pixmap>,
    /// MNSCRNL: the shell page's background.
    pub page: Option<Pixmap>,
}

static SKIN: OnceLock<Skin> = OnceLock::new();

/// The look, once it was read (`None` before the game files are there).
pub(crate) fn get() -> Option<&'static Skin> {
    SKIN.get()
}

/// Reads the look from the game files the first time they are there.
pub(crate) fn load(assets: Option<&AssetManager>) {
    if SKIN.get().is_some() {
        return;
    }
    let Some(assets) = assets else { return };
    let font = assets.get_ref("GAME.FNT").and_then(|b| FntFile::from_bytes(b).ok()).and_then(|fnt| {
        let (outline, _, _) = crate::render::bit_font::BitFont::outline(&fnt);
        let bytes = outline.faces.into_iter().next()?.1;
        // Once per process (the OnceLock), for swash's borrowed font data.
        Some(&*Box::leak(bytes.into_boxed_slice()))
    });
    let palette = |name: &str| assets.get_ref(name).and_then(|b| Palette::from_bytes(b).ok());
    let frames = |name: &str, pal: &Option<Palette>, frames: &[usize]| -> Vec<Pixmap> {
        let (Some(bytes), Some(pal)) = (assets.get_ref(name), pal.as_ref()) else { return Vec::new() };
        let Ok(shp) = ShpFile::from_bytes(bytes) else { return Vec::new() };
        frames.iter().filter_map(|&f| shp_pixmap(&shp, f, pal)).collect()
    };
    let mut button = frames("MNBTTN.SHP", &palette("MAINBTTN.PAL"), &[0, 1, 2]);
    if button.len() != 3 {
        button.clear();
    }
    let page = frames("MNSCRNL.SHP", &palette("SHELL.PAL"), &[0]).pop();
    log::info!(
        "Warpzone: warp menu in the game's look: font {}, buttons {}, background {}",
        font.is_some(),
        !button.is_empty(),
        page.is_some()
    );
    let _ = SKIN.set(Skin { font, button, page });
}

/// One SHP frame on its full canvas, premultiplied for tiny-skia.
fn shp_pixmap(shp: &ShpFile, frame: usize, pal: &Palette) -> Option<Pixmap> {
    let f = shp.frames.get(frame)?;
    let rgba = shp.frame_to_rgba(frame, pal).ok()?;
    let (cw, ch) = (shp.width as usize, shp.height as usize);
    let (fw, fh, fx, fy) = (f.frame_width as usize, f.frame_height as usize, f.frame_x as usize, f.frame_y as usize);
    let mut data = vec![0u8; cw * ch * 4];
    for row in 0..fh {
        for col in 0..fw {
            let (x, y) = (fx + col, fy + row);
            let s = (row * fw + col) * 4;
            if x >= cw || y >= ch || s + 3 >= rgba.len() {
                continue;
            }
            let a = rgba[s + 3] as u32;
            let d = (y * cw + x) * 4;
            for k in 0..3 {
                data[d + k] = (rgba[s + k] as u32 * a / 255) as u8;
            }
            data[d + 3] = a as u8;
        }
    }
    Pixmap::from_vec(data, IntSize::from_wh(cw as u32, ch as u32)?)
}
