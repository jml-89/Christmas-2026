//! A bot plays the game the way a sensible person would, to check the pacing: that the opening
//! minutes move quickly, that the ladder never turns into a wall, and that nothing on it is dead.

use crate::sim::{
    BuyAmount, CROWD_PER_GLOW, GEN_COUNT, Offer, SPACE_TIER, STAGES, Sim, TIER_GLOW, TIP_PER_HEAD, UpgradeKind,
    fmt_duration, fmt_num, rival_glow, upgrades,
};

#[derive(Clone, Copy, Debug)]
enum Buy {
    Gen(usize),
    Boss(usize),
    Grid,
    Offer(Offer),
    Gate,
    Legacy,
}

fn apply(sim: &mut Sim, buy: Buy) -> bool {
    match buy {
        Buy::Gen(i) => sim.buy_gen(i, BuyAmount::One) == 1,
        Buy::Boss(i) => sim.buy_boss(i),
        Buy::Grid => sim.buy_grid() >= 1,
        Buy::Offer(o) => sim.buy_offer(o),
        Buy::Gate => sim.buy_gate(),
        Buy::Legacy => sim.buy_legacy(),
    }
}

/// Coins the tin would take over the next `horizon` seconds if nothing else were bought.
fn projected(sim: &Sim, horizon: f64) -> f64 {
    let per_glow = CROWD_PER_GLOW * TIP_PER_HEAD * sim.reach();
    let (hung, cap, rate) = (sim.glow_hung(), sim.glow_capacity(), sim.hang_rate());
    // The organisers keep adding crew, so the pace of hanging itself rises steadily.
    let accel = sim.hang_accel();
    if hung >= cap || (rate <= 0.0 && accel <= 0.0) {
        return per_glow * hung.min(cap) * horizon;
    }
    let room = cap - hung;
    let full = if accel > 0.0 {
        ((rate * rate + 2.0 * accel * room).sqrt() - rate) / accel
    } else {
        room / rate
    };
    let t = full.min(horizon);
    per_glow * (hung * t + 0.5 * rate * t * t + accel * t * t * t / 6.0 + cap * (horizon - t))
}

/// The purchase that does most for the tin per coin, and its price. Looks further ahead the
/// longer the game has run.
fn best_buy(sim: &Sim) -> Option<(Buy, f64)> {
    // Nothing earns more until the gate is bought, so nothing else is worth buying.
    if sim.gate_ready() {
        return Some((Buy::Gate, sim.gate_cost()));
    }
    let horizon = 300.0 + 0.2 * sim.played;
    let now = projected(sim, horizon);
    let mut options: Vec<Buy> = Vec::new();
    options.extend((0..GEN_COUNT).filter(|&i| sim.gen_unlocked(i)).map(Buy::Gen));
    options.extend((0..GEN_COUNT).filter(|&i| sim.boss_unlocked(i)).map(Buy::Boss));
    options.push(Buy::Grid);
    if sim.stage > 0 {
        options.push(Buy::Legacy);
    }
    options.extend(sim.offers().into_iter().map(Buy::Offer));
    let mut scored: Vec<(Buy, f64, f64)> = Vec::new();
    for buy in options {
        let mut trial = sim.clone();
        trial.coins = f64::MAX;
        trial.lifetime_coins = sim.lifetime_coins;
        if !apply(&mut trial, buy) {
            continue;
        }
        let cost = match buy {
            Buy::Gen(i) => sim.gen_cost(i, 1),
            Buy::Boss(i) => sim.boss_cost(i),
            Buy::Grid => sim.grid_cost_for(sim.grid_buy_count()),
            Buy::Offer(o) => sim.offer_cost(o),
            Buy::Legacy => sim.legacy_cost(),
            Buy::Gate => sim.gate_cost(),
        };
        let gain = projected(&trial, horizon) - now;
        if gain > 0.0 {
            scored.push((buy, cost, gain / cost));
        }
    }
    // The standing order and the tap upgrades do nothing for this sum, but nobody sensible
    // turns them down once they are small change.
    if let Some(i) = (0..upgrades().len()).find(|&i| {
        let def = &upgrades()[i];
        let share = if def.kind == UpgradeKind::AutoPower { 1.0 } else { 0.1 };
        !matches!(def.kind, UpgradeKind::Fame { .. }) && sim.upgrade_available(i) && def.cost <= sim.coins * share
    }) {
        return Some((Buy::Offer(Offer::Named(i)), upgrades()[i].cost));
    }
    let best = scored.iter().map(|s| s.2).fold(0.0, f64::max);
    // Take the best thing; failing that, something affordable that is not much worse.
    scored
        .iter()
        .filter(|s| s.2 >= best * 0.999)
        .chain(scored.iter().filter(|s| s.1 <= sim.coins && s.2 >= best * 0.4))
        .next()
        .map(|s| (s.0, s.1))
}

struct Player {
    taps_per_sec: f64,
    /// Seconds between looks at the shop.
    attention: f64,
}

/// Play until `done`, or `limit` seconds. Returns the seconds it took.
fn play(sim: &mut Sim, player: &Player, limit: f64, done: impl Fn(&Sim) -> bool) -> Option<f64> {
    let start = sim.played;
    let mut tap_debt = 0.0;
    while sim.played - start < limit {
        while let Some((buy, cost)) = best_buy(sim) {
            if cost > sim.coins || !apply(sim, buy) {
                break;
            }
        }
        if done(sim) {
            return Some(sim.played - start);
        }
        let mut left = player.attention;
        while left > 0.0 {
            sim.advance(1.0);
            left -= 1.0;
            tap_debt += player.taps_per_sec;
            while tap_debt >= 1.0 {
                sim.tap();
                tap_debt -= 1.0;
            }
            if player.taps_per_sec > 0.0 && sim.visitor.is_some() {
                sim.collect_visitor();
            }
        }
    }
    None
}

const ACTIVE: Player = Player {
    taps_per_sec: 2.0,
    attention: 1.0,
};
/// Looks in every couple of minutes, buys, and never taps.
const IDLE: Player = Player {
    taps_per_sec: 0.0,
    attention: 120.0,
};

#[test]
fn the_first_minutes_move_quickly() {
    let mut sim = Sim::new(11);
    play(&mut sim, &ACTIVE, 180.0, |_| false);
    let kinds = sim.crew.iter().filter(|&&n| n > 0).count();
    assert!(kinds >= 2, "only {kinds} crews after 3 minutes");
    play(&mut sim, &ACTIVE, 120.0, |_| false);
    assert!(sim.grid_level >= 1, "never needed more power in 5 minutes");
    assert!(sim.glow() > 1500.0, "only {:.0} glow after 5 minutes", sim.glow());
}

#[test]
fn nobody_has_to_tap() {
    let mut sim = Sim::new(13);
    let secs = play(&mut sim, &IDLE, 3.0 * 3600.0, |s| s.rivals_beaten >= 1).expect("Gary outshone without tapping");
    println!("idle minutes to beat Gary: {:.0}", secs / 60.0);
    assert!(secs < 20.0 * 60.0, "took {secs:.0} s");
}

#[test]
fn gary_falls_in_minutes_not_seconds() {
    let mut sim = Sim::new(12);
    let secs = play(&mut sim, &ACTIVE, 3600.0, |s| s.rivals_beaten >= 1).expect("Gary outshone");
    assert!((3.0 * 60.0..=15.0 * 60.0).contains(&secs), "Gary took {secs:.0} s");
}

/// The march: a rung of the rival ladder may take longer than the last, but never so much
/// longer that it reads as a wall, and a new stage never hands out rungs for nothing. There is
/// no reset to climb out of a wall.
#[test]
fn the_ladder_never_turns_into_a_wall() {
    let mut sim = Sim::new(14);
    let mut times = Vec::new();
    for rung in 1..=12 {
        let secs = play(&mut sim, &ACTIVE, 400.0 * 3600.0, |s| s.rivals_beaten >= rung)
            .unwrap_or_else(|| panic!("rival {rung} never outshone"));
        times.push(secs);
    }
    println!(
        "rungs: {:?}",
        times.iter().map(|s| fmt_duration(*s)).collect::<Vec<_>>()
    );
    for pair in times.windows(2) {
        let ratio = pair[1] / pair[0];
        assert!((0.3..=3.5).contains(&ratio), "rung-time ratio {ratio:.2} in {times:?}");
    }
}

#[test]
fn the_title_can_be_earned_in_an_evening_or_two() {
    let mut sim = Sim::new(15);
    let secs = play(&mut sim, &ACTIVE, 40.0 * 3600.0, |s| s.tier() >= SPACE_TIER).expect("visible from space");
    println!("visible from space after {}", fmt_duration(secs));
    assert!(
        (1.25 * 3600.0..=4.0 * 3600.0).contains(&secs),
        "took {}",
        fmt_duration(secs)
    );
    assert_eq!(sim.stage, 3, "space is the fourth stage");
    for (i, def) in upgrades().iter().enumerate() {
        let due = !matches!(def.kind, UpgradeKind::Fame { tier } if tier >= SPACE_TIER);
        assert!(!due || sim.has_upgrade(i), "{} still not bought", def.name);
    }
}

/// Every stage is played with all of its own crews, organised and kitted out, and with the
/// folded line behind it doubled now and then: nothing on any shelf is dead.
#[test]
fn every_stage_uses_everything_it_offers() {
    let mut sim = Sim::new(16);
    for (stage, def) in STAGES.iter().enumerate().take(STAGES.len() - 1) {
        // Stop a little short of the gate, with the stage's work all still on the books.
        play(&mut sim, &ACTIVE, 40.0 * 3600.0, |s| {
            s.stage == stage && s.gate_glow().is_some_and(|gate| s.glow() >= gate * 0.5)
        })
        .unwrap_or_else(|| panic!("stuck at stage {stage}"));
        assert_eq!(sim.stage, stage);
        let (a, b) = def.gens;
        let share = sim.legacy_rate() / sim.hang_rate();
        println!(
            "stage {stage}: crews {:?} organisers {:?} kit {:?}, folded line doubled {} times and hanging {:.1}%",
            &sim.crew[a..b],
            &sim.bosses[a..b],
            &sim.kit[a..b],
            sim.legacy_level,
            share * 100.0
        );
        assert!(
            sim.crew[a..b].iter().all(|&n| n > 0),
            "stage {stage} has a crew nobody hired"
        );
        assert!(
            sim.crew[a] >= 30 && sim.kit[a] >= 3,
            "stage {stage}'s first crew never got going"
        );
        // The street is over before anybody needs an auntie.
        assert!(
            stage == 0 || sim.bosses[a] > 0,
            "stage {stage}: nobody organised the first crew"
        );
        // The folded line is worth doubling for a while, then the new crews overtake it.
        assert!(
            stage == 0 || sim.legacy_level >= 3,
            "stage {stage}: the folded line was left alone"
        );
        assert!(
            share < 0.5,
            "stage {stage}: the folded line is still hanging {share:.2} of everything"
        );
    }
}

/// Coming back after a night away is a boost, not a win button and not a punishment.
#[test]
fn a_night_away_helps_without_playing_the_game_for_you() {
    let mut sim = Sim::new(17);
    play(&mut sim, &ACTIVE, 3600.0, |_| false);
    let glow = sim.glow();
    let mut played_on = sim.clone();
    play(&mut played_on, &ACTIVE, 8.0 * 3600.0, |_| false);
    let report = sim.credit_offline(8.0 * 3600.0);
    assert!(report.coins > 0.0 && report.glow_hung > 0.0);
    play(&mut sim, &ACTIVE, 60.0, |_| false);
    let gain = sim.glow() / glow;
    println!(
        "8 h away: glow x{gain:.1}; 8 h played: glow x{:.0}",
        played_on.glow() / glow
    );
    assert!(gain > 20.0, "a night away only gave x{gain:.2}");
    assert!(sim.glow() < played_on.glow() * 0.5, "idling beat playing");
}

#[test]
#[ignore]
fn survey() {
    for (name, player) in [("active", &ACTIVE), ("idle", &IDLE)] {
        let mut sim = Sim::new(12);
        let (mut next_rival, mut next_tier) = (1, 1);
        let mut dark_secs = 0.0;
        let mut next_print = 0.0;
        while sim.played < 200.0 * 3600.0 && next_rival <= 12 {
            play(&mut sim, player, player.attention, |_| false);
            if sim.in_the_dark() {
                dark_secs += player.attention;
            }
            let mut note = String::new();
            if sim.rivals_beaten >= next_rival {
                note = format!("RIVAL {next_rival} ({})", fmt_num(rival_glow(next_rival - 1)));
                next_rival = sim.rivals_beaten + 1;
            } else if sim.tier() >= next_tier {
                note = format!("TIER {next_tier} ({})", fmt_num(TIER_GLOW[next_tier]));
                next_tier = sim.tier() + 1;
            } else if sim.played >= next_print {
                note = "-".into();
                next_print = (sim.played * 1.5).max(120.0);
            }
            if !note.is_empty() {
                println!(
                    "{name} {:>9} st={} glow={:>7} hang={:>7}/s legacy={:>7}/s L{} coins/s={:>7} grid={:>2} dark={:.0}% crew={:?} bosses={:?} kit={:?} {note}",
                    fmt_duration(sim.played),
                    sim.stage,
                    fmt_num(sim.glow()),
                    fmt_num(sim.hang_rate()),
                    fmt_num(sim.legacy_rate()),
                    sim.legacy_level,
                    fmt_num(sim.coin_rate()),
                    sim.grid_level,
                    100.0 * dark_secs / sim.played,
                    sim.crew,
                    sim.bosses,
                    sim.kit,
                );
            }
        }
    }
}

/// A one-line-per-milestone version of `survey`, for tuning.
#[test]
#[ignore]
fn pace() {
    for (name, player) in [("active", &ACTIVE)] {
        let mut sim = Sim::new(12);
        let (mut next_rival, mut next_tier) = (1, 1);
        while sim.played < 60.0 * 3600.0 && next_rival <= 15 {
            play(&mut sim, player, player.attention, |_| false);
            let note = if sim.rivals_beaten >= next_rival {
                next_rival = sim.rivals_beaten + 1;
                format!("rival {}", next_rival - 1)
            } else if sim.tier() >= next_tier {
                next_tier = sim.tier() + 1;
                format!("TIER {}", next_tier - 1)
            } else {
                continue;
            };
            let (a, b) = STAGES[sim.stage].gens;
            println!(
                "{name} {:>8} st{} {note:>8} glow={:>7} hang={:>7}/s tin={:>7}/s legacy {:.0}% L{} crew={:?} boss={:?} kit={:?}",
                fmt_duration(sim.played),
                sim.stage,
                fmt_num(sim.glow()),
                fmt_num(sim.hang_rate()),
                fmt_num(sim.coin_rate()),
                100.0 * sim.legacy_rate() / sim.hang_rate().max(1e-9),
                sim.legacy_level,
                &sim.crew[a..b],
                &sim.bosses[a..b],
                &sim.kit[a..b],
            );
        }
    }
}
