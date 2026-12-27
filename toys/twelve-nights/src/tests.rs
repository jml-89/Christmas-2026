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
    assert_eq!(sim.build(Kind::NutcrackerBox, spot, Dir::N), Err(BuildError::NeedWood));
    sim.player.wood = WOOD_CAP;
    assert_eq!(sim.build(Kind::Workshop, spot, Dir::N), Err(BuildError::NeedOre));
    assert_eq!(
        sim.build(Kind::NutcrackerBox, sim.campfire_tile, Dir::N),
        Err(BuildError::Occupied)
    );
    assert_eq!(
        sim.build(Kind::NutcrackerBox, sim.sleigh_tile.offset(2, 1), Dir::N),
        Err(BuildError::Occupied)
    );
    let far = sim.world.deposits[0].offset(3, 0);
    assert_eq!(sim.build(Kind::Trampoline, far, Dir::N), Err(BuildError::TooFar));
    assert_eq!(
        sim.build(Kind::Trampoline, Tile::new(1, 1), Dir::N),
        Err(BuildError::BadGround)
    );

    assert_eq!(sim.build(Kind::NutcrackerBox, spot, Dir::N), Ok(()));
    assert_eq!(sim.player.wood, WOOD_CAP - 6);
    assert_eq!(sim.toys().len(), TOYS_PER_BOX as usize);
    assert_eq!(sim.build(Kind::Trampoline, spot, Dir::N), Err(BuildError::Occupied));

    // Trampolines re-aim for free; everything refunds in full and packs its toys away.
    let pad = spot.step(Dir::N);
    assert_eq!(sim.build_trampoline(pad, Dir::N, 4), Ok(()));
    let wood = sim.player.wood;
    assert_eq!(sim.build_trampoline(pad, Dir::E, 3), Ok(()));
    assert_eq!(sim.player.wood, wood);
    let s = sim.structure_at(pad).unwrap();
    assert_eq!(s.dir, Dir::E);
    assert_eq!(s.reach, 3);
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
    sim.build(Kind::NutcrackerBox, cold_site, Dir::N).unwrap();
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
    sim.build(Kind::Brazier, brazier, Dir::N).unwrap();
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
    let box_st = sim.structure_at(cold_site).unwrap();
    assert!(box_st.out >= 2, "nutcrackers only brought {} wood", box_st.out);
    assert_eq!(sim.stats.wood_by_toy as u8, box_st.out);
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
    let start = open_tile(&sim);
    // Teddy workshop on `box_tile` outputs east onto pad 1, which hops 2 tiles east onto pad 2.
    let box_tile = start.step(Dir::W);
    let pad1 = start;
    let pad2 = start.offset(2, 0);
    assert!(sim.site_free(box_tile));
    assert!(sim.trampoline_free(pad1));
    assert!(sim.trampoline_free(pad2));
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;
    sim.build(Kind::Workshop, box_tile, Dir::E).unwrap();
    sim.build_trampoline(pad1, Dir::E, 2).unwrap();
    // pad2 points into open snow so items queue safely on pad2 and pad1 without vanishing.
    sim.build_trampoline(pad2, Dir::E, 3).unwrap();
    sim.player.wood = WOOD_CAP;
    sim.player.ore = ORE_CAP;

    sim.set_goal(Goal::Use(box_tile));
    run(&mut sim, 3.0);
    let stocked = {
        let b = sim.structure_at(box_tile).unwrap();
        b.wood.min(b.ore) as usize
    };
    assert!(stocked >= 4, "workshop only stocked for {stocked}");

    let mut saw_flying = false;
    for _ in 0..((WORKSHOP_SECS * 8.0 + 6.0) / DT) as u32 {
        sim.step(DT);
        if !sim.flying().is_empty() {
            saw_flying = true;
        }
    }
    assert!(saw_flying, "items should fly in parabolic arcs between trampolines");
    assert!(sim.stats.bounces >= 1);

    let p1 = sim.structure_at(pad1).unwrap();
    let p2 = sim.structure_at(pad2).unwrap();
    let b = sim.structure_at(box_tile).unwrap();
    assert_eq!(p1.item, Some(Item::Part));
    assert_eq!(p2.item, Some(Item::Part));
    let made = 2 + b.out as usize + sim.flying().len();
    assert_eq!(
        made + b.wood.min(b.ore) as usize,
        stocked.max(made),
        "nothing lost or invented"
    );
    assert_eq!(sim.delivered, 0);

    // Take one off the end trampoline by hand and the queue bounces forward.
    sim.player.pos = pad2.center() + Vec2::new(0.0, 0.9);
    sim.set_goal(Goal::Use(pad2));
    run(&mut sim, 0.5);
    assert!(sim.player.parts >= 1);
}

#[test]
fn a_teddy_workshop_against_the_sleigh_delivers_runners() {
    let mut sim = workshop(3);
    let bench = sim.sleigh_tile.offset(2, 2);
    sim.build(Kind::Workshop, bench, Dir::N).unwrap();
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
    let from = sim.campfire_tile.offset(-3, 2);
    assert!(sim.trampoline_free(from));
    let route = sim.route_trampolines(from, sim.campfire_tile, &[]).expect("a route");
    assert_eq!(route[0].0, from);
    for pair in route.windows(2) {
        let (dx, dz) = pair[0].1.delta();
        let land = pair[0].0.offset(dx * pair[0].2 as i32, dz * pair[0].2 as i32);
        assert_eq!(land, pair[1].0, "trampolines must chain to exact landing tiles");
        assert!((1..=MAX_BOUNCE).contains(&pair[0].2));
    }
    let (last, dir, reach) = *route.last().unwrap();
    let (dx, dz) = dir.delta();
    assert_eq!(last.offset(dx * reach as i32, dz * reach as i32), sim.campfire_tile);
    assert!(route.iter().all(|(t, _, _)| sim.trampoline_free(*t)));

    // The sleigh is three tiles wide: any of them will do as the landing bay.
    let to_sleigh = sim.route_trampolines(from, sim.sleigh_tile, &[]).expect("a route");
    let (last, dir, reach) = *to_sleigh.last().unwrap();
    let (dx, dz) = dir.delta();
    let land = last.offset(dx * reach as i32, dz * reach as i32);
    assert_eq!(sim.structure_at(land).unwrap().kind, Kind::Sleigh);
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
