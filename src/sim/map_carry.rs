//! *(VERA, Warpzone fork)* A running match moves to another map:
//! every House's base and army come along.
//!
//! gamemd has no such thing. VERA's warp menu (Rules now, Map) orders it
//! with [`crate::sim::command::Command::MatchFile`] (`ChangeMap`); the app
//! captures a [`MapCarry`] from the old world at that frame, starts the new
//! map with the same Houses (country, colour, control, money) and, before the
//! new world's first frame, [`Simulation::apply_map_carry`] rebuilds:
//!
//! - every building the House may build itself (its country is among the
//!   type's `Owner=` and it has a tech level, or it is a Construction Yard;
//!   no walls, no captured or tech buildings), at the same
//!   offset from its start position as before, or the nearest cell around it
//!   where it may stand (`BuildingTypeClass::CanPlaceAt @ 0x00464AC0`); the
//!   first Construction Yard is the House's start MCV deployed in place
//!   (`UnitClass::Deploy`), so the AI's base plan anchors on it as on any
//!   other start;
//! - every unit on the map (not spawned children like Hornets), on free
//!   cells around the base (`Find_Nearby_Passable_Cell @ 0x0056DC20`), and
//!   every passenger back in its transport, every garrison in its building,
//!   every Bio Reactor occupant in its reactor, through the boarding owners
//!   ([`crate::sim::passenger::board_passenger`],
//!   [`crate::sim::passenger::add_garrison_occupant`]); a passenger whose
//!   carrier does not come along (a garrisoned civilian building) stands
//!   next to the base instead;
//! - each object's veterancy (`TechnoClass+0x150`), each building's
//!   upgrades (`Unlimbo @ 0x004408DF`'s install, as a map's own upgrade
//!   rows), the House's infiltration gains (`+0x2BC..+0x2C0`);
//! - every Super Weapon's charge left and readiness;
//! - the player's builds in the sidebar factories: the running one with its
//!   progress, unpaid balance and hold, then its queue. A computer House's
//!   factory buildings choose afresh, so what they had paid comes back as
//!   credits;
//! - credits, alliances and who controls the House.
//!
//! A building that finds no place within [`SEARCH_RADIUS`] cells is left
//! out.

use crate::map::entities::EntityCategory;
use crate::rules::object_type::ObjectCategory;
use crate::rules::overlay_types::OverlayTypeRegistry;
use crate::rules::ruleset::RuleSet;
use crate::sim::house_control::HouseControl;
use crate::sim::house_state::SpyGains;
use crate::sim::intern::InternedId;
use crate::sim::passenger::BoardingArm;
use crate::sim::production::{FactoryHolder, PRODUCTION_STEPS, ProductionCategory};
use crate::sim::world::{FrameEffects, Simulation};
use crate::util::native_x87::NativeF32Bits;
use std::collections::BTreeSet;

/// How far around its old offset a building looks for a place.
const SEARCH_RADIUS: i16 = 14;

/// One object and what rides in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedObject {
    pub type_name: String,
    /// The `VeterancyClass` accumulator's `f32` bits.
    pub veterancy: u32,
    /// Its cargo hold in head order, then its garrison in entry order.
    pub cargo: Vec<CarriedObject>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedBuilding {
    pub object: CarriedObject,
    /// Top-left cell relative to the House's start.
    pub dx: i16,
    pub dy: i16,
    /// Installed upgrade types, slot order.
    pub upgrades: Vec<String>,
}

/// A Super Weapon's charge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedSuper {
    pub type_name: String,
    pub remaining: i32,
    pub ready: bool,
}

/// A sidebar factory's running build and its queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedBuild {
    pub category: ProductionCategory,
    pub active: String,
    pub progress: u16,
    pub balance: i32,
    /// Put on hold by the player.
    pub held: bool,
    pub queue: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedHouse {
    /// The old world's House name (the app's colour map key).
    pub name: String,
    /// Index into `RuleSet` countries.
    pub country: u16,
    pub control: HouseControl,
    pub credits: i32,
    pub buildings: Vec<CarriedBuilding>,
    pub units: Vec<CarriedObject>,
    pub supers: Vec<CarriedSuper>,
    pub builds: Vec<CarriedBuild>,
    pub spy_gains: SpyGains,
    /// Indices into [`MapCarry::houses`] this House is allied with.
    pub allies: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapCarry {
    /// The new world's playing Houses in order: what each takes over
    /// (`None`: it starts as the new map gives it).
    pub houses: Vec<Option<CarriedHouse>>,
}

impl Simulation {
    /// The cell a House started from: its start waypoint, else its base
    /// centre, else its first building.
    fn carry_origin(&self, owner: InternedId) -> Option<(i16, i16)> {
        let slot = self
            .session
            .start_slot_houses()
            .iter()
            .find(|(_, house)| **house == owner)
            .and_then(|(slot, _)| self.session.waypoint_cell(*slot as i32))
            .filter(|cell| *cell != (0, 0));
        if slot.is_some() {
            return slot;
        }
        let base = self.houses.get(&owner)?.base_origin();
        if base != (0, 0) {
            return Some((base.0 as i16, base.1 as i16));
        }
        self.entities()
            .values_sorted()
            .find(|e| {
                self.entities().is_alive(e.stable_id()) && e.owner() == owner && e.category() == EntityCategory::Structure
            })
            .map(|e| (e.position.rx() as i16, e.position.ry() as i16))
    }

    /// The Houses still playing, in House order.
    fn playing_houses(&self) -> Vec<InternedId> {
        self.houses
            .order()
            .iter()
            .copied()
            .filter(|id| {
                self.houses
                    .get(id)
                    .is_some_and(|h| !h.multiplay_passive() && !h.is_defeated())
            })
            .collect()
    }

    /// Offline: the new match's player takes the local House, the computer
    /// players the others.
    pub fn carry_order_offline(&self) -> Vec<Option<InternedId>> {
        let mut owners = self.playing_houses();
        if let Some(at) = self
            .session
            .current_house()
            .and_then(|l| owners.iter().position(|o| *o == l))
        {
            let me = owners.remove(at);
            owners.insert(0, me);
        }
        owners.into_iter().map(Some).collect()
    }

    /// A network match: the new match's `humans` players (in source order)
    /// take the Houses their senders command, the computer players every
    /// other playing House. The same on every peer.
    pub fn carry_order_network(&self, humans: usize) -> Vec<Option<InternedId>> {
        let playing = self.playing_houses();
        let mut order: Vec<Option<InternedId>> = (0..humans)
            .map(|sender| {
                let index = i8::try_from(sender)
                    .ok()
                    .filter(|s| !self.session.sender_muted(*s))
                    .and_then(|s| self.session.network_source_house(s))?;
                self.houses
                    .order()
                    .get(index)
                    .copied()
                    .filter(|id| playing.contains(id))
            })
            .collect();
        // A House two players share goes to the first.
        for k in 1..order.len() {
            if order[..k].contains(&order[k]) {
                order[k] = None;
            }
        }
        let rest: Vec<Option<InternedId>> = playing
            .into_iter()
            .filter(|id| !order.contains(&Some(*id)))
            .map(Some)
            .collect();
        order.extend(rest);
        order
    }

    /// `id`, its veterancy and what rides in it; every rider joins `aboard`.
    fn carried_object(&self, id: u64, aboard: &mut BTreeSet<u64>) -> CarriedObject {
        let e = self.substrate.entities.get(id).expect("live object");
        let riders: Vec<u64> = e
            .passenger_role()
            .cargo()
            .map(|c| c.passengers().to_vec())
            .unwrap_or_default()
            .into_iter()
            .chain(e.passenger_role().occupants().ids().iter().copied())
            .filter(|r| {
                self.substrate
                    .entities
                    .is_alive(*r)
            })
            .collect();
        aboard.extend(riders.iter().copied());
        CarriedObject {
            type_name: self.interner.resolve(e.type_ref()).to_owned(),
            veterancy: e.veterancy.raw().bits(),
            cargo: riders
                .into_iter()
                .map(|r| self.carried_object(r, aboard))
                .collect(),
        }
    }

    /// What the Houses in `order` take along to another map.
    pub fn capture_map_carry(&self, rules: &RuleSet, order: &[Option<InternedId>]) -> MapCarry {
        let owners: Vec<InternedId> = order.iter().flatten().copied().collect();
        let mut houses = Vec::new();
        for &owner in &owners {
            let house = &self.houses[&owner];
            let country_name = house
                .country()
                .map(|c| self.interner.resolve(c).to_owned())
                .unwrap_or_default();
            let Some(country) = rules.country_index(&country_name) else {
                houses.push(None);
                continue;
            };
            let origin = self.carry_origin(owner).unwrap_or((0, 0));
            let mut buildings = Vec::new();
            let mut units = Vec::new();
            let mut aboard = BTreeSet::new();
            for e in self.entities().values_sorted() {
                if !self.entities().is_alive(e.stable_id()) || e.owner() != owner || self.entities().in_limbo(e.stable_id()) {
                    continue;
                }
                let type_name = self.interner.resolve(e.type_ref());
                let Some(object) = rules.object(type_name) else {
                    continue;
                };
                match e.category() {
                    EntityCategory::Structure => {
                        let own = object
                            .owner
                            .iter()
                            .any(|o| o.eq_ignore_ascii_case(&country_name));
                        // A Construction Yard is TechLevel=-1 (made by its
                        // MCV, never built), yet the House's own.
                        if !own
                            || object.wall
                            || (object.tech_level < 0 && !object.construction_yard)
                            || object.building_upgrade().host().is_some()
                        {
                            continue;
                        }
                        buildings.push(CarriedBuilding {
                            object: self.carried_object(e.stable_id(), &mut aboard),
                            dx: e.position.rx() as i16 - origin.0,
                            dy: e.position.ry() as i16 - origin.1,
                            upgrades: e
                                .building_upgrades()
                                .types()
                                .iter()
                                .flatten()
                                .map(|t| self.interner.resolve(*t).to_owned())
                                .collect(),
                        });
                    }
                    _ if object.spawned => {}
                    _ => units.push(self.carried_object(e.stable_id(), &mut aboard)),
                }
            }
            // Riders whose carrier stays behind walk on.
            for e in self.entities().values_sorted() {
                if self.entities().is_alive(e.stable_id())
                    && e.owner() == owner
                    && e.category() != EntityCategory::Structure
                    && e.passenger_role().inside_transport_id().is_some()
                    && !aboard.contains(&e.stable_id())
                    && rules
                        .object(self.interner.resolve(e.type_ref()))
                        .is_some_and(|o| !o.spawned)
                {
                    units.push(self.carried_object(e.stable_id(), &mut aboard));
                }
            }
            let frame = self.session.binary_frame() as i32;
            let supers = self
                .super_weapons
                .get(&owner)
                .into_iter()
                .flatten()
                .filter(|(_, sw)| sw.is_active())
                .map(|(t, sw)| CarriedSuper {
                    type_name: self.interner.resolve(*t).to_owned(),
                    remaining: sw.charge_remaining(frame),
                    ready: sw.is_ready(),
                })
                .collect();
            let mut builds = Vec::new();
            let mut refund = 0i32;
            for (holder, f) in self.production.factories().holders_insertion_ordered() {
                let Some(held) = f.object() else {
                    continue;
                };
                if f.owner() != owner {
                    continue;
                }
                let active = self.interner.resolve(held.type_id).to_owned();
                match holder {
                    FactoryHolder::House(..) => builds.push(CarriedBuild {
                        category: f.category(),
                        active,
                        progress: f.progress(),
                        balance: f.balance(),
                        held: f.suspended() && f.progress() < PRODUCTION_STEPS,
                        queue: f
                            .queue()
                            .iter()
                            .map(|q| self.interner.resolve(q.type_id).to_owned())
                            .collect(),
                    }),
                    // A computer's factory building: AbandonProduction's
                    // refund, `Cost_Of - Balance` (`0x004CA037`).
                    _ => {
                        if let Some(object) = rules.object(&active) {
                            refund = refund
                                .saturating_add(self.cost_of(owner, object, rules) - f.balance());
                        }
                    }
                }
            }
            houses.push(Some(CarriedHouse {
                name: self.interner.resolve(owner).to_owned(),
                country: country.0,
                control: self.house_control(owner).unwrap_or(HouseControl::Nobody),
                credits: house.economy().credits().saturating_add(refund.max(0)),
                buildings,
                units,
                supers,
                builds,
                spy_gains: house.spy_gains(),
                allies: Vec::new(),
            }));
        }
        // Back into `order`'s places; allies as places in it.
        let mut carried = houses.into_iter();
        let mut slots: Vec<Option<CarriedHouse>> = order
            .iter()
            .map(|o| o.and_then(|_| carried.next().flatten()))
            .collect();
        let alliances = self.house_alliances();
        for a in 0..order.len() {
            for b in 0..order.len() {
                if let (Some(x), Some(y)) = (order[a], order[b])
                    && a != b
                    && alliances.is_allied(&self.interner, x, y)
                    && let Some(house) = slots[a].as_mut()
                {
                    house.allies.push(b);
                }
            }
        }
        MapCarry { houses: slots }
    }

    /// Rebuilds `carry` in this fresh world, before its first frame. The
    /// new world's playing Houses, in order, are the carried ones.
    pub fn apply_map_carry(
        &mut self,
        carry: &MapCarry,
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) -> Vec<(String, InternedId)> {
        let targets: Vec<InternedId> = self
            .houses
            .order()
            .iter()
            .copied()
            .filter(|id| self.houses.get(id).is_some_and(|h| !h.multiplay_passive()))
            .collect();
        let pairs: Vec<(usize, InternedId)> = targets
            .iter()
            .copied()
            .enumerate()
            .take(carry.houses.len())
            .filter(|(k, _)| carry.houses[*k].is_some())
            .collect();
        let house = |k: usize| carry.houses[k].as_ref().expect("filtered");
        for &(k, owner) in &pairs {
            self.rebuild_house(house(k), owner, rules, registry);
        }
        for &(k, owner) in &pairs {
            for &ally in &house(k).allies {
                if let Some(&(_, other)) = pairs.iter().find(|(j, _)| *j == ally) {
                    self.make_ally(
                        owner,
                        other,
                        rules,
                        registry,
                        &mut FrameEffects::default(),
                        false,
                    );
                }
            }
        }
        for &(k, owner) in &pairs {
            let index = self.houses.index_of(owner).unwrap_or(0) as u8;
            let want = house(k).control;
            if self.house_control(owner) != Some(want) {
                // A player's House offline is the local one already.
                if want != HouseControl::Players {
                    self.apply_house_control(index, want, -1, rules, &mut FrameEffects::default());
                }
            }
        }
        log::info!(
            "Map carry: {} Houses rebuilt on {}",
            pairs.len(),
            self.session.map_name()
        );
        pairs
            .into_iter()
            .map(|(k, owner)| (house(k).name.clone(), owner))
            .collect()
    }

    fn rebuild_house(
        &mut self,
        carried: &CarriedHouse,
        owner: InternedId,
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) {
        let name = self.interner.resolve(owner).to_owned();
        let origin = self.carry_origin(owner).unwrap_or((0, 0));
        // The start units go; the first MCV deploys into the Construction
        // Yard when the House had one.
        let start_units: Vec<(u64, String)> = self
            .entities()
            .values_sorted()
            .filter(|e| {
                self.entities().is_alive(e.stable_id()) && e.owner() == owner && e.category() != EntityCategory::Structure
            })
            .map(|e| {
                (
                    e.stable_id(),
                    self.interner.resolve(e.type_ref()).to_owned(),
                )
            })
            .collect();
        let had_yard = carried.buildings.iter().any(|b| {
            rules
                .object(&b.object.type_name)
                .is_some_and(|o| o.construction_yard)
        });
        let mut deployed_yard: Option<String> = None;
        for (id, type_name) in &start_units {
            let mcv = rules.object(type_name).and_then(|o| o.deploys_into.clone());
            if had_yard
                && deployed_yard.is_none()
                && let Some(yard) = mcv.filter(|y| {
                    carried
                        .buildings
                        .iter()
                        .any(|b| b.object.type_name.eq_ignore_ascii_case(y))
                })
                && self.deploy_mcv(*id, rules, registry, &mut FrameEffects::default())
            {
                deployed_yard = Some(yard);
                continue;
            }
            self.uninit_with_context(*id, crate::sim::world::UninitContext::new(rules));
        }
        // Money as it was.
        let credits = self.houses[&owner].economy().credits();
        crate::sim::credit_income::add_credits(&mut self.houses, owner, carried.credits - credits);
        // Buildings nearest the start first; the first carried yard is the
        // deployed one.
        let mut buildings: Vec<&CarriedBuilding> = carried.buildings.iter().collect();
        buildings.sort_by_key(|b| {
            let yard = rules
                .object(&b.object.type_name)
                .is_some_and(|o| o.construction_yard);
            (
                !yard,
                i32::from(b.dx).pow(2) + i32::from(b.dy).pow(2),
                b.object.type_name.clone(),
            )
        });
        let mut yard_building = None;
        if let Some(yard) = &deployed_yard
            && let Some(at) = buildings
                .iter()
                .position(|b| b.object.type_name.eq_ignore_ascii_case(yard))
        {
            yard_building = Some(buildings.remove(at));
        }
        if let Some(carried_yard) = yard_building {
            let yard_id = self
                .entities()
                .values_sorted()
                .find(|e| {
                    self.entities().is_alive(e.stable_id())
                        && e.owner() == owner
                        && e.category() == EntityCategory::Structure
                        && self
                            .interner
                            .resolve(e.type_ref())
                            .eq_ignore_ascii_case(&carried_yard.object.type_name)
                })
                .map(|e| e.stable_id());
            if let Some(id) = yard_id {
                self.restore_building(id, carried_yard, &name, rules, registry);
            }
        }
        let mut placed = 0;
        for carried_building in &buildings {
            let type_name = &carried_building.object.type_name;
            let Some(object) = rules.object(type_name) else {
                continue;
            };
            let target = (
                origin.0 + carried_building.dx,
                origin.1 + carried_building.dy,
            );
            let site = ring_cells(target, SEARCH_RADIUS).find(|&cell| {
                self.map_cell_in_bounds(cell)
                    && self.can_place_building_on_map(
                        rules,
                        registry,
                        object,
                        cell,
                        Some(owner),
                        None,
                    )
            });
            let Some(site) = site else {
                log::info!("Map carry: no place for {name}'s {type_name}");
                continue;
            };
            let Some(id) = self.carry_spawn(type_name, &name, site, 0, rules, registry) else {
                continue;
            };
            placed += 1;
            self.restore_building(id, carried_building, &name, rules, registry);
        }
        // Units on free ground around the base, riders aboard.
        let mut units_placed = 0;
        for unit in &carried.units {
            units_placed += usize::from(
                self.carry_unit(unit, &name, origin, rules, registry)
                    .is_some(),
            );
        }
        if let Some(house) = self.houses.get_mut(&owner) {
            house.carry_spy_gains(carried.spy_gains);
        }
        // Super Weapons the rebuilt base provides, with their charge.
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
        let frame = self.session.binary_frame();
        for sw in &carried.supers {
            if let Some(type_id) = self.interner.get(&sw.type_name)
                && let Some(instance) = self.super_weapons.instance_mut(&owner, &type_id)
            {
                instance.carry_charge(sw.remaining, sw.ready, frame);
            }
        }
        // The player's builds, as far as the new base can make them; what
        // was paid for a build that cannot start comes back.
        let mut refund = 0i32;
        for build in &carried.builds {
            let started = crate::sim::production::enqueue_by_type(
                self,
                rules,
                &name,
                &build.active,
                &mut FrameEffects::default(),
                true,
            )
            .is_ok()
                && self.production.carry_progress(
                    owner,
                    build.category,
                    build.progress,
                    build.balance,
                    build.held,
                    frame,
                );
            if !started {
                if let Some(object) = rules.object(&build.active) {
                    refund =
                        refund.saturating_add(self.cost_of(owner, object, rules) - build.balance);
                }
                continue;
            }
            for queued in &build.queue {
                let _ = crate::sim::production::enqueue_by_type(
                    self,
                    rules,
                    &name,
                    queued,
                    &mut FrameEffects::default(),
                    true,
                );
            }
        }
        if refund > 0 {
            crate::sim::credit_income::add_credits(&mut self.houses, owner, refund);
        }
        log::info!(
            "Map carry: {name}: {placed}+{} of {} buildings, {units_placed} of {} units, {} supers, {} builds",
            usize::from(deployed_yard.is_some()),
            carried.buildings.len(),
            carried.units.len(),
            carried.supers.len(),
            carried.builds.len()
        );
    }

    fn carry_spawn(
        &mut self,
        type_name: &str,
        owner: &str,
        cell: (i16, i16),
        facing: u8,
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) -> Option<u64> {
        let (x, y) = (cell.0 as u16, cell.1 as u16);
        match registry {
            Some(_) => self.spawn_object_with_map_overlays(type_name, owner, x, y, facing, rules),
            None => self.spawn_object(type_name, owner, x, y, facing, rules),
        }
    }

    fn carry_veterancy(&mut self, id: u64, carried: &CarriedObject) {
        if let Some(e) = self.substrate.entities.get_mut(id) {
            e.veterancy
                .inherit_raw(NativeF32Bits::from_bits(carried.veterancy));
        }
    }

    /// A rebuilt building's veterancy, upgrades and occupants.
    fn restore_building(
        &mut self,
        id: u64,
        carried: &CarriedBuilding,
        owner: &str,
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) {
        self.carry_veterancy(id, &carried.object);
        let Some((x, y)) = self
            .substrate
            .entities
            .get(id)
            .map(|e| (e.position.rx(), e.position.ry()))
        else {
            return;
        };
        if let Some(owner_id) = self.interner.get(owner) {
            for upgrade in &carried.upgrades {
                let z = self.resolved_terrain()
                    .and_then(|terrain| terrain.cell(x, y))
                    .map_or(0, |cell| cell.level);
                let _ = self.spawn_authored_building_upgrade(upgrade, owner_id, x, y, z, 0, rules);
            }
        }
        self.carry_riders(id, &carried.object.cargo, owner, rules, registry);
    }

    /// A unit near `origin`, with its veterancy and riders.
    fn carry_unit(
        &mut self,
        carried: &CarriedObject,
        owner: &str,
        origin: (i16, i16),
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) -> Option<u64> {
        let object = rules.object(&carried.type_name)?;
        let cell = self.carry_unit_cell(object, origin)?;
        let id = self.carry_spawn(
            &carried.type_name,
            owner,
            (cell.0 as i16, cell.1 as i16),
            64,
            rules,
            registry,
        )?;
        self.carry_veterancy(id, carried);
        self.carry_riders(id, &carried.cargo, owner, rules, registry);
        Some(id)
    }

    /// Each rider of `carrier` is made beside it and boards it the way it
    /// did on the old map; one the carrier refuses stays outside.
    fn carry_riders(
        &mut self,
        carrier: u64,
        riders: &[CarriedObject],
        owner: &str,
        rules: &RuleSet,
        registry: Option<&OverlayTypeRegistry>,
    ) {
        if riders.is_empty() {
            return;
        }
        let Some((cell, carrier_type)) = self.substrate.entities.get(carrier).map(|e| {
            (
                (e.position.rx() as i16, e.position.ry() as i16),
                self.interner.resolve(e.type_ref()).to_owned(),
            )
        }) else {
            return;
        };
        let Some(carrier_object) = rules.object(&carrier_type) else {
            return;
        };
        let structure = carrier_object.category == ObjectCategory::Building;
        let (occupiable, infantry_absorb, unit_absorb) = (
            carrier_object.can_be_occupied,
            carrier_object.infantry_absorb,
            carrier_object.unit_absorb,
        );
        for rider in riders {
            let Some(id) = self.carry_unit(rider, owner, cell, rules, registry) else {
                continue;
            };
            let Some(object) = rules.object(&rider.type_name) else {
                continue;
            };
            let infantry = object.category == ObjectCategory::Infantry;
            let effects = &mut FrameEffects::default();
            if structure && occupiable && object.occupier {
                let _ = crate::sim::passenger::add_garrison_occupant(
                    self, rules, id, carrier, registry, effects,
                );
                continue;
            }
            let arm = match (structure, infantry) {
                (true, true) if infantry_absorb => BoardingArm::InfantryBuilding,
                (true, false) if unit_absorb => BoardingArm::UnitAbsorber,
                (true, _) => continue,
                (false, true) => BoardingArm::InfantryTransport,
                (false, false) => BoardingArm::UnitTransport,
            };
            let aboard = self
                .substrate
                .entities
                .get(carrier)
                .map_or(u32::MAX, |e| e.passenger_role().passenger_count());
            if !structure && i64::from(aboard) >= i64::from(carrier_object.passengers) {
                continue;
            }
            crate::sim::passenger::board_passenger(
                self, rules, id, carrier, arm, registry, effects,
            );
        }
    }

    /// A free cell near `origin` a unit of `object` may stand on.
    fn carry_unit_cell(
        &self,
        object: &crate::rules::object_type::ObjectType,
        origin: (i16, i16),
    ) -> Option<(u16, u16)> {
        use crate::rules::locomotor_type::SpeedType;
        use crate::sim::find_nearby_cell::{NearbyArgs, NearbyFootprint, PassabilityArgs};
        let speed_type = if object.speed_type == SpeedType::Winged {
            SpeedType::Track
        } else {
            object.speed_type
        };
        let seed = (origin.0.max(0) as u16, origin.1.max(0) as u16);
        let zone = (!object.naval)
            .then(|| {
                self.zone_grid()
                    .zip(self.resolved_terrain())
                    .and_then(|(zones, terrain)| {
                        zones.get_zone_id_native(terrain, seed, object.movement_zone, false)
                    })
            })
            .flatten();
        let mut args = NearbyArgs::plain(
            PassabilityArgs {
                speed_type,
                required_zone_id: zone,
                movement_zone: object.movement_zone,
                bridge_aware_zone: false,
            },
            NearbyFootprint::SINGLE,
        );
        args.check_occupancy = true;
        args.allow_bridge_cells = false;
        args.options.reject_any_overlay = true;
        crate::sim::find_nearby_cell::nearby_passable_cell(
            self.playfield_bounds(),
            self.playfield_size_height(),
            &self.substrate.occupancy,
            &self.substrate.raw_cell_occupation,
            &self.substrate.entities,
            &self.terrain_objects,
            self.zone_grid(),
            self.path_grid(),
            self.resolved_terrain(),
            self.overlay_grid(),
            self.session.binary_frame(),
            (i32::from(seed.0), i32::from(seed.1)),
            args,
        )
    }
}

/// `center`, then the square rings around it out to `radius`, each ring
/// walked in a fixed order.
fn ring_cells(center: (i16, i16), radius: i16) -> impl Iterator<Item = (i16, i16)> {
    (0..=radius).flat_map(move |r| {
        let mut ring = Vec::new();
        if r == 0 {
            ring.push(center);
        } else {
            for d in -r..=r {
                ring.push((center.0 + d, center.1 - r));
                ring.push((center.0 + d, center.1 + r));
            }
            for d in -r + 1..r {
                ring.push((center.0 - r, center.1 + d));
                ring.push((center.0 + r, center.1 + d));
            }
        }
        ring
    })
}

#[cfg(all(test, tests_sim_h_o))]
mod tests {
    use super::*;

    use crate::rules::retail_ini_fixture::retail_battle_rules;
    use crate::sim::combat::veterancy::VeterancyRank;
    use crate::sim::house_state::HouseState;

    const OWNER: &str = "Americans";

    fn arena(rules: &RuleSet) -> Simulation {
        let mut sim = Simulation::new();
        let id = sim.interner.intern(OWNER);
        let country = sim.interner.intern(OWNER);
        sim.houses
            .register(HouseState::new(id, 0, Some(country), true, 5000, 10));
        crate::sim::arena_fixture::flat_arena(&mut sim, rules);
        crate::sim::superweapon::construct_house_supers(
            &mut sim.interner,
            &mut sim.native_unique_ids,
            &mut sim.super_weapons,
            sim.session.binary_frame(),
            rules,
            id,
            false,
        );
        sim.intern_rule_type_ids(rules);
        sim.resolve_type_handles(rules);
        sim
    }

    fn carry_to_new_world(old: &Simulation, rules: &RuleSet) -> Simulation {
        let order = old.carry_order_offline();
        let carry = old.capture_map_carry(rules, &order);
        let mut new = arena(rules);
        new.apply_map_carry(&carry, rules, None);
        new
    }

    fn find(sim: &Simulation, type_name: &str) -> u64 {
        sim.entities()
            .values_sorted()
            .find(|e| sim.entities().is_alive(e.stable_id()) && sim.interner.resolve(e.type_ref()) == type_name)
            .map(|e| e.stable_id())
            .unwrap_or_else(|| panic!("{type_name} carried"))
    }

    /// A transport's passengers board it again, and every object keeps its
    /// rank.
    #[test]
    fn passengers_and_veterancy_come_along() {
        let Some(retail) = retail_battle_rules() else {
            return;
        };
        let rules = &retail.rules;
        let mut old = arena(rules);
        let ifv = old.spawn_object("FV", OWNER, 16, 16, 64, rules).unwrap();
        let gi = old.spawn_object("E1", OWNER, 16, 15, 64, rules).unwrap();
        let tank = old.spawn_object("MTNK", OWNER, 18, 18, 64, rules).unwrap();
        old.substrate
            .entities
            .get_mut(gi)
            .unwrap()
            .veterancy
            .set_elite();
        old.substrate
            .entities
            .get_mut(tank)
            .unwrap()
            .veterancy
            .set_veteran();
        assert!(crate::sim::passenger::board_passenger(
            &mut old,
            rules,
            gi,
            ifv,
            BoardingArm::InfantryTransport,
            None,
            &mut FrameEffects::default()
        ));
        let new = carry_to_new_world(&old, rules);
        let ifv = new.substrate.entities.get(find(&new, "FV")).unwrap();
        let aboard = ifv.passenger_role().cargo().unwrap().passengers().to_vec();
        assert_eq!(aboard.len(), 1);
        let gi = new.substrate.entities.get(aboard[0]).unwrap();
        assert_eq!(new.interner.resolve(gi.type_ref()), "E1");
        assert!(new.substrate.entities.in_limbo(aboard[0]));
        assert_eq!(gi.veterancy.rank_kind(), VeterancyRank::Elite);
        let tank = new.substrate.entities.get(find(&new, "MTNK")).unwrap();
        assert_eq!(tank.veterancy.rank_kind(), VeterancyRank::Veteran);
    }

    /// The player's half-built infantry goes on from where it was, with
    /// its queue behind it.
    #[test]
    fn a_build_in_progress_keeps_its_progress_and_queue() {
        let Some(retail) = retail_battle_rules() else {
            return;
        };
        let rules = &retail.rules;
        let mut old = arena(rules);
        old.spawn_object("GAPOWR", OWNER, 10, 10, 0, rules).unwrap();
        old.spawn_object("GAPILE", OWNER, 14, 10, 0, rules).unwrap();
        for t in ["E1", "E1", "ENGINEER"] {
            assert!(
                crate::sim::production::enqueue_by_type(
                    &mut old,
                    rules,
                    OWNER,
                    t,
                    &mut FrameEffects::default(),
                    false
                )
                .is_ok()
            );
        }
        for _ in 0..40 {
            old.advance_tick(&[], Some(rules), None, None, 22);
        }
        let owner = old.interner.get(OWNER).unwrap();
        let view = |sim: &Simulation| {
            let f = sim
                .production
                .factories()
                .view(owner, ProductionCategory::Infantry)
                .expect("barracks build");
            let queue: Vec<String> = f
                .queue
                .iter()
                .map(|q| sim.interner.resolve(q.type_id).to_owned())
                .collect();
            (f.progress, queue)
        };
        let before = view(&old);
        assert!(before.0 > 0 && before.0 < PRODUCTION_STEPS, "{before:?}");
        let credits = old.houses[&owner].economy().credits();
        let new = carry_to_new_world(&old, rules);
        assert_eq!(view(&new), before);
        assert_eq!(new.houses[&owner].economy().credits(), credits);
    }

    /// A Super Weapon keeps the charge it had, not a fresh one.
    #[test]
    fn a_super_weapon_keeps_its_charge() {
        let Some(retail) = retail_battle_rules() else {
            return;
        };
        let rules = &retail.rules;
        let mut old = arena(rules);
        for x in [4, 7, 10] {
            old.spawn_object("GAPOWR", OWNER, x, 4, 0, rules).unwrap();
        }
        old.spawn_object("GAWEAT", OWNER, 14, 10, 0, rules).unwrap();
        for _ in 0..300 {
            old.advance_tick(&[], Some(rules), None, None, 22);
        }
        let owner = old.interner.get(OWNER).unwrap();
        let storm = old.interner.get("LightningStormSpecial").unwrap();
        let left = |sim: &Simulation| {
            let sw = &sim.super_weapons.get(&owner).unwrap()[&storm];
            assert!(sw.is_active());
            sw.charge_remaining(sim.session.binary_frame() as i32)
        };
        let before = left(&old);
        assert!(
            before
                < rules
                    .super_weapon("LightningStormSpecial")
                    .unwrap()
                    .recharge_time_frames
        );
        let new = carry_to_new_world(&old, rules);
        assert_eq!(left(&new), before);
    }

    #[test]
    fn rings_cover_each_cell_once_nearest_first() {
        let cells: Vec<_> = ring_cells((10, 10), 2).collect();
        assert_eq!(cells.len(), 25);
        assert_eq!(cells[0], (10, 10));
        let mut unique = cells.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 25);
        assert!(
            cells[1..9]
                .iter()
                .all(|(x, y)| (x - 10).abs() <= 1 && (y - 10).abs() <= 1)
        );
    }
}
