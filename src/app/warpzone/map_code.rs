//! *(VERA, Warpzone fork)* The CnCNet client's map-code game
//! options. The client (`Resources/GameLobbyBase.ini`, `CustomIniPath=` and
//! `DataWriteMode=MapCode` controls) merges INI files from
//! `INI/Game Options/` over the map before the spawn reads it, later keys
//! replacing earlier ones. VERA does the same on the loaded map INI
//! ([`crate::app::loading`]), so the options work from VERA's own menus too:
//! [`OPTIONS`] lists them for the menus, the custom AIs come with their AI
//! rows ([`crate::skirmish_launch::AiDifficulty::map_code`]).

/// One CnCNet option: its launch-file key (`[Warpzone]`, also the launcher
/// lobby's setting), its menu name, and its choices: the first loads
/// nothing, the others the INI under `INI/Game Options/`.
pub struct MapCodeOption {
    pub key: &'static str,
    pub label: &'static str,
    pub choices: &'static [(&'static str, Option<&'static str>)],
}

/// The client's map-code checkboxes and dropdowns VERA had no option for
/// (`Resources/GameLobbyBase.ini`: chkAutoRepair, chkNoDogEngiEat,
/// chkBalancePatch, chkIngameAllying's INI half, cmbSuperWeaponsModifier,
/// cmbCratesModifier). Its "All" super weapons INI only makes them
/// undisableable, so VERA's own Super Weapons switch stays the "All".
/// The crates modifier is VERA's own Crates choice (`sim::match_rules`).
pub const OPTIONS: &[MapCodeOption] = &[
    MapCodeOption {
        key: "AutoRepair",
        label: "Auto repair",
        choices: &[("Off", None), ("On", Some("Auto Repair.ini"))],
    },
    MapCodeOption {
        key: "EngiDogImmune",
        label: "Engineers dog immune",
        choices: &[("Off", None), ("On", Some("No Dog Engi Eat.ini"))],
    },
    MapCodeOption {
        key: "Rebalance",
        label: "YR Rebalance",
        choices: &[("Off", None), ("On", Some("Yuri Rebalance Patch.ini"))],
    },
    MapCodeOption {
        key: "IngameAllying",
        label: "Ingame allying",
        choices: &[("Off", None), ("On", Some("Allies Allowed.ini"))],
    },
    MapCodeOption {
        key: "SuperWeaponSet",
        label: "Super weapon set",
        choices: &[
            ("All", None),
            ("Strategic", Some("SuperWeapons/Offensive.ini")),
            ("Tactical", Some("SuperWeapons/Defensive.ini")),
            ("None", Some("SuperWeapons/Disabled.ini")),
        ],
    },
];

/// The option's current choice among `files` (its first choice if none).
pub fn choice(option: &MapCodeOption, files: &[String]) -> &'static str {
    option
        .choices
        .iter()
        .find(|(_, file)| file.is_some_and(|f| files.iter().any(|x| x == f)))
        .or(option.choices.first())
        .map_or("", |(name, _)| name)
}

/// `files` with the option set to `name` (an unknown name: its first choice).
pub fn set_choice(option: &MapCodeOption, files: &mut Vec<String>, name: &str) {
    files.retain(|f| !option.choices.iter().any(|(_, c)| *c == Some(f.as_str())));
    if let Some((_, Some(file))) = option
        .choices
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
    {
        files.push((*file).to_owned());
    }
}

/// The map code a `[Warpzone]` launch file names: its `MapCode=` list
/// (`|`-separated) and each option key, in [`OPTIONS`] order.
pub fn from_launch(wz: &crate::rules::ini_parser::IniSection) -> Vec<String> {
    let mut files: Vec<String> = wz
        .read_string("MapCode", "", 1024)
        .split('|')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect();
    for option in OPTIONS {
        let value = wz.read_string(option.key, "", 64);
        if !value.is_empty() {
            set_choice(option, &mut files, value.trim());
        }
    }
    files
}

pub use crate::map::map_code::{available, merged, patches};

#[cfg(all(test, tests_app_services))]
mod tests {
    use super::*;
    use crate::rules::ini_parser::IniFile;

    #[test]
    fn later_keys_replace_and_new_sections_join() {
        let map = IniFile::from_str("[General]\nTeamDelays=1,2,3\nKeep=1\n[Basic]\nName=X\n");
        let ai = IniFile::from_str("[General]\nTeamDelays=500,1000,1500\n[IQ]\nRepairSell=0\n");
        let out = merged(&map, &[ai]);
        let general = out.section("General").unwrap();
        assert_eq!(general.get_for_test("TeamDelays"), Some("500,1000,1500"));
        assert_eq!(general.get_for_test("Keep"), Some("1"));
        assert_eq!(
            out.section("IQ").unwrap().get_for_test("RepairSell"),
            Some("0")
        );
        assert_eq!(
            out.section("Basic").unwrap().get_for_test("Name"),
            Some("X")
        );
    }
}
