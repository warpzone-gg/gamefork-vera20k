//! *(VERA, Warpzone fork)* Vanguard's Yuri plan (Jan, 2026-11-14:
//! "rough yuri strategy: capture attacking units, keep some for defence and
//! trash the rest, build flying disks. with 10 flying disks fly to an enemy
//! base. the two disks at the rear target the two closest power plants
//! while the others target mobile anti-air units. with no anti-air firing,
//! put the other disks onto enemy refineries. [...] alternative attack:
//! yuri prime captures and sells every enemy structure (slowly creeping
//! forward) with viruses, gatling tanks and super brains to defend against
//! mobile infantry, air and tanks respectively. for base defense scatter
//! viruses, yuri clones, gatling tanks in bunkers and capture towers around
//! the base").
//!
//! Each match a Yuri Vanguard takes one of the two attacks ([`Plan`]); both
//! keep captives and post defenders. Tech captures, garrisons and crate
//! scouts (Initiates) are the shared chores'.

use serde::{Deserialize, Serialize};

use super::view::{BotView, cell, dist2, is_structure};
use crate::map::entities::EntityCategory;
use crate::rules::object_type::ObjectType;
use crate::sim::combat::TargetKind;
use crate::sim::command::Command;

/// The attack a Yuri bot plays this match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    /// Not a Yuri House (or not chosen yet).
    #[default]
    None,
    /// Ten Floating Discs drain power, kill anti-air, then drain refineries.
    Discs,
    /// Yuri Prime takes over and sells the enemy base, building by building.
    Prime,
}

/// Discs that set out together.
pub const DISC_FLEET: usize = 10;
/// Below this many fit discs the raid comes home.
const DISC_FLEET_MIN: usize = 4;
/// Captured units kept at home (the most expensive); the rest is ground.
const KEEP_CAPTIVES: usize = 6;
/// The Prime's escort: Viruses against infantry, Gatling Tanks against air,
/// Masterminds against tanks.
const ESCORT: [(&str, usize); 3] = [("VIRUS", 3), ("YTNK", 3), ("MIND", 2)];
/// Defenders posted around the base (the Gatling Tanks in Tank Bunkers).
const DEFENDERS: [(&str, usize); 3] = [("VIRUS", 3), ("YURI", 3), ("YTNK", 2)];
/// Tank Bunkers a Yuri base gets.
pub const BUNKERS: usize = 2;
const MINUTE: u32 = 45 * 60;

/// The plan's state, saved with the bot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct YuriPlan {
    pub plan: Plan,
    /// The disc fleet is out.
    raid: bool,
    /// Disc -> what it was sent at.
    disc_orders: Vec<(u64, u64)>,
    /// Captured units kept for defence.
    kept: Vec<u64>,
    /// Defender -> its post (a cell, or a bunker's) and when ordered.
    posts: Vec<(u64, (u16, u16), u32)>,
    /// The Prime and its escort.
    squad: Vec<u64>,
    /// Escort -> the threat it was sent at.
    escort_orders: Vec<(u64, u64)>,
    /// The building the Prime is taking over, and since when.
    prize: Option<(u64, u32)>,
    /// Buildings taken over and sold.
    #[serde(default)]
    sold: Vec<u64>,
    /// Buildings the Prime did not get within two minutes, and until when
    /// they are skipped.
    #[serde(default)]
    failed: Vec<(u64, u32)>,
}

/// Whether `view`'s House is a Yuri one (side 2, `YuriCountry`).
pub fn is_yuri(view: &BotView<'_>) -> bool {
    view.house_state().side_index() == 2
}

fn debug() -> bool {
    std::env::var_os("VERA_BOT_DEBUG").is_some()
}

fn own_count(view: &BotView<'_>, name: &str) -> usize {
    view.own()
        .filter(|e| view.name(e.type_ref()).eq_ignore_ascii_case(name))
        .count()
}

fn reach(view: &BotView<'_>, t: &ObjectType, aa: Option<bool>) -> Option<i32> {
    t.weapon_list
        .iter()
        .flatten()
        .filter_map(|w| view.rules.weapon(w))
        .filter(|w| {
            aa.is_none_or(|want| {
                w.projectile
                    .as_deref()
                    .and_then(|p| view.rules.projectile(p))
                    .is_some_and(|p| p.aa)
                    == want
            })
        })
        .map(|w| (w.range_leptons + 255) / 256)
        .max()
}

fn flies(view: &BotView<'_>, e: &crate::sim::game_entity::GameEntity) -> bool {
    view.object_type(e.type_ref())
        .is_some_and(|t| t.considered_aircraft)
}

fn median(cells: &[(u16, u16)]) -> (u16, u16) {
    let mut xs: Vec<u16> = cells.iter().map(|c| c.0).collect();
    let mut ys: Vec<u16> = cells.iter().map(|c| c.1).collect();
    xs.sort_unstable();
    ys.sort_unstable();
    (xs[xs.len() / 2], ys[ys.len() / 2])
}

fn toward(from: (u16, u16), to: (u16, u16), dist: i32) -> (u16, u16) {
    let dx = i32::from(to.0) - i32::from(from.0);
    let dy = i32::from(to.1) - i32::from(from.1);
    let len = (dx * dx + dy * dy).isqrt();
    if len <= dist {
        return to;
    }
    (
        (i32::from(from.0) + dx * dist / len).max(1) as u16,
        (i32::from(from.1) + dy * dist / len).max(1) as u16,
    )
}

impl YuriPlan {
    /// Units the plan gives orders to (the bot leaves them alone).
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.kept
            .iter()
            .chain(&self.squad)
            .copied()
            .chain(self.posts.iter().map(|p| p.0))
    }

    /// Discs the plan wants: the fleet and two more, and one for each that
    /// is too hurt to fly along (below a quarter; nothing repairs discs).
    pub fn discs_wanted(&self, view: &BotView<'_>) -> usize {
        if self.plan != Plan::Discs {
            return 0;
        }
        let wrecks = view
            .own()
            .filter(|e| view.name(e.type_ref()) == "DISK")
            .filter(|e| {
                view.object_type(e.type_ref())
                    .is_some_and(|t| view.health(e) * 4 < t.strength)
            })
            .count();
        DISC_FLEET + 2 + wrecks.min(4)
    }

    /// A vehicle the plan is short of (escort or defenders), every other
    /// pick; discs on two picks of three while the fleet is short.
    pub fn vehicle_wanted(&self, view: &BotView<'_>, n: u32) -> Option<&'static str> {
        let bunkers = DEFENDERS[2].1.min(own_count(view, "NATBNK"));
        match self.plan {
            Plan::Discs => {
                if n % 3 != 0 && own_count(view, "DISK") < self.discs_wanted(view) {
                    Some("DISK")
                } else if own_count(view, "YTNK") < bunkers + 1 {
                    Some("YTNK")
                } else {
                    None
                }
            }
            Plan::Prime => {
                if n % 2 == 0 {
                    return None;
                }
                if own_count(view, "YTNK") < ESCORT[1].1 + bunkers {
                    Some("YTNK")
                } else if own_count(view, "MIND") < ESCORT[2].1 {
                    Some("MIND")
                } else {
                    None
                }
            }
            Plan::None => None,
        }
    }

    /// Infantry the plan is short of: the Prime, Viruses, Yuri Clones (from
    /// minute 3).
    pub fn infantry_wanted(&self, view: &BotView<'_>) -> Option<&'static str> {
        if self.plan == Plan::None || view.frame() < 3 * MINUTE || view.credits() < 800 {
            return None;
        }
        let viruses = DEFENDERS[0].1
            + if self.plan == Plan::Prime {
                ESCORT[0].1
            } else {
                0
            };
        if self.plan == Plan::Prime && own_count(view, "YURIPR") == 0 {
            Some("YURIPR")
        } else if own_count(view, "VIRUS") < viruses {
            Some("VIRUS")
        } else if own_count(view, "YURI") < DEFENDERS[1].1 {
            Some("YURI")
        } else {
            None
        }
    }

    /// Captured units kept at home: the [`KEEP_CAPTIVES`] most expensive
    /// of `captured` (id, cell; still mind-controlled by this House). The
    /// bot grinds the others.
    pub fn keep_captives(
        &mut self,
        view: &BotView<'_>,
        captured: &[(u64, (u16, u16))],
    ) -> Vec<u64> {
        self.kept.retain(|id| captured.iter().any(|c| c.0 == *id));
        let mut fresh: Vec<(i32, u64)> = captured
            .iter()
            .filter(|c| !self.kept.contains(&c.0))
            .filter_map(|&(id, _)| {
                let e = view.entity(id)?;
                let t = view.object_type(e.type_ref())?;
                Some((-t.cost, id))
            })
            .collect();
        fresh.sort_unstable();
        for (_, id) in fresh {
            if self.kept.len() >= KEEP_CAPTIVES {
                break;
            }
            self.kept.push(id);
        }
        self.kept.clone()
    }

    /// Posts the defenders (`pool`: own free units, id and cell; plus the
    /// kept captives) on a ring around the base and the Gatling Tanks in
    /// free Tank Bunkers; runs the Prime's attack in [`Plan::Prime`].
    /// Returns every unit it ordered.
    pub fn run(
        &mut self,
        view: &BotView<'_>,
        home: (u16, u16),
        pool: &[(u64, (u16, u16))],
        orders: &mut Vec<Command>,
    ) -> Vec<u64> {
        let alive = |id: u64| view.entity(id).is_some_and(|e| e.owner() == view.house);
        self.posts.retain(|p| alive(p.0));
        self.squad.retain(|&id| alive(id));
        let name_of = |id: u64| view.entity(id).map_or("", |e| view.name(e.type_ref()));
        // The Prime's squad first (Prime plan).
        if self.plan == Plan::Prime {
            for &(id, _) in pool {
                if self.squad.contains(&id) || self.posts.iter().any(|p| p.0 == id) {
                    continue;
                }
                let name = name_of(id);
                let want = if name == "YURIPR" {
                    1
                } else {
                    ESCORT.iter().find(|e| e.0 == name).map_or(0, |e| e.1)
                };
                let have = self.squad.iter().filter(|&&s| name_of(s) == name).count();
                if have < want {
                    self.squad.push(id);
                }
            }
        }
        // Defenders: what the squad leaves of each kind, and the captives.
        for &(id, _) in pool {
            if self.squad.contains(&id) || self.posts.iter().any(|p| p.0 == id) {
                continue;
            }
            let name = name_of(id);
            let Some(&(_, want)) = DEFENDERS.iter().find(|d| d.0 == name) else {
                continue;
            };
            let have = self
                .posts
                .iter()
                .filter(|p| name_of(p.0) == name && !self.kept.contains(&p.0))
                .count();
            if have < want {
                self.posts.push((id, (0, 0), 0));
            }
        }
        for &id in &self.kept {
            if !self.posts.iter().any(|p| p.0 == id) {
                self.posts.push((id, (0, 0), 0));
            }
        }
        self.post_defenders(view, home, orders);
        if self.plan == Plan::Prime {
            self.prime_attack(view, home, orders);
        }
        self.ids().collect()
    }

    fn post_defenders(&mut self, view: &BotView<'_>, home: (u16, u16), orders: &mut Vec<Command>) {
        let frame = view.frame();
        // The ring: just outside the buildings.
        let spread = view
            .own()
            .filter(|e| is_structure(e))
            .map(|e| dist2(cell(e), home))
            .max()
            .unwrap_or(0)
            .isqrt();
        let radius = (spread + 3).clamp(8, 22);
        let (w, h) = view.map_size();
        let ring = |i: usize| -> (u16, u16) {
            // 16 directions, interleaved so a few posts spread round.
            const ORDER: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
            // Integer directions (x100): the same cells on every peer.
            const DIRS: [(i32, i32); 16] = [
                (100, 0),
                (92, 38),
                (71, 71),
                (38, 92),
                (0, 100),
                (-38, 92),
                (-71, 71),
                (-92, 38),
                (-100, 0),
                (-92, -38),
                (-71, -71),
                (-38, -92),
                (0, -100),
                (38, -92),
                (71, -71),
                (92, -38),
            ];
            let (dx, dy) = DIRS[ORDER[i % 16]];
            (
                (i32::from(home.0) + dx * radius / 100).clamp(1, i32::from(w) - 2) as u16,
                (i32::from(home.1) + dy * radius / 100).clamp(1, i32::from(h) - 2) as u16,
            )
        };
        let mut bunkers: Vec<(u64, (u16, u16))> = view
            .own()
            .filter(|e| is_structure(e) && view.object_type(e.type_ref()).is_some_and(|t| t.bunker))
            .filter(|b| {
                b.bunker.occupant().is_none()
                    && !self.posts.iter().any(|p| p.1 == cell(b) && p.2 > 0)
            })
            .map(|b| (b.stable_id(), cell(b)))
            .collect();
        bunkers.sort_unstable();
        for n in 0..self.posts.len() {
            let (id, post, since) = self.posts[n];
            let Some(e) = view.entity(id) else { continue };
            let tank = view.name(e.type_ref()) == "YTNK";
            if since == 0 {
                if tank && let Some((bunker, at)) = bunkers.pop() {
                    if debug() {
                        eprintln!("yuri f{frame} {id} into tank bunker at {at:?}");
                    }
                    self.posts[n] = (id, at, frame.max(1));
                    orders.push(Command::MoveToObject {
                        entity_id: id,
                        target_id: bunker,
                    });
                    continue;
                }
                let at = ring(n);
                self.posts[n] = (id, at, frame.max(1));
                orders.push(Command::Guard {
                    entity_id: id,
                    target: Some(TargetKind::Cell(at.0, at.1)),
                });
                continue;
            }
            // Drawn off by a fight: back to the post now and then.
            if frame.saturating_sub(since) > 900
                && e.navigation.nav_com().is_none()
                && dist2(cell(e), post) > 4 * 4
            {
                self.posts[n].2 = 0;
            }
        }
    }

    /// The Prime walks to within reach of the nearest seen enemy building
    /// and takes it over; a building it took is sold at once. The escort
    /// guards it and shoots what it is for within 9 cells: Viruses
    /// infantry, Gatling Tanks aircraft, Masterminds vehicles.
    fn prime_attack(&mut self, view: &BotView<'_>, home: (u16, u16), orders: &mut Vec<Command>) {
        let frame = view.frame();
        // What was taken over goes for money.
        for e in view.own().filter(|e| is_structure(e)) {
            let id = e.stable_id();
            if self.prize.is_some_and(|p| p.0 == id) && !self.sold.contains(&id) {
                self.sold.push(id);
                self.prize = None;
                if debug() {
                    eprintln!(
                        "yuri f{} prime took {} and sells it",
                        view.frame(),
                        view.name(e.type_ref())
                    );
                }
                orders.push(Command::SellBuilding { entity_id: id });
            }
        }
        if self.sold.len() > 64 {
            self.sold.drain(..32);
        }
        let Some(prime) = self
            .squad
            .iter()
            .copied()
            .find(|&id| {
                view.entity(id)
                    .is_some_and(|e| view.name(e.type_ref()) == "YURIPR")
            })
            .and_then(|id| view.entity(id))
        else {
            return;
        };
        if frame % 24 >= 12 {
            return;
        }
        let at = cell(prime);
        let pt = view.object_type(prime.type_ref());
        let range = pt.and_then(|t| reach(view, t, None)).unwrap_or(7);
        let hurt = pt.is_some_and(|t| view.health(prime) * 2 < t.strength);
        let escort: Vec<u64> = self
            .squad
            .iter()
            .copied()
            .filter(|&id| id != prime.stable_id())
            .collect();
        // Not before the escort is there (or after five minutes alone).
        let ready = escort.len() >= 4 || frame >= 20 * MINUTE;
        // A prize not taken in two minutes is skipped for five.
        if let Some((id, since)) = self.prize
            && frame.saturating_sub(since) >= 2 * MINUTE
        {
            self.failed.push((id, frame + 5 * MINUTE));
            self.prize = None;
        }
        self.failed.retain(|&(_, until)| frame < until);
        let failed = &self.failed;
        let prize = self
            .prize
            .and_then(|(id, _)| view.entity(id))
            .filter(|e| view.is_enemy(e.owner()))
            .or_else(|| {
                // What a Prime can take: `Capturable=` buildings that are not
                // engineers' (tech buildings) nor psionics-proof.
                view.enemy_objects()
                    .filter(|e| is_structure(e))
                    .filter(|e| !failed.iter().any(|f| f.0 == e.stable_id()))
                    .filter(|e| {
                        view.object_type(e.type_ref()).is_some_and(|t| {
                            t.capturable && !t.needs_engineer && !t.immune_to_psionics
                        })
                    })
                    .min_by_key(|e| (dist2(cell(e), at), e.stable_id()))
            });
        let goal = if hurt || !ready { None } else { prize };
        match goal {
            Some(b) => {
                if self.prize.is_none_or(|p| p.0 != b.stable_id()) {
                    self.prize = Some((b.stable_id(), frame));
                }
                let d = dist2(cell(b), at);
                if d <= (range + 1) * (range + 1) {
                    if view.attack_target(prime).is_none() {
                        if debug() {
                            eprintln!(
                                "yuri f{frame} prime takes over {} at {:?}",
                                view.name(b.type_ref()),
                                cell(b)
                            );
                        }
                        orders.push(Command::Attack {
                            attacker_id: prime.stable_id(),
                            target_id: b.stable_id(),
                        });
                    }
                } else if prime.navigation.nav_com().is_none() {
                    // Creep: to just inside its reach.
                    let stop = toward(cell(b), at, range - 1);
                    orders.push(Command::Move {
                        entity_id: prime.stable_id(),
                        target_rx: stop.0,
                        target_ry: stop.1,
                    });
                }
            }
            None => {
                if dist2(at, home) > 6 * 6 && prime.navigation.nav_com().is_none() {
                    orders.push(Command::Move {
                        entity_id: prime.stable_id(),
                        target_rx: home.0,
                        target_ry: home.1,
                    });
                }
            }
        }
        // The escort.
        self.escort_orders.retain(|&(u, t)| {
            escort.contains(&u) && view.entity(t).is_some_and(|e| view.is_enemy(e.owner()))
        });
        let threats: Vec<&crate::sim::game_entity::GameEntity> = view
            .enemy_objects()
            .filter(|e| !is_structure(e) && dist2(cell(e), at) <= 9 * 9)
            .collect();
        for id in escort {
            let Some(e) = view.entity(id) else { continue };
            let name = view.name(e.type_ref());
            let wanted = |t: &&&crate::sim::game_entity::GameEntity| match name {
                "VIRUS" => t.category() == EntityCategory::Infantry,
                "YTNK" => flies(view, t),
                "MIND" => t.category() == EntityCategory::Unit && !flies(view, t),
                _ => false,
            };
            if let Some(t) = threats
                .iter()
                .filter(wanted)
                .min_by_key(|t| (dist2(cell(t), cell(e)), t.stable_id()))
            {
                if !self.escort_orders.contains(&(id, t.stable_id())) {
                    self.escort_orders.retain(|o| o.0 != id);
                    self.escort_orders.push((id, t.stable_id()));
                    orders.push(Command::Attack {
                        attacker_id: id,
                        target_id: t.stable_id(),
                    });
                }
                continue;
            }
            self.escort_orders.retain(|o| o.0 != id);
            if dist2(cell(e), at) > 4 * 4 && e.navigation.nav_com().is_none() {
                orders.push(Command::Guard {
                    entity_id: id,
                    target: Some(TargetKind::Entity(prime.stable_id())),
                });
            }
        }
    }

    /// The disc fleet (`fit`: discs at or above the bot's retreat health,
    /// id, cell, moving): gathers at `home` until [`DISC_FLEET`] are up,
    /// then flies at the nearest seen enemy base (else `search`). The two
    /// discs farthest back drain the two power plants nearest the fleet;
    /// the others shoot mobile anti-air near the fleet, and once no
    /// anti-air fires (no mobile anti-air seen near, every anti-air
    /// defense near unpowered) drain refineries, spread over them. Below
    /// [`DISC_FLEET_MIN`] they come home. Returns what it does, for
    /// spectators.
    pub fn disc_fleet(
        &mut self,
        view: &BotView<'_>,
        home: (u16, u16),
        search: Option<(u16, u16)>,
        fit: &[(u64, (u16, u16), bool)],
        orders: &mut Vec<Command>,
    ) -> String {
        let frame = view.frame();
        self.disc_orders.retain(|&(d, t)| {
            fit.iter().any(|f| f.0 == d) && view.entity(t).is_some_and(|e| view.is_enemy(e.owner()))
        });
        if !self.raid && fit.len() >= DISC_FLEET {
            self.raid = true;
            if debug() {
                eprintln!("yuri f{frame} disc fleet of {} sets out", fit.len());
            }
        }
        if self.raid && fit.len() < DISC_FLEET_MIN {
            self.raid = false;
        }
        // They gather just outside the buildings toward the enemy: a unit
        // over a building's foundation is left out of the bot's unit list
        // (it may be leaving its factory), so discs parked over the yard
        // never counted.
        let spread = view
            .own()
            .filter(|e| is_structure(e))
            .map(|e| dist2(cell(e), home))
            .max()
            .unwrap_or(0)
            .isqrt();
        let (w, h) = view.map_size();
        let home = match search {
            Some(enemy) if enemy != home => toward(home, enemy, spread + 4),
            _ => (
                (i32::from(home.0) + spread + 4).min(i32::from(w) - 2) as u16,
                home.1.min(h.saturating_sub(2)),
            ),
        };
        if !self.raid {
            if frame % 270 < 24 {
                for &(id, at, moving) in fit {
                    if dist2(at, home) > 6 * 6 && !moving {
                        orders.push(Command::Move {
                            entity_id: id,
                            target_rx: home.0,
                            target_ry: home.1,
                        });
                    }
                }
            }
            if debug() && frame % 900 < 12 {
                eprintln!(
                    "yuri f{frame} {}/{DISC_FLEET} discs gather at home",
                    fit.len()
                );
            }
            return format!("{}/{DISC_FLEET} discs gather at home", fit.len());
        }
        let cells: Vec<(u16, u16)> = fit.iter().map(|f| f.1).collect();
        let center = median(&cells);
        let structures: Vec<&crate::sim::game_entity::GameEntity> =
            view.enemy_objects().filter(|e| is_structure(e)).collect();
        let Some(base) = structures
            .iter()
            .min_by_key(|e| (dist2(cell(e), center), e.stable_id()))
            .map(|e| cell(e))
        else {
            let goal = search.unwrap_or(center);
            for &(id, _, moving) in fit {
                if !moving {
                    orders.push(Command::Move {
                        entity_id: id,
                        target_rx: goal.0,
                        target_ry: goal.1,
                    });
                }
            }
            return format!("{} discs look for the enemy", fit.len());
        };
        let attack = |orders: &mut Vec<Command>, list: &mut Vec<(u64, u64)>, d: u64, t: u64| {
            if !list.contains(&(d, t)) {
                list.retain(|o| o.0 != d);
                list.push((d, t));
                orders.push(Command::Attack {
                    attacker_id: d,
                    target_id: t,
                });
            }
        };
        // Rear two on the two nearest power plants.
        let mut plants: Vec<&crate::sim::game_entity::GameEntity> = structures
            .iter()
            .copied()
            .filter(|e| {
                view.object_type(e.type_ref())
                    .is_some_and(|t| t.power > 0 && t.drainable)
            })
            .collect();
        plants.sort_by_key(|e| (dist2(cell(e), center), e.stable_id()));
        plants.truncate(2);
        let mut rear: Vec<(i32, u64)> = fit.iter().map(|f| (-dist2(f.1, base), f.0)).collect();
        rear.sort_unstable();
        let mut drainers: Vec<u64> = Vec::new();
        for plant in &plants {
            // Keep a disc already on it, else the rear-most free one.
            let on = self
                .disc_orders
                .iter()
                .find(|o| o.1 == plant.stable_id() && !drainers.contains(&o.0))
                .map(|o| o.0)
                .or_else(|| rear.iter().map(|r| r.1).find(|d| !drainers.contains(d)));
            if let Some(d) = on {
                drainers.push(d);
                attack(orders, &mut self.disc_orders, d, plant.stable_id());
            }
        }
        // Anti-air near the fleet.
        let near = |c: (u16, u16)| dist2(c, center) <= 20 * 20;
        let mobile_aa: Vec<&crate::sim::game_entity::GameEntity> = view
            .enemy_objects()
            .filter(|e| !is_structure(e) && near(cell(e)))
            .filter(|e| {
                view.object_type(e.type_ref())
                    .and_then(|t| reach(view, t, Some(true)))
                    .is_some()
            })
            .collect();
        let firing_defenses: Vec<((u16, u16), i32)> = structures
            .iter()
            .filter_map(|e| {
                let t = view.object_type(e.type_ref())?;
                if t.powered && view.power_low(e.owner()) {
                    return None;
                }
                Some((cell(e), reach(view, t, Some(true))? + 2))
            })
            .collect();
        let covered = |c: (u16, u16)| firing_defenses.iter().any(|&(z, r)| dist2(z, c) <= r * r);
        let refineries: Vec<&crate::sim::game_entity::GameEntity> = structures
            .iter()
            .copied()
            .filter(|e| {
                view.object_type(e.type_ref())
                    .is_some_and(|t| t.refinery && t.drainable)
                    && !covered(cell(e))
            })
            .collect();
        let others: Vec<(u64, (u16, u16))> = fit
            .iter()
            .filter(|f| !drainers.contains(&f.0))
            .map(|f| (f.0, f.1))
            .collect();
        let doing;
        if !mobile_aa.is_empty() {
            for &(d, at) in &others {
                if let Some(t) = mobile_aa
                    .iter()
                    .min_by_key(|t| (dist2(cell(t), at), t.stable_id()))
                {
                    attack(orders, &mut self.disc_orders, d, t.stable_id());
                }
            }
            doing = format!("{} anti-air units", mobile_aa.len());
        } else if !refineries.is_empty() {
            // Spread: disc n on refinery n mod count, nearest first.
            let mut refineries = refineries;
            refineries.sort_by_key(|e| (dist2(cell(e), center), e.stable_id()));
            for (n, &(d, _)) in others.iter().enumerate() {
                let t = refineries[n % refineries.len()];
                attack(orders, &mut self.disc_orders, d, t.stable_id());
            }
            doing = format!("draining {} refineries", refineries.len());
        } else {
            // Nothing open: the nearest building out of anti-air cover, else
            // wait out of cover by the fleet.
            let open = structures
                .iter()
                .filter(|e| !covered(cell(e)))
                .min_by_key(|e| (dist2(cell(e), center), e.stable_id()));
            match open {
                Some(t) => {
                    for &(d, _) in &others {
                        attack(orders, &mut self.disc_orders, d, t.stable_id());
                    }
                    doing = format!("shooting {}", view.name(t.type_ref()));
                }
                None => {
                    let wait = toward(base, center, 14);
                    for &(d, at) in &others {
                        if dist2(at, wait) > 3 * 3 {
                            self.disc_orders.retain(|o| o.0 != d);
                            orders.push(Command::Move {
                                entity_id: d,
                                target_rx: wait.0,
                                target_ry: wait.1,
                            });
                        }
                    }
                    doing = "waiting out of anti-air reach".to_owned();
                }
            }
        }
        if debug() && frame % 270 < 24 {
            eprintln!(
                "yuri f{frame} discs: {} draining power, the rest {doing}",
                drainers.len()
            );
        }
        format!(
            "{} discs: {} draining power, the rest {doing}",
            fit.len(),
            drainers.len()
        )
    }
}
