use glam::{Vec2, Vec3};

use crate::bot::{Bot, Strategy};
use crate::sim::*;
use crate::world::*;

const DT: f32 = 1.0 / 60.0;
const MAX_BOT_SECS: f32 = 900.0;

fn run(sim: &mut Sim, secs: f32) {
    let steps = (secs / DT).round() as u32;
    for _ in 0..steps {
        sim.step(DT);
    }
}

fn play(seed: u64, strategy: Strategy) -> (Sim, Bot) {
    let mut sim = Sim::new(seed);
    let mut bot = Bot::new(strategy);
    while sim.phase == Phase::Playing && sim.time < MAX_BOT_SECS {
        bot.update(&mut sim);
        sim.step(DT);
        sim.events.clear();
    }
    (sim, bot)
}

/// A sim with the elf loaded up and standing still by the fire, for poking at toyboxes.
fn workshop(seed: u64) -> Sim {
    let mut sim = Sim::new(seed);
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;
    sim
}

/// A free, flat tile near the campfire with free tiles around it.
fn open_tile(sim: &Sim) -> Tile {
    let c = sim.campfire_tile;
    for r in 2..6 {
        for dz in -r..=r {
            for dx in -r..=r {
                let t = c.offset(dx, dz);
                let clear = (-1..=1).all(|a| (-1..=1).all(|b| sim.site_free(t.offset(a, b))));
                if clear && sim.is_warm(t.center()) {
                    return t;
                }
            }
        }
    }
    panic!("no open tile near camp");
}

// ------------------------------------------------------------------ world

#[test]
fn worlds_are_deterministic_and_seeds_differ() {
    let a = World::generate(42);
    let b = World::generate(42);
    let c = World::generate(43);
    let key = |w: &World| -> Vec<(Tile, u8)> { w.nodes.iter().map(|n| (n.tile, n.amount)).collect() };
    assert_eq!(key(&a), key(&b));
    assert_eq!(a.deposits, b.deposits);
    assert_eq!(a.gremlin_tile, b.gremlin_tile);
    assert_eq!(a.yeti_tile, b.yeti_tile);
    assert_ne!(key(&a), key(&c));
    for x in 0..MAP {
        let p = Vec2::new(x as f32 + 0.3, 31.7);
        assert_eq!(a.height_at(p), b.height_at(p));
    }
}

#[test]
fn every_valley_has_clean_spatial_rings_and_gate_budgets() {
    for seed in 1..=150u64 {
        let w = World::generate(seed * 104_729);
        let camp = w.camp;

        // Camp shelf is clear, flat, and buildable.
        for dz in -3..=3 {
            for dx in -3..=3 {
                let t = camp.offset(dx, dz);
                if t.center().distance(w.centre()) > 4.4 {
                    continue;
                }
                assert!(w.buildable_ground(t), "seed {seed}: camp tile {t:?} not buildable");
                assert!(w.node_at(t).is_none(), "seed {seed}: node on camp tile {t:?}");
            }
        }

        // Gate tiles sit cleanly inside their approach zones on flat buildable snow.
        assert_eq!(
            w.zone_of(w.gremlin_tile.center()),
            0,
            "seed {seed}: gremlin outside Zone 0"
        );
        assert_eq!(w.zone_of(w.yeti_tile.center()), 1, "seed {seed}: yeti outside Zone 1");
        assert!(w.buildable_ground(w.gremlin_tile), "seed {seed}: gremlin tile not snow");
        assert!(w.buildable_ground(w.yeti_tile), "seed {seed}: yeti tile not snow");

        // Campfire glow reaches a healthy pine grove.
        let fire = camp.offset(0, 1).center();
        let mut best = 0;
        for dz in -7..=7 {
            for dx in -7..=7 {
                let t = camp.offset(dx, dz);
                if t.center().distance(fire) < CAMPFIRE_RADIUS - 0.4 && w.buildable_ground(t) && w.node_at(t).is_none()
                {
                    best = best.max(w.count_in_reach(t, NodeKind::Pine));
                }
            }
        }
        assert!(best >= 6, "seed {seed}: best nutcracker site only reaches {best} pines");

        // Ore per zone enforces true spatial progression: Zone 0 opens Gremlin, Zone 0+1 opens Yeti,
        // and Zone 2 is required to finish the 40-bauble Sleigh!
        let ore_in_zone = |z: u8| -> u32 {
            w.ore_nodes
                .iter()
                .map(|id| &w.nodes[*id as usize])
                .filter(|n| w.zone_of(n.tile.center()) == z)
                .map(|n| n.amount as u32)
                .sum()
        };
        let z0 = ore_in_zone(0);
        let z1 = ore_in_zone(1);
        let z2 = ore_in_zone(2);
        assert!(
            (GREMLIN_DEMAND + 8..BAUBLES_GOAL).contains(&z0),
            "seed {seed}: Zone 0 ore {z0} out of spatial budget"
        );
        // Even with Starfall #1 (12 ore), Zone 0 + Zone 1 cannot skip the Yeti to finish the Sleigh.
        assert!(
            z0 + z1 + 12 >= GREMLIN_DEMAND + YETI_DEMAND + 12,
            "seed {seed}: Zone 0+1 ore too tight ({z0}+{z1})"
        );
        assert!(
            z0 + z1 + 12 < BAUBLES_GOAL + GREMLIN_DEMAND + 2,
            "seed {seed}: Zone 0+1 ore ({z0}+{z1}+12) would allow skipping Yeti"
        );
        assert!(z2 >= BAUBLES_GOAL * 2, "seed {seed}: Zone 2 ore {z2} too small");
    }
}

#[test]
fn height_is_continuous_and_raycast_lands_on_the_snow() {
    let w = World::generate(9);
    let mut p = Vec2::new(20.0, 20.0);
    let mut last = w.height_at(p);
    for _ in 0..2000 {
        p += Vec2::new(0.013, 0.021);
        let h = w.height_at(p);
        assert!((h - last).abs() < 0.2, "terrain jumped {} at {p:?}", h - last);
        last = h;
    }

    let target = Vec2::new(47.3, 50.6);
    let aim = w.point(target);
    let eye = aim + Vec3::new(0.0, 12.0, 9.0);
    let hit = w.raycast(eye, aim - eye).expect("ray should hit the ground");
    assert!(hit.distance(aim) < 0.05, "hit {hit:?} vs aim {aim:?}");
    assert!(w.raycast(eye, Vec3::Y).is_none());
}

// -------------------------------------------------------------------- sim

#[test]
fn picking_sees_through_the_boundary_mountains_at_the_southern_rim() {
    for seed in [3u64, 9, 21, 77] {
        let w = World::generate(seed);
        // The elf at the southern rim of the outer basin, the camera where the app puts it.
        let elf = w.point(w.centre() + Vec2::new(0.0, WALK_RADIUS - 1.0));
        let look = elf + Vec3::new(0.0, 0.4, -1.2);
        for reach in [1.0f32, 1.15, 1.6] {
            let eye = look + Vec3::new(0.0, 13.5, 10.0) * reach;
            for (dx, dz) in [(0.0f32, 0.0f32), (-4.0, 0.5), (5.0, -1.0), (2.0, 0.9), (0.0, -6.0)] {
                let aim = w.point(Vec2::new(elf.x + dx, elf.z + dz));
                let hit = w.raycast_pick(eye, aim - eye).expect("pick should land");
                assert!(
                    hit.distance(aim) < 0.8,
                    "seed {seed} reach {reach}: aimed {aim:?}, picked {hit:?}"
                );
            }
        }
        // Pointing at a far slope still lands on it rather than nowhere.
        let eye = w.point(w.centre()) + Vec3::new(0.0, 13.5, 10.0);
        let slope = w.point(w.centre() + Vec2::new(0.0, -(WALK_RADIUS + 5.0)));
        let hit = w.raycast_pick(eye, slope - eye).expect("slope should be pickable");
        assert!(Vec2::new(hit.x, hit.z).distance(w.centre()) > WALK_RADIUS);
    }
}

#[test]
fn cold_bites_harder_in_deeper_rings_and_blackout_returns_you_to_camp() {
    let mut sim = Sim::new(5);
    let c = sim.world.centre();
    let chill0 = sim.chill_at(c + Vec2::new(10.0, 0.0));
    let chill1 = sim.chill_at(c + Vec2::new(24.0, 0.0));
    let chill2 = sim.chill_at(c + Vec2::new(35.0, 0.0));
    assert!(chill0 < chill1 && chill1 < chill2, "chill should deepen spatially");

    run(&mut sim, 1.0);
    assert!(sim.player.in_warmth);
    assert_eq!(sim.player.warmth, 100.0);

    // Stand in the cold inside Zone 0 until blackout.
    sim.player.wood = 7;
    let cold_spot = (0..MAP)
        .flat_map(|z| (0..MAP).map(move |x| Tile::new(x, z)))
        .find(|t| sim.world.zone_of(t.center()) == 0 && !sim.is_warm(t.center()) && sim.site_free(*t))
        .expect("cold Zone 0 spot");
    sim.player.pos = cold_spot.center();
    let mut blacked_out = false;
    for _ in 0..(80.0 / DT) as u32 {
        sim.step(DT);
        if sim.events.contains(&Event::Blackout) {
            blacked_out = true;
            break;
        }
    }
    assert!(blacked_out, "the elf never froze");
    assert_eq!(sim.player.wood, 0, "pockets should be emptied");
    assert!(sim.player.pos.distance(sim.campfire().centre()) < 2.0);
    assert_eq!(sim.stats.blackouts, 1);
    assert_eq!(
        sim.phase,
        Phase::Playing,
        "freezing is a setback, not the end of the run"
    );

    // Freezing costs time as well as pockets: the elf thaws by the fire, deaf to every command.
    let woke_at = sim.player.pos;
    sim.set_goal(Goal::Walk(woke_at + Vec2::new(6.0, 0.0)));
    sim.set_input(Vec2::X, true);
    run(&mut sim, BLACKOUT_THAW_SECS - 0.5);
    assert!(sim.player.thaw > 0.0);
    assert!(sim.player.pos.distance(woke_at) < 0.05, "a thawing elf does not move");
    run(&mut sim, 1.0);
    assert_eq!(sim.player.thaw, 0.0);
    assert!(
        sim.player.pos.distance(woke_at) > 0.5,
        "thawed out, the elf walks again"
    );
}

#[test]
fn each_night_is_colder_and_the_liftoff_night_sets_the_medal() {
    let mut sim = Sim::new(5);
    let c = sim.world.centre();
    let basin = c + Vec2::new(35.0, 0.0);
    assert_eq!(sim.night(), 1);
    assert_eq!(sim.chill_at(basin), ZONE_CHILL[2]);

    // Nightfall is announced once a night, and every night bites harder than the one before.
    let mut last = sim.night_chill();
    run(&mut sim, 1.0);
    for night in 2..=NIGHTS {
        sim.events.clear();
        run(&mut sim, NIGHT_SECS);
        assert_eq!(sim.night(), night);
        assert_eq!(
            sim.events
                .iter()
                .filter(|e| matches!(e, Event::Nightfall { .. }))
                .count(),
            1
        );
        let kind = sim.tonight();
        assert!(sim.events.contains(&Event::Nightfall { night, kind }));
        let chill = sim.night_chill();
        assert!(chill > last, "night {night} is no colder");
        last = chill;
    }
    let last = sim.chill_at(basin);
    // By the twelfth night, an unlit stroll in the Outer Basin is a matter of seconds.
    assert!(100.0 / last < 5.0, "twelfth-night basin lasts {:.1}s", 100.0 / last);
    assert_eq!(sim.phase, Phase::Playing);
    assert!(sim.secs_to_dawn() < NIGHT_SECS);

    assert_eq!(night_at(0.0), 1);
    assert_eq!(night_at(NIGHT_SECS - 0.01), 1);
    assert_eq!(night_at(NIGHT_SECS), 2);
    assert_eq!(Medal::for_night(1), Some(Medal::Gold));
    assert_eq!(Medal::for_night(GOLD_NIGHT), Some(Medal::Gold));
    assert_eq!(Medal::for_night(GOLD_NIGHT + 1), Some(Medal::Silver));
    assert_eq!(Medal::for_night(SILVER_NIGHT + 1), Some(Medal::Bronze));
    assert_eq!(Medal::for_night(NIGHTS), Some(Medal::Bronze));
    assert_eq!(Medal::for_night(NIGHTS + 1), None);
    assert_eq!(Medal::for_night(0), None, "no medal before lift-off");
}

#[test]
fn campfire_burns_down_to_embers_and_can_be_fed() {
    let mut sim = Sim::new(5);
    let fire = sim.campfire_tile;
    assert_eq!(sim.campfire().heat_radius(), CAMPFIRE_RADIUS);
    run(&mut sim, 10.0 * BURN_SECS + 1.0);
    assert!(!sim.campfire().lit());
    assert_eq!(sim.campfire().heat_radius(), EMBER_RADIUS);
    assert!(sim.events.contains(&Event::FireLow { tile: fire }));
    assert!(sim.events.contains(&Event::FireOut { tile: fire }));

    sim.player.wood = 5;
    sim.set_goal(Goal::Use(fire));
    run(&mut sim, 4.0);
    assert_eq!(sim.player.wood, 0);
    assert!(sim.campfire().fuel > 4.0);
    assert_eq!(sim.goal, Goal::None);
}

#[test]
fn building_checks_locked_zones_ground_reach_and_refunds() {
    let mut sim = Sim::new(3);
    let spot = open_tile(&sim);
    assert_eq!(sim.build(Kind::NutcrackerBox, spot), Err(BuildError::NeedWood));
    sim.player.wood = WOOD_CAP;
    assert_eq!(sim.build(Kind::Workshop, spot), Err(BuildError::NeedOre));
    assert_eq!(
        sim.build(Kind::NutcrackerBox, sim.campfire_tile),
        Err(BuildError::Occupied)
    );
    assert_eq!(
        sim.build(Kind::NutcrackerBox, sim.sleigh_tile.offset(2, 1)),
        Err(BuildError::Occupied)
    );
    // Cannot build in locked Zone 1 before satisfying the Gremlin!
    let z1_tile = sim.world.deposits[1];
    sim.player.pos = sim.gremlin_tile.center();
    assert_eq!(sim.build(Kind::Trampoline, z1_tile), Err(BuildError::ZoneLocked));

    sim.player.pos = spot.center();
    assert_eq!(sim.build(Kind::NutcrackerBox, spot), Ok(()));
    assert_eq!(sim.player.wood, WOOD_CAP - 6);
    assert_eq!(sim.toys().len(), TOYS_PER_BOX as usize);
    assert!(sim.remove(spot));
    assert!(sim.toys().is_empty());
    assert_eq!(sim.player.wood, WOOD_CAP);
    assert!(!sim.remove(sim.campfire_tile));
    assert!(!sim.remove(sim.sleigh_tile));
    assert!(!sim.remove(sim.gremlin_tile));
    assert!(!sim.remove(sim.yeti_tile));
}

#[test]
fn christmas_light_chains_warm_the_corridor_and_go_dark_when_unfed() {
    let mut sim = workshop(11);
    let fire = sim.campfire_tile;
    // Place a Yule Brazier 10–11 tiles away from campfire (outside both fire radii at the midpoint,
    // inside LIGHT_CHAIN_RADIUS = 12.5!).
    let brazier = (-12..=12)
        .flat_map(|dz| (-12..=12).map(move |dx| fire.offset(dx, dz)))
        .find(|t| {
            let d = t.dist(fire);
            (10.5..=LIGHT_CHAIN_RADIUS - 0.6).contains(&d) && sim.site_free(*t)
        })
        .expect("brazier spot in light chain range");
    let mid = fire.center().lerp(brazier.center(), 0.68);
    // Midpoint is far enough from Campfire (7.0) and unlit Brazier to be cold before lighting.
    assert!(
        !sim.is_warm(mid),
        "midpoint should start cold before Christmas lights are lit"
    );

    sim.player.pos = brazier.center();
    sim.player.warmth = 100.0;
    sim.build(Kind::Brazier, brazier).unwrap();
    // Unlit brazier creates an unlit strand, still cold.
    assert!(
        sim.light_links()
            .iter()
            .any(|l| !l.lit && ((l.a == fire && l.b == brazier) || (l.b == fire && l.a == brazier)))
    );
    assert!(!sim.is_warm(mid));

    // Feed 1 log into the brazier -> Christmas lights ignite and warm the whole corridor!
    sim.player.wood = 1;
    sim.set_goal(Goal::Use(brazier));
    run(&mut sim, 1.5);
    assert!(sim.structure_at(brazier).unwrap().lit());
    assert!(
        sim.light_links()
            .iter()
            .any(|l| l.lit && ((l.a == fire && l.b == brazier) || (l.b == fire && l.a == brazier)))
    );
    assert!(sim.is_warm(mid), "lit Christmas-light strand should warm the corridor");

    // A lit garland is also a road: the elf walks it faster than open snow.
    let along = (fire.center() - brazier.center()).normalize();
    sim.player.pos = fire.center().lerp(brazier.center(), 0.8);
    sim.set_input(along, false);
    run(&mut sim, 0.5);
    assert!(sim.player.on_lights);
    let lit_speed = sim.player.vel.length();
    assert!(
        (lit_speed - WALK_SPEED * LIGHT_ROAD_BOOST).abs() < 0.05,
        "speed on lights {lit_speed}"
    );
    sim.set_input(Vec2::ZERO, false);

    // Let the single log burn out -> strand dims and corridor chills again.
    run(&mut sim, BRAZIER_BURN_SECS + 1.0);
    assert!(!sim.structure_at(brazier).unwrap().lit());
    assert!(!sim.is_warm(mid));
    sim.player.pos = fire.center().lerp(brazier.center(), 0.8);
    sim.set_input(along, false);
    run(&mut sim, 0.5);
    assert!(!sim.player.on_lights);
    assert!(sim.player.vel.length() <= WALK_SPEED + 0.05, "a dark strand is no road");
}

#[test]
fn gremlin_gate_blocks_zone_1_until_baubles_delivered_then_boosts_toys() {
    let mut sim = workshop(7);
    assert_eq!(sim.unlocked_zone(), 0);

    // Trying to walk past the Gremlin into Zone 1 is blocked by the pass barrier.
    let past_gremlin = sim.world.centre()
        + Vec2::new(sim.world.gremlin_angle.cos(), sim.world.gremlin_angle.sin()) * (INNER_RIDGE_R + 4.0);
    sim.player.pos =
        sim.gremlin_tile.center() - Vec2::new(sim.world.gremlin_angle.cos(), sim.world.gremlin_angle.sin()) * 1.2;
    sim.set_goal(Goal::Walk(past_gremlin));
    run(&mut sim, 4.0);
    assert_eq!(
        sim.world.zone_of(sim.player.pos),
        0,
        "player must not pass into Zone 1 before satisfying the Gremlin"
    );

    // Hand-deliver 6 Baubles to the Gremlin Gatekeeper!
    sim.player.baubles = GREMLIN_DEMAND;
    sim.player.warmth = 100.0;
    sim.set_goal(Goal::Use(sim.gremlin_tile));
    run(&mut sim, 4.0);
    assert!(sim.gremlin_unlocked(), "Gremlin should open after 6 Baubles");
    assert_eq!(sim.unlocked_zone(), 1);
    assert!(sim.events.contains(&Event::GateOpened {
        tile: sim.gremlin_tile,
        kind: Kind::GremlinGate
    }));

    // Friendly Gremlin radiates warmth AND boosts crafting speed nearby!
    assert!(sim.is_warm(sim.gremlin_tile.center() + Vec2::new(3.0, 0.0)));
    assert!(sim.gremlin_speed_at(sim.gremlin_tile.center() + Vec2::new(2.0, 0.0)) > 1.5);

    // Now walking through the Gremlin Pass into Zone 1 succeeds!
    sim.player.warmth = 100.0;
    sim.set_goal(Goal::Walk(past_gremlin));
    run(&mut sim, 5.0);
    assert_eq!(sim.world.zone_of(sim.player.pos), 1, "Zone 1 should now be walkable");
}

#[test]
fn yeti_requires_christmas_lights_and_baubles_then_belly_bounces_ten_tiles() {
    let mut sim = workshop(9);
    // Unlock Gremlin first so we can approach the Yeti Crossing.
    sim.player.pos =
        sim.gremlin_tile.center() - Vec2::new(sim.world.gremlin_angle.cos(), sim.world.gremlin_angle.sin()) * 1.2;
    sim.player.baubles = GREMLIN_DEMAND;
    sim.set_goal(Goal::Use(sim.gremlin_tile));
    run(&mut sim, 3.0);
    assert!(sim.gremlin_unlocked());

    // Deliver all 10 Baubles to the Yeti WITHOUT Christmas lights -> still locked!
    let approach = sim.yeti_tile.center() - Vec2::new(sim.world.yeti_angle.cos(), sim.world.yeti_angle.sin()) * 1.4;
    sim.player.pos = approach;
    sim.player.warmth = 100.0;
    sim.player.baubles = BAUBLE_CAP;
    sim.set_goal(Goal::Use(sim.yeti_tile));
    run(&mut sim, 3.0);
    sim.player.baubles = YETI_DEMAND - BAUBLE_CAP;
    sim.set_goal(Goal::Use(sim.yeti_tile));
    run(&mut sim, 2.0);
    assert_eq!(sim.yeti().offered, YETI_DEMAND);
    assert!(!sim.yeti_lit);
    assert!(!sim.yeti_unlocked(), "Yeti should wait for a lit Christmas-light chain");

    // String lit Yule Braziers from Campfire -> Friendly Gremlin -> Yeti Crossing!
    let mut last = sim.campfire_tile;
    for target in [sim.gremlin_tile, sim.yeti_tile] {
        while last.dist(target) > LIGHT_CHAIN_RADIUS - 0.8 {
            let frac = ((LIGHT_CHAIN_RADIUS - 2.4) / last.dist(target)).clamp(0.3, 0.8);
            let ideal = last.center().lerp(target.center(), frac);
            let b = (-4..=4)
                .flat_map(|dz| (-4..=4).map(move |dx| Tile::of(ideal).offset(dx, dz)))
                .find(|t| sim.site_free(*t) && t.dist(last) <= LIGHT_CHAIN_RADIUS - 0.5)
                .expect("brazier site along light chain");
            sim.player.pos = b.center();
            sim.player.wood = WOOD_CAP;
            sim.player.warmth = 100.0;
            sim.build(Kind::Brazier, b).unwrap();
            sim.set_goal(Goal::Use(b));
            run(&mut sim, 1.5);
            last = b;
        }
        last = target;
    }

    run(&mut sim, 0.5);
    assert!(sim.yeti_lit, "connected Christmas-light chain should reach the Yeti");
    assert!(
        sim.yeti_unlocked(),
        "Yeti should awaken once both lights and 10 Baubles are met"
    );
    assert_eq!(sim.unlocked_zone(), 2);

    // Friendly Yeti Belly-Bounce Relay bridges > BOUNCE_RADIUS (up to 10.5 tiles)!
    let far_pad = (-10..=10)
        .flat_map(|dz| (-10..=10).map(move |dx| sim.yeti_tile.offset(dx, dz)))
        .find(|t| {
            let d = t.dist(sim.yeti_tile);
            d > BOUNCE_RADIUS + 2.0 && d <= YETI_BOUNCE_RADIUS - 0.5 && sim.trampoline_free(*t)
        })
        .expect("trampoline tile inside Yeti's 10.5-tile belly-bounce ring");
    sim.player.pos = far_pad.center();
    sim.player.wood = WOOD_CAP;
    sim.player.warmth = 100.0;
    sim.build(Kind::Trampoline, far_pad).unwrap();
    let links = sim.linked_structures(sim.yeti_tile);
    assert!(
        links.iter().any(|(t, k)| *t == far_pad && *k == Kind::Trampoline),
        "friendly Yeti should link across {:.1} tiles via belly-bounce",
        far_pad.dist(sim.yeti_tile)
    );
}

#[test]
fn starfall_streaks_down_and_spawns_warm_star_ore_craters() {
    let mut sim = workshop(13);
    let ore_before = sim.world.ore_nodes.len();
    let target = sim.trigger_starfall(1, 3, 5).expect("Zone 1 starfall site");
    assert_eq!(sim.falling_stars().len(), 1);
    assert!(sim.events.contains(&Event::StarfallStarted { target, zone: 1 }));

    run(&mut sim, STARFALL_FLIGHT_SECS + 0.3);
    assert!(sim.falling_stars().is_empty());
    assert!(
        sim.world.ore_nodes.len() > ore_before,
        "Starfall should spawn new StarOre nodes"
    );
    assert!(
        sim.is_warm(target.center()),
        "fresh Starfall crater should radiate warmth"
    );
    assert!(
        sim.events.iter().any(
            |e| matches!(e, Event::StarfallLanded { tile, zone: 1, boulders } if *tile == target && *boulders >= 2)
        )
    );
}

#[test]
fn trampolines_prioritize_unsatisfied_gremlin_then_route_baubles_to_sleigh() {
    let mut sim = workshop(3);
    let bench = sim.campfire_tile.offset(2, 2);
    sim.build(Kind::Workshop, bench).unwrap();
    // Link Workshop to both Sleigh AND Gremlin Gate via trampolines.
    let to_sleigh = sim.route_trampolines(bench, sim.sleigh_tile, &[bench], &[]).unwrap();
    let to_gremlin = sim
        .route_trampolines(bench, sim.gremlin_tile, &[bench], &to_sleigh)
        .unwrap();
    for t in to_sleigh.into_iter().chain(to_gremlin) {
        if sim.structure_at(t).is_none() {
            sim.player.pos = t.center();
            sim.player.wood = WOOD_CAP;
            sim.player.warmth = 100.0;
            sim.build(Kind::Trampoline, t).unwrap();
        }
    }

    // Feed Workshop enough wood & ore for 8 Baubles -> first 6 MUST unlock Gremlin, rest go to Sleigh!
    sim.player.pos = bench.center();
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;
    sim.player.warmth = 100.0;
    sim.set_goal(Goal::Use(bench));
    run(&mut sim, 3.0);
    run(&mut sim, WORKSHOP_SECS * 6.0 + 6.0);
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;
    sim.set_goal(Goal::Use(bench));
    run(&mut sim, 2.0);
    run(&mut sim, WORKSHOP_SECS * 4.0 + 8.0);

    assert!(
        sim.gremlin_unlocked(),
        "trampoline network should prioritize Gremlin Gate before Sleigh (offered={})",
        sim.gremlin().offered
    );
    assert!(
        sim.delivered >= 1,
        "after Gremlin opens, Baubles should flow automatically into the Sleigh"
    );
}

#[test]
fn toyboxes_only_march_out_in_the_warm() {
    let mut sim = workshop(11);
    let cold_site = (0..MAP)
        .flat_map(|z| (0..MAP).map(move |x| Tile::new(x, z)))
        .find(|t| {
            sim.site_free(*t)
                && !sim.is_warm(t.center())
                && sim.world.count_in_reach(*t, NodeKind::Pine) >= 3
                && sim
                    .world
                    .nodes
                    .iter()
                    .all(|n| n.kind != NodeKind::StarOre || n.tile.dist(*t) > 9.0)
        })
        .expect("a cold grove");
    sim.player.pos = cold_site.center() + Vec2::new(1.2, 0.0);
    sim.player.warmth = 100.0;
    sim.build(Kind::NutcrackerBox, cold_site).unwrap();
    run(&mut sim, 8.0);
    assert_eq!(sim.structure_at(cold_site).unwrap().status, Status::Cold);
    assert!(sim.toys().iter().all(|t| t.state == ToyState::Inside));
}

#[test]
fn star_ore_keeps_you_warm_until_it_is_mined_out() {
    let mut sim = Sim::new(21);
    let deposit = sim.world.deposits[0];
    assert!(sim.is_warm(deposit.center() + Vec2::new(1.6, 0.0)));
    for id in sim.world.ore_nodes.clone() {
        if sim.world.nodes[id as usize].tile.cheb(deposit) <= 1 {
            while sim.world.nodes[id as usize].amount > 0 {
                sim.world.take_from(id);
            }
        }
    }
    sim.step(DT);
    assert!(!sim.is_warm(deposit.center() + Vec2::new(1.6, 0.0)));
}

#[test]
fn walking_routes_around_the_sleigh() {
    let mut sim = Sim::new(8);
    let north = sim.sleigh_tile.offset(1, -2).center();
    sim.set_goal(Goal::Walk(north));
    run(&mut sim, 6.0);
    assert!(sim.player.pos.distance(north) < 0.3, "ended at {:?}", sim.player.pos);
    assert_eq!(sim.goal, Goal::None);
}

#[test]
fn keyboard_use_picks_what_is_in_front() {
    let mut sim = Sim::new(8);
    sim.player.wood = 3;
    sim.player.pos = sim.campfire_tile.center() + Vec2::new(0.0, 1.0);
    sim.player.facing = Vec2::new(0.0, -1.0);
    assert_eq!(sim.focus(), Some(sim.campfire_tile));
    let fuel = sim.campfire().fuel;
    for _ in 0..60 {
        sim.set_input(Vec2::ZERO, true);
        sim.step(DT);
    }
    assert_eq!(sim.player.wood, 0);
    assert!(sim.campfire().fuel > fuel + 1.5);
}

#[test]
fn sleigh_baubles_can_be_taken_back_empty_handed_for_gremlin() {
    let mut sim = workshop(7);
    let sleigh = sim.sleigh_tile;
    sim.player.pos = sleigh.offset(0, 2).center();
    sim.player.baubles = GREMLIN_DEMAND;

    // Depositing baubles into the Sleigh stops cleanly once pockets are empty (no oscillation).
    sim.set_goal(Goal::Use(sleigh));
    run(&mut sim, 3.0);
    assert_eq!(sim.delivered, GREMLIN_DEMAND);
    assert_eq!(sim.player.baubles, 0);
    assert_eq!(sim.goal, Goal::None);

    // Tapping the Sleigh empty-handed pulls those baubles back out (up to BAUBLE_CAP).
    assert!(sim.usable(sleigh));
    sim.set_goal(Goal::Use(sleigh));
    run(&mut sim, 3.0);
    assert_eq!(sim.delivered, 0);
    assert_eq!(sim.player.baubles, GREMLIN_DEMAND);
    assert_eq!(sim.goal, Goal::None);

    // Handing the retrieved baubles to the Gremlin opens Zone 1!
    sim.player.pos =
        sim.gremlin_tile.center() - Vec2::new(sim.world.gremlin_angle.cos(), sim.world.gremlin_angle.sin()) * 1.2;
    sim.player.warmth = 100.0;
    sim.set_goal(Goal::Use(sim.gremlin_tile));
    run(&mut sim, 3.0);
    assert!(sim.gremlin_unlocked());
}

#[test]
fn rescue_starfall_prevents_softlock_when_zone_0_ore_is_lost() {
    let mut sim = Sim::new(17);
    // Simulate all Zone 0 star-ore being mined and lost (e.g. to blackouts) before opening Gremlin.
    for id in sim.world.ore_nodes.clone() {
        let tile = sim.world.nodes[id as usize].tile;
        if sim.world.zone_of(tile.center()) == 0 {
            while sim.world.nodes[id as usize].amount > 0 {
                sim.world.take_from(id);
            }
        }
    }
    assert_eq!(sim.player.ore, 0);
    assert_eq!(sim.player.baubles, 0);
    assert_eq!(sim.delivered, 0);

    run(&mut sim, STARFALL_FLIGHT_SECS + 1.0);
    let z0_ore: u32 = sim
        .world
        .ore_nodes
        .iter()
        .map(|id| &sim.world.nodes[*id as usize])
        .filter(|n| sim.world.zone_of(n.tile.center()) == 0)
        .map(|n| n.amount as u32)
        .sum();
    assert!(
        z0_ore >= GREMLIN_DEMAND + 2,
        "rescue Starfall should restore enough Zone 0 ore to unlock Gremlin (got {z0_ore})"
    );
    assert!(
        sim.events
            .iter()
            .any(|e| matches!(e, Event::StarfallLanded { zone: 0, .. }))
    );
}

#[test]
fn ore_sunk_into_toyboxes_does_not_summon_free_starfalls() {
    let mut sim = Sim::new(7);
    sim.set_calendar([NightKind::Still; NIGHTS as usize]);
    // Mine out the whole Inner Clearing and sink every ore into Tin-Bot Toyboxes, which refund in
    // full when packed up. Nothing is lost, so no rescue Starfall is owed.
    let mut mined = 0;
    for id in sim.world.ore_nodes.clone() {
        if sim.world.zone_of(sim.world.nodes[id as usize].tile.center()) == 0 {
            while sim.world.nodes[id as usize].amount > 0 {
                sim.world.take_from(id);
                mined += 1;
            }
        }
    }
    let sites: Vec<Tile> = (-9..=9)
        .flat_map(|dz| (-9..=9).map(move |dx| (dx, dz)))
        .map(|(dx, dz)| sim.campfire_tile.offset(dx, dz))
        .filter(|t| sim.site_free(*t))
        .take(mined / 2)
        .collect();
    assert_eq!(sites.len(), mined / 2);
    for t in &sites {
        sim.player.wood = 8;
        sim.player.ore = 2;
        sim.player.pos = t.center() + Vec2::new(1.2, 0.0);
        sim.build(Kind::MinerBox, *t).unwrap();
    }
    assert_eq!(sim.player.ore, 0);
    // Give the scripted first Starfall (a Mid-Valley one at 40 s) time to pass as well.
    let mut landed_in_clearing = 0;
    for _ in 0..(60.0 / DT) as u32 {
        sim.step(DT);
        landed_in_clearing += sim
            .events
            .iter()
            .filter(|e| matches!(e, Event::StarfallLanded { zone: 0, .. }))
            .count();
        sim.events.clear();
    }
    assert_eq!(landed_in_clearing, 0, "refundable ore was counted as lost");
}

#[test]
fn buildings_can_be_moved_preserving_state_and_updating_links() {
    let mut sim = workshop(5);
    let a = open_tile(&sim);
    let b = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| sim.campfire_tile.offset(dx, dz)))
        .find(|t| *t != a && t.dist(a) >= 3.0 && sim.site_free(*t))
        .expect("second open tile near camp");

    // Workshop preserves stocked wood/ore when moved even if the elf walks far away.
    sim.player.pos = a.center();
    sim.build(Kind::Workshop, a).unwrap();
    sim.player.wood = 4;
    sim.player.ore = 3;
    sim.set_goal(Goal::Use(a));
    run(&mut sim, 2.0);
    let (w_before, o_before) = {
        let s = sim.structure_at(a).unwrap();
        (s.wood, s.ore)
    };
    assert!(w_before > 0 && o_before > 0);
    // The elf carries it, so both ends must be within reach: no dragging things across the valley.
    sim.player.pos = sim.gremlin_tile.center();
    assert!(a.center().distance(sim.player.pos) > BUILD_REACH);
    assert_eq!(sim.move_structure(a, b), Err(BuildError::TooFar));
    assert!(!sim.remove(a), "packing up needs reach too");
    sim.player.pos = a.center();
    assert_eq!(sim.move_structure(a, b), Ok(()));
    assert!(sim.structure_at(a).is_none());
    let moved = sim.structure_at(b).expect("workshop at new tile");
    assert_eq!(moved.kind, Kind::Workshop);
    assert_eq!((moved.wood, moved.ore), (w_before, o_before));
    assert!(sim.events.contains(&Event::Moved {
        from: a,
        to: b,
        kind: Kind::Workshop
    }));

    // NutcrackerBox moves its wind-up toys' home_tile along with it.
    sim.player.pos = a.center();
    sim.player.wood = WOOD_CAP;
    sim.build(Kind::NutcrackerBox, a).unwrap();
    let c = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| sim.campfire_tile.offset(dx, dz)))
        .find(|t| *t != a && *t != b && sim.site_free(*t))
        .expect("third open tile");
    assert_eq!(sim.move_structure(a, c), Ok(()));
    assert!(sim.toys().iter().all(|t| t.home_tile == c));

    // A moved Brazier takes a moment to set up: it gives no heat or light until it has.
    sim.player.pos = a.center();
    sim.player.wood = WOOD_CAP;
    sim.build(Kind::Brazier, a).unwrap();
    sim.set_goal(Goal::Use(a));
    run(&mut sim, 1.0);
    assert!(sim.structure_at(a).unwrap().lit());
    let d = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| sim.campfire_tile.offset(dx, dz)))
        .find(|t| ![a, b, c].contains(t) && sim.site_free(*t))
        .expect("fourth open tile");
    assert_eq!(sim.move_structure(a, d), Ok(()));
    let moved = sim.structure_at(d).unwrap();
    assert!(moved.setting_up() && !moved.lit() && moved.heat_radius() == 0.0);
    run(&mut sim, MOVE_SETUP_SECS + 0.1);
    assert!(sim.structure_at(d).unwrap().lit());
    assert!(sim.remove(d));

    // Preview links ignore the source tile being dragged (no self-link ghost).
    sim.player.pos = a.center();
    sim.player.wood = WOOD_CAP;
    sim.build(Kind::Trampoline, a).unwrap();
    let pad_dest = (-3..=3)
        .flat_map(|dz| (-3..=3).map(move |dx| a.offset(dx, dz)))
        .find(|t| *t != a && sim.trampoline_free(*t))
        .expect("nearby trampoline tile");
    let preview = sim.bounce_links_for_ignoring(Kind::Trampoline, pad_dest, Some(a));
    assert!(
        preview.iter().all(|(from, to, _)| *from != a && *to != a),
        "dragging a trampoline must not preview a bounce arc to its own old tile"
    );

    // Fixed landmarks and locked zones cannot be moved / moved into.
    assert!(sim.move_structure(sim.campfire_tile, pad_dest).is_err());
    assert!(sim.move_structure(sim.sleigh_tile, pad_dest).is_err());
    assert!(sim.move_structure(sim.gremlin_tile, pad_dest).is_err());
    assert_eq!(sim.move_structure(a, b), Err(BuildError::Occupied));
    assert_eq!(
        sim.move_structure(a, sim.world.deposits[1]),
        Err(BuildError::ZoneLocked)
    );
}

#[test]
fn a_thawing_elf_cannot_build_move_or_pack_up() {
    // A Fur Coat spares the pockets, so only the thaw itself stands between a frozen elf and the
    // build bar. "The elf can do nothing until it runs out" covers its hands as well as its feet.
    let mut sim = workshop(5);
    sim.set_calendar([NightKind::Still; NIGHTS as usize]);
    sim.grant_gift(Gift::FurCoat);
    let a = open_tile(&sim);
    sim.player.pos = a.center() + Vec2::new(1.2, 0.0);
    sim.build(Kind::Trampoline, a).unwrap();

    // Freeze far from camp; the elf wakes beside the campfire with everything still in its pockets.
    sim.player.pos = sim.world.centre() + Vec2::new(0.0, 35.0);
    sim.player.warmth = 0.5;
    run(&mut sim, 1.0);
    assert_eq!(sim.stats.blackouts, 1);
    assert!(sim.player.thaw > 0.0);
    assert_eq!(sim.player.wood, WOOD_CAP - Kind::Trampoline.cost().0);

    let b = (-4..=4)
        .flat_map(|dz| (-4..=4).map(move |dx| a.offset(dx, dz)))
        .find(|t| *t != a && sim.site_free(*t) && t.center().distance(sim.player.pos) < BUILD_REACH - 1.0)
        .expect("a free tile in reach of the thawing elf");
    assert!(a.center().distance(sim.player.pos) < BUILD_REACH);
    let wood = sim.player.wood;
    assert!(sim.build(Kind::Brazier, b).is_err(), "built a Brazier while thawing");
    assert!(sim.move_structure(a, b).is_err(), "moved a Trampoline while thawing");
    assert!(!sim.remove(a), "packed up a Trampoline while thawing");
    assert!(sim.structure_at(b).is_none());
    assert_eq!(sim.structure_at(a).map(|s| s.kind), Some(Kind::Trampoline));
    assert_eq!(sim.player.wood, wood);

    // Thawed out, the same hands work again.
    run(&mut sim, BLACKOUT_THAW_SECS);
    assert_eq!(sim.player.thaw, 0.0);
    assert_eq!(sim.move_structure(a, b), Ok(()));
    assert!(sim.remove(b));
}

#[test]
fn the_recorded_best_time_stays_in_the_night_it_was_flown_on() {
    // The best time is saved as whole seconds and shown back as "Best: Night N (m:ss)". A lift-off
    // in the last half second of a night must not be recorded as the first second of the next.
    for night in 1..=NIGHTS {
        for back in [0.01, 0.3, 0.49, 0.5, 0.75, 1.0, 20.0] {
            let clear_secs = NIGHT_SECS * night as f32 - back;
            assert_eq!(night_at(clear_secs), night);
            let recorded = record_secs(clear_secs);
            assert_eq!(
                night_at(recorded as f32),
                night,
                "a Night {night} lift-off at {clear_secs}s was recorded as {recorded}s"
            );
            assert_eq!(
                Medal::for_night(night_at(recorded as f32)),
                Medal::for_night(night),
                "the record at {clear_secs}s shows the wrong medal night"
            );
        }
    }
}

// ------------------------------------------------------------------ nights, gifts and dawn

#[test]
fn dawn_ends_the_run_whether_or_not_the_sleigh_flew() {
    let mut sim = Sim::new(5);
    sim.delivered = 17;
    run(&mut sim, DAWN_SECS - 1.0);
    assert_eq!(sim.phase, Phase::Playing);
    assert_eq!(sim.night(), NIGHTS);
    sim.events.clear();
    run(&mut sim, 2.0);
    assert_eq!(sim.phase, Phase::Dawn);
    assert_eq!(
        sim.events,
        vec![Event::Dawn],
        "dawn is announced once, with no thirteenth nightfall"
    );
    assert_eq!(sim.stats.clear_night, 0, "no lift-off night, so no medal");
    assert_eq!(sim.delivered, 17, "what was hung stays on the card");

    // Nothing moves after dawn, and the last gift is gone with the night.
    let frozen = sim.time;
    assert_eq!(sim.gift_offer(), None);
    assert_eq!(sim.choose_gift(0), None);
    run(&mut sim, 5.0);
    assert_eq!(sim.time, frozen);

    // A Sleigh that is full a moment before dawn still flies.
    let mut sim = Sim::new(5);
    run(&mut sim, DAWN_SECS - 1.0);
    sim.delivered = BAUBLES_GOAL;
    run(&mut sim, 0.5);
    assert_eq!(sim.phase, Phase::Won);
    assert_eq!(Medal::for_night(sim.stats.clear_night), Some(Medal::Bronze));
}

#[test]
fn the_north_wind_leaves_a_choice_of_two_gifts_every_nightfall() {
    let mut sim = Sim::new(11);
    run(&mut sim, NIGHT_SECS - 1.0);
    assert_eq!(sim.gift_offer(), None, "the first night brings nothing");
    run(&mut sim, 2.0);
    let first = sim.gift_offer().expect("a gift at the second nightfall");
    assert_ne!(first[0], first[1]);
    assert!(sim.events.contains(&Event::GiftOffered));
    assert_eq!(sim.gifts_waiting(), 1);

    // An unopened gift waits; the next nightfall queues behind it rather than replacing it.
    run(&mut sim, NIGHT_SECS);
    assert_eq!(sim.gift_offer(), Some(first));
    assert_eq!(sim.gifts_waiting(), 2);
    assert_eq!(sim.choose_gift(2), None, "there are only two to choose between");

    // Taking one puts the next on offer at once. A lasting gift is never offered twice.
    let mut taken = Vec::new();
    for round in 0..(NIGHTS - 1) {
        if sim.gift_offer().is_none() {
            run(&mut sim, NIGHT_SECS);
        }
        let offer = sim.gift_offer().expect("an offer every nightfall");
        assert_ne!(offer[0], offer[1]);
        for g in offer {
            assert!(!taken.contains(&g), "round {round}: {g:?} was offered again");
        }
        // Prefer a lasting gift so the pool really does run dry.
        let pick = usize::from(!offer[0].is_lasting() && offer[1].is_lasting());
        let got = sim.choose_gift(pick).unwrap();
        assert_eq!(got, offer[pick]);
        assert!(sim.events.contains(&Event::GiftTaken { gift: got }));
        if got.is_lasting() {
            assert!(sim.has_gift(got));
            taken.push(got);
        }
    }
    assert_eq!(sim.phase, Phase::Playing);
    assert_eq!(sim.gifts_waiting(), 0);
    assert_eq!(sim.gifts(), &taken[..]);
    assert!(
        taken.len() >= Gift::LASTING.len() - 1,
        "only {} lasting gifts in a whole run",
        taken.len()
    );

    // The same valley offers the same gifts to the same choices.
    let offers = |seed: u64| {
        let mut sim = Sim::new(seed);
        let mut seen = Vec::new();
        for _ in 0..4 {
            run(&mut sim, NIGHT_SECS + 0.1);
            seen.push(sim.gift_offer().unwrap());
            sim.choose_gift(0);
        }
        seen
    };
    assert_eq!(offers(11), offers(11));
    assert_ne!(offers(11), offers(12));
}

#[test]
fn every_gift_does_what_it_says() {
    let fresh = || Sim::new(5);
    let basin = fresh().world.centre() + Vec2::new(35.0, 0.0);

    let mut sim = fresh();
    sim.grant_gift(Gift::Snowshoes);
    assert_eq!(sim.walk_speed(), WALK_SPEED * SNOWSHOES_SPEED);
    sim.set_goal(Goal::Walk(sim.player.pos + Vec2::new(0.0, 5.0)));
    run(&mut sim, 0.6);
    assert!((sim.player.vel.length() - WALK_SPEED * SNOWSHOES_SPEED).abs() < 0.05);

    let mut sim = fresh();
    sim.grant_gift(Gift::DeepPockets);
    assert_eq!(sim.player.cap(Item::Wood), 2 * WOOD_CAP);
    assert_eq!(sim.player.cap(Item::Ore), 2 * ORE_CAP);
    assert_eq!(sim.player.cap(Item::Bauble), 2 * BAUBLE_CAP);
    sim.player.wood = WOOD_CAP;
    assert!(sim.player.room(Item::Wood));

    // A Fur Coat halves the cold, and a frozen elf keeps what it was carrying.
    let mut sim = fresh();
    sim.grant_gift(Gift::FurCoat);
    assert_eq!(sim.chill_at(basin), fresh().chill_at(basin) * FUR_COAT_CHILL);
    sim.player.ore = 3;
    sim.player.pos = basin;
    sim.player.warmth = 1.0;
    run(&mut sim, 1.0);
    assert_eq!(sim.stats.blackouts, 1);
    assert_eq!(sim.player.ore, 3);
    assert!(sim.player.thaw > 0.0, "the thaw is still owed");

    // Seasoned Logs: the fire lasts twice as long and throws its glow further.
    let mut sim = fresh();
    sim.grant_gift(Gift::SeasonedLogs);
    let start = sim.campfire().fuel;
    run(&mut sim, BURN_SECS);
    assert!((start - sim.campfire().fuel - 1.0 / SEASONED_BURN).abs() < 0.02);
    assert_eq!(sim.glow_radius(sim.campfire()), CAMPFIRE_RADIUS + SEASONED_GLOW);
    let edge = sim.campfire().centre() + Vec2::new(CAMPFIRE_RADIUS + 1.5, 0.0);
    assert!(sim.is_warm(edge) && !fresh().is_warm(edge));

    let mut sim = fresh();
    sim.grant_gift(Gift::SilverThimble);
    assert_eq!(sim.workshop_secs(), WORKSHOP_SECS / SILVER_THIMBLE_SPEED);
    sim.grant_gift(Gift::TinselRoads);
    assert_eq!(sim.road_boost(), TINSEL_ROAD_BOOST);
    sim.grant_gift(Gift::TinselRoads);
    assert_eq!(sim.gifts().len(), 2, "a lasting gift is held once");

    // Oiled Springs: the same Nutcracker box brings in more wood over the same minute.
    let harvest = |oiled: bool| {
        let mut sim = workshop(3);
        if oiled {
            sim.grant_gift(Gift::OiledSprings);
        }
        let site = (-6..=6)
            .flat_map(|dz| (-6..=6).map(move |dx| (dx, dz)))
            .map(|(dx, dz)| sim.campfire_tile.offset(dx, dz))
            .filter(|t| sim.site_free(*t) && sim.is_warm(t.center()))
            .max_by_key(|t| sim.world.count_in_reach(*t, NodeKind::Pine))
            .unwrap();
        sim.player.pos = site.center() + Vec2::new(1.0, 0.0);
        sim.build(Kind::NutcrackerBox, site).unwrap();
        sim.player.wood = 0;
        let mut taken = 0;
        for _ in 0..12 {
            sim.set_goal(Goal::Use(site));
            run(&mut sim, 5.0);
            taken += sim.player.wood;
            sim.player.wood = 0;
        }
        taken
    };
    let (plain, oiled) = (harvest(false), harvest(true));
    assert!(plain >= 8, "the Nutcrackers barely worked: {plain}");
    assert!(oiled as f32 >= plain as f32 * 1.2, "oiled {oiled} vs plain {plain}");

    // The two instant gifts.
    let mut sim = fresh();
    run(&mut sim, 10.0 * BURN_SECS);
    assert!(sim.embers());
    sim.grant_gift(Gift::YuleLog);
    assert_eq!(sim.campfire().fuel, FUEL_CAP);
    assert_eq!(sim.player.wood, WOOD_CAP);
    assert!(sim.gifts().is_empty(), "an instant gift is not kept");
    let before = sim.falling_stars().len();
    sim.grant_gift(Gift::ShootingStar);
    assert_eq!(sim.falling_stars().len(), before + 1);
    assert_eq!(
        sim.falling_stars().last().unwrap().zone,
        0,
        "it lands in the deepest open ring"
    );
}

#[test]
fn every_valley_has_a_calendar_of_twelve_nights_with_a_forecast() {
    use NightKind::*;
    let mut second_nights = std::collections::HashSet::new();
    for seed in 0..150u64 {
        let cal = night_calendar(seed * 7919 + 1);
        assert_eq!(cal, night_calendar(seed * 7919 + 1), "a valley's calendar replays");
        assert_eq!(cal[0], Still, "the first night is for learning the fire");
        assert!(!cal[1].is_harsh(), "seed {seed}: the second night is harsh");
        assert_eq!(cal[11], Longest);
        let count = |range: std::ops::Range<usize>, kind| cal[range].iter().filter(|k| **k == kind).count();
        // A Gold run (six nights) meets every kind of weather exactly once.
        for kind in [Still, FallingStars, Aurora, Whiteout, Bitter] {
            assert_eq!(count(1..6, kind), 1, "seed {seed}: {kind:?} in nights 2-6");
        }
        // The back half is the harder half: three harsh nights in five, then the Longest.
        assert_eq!(count(6..11, Whiteout), 2);
        assert_eq!(count(6..11, Bitter), 1);
        assert_eq!(count(6..11, FallingStars), 1);
        assert_eq!(count(6..11, Aurora), 1);
        second_nights.insert(cal[1]);
    }
    assert_eq!(second_nights.len(), 3, "valleys open differently");

    // The forecast is always tomorrow night's weather, and there is none on the last night.
    let mut sim = Sim::new(9);
    let cal = night_calendar(9);
    run(&mut sim, 1.0);
    for night in 1..=NIGHTS {
        assert_eq!(sim.night(), night);
        assert_eq!(sim.tonight(), cal[night as usize - 1]);
        assert_eq!(sim.forecast(), cal.get(night as usize).copied());
        if night < NIGHTS {
            run(&mut sim, NIGHT_SECS);
        }
    }
    assert_eq!(sim.forecast(), None);
}

#[test]
fn every_kind_of_night_does_what_it_says() {
    let c = Sim::new(5).world.centre();
    let open = c + Vec2::new(14.0, 0.0);

    // Still: nothing but the night's own chill.
    let mut sim = workshop(5);
    sim.set_tonight(NightKind::Still);
    let calm_chill = sim.chill_at(open);
    let calm_glow = sim.glow_radius(sim.campfire());
    let calm_burn = sim.burn_secs(Kind::Campfire);
    assert_eq!(sim.aurora_speed(), 1.0);

    // Bitter Frost (and the Longest Night): the open bites harder, fires eat faster.
    for kind in [NightKind::Bitter, NightKind::Longest] {
        sim.set_tonight(kind);
        assert!((sim.chill_at(open) - calm_chill * BITTER_CHILL).abs() < 1e-4);
        assert!((sim.burn_secs(Kind::Campfire) - calm_burn / BITTER_BURN).abs() < 1e-4);
        assert_eq!(
            sim.glow_radius(sim.campfire()),
            calm_glow,
            "frost leaves the glow alone"
        );
    }

    // Whiteout: the glow is pulled in, so a toybox at the fringe goes cold and one close in does not,
    // while a lit garland is as warm as ever.
    sim.set_tonight(NightKind::Whiteout);
    assert_eq!(sim.glow_radius(sim.campfire()), calm_glow - WHITEOUT_GLOW_LOSS);
    assert_eq!(sim.chill_at(open), calm_chill, "a whiteout is no colder");
    let fire = sim.campfire_tile.center();
    let fringe = fire + Vec2::new(calm_glow - 0.5, 0.0);
    let close = fire + Vec2::new(calm_glow - WHITEOUT_GLOW_LOSS - 0.5, 0.0);
    assert!(!sim.winds_toys(fringe) && sim.winds_toys(close));
    sim.set_tonight(NightKind::Still);
    assert!(sim.winds_toys(fringe));

    // Northern Lights: a stocked Teddy makes more Baubles in the same time.
    let made = |kind: NightKind| {
        let mut sim = workshop(5);
        sim.set_calendar([kind; NIGHTS as usize]);
        let ws = (0..3)
            .rev()
            .map(|dx| sim.sleigh_tile.offset(dx, 2))
            .find(|t| sim.site_free(*t))
            .unwrap();
        sim.build(Kind::Workshop, ws).unwrap();
        for _ in 0..(30.0 / DT) as u32 {
            sim.player.wood = 6;
            sim.player.ore = 6;
            sim.set_goal(Goal::Use(ws));
            sim.step(DT);
        }
        sim.delivered + sim.player.baubles
    };
    let (calm, aurora) = (made(NightKind::Still), made(NightKind::Aurora));
    assert!(calm >= 5, "a stocked Teddy made only {calm} Baubles in 30 s");
    assert!(aurora as f32 >= calm as f32 * 1.2, "aurora {aurora} vs calm {calm}");

    // Falling Stars: one Starfall at nightfall and one at midnight, in the deepest open ring.
    let mut sim = Sim::new(5);
    let mut cal = [NightKind::Still; NIGHTS as usize];
    cal[1] = NightKind::FallingStars;
    sim.set_calendar(cal);
    let mut landed = Vec::new();
    for _ in 0..(NIGHT_SECS * 2.0 / DT) as u32 {
        sim.step(DT);
        for e in sim.events.drain(..) {
            if let Event::StarfallLanded { zone: 0, .. } = e {
                landed.push(sim.time);
            }
        }
    }
    assert_eq!(landed.len(), 2, "clearing Starfalls at {landed:?}");
    assert!(landed[0] > NIGHT_SECS && landed[0] < NIGHT_SECS + 5.0);
    assert!(landed[1] > NIGHT_SECS * 1.5 && landed[1] < NIGHT_SECS * 1.5 + 5.0);
}

#[test]
fn embers_keep_the_elf_warm_but_stop_the_toyshop() {
    let mut sim = workshop(5);
    let site = (0..3)
        .rev()
        .map(|dx| sim.sleigh_tile.offset(dx, 2))
        .find(|t| sim.site_free(*t))
        .unwrap();
    assert!(site.center().distance(sim.campfire().centre()) < EMBER_RADIUS);
    sim.build(Kind::Workshop, site).unwrap();

    // Let the fire die. The embers still warm the elf, but the Teddy's springs freeze.
    run(&mut sim, 10.0 * BURN_SECS);
    assert!(sim.embers());
    assert!(sim.is_warm(site.center()) && sim.player.in_warmth);
    assert!(!sim.winds_toys(site.center()));
    sim.set_goal(Goal::Use(site));
    run(&mut sim, WORKSHOP_SECS * 3.0);
    let s = sim.structure_at(site).unwrap();
    assert_eq!((s.wood, s.ore, s.status), (6, 6, Status::Cold));
    assert_eq!(sim.delivered, 0, "a Teddy crafted on embers");

    // One log and the toyshop is back, hanging Baubles on the Sleigh beside it.
    sim.player.wood = 2;
    sim.set_goal(Goal::Use(sim.campfire_tile));
    run(&mut sim, WORKSHOP_SECS * 2.0 + 2.0);
    assert!(!sim.embers());
    assert!(sim.delivered >= 2);
}

#[test]
fn packing_up_a_fire_does_not_hand_back_burning_logs() {
    let mut sim = workshop(7919);
    let spot = open_tile(&sim);
    sim.build(Kind::Brazier, spot).unwrap();
    sim.set_goal(Goal::Use(spot));
    run(&mut sim, 4.0);
    assert_eq!(sim.player.wood, 0);
    assert!(sim.structure_at(spot).unwrap().fuel > 10.0);
    // A Brazier is not a chest: only the Brazier itself comes back, so pockets stay inside their cap.
    assert!(sim.remove(spot));
    assert_eq!(sim.player.wood, Kind::Brazier.cost().0);
    assert!(sim.player.wood <= WOOD_CAP);
}

// ---------------------------------------------------------------- spatial progression balance

#[test]
fn toyshop_clears_all_spatial_zones_and_launches_sleigh() {
    let mut golds = 0;
    for seed in 1..=20u64 {
        let (sim, bot) = play(seed * 7919, Strategy::Toyshop);
        assert_eq!(
            sim.phase,
            Phase::Won,
            "seed {seed}: did not win (zone={}, gremlin={}/{}, yeti={}/{} lit={}, delivered={}/{}, {})",
            sim.unlocked_zone(),
            sim.gremlin().offered,
            GREMLIN_DEMAND,
            sim.yeti().offered,
            YETI_DEMAND,
            sim.yeti_lit,
            sim.delivered,
            BAUBLES_GOAL,
            bot.debug(),
        );
        assert!(sim.gremlin_unlocked(), "seed {seed}: Gremlin never unlocked");
        assert!(sim.yeti_unlocked(), "seed {seed}: Yeti never unlocked");
        assert!(sim.stats.starfalls >= 2, "seed {seed}: Starfalls never landed");
        assert!(
            sim.light_links().iter().any(|l| l.lit),
            "seed {seed}: no lit Christmas-light garlands"
        );
        assert_eq!(sim.stats.blackouts, 0, "seed {seed}: bot froze");
        assert_eq!(bot.skipped, 0, "seed {seed}: plan had skipped builds");
        assert!(sim.stats.bounces > 60, "seed {seed}: trampolines barely bounced");
        let medal = Medal::for_night(sim.stats.clear_night);
        assert!(
            medal >= Some(Medal::Silver),
            "seed {seed}: lifted off on night {} ({medal:?})",
            sim.stats.clear_night
        );
        golds += u32::from(medal == Some(Medal::Gold));
    }
    assert!(golds >= 8, "Gold should be within the toyshop's reach: {golds}/20");
}

/// The other half of the balance pair: an elf who never winds up a harvester or lays a trampoline
/// can still do everything (both gates, the lights), but only just beats the dawn, if at all.
#[test]
fn hands_alone_only_just_beat_the_dawn() {
    let seeds = [7919u64, 15838, 23757, 31676];
    let runs: Vec<Sim> = std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .iter()
            .map(|&seed| scope.spawn(move || play(seed, Strategy::HandOnly).0))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (seed, sim) in seeds.iter().zip(&runs) {
        assert_ne!(sim.phase, Phase::Playing, "seed {seed}: the run never ended");
        assert!(
            sim.yeti_unlocked(),
            "seed {seed}: hands alone never reached the Outer Basin"
        );
        assert!(
            sim.delivered >= BAUBLES_GOAL / 2,
            "seed {seed}: only {} hung",
            sim.delivered
        );
        assert_eq!(sim.stats.bounces, 0);
        if sim.phase == Phase::Won {
            assert!(
                sim.stats.clear_night > SILVER_NIGHT,
                "seed {seed}: hand-only kept pace with a toyshop (night {})",
                sim.stats.clear_night
            );
        } else {
            assert_eq!(Medal::for_night(sim.stats.clear_night), None);
        }
    }
}

#[test]
fn whole_runs_replay_identically() {
    let (a, _) = play(31337, Strategy::Toyshop);
    let (b, _) = play(31337, Strategy::Toyshop);
    assert_eq!(a.time, b.time);
    assert_eq!(a.player.pos, b.player.pos);
    assert_eq!(a.stats.built, b.stats.built);
    assert_eq!(a.stats.starfalls, b.stats.starfalls);
    assert_eq!(a.stats.bounces, b.stats.bounces);
}

/// Tuning report: `cargo test -p twelve-nights lab -- --ignored --nocapture`
#[test]
#[ignore]
fn lab() {
    for strategy in [Strategy::Toyshop, Strategy::HandOnly] {
        let mut wins = 0;
        let n = 40u64;
        let mut medals = [0u32; 4];
        for seed in 1..=n {
            let (sim, bot) = play(seed * 7919, strategy);
            let won = sim.phase == Phase::Won;
            wins += won as u32;
            let medal = Medal::for_night(sim.stats.clear_night);
            medals[medal.map_or(0, |m| m as usize + 1)] += 1;
            println!(
                "seed {seed:>2}: {} night {:>2} {:<6} time {:>4.0}s gifts {:?} zone {} del {:>2}/{BAUBLES_GOAL} starfalls {} lights {} bounces {:>3} skip {} blackouts {} [{}]",
                if won { "WON " } else { "fail" },
                sim.night(),
                medal.map_or("-", Medal::name),
                sim.time,
                sim.gifts().iter().map(|g| &g.name()[..4]).collect::<Vec<_>>(),
                sim.unlocked_zone(),
                sim.delivered,
                sim.stats.starfalls,
                sim.light_links().iter().filter(|l| l.lit).count(),
                sim.stats.bounces,
                bot.skipped,
                sim.stats.blackouts,
                bot.debug(),
            );
        }
        println!(
            "{strategy:?}: {wins}/{n} launched; gold {} silver {} bronze {} none {}",
            medals[3], medals[2], medals[1], medals[0]
        );
    }
}

/// What each gift is worth on its own: `cargo test -p twelve-nights gift_lab -- --ignored --nocapture`
#[test]
#[ignore]
fn gift_lab() {
    for strategy in [Strategy::Toyshop, Strategy::HandOnly] {
        let mut rows: Vec<(String, f32, u32)> = Vec::new();
        for gift in std::iter::once(None).chain(Gift::LASTING.into_iter().map(Some)) {
            let (mut total, mut wins) = (0.0, 0);
            for seed in 1..=16u64 {
                let mut sim = Sim::new(seed * 7919);
                let mut bot = Bot::new(strategy);
                bot.refuse_gifts = true;
                if let Some(g) = gift {
                    sim.grant_gift(g);
                }
                while sim.phase == Phase::Playing {
                    bot.update(&mut sim);
                    sim.step(DT);
                    sim.events.clear();
                }
                total += sim.time;
                wins += u32::from(sim.phase == Phase::Won);
            }
            rows.push((gift.map_or("(none)", Gift::name).to_string(), total / 16.0, wins));
        }
        for (name, mean, wins) in rows {
            println!("{strategy:?} {name:<14} mean {mean:>4.0}s  won {wins}/16");
        }
    }
}
