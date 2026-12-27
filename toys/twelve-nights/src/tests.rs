use glam::{Vec2, Vec3};

use crate::bot::{Bot, Strategy};
use crate::sim::*;
use crate::world::*;

const DT: f32 = 1.0 / 60.0;

fn run(sim: &mut Sim, secs: f32) {
    let steps = (secs / DT).round() as u32;
    for _ in 0..steps {
        sim.step(DT);
    }
}

fn play(seed: u64, strategy: Strategy) -> (Sim, Bot) {
    let mut sim = Sim::new(seed);
    let mut bot = Bot::new(strategy);
    while sim.phase == Phase::Playing {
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
    assert_ne!(key(&a), key(&c));
    for x in 0..MAP {
        let p = Vec2::new(x as f32 + 0.3, 31.7);
        assert_eq!(a.height_at(p), b.height_at(p));
    }
}

#[test]
fn every_crash_site_has_what_a_night_needs() {
    for seed in 1..=150u64 {
        let w = World::generate(seed * 104_729);
        let camp = w.camp;

        // The camp shelf is clear, flat and buildable.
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

        // Somewhere inside the campfire's glow a Nutcracker Toybox would reach plenty of pines.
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

        // The first fallen star is a short (cold) walk away and holds enough for the whole job.
        let near = w.deposits[0];
        let d = near.dist(camp);
        assert!((13.0..=21.0).contains(&d), "seed {seed}: near deposit {d} tiles away");
        let ore: u32 = w
            .ore_nodes
            .iter()
            .map(|id| &w.nodes[*id as usize])
            .filter(|n| n.tile.cheb(near) <= 1)
            .map(|n| n.amount as u32)
            .sum();
        assert!(ore >= PARTS_GOAL + 8, "seed {seed}: near deposit only holds {ore} ore");
        assert!(w.deposits.len() >= 3, "seed {seed}: only {} deposits", w.deposits.len());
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
        assert!((h - last).abs() < 0.08, "terrain jumped {} at {p:?}", h - last);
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
fn cold_drains_warmth_and_a_blackout_costs_time_and_cargo() {
    let mut sim = Sim::new(5);
    run(&mut sim, 1.0);
    assert!(sim.player.in_warmth);
    assert_eq!(sim.player.warmth, 100.0);

    // Walk straight out into the dark and stay there.
    sim.player.wood = 7;
    let out = sim.world.centre() + Vec2::new(0.0, 30.0);
    let mut blacked_out = false;
    for _ in 0..(120.0 / DT) as u32 {
        sim.set_goal(Goal::Walk(out));
        let before = sim.time;
        sim.step(DT);
        if sim.events.contains(&Event::Blackout) {
            blacked_out = true;
            assert!(sim.time - before > BLACKOUT_PENALTY_SECS - 0.1);
            break;
        }
    }
    assert!(blacked_out, "the elf never froze");
    assert_eq!(sim.player.wood, 0, "pockets should be emptied");
    assert!(sim.player.pos.distance(sim.campfire().centre()) < 2.0);
    assert_eq!(sim.stats.blackouts, 1);
}

#[test]
fn the_night_gets_colder() {
    let mut sim = Sim::new(5);
    let dusk = sim.chill();
    sim.time = NIGHT_SECS * 0.5;
    let midnight = sim.chill();
    sim.time = NIGHT_SECS * 0.95;
    let small_hours = sim.chill();
    assert!(dusk < midnight && midnight < small_hours);
    assert!(small_hours > dusk * 1.8);
}

#[test]
fn campfire_burns_down_to_embers_and_can_be_fed() {
    let mut sim = Sim::new(5);
    let fire = sim.campfire_tile;
    assert_eq!(sim.campfire().heat_radius(), CAMPFIRE_RADIUS);
    run(&mut sim, 9.0 * BURN_SECS + 1.0);
    assert!(!sim.campfire().lit());
    assert_eq!(sim.campfire().heat_radius(), EMBER_RADIUS);
    assert!(sim.events.contains(&Event::FireLow { tile: fire }));
    assert!(sim.events.contains(&Event::FireOut { tile: fire }));

    sim.player.wood = 5;
    sim.set_goal(Goal::Use(fire));
    run(&mut sim, 4.0);
    assert_eq!(sim.player.wood, 0);
    assert!(sim.campfire().fuel > 4.0);
    assert_eq!(sim.goal, Goal::None, "the errand ends when the wood runs out");
}

#[test]
fn chopping_fills_pockets_then_stops() {
    let mut sim = Sim::new(11);
    let trees: Vec<Tile> = sim
        .world
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Pine && sim.is_warm(n.tile.center()))
        .map(|n| n.tile)
        .collect();
    assert!(trees.len() >= 4);
    let mut chopped = 0;
    for tree in trees {
        sim.set_goal(Goal::Use(tree));
        for _ in 0..(20.0 / DT) as u32 {
            sim.step(DT);
            if sim.goal == Goal::None {
                break;
            }
        }
        chopped += 1;
        if sim.player.wood == WOOD_CAP {
            break;
        }
    }
    assert_eq!(sim.player.wood, WOOD_CAP, "after {chopped} trees");
    assert!(
        sim.events
            .iter()
            .any(|e| matches!(e, Event::PocketsFull { item: Item::Wood }))
    );
    assert_eq!(sim.stats.wood_by_hand, WOOD_CAP);
}

#[test]
fn felled_pines_grow_back() {
    let mut sim = Sim::new(11);
    let id = sim.world.nodes.iter().position(|n| n.kind == NodeKind::Pine).unwrap() as u16;
    let tile = sim.world.nodes[id as usize].tile;
    for _ in 0..PINE_WOOD {
        sim.world.take_from(id);
    }
    assert_eq!(sim.world.nodes[id as usize].amount, 0);
    run(&mut sim, PINE_REGROW_SECS + 1.0);
    assert_eq!(sim.world.nodes[id as usize].amount, PINE_WOOD);
    assert!(sim.events.contains(&Event::NodeChanged { tile }));
}

#[test]
fn building_checks_ground_reach_and_pockets() {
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
    let far = sim.world.deposits[0].offset(3, 0);
    assert_eq!(sim.build(Kind::Trampoline, far), Err(BuildError::TooFar));
    assert_eq!(sim.build(Kind::Trampoline, Tile::new(1, 1)), Err(BuildError::BadGround));

    assert_eq!(sim.build(Kind::NutcrackerBox, spot), Ok(()));
    assert_eq!(sim.player.wood, WOOD_CAP - 6);
    assert_eq!(sim.toys().len(), TOYS_PER_BOX as usize);
    assert_eq!(sim.build(Kind::Trampoline, spot), Err(BuildError::Occupied));

    // Trampolines occupy their tile; everything refunds in full and packs its toys away.
    let pad = spot.step(Dir::N);
    assert_eq!(sim.build(Kind::Trampoline, pad), Ok(()));
    assert_eq!(sim.build(Kind::Trampoline, pad), Err(BuildError::Occupied));
    assert!(sim.remove(pad));
    assert!(sim.remove(spot));
    assert!(sim.toys().is_empty(), "packing up a toybox puts its toys away");
    assert_eq!(sim.player.wood, WOOD_CAP);
    assert!(!sim.remove(sim.campfire_tile));
    assert!(!sim.remove(sim.sleigh_tile));
}

#[test]
fn toyboxes_only_march_out_in_the_warm() {
    let mut sim = workshop(11);
    // Find a spot beside pines but outside every glow.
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
    let box_st = sim.structure_at(cold_site).unwrap();
    assert_eq!(box_st.status, Status::Cold);
    assert_eq!(box_st.out, 0);
    assert!(
        sim.toys().iter().all(|t| t.state == ToyState::Inside),
        "frozen nutcrackers should stay inside the box"
    );

    // Light a brazier next to it and the Nutcrackers march out and chop wood!
    let brazier = Dir::ALL
        .into_iter()
        .map(|d| cold_site.step(d))
        .chain([
            cold_site.offset(1, 1),
            cold_site.offset(-1, -1),
            cold_site.offset(2, 0),
            cold_site.offset(0, 2),
        ])
        .find(|t| sim.site_free(*t))
        .expect("room for a brazier");
    sim.player.wood = WOOD_CAP;
    sim.player.warmth = 100.0;
    sim.build(Kind::Brazier, brazier).unwrap();
    sim.set_goal(Goal::Use(brazier));
    run(&mut sim, 3.0);
    assert!(sim.structure_at(brazier).unwrap().lit());

    let mut saw_outside = false;
    for _ in 0..((NUTCRACKER_WORK_SECS * 2.5 + 3.0) / DT) as u32 {
        sim.step(DT);
        if sim.toys().iter().any(|t| t.state != ToyState::Inside) {
            saw_outside = true;
        }
    }
    assert!(saw_outside, "nutcracker toys never marched out to chop");
    // Because the brazier is adjacent to the NutcrackerBox, wood may be handed directly to the brazier
    // or sit in the box output chute.
    let box_st = sim.structure_at(cold_site).unwrap();
    assert!(
        sim.stats.wood_by_toy >= 2,
        "nutcrackers only brought {} wood",
        sim.stats.wood_by_toy
    );
    assert!(box_st.out as u32 + sim.structure_at(brazier).unwrap().fuel.floor() as u32 >= 2);
}

#[test]
fn star_ore_keeps_you_warm_until_it_is_mined_out() {
    let mut sim = Sim::new(21);
    let deposit = sim.world.deposits[0];
    assert!(sim.is_warm(deposit.center() + Vec2::new(1.6, 0.0)));
    assert!(!sim.is_warm(deposit.center() + Vec2::new(7.0, 0.0)));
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
fn trampolines_bounce_items_across_gaps_without_losing_any() {
    let mut sim = workshop(3);
    // Place a Teddy Workshop away from the sleigh (not touching it) and bridge the gap with a
    // diagonal trampoline chain: Workshop -> pad -> Sleigh.
    let bench = sim.campfire_tile.offset(2, 2);
    assert!(sim.site_free(bench));
    assert!(bench.cheb(sim.sleigh_tile) > 2);
    let pad = sim.campfire_tile.offset(1, -1);
    assert!(sim.trampoline_free(pad));
    assert!(bench.dist(pad) <= BOUNCE_RADIUS);
    assert!(
        sim.structure_at(sim.sleigh_tile)
            .unwrap()
            .nearest_tile(pad.center())
            .dist(pad)
            <= BOUNCE_RADIUS
    );

    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;
    sim.build(Kind::Workshop, bench).unwrap();
    sim.build(Kind::Trampoline, pad).unwrap();
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;

    sim.set_goal(Goal::Use(bench));
    run(&mut sim, 3.0);
    let stocked = {
        let b = sim.structure_at(bench).unwrap();
        b.wood.min(b.ore) as usize
    };
    assert!(stocked >= 4, "workshop only stocked for {stocked}");

    let mut saw_flying = false;
    for _ in 0..((WORKSHOP_SECS * (stocked as f32 + 1.0) + 6.0) / DT) as u32 {
        sim.step(DT);
        if !sim.flying().is_empty() {
            saw_flying = true;
        }
    }
    assert!(saw_flying, "items should fly in parabolic arcs between trampolines");
    assert!(sim.stats.bounces >= stocked as u32 * 2);
    assert_eq!(
        sim.delivered as usize, stocked,
        "every runner should bounce diagonally across the gap into the sleigh"
    );

    // Packing up a trampoline mid-bounce refunds items cleanly without losing any.
    let pad2 = sim.campfire_tile.offset(-2, 1);
    assert!(sim.trampoline_free(pad2));
    sim.player.wood = WOOD_CAP;
    sim.build(Kind::Trampoline, pad2).unwrap();
    let wood_before = sim.player.wood;
    assert!(sim.remove(pad2));
    assert_eq!(sim.player.wood, wood_before + Kind::Trampoline.cost().0);
}

#[test]
fn shared_trampoline_network_routes_wood_between_campfire_and_workshop() {
    let mut sim = workshop(7);
    let bench = sim.sleigh_tile.offset(2, 2);
    sim.build(Kind::Workshop, bench).unwrap();

    // Find a warm Nutcracker site within one trampoline hop of both Campfire and Workshop.
    let fire = sim.campfire_tile;
    let nut_site = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| fire.offset(dx, dz)))
        .find(|t| {
            sim.site_free(*t)
                && sim.is_warm(t.center())
                && sim.world.count_in_reach(*t, NodeKind::Pine) >= 4
                && t.cheb(fire) > 1
                && t.cheb(bench) > 1
        })
        .expect("a warm nutcracker grove");
    // Place one Trampoline bridging nut_site to both Campfire and Workshop.
    let pad = (-5..=5)
        .flat_map(|dz| (-5..=5).map(move |dx| fire.offset(dx, dz)))
        .find(|t| {
            sim.trampoline_free(*t)
                && *t != nut_site
                && t.dist(nut_site) <= BOUNCE_RADIUS
                && t.dist(fire) <= BOUNCE_RADIUS
                && t.dist(bench) <= BOUNCE_RADIUS
        })
        .expect("a shared trampoline spot");

    sim.player.wood = WOOD_CAP;
    sim.player.pos = nut_site.center();
    sim.build(Kind::NutcrackerBox, nut_site).unwrap();
    sim.player.pos = pad.center();
    sim.build(Kind::Trampoline, pad).unwrap();

    // Campfire starts healthy (9.0 fuel), Workshop has 0 wood: wood should route to Workshop first.
    run(&mut sim, 18.0);
    let ws_wood = sim.structure_at(bench).unwrap().wood;
    assert!(ws_wood >= 1, "shared trampoline should route wood to empty workshop");

    // Now simulate a campfire emergency (fuel low): the SAME trampoline should prioritize Campfire!
    // Burn down to low fuel by advancing while keeping workshop stocked.
    run(&mut sim, 70.0);
    assert!(
        sim.campfire().fuel > 2.5,
        "shared trampoline should keep campfire fed (fuel={:.1})",
        sim.campfire().fuel
    );
    assert!(
        sim.structure_at(bench).unwrap().wood >= 2,
        "workshop should also stay stocked from the same trampoline"
    );
}

#[test]
fn bidirectional_trampolines_carry_wood_and_ore_without_deadlock() {
    let mut sim = workshop(5);
    let bench = sim.sleigh_tile.offset(2, 2);
    sim.build(Kind::Workshop, bench).unwrap();

    // Find a warm Nutcracker site near camp and a MinerBox site at the near ore deposit.
    let fire = sim.campfire_tile;
    let nut_site = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| fire.offset(dx, dz)))
        .find(|t| {
            sim.site_free(*t)
                && sim.is_warm(t.center())
                && sim.world.count_in_reach(*t, NodeKind::Pine) >= 4
                && t.cheb(fire) > 1
                && t.cheb(bench) > 1
        })
        .expect("nutcracker site");
    let deposit = sim.world.deposits[0];
    let miner_site = (-3..=3)
        .flat_map(|dz| (-3..=3).map(move |dx| deposit.offset(dx, dz)))
        .find(|t| sim.site_free(*t) && sim.is_warm(t.center()) && sim.world.count_in_reach(*t, NodeKind::StarOre) >= 3)
        .expect("miner site");
    // Place an unlit Yule Brazier out by the miner so wood has to travel OUT along the chain
    // while ore travels BACK along the exact same chain!
    let brazier = (-3..=3)
        .flat_map(|dz| (-3..=3).map(move |dx| miner_site.offset(dx, dz)))
        .find(|t| sim.site_free(*t) && *t != miner_site)
        .expect("brazier site");

    let mut avoid = vec![bench, nut_site, miner_site, brazier];
    let ore_chain = sim
        .route_trampolines(miner_site, bench, &avoid, &[])
        .expect("ore chain");
    let mut reuse = ore_chain.clone();
    avoid.extend(&ore_chain);
    // Connect the NutcrackerBox into the SAME trampoline chain so wood routes out to the brazier
    // along the exact same trampolines that carry ore back to the workshop.
    let wood_chain = sim
        .route_trampolines(nut_site, brazier, &avoid, &reuse)
        .expect("wood chain");
    reuse.extend(&wood_chain);

    let mut all_pads = ore_chain;
    for t in wood_chain {
        if !all_pads.contains(&t) {
            all_pads.push(t);
        }
    }

    // Build everything with full pockets.
    for (kind, tile) in [
        (Kind::NutcrackerBox, nut_site),
        (Kind::MinerBox, miner_site),
        (Kind::Brazier, brazier),
    ]
    .into_iter()
    .chain(all_pads.iter().map(|&t| (Kind::Trampoline, t)))
    {
        sim.player.wood = WOOD_CAP;
        sim.player.ore = ORE_CAP;
        sim.player.warmth = 100.0;
        sim.player.pos = tile.center();
        sim.build(kind, tile).unwrap();
    }

    // Move elf safely back to camp and let the bidirectional network run!
    sim.player.pos = sim.campfire_tile.center() + Vec2::new(1.0, 0.5);
    run(&mut sim, 45.0);

    assert!(
        sim.structure_at(brazier).unwrap().fuel > 0.0,
        "wood should bounce OUT to light the distant brazier"
    );
    assert!(
        sim.stats.ore_by_toy >= 4 && sim.delivered >= 2,
        "ore should bounce BACK along the same trampolines to craft & deliver runners (delivered={}, ore_by_toy={})",
        sim.delivered,
        sim.stats.ore_by_toy
    );
}

#[test]
fn a_teddy_workshop_against_the_sleigh_delivers_runners() {
    let mut sim = workshop(3);
    let bench = sim.sleigh_tile.offset(2, 2);
    sim.build(Kind::Workshop, bench).unwrap();
    sim.set_goal(Goal::Use(bench));
    run(&mut sim, 3.0);
    run(&mut sim, WORKSHOP_SECS * 3.0 + 1.0);
    assert_eq!(sim.delivered, 3);
    assert!(sim.events.iter().any(|e| matches!(
        e,
        Event::Delivered {
            total: 3,
            by_hand: false
        }
    )));

    // And by hand works too.
    sim.player.parts = 2;
    sim.set_goal(Goal::Use(sim.sleigh_tile));
    run(&mut sim, 3.0);
    assert_eq!(sim.player.parts, 0);
    assert!(sim.delivered >= 5);
    assert_eq!(sim.stats.parts_by_hand, 2);
}

#[test]
fn trampoline_routes_chain_across_the_valley_into_the_target() {
    let sim = Sim::new(8);
    let from = (-10..=10)
        .flat_map(|dz| (-10..=10).map(move |dx| sim.campfire_tile.offset(dx, dz)))
        .find(|t| sim.trampoline_free(*t) && t.dist(sim.campfire_tile) > BOUNCE_RADIUS + 2.0)
        .expect("a free tile beyond one bounce");
    let route = sim
        .route_trampolines(from, sim.campfire_tile, &[], &[])
        .expect("a route");
    assert!(!route.is_empty());
    assert!(from.dist(route[0]) <= BOUNCE_RADIUS);
    for pair in route.windows(2) {
        assert!(
            pair[0].dist(pair[1]) <= BOUNCE_RADIUS,
            "consecutive trampolines must be within BOUNCE_RADIUS"
        );
    }
    let last = *route.last().unwrap();
    assert!(last.dist(sim.campfire_tile) <= BOUNCE_RADIUS);
    assert!(route.iter().all(|t| sim.trampoline_free(*t)));

    // The sleigh is three tiles wide: any tile of its footprint within BOUNCE_RADIUS works.
    let to_sleigh = sim.route_trampolines(from, sim.sleigh_tile, &[], &[]).expect("a route");
    let last = *to_sleigh.last().unwrap();
    let sleigh_near = sim.structure_at(sim.sleigh_tile).unwrap().nearest_tile(last.center());
    assert!(last.dist(sleigh_near) <= BOUNCE_RADIUS);
}

#[test]
fn walking_routes_around_the_sleigh() {
    let mut sim = Sim::new(8);
    // From south of the wreck to north of it: straight through is solid sleigh.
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
    assert!(sim.campfire().fuel > fuel + 2.5);
}

// ---------------------------------------------------------------- balance

#[test]
fn the_night_is_lost_at_dawn_if_nothing_is_done() {
    let mut sim = Sim::new(2);
    run(&mut sim, NIGHT_SECS + 1.0);
    assert_eq!(sim.phase, Phase::Lost);
    assert!(sim.events.contains(&Event::Lost));
    let t = sim.time;
    sim.step(DT);
    assert_eq!(sim.time, t, "the clock stops once the night is over");
}

#[test]
fn a_toyshop_wins_every_night_with_time_to_spare() {
    for seed in 1..=40u64 {
        let (sim, bot) = play(seed * 7919, Strategy::Toyshop);
        assert_eq!(sim.phase, Phase::Won, "seed {seed}: delivered {}", sim.delivered);
        assert!(
            sim.stats.time_to_spare > 90.0,
            "seed {seed}: only {:.0}s to spare",
            sim.stats.time_to_spare
        );
        assert_eq!(sim.stats.blackouts, 0, "seed {seed}: bot froze");
        assert_eq!(bot.skipped, 0, "seed {seed}: plan had unbuildable steps");
        assert!(
            sim.stats.ore_by_toy > sim.stats.ore_by_hand,
            "seed {seed}: Tin-Bot toybox never paid off"
        );
        assert!(sim.stats.bounces > 30, "seed {seed}: trampolines barely bounced");
    }
}

#[test]
fn doing_everything_by_hand_is_not_enough() {
    let mut best = 0;
    for seed in 1..=25u64 {
        let (sim, _) = play(seed * 7919, Strategy::HandOnly);
        assert_eq!(
            sim.phase,
            Phase::Lost,
            "seed {seed}: hand-only won with {} delivered",
            sim.delivered
        );
        best = best.max(sim.delivered);
    }
    // ...but it should feel close enough that a couple of toyboxes obviously tip it.
    assert!(
        best >= PARTS_GOAL / 2,
        "hand-only peaked at {best}: by-hand play is hopeless, not just slow"
    );
}

#[test]
fn whole_nights_replay_identically() {
    let (a, _) = play(31337, Strategy::Toyshop);
    let (b, _) = play(31337, Strategy::Toyshop);
    assert_eq!(a.time, b.time);
    assert_eq!(a.player.pos, b.player.pos);
    assert_eq!(a.stats.built, b.stats.built);
    assert_eq!(a.stats.wood_by_toy, b.stats.wood_by_toy);
    assert_eq!(a.stats.bounces, b.stats.bounces);
}

/// Not a test: prints how both strategies fare, for tuning. `cargo test -p twelve-nights lab -- --ignored --nocapture`
#[test]
#[ignore]
fn lab() {
    for strategy in [Strategy::Toyshop, Strategy::HandOnly] {
        let mut wins = 0;
        let n = 120u64;
        for seed in 1..=n {
            let (sim, bot) = play(seed * 7919, strategy);
            let won = sim.phase == Phase::Won;
            wins += won as u32;
            println!(
                "{strategy:?} seed {seed:>3}: {} delivered {:>2} spare {:>4.0}s built {:>3} bounces {:>3} skipped {} blackouts {} hand w/o {}/{} toy w/o {}/{} [{}]",
                if won { "WON " } else { "lost" },
                sim.delivered,
                sim.stats.time_to_spare,
                sim.stats.built,
                sim.stats.bounces,
                bot.skipped,
                sim.stats.blackouts,
                sim.stats.wood_by_hand,
                sim.stats.ore_by_hand,
                sim.stats.wood_by_toy,
                sim.stats.ore_by_toy,
                bot.debug(),
            );
        }
        println!("{strategy:?}: {wins}/{n}");
    }
}

#[test]
fn a_walk_to_somewhere_unreachable_gives_up() {
    // Inside the sleigh, and far beyond the rim: the elf should stop trying, not jitter forever.
    for seed in [3u64, 14, 77] {
        let mut sim = Sim::new(seed);
        let sleigh = sim.structures().find(|s| s.kind == Kind::Sleigh).unwrap().tile;
        sim.set_goal(Goal::Walk(sleigh.offset(1, 0).center()));
        run(&mut sim, 20.0);
        assert_eq!(sim.goal, Goal::None, "seed {seed}: still walking into the sleigh");

        let far = sim.player.pos + Vec2::new(500.0, 0.0);
        sim.set_goal(Goal::Walk(far));
        run(&mut sim, 60.0);
        assert_eq!(sim.goal, Goal::None, "seed {seed}: still walking at the mountains");
    }
}
