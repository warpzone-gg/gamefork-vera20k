//! *(VERA, Warpzone fork)* The warp menu's `View` as libwarpzone
//! hands it over (`wz_warpui_view_json`: the kit's `warp_ui::menu::View`,
//! serialised). Only what VERA draws; every field defaults, so a newer
//! library with more fields still parses.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct View {
    pub open: bool,
    pub tabs: Vec<TabView>,
    pub tab: String,
    pub path: Vec<String>,
    pub rows: Vec<RowView>,
    pub show_focus: bool,
    pub hints: Vec<(String, String)>,
    pub footer: Vec<FooterView>,
    pub dialog: Option<DialogView>,
    pub list: Option<ListView>,
    pub keyboard: Option<KeyboardView>,
    pub cards: Option<CardsView>,
    pub remap: Option<RemapView>,
    pub toast: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct TabView {
    pub tab: String,
    pub title: String,
    pub summary: String,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RowView {
    pub key: String,
    pub cells: Vec<CellView>,
    pub submenu: bool,
    pub heading: String,
    pub help: String,
    pub group: Option<usize>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CellView {
    /// `add_player`, `chain`, `value`, `submenu`, `cover`, ...
    pub kind: String,
    /// The chain cell (`{"input":0}`, `"no_input"`, `{"figure":3}`, ...).
    pub cell: serde_json::Value,
    pub option: String,
    pub id: String,
    pub save: String,
    pub game: String,
    pub label: String,
    pub detail: String,
    pub enabled: bool,
    pub focused: bool,
    pub dashed: bool,
}

impl CellView {
    /// The chain cell's kind: `input`, `no_input`, `player`, `steer`,
    /// `who_plays`, `figure`, `give`, `empty`.
    pub fn chain(&self) -> (&str, Option<u64>) {
        match &self.cell {
            serde_json::Value::String(s) => (s.as_str(), None),
            serde_json::Value::Object(m) => m
                .iter()
                .next()
                .map_or(("", None), |(k, v)| (k.as_str(), v.as_u64())),
            _ => ("", None),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct FooterView {
    pub action: String,
    pub label: String,
    pub glyph: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct DialogView {
    pub title: String,
    pub text: String,
    pub table: Vec<[String; 3]>,
    pub choices: Vec<Choice>,
    pub selected: usize,
    pub cancel: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Choice {
    pub label: String,
    pub detail: String,
    pub current: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub action: serde_json::Value,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct ListView {
    pub title: String,
    /// (label, taken, current)
    pub items: Vec<(String, bool, bool)>,
    pub selected: usize,
    pub cancel: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct KeyboardView {
    pub text: String,
    /// `{"char":"q"}`, `"shift"`, `"space"`, `"backspace"`, `"done"`.
    pub rows: Vec<Vec<serde_json::Value>>,
    pub cursor: (usize, usize),
    pub upper: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CardRowView {
    pub row: serde_json::Value,
    pub label: String,
    pub value: String,
    pub depth: u8,
    pub open: Option<bool>,
    pub own: bool,
}

impl CardRowView {
    /// `header`, `control`, `option`, `sub`, `rule`, `when_idle`, `add_seat`, `remove_seat`.
    pub fn kind(&self) -> &str {
        match &self.row {
            serde_json::Value::String(s) => s.as_str(),
            serde_json::Value::Object(m) => m.keys().next().map_or("", String::as_str),
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CursorView {
    pub controller: String,
    pub label: String,
    pub number: usize,
    pub player: u32,
    pub seat: u32,
    pub row: usize,
    /// `waiting`, `editing`, `done`.
    pub state: String,
    pub list: Option<ListView>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CardView {
    pub seat: u32,
    pub title: String,
    pub controller: String,
    pub rows: Vec<CardRowView>,
    pub remote: String,
    pub done: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CardsView {
    pub cards: Vec<CardView>,
    pub cursors: Vec<CursorView>,
    pub back: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RemapView {
    pub input: String,
    pub phase: serde_json::Value,
    pub glyph: String,
    pub left_ms: u32,
    pub changes: std::collections::BTreeMap<String, String>,
    pub note: String,
}
