//! *(Warpzone fork)* VERA's setup rules on the Skirmish page
//! (2026-11-14: every new option belongs in the game's own menus; the warp
//! menu is only a shortcut). Crates, Super Weapons and Build Off Ally cycle through their
//! levels (`MatchRule::choices`) and show the level beside their label; the
//! rules the page had no control for (multi-engineer, the crate upgrades,
//! the CnCNet map-code options) are rows below them, a click steps a row's
//! value. The values are the warp settings' (`Settings::warp`,
//! `multi_engineer`, `map_code`), which the warp menu's Change mode page
//! edits too, so both places show and start the same setup.

use crate::sim::match_rules::MatchRule;
use crate::ui::shell::geom::RectPx;
use crate::ui::skirmish_shell::{SkirmishCheckboxId, SkirmishShellLayout, SkirmishShellState};

/// One row below the checkboxes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Row {
    Rule(MatchRule),
    /// An index into `map_code::OPTIONS`.
    Code(usize),
}

/// The rows, left column then right column.
fn rows() -> Vec<Row> {
    let mut out = vec![
        Row::Rule(MatchRule::MultiEngineer),
        Row::Rule(MatchRule::UpgradeLevels),
        Row::Rule(MatchRule::ExtraUpgrades),
        Row::Rule(MatchRule::PromotionUpgrades),
    ];
    out.extend((0..super::map_code::OPTIONS.len()).map(Row::Code));
    out
}

/// The rows and where they are: under Super Weapons on the left, under
/// Build Off Ally on the right, at the checkboxes' pitch, and below VERA's
/// Quick Team Setup and Bulk Seat Actions lists, which sit on the options'
/// next line.
/// [`row_rects`] with each row as its index into [`rows`], for the hooks.
pub(crate) fn row_rects_indexed(layout: &SkirmishShellLayout) -> Vec<(usize, RectPx)> {
    row_rects(layout)
        .into_iter()
        .enumerate()
        .map(|(index, (_, rect))| (index, rect))
        .collect()
}

/// [`row_label`] of the row at `index` ([`row_rects_indexed`]).
pub(crate) fn row_label_indexed(shell: &SkirmishShellState, index: usize) -> String {
    rows()
        .get(index)
        .map_or_else(String::new, |row| row_label(shell, *row))
}

pub(crate) fn row_rects(layout: &SkirmishShellLayout) -> Vec<(Row, RectPx)> {
    let [first, second, _, left, right] = checkbox_rects(layout).map(|(_, rect)| rect);
    if [first, second, left, right].iter().any(|rect| rect.w <= 0) {
        return Vec::new();
    }
    let pitch = (second.y - first.y).max(1);
    let menus_bottom = [
        crate::ui::skirmish_shell::TEAM_MENU,
        crate::ui::skirmish_shell::SEAT_MENU,
    ]
    .into_iter()
    .map(|menu| layout.static_rect(menu))
    .filter(|rect| rect.w > 0)
    .map(|rect| rect.y + rect.h)
    .max();
    // The first row's top, below the lists when they are there.
    let below = |column: RectPx| {
        let top = column.y + pitch;
        menus_bottom.map_or(top, |bottom| top.max(bottom + pitch / 4))
    };
    let all = rows();
    let half = all.len().div_ceil(2);
    let width = (right.x - left.x - pitch / 2).max(pitch * 4);
    all.into_iter()
        .enumerate()
        .map(|(i, row)| {
            let (column, n) = if i < half {
                (left, i)
            } else {
                (right, i - half)
            };
            let y = below(column) + pitch * n as i32;
            (row, RectPx::new(column.x, y, width, left.h))
        })
        .collect()
}

/// The page's five option boxes and their rects, in resource order (the
/// layout's `[0x102]` table).
fn checkbox_rects(layout: &SkirmishShellLayout) -> [(SkirmishCheckboxId, RectPx); 5] {
    [
        (SkirmishCheckboxId::ShortGame0x54e, 0x54e),
        (SkirmishCheckboxId::McvRepacks0x693, 0x693),
        (SkirmishCheckboxId::CratesAppear0x696, 0x696),
        (SkirmishCheckboxId::SuperWeapons0x69a, 0x69a),
        (SkirmishCheckboxId::BuildOffAlly0x69d, 0x69d),
    ]
    .map(|(id, control)| (id, layout.static_rect(control)))
}

/// The setup's options as the page shows them: its own checkboxes and the
/// warp settings' rules.
fn options(shell: &SkirmishShellState) -> crate::sim::game_options::GameOptions {
    let settings = super::setup_settings();
    crate::sim::game_options::GameOptions {
        crates: shell.crates(),
        super_weapons: shell.super_weapons(),
        build_off_ally: shell.build_off_ally(),
        multi_engineer: settings.multi_engineer,
        warp: settings.warp,
        ..Default::default()
    }
}

fn checkbox_rule(id: SkirmishCheckboxId) -> Option<MatchRule> {
    match id {
        SkirmishCheckboxId::CratesAppear0x696 => Some(MatchRule::Crates),
        SkirmishCheckboxId::SuperWeapons0x69a => Some(MatchRule::SuperWeapons),
        SkirmishCheckboxId::BuildOffAlly0x69d => Some(MatchRule::BuildOffAlly),
        _ => None,
    }
}

/// The level a checkbox's label shows after it, when not the stock one.
pub(crate) fn checkbox_suffix(shell: &SkirmishShellState, id: SkirmishCheckboxId) -> String {
    let Some(rule) = checkbox_rule(id) else {
        return String::new();
    };
    let value = rule.get(&options(shell));
    if value == 0 || value == rule.default_value() {
        return String::new();
    }
    rule.choices()
        .get(usize::from(value))
        // Short enough for the label's width.
        .map(|name| match name.as_str() {
            "Twice as many" => " (x2)".to_owned(),
            "Four times as many" => " (x4)".to_owned(),
            name => format!(" ({name})"),
        })
        .unwrap_or_default()
}

/// A row's text: its name and value.
pub(crate) fn row_label(shell: &SkirmishShellState, row: Row) -> String {
    match row {
        Row::Rule(rule) => {
            let value = rule.get(&options(shell));
            let name = rule
                .choices()
                .get(usize::from(value))
                .cloned()
                .unwrap_or_default();
            format!("{}: {name}", rule.label())
        }
        Row::Code(i) => {
            let option = &super::map_code::OPTIONS[i];
            let files = super::setup_settings().map_code;
            format!(
                "{}: {}",
                option.label,
                super::map_code::choice(option, &files)
            )
        }
    }
}

/// A click at (x, y): a level checkbox or a row steps on. `true` when it
/// was one of them.
pub(crate) fn click(
    shell: &mut SkirmishShellState,
    layout: &SkirmishShellLayout,
    x: i32,
    y: i32,
) -> bool {
    for (id, rect) in checkbox_rects(layout) {
        let Some(rule) = checkbox_rule(id) else {
            continue;
        };
        if !rect.contains(x, y) {
            continue;
        }
        let mut o = options(shell);
        let n = rule.choices().len() as u8;
        let next = (rule.get(&o) + 1) % n.max(1);
        rule.set(&mut o, next);
        shell.set_crates(o.crates);
        shell.set_super_weapons(o.super_weapons);
        shell.set_build_off_ally(o.build_off_ally);
        super::update_setup_settings(|s| s.warp = o.warp);
        return true;
    }
    for (row, rect) in row_rects(layout) {
        if !rect.contains(x, y) {
            continue;
        }
        match row {
            Row::Rule(rule) => {
                let mut o = options(shell);
                let n = rule.choices().len() as u8;
                let next = (rule.get(&o) + 1) % n.max(1);
                rule.set(&mut o, next);
                super::update_setup_settings(|s| {
                    s.warp = o.warp;
                    s.multi_engineer = o.multi_engineer;
                });
            }
            Row::Code(i) => {
                let option = &super::map_code::OPTIONS[i];
                super::update_setup_settings(|s| {
                    let current = super::map_code::choice(option, &s.map_code);
                    let at = option
                        .choices
                        .iter()
                        .position(|(name, _)| *name == current)
                        .unwrap_or(0);
                    let next = option.choices[(at + 1) % option.choices.len()].0;
                    super::map_code::set_choice(option, &mut s.map_code, next);
                });
            }
        }
        return true;
    }
    false
}

/// The launch of a Skirmish page start takes the rules.
pub(crate) fn apply(options: &mut crate::skirmish_launch::SkirmishLaunchOptions) {
    let settings = super::setup_settings();
    options.warp_rules = settings.warp;
    options.multi_engineer = settings.multi_engineer;
    options.map_code = settings.map_code;
}
