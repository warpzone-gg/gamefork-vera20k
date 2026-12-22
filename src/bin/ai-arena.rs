//! *(VERA, Warpzone fork)* ai-arena: one house against three
//! allied computer houses on a stock map, played headless to its end.
//!
//! The launch is a Battle: the local house (team A) and `--opponents`
//! computer houses (team B, `--difficulty`, random countries from the seed),
//! every house on a start the launch draws. `--bot <name>` hands the local
//! house to a Rust bot (`sim::bot`) through the same control change an online
//! game uses; without it the local house stands idle (nobody controls it).
//!
//! The run ends when one team is defeated or at `--ticks` (default 45 game
//! minutes); it prints one `result` line: `win`, `loss` or `timeout`.
//! `--list-maps` prints every map file in the game folder with its number of
//! starts instead.
//!
//! `--bot` also takes `easy`, `normal` or `brutal` (the stock AI in the
//! local seat), and `--vs <control>` hands every opponent to a bot or the
//! stock AI the same way, so any two controls play each other headless.
//!
//! `--adjudicate` ends a decided game early (validated on full-length games,
//! `scratch/adj/analyze.py`): a team without a Construction Yard or MCV
//! while the other has one and is worth more (from minute 2), or worth (cost of everything it owns) under
//! half the other's for 6 report minutes in a row (scratch/adj/analyze2.py
//! re-checks both on full-length rounds); at `--score-at` minutes the worthier
//! team wins (no default: it called 1 of 3 wrong at 30). The result line
//! then ends in `reason=<rule>`. Report lines carry each House's worth and
//! yards, so later rounds keep checking the rules. `--profile` (a build with
//! `--features vera20k-core/telemetry`) prints the simulation's frame profile.
//!
//!   ai-arena --ra2-dir ra2 --map Tower.mmx --side soviet --bot vanguard --seed 7
//!   ai-arena --map Hills.mmx --opponents 1 --bot vanguard --vs vanguard

use std::path::PathBuf;

use vera20k_core::headless_scenario::{self, battle_session};
use vera20k_core::map::entities::EntityCategory;
use vera20k_core::sim::command::{Command, CommandEnvelope};
use vera20k_core::sim::house_control::HouseControl;
use vera20k_core::sim::intern::InternedId;
use vera20k_core::skirmish_launch::{AiDifficulty, LaunchCountry, LaunchTeam};

const ALLIES: [LaunchCountry; 5] = [
    LaunchCountry::America,
    LaunchCountry::Korea,
    LaunchCountry::France,
    LaunchCountry::Germany,
    LaunchCountry::GreatBritain,
];
const SOVIETS: [LaunchCountry; 4] = [
    LaunchCountry::Libya,
    LaunchCountry::Iraq,
    LaunchCountry::Cuba,
    LaunchCountry::Russia,
];

struct Args {
    ra2_dir: PathBuf,
    map: String,
    side: String,
    seed: u32,
    /// Forces the local country (America..Russia, Yuri); the seed's own
    /// draw is still made, so the opponents stay the same.
    country: Option<String>,
    ticks: u64,
    bot: Option<String>,
    vs: Option<String>,
    opponents: usize,
    difficulty: Vec<AiDifficulty>,
    report_every: u64,
    list_maps: bool,
    detail: bool,
    /// (tick, control) changes of the local House during the run.
    handovers: Vec<(u64, String)>,
    add_house_at: Option<u64>,
    adjudicate: bool,
    score_at: Option<u64>,
    profile: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        ra2_dir: PathBuf::from("ra2"),
        map: "Tower.mmx".into(),
        side: "allies".into(),
        seed: 1,
        country: None,
        ticks: 45 * 60 * 45,
        bot: None,
        vs: None,
        opponents: 3,
        difficulty: vec![AiDifficulty::Hard],
        report_every: 45 * 60,
        list_maps: false,
        detail: false,
        handovers: Vec::new(),
        add_house_at: None,
        adjudicate: false,
        score_at: None,
        profile: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--ra2-dir" => args.ra2_dir = PathBuf::from(value()?),
            "--map" => args.map = value()?,
            "--side" => args.side = value()?,
            "--seed" => args.seed = value()?.parse().map_err(|_| "bad --seed")?,
            "--country" => args.country = Some(value()?),
            "--ticks" => args.ticks = value()?.parse().map_err(|_| "bad --ticks")?,
            "--bot" => args.bot = Some(value()?),
            "--vs" => args.vs = Some(value()?),
            "--opponents" => args.opponents = value()?.parse().map_err(|_| "bad --opponents")?,
            "--report-every" => {
                args.report_every = value()?.parse().map_err(|_| "bad --report-every")?
            }
            // A comma list gives the opponents their difficulties in turn.
            "--difficulty" => {
                args.difficulty = value()?
                    .split(',')
                    .map(|name| match name {
                        "easy" => Ok(AiDifficulty::Easy),
                        "normal" => Ok(AiDifficulty::Normal),
                        "hard" | "brutal" => Ok(AiDifficulty::Hard),
                        // The CnCNet client's custom AIs (their map-code INI).
                        "brutal-ai" => Ok(AiDifficulty::CncBrutal),
                        "extreme" => Ok(AiDifficulty::CncExtreme),
                        "nightmare" => Ok(AiDifficulty::CncNightmare),
                        other => Err(format!("unknown difficulty {other}")),
                    })
                    .collect::<Result<_, _>>()?
            }
            "--list-maps" => args.list_maps = true,
            "--detail" => args.detail = true,
            "--adjudicate" => args.adjudicate = true,
            "--score-at" => {
                args.score_at = Some(value()?.parse().map_err(|_| "bad --score-at (minutes)")?)
            }
            "--profile" => args.profile = true,
            "--handover" => {
                let v = value()?;
                let (t, c) = v.split_once(':').ok_or("--handover TICK:CONTROL")?;
                args.handovers
                    .push((t.parse().map_err(|_| "bad tick")?, c.to_owned()));
            }
            "--add-house" => args.add_house_at = Some(value()?.parse().map_err(|_| "bad tick")?),
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(args)
}

/// A small deterministic generator for the launch's random countries.
struct Pick(u32);
impl Pick {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.0 >> 16) as usize) % n
    }
    fn country(&mut self, side: &str) -> LaunchCountry {
        match side {
            "allies" => ALLIES[self.next(ALLIES.len())],
            "soviet" | "soviets" => SOVIETS[self.next(SOVIETS.len())],
            "yuri" => LaunchCountry::Yuri,
            _ => match self.next(3) {
                0 => ALLIES[self.next(ALLIES.len())],
                1 => SOVIETS[self.next(SOVIETS.len())],
                _ => LaunchCountry::Yuri,
            },
        }
    }
}

fn list_maps(dir: &std::path::Path) -> Result<(), String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| {
            let l = n.to_ascii_lowercase();
            l.ends_with(".mmx") || l.ends_with(".yro") || l.ends_with(".map")
        })
        .collect();
    names.sort();
    let assets = vera20k_core::assets::asset_manager::AssetManager::new(
        dir,
        vera20k_core::assets::asset_manager::MediaArchiveMode::STOCK_DIGITAL,
    )
    .map_err(|e| e.to_string())?;
    for name in names {
        match vera20k_core::map::source::load_map_ini_by_name_or_path_with_assets(
            dir, &name, &assets,
        ) {
            Ok(map) => println!(
                "{name} {}",
                vera20k_core::map::waypoints::skirmish_player_capacity(&map.ini)
            ),
            Err(e) => println!("{name} error {e}"),
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let args = match parse_args() {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}");
            eprintln!(
                "usage: ai-arena [--ra2-dir ra2] [--map Tower.mmx] [--side allies|soviet|yuri] \
                 [--seed N] [--ticks N] [--bot NAME] [--opponents 3] [--difficulty brutal] \
                 [--vs CONTROL] [--report-every N] [--list-maps]"
            );
            std::process::exit(2);
        }
    };
    if args.list_maps {
        return list_maps(&args.ra2_dir);
    }
    let mut pick = Pick(args.seed ^ 0x9E37_79B9);
    let mut local_country = pick.country(&args.side);
    if let Some(name) = &args.country {
        let all = ALLIES.iter().chain(&SOVIETS).chain([&LaunchCountry::Yuri]);
        let names = [
            "America", "Korea", "France", "Germany", "GreatBritain", "Libya", "Iraq", "Cuba",
            "Russia", "Yuri",
        ];
        local_country = *all
            .zip(names)
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .ok_or(format!("unknown --country {name}"))?
            .0;
    }
    let opponents: Vec<_> = (0..args.opponents)
        .map(|i| {
            let d = args.difficulty[i as usize % args.difficulty.len().max(1)];
            (pick.country("random"), d)
        })
        .collect();
    let mut session = battle_session(&args.map, &opponents);
    session.humans[0].slot.country = local_country;
    session.humans[0].slot.team = LaunchTeam::Team(0);
    for slot in &mut session.opponents {
        slot.team = LaunchTeam::Team(1);
    }
    let mut scenario =
        headless_scenario::load_session(&args.ra2_dir, &args.map, args.seed, session)?;
    let runtime = &mut scenario.runtime;
    runtime.simulation.batch_path_searches();
    runtime.simulation.batch_target_scans();
    // No peers to compare with: hash only the frame that ends the match
    // (the per-frame hash was half the frame time in a 1v1 profile).
    runtime
        .simulation
        .hash_state_every(std::num::NonZeroU64::MAX);
    let local = runtime
        .simulation
        .session()
        .current_house()
        .ok_or("the launch has no local house")?;
    let order: Vec<InternedId> = runtime.simulation.houses().order().to_vec();
    let rules = &runtime.resources.rules;
    let mut players: Vec<InternedId> = order
        .iter()
        .copied()
        .filter(|id| {
            runtime
                .simulation
                .houses()
                .get(id)
                .is_some_and(|h| !h.multiplay_passive())
        })
        .collect();
    let describe = |id: InternedId| {
        let sim = &runtime.simulation;
        let house = &sim.houses()[&id];
        let country = house
            .country()
            .map(|c| sim.interner().resolve(c).to_owned())
            .unwrap_or_default();
        format!(
            "{}({country}{})",
            sim.interner().resolve(id),
            if house.is_human() { "" } else { ",ai" }
        )
    };
    println!(
        "map={} seed={} side={} houses={}",
        args.map,
        args.seed,
        args.side,
        players
            .iter()
            .map(|&id| describe(id))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let _ = rules;
    let score_at = args.score_at.map(|min| min * 45 * 60);
    // Report minutes in a row a team was worth under half the other.
    let mut behind = [0u32; 2];
    let mut reason = String::new();
    #[cfg(feature = "telemetry")]
    runtime.simulation.set_frame_profiling(args.profile);
    #[cfg(not(feature = "telemetry"))]
    if args.profile {
        return Err("--profile needs --features vera20k-core/telemetry".into());
    }

    let tick_ms = 1000 / vera20k_core::util::fixed_math::SIM_TICK_HZ;
    let mut first: Vec<CommandEnvelope> = Vec::new();
    let control_of = |name: &str| -> Result<HouseControl, String> {
        use vera20k_core::sim::house_state::HouseDifficulty as D;
        Ok(match name {
            "nobody" => HouseControl::Nobody,
            "easy" => HouseControl::StockAi(D::Easy),
            "normal" => HouseControl::StockAi(D::Normal),
            "ai" | "hard" | "brutal" => HouseControl::StockAi(D::Hard),
            bot => {
                HouseControl::Bot(vera20k_core::sim::bot::kind_by_name(bot).ok_or_else(|| {
                    format!(
                        "unknown control {bot}; known: nobody easy normal brutal {:?}",
                        vera20k_core::sim::bot::kind_names()
                    )
                })?)
            }
        })
    };
    // The local House: the bot, else nobody (it stands idle).
    let mut controls = vec![(local, control_of(args.bot.as_deref().unwrap_or("nobody"))?)];
    if let Some(vs) = &args.vs {
        let control = control_of(vs)?;
        controls.extend(
            players
                .iter()
                .filter(|&&id| id != local)
                .map(|&id| (id, control)),
        );
    }
    for (id, control) in controls {
        let index = runtime
            .simulation
            .houses()
            .index_of(id)
            .ok_or("no house index")?;
        first.push(CommandEnvelope::new(
            local,
            1,
            Command::SetHouseControl {
                house: index as u8,
                control,
                sender: -1,
            },
        ));
    }
    let started = std::time::Instant::now();
    let mut result = "timeout";
    let mut tick = 0u64;
    let mut yards_seen: Vec<(u64, (i32, i32))> = Vec::new();
    let mut units_seen = std::collections::HashMap::<u64, ((i32, i32), i64)>::new();
    let mut died = [0i64; 3];
    while tick < args.ticks {
        let mut commands = if tick == 0 {
            std::mem::take(&mut first)
        } else {
            Vec::new()
        };
        let index = runtime.simulation.houses().index_of(local).unwrap_or(0) as u8;
        for (at, control) in &args.handovers {
            if *at == tick {
                let control = match control.as_str() {
                    "nobody" => HouseControl::Nobody,
                    "players" => HouseControl::Players,
                    "ai" | "brutal" => {
                        HouseControl::StockAi(vera20k_core::sim::house_state::HouseDifficulty::Hard)
                    }
                    "remove" => HouseControl::Remove,
                    bot => HouseControl::Bot(
                        vera20k_core::sim::bot::kind_by_name(bot).ok_or("unknown control")?,
                    ),
                };
                println!("handover at {tick}: {control:?}");
                commands.push(CommandEnvelope::new(
                    local,
                    tick + 1,
                    Command::SetHouseControl {
                        house: index,
                        control,
                        sender: -1,
                    },
                ));
            }
        }
        if args.add_house_at == Some(tick) {
            println!("add house at {tick}");
            commands.push(CommandEnvelope::new(
                local,
                tick + 1,
                Command::AddHouse {
                    country: 8,
                    ally: index as i8,
                    control: HouseControl::Bot(
                        vera20k_core::sim::bot::kind_by_name("vanguard").expect("bot"),
                    ),
                    sender: -1,
                },
            ));
        }
        runtime
            .advance_frame_for_tooling(&commands, tick_ms)
            .map_err(|e| format!("tick {tick}: {e}"))?;
        tick += 1;
        if tick % 45 == 0 {
            players = runtime
                .simulation
                .houses()
                .order()
                .iter()
                .copied()
                .filter(|id| {
                    runtime
                        .simulation
                        .houses()
                        .get(id)
                        .is_some_and(|h| !h.multiplay_passive())
                })
                .collect();
        }
        let sim = &runtime.simulation;
        // --detail: how the local Construction Yards end (captured or
        // destroyed, and which enemies stood within 6 cells).
        if args.detail && tick % 15 == 0 {
            for (id, at) in std::mem::take(&mut yards_seen) {
                let entity = sim
                    .entities()
                    .get(id)
                    .filter(|e| sim.entities().is_alive(e.stable_id()) && !sim.entities().in_limbo(e.stable_id()));
                match entity {
                    Some(e) if e.owner() == local => yards_seen.push((id, at)),
                    other => {
                        let mut close = std::collections::BTreeMap::<String, usize>::new();
                        for e in sim.entities().values() {
                            if sim.entities().is_alive(e.stable_id()) && e.owner() != local && players.contains(&e.owner()) {
                                let d = (i32::from(e.position.rx()) - at.0).pow(2)
                                    + (i32::from(e.position.ry()) - at.1).pow(2);
                                if d <= 36 && e.stable_id() != id {
                                    *close
                                        .entry(sim.interner().resolve(e.type_ref()).to_owned())
                                        .or_default() += 1;
                                }
                            }
                        }
                        println!(
                            "  yard lost t={}m{:02}s {} near {close:?}",
                            tick / 45 / 60,
                            tick / 45 % 60,
                            if other.is_some() {
                                "captured"
                            } else {
                                "destroyed"
                            }
                        );
                    }
                }
            }
            for e in sim.entities().values() {
                if sim.entities().is_alive(e.stable_id())
                    && !sim.entities().in_limbo(e.stable_id())
                    && e.owner() == local
                    && e.category() == EntityCategory::Structure
                    && !yards_seen.iter().any(|&(id, _)| id == e.stable_id())
                    && runtime
                        .resources
                        .rules
                        .object(sim.interner().resolve(e.type_ref()))
                        .is_some_and(|t| t.construction_yard)
                {
                    yards_seen.push((
                        e.stable_id(),
                        (i32::from(e.position.rx()), i32::from(e.position.ry())),
                    ));
                }
            }
        }
        // --detail: where the local units die (cost by zone: near an own
        // building, near an enemy building, or in the field).
        if args.detail && tick % 15 == 0 {
            let cost_of = |e: &vera20k_core::sim::game_entity::GameEntity| {
                runtime
                    .resources
                    .rules
                    .object(sim.interner().resolve(e.type_ref()))
                    .map_or(0, |t| i64::from(t.cost.max(0)))
            };
            let mut own_b = Vec::new();
            let mut their_b = Vec::new();
            for e in sim.entities().values() {
                if sim.entities().is_alive(e.stable_id()) && !sim.entities().in_limbo(e.stable_id()) && e.category() == EntityCategory::Structure {
                    let at = (i32::from(e.position.rx()), i32::from(e.position.ry()));
                    if e.owner() == local {
                        own_b.push(at);
                    } else if players.contains(&e.owner()) {
                        their_b.push(at);
                    }
                }
            }
            let near = |list: &[(i32, i32)], at: (i32, i32)| {
                list.iter()
                    .any(|&(x, y)| (x - at.0).pow(2) + (y - at.1).pow(2) <= 15 * 15)
            };
            for (id, (at, cost)) in std::mem::take(&mut units_seen) {
                match sim.entities().get(id) {
                    Some(e) if sim.entities().is_alive(e.stable_id()) && e.owner() == local => {}
                    _ => {
                        let zone = if near(&own_b, at) {
                            0
                        } else if near(&their_b, at) {
                            1
                        } else {
                            2
                        };
                        died[zone] += cost;
                    }
                }
            }
            for e in sim.entities().values() {
                if sim.entities().is_alive(e.stable_id())
                    && !sim.entities().in_limbo(e.stable_id())
                    && e.owner() == local
                    && e.category() != EntityCategory::Structure
                {
                    units_seen.insert(
                        e.stable_id(),
                        (
                            (i32::from(e.position.rx()), i32::from(e.position.ry())),
                            cost_of(e),
                        ),
                    );
                }
            }
        }
        let defeated = |id: &InternedId| sim.houses().get(id).is_none_or(|h| h.is_defeated());
        let enemies_left = players
            .iter()
            .filter(|id| **id != local && !defeated(id))
            .count();
        let report = tick % args.report_every == 0;
        if report || defeated(&local) || enemies_left == 0 {
            let mut line = format!("t={}m{:02}s", tick / 45 / 60, tick / 45 % 60);
            // Worth and Construction Yards of the local team [0] and the rest [1].
            let mut worth = [0i64; 2];
            let mut yards = [0usize; 2];
            for entity in sim.entities().values() {
                if !sim.entities().is_alive(entity.stable_id()) || sim.entities().in_limbo(entity.stable_id()) || !players.contains(&entity.owner()) {
                    continue;
                }
                let team = usize::from(entity.owner() != local);
                if let Some(t) = runtime
                    .resources
                    .rules
                    .object(sim.interner().resolve(entity.type_ref()))
                {
                    worth[team] += i64::from(t.cost.max(0));
                    // An MCV is a yard to come: the bot redeploys one after
                    // a capture and often still wins (Tower seed 4, v33).
                    let mcv = t.deploys_into.as_deref().is_some_and(|into| {
                        runtime
                            .resources
                            .rules
                            .object(into)
                            .is_some_and(|b| b.construction_yard)
                    });
                    yards[team] += usize::from(
                        (t.construction_yard && entity.category() == EntityCategory::Structure)
                            || mcv,
                    );
                }
            }
            line += &format!(
                " | worth {} {} yards {} {}",
                worth[0], worth[1], yards[0], yards[1]
            );
            for &id in &players {
                let mut counts = [0usize; 4];
                let mut army = 0i64;
                for entity in sim.entities().values() {
                    if sim.entities().is_alive(entity.stable_id()) && !sim.entities().in_limbo(entity.stable_id()) && entity.owner() == id {
                        if entity.category() != EntityCategory::Structure {
                            army += runtime
                                .resources
                                .rules
                                .object(sim.interner().resolve(entity.type_ref()))
                                .map_or(0, |t| i64::from(t.cost.max(0)));
                        }
                        counts[match entity.category() {
                            EntityCategory::Infantry => 0,
                            EntityCategory::Unit => 1,
                            EntityCategory::Aircraft => 2,
                            EntityCategory::Structure => 3,
                        }] += 1;
                    }
                }
                let house = &sim.houses()[&id];
                line += &format!(
                    " | {} b{} i{} v{} a{} ${} spent{} army{} k{} l{}{}",
                    sim.interner().resolve(id),
                    counts[3],
                    counts[0],
                    counts[1],
                    counts[2],
                    house.economy().credits(),
                    house.economy().spent_credits(),
                    army,
                    house.stats().kills(),
                    house.stats().losses(),
                    if house.is_defeated() { " DEAD" } else { "" }
                );
            }
            println!("{line}");
            if args.detail {
                let mut types = std::collections::BTreeMap::<String, usize>::new();
                for entity in sim.entities().values() {
                    if sim.entities().is_alive(entity.stable_id()) && !sim.entities().in_limbo(entity.stable_id()) && entity.owner() == local {
                        *types
                            .entry(sim.interner().resolve(entity.type_ref()).to_owned())
                            .or_default() += 1;
                    }
                }
                // Placed walls are overlay cells, not objects.
                let walls = sim.overlay_grid().map_or(0, |grid| {
                    let (w, h) = (sim.session().map_width(), sim.session().map_height());
                    (0..h as u16)
                        .flat_map(|y| (0..w as u16).map(move |x| (x, y)))
                        .filter(|&(x, y)| grid.cell(x, y).wall_owner == Some(local))
                        .count()
                });
                if walls > 0 {
                    types.insert("(wall cells)".to_owned(), walls);
                }
                println!("  own {types:?}");
                println!(
                    "  died home {} enemy-base {} field {}",
                    died[0], died[1], died[2]
                );
                if let Some(lines) = sim.house_bots().status_of(local) {
                    for line in lines.iter().skip(1) {
                        println!("  bot {line}");
                    }
                }
                // The first opponent's, the same way.
                if let Some(&enemy) = players.iter().find(|&&id| id != local) {
                    let mut theirs = std::collections::BTreeMap::<String, usize>::new();
                    for entity in sim.entities().values() {
                        if sim.entities().is_alive(entity.stable_id()) && !sim.entities().in_limbo(entity.stable_id()) && entity.owner() == enemy {
                            *theirs
                                .entry(sim.interner().resolve(entity.type_ref()).to_owned())
                                .or_default() += 1;
                        }
                    }
                    println!("  theirs {theirs:?}");
                }
                // Enemy objects near the local base, by type.
                let home: Vec<(i32, i32)> = sim
                    .entities()
                    .values()
                    .filter(|e| {
                        sim.entities().is_alive(e.stable_id())
                            && !sim.entities().in_limbo(e.stable_id())
                            && e.owner() == local
                            && e.category() == EntityCategory::Structure
                    })
                    .map(|e| (i32::from(e.position.rx()), i32::from(e.position.ry())))
                    .collect();
                let mut near = std::collections::BTreeMap::<String, usize>::new();
                for e in sim.entities().values() {
                    if !sim.entities().is_alive(e.stable_id())
                        || sim.entities().in_limbo(e.stable_id())
                        || e.owner() == local
                        || !players.contains(&e.owner())
                    {
                        continue;
                    }
                    let (x, y) = (i32::from(e.position.rx()), i32::from(e.position.ry()));
                    if home
                        .iter()
                        .any(|&(hx, hy)| (hx - x).pow(2) + (hy - y).pow(2) <= 20 * 20)
                    {
                        // `*`: under the Iron Curtain (or a Force Shield).
                        let shielded =
                            vera20k_core::sim::superweapon::invulnerability::is_invulnerable(
                                e.invulnerability(),
                                tick as u32,
                            );
                        *near
                            .entry(format!(
                                "{}{}",
                                sim.interner().resolve(e.type_ref()),
                                if shielded { "*" } else { "" }
                            ))
                            .or_default() += 1;
                    }
                }
                if !near.is_empty() {
                    println!("  near {near:?}");
                }
            }
            if args.adjudicate && tick >= 2 * 45 * 60 {
                for team in 0..2 {
                    let other = 1 - team;
                    let verdict = if team == 0 { "loss" } else { "win" };
                    if yards[team] == 0 && yards[other] > 0 && worth[team] < worth[other] {
                        result = verdict;
                        reason = "yard".into();
                    }
                    if worth[team] * 2 < worth[other] {
                        behind[team] += 1;
                    } else {
                        behind[team] = 0;
                    }
                    if behind[team] >= 6 && reason.is_empty() {
                        result = verdict;
                        reason = "worth".into();
                    }
                }
            }
            if score_at.is_some_and(|at| tick >= at) && reason.is_empty() {
                result = if worth[0] > worth[1] { "win" } else { "loss" };
                reason = "score".into();
            }
            if !reason.is_empty() && !defeated(&local) && enemies_left > 0 {
                break;
            }
            reason.clear();
        }
        if defeated(&local) {
            result = "loss";
            break;
        }
        if enemies_left == 0 {
            result = "win";
            break;
        }
    }
    println!(
        "result {result} map={} side={} seed={} tick={tick} game_min={:.1} wall_s={:.1}{} state_hash={:016x}",
        args.map,
        args.side,
        args.seed,
        tick as f64 / 45.0 / 60.0,
        started.elapsed().as_secs_f64(),
        if reason.is_empty() {
            String::new()
        } else {
            format!(" reason={reason}")
        },
        // Compared across platforms (a Linux and a Windows build of the same
        // tree must end a run on the same state; Warpzone matches mix them).
        runtime.simulation.state_hash()
    );
    #[cfg(feature = "telemetry")]
    if args.profile
        && let Some(p) = runtime.simulation.frame_profile().report()
    {
        use vera20k_core::sim::frame_profile::PHASE_KEYS;
        println!(
            "profile frames={} mean_ms={:.2} peak_ms={:.2}",
            p.frames, p.mean_frame_ms, p.peak_frame_ms
        );
        let mut phases: Vec<(&str, f64)> = PHASE_KEYS.iter().copied().zip(p.phases_ms).collect();
        phases.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (key, ms) in phases.iter().take(10) {
            println!("profile {key} {ms:.3} ms");
        }
    }
    Ok(())
}
