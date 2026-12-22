//! *(VERA, Warpzone fork)* The plain types of VERA's house control
//! and bot registry that the command vocabulary (`sim::command`) names; their
//! behaviour is in `sim::house_control` and `sim::bot`, above this crate.

use serde::{Deserialize, Serialize};

/// Index into the bot registry (`sim::bot::BOTS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotKind(pub u8);

/// The computer's difficulty (gamemd HouseClass +0x1C, hardest first).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    Default,
)]
pub enum HouseDifficulty {
    Hard = 0,
    #[default]
    Normal = 1,
    Easy = 2,
}

impl HouseDifficulty {
    /// Convert a native HouseClass difficulty value without accepting drifted
    /// or out-of-range values.
    pub const fn from_native(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Hard),
            1 => Some(Self::Normal),
            2 => Some(Self::Easy),
            _ => None,
        }
    }

    /// Exact index into native hardest-first difficulty-control tables.
    pub const fn table_index(self) -> usize {
        self as usize
    }
}

/// Who controls a House (`sim::house_control`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HouseControl {
    /// Human: the match's players (with a sender, that one).
    Players,
    /// Human, but no sender commands it.
    Nobody,
    /// The stock computer at this difficulty.
    StockAi(HouseDifficulty),
    /// A Rust bot.
    Bot(BotKind),
    /// The House leaves the match.
    Remove,
}

impl HouseControl {
    /// The record's (kind, argument) bytes.
    pub fn encode(self) -> (u8, u8) {
        match self {
            Self::Players => (0, 0),
            Self::Nobody => (1, 0),
            Self::StockAi(difficulty) => (2, difficulty as u8),
            Self::Bot(kind) => (3, kind.0),
            Self::Remove => (4, 0),
        }
    }
}

pub const VERA_HOUSE_CONTROL_OPCODE: u8 = 0x72;
pub const VERA_HOUSE_CONTROL_PAYLOAD_LEN: u8 = 4;
pub const VERA_ADD_HOUSE_OPCODE: u8 = 0x73;
pub const VERA_ADD_HOUSE_PAYLOAD_LEN: u8 = 6;
