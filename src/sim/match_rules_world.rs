//! *(VERA, Warpzone fork)* The simulation's side of the match
//! rules and match files (`sim::match_rules`, which sits below this crate).

use crate::rules::ruleset::RuleSet;
use crate::sim::match_rules::*;
use crate::sim::world::Simulation;

impl Simulation {
    /// Execute [`crate::sim::command::Command::SetMatchRule`]. False when the
    /// option already has that value.
    pub(crate) fn apply_match_rule(
        &mut self,
        rule: MatchRule,
        value: u8,
        rules: &RuleSet,
        effects: &mut crate::sim::world::FrameEffects<'_>,
    ) -> bool {
        if rule.get(self.session.game_options()) == value {
            return false;
        }
        let was_on = rule.get(self.session.game_options()) != 0;
        rule.set(self.session.game_options_mut(), value);
        let value = rule.get(self.session.game_options());
        log::info!(
            "Match rule: {} {}",
            rule.label(),
            rule.choices()
                .get(usize::from(value))
                .map_or("?", String::as_str)
        );
        if rule == MatchRule::SuperWeapons && was_on != (value != 0) {
            let value = value != 0;
            // House50B1D0's dirty tail, as a defeat re-evaluation runs it
            // (house_defeat): hold/revoke first, then grant what the Houses'
            // standing buildings provide.
            let owners: Vec<_> = self.houses.order().to_vec();
            for owner in owners {
                // `update_owned_supers`'s walk (upstream keeps that composite
                // test-only): begin, then step with the follow-ups drained.
                if let Some(mut walk) = crate::sim::superweapon::begin_owned_supers_walk(
                    &self.substrate.entities,
                    &self.interner,
                    &self.session,
                    &self.houses,
                    &self.power_states,
                    &self.super_weapons,
                    rules,
                    owner,
                ) {
                    while crate::sim::superweapon::step_owned_supers_walk(
                        &mut self.substrate,
                        &self.interner,
                        &self.session,
                        &mut self.sound_events,
                        &mut self.houses,
                        &mut self.power_states,
                        &mut self.super_weapons,
                        &mut walk,
                        rules,
                    ) {
                        self.apply_call_follow_ups(rules, effects);
                    }
                }
                if value {
                    crate::sim::superweapon::grant_provided_supers(
                        &mut self.substrate,
                        &self.interner,
                        &self.session,
                        &self.houses,
                        &self.power_states,
                        &mut self.super_weapons,
                        rules,
                        owner,
                    );
                }
            }
        }
        true
    }
}

impl Simulation {
    /// Execute [`crate::sim::command::Command::MatchFile`]: the app carries
    /// it out before the next frame (and holds the match until then).
    pub(crate) fn request_match_file(
        &mut self,
        action: MatchFileAction,
        id: u64,
        text: &str,
    ) -> bool {
        let frame = self.session.binary_frame();
        self.match_file_requests.push(MatchFileRequest {
            action,
            id,
            text: text.to_owned(),
            frame,
        });
        true
    }

    /// The app's next match file request, if a frame executed one.
    pub fn pending_match_file(&self) -> Option<&MatchFileRequest> {
        self.match_file_requests.first()
    }

    pub fn take_match_file(&mut self) -> Option<MatchFileRequest> {
        (!self.match_file_requests.is_empty()).then(|| self.match_file_requests.remove(0))
    }
}

#[cfg(all(test, tests_sim_h_o))]
mod apply_tests {
    use crate::rules::ruleset::RuleSet;
    use crate::sim::match_rules::MatchRule;
    use crate::sim::world::Simulation;

    #[test]
    fn a_rule_changes_the_running_options_once() {
        let mut sim = Simulation::default();
        let rules = RuleSet::from_ini(&crate::rules::ini_parser::IniFile::from_str("")).unwrap();
        let before = MatchRule::Crates.get(sim.session.game_options());
        let other = if before == 0 { 3 } else { 0 };
        assert!(sim.apply_match_rule(
            MatchRule::Crates,
            other,
            &rules,
            &mut crate::sim::world::FrameEffects::default()
        ));
        assert_eq!(MatchRule::Crates.get(sim.session.game_options()), other);
        assert!(!sim.apply_match_rule(
            MatchRule::Crates,
            other,
            &rules,
            &mut crate::sim::world::FrameEffects::default()
        ));
    }
}
