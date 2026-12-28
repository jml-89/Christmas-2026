//! Balance lab: plan-following bots that play whole runs, used to check that the night's
//! orders really do change which loading plan is best.

use engine::sim::Rng;

use crate::sim::*;

const DT: f32 = 1.0 / 120.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Free,
    At(f32),
    AwayFromSack(f32),
    Upwind(f32),
}

/// A loading plan: how a player ranks the landing spots the crane sweeps past.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub name: &'static str,
    pub perfect: f32,
    /// Reward (or penalty) per metre of perch height.
    pub height: f32,
    /// Penalty per unit of left/right load imbalance after the drop.
    pub moment: f32,
    pub anchor: Anchor,
    pub anchor_w: f32,
}

pub const TOWER: Plan = Plan {
    name: "tower",
    perfect: 3.0,
    height: 0.4,
    moment: 0.02,
    anchor: Anchor::At(0.0),
    anchor_w: 2.0,
};
pub const FLAT: Plan = Plan {
    name: "flat",
    perfect: 0.0,
    height: -1.5,
    moment: 0.15,
    anchor: Anchor::Free,
    anchor_w: 0.0,
};
pub const TRIM: Plan = Plan {
    name: "trim",
    perfect: 0.5,
    height: -0.2,
    moment: 1.0,
    anchor: Anchor::Free,
    anchor_w: 0.0,
};
pub const AWAY: Plan = Plan {
    name: "away",
    perfect: 3.0,
    height: 0.4,
    moment: 0.02,
    anchor: Anchor::AwayFromSack(1.2),
    anchor_w: 2.0,
};
pub const UPWIND: Plan = Plan {
    name: "upwind",
    perfect: 3.0,
    height: 0.4,
    moment: 0.02,
    anchor: Anchor::Upwind(0.9),
    anchor_w: 2.0,
};
pub const COLUMNS: Plan = Plan {
    name: "columns",
    perfect: 4.0,
    height: -1.0,
    moment: 0.1,
    anchor: Anchor::Free,
    anchor_w: 0.0,
};
pub const PLANS: [Plan; 6] = [TOWER, FLAT, TRIM, AWAY, UPWIND, COLUMNS];

fn load_moment(sim: &SleighSim) -> f32 {
    sim.gifts
        .iter()
        .filter(|g| g.state == GiftState::Resting)
        .map(|g| g.spec().mass * g.lx)
        .sum()
}

fn rate(sim: &SleighSim, plan: &Plan, kind: GiftKind, lx: f32, ly: f32, perfect: bool) -> f32 {
    let spec = kind.spec();
    let mut s = 0.0;
    if perfect {
        s += plan.perfect;
    }
    s += plan.height * ly;
    s -= plan.moment * (load_moment(sim) + spec.mass * lx).abs();
    let anchor = match plan.anchor {
        Anchor::Free => None,
        Anchor::At(x) => Some(x),
        Anchor::AwayFromSack(d) => Some(sim.orders.sack_x.map_or(0.0, |x| -x.signum() * d)),
        Anchor::Upwind(d) => Some(-sim.orders.prevailing * d),
    };
    if let Some(x0) = anchor {
        s -= plan.anchor_w * (lx - x0).abs();
    }
    // Nobody sane aims for the last few centimetres of deck.
    s -= 4.0 * (lx.abs() + spec.w * 0.5 - DECK_HALF).max(0.0);
    s
}

/// Best moment to let go within `horizon` seconds, assuming the pile holds still.
fn scan(sim: &SleighSim, plan: &Plan, horizon: f32) -> Option<f32> {
    let kind = sim.held?;
    let omega = sim.crane_omega();
    let mut best: Option<(f32, f32)> = None;
    let mut t = 0.0;
    while t <= horizon {
        let mut c = sim.clone();
        c.crane_phase += omega * t;
        if let Some(p) = c.predict_drop()
            && let (PreviewOutcome::Rest(perfect), Some((lx, ly))) = (p.outcome, p.landing)
        {
            let s = rate(sim, plan, kind, lx, ly, perfect);
            if best.is_none_or(|(_, b)| s > b) {
                best = Some((t, s));
            }
        }
        t += 0.04;
    }
    best.map(|(t, _)| t)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome {
    pub score: f32,
    pub landed: f32,
    pub height: f32,
    pub seconds: f32,
}

/// Play one whole run with `plan`; `jitter` is the player's timing error in seconds.
pub fn play(mode: Mode, orders: Orders, seed: u64, plan: &Plan, jitter: f32) -> Outcome {
    let mut sim = SleighSim::with_orders(mode, seed, orders);
    let mut rng = Rng::new(seed ^ 0xB07);
    let mut target: Option<f32> = None;
    let mut steps = 0u32;
    while sim.phase != Phase::Finished && steps < 120 * 900 {
        if sim.phase == Phase::Playing && sim.held.is_some() && steps.is_multiple_of(4) {
            match target {
                None => {
                    let settled = sim.tilt_vel.abs() < 0.05 && !sim.gifts.iter().any(|g| g.state == GiftState::Falling);
                    let period = std::f32::consts::TAU / sim.crane_omega();
                    if settled || sim.grip < 0.6 * sim.grip_time() {
                        let horizon = (sim.grip - 0.3).min(period).max(0.0);
                        if let Some(t) = scan(&sim, plan, horizon) {
                            let j = if jitter > 0.0 {
                                rng.range_f32(-jitter, jitter)
                            } else {
                                0.0
                            };
                            target = Some(sim.elapsed + (t + j).max(0.0));
                        }
                    }
                }
                Some(at) if sim.elapsed >= at => {
                    sim.drop_gift();
                    target = None;
                }
                _ => {}
            }
        }
        if sim.held.is_none() {
            target = None;
        }
        sim.step(DT);
        steps += 1;
    }
    Outcome {
        score: sim.score as f32,
        landed: sim.landed as f32,
        height: sim.best_height,
        seconds: sim.elapsed,
    }
}

pub fn average(mode: Mode, orders: Orders, plan: &Plan, seeds: u64, jitter: f32) -> Outcome {
    let mut acc = Outcome::default();
    for seed in 1..=seeds {
        let o = play(mode, orders, seed * 7717 + 11, plan, jitter);
        acc.score += o.score;
        acc.landed += o.landed;
        acc.height += o.height;
        acc.seconds += o.seconds;
    }
    let n = seeds as f32;
    Outcome {
        score: acc.score / n,
        landed: acc.landed / n,
        height: acc.height / n,
        seconds: acc.seconds / n,
    }
}

/// `cargo test -p overloaded-sleigh-fable --release -- --ignored --nocapture payoff_matrix`
#[test]
#[ignore = "prints the plan x orders payoff matrix; slow"]
fn payoff_matrix() {
    let seeds = 24;
    let only = std::env::var("LAB_MODE").ok();
    for mode in Mode::ALL {
        if only.as_ref().is_some_and(|m| *m != format!("{mode:?}")) {
            continue;
        }
        println!("\n== {mode:?} ==");
        print!("{:34}", "orders");
        for p in PLANS {
            print!("{:>22}", p.name);
        }
        println!();
        for bounty in Bounty::ALL {
            for sack in [None, Some(1.6)] {
                for prevailing in [0.0, 1.0, -1.0] {
                    if sack.is_none() && prevailing < 0.0 {
                        continue;
                    }
                    let orders = Orders {
                        sack_x: sack,
                        prevailing,
                        bounty,
                    };
                    print!("{:34}", format!("{bounty:?} sack{sack:?} w{prevailing:+}"));
                    for p in PLANS {
                        let o = average(mode, orders, &p, seeds, 0.06);
                        print!("{:>22}", format!("{:.0} ({:.0}g {:.1}m)", o.score, o.landed, o.height));
                    }
                    println!();
                }
            }
        }
    }
}

/// The point of the night's orders: the yard moves first, and the plan that answers it best
/// changes with what it committed to. Each claim is a clear margin over 48 seeded runs with
/// human-ish timing error, so a rebalance that flattens the pivot fails here. (At 24 runs the
/// ratios wander by several percent either way; over 400 the tower's edge on plain orders is
/// about 5%.)
#[test]
fn the_best_plan_depends_on_the_orders() {
    let plain = Orders::PLAIN;
    let windy = Orders {
        prevailing: 1.0,
        ..plain
    };
    let sack = Orders {
        sack_x: Some(1.6),
        ..plain
    };
    let tall_sack_downwind = Orders {
        sack_x: Some(1.6),
        prevailing: 1.0,
        bounty: Bounty::TallOrder,
    };
    let bulk = Orders {
        bounty: Bounty::BulkOrder,
        ..plain
    };

    let heavy_tall = Orders {
        bounty: Bounty::TallOrder,
        ..plain
    };
    // (mode, orders, winner, loser, margin)
    let claims = [
        // Empty sleigh, swapping gusts: one proud tower in the middle.
        (Mode::Classic, plain, TOWER, COLUMNS, 1.02),
        // Gusts from one side only: the same tower, shifted upwind.
        (Mode::Classic, windy, UPWIND, TOWER, 1.08),
        // Sack aboard: low columns that keep the load trimmed beat any tower.
        (Mode::Classic, sack, COLUMNS, TOWER, 1.12),
        // ...unless height pays triple and the wind leans the sack's way: tower on the far side.
        (Mode::Classic, tall_sack_downwind, AWAY, COLUMNS, 1.06),
        // Paid per gift, a tower stops being worth its risk.
        (Mode::Classic, bulk, COLUMNS, TOWER, 1.02),
        // Heavy Haul pivots too.
        (Mode::HeavyHaul, heavy_tall, TOWER, COLUMNS, 1.06),
        (Mode::HeavyHaul, sack, COLUMNS, TOWER, 1.12),
    ];
    for (mode, orders, winner, loser, margin) in claims {
        let w = average(mode, orders, &winner, 48, 0.06).score;
        let l = average(mode, orders, &loser, 48, 0.06).score;
        assert!(
            w > l * margin,
            "{mode:?} {orders:?}: {} scored {w:.0}, {} scored {l:.0}",
            winner.name,
            loser.name
        );
    }
}
