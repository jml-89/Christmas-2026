//! Balance harness: brute-force evidence that the forts are neither trivial nor impossible.
//!
//! * `fast_guard_*` tests always run (coarse grids, small bot samples, replays of recorded solutions).
//! * `full_balance_sweep` is `#[ignore]`d (minutes): run it after touching ammo, physics or forts:
//!   `cargo test -p snowball-siege --release full_balance_sweep -- --ignored --nocapture`
//!   It prints the balance tables and, per fort, a greedy solution in the exact form expected by
//!   [`THREE_STAR_CLEARS`] below, so the fast guard can be refreshed by copy-paste.
//! * `fort_probe` (`#[ignore]`d) is the design tool: `SIEGE_FORT=3 cargo test -p snowball-siege
//!   --release fort_probe -- --ignored --nocapture` prints everything about one fort.

use super::*;
use crate::forts::FORTS;
use engine::sim::Rng;

/// Seeds every statistic is averaged over (wind sequences and shard spin differ per seed).
const SEEDS: [u64; 3] = [2026, 7, 4242];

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

#[derive(Clone, Copy, Debug)]
struct ShotOutcome {
    kos: u32,
    points: u32,
    cleared: bool,
    /// The shot's first contact was within a metre of the fort's footprint.
    on_target: bool,
}

/// Fire `cmd` and step until the shot has fully resolved, calling `tap(sim, seconds_since_launch)`
/// every step while the ability is available. Returns `None` if the shot was refused.
fn play_shot_with(
    sim: &mut SiegeSim,
    cmd: LaunchCommand,
    mut tap: impl FnMut(&SiegeSim, f32) -> bool,
) -> Option<ShotOutcome> {
    let score_before = sim.score;
    let alive_before = sim.remaining_elves();
    if !sim.fire(cmd) {
        return None;
    }
    let mut t = 0.0_f32;
    for _ in 0..(45.0 / STEP_DT) as usize {
        sim.step(STEP_DT);
        t += STEP_DT;
        if sim.ability_ready() && tap(sim, t) {
            sim.trigger_ability();
        }
        if !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            break;
        }
    }
    sim.drain_events();
    assert!(
        !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling),
        "shot {cmd:?} never resolved on {:?}",
        sim.fort
    );
    let on_target = sim
        .first_impact_pos
        .is_some_and(|p| p.x > sim.fort_min_x - 1.0 && p.x < sim.fort_max_x + 1.0);
    Some(ShotOutcome {
        kos: (alive_before - sim.remaining_elves()) as u32,
        points: sim.score - score_before,
        cleared: sim.phase == SiegePhase::Victory,
        on_target,
    })
}

fn play_shot(sim: &mut SiegeSim, plan: Plan) -> Option<ShotOutcome> {
    let cmd = plan.cmd();
    let tap_time = plan.tap_at.map(|f| sim.predict_flight(cmd).flight_time * f);
    play_shot_with(sim, cmd, |_, t| tap_time.is_some_and(|tt| t >= tt))
}

fn fresh_seeded(fort: FortId, seed: u64) -> SiegeSim {
    let mut sim = SiegeSim::new(seed);
    sim.load_fort(fort);
    sim
}

fn fresh(fort: FortId) -> SiegeSim {
    fresh_seeded(fort, SEEDS[0])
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
    /// Most KOs any one shot of the row scored.
    best_kos: u32,
}

/// Fire every (aim × tap variant) of `ammo` as the first shot on a pristine fort.
fn sweep_first_shot(
    fort: FortId,
    seed: u64,
    ammo: AmmoKind,
    aims: &[(f32, f32)],
    taps: &[Option<f32>],
) -> SweepRow {
    let base = fresh_seeded(fort, seed);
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
            row.best_kos = row.best_kos.max(out.kos);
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

/// Recorded three-star solutions, one per fort in campaign order (found by the greedy search in
/// `full_balance_sweep`, which prints them in this form). The fast guard replays them: each must
/// clear its fort within par *and* meet the fort's challenge, which proves every challenge is
/// achievable.
const THREE_STAR_CLEARS: [&[Plan]; FortId::COUNT] = [
    // Gingerbread Gate
    &[plan(10.0, 0.9, OrnamentBomb, None)],
    // Frosting Spire
    &[
        plan(25.0, 0.75999993, Splitter, Some(0.85)),
        plan(10.0, 0.52, Snowball, None),
    ],
    // Marshmallow Bastion
    &[
        plan(25.0, 0.36, Icicle, None),
        plan(15.0, 0.9999999, Snowball, Some(0.6)),
    ],
    // Candy Citadel
    &[
        plan(30.0, 0.8399999, Splitter, Some(0.6)),
        plan(35.0, 0.9199999, Snowball, Some(0.85)),
        plan(35.0, 0.44, Splitter, Some(0.85)),
    ],
    // Glacial Fortress
    &[
        plan(65.0, 0.44, Snowball, Some(0.6)),
        plan(45.0, 0.52, Icicle, None),
        plan(10.0, 0.52, Snowball, Some(0.6)),
    ],
    // Krampus Keep
    &[
        plan(15.0, 0.9999999, OrnamentBomb, Some(0.85)),
        plan(65.0, 0.9199999, Icicle, None),
        plan(60.0, 0.67999995, Icicle, None),
    ],
];

#[test]
fn fast_guard_recorded_solutions_earn_three_stars_on_every_fort() {
    for (def, plans) in FORTS.iter().zip(THREE_STAR_CLEARS) {
        assert!(!plans.is_empty(), "{:?}: no recorded solution", def.id);
        assert!(plans.len() <= def.par_shots as usize);
        // The tutorial fort may fall to one perfect bomb; every later fort needs at least two
        // shots even with perfect information.
        assert!(
            plans.len() >= targets::GREEDY_MIN[def.id.index()],
            "{:?}: a {}-shot solution means the fort is too easy",
            def.id,
            plans.len()
        );
        let sim = replay(def.id, plans);
        assert_eq!(
            sim.phase,
            SiegePhase::Victory,
            "{:?}: recorded solution no longer clears the fort ({} elves left) — re-run \
             full_balance_sweep",
            def.id,
            sim.remaining_elves()
        );
        let result = sim.result.unwrap();
        assert!(result.victory && result.within_par, "{:?}: {result:?}", def.id);
        assert!(
            result.challenge.is_some() && result.challenge_met,
            "{:?}: challenge {:?} not met by the recorded solution",
            def.id,
            result.challenge
        );
        assert_eq!(result.stars, 3, "{:?}", def.id);
        // Par is not a gift: it leaves at most two spare shots over the perfect line, and the
        // loadout leaves room to miss.
        assert!(def.par_shots as usize <= plans.len() + 2, "{:?}", def.id);
        assert!(def.loadout.total() > def.par_shots as u32, "{:?}", def.id);
    }
}

#[test]
fn fast_guard_single_shots_never_clear_a_fort_and_new_ammo_earns_its_slot() {
    // Coarse always-on version of sweep (a): every ammo kind, with and without its tap ability,
    // on every seed.
    let aims = grid(10.0, 0.125);
    let taps = [None, Some(0.8)];
    let rows = per_fort(|def| {
        AmmoKind::ALL.map(|ammo| sweep_all_seeds(def.id, ammo, &aims, &taps).0)
    });
    for (def, rows) in FORTS.iter().zip(&rows) {
        for (ammo, row) in AmmoKind::ALL.iter().zip(rows) {
            assert!(row.hits * 2 > row.shots, "{:?}: the grid mostly misses", def.id);
            let share = row.full_clears as f32 / row.shots as f32;
            let limit = if def.id == FortId::GingerbreadGate {
                targets::FORT1_ONE_SHOT_MAX
            } else {
                0.0
            };
            assert!(
                share <= limit,
                "{:?}: {}/{} single {ammo:?} shots clear the whole fort ({:.1}%)",
                def.id,
                row.full_clears,
                row.shots,
                share * 100.0
            );
            // Partial damage: no fort is immune to a kind, and none is all-or-nothing.
            assert!(row.best_kos >= 1, "{:?}: {ammo:?} cannot hurt the fort", def.id);
        }
    }
    targets::assert_ammo_roles(&rows.iter().map(|r| r.to_vec()).collect::<Vec<_>>());
}

#[test]
fn fast_guard_sheltered_garrisons_need_the_right_tool() {
    // (e) for the Icicle: how many first shots on a grid reach the named, sheltered elves.
    let aims = grid(5.0, 0.1);
    let count = |fort: FortId, ammo: AmmoKind, opened: &dyn Fn(&SiegeSim) -> bool| -> u32 {
        let base = fresh(fort);
        let mut hits = 0;
        for &(angle_deg, power) in &aims {
            for tap_at in [None, Some(0.8)] {
                let p = plan(angle_deg, power, ammo, tap_at);
                if !threatens_fort(&base, p.cmd()) {
                    continue;
                }
                let mut sim = base.clone();
                sim.ammo_left = Loadout::new(1, 1, 1, 1);
                play_shot(&mut sim, p).expect("shot refused");
                if opened(&sim) {
                    hits += 1;
                }
            }
        }
        hits
    };
    // Marshmallow Bastion introduces the Icicle: it skewers the marshmallow plug and the cave
    // garrison behind it. A snowball only dents the plug.
    let cave = |sim: &SiegeSim| {
        sim.elves
            .iter()
            .filter(|e| e.knocked && ["Mallow", "Puff", "Fluff"].contains(&e.name))
            .count()
            >= 2
    };
    let fort = FortId::MarshmallowBastion;
    let icicle = count(fort, Icicle, &cave);
    let snow = count(fort, Snowball, &cave);
    println!("Bastion cave, 2+ KOs: icicle {icicle} snowball {snow}");
    assert!(icicle >= 3, "icicle opens the cave on {icicle} aims");
    assert!(icicle >= snow * 3, "icicle {icicle} vs snowball {snow}");

    // Krampus Keep: the mortared stone lids of the General's bunker only crack for an Icicle
    // (or, rarely, a bomb laid right on top).
    let fort = FortId::KrampusKeep;
    let lids: Vec<usize> = fort
        .blueprint()
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| b.mount == Mount::Fixed && b.material == BlockMaterial::FruitcakeStone)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(lids.len(), 2);
    let lid_broken = |sim: &SiegeSim| lids.iter().any(|&i| sim.blocks[i].destroyed);
    let by_ammo = AmmoKind::ALL.map(|a| count(fort, a, &lid_broken));
    println!("Krampus bunker lid broken by first shot [snow, split, bomb, icicle]: {by_ammo:?}");
    let icicle = by_ammo[AmmoKind::Icicle as usize];
    assert!(icicle >= 4, "{by_ammo:?}");
    for a in [Snowball, Splitter, OrnamentBomb] {
        assert!(icicle >= by_ammo[a as usize] * 3, "{a:?}: {by_ammo:?}");
    }
}

#[test]
fn fast_guard_modelled_players_small_sample() {
    // Small-sample version of sweep (c)/(d). The bots are seeded, so this is deterministic; the
    // bands are the sweep's widened by what a 3 x GAMES sample can resolve.
    const GAMES: u32 = 5;
    const SLACK: f32 = 0.15;
    let stats = per_fort(|def| {
        (
            play_bot(def.id, novice_shot, GAMES),
            play_bot(def.id, flailer_shot, GAMES),
        )
    });
    for (def, (novice, flailer)) in FORTS.iter().zip(&stats) {
        let i = def.id.index();
        let (lo, hi) = targets::NOVICE_WIN[i];
        let w = novice.win_rate();
        println!(
            "{:<20} novice {:>5.1}% KO/shot {:.2} flailer {:>5.1}%",
            def.name,
            100.0 * w,
            novice.ko_per_on_target_shot(),
            100.0 * flailer.win_rate()
        );
        assert!(
            w >= lo - SLACK && w <= hi + SLACK,
            "{:?}: novice wins {:.0}%, expected {:.0}..{:.0}% (+-{:.0})",
            def.id,
            100.0 * w,
            100.0 * lo,
            100.0 * hi,
            100.0 * SLACK
        );
        let k = novice.ko_per_on_target_shot();
        assert!(
            k >= targets::NOVICE_KO_PER_SHOT.0 - 0.15 && k <= targets::NOVICE_KO_PER_SHOT.1,
            "{:?}: novice KOs per on-target shot {k:.2}",
            def.id
        );
        assert!(
            flailer.win_rate() <= targets::FLAILER_MAX[i] + SLACK,
            "{:?}: flailer wins {:.0}%",
            def.id,
            100.0 * flailer.win_rate()
        );
        assert!(flailer.win_rate() < w, "{:?}: aiming must matter", def.id);
    }
    // The campaign gets harder: the first two forts are clearly kinder than the last two.
    let early = stats[0].0.wins + stats[1].0.wins;
    let late = stats[4].0.wins + stats[5].0.wins;
    assert!(early > late, "novice wins: forts 1-2 {early}, forts 5-6 {late}");
}

/// Balance targets, checked by `full_balance_sweep` on large samples and by the fast guards on
/// small ones (with wider tolerances there).
mod targets {
    /// (a) Largest share of the aim grid, per ammo kind, that may clear fort 1 with one shot.
    pub const FORT1_ONE_SHOT_MAX: f32 = 0.02;
    /// (b) Minimum greedy shots-to-clear per fort.
    pub const GREEDY_MIN: [usize; 6] = [1, 2, 2, 2, 3, 3];
    /// (c) Competent-novice win-rate band per fort.
    pub const NOVICE_WIN: [(f32, f32); 6] = [
        (0.85, 1.00),
        (0.68, 0.95),
        (0.58, 0.88),
        (0.48, 0.80),
        (0.40, 0.72),
        (0.35, 0.60),
    ];
    /// (c) Mean KOs per on-target novice shot.
    pub const NOVICE_KO_PER_SHOT: (f32, f32) = (0.8, 2.0);
    /// (c) A later fort may beat an earlier one by at most this much (sampling noise).
    pub const NOVICE_MONOTONE_SLACK: f32 = 0.05;
    /// (d) Random-flailer win-rate ceilings per fort.
    pub const FLAILER_MAX: [f32; 6] = [0.35, 0.20, 0.08, 0.08, 0.08, 0.08];

    /// (e) Checks on the single-shot rows (`rows[fort][ammo]`): the kind a fort introduces is
    /// the best opening tool there. The Icicle's role is checked on its actual targets by
    /// `fast_guard_sheltered_garrisons_need_the_right_tool`.
    pub fn ammo_role_misses(rows: &[Vec<super::SweepRow>]) -> Vec<String> {
        use crate::ammo::AmmoKind::{OrnamentBomb, Snowball, Splitter};
        let mean = |fort: usize, ammo: crate::ammo::AmmoKind| {
            let r = &rows[fort][ammo as usize];
            r.kos as f32 / r.hits.max(1) as f32
        };
        let mut misses = Vec::new();
        // Gate introduces the bomb (keg chain): its best shot out-scores the best snowball. (The
        // mean is no use here: two of three tap variants burst the bomb in mid-air.)
        let (bomb, snow) = (&rows[0][OrnamentBomb as usize], &rows[0][Snowball as usize]);
        if bomb.best_kos <= snow.best_kos {
            misses.push(format!(
                "(e) Gate: the best bomb KOs {}, no better than the best snowball's {}",
                bomb.best_kos, snow.best_kos
            ));
        }
        // Spire introduces the Splitter (three balconies) and it keeps paying on the spread-out
        // forts after it.
        for fort in [1, 3, 4, 5] {
            if mean(fort, Splitter) < mean(fort, Snowball) * 1.1 {
                misses.push(format!(
                    "(e) fort {}: splitter {:.2} KOs/hit is not clearly better than snowball {:.2}",
                    fort + 1,
                    mean(fort, Splitter),
                    mean(fort, Snowball)
                ));
            }
        }
        misses
    }

    pub fn assert_ammo_roles(rows: &[Vec<super::SweepRow>]) {
        let misses = ammo_role_misses(rows);
        assert!(misses.is_empty(), "{}", misses.join("\n"));
    }
}

/// One row of the single-shot sweep, summed over [`SEEDS`], plus the first few clearing plans.
fn sweep_all_seeds(
    fort: FortId,
    ammo: AmmoKind,
    aims: &[(f32, f32)],
    taps: &[Option<f32>],
) -> (SweepRow, Vec<(u64, Plan)>) {
    let mut total = SweepRow::default();
    let mut clears = Vec::new();
    for &seed in &SEEDS {
        let base = fresh_seeded(fort, seed);
        for &(angle_deg, power) in aims {
            for &tap_at in taps {
                let p = plan(angle_deg, power, ammo, tap_at);
                total.shots += 1;
                if !threatens_fort(&base, p.cmd()) {
                    continue;
                }
                total.hits += 1;
                let mut sim = base.clone();
                sim.ammo_left = Loadout::new(1, 1, 1, 1);
                let out = play_shot(&mut sim, p).expect("shot refused");
                total.kos += out.kos;
                total.best_kos = total.best_kos.max(out.kos);
                if out.cleared {
                    total.full_clears += 1;
                    if clears.len() < 4 {
                        clears.push((seed, p));
                    }
                }
            }
        }
    }
    (total, clears)
}

/// Run `job` for every fort on its own thread.
fn per_fort<T: Send>(job: impl Fn(&'static crate::forts::FortDef) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = FORTS
            .iter()
            .map(|def| {
                let job = &job;
                scope.spawn(move || job(def))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

/// The slow, thorough sweep. See the module docs for how to run it.
#[test]
#[ignore]
fn full_balance_sweep() {
    let aims = grid(5.0, 0.05);
    let taps = [None, Some(0.55), Some(0.85)];
    let greedy_aims = grid(5.0, 0.08);
    let greedy_taps = [None, Some(0.6), Some(0.85)];
    let games = env_usize("SIEGE_GAMES").unwrap_or(60) as u32;

    let sweeps = per_fort(|def| {
        AmmoKind::ALL
            .iter()
            .map(|&ammo| sweep_all_seeds(def.id, ammo, &aims, &taps))
            .collect::<Vec<_>>()
    });
    let greedy = per_fort(|def| greedy_clear(def.id, &greedy_aims, &greedy_taps));
    let novice = per_fort(|def| play_bot(def.id, novice_shot, games));
    let flailer = per_fort(|def| play_bot(def.id, flailer_shot, games));

    let mut failures = Vec::new();
    println!(
        "\n(a) Single-shot sweep: {} aims x {} tap variants x {} seeds per ammo. 'clr%' = share of the",
        aims.len(),
        taps.len(),
        SEEDS.len()
    );
    println!("    WHOLE grid that clears the fort with one shot; 'KO' = mean KOs over shots reaching the fort.\n");
    println!(
        "{:<20} {:>5} | {:>14} {:>14} {:>14} {:>14}",
        "fort", "elves", "Snowball", "Splitter", "Bomb", "Icicle"
    );
    println!(
        "{:<20} {:>5} | {:>14} {:>14} {:>14} {:>14}",
        "", "", "clr%    KO", "clr%    KO", "clr%    KO", "clr%    KO"
    );
    for (def, rows) in FORTS.iter().zip(&sweeps) {
        let elves = def.id.blueprint().elves.len();
        let mut line = format!("{:<20} {:>5} |", def.name, elves);
        for (ammo, (row, clears)) in AmmoKind::ALL.iter().zip(rows) {
            let share = row.full_clears as f32 / row.shots as f32;
            line.push_str(&format!(
                " {:>5.2}%  {:>5.2} ",
                100.0 * share,
                row.kos as f32 / row.hits.max(1) as f32
            ));
            let limit = if def.id == FortId::GingerbreadGate {
                targets::FORT1_ONE_SHOT_MAX
            } else {
                0.0
            };
            if share > limit {
                failures.push(format!(
                    "(a) {:?}: {ammo:?} one-shot clear share {:.2}% > {:.0}% (e.g. {clears:?})",
                    def.id,
                    share * 100.0,
                    limit * 100.0
                ));
            }
        }
        line.push_str(&format!(
            "| best {:?}",
            rows.iter().map(|(r, _)| r.best_kos).collect::<Vec<_>>()
        ));
        println!("{line}");
    }

    println!("\n(e) Ammo roles (mean KOs per hit by kind, from the rows above):");
    let role_rows: Vec<Vec<SweepRow>> = sweeps
        .iter()
        .map(|rows| rows.iter().map(|(row, _)| row.clone()).collect())
        .collect();
    let role_misses = targets::ammo_role_misses(&role_rows);
    println!(
        "    {}",
        if role_misses.is_empty() {
            "best bomb beats best snowball on the Gate; splitter beats snowball on forts 2, 4, 5, 6"
        } else {
            "MISSED"
        }
    );
    failures.extend(role_misses);

    println!("\n(b) Greedy perfect-information search (most KOs per shot):\n");
    let mut prev_len = 0;
    for (def, (plans, cleared)) in FORTS.iter().zip(&greedy) {
        let stars = replay(def.id, plans).result.map_or(0, |r| r.stars);
        println!(
            "{:<20} {} in {}/{} shots (par {}, {stars} stars)",
            def.name,
            if *cleared { "cleared" } else { "NOT CLEARED" },
            plans.len(),
            def.loadout.total(),
            def.par_shots
        );
        if !cleared {
            failures.push(format!("(b) {:?}: greedy search could not clear it", def.id));
        }
        if plans.len() < targets::GREEDY_MIN[def.id.index()] {
            failures.push(format!(
                "(b) {:?}: greedy clears in {} shots, want >= {}",
                def.id,
                plans.len(),
                targets::GREEDY_MIN[def.id.index()]
            ));
        }
        if plans.len() < prev_len {
            failures.push(format!(
                "(b) {:?}: greedy shots {} < previous fort's {prev_len}",
                def.id,
                plans.len()
            ));
        }
        prev_len = plans.len();
    }

    println!(
        "\n(c)/(d) Modelled players, {} attempts per fort ({} seeds x {games}):\n",
        SEEDS.len() as u32 * games,
        SEEDS.len()
    );
    println!(
        "{:<20} | {:>10} {:>9} {:>9} {:>9} | {:>11}",
        "fort", "novice win", "KO/shot", "shots/win", "stars/win", "flailer win"
    );
    let mut prev_win = 1.0_f32;
    for ((def, n), f) in FORTS.iter().zip(&novice).zip(&flailer) {
        let i = def.id.index();
        println!(
            "{:<20} | {:>9.1}% {:>9.2} {:>9.1} {:>9.1} | {:>10.1}%",
            def.name,
            100.0 * n.win_rate(),
            n.ko_per_on_target_shot(),
            n.shots_in_wins as f32 / n.wins.max(1) as f32,
            n.stars as f32 / n.wins.max(1) as f32,
            100.0 * f.win_rate()
        );
        let (lo, hi) = targets::NOVICE_WIN[i];
        if n.win_rate() < lo || n.win_rate() > hi {
            failures.push(format!(
                "(c) {:?}: novice win rate {:.1}% outside {:.0}..{:.0}%",
                def.id,
                100.0 * n.win_rate(),
                100.0 * lo,
                100.0 * hi
            ));
        }
        if n.win_rate() > prev_win + targets::NOVICE_MONOTONE_SLACK {
            failures.push(format!(
                "(c) {:?}: novice win rate {:.1}% is higher than the previous fort's {:.1}%",
                def.id,
                100.0 * n.win_rate(),
                100.0 * prev_win
            ));
        }
        prev_win = n.win_rate();
        let (klo, khi) = targets::NOVICE_KO_PER_SHOT;
        let k = n.ko_per_on_target_shot();
        if k < klo || k > khi {
            failures.push(format!(
                "(c) {:?}: novice KOs per on-target shot {k:.2} outside {klo}..{khi}",
                def.id
            ));
        }
        if f.win_rate() > targets::FLAILER_MAX[i] {
            failures.push(format!(
                "(d) {:?}: flailer wins {:.1}% > {:.0}%",
                def.id,
                100.0 * f.win_rate(),
                100.0 * targets::FLAILER_MAX[i]
            ));
        }
    }

    println!("\n// Greedy solutions; paste into THREE_STAR_CLEARS where they earn 3 stars:");
    println!("const THREE_STAR_CLEARS: [&[Plan]; FortId::COUNT] = [");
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
    if failures.is_empty() {
        println!("All balance targets met.");
    } else {
        println!("BALANCE TARGETS MISSED:\n{}", failures.join("\n"));
    }
    assert!(
        failures.is_empty(),
        "balance targets missed:\n{}",
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------------------------
// Modelled players
// ---------------------------------------------------------------------------------------------

/// Roughly unit-variance, bell-shaped noise (sum of four uniforms).
fn gaussish(rng: &mut Rng) -> f32 {
    (0..4).map(|_| rng.range_f32(-1.0, 1.0)).sum::<f32>() * 0.866
}

/// 1-sigma aiming error of the modelled novice: "about +-3 degrees and +-6 % power" read as 2 sigma.
const NOVICE_ANGLE_SIGMA_DEG: f32 = 1.5;
const NOVICE_POWER_SIGMA: f32 = 0.03;

/// Drag/wind-aware free flight of `cmd` ignoring every obstacle: the closest the path gets to `target`.
fn free_flight_miss(sim: &SiegeSim, cmd: LaunchCommand, target: Vec2) -> (f32, f32) {
    let mut p = Projectile::from_launch(cmd);
    let spec = p.spec();
    let dt = SUB_DT * 3.0;
    let mut best = (f32::MAX, 0.0_f32);
    for _ in 0..1200 {
        ballistic_advance(&mut p.pos, &mut p.vel, spec, sim.current_wind_x(), dt);
        let d = p.pos.distance(target);
        if d < best.0 {
            // Signed: positive when the path passes beyond/above the target.
            let long = if p.pos.x > target.x || p.pos.y > target.y { 1.0 } else { -1.0 };
            best = (d, long);
        }
        if p.pos.y < 0.0 || p.pos.x > target.x + 6.0 {
            break;
        }
    }
    best
}

/// The power at which a shot at `angle_deg` passes through `target` (bisection on the free flight),
/// or `None` if it cannot be reached at that elevation.
fn solve_power(sim: &SiegeSim, ammo: AmmoKind, angle_deg: f32, target: Vec2) -> Option<f32> {
    // Does the free path at this power cross the target's column above (+) or below (-) the target?
    let over = |power: f32| -> f32 {
        let mut p = Projectile::from_launch(LaunchCommand {
            angle_rad: angle_deg.to_radians(),
            power,
            ammo,
        });
        let spec = p.spec();
        let dt = SUB_DT * 3.0;
        for _ in 0..1200 {
            let prev = p.pos;
            ballistic_advance(&mut p.pos, &mut p.vel, spec, sim.current_wind_x(), dt);
            if p.pos.x >= target.x {
                let f = (target.x - prev.x) / (p.pos.x - prev.x).max(1e-5);
                return prev.y + (p.pos.y - prev.y) * f - target.y;
            }
            if p.pos.y < -1.0 {
                return -100.0;
            }
        }
        -100.0
    };
    if over(1.0) < 0.0 || over(0.0) > 0.0 {
        return None;
    }
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        if over(mid) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

/// What a modelled player decided for one shot.
#[derive(Clone, Copy, Debug)]
struct BotShot {
    cmd: LaunchCommand,
    /// Tap when this fraction of the predicted flight has elapsed.
    tap_fraction: Option<f32>,
    /// Icicle: tap when a 72-degree dive from the current position would land on this point.
    dive_on: Option<Vec2>,
}

fn fire_bot_shot(sim: &mut SiegeSim, shot: BotShot) -> ShotOutcome {
    let tap_time = shot
        .tap_fraction
        .map(|f| sim.predict_flight(shot.cmd).flight_time * f);
    play_shot_with(sim, shot.cmd, |sim, t| {
        if let Some(tt) = tap_time {
            return t >= tt;
        }
        if let (Some(target), Some(p)) = (shot.dive_on, sim.primary_projectile()) {
            let height = p.pos.y - target.y;
            return height > 0.8 && p.vel.y < 2.0 && target.x - p.pos.x <= height * 0.325;
        }
        false
    })
    .expect("bot fired an empty slot")
}

/// True when something that stops a snowball (stone, terrain, marshmallow) hangs over `pos`.
fn is_roofed(sim: &SiegeSim, pos: Vec2) -> bool {
    sim.blocks.iter().any(|b| {
        !b.destroyed
            && !b.is_shard
            && matches!(
                b.material,
                BlockMaterial::Bedrock | BlockMaterial::FruitcakeStone | BlockMaterial::Marshmallow
            )
            && (b.pos.x - pos.x).abs() < b.half.x + 0.1
            && b.pos.y - b.half.y > pos.y
            && b.pos.y - b.half.y < pos.y + 3.2
    })
}

/// The block (if any) that roofs `pos` in the sense of [`is_roofed`], preferring terrain.
fn roof_is_rock(sim: &SiegeSim, pos: Vec2) -> bool {
    sim.blocks.iter().any(|b| {
        !b.destroyed
            && b.material == BlockMaterial::Bedrock
            && (b.pos.x - pos.x).abs() < b.half.x + 0.1
            && b.pos.y - b.half.y > pos.y
            && b.pos.y - b.half.y < pos.y + 3.2
    })
}

/// The rope of a weight hanging over `pos`, if any.
fn rope_over(sim: &SiegeSim, pos: Vec2) -> Option<Vec2> {
    sim.blocks.iter().find_map(|b| {
        let (anchor, _) = b.hung_from?;
        let over = !b.destroyed
            && b.mass > 2.0
            && (b.pos.x - pos.x).abs() < b.half.x + 0.3
            && b.pos.y > pos.y + 1.0;
        (over && !sim.blocks[anchor].destroyed).then(|| sim.blocks[anchor].pos)
    })
}

/// A pinned ice chock holding back a keg, if any.
fn keg_chock(sim: &SiegeSim) -> Option<Vec2> {
    sim.blocks.iter().find_map(|b| {
        let is_chock = !b.destroyed
            && b.pinned
            && b.material == BlockMaterial::Ice
            && b.half.x * b.half.y < 0.06
            && b.angle.abs() > 0.05;
        let holds_keg = sim.blocks.iter().any(|k| {
            !k.destroyed && k.material == BlockMaterial::OrnamentKeg && k.pos.distance(b.pos) < 0.9
        });
        (is_chock && holds_keg).then_some(b.pos)
    })
}

/// The "competent novice": picks a living elf (or the keg, rope or chock that the fort's hint
/// points at), picks ammo by simple rules of thumb, lines the shot up with the preview and then
/// lets fly with human aiming error.
fn novice_shot(sim: &SiegeSim, rng: &mut Rng) -> BotShot {
    use AmmoKind::*;
    let alive: Vec<&ElfTarget> = sim.elves.iter().filter(|e| !e.knocked).collect();
    let elf = alive[(rng.next_u64() % alive.len() as u64) as usize];
    let mut target = elf.pos;
    let cluster = alive.iter().filter(|e| e.pos.distance(elf.pos) < 2.0).count();
    let roofed = is_roofed(sim, elf.pos);
    let rock_roof = roof_is_rock(sim, elf.pos);
    let keg = sim
        .blocks
        .iter()
        .filter(|b| !b.destroyed && b.material == BlockMaterial::OrnamentKeg)
        .filter(|b| b.pos.distance(elf.pos) < 2.1)
        .min_by(|a, b| a.pos.distance(elf.pos).total_cmp(&b.pos.distance(elf.pos)));

    // Set-piece targets first: the rope over this elf, the chock, the keg beside it.
    let mut gadget = false;
    if let Some(rope) = rope_over(sim, elf.pos) {
        target = rope;
        gadget = true;
    } else if let Some(chock) = keg_chock(sim).filter(|_| rng.next_f32() < 0.25) {
        target = chock;
        gadget = true;
    } else if let Some(k) = keg {
        if !is_roofed(sim, k.pos) && rng.next_f32() < 0.6 {
            target = k.pos;
            gadget = true;
        }
    }

    let prefs: [AmmoKind; 4] = if gadget {
        [Snowball, Splitter, OrnamentBomb, Icicle]
    } else if roofed {
        [Icicle, OrnamentBomb, Snowball, Splitter]
    } else if cluster >= 2 {
        [OrnamentBomb, Splitter, Snowball, Icicle]
    } else if elf.helmet_intact {
        [Snowball, Icicle, Splitter, OrnamentBomb]
    } else {
        [Snowball, Splitter, Icicle, OrnamentBomb]
    };
    let mut ammo = prefs
        .into_iter()
        .find(|&k| sim.ammo_count(k) > 0)
        .expect("novice asked to shoot with an empty loadout");
    // Not optimal: one shot in five is whatever happens to be selected.
    if rng.next_f32() < 0.2 {
        let have: Vec<AmmoKind> = AmmoKind::ALL
            .into_iter()
            .filter(|&k| sim.ammo_count(k) > 0)
            .collect();
        ammo = have[(rng.next_u64() % have.len() as u64) as usize];
    }

    // Icicles are lobbed over a breakable roof and dived through it; under solid rock they are
    // fired flat like everything else, which is aimed straight at the target.
    let dive = ammo == Icicle && !gadget && !rock_roof;
    let aim_point = if dive {
        target + Vec2::new(0.6, 3.6)
    } else {
        target
    };
    let angles: &[f32] = if dive {
        &[44.0, 52.0, 60.0, 68.0]
    } else {
        &[18.0, 26.0, 34.0, 42.0, 50.0, 58.0, 66.0]
    };
    let mut best: Option<(f32, LaunchCommand)> = None;
    for &angle_deg in angles {
        let Some(power) = solve_power(sim, ammo, angle_deg, aim_point) else {
            continue;
        };
        let cmd = LaunchCommand {
            angle_rad: angle_deg.to_radians(),
            power,
            ammo,
        };
        // What the preview shows: where this shot first touches something.
        let miss = if dive {
            // The lob has to clear everything on the way to the point above the target.
            // (with a little margin: a lob that only just clears an obstacle is not a plan).
            let blocked = [(0.0, 0.0), (-3.0_f32, 0.0), (0.0, -0.05)].iter().any(|&(da, dp)| {
                let probe = LaunchCommand {
                    angle_rad: cmd.angle_rad + da.to_radians(),
                    power: (cmd.power + dp).max(0.0),
                    ammo,
                };
                sim.predict_flight(probe)
                    .impact
                    .is_some_and(|p| p.x < target.x - 2.0)
            });
            free_flight_miss(sim, cmd, aim_point).0 + if blocked { 20.0 } else { 0.0 }
        } else {
            sim.predict_flight(cmd)
                .impact
                .map_or(50.0, |p| p.distance(target))
        };
        // Near-ties go to the flatter shot, which is the one a beginner lines up first.
        if best.is_none_or(|(m, _)| miss < m - 0.35) {
            best = Some((miss, cmd));
        }
    }
    let mut cmd = best.map(|b| b.1).unwrap_or(LaunchCommand {
        angle_rad: 45.0_f32.to_radians(),
        power: 0.6,
        ammo,
    });
    cmd.angle_rad += (gaussish(rng) * NOVICE_ANGLE_SIGMA_DEG).to_radians();
    cmd.power = (cmd.power + gaussish(rng) * NOVICE_POWER_SIGMA).clamp(0.0, 1.0);

    let tap_fraction = match ammo {
        Splitter => Some((0.72 + gaussish(rng) * 0.07).clamp(0.3, 0.97)),
        _ => None,
    };
    BotShot {
        cmd,
        tap_fraction,
        dive_on: dive.then(|| target + Vec2::new(gaussish(rng) * 0.35, 0.0)),
    }
}

/// The random flailer: uniform angle and power, random ammo, a coin-flip tap at a random moment.
fn flailer_shot(sim: &SiegeSim, rng: &mut Rng) -> BotShot {
    let have: Vec<AmmoKind> = AmmoKind::ALL
        .into_iter()
        .filter(|&k| sim.ammo_count(k) > 0)
        .collect();
    let ammo = have[(rng.next_u64() % have.len() as u64) as usize];
    BotShot {
        cmd: LaunchCommand {
            angle_rad: rng.range_f32(8.0, 78.0).to_radians(),
            power: rng.next_f32(),
            ammo,
        },
        tap_fraction: (rng.next_f32() < 0.5).then(|| rng.range_f32(0.3, 0.95)),
        dive_on: None,
    }
}

#[derive(Default, Clone, Debug)]
struct BotStats {
    games: u32,
    wins: u32,
    shots: u32,
    on_target: u32,
    kos_on_target: u32,
    shots_in_wins: u32,
    stars: u32,
    /// How often each elf (by spawn index) was still standing at the end.
    survivors: Vec<u32>,
}

impl BotStats {
    fn win_rate(&self) -> f32 {
        self.wins as f32 / self.games.max(1) as f32
    }
    fn ko_per_on_target_shot(&self) -> f32 {
        self.kos_on_target as f32 / self.on_target.max(1) as f32
    }
}

type Bot = fn(&SiegeSim, &mut Rng) -> BotShot;

/// Play `games_per_seed` whole attempts per seed in [`SEEDS`] with `bot`.
fn play_bot(fort: FortId, bot: Bot, games_per_seed: u32) -> BotStats {
    let mut stats = BotStats::default();
    for (si, &seed) in SEEDS.iter().enumerate() {
        let base = fresh_seeded(fort, seed);
        stats.survivors.resize(base.elves.len(), 0);
        for g in 0..games_per_seed {
            let mut sim = base.clone();
            let mut rng = Rng::new(0xB07 ^ (fort.index() as u64) << 40 ^ (si as u64) << 32 ^ g as u64);
            for _ in 0..8 {
                rng.next_u64();
            }
            while sim.phase == SiegePhase::Aiming {
                let shot = bot(&sim, &mut rng);
                let out = fire_bot_shot(&mut sim, shot);
                stats.shots += 1;
                if out.on_target {
                    stats.on_target += 1;
                    stats.kos_on_target += out.kos;
                }
            }
            stats.games += 1;
            if sim.phase == SiegePhase::Victory {
                stats.wins += 1;
                stats.shots_in_wins += sim.shots_fired;
                stats.stars += sim.result.map_or(0, |r| r.stars as u32);
            }
            for e in sim.elves.iter().filter(|e| !e.knocked) {
                stats.survivors[e.id] += 1;
            }
        }
    }
    stats
}

fn env_usize(name: &str) -> Option<usize> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

/// Design tool: everything about one fort (`SIEGE_FORT=<0..5>`, default all), cheaply.
#[test]
#[ignore]
fn fort_probe() {
    let only = env_usize("SIEGE_FORT");
    let games = env_usize("SIEGE_GAMES").unwrap_or(40) as u32;
    let do_greedy = env_usize("SIEGE_GREEDY").unwrap_or(1) == 1;
    let forts: Vec<&crate::forts::FortDef> = FORTS
        .iter()
        .filter(|d| only.is_none_or(|i| d.id.index() == i))
        .collect();
    let reports: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = forts
            .iter()
            .map(|def| scope.spawn(move || probe_report(def, games, do_greedy)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in reports {
        println!("{r}");
    }
}

fn probe_report(def: &crate::forts::FortDef, games: u32, do_greedy: bool) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let sim = fresh(def.id);
    let names: Vec<&str> = sim.elves.iter().map(|e| e.name).collect();
    writeln!(
        out,
        "=== {} — {} blocks, {} elves, x {:.1}..{:.1}, top {:.1}, loadout {:?}, par {}",
        def.name,
        sim.blocks.len(),
        sim.elves.len(),
        sim.fort_min_x,
        sim.fort_max_x,
        sim.fort_max_y,
        def.loadout.counts,
        def.par_shots
    )
    .unwrap();
    let aims = grid(5.0, 0.08);
    for ammo in AmmoKind::ALL {
        let row = sweep_first_shot(def.id, SEEDS[0], ammo, &aims, &[None, Some(0.8)]);
        writeln!(
            out,
            "  first shot {:<13} hits {:>4}/{:<4} clears {:>3} ({:.2}%)  KO/hit {:.2}  best {}",
            format!("{ammo:?}"),
            row.hits,
            row.shots,
            row.full_clears,
            100.0 * row.full_clears as f32 / row.shots as f32,
            row.kos as f32 / row.hits.max(1) as f32,
            row.best_kos
        )
        .unwrap();
    }
    if do_greedy {
        let (plans, cleared) = greedy_clear(def.id, &grid(5.0, 0.1), &[None, Some(0.8)]);
        writeln!(
            out,
            "  greedy: {} in {} shots: {:?}",
            if cleared { "CLEARED" } else { "FAILED" },
            plans.len(),
            plans
                .iter()
                .map(|p| format!("{:?}@{}/{:.2}{}", p.ammo, p.angle_deg, p.power, if p.tap_at.is_some() { "+tap" } else { "" }))
                .collect::<Vec<_>>()
        )
        .unwrap();
    }
    for (label, bot) in [("novice ", novice_shot as Bot), ("flailer", flailer_shot as Bot)] {
        let st = play_bot(def.id, bot, games);
        writeln!(
            out,
            "  {label}: win {:>5.1}%  on-target {:>4.1}%  KO/on-target {:.2}  shots/win {:.1}  stars/win {:.1}  survivors {:?}",
            100.0 * st.win_rate(),
            100.0 * st.on_target as f32 / st.shots.max(1) as f32,
            st.ko_per_on_target_shot(),
            st.shots_in_wins as f32 / st.wins.max(1) as f32,
            st.stars as f32 / st.wins.max(1) as f32,
            names
                .iter()
                .zip(&st.survivors)
                .map(|(n, s)| format!("{n}:{}", 100 * s / st.games.max(1)))
                .collect::<Vec<_>>()
        )
        .unwrap();
    }
    out
}

/// Design tool: draw every fort as ASCII (4 columns and 2 rows per metre).
#[test]
#[ignore]
fn fort_ascii() {
    let only = env_usize("SIEGE_FORT");
    for def in FORTS.iter().filter(|d| only.is_none_or(|i| d.id.index() == i)) {
        let sim = fresh(def.id);
        let (x0, x1) = (sim.fort_min_x.min(6.0) - 1.0, sim.fort_max_x + 1.5);
        let top = sim.fort_max_y + 1.0;
        let cols = ((x1 - x0) * 4.0) as usize;
        let rows = (top * 2.5) as usize;
        println!("=== {} (x {:.1}..{:.1})", def.name, x0, x1);
        for r in (0..rows).rev() {
            let y = (r as f32 + 0.5) / 2.5;
            let line: String = (0..cols)
                .map(|c| {
                    let p = Vec2::new(x0 + (c as f32 + 0.5) / 4.0, y);
                    if sim.elves.iter().any(|e| {
                        let (a, b) = e.capsule_endpoints();
                        closest_point_on_segment(p, a, b).distance(p) < e.radius + 0.1
                    }) {
                        return '@';
                    }
                    for b in &sim.blocks {
                        if b.closest_point(p).distance(p) < 1e-4 {
                            return match b.material {
                                BlockMaterial::Gingerbread => 'G',
                                BlockMaterial::Ice => 'i',
                                BlockMaterial::CandyBeam => 'c',
                                BlockMaterial::FruitcakeStone => 'S',
                                BlockMaterial::Marshmallow => 'm',
                                BlockMaterial::OrnamentKeg => 'K',
                                BlockMaterial::Bedrock => '#',
                            };
                        }
                    }
                    ' '
                })
                .collect();
            println!("{:>4.1} |{line}", y);
        }
        println!("     +{}", "-".repeat(cols));
    }
}

/// Design tool: spawn overlaps and what is still awake / has moved after idling.
#[test]
#[ignore]
fn fort_idle_report() {
    for def in FORTS.iter() {
        let mut sim = fresh(def.id);
        for i in 0..sim.blocks.len() {
            for j in (i + 1)..sim.blocks.len() {
                if let Some(m) = sat_obb_obb_manifold(&sim.blocks[i], &sim.blocks[j]) {
                    let p = m.pens[..m.count].iter().copied().fold(0.0_f32, f32::max);
                    if p > 0.01 {
                        println!("{:?}: blocks {i}/{j} overlap {p:.3}", def.id);
                    }
                }
            }
        }
        let init: Vec<(Vec2, f32)> = sim.blocks.iter().map(|b| (b.pos, b.angle)).collect();
        sim.wake_all();
        for _ in 0..(20 * 120) {
            sim.step(STEP_DT);
        }
        for (b, (p, a)) in sim.blocks.iter().zip(&init) {
            if b.awake || b.pos.distance(*p) > 0.03 || (b.angle - a).abs() > 0.03 || b.destroyed {
                println!(
                    "{:?}: block {} {:?} awake={} moved {:.3} rot {:.3} destroyed={} vel {:.3} w {:.3}",
                    def.id, b.id, b.material, b.awake, b.pos.distance(*p), b.angle - a, b.destroyed, b.vel.length(), b.ang_vel
                );
            }
        }
        for e in &sim.elves {
            if e.knocked || e.hp < e.max_hp || e.pos.distance(e.home_pos) > 0.05 {
                println!("{:?}: elf {} hp {:.0}/{:.0} moved {:.3}", def.id, e.name, e.hp, e.max_hp, e.pos.distance(e.home_pos));
            }
        }
    }
}

/// Design tool: replay `SIEGE_SHOTS="Splitter,20,1.0,0.8;Snowball,45,0.6,-"` on `SIEGE_FORT` and
/// narrate what happened.
#[test]
#[ignore]
fn shot_trace() {
    let fort = FortId::from_index(env_usize("SIEGE_FORT").unwrap_or(0)).unwrap();
    let seed = env_usize("SIEGE_SEED").map_or(SEEDS[0], |s| s as u64);
    let shots = std::env::var("SIEGE_SHOTS").unwrap_or_default();
    let mut sim = fresh_seeded(fort, seed);
    for spec in shots.split(';').filter(|s| !s.is_empty()) {
        let parts: Vec<&str> = spec.split(',').collect();
        let ammo = match parts[0] {
            "Snowball" => Snowball,
            "Splitter" => Splitter,
            "OrnamentBomb" | "Bomb" => OrnamentBomb,
            _ => Icicle,
        };
        let p = plan(
            parts[1].parse().unwrap(),
            parts[2].parse().unwrap(),
            ammo,
            parts.get(3).and_then(|t| t.parse().ok()),
        );
        let cmd = p.cmd();
        let tap_time = p.tap_at.map(|f| sim.predict_flight(cmd).flight_time * f);
        println!("--- {p:?} wind {:.2} predicted impact {:?}", sim.current_wind_x(), sim.predict_flight(cmd).impact);
        assert!(sim.fire(cmd));
        let mut t = 0.0;
        while matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            sim.step(STEP_DT);
            t += STEP_DT;
            if tap_time.is_some_and(|tt| t >= tt) && sim.ability_ready() {
                sim.trigger_ability();
            }
            for ev in sim.drain_events() {
                match ev {
                    SiegeEvent::ElfKnocked { elf_id, pos, cause, .. } => {
                        println!("  {t:5.2}s KO {} ({cause:?}) at {pos:.1?}", sim.elves[elf_id].name)
                    }
                    SiegeEvent::Explosion { pos, keg, .. } => println!("  {t:5.2}s explosion keg={keg} at {pos:.1?}"),
                    SiegeEvent::BlockBroken { pos, material, .. } => println!("  {t:5.2}s broke {material:?} at {pos:.1?}"),
                    SiegeEvent::HelmetPopped { elf_id, .. } => println!("  {t:5.2}s helmet {}", sim.elves[elf_id].name),
                    SiegeEvent::AbilityTriggered { pos, .. } => println!("  {t:5.2}s ability at {pos:.1?}"),
                    _ => {}
                }
            }
        }
        println!("  first impact {:?}; phase {:?}; summary {:?}", sim.first_impact_pos, sim.phase, sim.last_shot_summary);
        for e in sim.elves.iter().filter(|e| !e.knocked) {
            println!("  alive {} hp {:.0}/{:.0} helmet {} at {:.1?}", e.name, e.hp, e.max_hp, e.helmet_intact, e.pos);
        }
    }
    println!("result {:?}", sim.result);
}

/// Design tool: narrate `SIEGE_GAMES` novice attempts on `SIEGE_FORT`.
#[test]
#[ignore]
fn novice_trace() {
    let fort = FortId::from_index(env_usize("SIEGE_FORT").unwrap_or(0)).unwrap();
    for g in 0..env_usize("SIEGE_GAMES").unwrap_or(3) as u64 {
        let mut sim = fresh(fort);
        let mut rng = Rng::new(0xABC ^ g);
        println!("=== game {g}");
        while sim.phase == SiegePhase::Aiming {
            let shot = novice_shot(&sim, &mut rng);
            let before: Vec<bool> = sim.elves.iter().map(|e| e.knocked).collect();
            let out = fire_bot_shot(&mut sim, shot);
            let kos: Vec<String> = sim
                .elves
                .iter()
                .filter(|e| e.knocked && !before[e.id])
                .map(|e| format!("{}({:?})", e.name, e.ko_cause.unwrap()))
                .collect();
            println!(
                "  {:?} {:.0}deg p{:.2} tap {:?} dive {:?} -> first impact {:.1?} ability {} broke {} KOs {:?}",
                shot.cmd.ammo,
                shot.cmd.angle_rad.to_degrees(),
                shot.cmd.power,
                shot.tap_fraction,
                shot.dive_on.map(|d| (d.x, d.y)),
                sim.first_impact_pos.map(|p| (p.x, p.y)),
                sim.last_shot_summary.map_or(false, |s| s.ability_used),
                sim.last_shot_summary.map_or(0, |s| s.blocks_broken),
                kos
            );
            let _ = out;
        }
        println!(
            "  => {:?}; alive: {:?}",
            sim.phase,
            sim.elves
                .iter()
                .filter(|e| !e.knocked)
                .map(|e| format!("{} {:.0}hp", e.name, e.hp))
                .collect::<Vec<_>>()
        );
    }
}
