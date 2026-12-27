//! A bot plays the game the way a sensible person would, to check the pacing: that the opening
//! minutes move quickly, that every street can be won, and that nothing on the ladder is dead.

use crate::sim::{BuyAmount, GENS, SPACE_TIER, Sim, upgrades};

#[derive(Clone, Copy)]
enum Buy {
    Gen(usize),
    Grid,
    Upgrade(usize),
}

fn apply(sim: &mut Sim, buy: Buy) -> bool {
    match buy {
        Buy::Gen(i) => sim.buy_gen(i, BuyAmount::One) == 1,
        Buy::Grid => sim.buy_grid(),
        Buy::Upgrade(i) => sim.buy_upgrade(i),
    }
}

/// The purchase that pays for itself soonest, counting the wait to afford it. A light that the
/// supply cannot carry is priced together with the power upgrade it needs, and the power is
/// bought first.
fn best_buy(sim: &Sim) -> Option<(Buy, f64)> {
    let gps = sim.base_gps().max(0.05);
    let payback = |cost: f64, gain: f64| cost / gain + (cost - sim.glow).max(0.0) / gps;
    let mut options: Vec<(Buy, f64, f64)> = Vec::new();
    for (i, def) in GENS.iter().enumerate() {
        if !sim.gen_unlocked(i) {
            continue;
        }
        let gain = sim.unit_rate(i) * sim.global_mult();
        let cost = sim.gen_cost(i, 1);
        if sim.load_kw() + def.base_rate > sim.capacity_kw() {
            let grid = sim.next_grid_cost();
            options.push((Buy::Grid, grid, payback(grid + cost, gain)));
        } else {
            options.push((Buy::Gen(i), cost, payback(cost, gain)));
        }
    }
    for i in 0..upgrades().len() {
        if sim.upgrade_available(i) {
            let mut trial = sim.clone();
            trial.glow = f64::MAX;
            trial.buy_upgrade(i);
            let gain = trial.base_gps() - sim.base_gps();
            if gain > 1e-12 {
                options.push((Buy::Upgrade(i), upgrades()[i].cost, payback(upgrades()[i].cost, gain)));
            }
        }
    }
    options
        .into_iter()
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(buy, cost, _)| (buy, cost))
}

/// Play one street to the point of outshining the rival. Returns the seconds it took.
fn play_street(sim: &mut Sim, flicks_per_sec: f64, limit: f64) -> Option<f64> {
    let start = sim.played;
    let mut flick_debt = 0.0;
    while sim.played - start < limit {
        while let Some((buy, cost)) = best_buy(sim) {
            if cost > sim.glow || !apply(sim, buy) {
                break;
            }
        }
        if sim.rival_beaten {
            return Some(sim.played - start);
        }
        sim.advance(1.0);
        flick_debt += flicks_per_sec;
        while flick_debt >= 1.0 {
            sim.flick();
            flick_debt -= 1.0;
        }
        if sim.visitor.is_some() {
            sim.collect_visitor();
        }
    }
    None
}

#[test]
fn the_first_minutes_move_quickly() {
    let mut sim = Sim::new(11);
    let mut owned_kinds_at_3_min = 0;
    for t in 0..300 {
        while let Some((buy, cost)) = best_buy(&sim) {
            if cost > sim.glow || !apply(&mut sim, buy) {
                break;
            }
        }
        sim.advance(1.0);
        for _ in 0..3 {
            sim.flick();
        }
        if t == 180 {
            owned_kinds_at_3_min = sim.owned.iter().filter(|&&n| n > 0).count();
        }
    }
    assert!(
        owned_kinds_at_3_min >= 2,
        "only {owned_kinds_at_3_min} kinds of light after 3 minutes"
    );
    assert!(sim.grid_tier >= 1, "never needed more power in 5 minutes");
    assert!(
        sim.base_gps() > 10.0,
        "only {:.1} glow/s after 5 minutes",
        sim.base_gps()
    );
}

#[test]
fn an_attentive_player_wins_five_streets_in_a_sitting_or_two() {
    let mut sim = Sim::new(12);
    let mut times = Vec::new();
    for street in 0..5 {
        let secs = play_street(&mut sim, 2.0, 6.0 * 3600.0).unwrap_or_else(|| panic!("street {street} not won"));
        times.push(secs);
        assert!(sim.move_street() > 0);
        assert_eq!(sim.street, street + 1);
    }
    println!(
        "minutes per street (active): {:?}",
        times.iter().map(|s| (s / 60.0).round()).collect::<Vec<_>>()
    );
    assert!(
        (4.0 * 60.0..=20.0 * 60.0).contains(&times[0]),
        "Gary took {:.0} s",
        times[0]
    );
    for pair in times.windows(2) {
        assert!(
            pair[1] < pair[0] * 6.0,
            "a street took far longer than the last: {times:?}"
        );
    }
    assert!(times.iter().sum::<f64>() < 4.0 * 3600.0, "five streets took {times:?}");
}

#[test]
fn an_idle_player_still_beats_gary() {
    // Buys when they look in, never flicks the switch after the first string.
    let mut sim = Sim::new(13);
    let secs = play_street(&mut sim, 0.0, 3.0 * 3600.0).expect("Gary outshone without flicking");
    println!("idle minutes to beat Gary: {:.0}", secs / 60.0);
    assert!(secs < 45.0 * 60.0, "took {secs:.0} s");
}

#[test]
fn the_title_can_be_earned() {
    let mut sim = Sim::new(14);
    let mut total = 0.0;
    while sim.tier() < SPACE_TIER {
        total += play_street(&mut sim, 2.0, 12.0 * 3600.0).expect("street won");
        // Linger on each street until the lights stop paying, as a keen player would.
        if sim.tier() < SPACE_TIER {
            sim.move_street();
        }
        assert!(sim.street < 12, "still not visible from space on street {}", sim.street);
    }
    println!(
        "visible from space after {:.0} min, on street {}",
        total / 60.0,
        sim.street + 1
    );
    assert!(total < 8.0 * 3600.0);
}

#[test]
fn every_light_and_most_upgrades_get_used() {
    let mut sim = Sim::new(15);
    for street in 0..6 {
        play_street(&mut sim, 2.0, 12.0 * 3600.0).unwrap_or_else(|| panic!("street {street} not won"));
        if street < 5 {
            sim.move_street();
        }
    }
    assert!(sim.owned.iter().all(|&n| n > 0), "unused lights: {:?}", sim.owned);
    let bought = sim.upgrade_bits.count_ones() as usize;
    assert!(
        bought * 4 >= upgrades().len() * 3,
        "only {bought} of {} upgrades bought",
        upgrades().len()
    );
}

#[test]
#[ignore]
fn survey() {
    let mut sim = Sim::new(12);
    for street in 0..6 {
        let start = sim.played;
        let mut next_print = 0.0;
        while !sim.rival_beaten && sim.played - start < 8.0 * 3600.0 {
            while let Some((buy, cost)) = best_buy(&sim) {
                if cost > sim.glow || !apply(&mut sim, buy) {
                    break;
                }
            }
            sim.advance(1.0);
            sim.flick();
            sim.flick();
            sim.collect_visitor();
            if sim.played - start >= next_print {
                next_print += 300.0;
                println!(
                    "s{street} t={:>5.0}m gps={:>9} grid={} thr={:.2} owned={:?} ups={}",
                    (sim.played - start) / 60.0,
                    crate::sim::fmt_num(sim.base_gps()),
                    sim.grid_tier,
                    sim.throttle(),
                    sim.owned,
                    sim.upgrade_bits.count_ones()
                );
            }
        }
        println!(
            "== street {street} won after {:.0} min, rep +{}",
            (sim.played - start) / 60.0,
            sim.rep_on_move()
        );
        sim.move_street();
    }
}
