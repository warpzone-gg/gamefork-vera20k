//! *(VERA, Warpzone fork)* The CnCNet client's map-code INIs
//! (`INI/Game Options/`), merged over a loaded map as the client merges them
//! into spawnmap.ini: later keys replace earlier ones. The menus' list is
//! `app::warpzone::map_code`.

use std::path::Path;

use anyhow::{Context, Result};

use crate::rules::ini_parser::IniFile;

/// The directory the client keeps them in.
pub fn directory(ra2_dir: &Path) -> std::path::PathBuf {
    ra2_dir.join("INI").join("Game Options")
}

/// Whether this install has the option's INI (a CnCNet client install).
pub fn available(ra2_dir: &Path, file: &str) -> bool {
    crate::util::file_system::is_file(&directory(ra2_dir).join(file))
}

/// The INIs of `files`, read in order.
pub fn patches(ra2_dir: &Path, files: &[String]) -> Result<Vec<IniFile>> {
    files
        .iter()
        .map(|file| {
            anyhow::ensure!(
                !file.contains("..") && !Path::new(file).is_absolute(),
                "map code {file} must stay under INI/Game Options"
            );
            let path = directory(ra2_dir).join(file);
            let bytes = crate::util::file_system::read(&path)
                .with_context(|| format!("map code {} not found", path.display()))?;
            Ok(IniFile::from_bytes(&bytes)?)
        })
        .collect()
}

/// The map INI with every patch merged over it, later keys replacing earlier.
pub fn merged(map: &IniFile, patches: &[IniFile]) -> IniFile {
    let mut ini = map.clone();
    for patch in patches {
        ini.merge(patch);
    }
    ini
}

/// The custom AI files' tags in a match that mixes AI kinds
/// ([`crate::skirmish_launch::SkirmishLaunchSession::mixed_ai_profiles`]).
pub const STOCK_TAG: &str = "STOCK";

/// The personality an AI House of `tag` plays (`[AIPersonalities]` entry the
/// patch of [`session_patches`] adds).
pub fn profile_personality(tag: &str) -> String {
    format!("VeraAI_{tag}")
}

/// One custom AI file with its scripting suffixed `~<tag>`, and the body of
/// its personality section (its difficulty rows, `TriggerTagOnly=yes` for
/// `IgnoreGlobalAITriggers=yes`), which leave the file. Residual: script
/// actions that name a team or script by list index (17, 18) keep the index.
pub fn tag_ai_profile(ini: &IniFile, tag: &str) -> (IniFile, String) {
    const REGISTRIES: [&str; 3] = ["TaskForces", "ScriptTypes", "TeamTypes"];
    let tagged = |id: &str| format!("{}~{tag}", id.trim());
    let entries = |name: &str| -> Vec<(String, String)> {
        ini.section(name)
            .map(|s| {
                s.raw_entries()
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut scripted = std::collections::BTreeSet::new();
    for registry in REGISTRIES {
        for (_, id) in entries(registry) {
            scripted.insert(id.trim().to_ascii_uppercase());
        }
    }
    let mut text = String::new();
    let mut body = String::new();
    if ini
        .section("Basic")
        .is_some_and(|basic| basic.read_bool("IgnoreGlobalAITriggers", false))
    {
        body.push_str("TriggerTagOnly=yes\n");
    }
    for name in ini.section_names() {
        let upper = name.to_ascii_uppercase();
        let header = if scripted.contains(&upper) {
            tagged(name)
        } else {
            name.to_owned()
        };
        text.push_str(&format!("[{header}]\n"));
        for (key, value) in entries(name) {
            let line = match name {
                "Basic" if key.eq_ignore_ascii_case("IgnoreGlobalAITriggers") => None,
                "General"
                    if crate::rules::personality::PERSONAL_ROWS
                        .iter()
                        .any(|r| key.eq_ignore_ascii_case(r)) =>
                {
                    body.push_str(&format!("{key}={value}\n"));
                    None
                }
                n if REGISTRIES.contains(&n) => Some((format!("{key}~{tag}"), tagged(&value))),
                "AITriggerTypes" => {
                    let mut tokens: Vec<String> = value.split(',').map(str::to_owned).collect();
                    for at in [1, 14] {
                        if let Some(t) = tokens.get_mut(at)
                            && !t.trim().eq_ignore_ascii_case("<none>")
                            && !t.trim().is_empty()
                        {
                            *t = tagged(t);
                        }
                    }
                    Some((tagged(&key), tokens.join(",")))
                }
                "AITriggerTypesEnable" => Some((tagged(&key), value)),
                _ if scripted.contains(&upper)
                    && (key.eq_ignore_ascii_case("TaskForce")
                        || key.eq_ignore_ascii_case("Script")) =>
                {
                    Some((key, tagged(&value)))
                }
                _ => Some((key, value)),
            };
            if let Some((key, value)) = line {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
    }
    (IniFile::from_str(&text), body)
}

#[cfg(all(test, tests_map))]
mod tests {
    use super::*;

    /// A custom AI file in a mixed match: its scripting is suffixed, team
    /// references follow, and its personality draws only its own triggers.
    #[test]
    fn a_mixed_match_keeps_each_ai_files_triggers_to_its_houses() {
        let file = IniFile::from_str(
            "[Basic]\nIgnoreGlobalAITriggers=yes\n\
             [General]\nTeamDelays=1,2,3\nMultiplayerAICM=9,9,9\nStray=2.5\n\
             [TaskForces]\n0=TF1\n[TF1]\n0=1,E1\n\
             [ScriptTypes]\n0=SC1\n[SC1]\n0=0,1\n\
             [TeamTypes]\n0=TT1\n[TT1]\nTaskForce=TF1\nScript=SC1\n\
             [AITriggerTypes]\nTR1=Rush,TT1,<all>,1,0,<none>,0,50,0,50,1,0,1,0,<none>,1,1,1\n\
             [AITriggerTypesEnable]\nTR1=yes\n",
        );
        let (tagged, body) = tag_ai_profile(&file, "EXT");
        assert_eq!(
            tagged.section("TeamTypes").unwrap().get_for_test("0~EXT"),
            Some("TT1~EXT")
        );
        let team = tagged.section("TT1~EXT").unwrap();
        assert_eq!(team.get_for_test("TaskForce"), Some("TF1~EXT"));
        assert_eq!(team.get_for_test("Script"), Some("SC1~EXT"));
        assert!(
            tagged
                .section("AITriggerTypes")
                .unwrap()
                .get_for_test("TR1~EXT")
                .unwrap()
                .starts_with("Rush,TT1~EXT,<all>")
        );
        assert!(
            tagged
                .section("AITriggerTypesEnable")
                .unwrap()
                .is_present("TR1~EXT")
        );
        // The difficulty rows and the global-trigger switch go to the
        // personality; the rest of [General] stays shared.
        assert!(!tagged.section("General").unwrap().is_present("TeamDelays"));
        assert_eq!(
            tagged.section("General").unwrap().get_for_test("Stray"),
            Some("2.5")
        );
        assert!(
            tagged
                .section("Basic")
                .is_none_or(|basic| !basic.is_present("IgnoreGlobalAITriggers"))
        );

        let rules = IniFile::from_str(&format!(
            "[AIPersonalities]\n0=Own\n1=Stock\n[Own]\nTriggerTag=EXT\n{body}\n\
             [Stock]\nTriggerTag={STOCK_TAG}\n"
        ));
        let catalog = crate::rules::personality::parse_personalities(
            &rules,
            &["Own".to_owned(), "Stock".to_owned()],
        );
        let own = catalog.get(0).unwrap();
        let stock = catalog.get(1).unwrap();
        assert!(!own.denies("TR1~EXT"));
        assert!(own.denies("TR1~NM"));
        assert!(own.denies("0CA2F7C0-G"), "IgnoreGlobalAITriggers=yes");
        assert!(stock.denies("TR1~EXT"));
        assert!(!stock.denies("0CA2F7C0-G"));
        assert_eq!(own.general.row("TeamDelays"), Some(&vec![1, 2, 3]));
        assert_eq!(own.general.row("MultiplayerAICM"), Some(&vec![9, 9, 9]));
    }
}
