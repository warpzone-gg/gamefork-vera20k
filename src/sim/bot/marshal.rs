//! *(VERA, Warpzone fork)* Marshal: a Rust bot written from
//! scratch after the way people beat the stock Brutal AI.
//!
//! The plan, as human guides and replays play it:
//! - **A fixed build order per side** (Allies, Soviet, Yuri): power, two
//!   refineries, barracks, war factory, one anti-engineer defence by the
//!   yard, radar, anti-air, more economy, a second war factory, towers, the
//!   lab, a depot and a spare MCV. After the list, a macro loop keeps power,
//!   refineries, anti-air sized by the most aircraft seen and towers growing.
//! - **One army of the side's core tank**, with anti-air mixed in and the
//!   side's long-range unit once teched: Grizzly/IFV/Prism Tank,
//!   Rhino/Flak Track/V3/Apocalypse, Lasher/Gattling Tank/Magnetron.
//!   Dogs and a few soldiers guard the yard against engineer drops.
//! - **Defend, mass, then push**: everything at home meets a raid; the army
//!   gathers in front of the base until it is worth enough, stages outside
//!   the enemy base, then goes in together for the Construction Yard and the
//!   factories, while what the factories build keeps joining it. It falls
//!   back when it has lost most of what it set out with.
//! - **A spare MCV parked behind the base** against superweapons and
//!   Kirovs; own superweapons go to the enemy yard.
//!
//! Unit and building names are the stock YR arsenal; anything a country
//! lacks is skipped. Knobs `MS_<NAME>` (environment, arena runs only)
//! change the numbers for test rounds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::view::{BotView, cell, dist2, is_structure};
use super::{Bot, BotMarker, BotRng, MarkerKind};
use crate::map::entities::EntityCategory;
use crate::rules::object_type::{FactoryType, ObjectType};
use crate::rules::superweapon_type::SuperWeaponKind;
use crate::sim::combat::TargetKind;
use crate::sim::command::Command;
use crate::sim::game_entity::GameEntity;
use crate::sim::intern::InternedId;
use crate::sim::production::{BuildOption, ProductionCategory};

/// Frames between two looks.
const THINK_EVERY: u32 = 15;
/// Frames in an arena minute (the report clock).
const MINUTE: u32 = 45 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Side {
    Allies,
    Soviet,
    Yuri,
}

/// What a side builds and fields.
struct Plan {
    /// The opening, in order; a type already owned as often as it appears
    /// so far counts as done, an unbuildable one is skipped for now.
    order: &'static [&'static str],
    /// Base defences: anti-infantry (by the yard), anti-armour (front),
    /// anti-air.
    anti_infantry: &'static [&'static str],
    towers: &'static [&'static str],
    anti_air: &'static [&'static str],
    /// The core tank, best first.
    tanks: &'static [&'static str],
    /// Anti-air vehicles.
    aa_units: &'static [&'static str],
    /// Long-range units that outrange towers.
    siege: &'static [&'static str],
    /// Heavy tanks after the lab.
    heavy: &'static [&'static str],
    dogs: &'static [&'static str],
    soldiers: &'static [&'static str],
    /// Superweapon buildings.
    supers: &'static [&'static str],
    /// Cheap answers to heavy tanks (Terror Drone, Tank Destroyer).
    hunters: &'static [&'static str],
}

const ALLIES: Plan = Plan {
    order: &[
        "GAPOWR", "GAREFN", "GAPILE", "GAREFN", "GAWEAP", "GAPOWR", "GAREFN", "GAPILL", "GADEPT",
        "GAAIRC", "ATESLA", "NASAM", "GAPOWR", "ATESLA", "GAWEAP", "GAPOWR", "GATECH", "NASAM",
        "GAREFN", "GAPOWR", "GAWEAT", "ATESLA", "GAPOWR", "NASAM", "ATESLA",
    ],
    anti_infantry: &["GAPILL"],
    towers: &["ATESLA", "GTGCAN"],
    anti_air: &["NASAM"],
    tanks: &["MTNK"],
    aa_units: &["FV"],
    siege: &["SREF"],
    heavy: &["SREF", "MGTK"],
    dogs: &["ADOG"],
    soldiers: &["E1"],
    supers: &["GAWEAT", "GACSPH"],
    hunters: &["TNKD"],
};

const SOVIET: Plan = Plan {
    order: &[
        "NAPOWR", "NAREFN", "NAHAND", "NAREFN", "NAWEAP", "NAPOWR", "NAREFN", "NALASR", "NADEPT",
        "NARADR", "TESLA", "NAFLAK", "NAPOWR", "TESLA", "NAWEAP", "NAPOWR", "NATECH", "NAFLAK",
        "NAREFN", "NAPOWR", "NAMISL", "TESLA", "NAPOWR", "NAFLAK", "TESLA",
    ],
    anti_infantry: &["NALASR"],
    towers: &["TESLA"],
    anti_air: &["NAFLAK"],
    tanks: &["TTNK", "HTNK"],
    aa_units: &["HTK"],
    siege: &["V3"],
    heavy: &["APOC"],
    dogs: &["DOG"],
    soldiers: &["E2"],
    supers: &["NAMISL", "NAIRON"],
    hunters: &["DRON"],
};

const YURI: Plan = Plan {
    order: &[
        "YAPOWR", "YAREFN", "YABRCK", "YAREFN", "YAWEAP", "YAPOWR", "YAREFN", "YAGGUN", "YAGRND",
        "NAPSIS", "YAPSYT", "YAGGUN", "YAPOWR", "YAWEAP", "YAPOWR", "YATECH", "YAGGUN", "YAREFN",
        "YAPOWR", "YAPPET", "YAPSYT", "YAPOWR", "YAGGUN", "YAPSYT",
    ],
    anti_infantry: &["YAGGUN"],
    towers: &["YAPSYT", "YAGGUN"],
    anti_air: &["YAGGUN"],
    tanks: &["LTNK"],
    aa_units: &["YTNK"],
    siege: &["TELE"],
    heavy: &["TELE"],
    dogs: &[],
    soldiers: &["INIT"],
    supers: &["YAPPET", "YAGNTC"],
    hunters: &[],
};

fn plan(side: Side) -> &'static Plan {
    match side {
        Side::Allies => &ALLIES,
        Side::Soviet => &SOVIET,
        Side::Yuri => &YURI,
    }
}

/// An experiment knob: `MS_<NAME>` from the environment (arena runs only),
/// else the default. Every peer of a match must see the same values.
fn knob(name: &str, default: i32) -> i32 {
    std::env::var(format!("MS_{name}"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    /// Gathering in front of the base.
    Gather,
    /// On the way to the staging point outside the target base.
    Stage,
    /// Going in.
    Assault,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Marshal {
    rng: BotRng,
    offset: u32,
    side: Option<Side>,
    phase: Phase,
    /// Units that left with the push.
    army: Vec<u64>,
    /// Their worth when they set out.
    launch_worth: i32,
    phase_since: u32,
    staging: (u16, u16),
    target: Option<(u16, u16)>,
    pushes: u32,
    /// Last order per unit: (goal, frame).
    ordered: BTreeMap<u64, ((u16, u16), u32)>,
    rally_set: Vec<u64>,
    /// Unused: buildings are repaired by `bot::repair_buildings`; kept for
    /// the save layout.
    repaired: Vec<u64>,
    /// Building types without a site, skipped until the frame.
    no_site: Vec<(InternedId, u32)>,
    place_fails: [u32; 2],
    ore: Vec<(u16, u16)>,
    ore_scan: u32,
    last_mcv_order: u32,
    deploy_tries: u32,
    scout: Option<u64>,
    /// The most armed enemy aircraft seen at once.
    air_peak: usize,
    /// Where the enemy base was last seen (centre of its buildings).
    enemy_base: Option<(u16, u16)>,
    vehicles_built: u32,
    /// Anti-air vehicle -> the aircraft it was sent at.
    aimed: BTreeMap<u64, u64>,
    /// Damaged vehicles on their way to (or on) the Service Depot.
    #[serde(default)]
    repairing: Vec<u64>,
    /// A Soviet enemy was seen (Kirovs will come).
    #[serde(default)]
    enemy_soviet: bool,
    /// Tanks sent after enemy miners near the base.
    #[serde(default)]
    hunters: Vec<u64>,
    /// The crate run (`bot::CrateHunt`).
    #[serde(default)]
    crates: crate::sim::bot::CrateHunt,
    /// Dogs and a Chrono Legionnaire that scout for crates (`bot::CrateScouts`).
    #[serde(default)]
    scouts: crate::sim::bot::CrateScouts,
    /// Spies walking into enemy buildings (`bot::Spies`).
    #[serde(default)]
    spies: crate::sim::bot::Spies,
    /// The spare MCV this bot built (it parks it while a yard stands). Any
    /// other MCV (a crate's) deploys as a further yard (Jan, 2026-11-12:
    /// "our bots don't use mcvs from crates": the first MCV seen was taken
    /// for the parked spare).
    #[serde(default)]
    spare_mcv: Option<u64>,
    /// Slave Miners driven to ore and deployed (`bot::SlaveMiners`), any
    /// side's (a crate's too).
    #[serde(default)]
    slave_miners: crate::sim::bot::SlaveMiners,
    /// A Mastermind's spare captives being ground or shot
    /// (`bot::mastermind_overload`).
    #[serde(default)]
    overload: Vec<(u64, u32)>,
    /// Oil derricks and other tech buildings (`bot::TechBuildings`).
    #[serde(default)]
    tech: crate::sim::bot::TechBuildings,
    /// Neutral buildings garrisoned near home (`bot::Garrisons`).
    #[serde(default)]
    garrisons: crate::sim::bot::Garrisons,
    /// The roaming Rocketeers (`bot::RocketeerSquad`).
    #[serde(default)]
    rocketeers: crate::sim::bot::RocketeerSquad,
    /// Chrono Miners' health at the last think (`bot::tend_miners`).
    #[serde(default)]
    miner_health: Vec<(u64, i32)>,
    /// The 3x3 Prism Tank squad (`bot::PrismSquad`).
    #[serde(default)]
    prisms: crate::sim::bot::PrismSquad,
    /// An MCV is queued; the next new one is the spare.
    #[serde(default)]
    mcv_queued: bool,
    /// MCVs seen last look.
    #[serde(default)]
    mcvs_seen: Vec<u64>,
    #[serde(skip)]
    notes: Notes,
}

#[derive(Debug, Clone, Default)]
struct Notes {
    threat: i32,
    army_worth: i32,
    home_worth: i32,
    step: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Yard,
    Power,
    Refinery,
    Barracks,
    WarFactory,
    Radar,
    Lab,
    Defense,
    Super,
    Depot,
    Other,
}

fn kind(view: &BotView<'_>, ty: &ObjectType) -> Kind {
    if ty.wall {
        return Kind::Other;
    }
    if ty.construction_yard {
        return Kind::Yard;
    }
    // Radars carry the spy plane or paradrops: a radar first.
    if ty.radar {
        return Kind::Radar;
    }
    if ty.super_weapon.is_some() {
        return Kind::Super;
    }
    let miner_base = ty.undeploys_into.as_deref().is_some_and(|unit| {
        view.rules
            .object(unit)
            .is_some_and(|u| u.harvester || u.resource_gatherer)
    });
    if ty.refinery || miner_base {
        return Kind::Refinery;
    }
    match ty.factory_type() {
        Some(FactoryType::InfantryType) => return Kind::Barracks,
        Some(FactoryType::UnitType) if !ty.naval => return Kind::WarFactory,
        _ => {}
    }
    if ty.is_base_defense || ty.build_cat == Some(crate::rules::object_type::BuildCategory::Combat)
    {
        return Kind::Defense;
    }
    if ty.radar {
        return Kind::Radar;
    }
    if ty.unit_repair && !ty.naval {
        return Kind::Depot;
    }
    if ty.power > 0 {
        return Kind::Power;
    }
    if matches!(ty.id.as_str(), "GATECH" | "NATECH" | "YATECH") {
        return Kind::Lab;
    }
    Kind::Other
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    gap: i32,
}

impl Rect {
    fn overlaps(&self, o: &Rect) -> bool {
        let g = self.gap.max(o.gap);
        self.x < o.x + o.w + g
            && o.x < self.x + self.w + g
            && self.y < o.y + o.h + g
            && o.y < self.y + self.h + g
    }
    fn contains(&self, c: (u16, u16)) -> bool {
        let (x, y) = (i32::from(c.0), i32::from(c.1));
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

fn gap_for(k: Kind) -> i32 {
    match k {
        Kind::Refinery | Kind::WarFactory | Kind::Yard => 2,
        Kind::Defense => 0,
        _ => 1,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Tank,
    AntiAir,
    Siege,
    Dog,
    Soldier,
    Other,
}

#[derive(Clone, Copy)]
struct Unit {
    id: u64,
    at: (u16, u16),
    job: Job,
    worth: i32,
    moving: bool,
    flies: bool,
    reach: i32,
    /// Health in percent.
    health: i32,
    infantry: bool,
}

/// What one look found of its own House.
struct Look {
    yards: Vec<(u64, (u16, u16))>,
    counts: BTreeMap<String, usize>,
    kinds: [usize; 11],
    rects: Vec<Rect>,
    buildings: Vec<(u64, (u16, u16))>,
    factories: Vec<u64>,
    refineries: Vec<(u16, u16)>,
    depots: Vec<(u64, (u16, u16))>,
    miners: usize,
    mcv: Option<u64>,
    mcv_at: (u16, u16),
    /// Every own MCV (id, cell).
    mcvs: Vec<(u64, (u16, u16))>,
    units: Vec<Unit>,
    center: (u16, u16),
}

impl Look {
    fn has(&self, k: Kind) -> usize {
        self.kinds[k as usize]
    }
    fn count(&self, name: &str) -> usize {
        self.counts.get(name).copied().unwrap_or(0)
    }
}

impl Marshal {
    pub fn new(seed: u32) -> Self {
        let mut rng = BotRng::new(seed);
        let offset = rng.below(THINK_EVERY);
        Self {
            rng,
            offset,
            side: None,
            phase: Phase::Gather,
            army: Vec::new(),
            launch_worth: 0,
            phase_since: 0,
            staging: (0, 0),
            target: None,
            pushes: 0,
            ordered: BTreeMap::new(),
            rally_set: Vec::new(),
            repaired: Vec::new(),
            no_site: Vec::new(),
            place_fails: [0; 2],
            ore: Vec::new(),
            ore_scan: 0,
            last_mcv_order: 0,
            deploy_tries: 0,
            scout: None,
            air_peak: 0,
            enemy_base: None,
            vehicles_built: 0,
            aimed: BTreeMap::new(),
            repairing: Vec::new(),
            enemy_soviet: false,
            hunters: Vec::new(),
            crates: Default::default(),
            scouts: Default::default(),
            spies: Default::default(),
            spare_mcv: None,
            slave_miners: Default::default(),
            overload: Vec::new(),
            tech: Default::default(),
            garrisons: Default::default(),
            rocketeers: Default::default(),
            miner_health: Vec::new(),
            prisms: Default::default(),
            mcv_queued: false,
            mcvs_seen: Vec::new(),
            notes: Notes::default(),
        }
    }
}

impl Bot for Marshal {
    fn errand_units(&self) -> Vec<u64> {
        let mut out: Vec<u64> = self.scouts.ids().to_vec();
        out.extend_from_slice(self.spies.ids());
        out.extend(self.crates.runner());
        out.extend(self.repairing.iter().copied());
        out.extend(self.overload.iter().map(|o| o.0));
        out.extend(self.tech.ids());
        out.extend(self.garrisons.ids());
        out.extend_from_slice(self.rocketeers.ids());
        out.extend_from_slice(self.prisms.ids());
        out
    }

    fn status(&self) -> Vec<String> {
        let mut lines = vec![format!("Marshal ({:?})", self.side)];
        lines.push(match self.phase {
            Phase::Gather => format!(
                "Gathering: army worth {} of {} for push {}",
                self.notes.home_worth,
                self.push_worth(),
                self.pushes + 1
            ),
            Phase::Stage => format!("Staging for push {} at {:?}", self.pushes, self.staging),
            Phase::Assault => format!(
                "Push {}: {} units worth {} of {} at launch",
                self.pushes,
                self.army.len(),
                self.notes.army_worth,
                self.launch_worth
            ),
        });
        if self.notes.threat > 0 {
            lines.push(format!(
                "Base under attack (threat worth {})",
                self.notes.threat
            ));
        }
        if !self.notes.step.is_empty() {
            lines.push(format!("Building: {}", self.notes.step));
        }
        lines
    }

    fn markers(&self) -> Vec<BotMarker> {
        let mut out = Vec::new();
        if let Some(t) = self.target
            && self.phase == Phase::Assault
        {
            out.push(BotMarker {
                from: self.staging,
                to: t,
                kind: MarkerKind::Attack,
            });
        }
        if self.phase == Phase::Stage
            && let Some(t) = self.target
        {
            out.push(BotMarker {
                from: self.staging,
                to: t,
                kind: MarkerKind::Gather,
            });
        }
        out
    }

    fn think(&mut self, view: &BotView<'_>, orders: &mut Vec<Command>) {
        let frame = view.frame();
        if (frame + self.offset) % THINK_EVERY != 0 {
            return;
        }
        let mut look = self.look(view);
        self.claim_mcv(&mut look);
        if self.side.is_none() {
            self.side = side_of(view);
        }
        let Some(side) = self.side else { return };
        let plan = plan(side);
        self.track_enemy(view, &look);
        let air = view
            .enemy_objects()
            .filter(|e| flies(view, e) && armed(view, e))
            .count();
        self.air_peak = self.air_peak.max(air);

        let yard = match look.yards.first() {
            Some(&(_, at)) => Some(at),
            None => None,
        };
        self.handle_mcv(view, &look, yard, orders);
        let Some(home) = yard.or((!look.buildings.is_empty()).then_some(look.center)) else {
            // Nothing left but units: they fight where they are.
            return;
        };
        if self.ore.is_empty() || frame.saturating_sub(self.ore_scan) > 1500 {
            self.scan_ore(view, home);
            self.ore_scan = frame;
        }
        let options = view.build_options();
        if yard.is_some() {
            self.build(view, &look, plan, home, &options, orders);
        }
        self.produce(view, &look, plan, &options, orders);
        self.rally(view, &look, home, orders);
        crate::sim::bot::deploy_spare_mcvs(view, look.mcv, home, THINK_EVERY, orders);
        self.scouts.run(view, home, self.crates.target(), orders);
        self.spies.run(view, orders);
        let scouts = self.scouts.ids();
        let spies = self.spies.ids();
        look.units
            .retain(|u| !scouts.contains(&u.id) && !spies.contains(&u.id));
        let walkers: Vec<(u64, (u16, u16))> = look
            .units
            .iter()
            .filter(|u| !u.flies)
            .map(|u| (u.id, u.at))
            .collect();
        let on_crates = self.crates.run(view, home, &walkers, orders);
        look.units.retain(|u| !on_crates.contains(&u.id));
        let free: Vec<(u64, (u16, u16))> = look
            .units
            .iter()
            .filter(|u| !u.flies && !self.army.contains(&u.id))
            .map(|u| (u.id, u.at))
            .collect();
        let on_drones = crate::sim::bot::fight_drones(view, THINK_EVERY, &free, orders);
        look.units.retain(|u| !on_drones.contains(&u.id));
        let disposing =
            crate::sim::bot::mastermind_overload(view, THINK_EVERY, &mut self.overload, orders);
        look.units.retain(|u| !disposing.contains(&u.id));
        let free: Vec<(u64, (u16, u16))> = look
            .units
            .iter()
            .filter(|u| !u.flies && !self.army.contains(&u.id))
            .map(|u| (u.id, u.at))
            .collect();
        let on_tech = self
            .tech
            .run(view, home, THINK_EVERY, &free, &options, orders);
        look.units.retain(|u| !on_tech.contains(&u.id));
        let free: Vec<(u64, (u16, u16))> = free
            .into_iter()
            .filter(|(id, _)| !on_tech.contains(id))
            .collect();
        let garrisoning = self.garrisons.run(view, home, THINK_EVERY, &free, orders);
        look.units.retain(|u| !garrisoning.contains(&u.id));
        let squad = self.rocketeers.run(view, home, 0, THINK_EVERY, orders);
        look.units.retain(|u| !squad.contains(&u.id));
        self.prisms.produce(view, &options, orders);
        let prisms = self.prisms.run(view, home, THINK_EVERY, orders);
        look.units.retain(|u| !prisms.contains(&u.id));
        crate::sim::bot::repair_buildings(view, orders);
        crate::sim::bot::tend_miners(view, THINK_EVERY, &mut self.miner_health, orders);
        self.slave_miners.run(view, home, THINK_EVERY, orders);
        crate::sim::bot::sell_for_miner(view, THINK_EVERY, &options, orders);
        self.supers(view, &look, orders);
        self.scouting(view, &look, home, orders);
        self.repair_units(view, &mut look, orders);
        self.hunt_miners(view, &look, home, orders);
        let threat = self.defend(view, &look, home, orders);
        self.push(view, &look, home, threat, orders);
        self.anti_air(view, &look, home, orders);
    }
}

fn side_of(view: &BotView<'_>) -> Option<Side> {
    view.own().find_map(|e| {
        let name = view.name(e.type_ref());
        let ty = view.object_type(e.type_ref())?;
        let yard = if ty.construction_yard {
            name
        } else {
            ty.deploys_into.as_deref()?
        };
        match yard {
            "GACNST" => Some(Side::Allies),
            "NACNST" => Some(Side::Soviet),
            "YACNST" => Some(Side::Yuri),
            _ => None,
        }
    })
}

fn flies(view: &BotView<'_>, e: &GameEntity) -> bool {
    e.category() == EntityCategory::Aircraft
        || view
            .object_type(e.type_ref())
            .is_some_and(|t| t.considered_aircraft)
}

/// An ore miner (the Soviet War Miner is armed, but no raid).
fn is_miner(view: &BotView<'_>, e: &GameEntity) -> bool {
    view.is_harvester(e)
        || view
            .object_type(e.type_ref())
            .is_some_and(|t| t.harvester || t.resource_gatherer || t.slaved)
}

fn armed(view: &BotView<'_>, e: &GameEntity) -> bool {
    view.object_type(e.type_ref())
        .is_some_and(|t| t.weapon_list.iter().any(Option::is_some))
}

fn worth(view: &BotView<'_>, e: &GameEntity) -> i32 {
    view.object_type(e.type_ref()).map_or(0, |t| t.cost.max(0))
}

/// The longest weapon reach (cells) of a type.
fn reach(ty: &ObjectType, view: &BotView<'_>) -> i32 {
    ty.weapon_list
        .iter()
        .flatten()
        .filter_map(|w| view.rules.weapon(w))
        .map(|w| w.range_leptons / 256)
        .max()
        .unwrap_or(0)
}

fn toward(from: (u16, u16), to: (u16, u16), dist: i32) -> (u16, u16) {
    let dx = i32::from(to.0) - i32::from(from.0);
    let dy = i32::from(to.1) - i32::from(from.1);
    let d = (dx * dx + dy * dy).isqrt();
    if d <= dist || d == 0 {
        return to;
    }
    (
        (i32::from(from.0) + dx * dist / d).max(1) as u16,
        (i32::from(from.1) + dy * dist / d).max(1) as u16,
    )
}

fn centroid(cells: impl Iterator<Item = (u16, u16)>) -> Option<(u16, u16)> {
    let (mut sx, mut sy, mut n) = (0i64, 0i64, 0i64);
    for (x, y) in cells {
        sx += i64::from(x);
        sy += i64::from(y);
        n += 1;
    }
    (n > 0).then(|| ((sx / n) as u16, (sy / n) as u16))
}

fn pick(
    view: &BotView<'_>,
    options: &[BuildOption],
    category: ProductionCategory,
    names: &[&str],
) -> Option<InternedId> {
    names.iter().find_map(|name| {
        options
            .iter()
            .find(|o| o.enabled && o.queue_category == category && view.name(o.type_id) == *name)
            .map(|o| o.type_id)
    })
}

/// Buildings of a kind being built or waiting in either strip.
fn in_progress_kind(view: &BotView<'_>, k: Kind) -> usize {
    [ProductionCategory::Building, ProductionCategory::Defense]
        .into_iter()
        .filter_map(|c| view.factory(c))
        .flat_map(|f| {
            f.object
                .iter()
                .map(|o| o.type_id)
                .chain(f.queue.iter().map(|q| q.type_id))
                .collect::<Vec<_>>()
        })
        .filter(|&t| view.object_type(t).is_some_and(|t| kind(view, t) == k))
        .count()
}

fn busy(view: &BotView<'_>, category: ProductionCategory) -> usize {
    view.factory(category)
        .map_or(0, |f| f.queue.len() + usize::from(f.object.is_some()))
}

impl Marshal {
    fn look(&self, view: &BotView<'_>) -> Look {
        let mut look = Look {
            yards: Vec::new(),
            counts: BTreeMap::new(),
            kinds: [0; 11],
            rects: Vec::new(),
            buildings: Vec::new(),
            factories: Vec::new(),
            refineries: Vec::new(),
            depots: Vec::new(),
            miners: 0,
            mcv: None,
            mcv_at: (0, 0),
            mcvs: Vec::new(),
            units: Vec::new(),
            center: (0, 0),
        };
        let p = self.side.map(plan);
        for e in view.own() {
            let Some(ty) = view.object_type(e.type_ref()) else {
                continue;
            };
            let name = view.name(e.type_ref());
            if is_structure(e) {
                let k = kind(view, ty);
                look.kinds[k as usize] += 1;
                *look.counts.entry(name.to_owned()).or_default() += 1;
                let at = cell(e);
                if k == Kind::Yard {
                    look.yards.push((e.stable_id(), at));
                }
                if k == Kind::Refinery {
                    look.refineries.push(at);
                }
                if k == Kind::Depot {
                    look.depots.push((e.stable_id(), at));
                }
                if matches!(k, Kind::Barracks | Kind::WarFactory) {
                    look.factories.push(e.stable_id());
                }
                let (w, h) = ty.foundation.dimensions();
                look.rects.push(Rect {
                    x: i32::from(at.0),
                    y: i32::from(at.1),
                    w: i32::from(w),
                    h: i32::from(h),
                    gap: gap_for(k),
                });
                look.buildings.push((e.stable_id(), at));
                continue;
            }
            if ty
                .deploys_into
                .as_deref()
                .is_some_and(|into| view.rules.object(into).is_some_and(|b| b.construction_yard))
            {
                // Which one is the bot's own: `Marshal::claim_mcv`.
                look.mcvs.push((e.stable_id(), cell(e)));
                continue;
            }
            if view.is_harvester(e) || ty.harvester || ty.resource_gatherer || ty.slaved {
                look.miners += 1;
                continue;
            }
            if ty.weapon_list.iter().all(Option::is_none) || ty.engineer {
                continue;
            }
            *look.counts.entry(name.to_owned()).or_default() += 1;
            let job = match p {
                Some(p) if p.aa_units.contains(&name) => Job::AntiAir,
                Some(p) if p.siege.contains(&name) => Job::Siege,
                Some(p) if p.dogs.contains(&name) => Job::Dog,
                _ if e.category() == EntityCategory::Infantry => Job::Soldier,
                _ if e.category() == EntityCategory::Unit => Job::Tank,
                _ => Job::Other,
            };
            look.units.push(Unit {
                id: e.stable_id(),
                at: cell(e),
                job,
                worth: ty.cost.max(0),
                moving: e.navigation.nav_com().is_some(),
                flies: flies(view, e),
                reach: reach(ty, view),
                health: view.health(e) * 100 / ty.strength.max(1),
                infantry: e.category() == EntityCategory::Infantry,
            });
        }
        // A unit still inside its factory takes no orders: one would cancel
        // the exit and leave it there.
        let rects = look.rects.clone();
        look.units
            .retain(|u| !rects.iter().any(|r| r.contains(u.at)));
        if let Some(c) = centroid(look.buildings.iter().map(|b| b.1)) {
            look.center = c;
        }
        look
    }

    /// The enemy base: the middle of the seen enemy buildings nearest us.
    fn track_enemy(&mut self, view: &BotView<'_>, look: &Look) {
        if !self.enemy_soviet {
            self.enemy_soviet = view.enemy_objects().any(|e| {
                matches!(
                    view.name(e.type_ref()),
                    "NACNST" | "NAWEAP" | "NAHAND" | "NAREFN" | "HTNK" | "ZEP"
                )
            });
        }
        let from = look.yards.first().map_or(look.center, |y| y.1);
        let nearest = view
            .enemy_objects()
            .filter(|e| is_structure(e))
            .map(cell)
            .min_by_key(|&c| (dist2(c, from), c));
        if let Some(n) = nearest {
            let near = view
                .enemy_objects()
                .filter(|e| is_structure(e))
                .map(cell)
                .filter(|&c| dist2(c, n) <= 20 * 20);
            self.enemy_base = centroid(near);
        } else if self
            .enemy_base
            .is_some_and(|b| view.explored(b.0, b.1) && dist2(b, from) > 0)
        {
            // Explored and nothing there any more.
            let gone = !view.enemy_objects().any(|e| {
                self.enemy_base
                    .is_some_and(|b| dist2(cell(e), b) <= 15 * 15)
            });
            if gone {
                self.enemy_base = None;
            }
        }
    }

    /// Where to look for the enemy: its base, else the nearest start
    /// location not yet explored.
    fn enemy_goal(&self, view: &BotView<'_>, from: (u16, u16)) -> Option<(u16, u16)> {
        if let Some(b) = self.enemy_base {
            return Some(b);
        }
        let mut starts: Vec<(u16, u16)> = view
            .start_locations()
            .into_iter()
            .filter(|&s| dist2(s, from) > 20 * 20 && !view.explored(s.0, s.1))
            .collect();
        starts.sort_by_key(|&s| (dist2(s, from), s));
        if let Some(&s) = starts.first() {
            return Some(s);
        }
        // Everything explored: any seen enemy object.
        view.enemy_objects()
            .map(cell)
            .min_by_key(|&c| (dist2(c, from), c))
    }

    /// The MCV this bot handles itself: without a yard any (it deploys), with
    /// one only the spare it built. Every other one (a crate's)
    /// `bot::deploy_spare_mcvs` deploys as a further yard.
    fn claim_mcv(&mut self, look: &mut Look) {
        if self.mcv_queued
            && let Some(&(id, _)) = look.mcvs.iter().find(|m| !self.mcvs_seen.contains(&m.0))
        {
            self.spare_mcv = Some(id);
            self.mcv_queued = false;
        }
        self.mcvs_seen = look.mcvs.iter().map(|m| m.0).collect();
        self.spare_mcv = self.spare_mcv.filter(|s| self.mcvs_seen.contains(s));
        // Jan, 2026-11-14 ("I still see mcvs standing around"): with a yard
        // the spare is no longer parked; `bot::deploy_spare_mcvs` deploys it
        // like a crate's.
        let own = look
            .yards
            .is_empty()
            .then(|| {
                look.mcvs
                    .iter()
                    .find(|m| Some(m.0) == self.spare_mcv)
                    .or(look.mcvs.first())
            })
            .flatten();
        if let Some(&(id, at)) = own {
            look.mcv = Some(id);
            look.mcv_at = at;
        }
    }

    fn handle_mcv(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        yard: Option<(u16, u16)>,
        orders: &mut Vec<Command>,
    ) {
        let frame = view.frame();
        let Some(mcv_id) = look.mcv else {
            // No MCV: a lost yard, or the spare (needs a depot) once the base
            // stands.
            let minutes = frame / MINUTE;
            let spare = yard.is_some()
                && look.yards.len() < 2
                && look.mcvs.is_empty()
                && minutes >= knob("SPARE_MIN", 4) as u32
                && view.credits() > knob("SPARE_CASH", 800);
            if (yard.is_none() || spare)
                && look.has(Kind::WarFactory) > 0
                && frame.saturating_sub(self.last_mcv_order) > 300
            {
                let building = view.factory(ProductionCategory::Vehicle).is_some_and(|f| {
                    f.object
                        .iter()
                        .map(|o| o.type_id)
                        .chain(f.queue.iter().map(|q| q.type_id))
                        .any(|t| {
                            view.object_type(t)
                                .is_some_and(|t| t.deploys_into.is_some())
                        })
                });
                let options = view.build_options();
                if !building
                    && let Some(o) = options.iter().find(|o| {
                        o.enabled
                            && o.queue_category == ProductionCategory::Vehicle
                            && view.object_type(o.type_id).is_some_and(|t| {
                                t.deploys_into.as_deref().is_some_and(|into| {
                                    view.rules.object(into).is_some_and(|b| b.construction_yard)
                                })
                            })
                    })
                {
                    self.last_mcv_order = frame;
                    self.mcv_queued = true;
                    orders.push(Command::QueueProduction { type_id: o.type_id });
                }
            }
            return;
        };
        if frame.saturating_sub(self.last_mcv_order) < 75 {
            return;
        }
        self.last_mcv_order = frame;
        let at = look.mcv_at;
        if let Some(yard) = yard {
            // The spare parks behind the base, away from the enemy, and
            // deploys only once the yard is gone.
            let enemy = self.enemy_goal(view, yard).unwrap_or(yard);
            let away = |a: u16, e: u16| -> u16 {
                let d = (i32::from(a) - i32::from(e)).signum() * knob("PARK", 10);
                (i32::from(a) + d).clamp(2, 500) as u16
            };
            let park = (away(yard.0, enemy.0), away(yard.1, enemy.1));
            if dist2(at, park) > 25 {
                orders.push(Command::Move {
                    entity_id: mcv_id,
                    target_rx: park.0,
                    target_ry: park.1,
                });
            }
            return;
        }
        // No yard: deploy, under no armed aircraft.
        let flyer = view
            .enemy_objects()
            .filter(|e| flies(view, e) && armed(view, e))
            .map(cell)
            .filter(|&c| dist2(c, at) <= 14 * 14)
            .min_by_key(|&c| dist2(c, at));
        if let Some(f) = flyer {
            let away = |a: u16, b: u16| -> u16 {
                (i32::from(a) + (i32::from(a) - i32::from(b)).signum() * 10).max(2) as u16
            };
            orders.push(Command::Move {
                entity_id: mcv_id,
                target_rx: away(at.0, f.0),
                target_ry: away(at.1, f.1),
            });
            return;
        }
        self.deploy_tries += 1;
        let mcv = view.own().find(|e| e.stable_id() == mcv_id);
        let moving = mcv.is_some_and(|m| m.navigation.nav_com().is_some());
        if moving && self.deploy_tries % 4 != 0 {
            orders.push(Command::Stop { entity_id: mcv_id });
        } else if self.deploy_tries % 3 == 0 {
            let d = (2 + self.deploy_tries / 3).min(8) as i32;
            let dx = self.rng.below((2 * d + 1) as u32) as i32 - d;
            let dy = self.rng.below((2 * d + 1) as u32) as i32 - d;
            orders.push(Command::Move {
                entity_id: mcv_id,
                target_rx: (i32::from(at.0) + dx).max(2) as u16,
                target_ry: (i32::from(at.1) + dy).max(2) as u16,
            });
        } else {
            orders.push(Command::DeployMcv { entity_id: mcv_id });
        }
    }

    fn scan_ore(&mut self, view: &BotView<'_>, home: (u16, u16)) {
        let (mw, mh) = view.map_size();
        let mut ore = Vec::new();
        let r = 32i32;
        for y in (i32::from(home.1) - r..=i32::from(home.1) + r).step_by(2) {
            for x in (i32::from(home.0) - r..=i32::from(home.0) + r).step_by(2) {
                if x < 1 || y < 1 || x >= i32::from(mw) || y >= i32::from(mh) {
                    continue;
                }
                if view.has_ore(x as u16, y as u16) {
                    ore.push((x as u16, y as u16));
                }
            }
        }
        ore.sort_by_key(|&c| (dist2(c, home), c));
        ore.truncate(400);
        self.ore = ore;
    }

    // ---------------------------------------------------------------- base

    fn build(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        plan: &Plan,
        home: (u16, u16),
        options: &[BuildOption],
        orders: &mut Vec<Command>,
    ) {
        for (strip, category) in [ProductionCategory::Building, ProductionCategory::Defense]
            .into_iter()
            .enumerate()
        {
            let factory = view.factory(category);
            let enemy = self.enemy_goal(view, home).unwrap_or(home);
            if let Some(done) = factory.as_ref().and_then(|f| f.complete_object()) {
                if view.object_type(done.type_id).is_some_and(|t| t.wall) {
                    // A wall segment: in front of a defense (`bot::wall_site`).
                    orders.push(
                        match crate::sim::bot::wall_site(view, done.type_id, enemy) {
                            Some((rx, ry)) => Command::PlaceReadyBuilding {
                                type_id: done.type_id,
                                rx,
                                ry,
                            },
                            None => {
                                // No site: cancelled, and no walls for 2 minutes.
                                self.no_site.push((done.type_id, view.frame() + 2 * MINUTE));
                                Command::CancelProductionByType {
                                    type_id: done.type_id,
                                    all: true,
                                }
                            }
                        },
                    );
                    continue;
                }
                self.place(view, look, plan, done.type_id, home, strip, orders);
                continue;
            }
            let idle = factory.is_none_or(|f| f.object.is_none() && f.queue.is_empty());
            if !idle {
                continue;
            }
            // Walls in front of the defenses: first while money is to spare,
            // else when nothing else is due.
            let wall = (category == ProductionCategory::Defense && knob("WALLS", 1) == 1)
                .then(|| crate::sim::bot::wall_to_build(view, options))
                .flatten()
                .filter(|&wall| self.sited(view, wall));
            if let Some(wall) = wall.filter(|_| view.credits() >= 2000) {
                orders.push(Command::QueueProduction { type_id: wall });
            } else if let Some(next) = self.next_building(view, look, plan, options, category) {
                self.notes.step = view.name(next).to_owned();
                orders.push(Command::QueueProduction { type_id: next });
            } else if let Some(wall) = wall {
                orders.push(Command::QueueProduction { type_id: wall });
            }
        }
    }

    fn sited(&self, view: &BotView<'_>, type_id: InternedId) -> bool {
        !self
            .no_site
            .iter()
            .any(|&(t, until)| t == type_id && view.frame() < until)
    }

    fn next_building(
        &self,
        view: &BotView<'_>,
        look: &Look,
        plan: &Plan,
        options: &[BuildOption],
        category: ProductionCategory,
    ) -> Option<InternedId> {
        let available = |name: &str| {
            options
                .iter()
                .find(|o| {
                    o.enabled
                        && o.queue_category == category
                        && view.name(o.type_id) == name
                        && self.sited(view, o.type_id)
                })
                .map(|o| o.type_id)
        };
        let of_kind = |k: Kind| {
            options
                .iter()
                .filter(|o| o.enabled && o.queue_category == category)
                .filter(|o| self.sited(view, o.type_id))
                .filter_map(|o| Some((o, view.object_type(o.type_id)?)))
                .filter(|(_, t)| kind(view, t) == k && !t.naval)
                .max_by_key(|(o, t)| (t.power, -o.cost))
                .map(|(o, _)| o.type_id)
        };
        let (output, drain) = view.power();
        let minutes = view.frame() / MINUTE;
        let credits = view.credits();
        // Power first whenever the margin is thin.
        if category == ProductionCategory::Building
            && output - drain < 40 + 30 * look.has(Kind::WarFactory) as i32 + 10 * minutes as i32
            && let Some(p) = of_kind(Kind::Power)
        {
            return Some(p);
        }
        // Anti-air ahead of the order once aircraft come (Kirovs end the
        // yard), and before a Soviet enemy's lab opens them.
        if category == ProductionCategory::Defense {
            let aa: usize = plan.anti_air.iter().map(|n| look.count(n)).sum();
            let mut aa_want =
                knob("AA_BASE", 1) as usize + knob("AA_PER", 1) as usize * self.air_peak;
            if self.enemy_soviet && minutes >= knob("AA_SOVIET_MIN", 6) as u32 {
                aa_want = aa_want.max(knob("AA_SOVIET", 3) as usize);
            }
            if aa < aa_want.min(knob("AA_MAX", 6) as usize)
                && minutes >= 3
                && let Some(t) = plan.anti_air.iter().find_map(|n| available(n))
            {
                return Some(t);
            }
        }
        // Economy ahead of the rest of the opening once the first
        // refineries stand: income is what the stock AI's bank outweighs.
        let refs = look.refineries.len() as i32;
        let want_refs =
            (knob("REFS", 4) + minutes as i32 / knob("REF_EVERY", 3)).min(knob("REFS_MAX", 8));
        // Rich, the opening goes on instead (a Kaliforn game banked $65k
        // building refinery after refinery, never Air Force Command or lab).
        if category == ProductionCategory::Building
            && minutes >= knob("ECO_MIN", 3) as u32
            && refs < want_refs
            && credits < knob("ECO_CASH", 5000)
            && !self.ore.is_empty()
            && in_progress_kind(view, Kind::Refinery) == 0
            && let Some(r) = of_kind(Kind::Refinery)
        {
            return Some(r);
        }
        // The opening, strictly in order: a strip waits while an earlier
        // item of the other strip is still to be built; an item not
        // buildable now is skipped.
        let in_progress = |name: &str| {
            [ProductionCategory::Building, ProductionCategory::Defense]
                .into_iter()
                .filter_map(|c| view.factory(c))
                .map(|f| {
                    f.object
                        .iter()
                        .map(|o| o.type_id)
                        .chain(f.queue.iter().map(|q| q.type_id))
                        .filter(|&t| view.name(t) == name)
                        .count()
                })
                .sum::<usize>()
        };
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for &listed in plan.order {
            let n = seen.entry(listed).or_default();
            *n += 1;
            // A country's own version of a plan building (Americans build
            // AMRADR, `[GAAIRC] ForbiddenHouses=Americans`: they never had
            // radar, lab or Rocketeers).
            let alts: &[&str] = match listed {
                "GAAIRC" => &["GAAIRC", "AMRADR"],
                _ => std::slice::from_ref(&listed),
            };
            let built: usize = alts.iter().map(|a| look.count(a) + in_progress(a)).sum();
            if built >= *n {
                continue;
            }
            let Some(name) = alts.iter().copied().find(|a| {
                options
                    .iter()
                    .any(|o| o.enabled && view.name(o.type_id) == *a)
            }) else {
                continue;
            };
            let Some(ty) = view.rules.object(name) else {
                continue;
            };
            // A refinery needs ore near enough.
            if kind(view, ty) == Kind::Refinery
                && self.ore.is_empty()
                && !look.refineries.is_empty()
            {
                continue;
            }
            let Some(strip) = options
                .iter()
                .find(|o| o.enabled && view.name(o.type_id) == name && self.sited(view, o.type_id))
                .map(|o| o.queue_category)
            else {
                continue;
            };
            if strip != category {
                return None;
            }
            return available(name);
        }
        // The macro loop.
        if category == ProductionCategory::Building {
            if refs < want_refs
                && !self.ore.is_empty()
                && credits > 800
                && let Some(r) = of_kind(Kind::Refinery)
            {
                return Some(r);
            }
            if look.has(Kind::WarFactory) < knob("WFS", 3) as usize
                && minutes >= 8
                && credits > 2500
                && let Some(w) = of_kind(Kind::WarFactory)
            {
                return Some(w);
            }
            if look.has(Kind::Depot) == 0
                && minutes >= 6
                && let Some(d) = of_kind(Kind::Depot)
            {
                return Some(d);
            }
            if look.has(Kind::Lab) == 0
                && minutes >= 7
                && let Some(l) = of_kind(Kind::Lab)
            {
                return Some(l);
            }
            return None;
        }
        // Defences: anti-air for the most aircraft seen, towers with time,
        // superweapons when rich.
        let towers: usize = plan.towers.iter().map(|n| look.count(n)).sum();
        let towers_want = (2 + minutes as usize / knob("TOWER_EVERY", 4) as usize).min(8);
        if towers < towers_want
            && credits > 1200
            && let Some(t) = plan.towers.iter().find_map(|n| available(n))
        {
            return Some(t);
        }
        // Every superweapon of the side (Jan, 2026-11-14: "build and use
        // multiple superweapons when the game rules allow it"), the
        // offensive one first; rich, a second of each, so losing one
        // building does not lose the weapon. The options list leaves out
        // what BuildLimit (or "One of each") forbids.
        let copies = if credits > 8000 && minutes >= 20 {
            2
        } else {
            1
        };
        if credits > 3000
            && let Some(t) = plan
                .supers
                .iter()
                .filter(|n| look.count(n) < copies)
                .find_map(|n| available(n))
        {
            return Some(t);
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        plan: &Plan,
        type_id: InternedId,
        home: (u16, u16),
        strip: usize,
        orders: &mut Vec<Command>,
    ) {
        if let Some((rx, ry)) = self.site(view, look, plan, type_id, home) {
            self.place_fails[strip] = 0;
            orders.push(Command::PlaceReadyBuilding { type_id, rx, ry });
            return;
        }
        self.place_fails[strip] += 1;
        if self.place_fails[strip] >= 8 {
            self.place_fails[strip] = 0;
            let frame = view.frame();
            self.no_site.retain(|&(_, until)| until > frame);
            self.no_site.push((type_id, frame + MINUTE * 2));
            if std::env::var_os("VERA_BOT_DEBUG").is_some() {
                eprintln!("no site f{frame} {}", view.name(type_id));
            }
            orders.push(Command::CancelProductionByType {
                type_id,
                all: false,
            });
        }
    }

    fn site(
        &self,
        view: &BotView<'_>,
        look: &Look,
        plan: &Plan,
        type_id: InternedId,
        home: (u16, u16),
    ) -> Option<(u16, u16)> {
        let name = view.name(type_id);
        let ty = view.object_type(type_id)?;
        let k = kind(view, ty);
        let (w, h) = ty.foundation.dimensions();
        let enemy = self.enemy_goal(view, home).unwrap_or(home);
        let anchor = match k {
            Kind::Refinery => {
                // Nearest the closest ore no refinery serves yet.
                let serve = 9 * 9;
                self.ore
                    .iter()
                    .copied()
                    .find(|&o| look.refineries.iter().all(|&r| dist2(r, o) > serve))
                    .or_else(|| self.ore.first().copied())
                    .map(|o| toward(o, home, 3))
                    .unwrap_or(home)
            }
            Kind::Defense if plan.anti_infantry.contains(&name) && look.count(name) == 0 => home,
            Kind::Defense if plan.anti_air.contains(&name) => {
                // Spread around the yard, a little toward the enemy.
                let n = plan.anti_air.iter().map(|n| look.count(n)).sum::<usize>() as i32;
                let side = [(4, 0), (0, 4), (-4, 0), (0, -4), (3, 3), (-3, -3)];
                let (dx, dy) = side[(n as usize) % side.len()];
                let f = toward(home, enemy, knob("AA_OUT", 5));
                (
                    (i32::from(f.0) + dx).max(2) as u16,
                    (i32::from(f.1) + dy).max(2) as u16,
                )
            }
            Kind::Defense => {
                // Towers in front of the base, toward the enemy.
                toward(home, enemy, knob("TOWER_OUT", 8))
            }
            Kind::Super => {
                // Behind the yard.
                let d = toward(home, enemy, 6);
                (
                    (2 * i32::from(home.0) - i32::from(d.0)).max(2) as u16,
                    (2 * i32::from(home.1) - i32::from(d.1)).max(2) as u16,
                )
            }
            _ => home,
        };
        let gap = gap_for(k);
        let (mw, mh) = view.map_size();
        for anchor in [anchor, home, look.center] {
            let mut best: Option<((u16, u16), i32)> = None;
            for radius in 0i32..20 {
                if best.is_some() && radius > 2 {
                    break;
                }
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs().max(dy.abs()) != radius {
                            continue;
                        }
                        let (x, y) = (i32::from(anchor.0) + dx, i32::from(anchor.1) + dy);
                        if x < 2
                            || y < 2
                            || x + i32::from(w) + 2 > i32::from(mw)
                            || y + i32::from(h) + 2 > i32::from(mh)
                        {
                            continue;
                        }
                        let rect = Rect {
                            x,
                            y,
                            w: i32::from(w),
                            h: i32::from(h),
                            gap,
                        };
                        if look.rects.iter().any(|o| rect.overlaps(o)) {
                            continue;
                        }
                        let score = dx * dx + dy * dy;
                        if best.is_some_and(|(_, s)| s <= score) {
                            continue;
                        }
                        if view.can_place(name, x as u16, y as u16) {
                            best = Some(((x as u16, y as u16), score));
                        }
                    }
                }
            }
            if let Some((c, _)) = best {
                return Some(c);
            }
        }
        None
    }

    // ---------------------------------------------------------------- units

    fn produce(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        plan: &Plan,
        options: &[BuildOption],
        orders: &mut Vec<Command>,
    ) {
        let minutes = (view.frame() / MINUTE) as usize;
        let credits = view.credits();
        if busy(view, ProductionCategory::Vehicle) < 2 && look.has(Kind::WarFactory) > 0 {
            let refs = look.refineries.len();
            // Two miners a refinery (it comes with one): the stock AI banks
            // five times our money, so the economy has to outgrow it.
            let want_miners = if minutes < knob("MINER_MIN", 0) as usize {
                refs + refs / 2
            } else {
                refs * 2
            }
            .min(knob("MINERS_MAX", 16) as usize);
            let miner = options.iter().find(|o| {
                o.enabled
                    && o.queue_category == ProductionCategory::Vehicle
                    && view
                        .object_type(o.type_id)
                        .is_some_and(|t| t.harvester && t.deploys_into.is_none())
            });
            let pick_v = |names: &[&str]| pick(view, options, ProductionCategory::Vehicle, names);
            let next =
                if look.miners < want_miners && miner.is_some() && self.side != Some(Side::Yuri) {
                    miner.map(|o| o.type_id)
                } else {
                    let count = |job: Job| look.units.iter().filter(|u| u.job == job).count();
                    let tanks = count(Job::Tank);
                    let aa = count(Job::AntiAir);
                    let siege = count(Job::Siege);
                    let total = tanks + aa + siege;
                    let aa_want = (total * knob("AA_PCT", 25) as usize / 100)
                        .max((knob("AA_UNITS_PER", 1) as usize * self.air_peak).min(knob(
                            "AA_UNITS_MAX",
                            6,
                        )
                            as usize))
                        .max(usize::from(minutes >= 3) * 2);
                    let siege_want = total * knob("SIEGE_PCT", 25) as usize / 100;
                    if aa < aa_want
                        && let Some(t) = pick_v(plan.aa_units)
                    {
                        Some(t)
                    } else if siege < siege_want
                        && let Some(t) = pick_v(plan.siege)
                    {
                        Some(t)
                    } else {
                        self.vehicles_built += 1;
                        let heavy = self.vehicles_built % 2 == 0;
                        let hunt =
                            minutes >= 4 && self.rng.below(100) < knob("HUNT_PCT", 30) as u32;
                        (if hunt { pick_v(plan.hunters) } else { None })
                            .or_else(|| if heavy { pick_v(plan.heavy) } else { None })
                            .or_else(|| pick_v(plan.tanks))
                            .or_else(|| pick_v(plan.siege))
                    }
                };
            if let Some(t) = next {
                orders.push(Command::QueueProduction { type_id: t });
            }
        }
        if busy(view, ProductionCategory::Infantry) == 0
            && look.has(Kind::Barracks) > 0
            && !self.scouts.produce(view, options, orders)
            && !self.spies.produce(view, options, orders)
            && !self.rocketeers.produce(view, options, 0, orders)
        {
            let dogs = plan
                .dogs
                .iter()
                .map(|n| look.count(n))
                .sum::<usize>()
                .saturating_sub(self.scouts.dogs(view));
            let soldiers: usize = plan.soldiers.iter().map(|n| look.count(n)).sum();
            // Plus what the garrisons can take (Jan, 2026-11-14: "garrison
            // more and more buildings").
            let soldiers_want = (knob("SOLDIERS", 4) as usize + minutes / 2).min(14)
                + self.garrisons.wanted().min(8);
            let pick_i = |names: &[&str]| pick(view, options, ProductionCategory::Infantry, names);
            let next = if dogs < knob("DOGS", 2) as usize {
                pick_i(plan.dogs)
            } else if soldiers < soldiers_want && (credits > 600 || minutes < 3) {
                pick_i(plan.soldiers)
            } else {
                None
            };
            if let Some(t) = next {
                orders.push(Command::QueueProduction { type_id: t });
            }
        }
    }

    /// Factories send what they build in front of the base.
    fn rally(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        orders: &mut Vec<Command>,
    ) {
        self.rally_set.retain(|id| look.factories.contains(id));
        let fresh: Vec<u64> = look
            .factories
            .iter()
            .copied()
            .filter(|id| !self.rally_set.contains(id))
            .collect();
        if fresh.is_empty() {
            return;
        }
        let point = self.gather_point(view, home);
        self.rally_set.extend(fresh.iter().copied());
        orders.push(Command::SetRally {
            rx: point.0,
            ry: point.1,
            producer_ids: fresh,
        });
    }

    fn gather_point(&self, view: &BotView<'_>, home: (u16, u16)) -> (u16, u16) {
        let enemy = self.enemy_goal(view, home).unwrap_or(home);
        toward(home, enemy, knob("GATHER_OUT", 5))
    }

    fn supers(&mut self, view: &BotView<'_>, look: &Look, orders: &mut Vec<Command>) {
        let Some(supers) = view.super_weapons() else {
            return;
        };
        for (type_id, sw) in supers {
            if !sw.is_active() || !sw.is_ready() || sw.is_suspended() {
                continue;
            }
            let Some(k) = view.rules.super_weapon(view.name(*type_id)).map(|t| t.kind) else {
                continue;
            };
            let target = match k {
                SuperWeaponKind::MultiMissile
                | SuperWeaponKind::LightningStorm
                | SuperWeaponKind::PsychicDominator => self.strike_target(view),
                // Paratroopers garrison neutral buildings while there are
                // empty ones (Jan, 2026-11-14), else they join the strike.
                SuperWeaponKind::ParaDrop | SuperWeaponKind::AmerParaDrop => {
                    let home = look.yards.first().map_or((0, 0), |y| y.1);
                    self.garrisons
                        .paradrop_target(view, home)
                        .or_else(|| self.strike_target(view))
                }
                SuperWeaponKind::IronCurtain | SuperWeaponKind::ForceShield => {
                    // Jan, 2026-11-14: "gather nine units, make sure to hit
                    // all of them. in front of the enemy base so they are
                    // invulnerable when attacking". The 3x3 cells
                    // (`Range=1.4`) holding the most of the army's
                    // vehicles (the Curtain kills infantry), once that is
                    // nine or all of them, within 25 cells of the target.
                    let (at, hit, want) = self.curtain_window(look);
                    let front = self
                        .target
                        .is_none_or(|t| at.is_some_and(|at| dist2(at, t) <= 25 * 25));
                    if matches!(self.phase, Phase::Stage | Phase::Assault)
                        && front
                        && want >= 3
                        && hit >= want
                    {
                        at
                    } else {
                        None
                    }
                }
                SuperWeaponKind::GeneticConverter => view
                    .enemy_objects()
                    .filter(|e| e.category() == EntityCategory::Infantry)
                    .map(cell)
                    .next(),
                // The Chronosphere picks up the army's middle while it goes
                // in; the warp it readies (`ChronoWarp`) puts it down a few
                // cells short of the enemy's yard, on open ground.
                SuperWeaponKind::ChronoSphere if self.phase == Phase::Assault => centroid(
                    look.units
                        .iter()
                        .filter(|u| self.army.contains(&u.id))
                        .map(|u| u.at),
                ),
                SuperWeaponKind::ChronoWarp => {
                    let home = look.yards.first().map_or((0, 0), |y| y.1);
                    self.strike_target(view).map(|at| toward(at, home, 5))
                }
                _ => None,
            };
            if let Some(at) = target {
                orders.push(Command::LaunchSuperWeapon {
                    sw_type_id: *type_id,
                    target_rx: at.0,
                    target_ry: at.1,
                });
            }
        }
    }

    /// The army's vehicles: the 3x3 cells holding the most of them (its
    /// middle), how many it holds, and how many it should hold before an
    /// Iron Curtain (nine, or every vehicle of a smaller army).
    fn curtain_window(&self, look: &Look) -> (Option<(u16, u16)>, usize, usize) {
        let cells: Vec<(u16, u16)> = look
            .units
            .iter()
            .filter(|u| self.army.contains(&u.id) && !u.infantry && !u.flies)
            .map(|u| u.at)
            .collect();
        let best = cells
            .iter()
            .map(|&c| {
                let n = cells
                    .iter()
                    .filter(|o| o.0.abs_diff(c.0) <= 1 && o.1.abs_diff(c.1) <= 1)
                    .count();
                (n, std::cmp::Reverse(c))
            })
            .max();
        let want = cells.len().min(9);
        match best {
            Some((n, std::cmp::Reverse(c))) => (Some(c), n, want),
            None => (None, 0, want),
        }
    }

    /// Whether a ready Iron Curtain (or Force Shield) waits for the army.
    fn curtain_ready(&self, view: &BotView<'_>) -> bool {
        view.super_weapons().is_some_and(|supers| {
            supers.iter().any(|(type_id, sw)| {
                sw.is_active()
                    && sw.is_ready()
                    && !sw.is_suspended()
                    && view
                        .rules
                        .super_weapon(view.name(*type_id))
                        .is_some_and(|t| {
                            matches!(
                                t.kind,
                                SuperWeaponKind::IronCurtain | SuperWeaponKind::ForceShield
                            )
                        })
            })
        })
    }

    /// An enemy Construction Yard seen, else a factory, else any building.
    fn strike_target(&self, view: &BotView<'_>) -> Option<(u16, u16)> {
        view.enemy_objects()
            .filter(|e| is_structure(e))
            .filter_map(|e| {
                let t = view.object_type(e.type_ref())?;
                let rank = match kind(view, t) {
                    Kind::Yard => 0,
                    Kind::Super => 1,
                    Kind::WarFactory => 2,
                    Kind::Lab | Kind::Barracks => 3,
                    _ => 4,
                };
                let (w, h) = t.foundation.dimensions();
                let at = cell(e);
                Some((rank, e.stable_id(), (at.0 + w / 2, at.1 + h / 2)))
            })
            .min()
            .map(|(_, _, at)| at)
    }

    fn scouting(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        orders: &mut Vec<Command>,
    ) {
        if self.enemy_base.is_some() {
            return;
        }
        let alive = self
            .scout
            .is_some_and(|id| look.units.iter().any(|u| u.id == id));
        if !alive {
            self.scout = look
                .units
                .iter()
                .filter(|u| matches!(u.job, Job::Dog | Job::Tank) && !u.flies)
                .min_by_key(|u| (u.job != Job::Dog, u.worth, u.id))
                .map(|u| u.id);
        }
        let Some(id) = self.scout else { return };
        let Some(goal) = self.enemy_goal(view, home) else {
            return;
        };
        self.order_move(view, id, goal, false, orders);
    }

    /// Orders a unit to `goal` unless it already is on its way there.
    fn order_move(
        &mut self,
        view: &BotView<'_>,
        id: u64,
        goal: (u16, u16),
        attack: bool,
        orders: &mut Vec<Command>,
    ) {
        let frame = view.frame();
        if let Some(&(g, at)) = self.ordered.get(&id)
            && dist2(g, goal) <= 4
            && frame.saturating_sub(at) < 300
        {
            return;
        }
        self.ordered.insert(id, (goal, frame));
        if attack {
            orders.push(Command::AttackMove {
                entity_id: id,
                target: None,
                destination: Some(TargetKind::Cell(goal.0, goal.1)),
            });
        } else {
            orders.push(Command::Move {
                entity_id: id,
                target_rx: goal.0,
                target_ry: goal.1,
            });
        }
    }

    /// Two tanks go after enemy miners, as players raid them: the stock AI's
    /// ore is worth double (`AIVirtualPurifiers`). Jan, 2026-11-14: "always
    /// harass enemy harvesters when they are undefended! don't lose units
    /// doing it": the nearest seen miner within `HUNT_R` that no other
    /// seen enemy covers, by a way outside their reach (`bot::hold_back`
    /// pulls the hunters out when that changes).
    fn hunt_miners(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        orders: &mut Vec<Command>,
    ) {
        self.hunters
            .retain(|id| look.units.iter().any(|u| u.id == *id) && !self.army.contains(id));
        let range = knob("HUNT_R", 60).pow(2);
        let guards = crate::sim::bot::chores::Danger::seen_but(view, 2, |e| is_miner(view, e));
        let from = centroid(
            look.units
                .iter()
                .filter(|u| self.hunters.contains(&u.id))
                .map(|u| u.at),
        )
        .unwrap_or(home);
        let Some(miner) = view
            .enemy_objects()
            .filter(|e| is_miner(view, e) && !flies(view, e))
            .filter(|e| dist2(cell(e), home) <= range)
            .filter(|e| !guards.at(cell(e)) && !guards.on_way(from, cell(e)))
            .min_by_key(|e| (dist2(cell(e), home), e.stable_id()))
        else {
            self.hunters.clear();
            return;
        };
        let at = cell(miner);
        let want = knob("HUNTERS", 2) as usize;
        if self.hunters.len() < want {
            let mut free: Vec<&Unit> = look
                .units
                .iter()
                .filter(|u| u.job == Job::Tank && !u.flies)
                .filter(|u| {
                    !self.army.contains(&u.id)
                        && !self.hunters.contains(&u.id)
                        && Some(u.id) != self.scout
                })
                .collect();
            free.sort_by_key(|u| (dist2(u.at, at), u.id));
            for u in free.into_iter().take(want - self.hunters.len()) {
                self.hunters.push(u.id);
            }
        }
        let target = miner.stable_id();
        for id in self.hunters.clone() {
            self.attack_order(view, id, target, at, orders);
        }
    }

    /// Everything at home meets enemies near the base. Returns the worth of
    /// the raid.
    fn defend(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        orders: &mut Vec<Command>,
    ) -> i32 {
        let alarm = knob("ALARM", 14).pow(2);
        let raiders: Vec<&GameEntity> = view
            .enemy_objects()
            .filter(|e| {
                !is_structure(e)
                    && !is_miner(view, e)
                    && (armed(view, e)
                        || view
                            .object_type(e.type_ref())
                            .is_some_and(|t| t.engineer || t.passengers > 0))
            })
            .filter(|e| {
                let c = cell(e);
                look.buildings.iter().any(|b| dist2(b.1, c) <= alarm)
            })
            .collect();
        let ground: Vec<&GameEntity> = raiders
            .iter()
            .copied()
            .filter(|e| !flies(view, e))
            .collect();
        let threat: i32 = raiders.iter().map(|e| worth(view, e)).sum();
        self.notes.threat = threat;
        self.ordered
            .retain(|id, _| look.units.iter().any(|u| u.id == *id));
        // Engineers and transports first: the nearest two units each.
        let mut busy: Vec<u64> = Vec::new();
        for e in &ground {
            let Some(t) = view.object_type(e.type_ref()) else {
                continue;
            };
            if !(t.engineer || t.passengers > 0) {
                continue;
            }
            let c = cell(e);
            let mut near: Vec<&Unit> = look
                .units
                .iter()
                .filter(|u| !u.flies && !busy.contains(&u.id) && !self.army.contains(&u.id))
                .filter(|u| dist2(u.at, c) <= 25 * 25)
                .collect();
            near.sort_by_key(|u| (dist2(u.at, c), u.id));
            for u in near.into_iter().take(2) {
                busy.push(u.id);
                orders.push(Command::Attack {
                    attacker_id: u.id,
                    target_id: e.stable_id(),
                });
            }
        }
        // The rest: the home units go for the raid nearest the yard.
        let Some(spot) = ground
            .iter()
            .map(|e| cell(e))
            .min_by_key(|&c| (dist2(c, home), c))
        else {
            // Home guards stand by the yard; the rest gathers (push).
            for u in look
                .units
                .iter()
                .filter(|u| matches!(u.job, Job::Dog | Job::Soldier))
            {
                if u.moving || dist2(u.at, home) <= 6 * 6 {
                    continue;
                }
                let goal = toward(home, self.gather_point(view, home), 3);
                self.order_move(view, u.id, goal, true, orders);
            }
            return threat;
        };
        // A raid bigger than the home army calls the push back.
        let home_worth: i32 = look
            .units
            .iter()
            .filter(|u| !self.army.contains(&u.id))
            .map(|u| u.worth)
            .sum();
        if self.phase != Phase::Gather && threat > home_worth + knob("RECALL", 2000) {
            self.phase = Phase::Gather;
            self.phase_since = view.frame();
            self.army.clear();
        }
        for u in look.units.iter() {
            if busy.contains(&u.id)
                || self.army.contains(&u.id)
                || self.hunters.contains(&u.id)
                || u.flies
            {
                continue;
            }
            if dist2(u.at, spot) > 40 * 40 {
                continue;
            }
            self.order_move(view, u.id, spot, true, orders);
        }
        threat
    }

    fn push_worth(&self) -> i32 {
        (knob("PUSH", 10000) + self.pushes as i32 * knob("PUSH_STEP", 2000))
            .min(knob("PUSH_MAX", 18000))
    }

    /// Gather, stage, assault, fall back.
    fn push(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        threat: i32,
        orders: &mut Vec<Command>,
    ) {
        let frame = view.frame();
        let minutes = frame / MINUTE;
        let field = |u: &&Unit| matches!(u.job, Job::Tank | Job::AntiAir | Job::Siege) && !u.flies;
        self.army
            .retain(|id| look.units.iter().any(|u| u.id == *id));
        let gather = self.gather_point(view, home);
        let home_units: Vec<Unit> = look
            .units
            .iter()
            .filter(field)
            .filter(|u| {
                !self.army.contains(&u.id)
                    && !self.hunters.contains(&u.id)
                    && Some(u.id) != self.scout
            })
            .copied()
            .collect();
        // Anti-air vehicles: some stay home against aircraft.
        let keep_aa = if self.air_peak > 0 || minutes >= 5 {
            self.air_peak.clamp(2, 6)
        } else {
            0
        };
        let mut aa_kept = 0;
        let mut available: Vec<Unit> = Vec::new();
        for u in home_units {
            if u.job == Job::AntiAir && aa_kept < keep_aa {
                aa_kept += 1;
                if threat == 0
                    && !u.moving
                    && dist2(u.at, home) > 5 * 5
                    && !self.aimed.contains_key(&u.id)
                {
                    self.order_move(view, u.id, toward(home, gather, 2), true, orders);
                }
                continue;
            }
            available.push(u);
        }
        let home_worth: i32 = available.iter().map(|u| u.worth).sum();
        self.notes.home_worth = home_worth;
        let army_worth: i32 = look
            .units
            .iter()
            .filter(|u| self.army.contains(&u.id))
            .map(|u| u.worth)
            .sum();
        self.notes.army_worth = army_worth;

        match self.phase {
            Phase::Gather => {
                if threat == 0 {
                    for u in &available {
                        if !u.moving
                            && dist2(u.at, gather) > 4 * 4
                            && !self.aimed.contains_key(&u.id)
                        {
                            self.order_move(view, u.id, gather, true, orders);
                        }
                    }
                }
                let ready = home_worth >= self.push_worth()
                    && minutes >= knob("FIRST_PUSH_MIN", 5) as u32
                    || home_worth >= knob("PUSH_MAX", 18000) + 4000;
                if ready
                    && threat == 0
                    && let Some(goal) = self.enemy_goal(view, home)
                {
                    self.army = available.iter().map(|u| u.id).collect();
                    self.launch_worth = home_worth;
                    self.pushes += 1;
                    self.target = Some(goal);
                    let out = knob("STAGE_OUT", 16);
                    self.staging = toward(goal, home, out);
                    self.phase = Phase::Stage;
                    self.phase_since = frame;
                    for u in available.iter() {
                        self.order_move(view, u.id, self.staging, true, orders);
                    }
                }
            }
            Phase::Stage | Phase::Assault => {
                if army_worth * 100 < self.launch_worth * knob("RETREAT_PCT", 50) {
                    // Fall back and gather again.
                    let army = std::mem::take(&mut self.army);
                    for id in army {
                        self.order_move(view, id, gather, false, orders);
                    }
                    self.phase = Phase::Gather;
                    self.phase_since = frame;
                    return;
                }
                // Reinforcements: what gathered at home joins once worth
                // enough.
                if threat == 0 && home_worth >= knob("REINFORCE", 3000) {
                    for u in &available {
                        self.army.push(u.id);
                    }
                }
                let army: Vec<Unit> = look
                    .units
                    .iter()
                    .filter(|u| self.army.contains(&u.id))
                    .copied()
                    .collect();
                let Some(center) = centroid(army.iter().map(|u| u.at)) else {
                    self.phase = Phase::Gather;
                    return;
                };
                if self.phase == Phase::Stage {
                    let near = army
                        .iter()
                        .filter(|u| dist2(u.at, self.staging) <= 8 * 8)
                        .map(|u| u.worth)
                        .sum::<i32>();
                    let waited = frame.saturating_sub(self.phase_since);
                    // With an Iron Curtain ready the vehicles pack onto the
                    // staging cell until its 3x3 holds nine (or all) of them;
                    // `supers` fires it there and the army goes in shielded.
                    let curtain = self.curtain_ready(view);
                    let (_, hit, want) = self.curtain_window(look);
                    let packed = !curtain || want < 3 || hit >= want;
                    if near * 100 >= army_worth * 70 && packed
                        || waited > knob("STAGE_WAIT", 1500) as u32
                    {
                        self.phase = Phase::Assault;
                        self.phase_since = frame;
                        self.ordered.retain(|id, _| !self.army.contains(id));
                    } else {
                        for u in &army {
                            let tight = if curtain && !u.infantry && !u.flies {
                                1
                            } else {
                                6
                            };
                            if dist2(u.at, self.staging) > tight * tight {
                                self.order_move(view, u.id, self.staging, true, orders);
                            }
                        }
                        return;
                    }
                }
                // Assault: the best target near the army.
                let target = self.assault_target(view, center);
                let Some((tid, tat)) = target else {
                    // Nothing seen: search.
                    if let Some(goal) = self.enemy_goal(view, center) {
                        self.target = Some(goal);
                        for u in &army {
                            self.order_move(view, u.id, goal, true, orders);
                        }
                    } else {
                        self.phase = Phase::Gather;
                    }
                    return;
                };
                self.target = Some(tat);
                for u in &army {
                    // Units far behind catch up to the army first.
                    if dist2(u.at, center) > 18 * 18 && dist2(u.at, tat) > dist2(center, tat) {
                        self.order_move(view, u.id, center, true, orders);
                        continue;
                    }
                    if u.job == Job::Siege {
                        // Long-range units shoot the nearest defence from
                        // outside its reach.
                        if let Some(d) = self.nearest_defense(view, u.at, u.reach + 3) {
                            let key = (0u16, 0u16);
                            if self
                                .ordered
                                .get(&u.id)
                                .is_none_or(|&(g, at)| g != key || frame.saturating_sub(at) > 150)
                            {
                                self.ordered.insert(u.id, (key, frame));
                                orders.push(Command::Attack {
                                    attacker_id: u.id,
                                    target_id: d,
                                });
                            }
                            continue;
                        }
                    }
                    if !u.moving
                        || self
                            .ordered
                            .get(&u.id)
                            .is_none_or(|&(g, _)| dist2(g, tat) > 9)
                    {
                        self.attack_order(view, u.id, tid, tat, orders);
                    }
                }
            }
        }
    }

    /// Badly damaged vehicles drive onto the Service Depot and take no
    /// other orders until mended, as a player sends them back.
    fn repair_units(&mut self, view: &BotView<'_>, look: &mut Look, orders: &mut Vec<Command>) {
        let low = knob("REPAIR_PCT", 45);
        self.repairing
            .retain(|id| look.units.iter().any(|u| u.id == *id && u.health < 95));
        if look.depots.is_empty() {
            self.repairing.clear();
            return;
        }
        for u in &look.units {
            if u.flies
                || u.health >= low
                || !matches!(u.job, Job::Tank | Job::AntiAir | Job::Siege)
                || self.repairing.contains(&u.id)
            {
                continue;
            }
            let Some(&(depot, _)) = look.depots.iter().min_by_key(|d| (dist2(d.1, u.at), d.0))
            else {
                continue;
            };
            self.repairing.push(u.id);
            self.army.retain(|a| *a != u.id);
            self.ordered.remove(&u.id);
            orders.push(Command::MoveToObject {
                entity_id: u.id,
                target_id: depot,
            });
        }
        let _ = view;
        let repairing = self.repairing.clone();
        look.units.retain(|u| !repairing.contains(&u.id));
    }

    /// Every anti-air vehicle near the base fires at the armed aircraft
    /// nearest the yard: Kirovs that reach it end the base.
    fn anti_air(
        &mut self,
        view: &BotView<'_>,
        look: &Look,
        home: (u16, u16),
        orders: &mut Vec<Command>,
    ) {
        let near = knob("AA_ALARM", 24).pow(2);
        let Some(flyer) = view
            .enemy_objects()
            .filter(|e| flies(view, e) && armed(view, e))
            .filter(|e| look.buildings.iter().any(|b| dist2(b.1, cell(e)) <= near))
            .min_by_key(|e| (dist2(cell(e), home), e.stable_id()))
        else {
            self.aimed.clear();
            return;
        };
        let target = flyer.stable_id();
        for u in look.units.iter().filter(|u| u.job == Job::AntiAir) {
            if self.phase == Phase::Assault && self.army.contains(&u.id) {
                continue;
            }
            if dist2(u.at, cell(flyer)) > 30 * 30 || self.aimed.get(&u.id) == Some(&target) {
                continue;
            }
            self.aimed.insert(u.id, target);
            self.ordered.remove(&u.id);
            orders.push(Command::Attack {
                attacker_id: u.id,
                target_id: target,
            });
        }
    }

    fn attack_order(
        &mut self,
        view: &BotView<'_>,
        id: u64,
        target: u64,
        at: (u16, u16),
        orders: &mut Vec<Command>,
    ) {
        let frame = view.frame();
        if let Some(&(g, when)) = self.ordered.get(&id)
            && g == at
            && frame.saturating_sub(when) < 240
        {
            return;
        }
        self.ordered.insert(id, (at, frame));
        orders.push(Command::AttackMove {
            entity_id: id,
            target: Some(TargetKind::Entity(target)),
            destination: Some(TargetKind::Cell(at.0, at.1)),
        });
    }

    /// The enemy building to go for: yards, then factories and
    /// superweapons, then the rest, nearest the army first.
    /// What the army fires at near `from` (Jan, 2026-11-14: "take down
    /// enemy damage dealers asap. start with static defenses by targetting
    /// power plants, when power is low, continue with high dps (vs your
    /// units) enemy units, then low dps, then focus down labs"): the power
    /// plants of a House whose powered defences (`Powered=yes`) stand near
    /// and still have power; then the armed enemies that fire now (units,
    /// garrisons, defences that work), the most damage per frame first; then
    /// Battle Labs; then the Construction Yard, factories and the rest.
    fn assault_target(&self, view: &BotView<'_>, from: (u16, u16)) -> Option<(u64, (u16, u16))> {
        const NEAR: i32 = 45;
        const FIGHT: i32 = 18;
        let structures: Vec<(&GameEntity, &ObjectType, (u16, u16))> = view
            .enemy_objects()
            .filter(|e| is_structure(e))
            .filter_map(|e| {
                let t = view.object_type(e.type_ref())?;
                let at = cell(e);
                (!t.wall && dist2(at, from) <= NEAR * NEAR).then_some((e, t, at))
            })
            .collect();
        let mut powered_owners: Vec<InternedId> = structures
            .iter()
            .filter(|(e, t, _)| t.powered && armed(view, e) && !view.power_low(e.owner()))
            .map(|(e, _, _)| e.owner())
            .collect();
        powered_owners.dedup();
        if let Some((_, id, at)) = structures
            .iter()
            .filter(|(e, t, _)| t.power > 0 && powered_owners.contains(&e.owner()))
            .map(|(e, _, at)| (dist2(*at, from), e.stable_id(), *at))
            .min()
        {
            return Some((id, at));
        }
        // Damage per 100 frames of an object's best weapon (its garrison's
        // for an occupied building); 0 for what does not fire now.
        let dps = |e: &GameEntity| -> i32 {
            let Some(t) = view.object_type(e.type_ref()) else {
                return 0;
            };
            if t.powered && view.power_low(e.owner()) {
                return 0;
            }
            let best = |t: &ObjectType| {
                t.weapon_list
                    .iter()
                    .flatten()
                    .filter_map(|w| view.rules.weapon(w))
                    .map(|w| w.damage.max(0) * 100 / w.rof.max(1))
                    .max()
                    .unwrap_or(0)
            };
            let occupants = e.passenger_role().occupants();
            if is_structure(e) && !occupants.is_empty() {
                occupants
                    .ids()
                    .iter()
                    .filter_map(|&o| view.entity(o))
                    .filter_map(|o| view.object_type(o.type_ref()))
                    .map(best)
                    .sum()
            } else {
                best(t)
            }
        };
        if let Some((_, _, id, at)) = view
            .enemy_objects()
            .filter(|e| e.category() != EntityCategory::Aircraft && !view.in_limbo(e))
            .filter(|e| dist2(cell(e), from) <= FIGHT * FIGHT)
            .filter_map(|e| {
                let d = dps(e);
                (d > 0).then(|| (-d, dist2(cell(e), from), e.stable_id(), cell(e)))
            })
            .min()
        {
            return Some((id, at));
        }
        structures
            .iter()
            .map(|(e, t, at)| {
                let rank: i64 = match kind(view, t) {
                    Kind::Lab => 0,
                    Kind::Yard => 1,
                    Kind::WarFactory | Kind::Super => 2,
                    Kind::Barracks | Kind::Refinery => 3,
                    _ => 4,
                };
                let d = i64::from(dist2(*at, from));
                (d + rank * i64::from(knob("RANK", 300)), e.stable_id(), *at)
            })
            .min()
            .map(|(_, id, at)| (id, at))
    }

    fn nearest_defense(&self, view: &BotView<'_>, from: (u16, u16), within: i32) -> Option<u64> {
        view.enemy_objects()
            .filter(|e| is_structure(e) && armed(view, e))
            .filter(|e| dist2(cell(e), from) <= within * within)
            .min_by_key(|e| (dist2(cell(e), from), e.stable_id()))
            .map(|e| e.stable_id())
    }
}

#[cfg(all(test, tests_sim_a_b))]
mod tests {
    use super::*;

    #[test]
    fn build_orders_name_only_one_side() {
        for (p, prefix) in [
            (&ALLIES, ["GA", "NASAM", "ATESLA"]),
            (&SOVIET, ["NA", "TESLA", "NA"]),
            (&YURI, ["YA", "NAPSIS", "YA"]),
        ] {
            for name in p.order {
                assert!(prefix.iter().any(|x| name.starts_with(x)), "{name}");
            }
        }
    }

    /// Every type a plan names exists in the retail rules (Yuri's radar is
    /// `NAPSIS`: a missing name left Yuri without radar, lab and tech).
    #[test]
    fn plan_names_exist_in_retail_rules() {
        let Some(rules) = crate::rules::retail_ini_fixture::retail_rulesmd_rules() else {
            return;
        };
        for p in [&ALLIES, &SOVIET, &YURI] {
            for list in [
                p.order,
                p.anti_infantry,
                p.towers,
                p.anti_air,
                p.tanks,
                p.aa_units,
                p.siege,
                p.heavy,
                p.dogs,
                p.soldiers,
                p.supers,
                p.hunters,
            ] {
                for name in list {
                    assert!(rules.object(name).is_some(), "{name}");
                }
            }
        }
    }
}
