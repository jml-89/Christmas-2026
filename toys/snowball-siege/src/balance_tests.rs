//! Balance harness: brute-force evidence that the forts are neither trivial nor impossible.
//!
//! * `fast_guard_*` tests always run (coarse grid + replay of recorded solutions).
//! * `full_balance_sweep` is `#[ignore]`d (minutes): run it after touching ammo, physics or forts:
//!   `cargo test -p snowball-siege --release full_balance_sweep -- --ignored --nocapture`
//!   It prints the balance table and, per fort, a greedy solution in the exact form expected by
//!   [`KNOWN_CLEARS`] below, so the fast guard can be refreshed by copy-paste.

use super::*;
use crate::forts::FORTS;

/// One scripted shot: aim, ammo, and when (as a fraction of the predicted flight time) to tap.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    angle_deg: f32,
    power: f32,
    ammo: AmmoKind,
    tap_at: Option<f32>,
}

impl Plan {
    fn cmd(&self) -> LaunchCommand {
        LaunchCommand {
            angle_rad: self.angle_deg.to_radians(),
            power: self.power,
            ammo: self.ammo,
        }
    }
}

struct ShotOutcome {
    kos: u32,
    points: u32,
    cleared: bool,
}

/// Fire `plan` and step until the shot has fully resolved. Returns `None` if the shot was refused.
fn play_shot(sim: &mut SiegeSim, plan: Plan) -> Option<ShotOutcome> {
    let cmd = plan.cmd();
    let tap_time = plan.tap_at.map(|f| sim.predict_flight(cmd).flight_time * f);
    let score_before = sim.score;
    let alive_before = sim.remaining_elves();
    if !sim.fire(cmd) {
        return None;
    }
    let mut t = 0.0_f32;
    for _ in 0..(45.0 / STEP_DT) as usize {
        sim.step(STEP_DT);
        t += STEP_DT;
        if let Some(tt) = tap_time {
            if t >= tt && sim.ability_ready() {
                sim.trigger_ability();
            }
        }
        if !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            break;
        }
    }
    sim.drain_events();
    assert!(
        !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling),
        "shot {plan:?} never resolved on {:?}",
        sim.fort
    );
    Some(ShotOutcome {
        kos: (alive_before - sim.remaining_elves()) as u32,
        points: sim.score - score_before,
        cleared: sim.phase == SiegePhase::Victory,
    })
}

fn fresh(fort: FortId) -> SiegeSim {
    let mut sim = SiegeSim::new(2026);
    sim.load_fort(fort);
    sim
}

/// Whether a shot can possibly matter: its predicted first contact is the fort or lands close to it.
fn threatens_fort(sim: &SiegeSim, cmd: LaunchCommand) -> bool {
    let pred = sim.predict_flight(cmd);
    pred.hits_fort
        || pred
            .impact
            .is_some_and(|p| p.x > sim.fort_min_x - 3.5 && p.x < sim.fort_max_x + 3.5)
}

fn grid(angle_step: f32, power_step: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut a = 10.0;
    while a <= 70.01 {
        let mut p = 0.2;
        while p <= 1.001 {
            out.push((a, p));
            p += power_step;
        }
        a += angle_step;
    }
    out
}

#[derive(Default, Clone)]
struct SweepRow {
    shots: u32,
    hits: u32,
    full_clears: u32,
    kos: u32,
}

/// Fire every (aim × tap variant) of `ammo` as the first shot on a pristine fort.
fn sweep_first_shot(
    fort: FortId,
    ammo: AmmoKind,
    aims: &[(f32, f32)],
    taps: &[Option<f32>],
) -> SweepRow {
    let base = fresh(fort);
    let mut row = SweepRow::default();
    for &(angle_deg, power) in aims {
        for &tap_at in taps {
            let plan = Plan {
                angle_deg,
                power,
                ammo,
                tap_at,
            };
            row.shots += 1;
            if !threatens_fort(&base, plan.cmd()) {
                continue;
            }
            row.hits += 1;
            let mut sim = base.clone();
            // "Any kind": measure every ammo type even where the fort's loadout omits it.
            sim.ammo_left = Loadout::new(1, 1, 1, 1);
            let out = play_shot(&mut sim, plan).expect("shot refused");
            row.kos += out.kos;
            if out.cleared {
                row.full_clears += 1;
            }
        }
    }
    row
}

/// Greedy search: before each shot try every candidate on a clone and keep the one with the most
/// KOs (ties: most points). Returns the plans fired and whether the fort was cleared.
fn greedy_clear(fort: FortId, aims: &[(f32, f32)], taps: &[Option<f32>]) -> (Vec<Plan>, bool) {
    let mut sim = fresh(fort);
    let mut fired = Vec::new();
    while sim.phase == SiegePhase::Aiming {
        let mut best: Option<(u32, u32, Plan)> = None;
        for ammo in AmmoKind::ALL {
            if sim.ammo_count(ammo) == 0 {
                continue;
            }
            for &(angle_deg, power) in aims {
                let probe = Plan {
                    angle_deg,
                    power,
                    ammo,
                    tap_at: None,
                };
                if !threatens_fort(&sim, probe.cmd()) {
                    continue;
                }
                for &tap_at in taps {
                    let plan = Plan { tap_at, ..probe };
                    let mut trial = sim.clone();
                    let out = play_shot(&mut trial, plan).expect("shot refused");
                    let key = (out.kos + if out.cleared { 100 } else { 0 }, out.points);
                    if best.is_none_or(|(k, p, _)| key > (k, p)) {
                        best = Some((key.0, key.1, plan));
                    }
                }
            }
        }
        let Some((_, _, plan)) = best else {
            break;
        };
        play_shot(&mut sim, plan).expect("shot refused");
        fired.push(plan);
    }
    (fired, sim.phase == SiegePhase::Victory)
}

fn replay(fort: FortId, plans: &[Plan]) -> SiegeSim {
    let mut sim = fresh(fort);
    for &plan in plans {
        if sim.phase != SiegePhase::Aiming {
            break;
        }
        play_shot(&mut sim, plan).unwrap_or_else(|| panic!("{fort:?}: {plan:?} refused"));
    }
    sim
}

const fn plan(angle_deg: f32, power: f32, ammo: AmmoKind, tap_at: Option<f32>) -> Plan {
    Plan {
        angle_deg,
        power,
        ammo,
        tap_at,
    }
}

use AmmoKind::{Icicle, OrnamentBomb, Snowball, Splitter};

/// Recorded greedy solutions (printed by `full_balance_sweep`), one per fort in campaign order.
/// The fast guard replays them: each must clear its fort within the fort's loadout.
const KNOWN_CLEARS: [&[Plan]; FortId::COUNT] = [
    // Gingerbread Gate
    &[plan(60.0, 0.44, OrnamentBomb, None)],
    // Frosting Spire
    &[
        plan(35.0, 0.52, Snowball, Some(0.85)),
        plan(45.0, 0.59999996, Splitter, Some(0.6)),
    ],
    // Marshmallow Bastion
    &[
        plan(65.0, 0.36, OrnamentBomb, None),
        plan(55.0, 0.59999996, Splitter, Some(0.85)),
    ],
    // Candy Citadel
    &[
        plan(20.0, 0.8399999, OrnamentBomb, None),
        plan(35.0, 0.75999993, OrnamentBomb, None),
    ],
    // Glacial Fortress
    &[
        plan(55.0, 0.52, OrnamentBomb, None),
        plan(25.0, 0.9199999, OrnamentBomb, None),
    ],
    // Krampus Keep
    &[
        plan(45.0, 0.75999993, Icicle, None),
        plan(35.0, 0.59999996, Snowball, Some(0.6)),
        plan(45.0, 0.9199999, Splitter, Some(0.6)),
    ],
];

#[test]
fn fast_guard_known_solutions_clear_every_fort_within_its_loadout() {
    for (def, plans) in FORTS.iter().zip(KNOWN_CLEARS) {
        assert!(!plans.is_empty(), "{:?}: no recorded solution", def.id);
        assert!(plans.len() as u32 <= def.loadout.total());
        // The tutorial fort may fall to one perfect bomb; every later fort needs at least two shots.
        if def.id != FortId::GingerbreadGate {
            assert!(
                plans.len() >= 2,
                "{:?}: a one-shot solution means the fort is trivial",
                def.id
            );
        }
        let sim = replay(def.id, plans);
        assert_eq!(
            sim.phase,
            SiegePhase::Victory,
            "{:?}: recorded solution no longer clears the fort ({} elves left) — re-run full_balance_sweep",
            def.id,
            sim.remaining_elves()
        );
        let result = sim.result.unwrap();
        assert!(result.victory && result.stars >= 1);
    }
}

#[test]
fn fast_guard_no_fort_falls_to_a_single_shot_on_a_coarse_grid() {
    // Coarse always-on version of the full sweep: every ammo kind in the fort's loadout,
    // with and without its tap ability.
    let aims = grid(12.0, 0.2);
    for def in FORTS.iter() {
        let mut shots = 0;
        let mut clears = 0;
        for ammo in AmmoKind::ALL {
            if def.loadout.count(ammo) == 0 {
                continue;
            }
            let row = sweep_first_shot(def.id, ammo, &aims, &[None, Some(0.8)]);
            shots += row.shots;
            clears += row.full_clears;
        }
        let share = clears as f32 / shots as f32;
        let limit = if def.id == FortId::GingerbreadGate {
            0.03
        } else {
            0.0
        };
        assert!(
            share <= limit,
            "{:?}: {clears}/{shots} single shots clear the whole fort ({:.1}%)",
            def.id,
            share * 100.0
        );
    }
}

/// The slow, thorough sweep. See the module docs for how to run it.
#[test]
#[ignore]
fn full_balance_sweep() {
    let aims = grid(5.0, 0.05);
    let taps = [None, Some(0.55), Some(0.85)];
    let greedy_aims = grid(5.0, 0.08);
    let greedy_taps = [None, Some(0.6), Some(0.85)];

    // One thread per fort for the sweep and for the greedy search.
    let sweeps: Vec<Vec<SweepRow>> = std::thread::scope(|scope| {
        let handles: Vec<_> = FORTS
            .iter()
            .map(|def| {
                let aims = &aims;
                let taps = &taps;
                scope.spawn(move || {
                    AmmoKind::ALL
                        .iter()
                        .map(|&ammo| sweep_first_shot(def.id, ammo, aims, taps))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let greedy: Vec<(Vec<Plan>, bool)> = std::thread::scope(|scope| {
        let handles: Vec<_> = FORTS
            .iter()
            .map(|def| {
                let aims = &greedy_aims;
                let taps = &greedy_taps;
                scope.spawn(move || greedy_clear(def.id, aims, taps))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    println!(
        "\nSingle-shot sweep: {} aims x {} tap variants per ammo; 'clr%' = share of the WHOLE grid",
        aims.len(),
        taps.len()
    );
    println!(
        "that clears the fort with one shot; 'KO/shot' = mean KOs over shots that reach the fort.\n"
    );
    println!(
        "{:<20} {:>5} | {:>15} {:>15} {:>15} {:>15} | {:>8} | {}",
        "fort", "elves", "Snowball", "Splitter", "Bomb", "Icicle", "all clr%", "greedy clear"
    );
    println!(
        "{:<20} {:>5} | {:>15} {:>15} {:>15} {:>15} |",
        "", "", "clr%  KO/shot", "clr%  KO/shot", "clr%  KO/shot", "clr%  KO/shot"
    );
    let mut failures = Vec::new();
    for ((def, rows), (plans, cleared)) in FORTS.iter().zip(&sweeps).zip(&greedy) {
        let elves = def.id.blueprint().elves.len();
        let mut line = format!("{:<20} {:>5} |", def.name, elves);
        let (mut shots, mut clears) = (0, 0);
        for row in rows {
            shots += row.shots;
            clears += row.full_clears;
            line.push_str(&format!(
                " {:>5.1}%  {:>6.2} ",
                100.0 * row.full_clears as f32 / row.shots as f32,
                row.kos as f32 / row.hits.max(1) as f32
            ));
        }
        let share = clears as f32 / shots as f32;
        line.push_str(&format!(
            "| {:>7.2}% | {} in {}/{} shots (par {})",
            share * 100.0,
            if *cleared { "yes" } else { "NO" },
            plans.len(),
            def.loadout.total(),
            def.par_shots
        ));
        println!("{line}");
        let limit = if def.id == FortId::GingerbreadGate {
            0.03
        } else {
            0.0
        };
        if share > limit {
            failures.push(format!(
                "{:?}: single-shot clear share {:.2}% > {:.0}%",
                def.id,
                share * 100.0,
                limit * 100.0
            ));
        }
        if !cleared {
            failures.push(format!(
                "{:?}: greedy search could not clear it within the loadout",
                def.id
            ));
        }
    }

    println!("\n// Paste into KNOWN_CLEARS:");
    println!("const KNOWN_CLEARS: [&[Plan]; FortId::COUNT] = [");
    for (def, (plans, _)) in FORTS.iter().zip(&greedy) {
        println!("    // {}", def.name);
        println!("    &[");
        for p in plans {
            println!(
                "        plan({:?}, {:?}, {:?}, {:?}),",
                p.angle_deg, p.power, p.ammo, p.tap_at
            );
        }
        println!("    ],");
    }
    println!("];\n");
    assert!(
        failures.is_empty(),
        "balance targets missed:\n{}",
        failures.join("\n")
    );
}
