//! *(VERA, Warpzone fork)* The match options of the setup screen,
//! changed while the match runs.
//!
//! gamemd fixes the skirmish/LAN options when the match starts (the setup
//! dialog writes them into Session before Create_Houses). VERA's warp menu
//! changes them later through one ordered event,
//! [`crate::sim::command::Command::SetMatchRule`], that every peer executes
//! at the same frame. Each option below is one the simulation reads where it
//! decides (`GameOptions`' runtime-checked block), so the new value counts
//! from the next decision on:
//!
//! - Short Game: House defeat (`house_defeat`).
//! - MCV Repacks: Construction Yard undeploy and selling (`world_orders`,
//!   `production_sell`, `world_spawn`).
//! - Crates: the crate timer and random crates (`crates::runtime`); crates
//!   already lying on the map stay.
//! - Super Weapons: CanBuild of the super-weapon buildings and the Supers'
//!   hold (`update_owned_supers`); switched on, the Houses' standing
//!   buildings grant theirs at once (House50B1D0's grant pass).
//! - Build Off Ally: placement next to allied buildings.
//! - Multi-Engineer: an Engineer damages instead of capturing.
//!
//! The setup's other choices are not options of a running world: the start
//! units, money and the AI players are made once at the start (the warp
//! menu's Houses page hands Houses over instead), the map has its own
//! restart (`warpzone::map_change`), and the game speed has gamemd's own
//! in-match event (`Command::LiveGameSpeed`).

use serde::{Deserialize, Serialize};

use crate::rules::ruleset::RuleSet;
use crate::sim::command::{CommandRecord, CommandRecordError};

/// VERA record for [`crate::sim::command::Command::SetMatchRule`]: rule, value.
/// *(Warpzone fork)* The fork's records sit at 0x70..0x74, clear of
/// upstream's VERA records (0x30..0x37 and counting) and Ares' 0x60.
pub const VERA_MATCH_RULE_OPCODE: u8 = 0x70;
pub const VERA_MATCH_RULE_PAYLOAD_LEN: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatchRule {
    ShortGame,
    McvRepacks,
    /// None, fewer, normal, twice, four times as many (Jan, 2026-11-12).
    Crates,
    /// None, one of each, unlimited.
    SuperWeapons,
    /// No, next to allied Construction Yards, next to any allied building.
    BuildOffAlly,
    MultiEngineer,
    /// Range, rate-of-fire, HP and self-healing crates.
    ExtraUpgrades,
    /// A random upgrade for every promotion past elite.
    PromotionUpgrades,
    /// Upgrade levels per crate type: an index into `UPGRADE_LEVELS`.
    UpgradeLevels,
    /// A player's units fire only at what they see (`WarpRules::fire_in_sight`).
    FireInSight,
}

impl MatchRule {
    pub const ALL: [Self; 10] = [
        Self::ShortGame,
        Self::McvRepacks,
        Self::Crates,
        Self::SuperWeapons,
        Self::BuildOffAlly,
        Self::MultiEngineer,
        Self::ExtraUpgrades,
        Self::PromotionUpgrades,
        Self::UpgradeLevels,
        Self::FireInSight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ShortGame => "Short game",
            Self::McvRepacks => "MCV repacks",
            Self::Crates => "Crates",
            Self::SuperWeapons => "Super weapons",
            Self::BuildOffAlly => "Build off ally",
            Self::MultiEngineer => "Multi-engineer",
            Self::ExtraUpgrades => "Extra crate upgrades",
            Self::PromotionUpgrades => "Upgrades for promotions",
            Self::FireInSight => "Fire only in sight",
            Self::UpgradeLevels => "Upgrade levels per type",
        }
    }

    /// The value names, value 0 first.
    pub fn choices(self) -> Vec<String> {
        match self {
            Self::Crates => [
                "None",
                "Fewer",
                "Normal",
                "Twice as many",
                "Four times as many",
            ]
            .map(str::to_owned)
            .to_vec(),
            Self::SuperWeapons => ["None", "One of each", "Unlimited"]
                .map(str::to_owned)
                .to_vec(),
            Self::BuildOffAlly => ["No", "Construction Yards", "Any building"]
                .map(str::to_owned)
                .to_vec(),
            Self::UpgradeLevels => crate::sim::game_options::UPGRADE_LEVELS
                .iter()
                .map(|n| match n {
                    0 => "1".to_owned(),
                    n => n.to_string(),
                })
                .collect(),
            Self::PromotionUpgrades => crate::sim::game_options::PROMOTION_UPGRADE_FACTORS
                .iter()
                .map(|n| match n {
                    0 => "Off".to_owned(),
                    n => {
                        let text = format!("{}.{:02}", n / 100, n % 100);
                        format!("{}x", text.trim_end_matches('0').trim_end_matches('.'))
                    }
                })
                .collect(),
            _ => ["Off", "On"].map(str::to_owned).to_vec(),
        }
    }

    /// The default (gamemd's) value of a new setup.
    pub fn default_value(self) -> u8 {
        match self {
            Self::ShortGame | Self::McvRepacks => 1,
            Self::Crates => 2,
            Self::SuperWeapons => 2,
            Self::UpgradeLevels => 0,
            _ => 0,
        }
    }

    fn code(self) -> u8 {
        Self::ALL.iter().position(|r| *r == self).expect("listed") as u8
    }

    fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }

    /// The option's value in `options` (an index into [`Self::choices`]).
    pub fn get(self, options: &crate::sim::game_options::GameOptions) -> u8 {
        let w = &options.warp;
        match self {
            Self::ShortGame => u8::from(options.short_game),
            Self::McvRepacks => u8::from(options.mcv_redeploy),
            Self::Crates => {
                if options.crates {
                    1 + w.crate_amount.min(3)
                } else {
                    0
                }
            }
            Self::SuperWeapons => match (options.super_weapons, w.super_weapon_one) {
                (false, _) => 0,
                (true, true) => 1,
                (true, false) => 2,
            },
            Self::BuildOffAlly => match (options.build_off_ally, w.ally_yards_only) {
                (false, _) => 0,
                (true, true) => 1,
                (true, false) => 2,
            },
            Self::MultiEngineer => u8::from(options.multi_engineer),
            Self::ExtraUpgrades => u8::from(options.extra_upgrade_crates),
            Self::PromotionUpgrades => crate::sim::game_options::PROMOTION_UPGRADE_FACTORS
                .iter()
                .position(|n| {
                    *n == crate::sim::game_options::admitted_promotion_upgrades(
                        options.promotion_upgrades.into(),
                    )
                })
                .unwrap_or(0) as u8,
            Self::UpgradeLevels => crate::sim::game_options::UPGRADE_LEVELS
                .iter()
                .rposition(|n| *n <= options.upgrade_crate_limit)
                .unwrap_or(0) as u8,
            Self::FireInSight => u8::from(w.fire_in_sight),
        }
    }

    pub fn set(self, options: &mut crate::sim::game_options::GameOptions, value: u8) {
        let on = value != 0;
        let max = self.choices().len().saturating_sub(1) as u8;
        let value = value.min(max);
        match self {
            Self::ShortGame => options.short_game = on,
            Self::McvRepacks => options.mcv_redeploy = on,
            Self::Crates => {
                options.crates = on;
                if on {
                    options.warp.crate_amount = value - 1;
                }
            }
            Self::SuperWeapons => {
                options.super_weapons = on;
                options.warp.super_weapon_one = value == 1;
            }
            Self::BuildOffAlly => {
                options.build_off_ally = on;
                options.warp.ally_yards_only = value == 1;
            }
            Self::MultiEngineer => options.multi_engineer = on,
            Self::ExtraUpgrades => options.extra_upgrade_crates = on,
            Self::PromotionUpgrades => {
                options.promotion_upgrades =
                    crate::sim::game_options::PROMOTION_UPGRADE_FACTORS[usize::from(value)]
            }
            Self::UpgradeLevels => {
                options.upgrade_crate_limit =
                    crate::sim::game_options::UPGRADE_LEVELS[usize::from(value)]
            }
            Self::FireInSight => options.warp.fire_in_sight = on,
        }
    }

    /// The `[Warpzone]` launch-file key of the rule.
    pub fn key(self) -> &'static str {
        match self {
            Self::ShortGame => "ShortGame",
            Self::McvRepacks => "MCVRedeploy",
            Self::Crates => "Crates",
            Self::SuperWeapons => "Superweapons",
            Self::BuildOffAlly => "BuildOffAlly",
            Self::MultiEngineer => "MultiEngineer",
            Self::ExtraUpgrades => "ExtraUpgrades",
            Self::PromotionUpgrades => "PromotionUpgrades",
            Self::UpgradeLevels => "UpgradeLevels",
            Self::FireInSight => "FireInSight",
        }
    }

    /// A launch-file value: a choice name (any case), "On"/"Off"/"Yes"/"No",
    /// or a number of upgrade levels.
    pub fn parse_value(self, text: &str) -> Option<u8> {
        let text = text.trim();
        let choices = self.choices();
        if let Some(i) = choices.iter().position(|c| c.eq_ignore_ascii_case(text)) {
            return Some(i as u8);
        }
        // On: the plain "on" (normal crates, unlimited super weapons, any
        // building), not the last choice.
        let on = match self {
            Self::Crates | Self::SuperWeapons | Self::BuildOffAlly => 2,
            // On: 2x, the factor Promotion Upgrades always had before.
            Self::PromotionUpgrades => 4,
            _ => 1,
        };
        match text.to_ascii_lowercase().as_str() {
            "on" | "yes" | "true" => Some(on),
            "off" | "no" | "false" => Some(0),
            _ => None,
        }
    }
}

/// The record's fields; `house_id` is the issuing sender, as in every record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchRuleRecord {
    pub house_id: i8,
    pub frame: i32,
    pub rule: MatchRule,
    pub value: u8,
}

impl MatchRuleRecord {
    pub fn encode(self) -> Result<CommandRecord, CommandRecordError> {
        CommandRecord::encode(
            VERA_MATCH_RULE_OPCODE,
            i32::from(self.house_id),
            self.frame,
            &[self.rule.code(), self.value],
        )
    }

    pub fn decode(record: &CommandRecord) -> Option<Self> {
        if record.opcode() != VERA_MATCH_RULE_OPCODE {
            return None;
        }
        let payload = record.payload();
        Some(Self {
            house_id: record.house_id(),
            frame: record.frame_stamp(),
            rule: MatchRule::from_code(payload[0])?,
            value: payload[1],
        })
    }
}


#[cfg(all(test, tests_sim_world))]
mod tests {
    use super::*;

    #[test]
    fn a_rule_record_round_trips() {
        for rule in MatchRule::ALL {
            for value in 0..rule.choices().len() as u8 {
                let record = MatchRuleRecord {
                    house_id: 2,
                    frame: 77,
                    rule,
                    value,
                }
                .encode()
                .unwrap();
                let back = MatchRuleRecord::decode(&record).unwrap();
                assert_eq!((back.rule, back.value, back.house_id), (rule, value, 2));
            }
        }
    }

    #[test]
    fn an_attack_move_buildings_record_round_trips() {
        for on in [false, true] {
            let record = AttackMoveBuildingsRecord {
                house_id: 3,
                frame: 41,
                on,
            }
            .encode()
            .unwrap();
            assert_eq!(
                crate::sim::command::event_body_len(record.opcode()),
                Some(VERA_ATTACK_MOVE_BUILDINGS_PAYLOAD_LEN)
            );
            let back = AttackMoveBuildingsRecord::decode(&record).unwrap();
            assert_eq!((back.on, back.house_id, back.frame), (on, 3, 41));
        }
    }
}

/// VERA record for [`crate::sim::command::Command::SetAttackMoveBuildings`]:
/// the sender's attack-move mode, 1 for every enemy building in reach.
pub const VERA_ATTACK_MOVE_BUILDINGS_OPCODE: u8 = 0x74;
pub const VERA_ATTACK_MOVE_BUILDINGS_PAYLOAD_LEN: u8 = 1;

pub struct AttackMoveBuildingsRecord {
    pub house_id: i8,
    pub frame: i32,
    pub on: bool,
}

impl AttackMoveBuildingsRecord {
    pub fn encode(self) -> Result<CommandRecord, CommandRecordError> {
        CommandRecord::encode(
            VERA_ATTACK_MOVE_BUILDINGS_OPCODE,
            i32::from(self.house_id),
            self.frame,
            &[u8::from(self.on)],
        )
    }

    pub fn decode(record: &CommandRecord) -> Option<Self> {
        if record.opcode() != VERA_ATTACK_MOVE_BUILDINGS_OPCODE {
            return None;
        }
        let on = match record.payload().first()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Self {
            house_id: record.house_id(),
            frame: record.frame_stamp(),
            on,
        })
    }
}

/// VERA record for [`crate::sim::command::Command::MatchFile`]: action, id
/// (u64), text (NUL-padded).
pub const VERA_MATCH_FILE_OPCODE: u8 = 0x71;
const MATCH_FILE_TEXT_LEN: usize = 48;
pub const VERA_MATCH_FILE_PAYLOAD_LEN: u8 = 1 + 8 + MATCH_FILE_TEXT_LEN as u8;

/// What every peer does with the match between two frames, at the same
/// frame: the app owns the files, the simulation only orders the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatchFileAction {
    /// Save the match; the text is the save's description.
    Save,
    /// Restore the save `id` names (every peer holds its own copy of it).
    Load,
    /// Carry the Houses over to the map the text names (`warpzone::map_change`).
    ChangeMap,
}

/// A request the app takes after the frame that executed it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MatchFileRequest {
    pub action: MatchFileAction,
    pub id: u64,
    pub text: String,
    /// The frame that executed it.
    pub frame: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchFileRecord {
    pub house_id: i8,
    pub frame: i32,
    pub action: MatchFileAction,
    pub id: u64,
    pub text: String,
}

/// `text` cut to the record's room on a character boundary.
pub fn match_file_text(text: &str) -> String {
    let mut end = text.len().min(MATCH_FILE_TEXT_LEN);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

impl MatchFileRecord {
    pub fn encode(&self) -> Result<CommandRecord, CommandRecordError> {
        let mut payload = [0u8; VERA_MATCH_FILE_PAYLOAD_LEN as usize];
        payload[0] = match self.action {
            MatchFileAction::Save => 0,
            MatchFileAction::Load => 1,
            MatchFileAction::ChangeMap => 2,
        };
        payload[1..9].copy_from_slice(&self.id.to_le_bytes());
        let text = match_file_text(&self.text);
        payload[9..9 + text.len()].copy_from_slice(text.as_bytes());
        CommandRecord::encode(
            VERA_MATCH_FILE_OPCODE,
            i32::from(self.house_id),
            self.frame,
            &payload,
        )
    }

    pub fn decode(record: &CommandRecord) -> Option<Self> {
        if record.opcode() != VERA_MATCH_FILE_OPCODE {
            return None;
        }
        let p = record.payload();
        let action = match p[0] {
            0 => MatchFileAction::Save,
            1 => MatchFileAction::Load,
            2 => MatchFileAction::ChangeMap,
            _ => return None,
        };
        let text = &p[9..9 + MATCH_FILE_TEXT_LEN];
        let end = text.iter().position(|b| *b == 0).unwrap_or(text.len());
        Some(Self {
            house_id: record.house_id(),
            frame: record.frame_stamp(),
            action,
            id: u64::from_le_bytes(p[1..9].try_into().ok()?),
            text: String::from_utf8_lossy(&text[..end]).into_owned(),
        })
    }
}


#[cfg(all(test, tests_sim_world))]
mod file_tests {
    use super::*;

    #[test]
    fn a_file_record_round_trips_and_cuts_long_text() {
        let long = "Ä".repeat(40);
        let record = MatchFileRecord {
            house_id: 1,
            frame: 9,
            action: MatchFileAction::Load,
            id: 0x0123_4567_89AB_CDEF,
            text: long.clone(),
        };
        let back = MatchFileRecord::decode(&record.encode().unwrap()).unwrap();
        assert_eq!(back.action, MatchFileAction::Load);
        assert_eq!(back.id, 0x0123_4567_89AB_CDEF);
        assert_eq!(back.text, match_file_text(&long));
        assert_eq!(back.text.chars().count(), 24);
    }
}
