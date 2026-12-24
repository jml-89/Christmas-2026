//! Balance harness: evidence that the forts are neither trivial nor impossible, that each fort's
//! gimmick is achievable, and that an honest limited-information player wins about as often as
//! intended.
//!
//! * `fast_guard_*` tests always run (coarse grids, small bot samples, replays of recorded plans).
//! * `full_balance_sweep` is `#[ignore]`d (about a minute): run it after touching ammo, physics
//!   or forts: `cargo test -p snowball-siege full_balance_sweep -- --ignored --nocapture`.
//!   It prints the honest-bot win table, the one-shot table and the gimmick achievability bands.
//! * `find_three_star_plans` (`#[ignore]`d) searches for the recorded plans below and prints them
//!   in the form `THREE_STAR_CLEARS` expects.
//!
//! # The honest bot
//!
//! The "novice" of earlier rounds was an aimbot (it solved power against the full flight
//! prediction and knew about ropes, chocks and roofs). [`honest_shot`] replaces it and may only
//! use what a player sees:
//! * the landing marker ([`SiegeSim::predict_landing`], at the fort's information level) while
//!   "dragging" — it bisects power until the marker is on its target, trying a few angles;
//! * the positions of the living elves and of the highlighted gimmick blocks
//!   ([`SiegeSim::gimmick_targets`]) — with probability one half it aims at a gimmick block (with
//!   the fort's gimmick ammo, if it names one), otherwise at a random living elf with a random
//!   ammo kind it still has;
//! * its own previous aim (the aim persists between shots, as in the app): a small nudge from the
//!   last aim is executed more steadily than a fresh drag across the screen;
//! * where its previous shot actually struck (the last-shot ghost): when it goes for the same
//!   spot again it shifts its aim point against most of the miss;
//! * for the last fort's dive, the dive marker ([`SiegeSim::predict_dive_landing`]): it taps when
//!   the marker is over the lid, after a human reaction delay.
//!
//! Its release is then perturbed by up to +-3 degrees and +-6 % power (uniform).

use super::*;
use crate::forts::{FORTS, FortDef};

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

#[derive(Clone, Copy, Debug, Default)]
struct ShotOutcome {
    kos: u32,
    kegs: u32,
    cleared: bool,
    /// The shot's first contact was within a metre of the fort's footprint.
    on_target: bool,
    ability_used: bool,
}

/// Fire `cmd` and step until the shot has fully resolved, calling `tap(sim, seconds_since_launch)`
/// every step while the ability is available. Returns `None` if the shot was refused.
fn play_shot_with(
    sim: &mut SiegeSim,
    cmd: LaunchCommand,
    mut tap: impl FnMut(&SiegeSim, f32) -> bool,
) -> Option<ShotOutcome> {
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
    let summary = sim.last_shot_summary.unwrap_or_default();
    Some(ShotOutcome {
        kos: (alive_before - sim.remaining_elves()) as u32,
        kegs: summary.kegs,
        cleared: sim.phase == SiegePhase::Victory,
        on_target,
        ability_used: summary.ability_used,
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

fn env_usize(name: &str) -> Option<usize> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

/// Run `job` for every fort on its own thread.
fn per_fort<T: Send>(job: impl Fn(&'static FortDef) -> T + Sync) -> Vec<T> {
    std::thread::scope(|s| {
        let job = &job;
        let handles: Vec<_> = FORTS.iter().map(|def| s.spawn(move || job(def))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

// ---------------------------------------------------------------------------------------------
// Design targets (one place)
// ---------------------------------------------------------------------------------------------

mod targets {
    /// Intended honest-bot win rate per fort, in campaign order.
    pub const HONEST_WIN: [f32; 6] = [0.85, 0.75, 0.65, 0.55, 0.50, 0.40];
    /// Tolerance of the big-sample sweep around [`HONEST_WIN`] (fort 1 is a floor: ">= 85 %").
    pub const BIG_SAMPLE_TOL: f32 = 0.10;
    /// Extra slack for the always-on small sample.
    pub const SMALL_SAMPLE_TOL: f32 = 0.22;
    /// Share of first shots, per ammo kind the fort issues, allowed to clear fort 1 outright (the
    /// tutorial may fall to one perfect bomb on the kegs); every later fort allows none.
    pub const FORT1_ONE_SHOT_MAX: f32 = 0.04;
}

// ---------------------------------------------------------------------------------------------
// The honest limited-information bot
// ---------------------------------------------------------------------------------------------

const BOT_ANGLE_NOISE_DEG: f32 = 3.0;
const BOT_POWER_NOISE: f32 = 0.06;
/// Probability of going for the highlighted gimmick when one is on offer.
const BOT_GIMMICK_CHANCE: f32 = 0.5;

#[derive(Clone, Copy, Debug)]
enum TapRule {
    Never,
    /// Tap at this fraction of the predicted free flight.
    AtFraction(f32),
    /// Tap when the dive marker is over `x0..x1`, after `delay` seconds of reaction time.
    DiveOver {
        x0: f32,
        x1: f32,
        delay: f32,
    },
}

#[derive(Clone, Copy, Debug)]
struct BotShot {
    cmd: LaunchCommand,
    tap: TapRule,
    gimmick: bool,
    target: Vec2,
}

#[derive(Clone, Copy, Debug, Default)]
struct BotMemory {
    /// The aim as it was released last time (the aim persists between shots).
    last: Option<LaunchCommand>,
    /// What the last shot was aimed at, and where it first struck (the ghost).
    last_target: Option<Vec2>,
    last_impact: Option<Vec2>,
}

fn pick<T: Copy>(items: &[T], rng: &mut Rng) -> T {
    items[(rng.next_u64() % items.len() as u64) as usize]
}

/// A random ammo kind the player still has, weighted by how many shots of it are left.
fn random_ammo(sim: &SiegeSim, rng: &mut Rng) -> AmmoKind {
    let mut n = rng.next_u64() % sim.shots_left() as u64;
    for k in AmmoKind::ALL {
        let c = sim.ammo_count(k) as u64;
        if n < c {
            return k;
        }
        n -= c;
    }
    unreachable!("the bot is only asked while ammo remains")
}

/// "Drag until the landing marker sits on the target": for one launch angle, bisect the power on
/// the marker's x and return `(power, distance from marker to target)`.
fn marker_power_for(sim: &SiegeSim, ammo: AmmoKind, angle_deg: f32, target: Vec2) -> (f32, f32) {
    let landing = |power: f32| {
        sim.predict_landing(LaunchCommand {
            angle_rad: angle_deg.to_radians(),
            power,
            ammo,
        })
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..8 {
        let mid = 0.5 * (lo + hi);
        match landing(mid) {
            Some(h) if h.point.x < target.x => lo = mid,
            Some(_) => hi = mid,
            None => hi = mid,
        }
    }
    let power = 0.5 * (lo + hi);
    let dist = landing(power).map_or(f32::MAX, |h| h.point.distance(target));
    (power, dist)
}

/// Put the landing marker on `target`: start from the previous angle (the aim persists), then try
/// a few others; take the first angle whose marker gets close, else the closest found.
fn aim_with_marker(
    sim: &SiegeSim,
    ammo: AmmoKind,
    target: Vec2,
    mem: &BotMemory,
    min_angle: f32,
    rng: &mut Rng,
) -> (f32, f32) {
    let mut angles: Vec<f32> = Vec::new();
    if let Some(prev) = mem.last {
        let a = prev.angle_rad.to_degrees();
        if a >= min_angle {
            angles.push(a);
        }
    }
    let mut pool: Vec<f32> = [26.0, 33.0, 40.0, 47.0, 54.0, 61.0, 68.0]
        .into_iter()
        .filter(|&a| a >= min_angle)
        .collect();
    while !pool.is_empty() && angles.len() < 5 {
        let i = (rng.next_u64() % pool.len() as u64) as usize;
        angles.push(pool.swap_remove(i));
    }
    let good_enough = 0.4 + 0.6 * sim.fort.def().landing_spread;
    let mut best = (angles[0], 0.5, f32::MAX);
    for a in angles {
        let (p, d) = marker_power_for(sim, ammo, a, target);
        if d < best.2 {
            best = (a, p, d);
        }
        if d <= good_enough {
            break;
        }
    }
    (best.0, best.1)
}

/// One shot of the honest bot (see the module docs for exactly what it may know).
fn honest_shot(sim: &SiegeSim, mem: &BotMemory, rng: &mut Rng) -> BotShot {
    let def = sim.fort.def();
    let gimmicks = sim.gimmick_targets();
    let gimmick_ammo_ok = def.gimmick_ammo.is_none_or(|a| sim.ammo_count(a) > 0);
    let use_gimmick =
        !gimmicks.is_empty() && gimmick_ammo_ok && rng.next_f32() < BOT_GIMMICK_CHANCE;

    let (target, ammo, tap, min_angle) = if use_gimmick {
        let g = pick(&gimmicks, rng);
        let ammo = def.gimmick_ammo.unwrap_or_else(|| random_ammo(sim, rng));
        if def.gimmick_tap && matches!(ammo.spec().ability, Ability::Dive { .. }) {
            // Lob it at the lid and tap when the dive marker is over it.
            let tap = TapRule::DiveOver {
                x0: g.pos.x - g.half_extents.x,
                x1: g.pos.x + g.half_extents.x,
                delay: rng.range_f32(0.0, 0.1),
            };
            (g.pos + Vec2::new(0.0, g.half_extents.y), ammo, tap, 45.0)
        } else {
            (g.pos, ammo, TapRule::Never, 0.0)
        }
    } else {
        let living: Vec<Vec2> = sim
            .elves
            .iter()
            .filter(|e| !e.knocked)
            .map(|e| e.pos)
            .collect();
        let ammo = random_ammo(sim, rng);
        // Splitters get tapped about half the time, somewhere in the back half of the flight.
        let tap = if ammo == AmmoKind::Splitter && rng.next_f32() < 0.5 {
            TapRule::AtFraction(rng.range_f32(0.55, 0.9))
        } else {
            TapRule::Never
        };
        (pick(&living, rng), ammo, tap, 0.0)
    };

    // Same spot as last time? Then lean against most of the last miss.
    let mut aim_point = target;
    let mut keep_angle = false;
    if let (Some(t0), Some(hit)) = (mem.last_target, mem.last_impact) {
        let miss = hit.x - t0.x;
        // Only a clean miss is corrected this way: the shot fell short onto open ground, or
        // sailed long. (If it struck cover in front of the target a new angle is needed, and
        // the bot just aims afresh.)
        let clean = (miss < -0.5 && hit.y < 0.45) || miss > 0.5;
        if t0.distance(target) < 1.2 && clean && miss.abs() < 4.0 {
            aim_point.x -= miss * 0.8;
            keep_angle = true;
        }
    }
    let (angle, power) = match mem.last {
        Some(prev) if keep_angle => {
            let a = prev.angle_rad.to_degrees();
            (a, marker_power_for(sim, ammo, a, aim_point).0)
        }
        _ => aim_with_marker(sim, ammo, aim_point, mem, min_angle, rng),
    };
    // A small nudge from where the aim already was is steadier than a fresh drag.
    let steadiness = mem.last.map_or(1.0, |prev| {
        let da = (prev.angle_rad.to_degrees() - angle).abs() / 12.0;
        let dp = (prev.power - power).abs() / 0.2;
        da.max(dp).clamp(0.3, 1.0)
    });
    let angle = angle + rng.range_f32(-1.0, 1.0) * BOT_ANGLE_NOISE_DEG * steadiness;
    let power = (power + rng.range_f32(-1.0, 1.0) * BOT_POWER_NOISE * steadiness).clamp(0.0, 1.0);
    BotShot {
        cmd: LaunchCommand {
            angle_rad: angle.clamp(5.0, 85.0).to_radians(),
            power,
            ammo,
        },
        tap,
        gimmick: use_gimmick,
        target,
    }
}

fn fire_bot_shot(sim: &mut SiegeSim, shot: BotShot) -> ShotOutcome {
    let flight = sim.predict_flight(shot.cmd).flight_time;
    let mut over_since: Option<f32> = None;
    play_shot_with(sim, shot.cmd, |s, t| match shot.tap {
        TapRule::Never => false,
        TapRule::AtFraction(f) => t >= flight * f,
        TapRule::DiveOver { x0, x1, delay } => {
            if over_since.is_none()
                && s.predict_dive_landing()
                    .is_some_and(|d| d.hits_fort && d.point.x >= x0 && d.point.x <= x1)
            {
                over_since = Some(t);
            }
            over_since.is_some_and(|t0| t >= t0 + delay)
        }
    })
    .expect("the bot only fires ammo it has")
}

#[derive(Clone, Copy, Debug, Default)]
struct BotStats {
    games: u32,
    wins: u32,
    shots: u32,
    shots_in_wins: u32,
    stars: u32,
    gimmick_shots: u32,
    gimmick_kos: u32,
    plain_shots: u32,
    plain_kos: u32,
}

impl BotStats {
    fn win_rate(&self) -> f32 {
        self.wins as f32 / self.games.max(1) as f32
    }

    fn merge(&mut self, o: &BotStats) {
        self.games += o.games;
        self.wins += o.wins;
        self.shots += o.shots;
        self.shots_in_wins += o.shots_in_wins;
        self.stars += o.stars;
        self.gimmick_shots += o.gimmick_shots;
        self.gimmick_kos += o.gimmick_kos;
        self.plain_shots += o.plain_shots;
        self.plain_kos += o.plain_kos;
    }
}

/// `games` honest-bot attempts at `fort` (its real loadout, wind and par) for one sim seed.
fn play_honest(fort: FortId, seed: u64, games: u32) -> BotStats {
    let mut st = BotStats::default();
    for g in 0..games {
        let mut sim = fresh_seeded(fort, seed);
        let mut rng = Rng::new(seed ^ 0xB07 ^ ((g as u64 + 1) * 0x9E37_79B9));
        let mut mem = BotMemory::default();
        let mut shots = 0;
        while sim.phase == SiegePhase::Aiming {
            let shot = honest_shot(&sim, &mem, &mut rng);
            let out = fire_bot_shot(&mut sim, shot);
            mem = BotMemory {
                last: Some(shot.cmd),
                last_target: Some(shot.target),
                last_impact: sim.first_impact_pos,
            };
            shots += 1;
            if shot.gimmick {
                st.gimmick_shots += 1;
                st.gimmick_kos += out.kos;
            } else {
                st.plain_shots += 1;
                st.plain_kos += out.kos;
            }
        }
        st.games += 1;
        st.shots += shots;
        if sim.phase == SiegePhase::Victory {
            st.wins += 1;
            st.shots_in_wins += shots;
            st.stars += sim.result.map_or(0, |r| r.stars as u32);
        }
    }
    st
}

fn honest_table(games_per_seed: u32, seeds: &[u64]) -> Vec<BotStats> {
    per_fort(|def| {
        let mut total = BotStats::default();
        for &seed in seeds {
            total.merge(&play_honest(def.id, seed, games_per_seed));
        }
        total
    })
}

fn print_honest_table(rows: &[BotStats]) {
    println!("honest bot (marker aim, +-3 deg / +-6 % power, 50 % gimmick):");
    println!(
        "  {:20} {:>7} {:>6} {:>7} {:>11} {:>10} {:>14} {:>12}",
        "fort",
        "loadout",
        "games",
        "win %",
        "target %",
        "shots/win",
        "KO/gimmick shot",
        "KO/plain shot"
    );
    for (def, st) in FORTS.iter().zip(rows) {
        println!(
            "  {:20} {:>7} {:>6} {:>7.1} {:>11.0} {:>10.2} {:>14.2} {:>12.2}",
            def.name,
            def.loadout.counts.map(|c| c.to_string()).join(""),
            st.games,
            st.win_rate() * 100.0,
            targets::HONEST_WIN[def.id.index()] * 100.0,
            st.shots_in_wins as f32 / st.wins.max(1) as f32,
            st.gimmick_kos as f32 / st.gimmick_shots.max(1) as f32,
            st.plain_kos as f32 / st.plain_shots.max(1) as f32,
        );
    }
}

fn assert_honest_table(rows: &[BotStats], tol: f32) {
    for (def, st) in FORTS.iter().zip(rows) {
        let i = def.id.index();
        let want = targets::HONEST_WIN[i];
        let got = st.win_rate();
        // Fort 1's target is a floor (">= 85 %"); the others are bands.
        let too_low = got < want - tol;
        let too_high = i > 0 && got > want + tol;
        assert!(
            !too_low && !too_high,
            "{}: honest bot wins {:.0}% of {} games, target {:.0}% (+-{:.0})",
            def.name,
            got * 100.0,
            st.games,
            want * 100.0,
            tol * 100.0
        );
        if i > 0 {
            let prev = rows[i - 1].win_rate();
            assert!(
                got <= prev + tol,
                "{} ({:.0}%) is clearly easier than the fort before it ({:.0}%)",
                def.name,
                got * 100.0,
                prev * 100.0
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// One-shot clears
// ---------------------------------------------------------------------------------------------

fn grid(angle_step: f32, power_step: f32) -> Vec<(f32, f32)> {
    let mut aims = Vec::new();
    let mut a = 10.0_f32;
    while a <= 75.0 + 1e-3 {
        let mut p = 0.04_f32;
        while p <= 1.0 + 1e-3 {
            aims.push((a, p.min(1.0)));
            p += power_step;
        }
        a += angle_step;
    }
    aims
}

#[derive(Clone, Copy, Debug, Default)]
struct SweepRow {
    shots: u32,
    on_target: u32,
    full_clears: u32,
    best_kos: u32,
    total_kos: u32,
}

/// Every first shot on `aims` x `taps` with each ammo kind the fort actually issues.
fn sweep_first_shots(
    def: &FortDef,
    seeds: &[u64],
    aims: &[(f32, f32)],
    taps: &[Option<f32>],
) -> Vec<(AmmoKind, SweepRow)> {
    AmmoKind::ALL
        .into_iter()
        .filter(|&k| def.loadout.count(k) > 0)
        .map(|ammo| {
            let mut row = SweepRow::default();
            for &seed in seeds {
                let base = fresh_seeded(def.id, seed);
                for &(angle_deg, power) in aims {
                    for &tap_at in taps {
                        let mut sim = base.clone();
                        let out = play_shot(
                            &mut sim,
                            Plan {
                                angle_deg,
                                power,
                                ammo,
                                tap_at,
                            },
                        )
                        .unwrap();
                        row.shots += 1;
                        row.on_target += out.on_target as u32;
                        row.full_clears += out.cleared as u32;
                        row.best_kos = row.best_kos.max(out.kos);
                        row.total_kos += out.kos;
                    }
                }
            }
            (ammo, row)
        })
        .collect()
}

fn assert_no_one_shot_clears(def: &FortDef, rows: &[(AmmoKind, SweepRow)]) {
    for (ammo, row) in rows {
        let share = row.full_clears as f32 / row.shots as f32;
        let limit = if def.id == FortId::GingerbreadGate {
            targets::FORT1_ONE_SHOT_MAX
        } else {
            0.0
        };
        assert!(
            share <= limit,
            "{}: {}/{} single {ammo:?} shots clear the whole fort ({:.2}%)",
            def.name,
            row.full_clears,
            row.shots,
            share * 100.0
        );
        assert!(
            row.best_kos >= 1,
            "{}: {ammo:?} cannot hurt the fort",
            def.name
        );
    }
}

#[test]
fn fast_guard_single_shots_never_clear_a_fort() {
    // Every ammo kind each fort really issues (no made-up loadouts), with and without its tap.
    let aims = grid(5.0, 0.08);
    let taps = [None, Some(0.8)];
    let rows = per_fort(|def| sweep_first_shots(def, &SEEDS[..1], &aims, &taps));
    for (def, rows) in FORTS.iter().zip(&rows) {
        assert_no_one_shot_clears(def, rows);
    }
}

// ---------------------------------------------------------------------------------------------
// Recorded three-star plans (each uses its fort's gimmick)
// ---------------------------------------------------------------------------------------------

const fn plan(angle_deg: f32, power: f32, ammo: AmmoKind, tap_at: Option<f32>) -> Plan {
    Plan {
        angle_deg,
        power,
        ammo,
        tap_at,
    }
}

use AmmoKind::{Icicle, Snowball, Splitter};

/// Recorded three-star solutions, one per fort in campaign order, found by
/// `find_three_star_plans` (which prints them in this form). Each opens with the fort's intended
/// gimmick ([`gimmick_sprung`] checks that it really happened), clears within par and meets the
/// fort's challenge, which proves every star is attainable the intended way.
const THREE_STAR_CLEARS: [&[Plan]; FortId::COUNT] = [
    // Gingerbread Gate
    &[plan(22.5, 0.25, Snowball, Some(0.7))],
    // Frosting Spire
    &[
        plan(17.5, 0.9999995, Splitter, Some(0.6)),
        plan(10.0, 0.46, Snowball, Some(0.7)),
    ],
    // Marshmallow Bastion
    &[
        plan(55.0, 0.34, Icicle, Some(0.9)),
        plan(25.0, 0.82, Snowball, Some(0.7)),
    ],
    // Candy Citadel
    &[
        plan(30.0, 0.75999975, Splitter, Some(0.5)),
        plan(35.0, 0.82, Snowball, Some(0.7)),
    ],
    // Glacial Fortress
    &[
        plan(57.5, 0.5799999, Splitter, Some(0.5)),
        plan(10.0, 1.0, Snowball, Some(0.7)),
    ],
    // Krampus Keep
    &[
        plan(35.0, 0.9399996, Icicle, Some(0.7)),
        plan(20.0, 0.76, Snowball, Some(0.7)),
        plan(35.0, 0.82, Snowball, Some(0.7)),
    ],
];

/// Whether shot `out` (just played on `sim`, which was `before`) sprang the fort's gimmick the
/// intended way.
fn gimmick_sprung(before: &SiegeSim, sim: &SiegeSim, plan: Plan, out: &ShotOutcome) -> bool {
    let marked_gone = |pred: &dyn Fn(&BlockBody, &BlockBody) -> bool| {
        before
            .blocks
            .iter()
            .zip(&sim.blocks)
            .any(|(b0, b1)| b0.gimmick && !b0.destroyed && pred(b0, b1))
    };
    match sim.fort {
        // Set off the kegs under the arch: both go.
        FortId::GingerbreadGate => out.kegs >= 2,
        // Hit the spire high: its top drum comes down and the fall takes out two or more.
        FortId::FrostingTower => {
            marked_gone(&|b0, b1| b1.destroyed || b1.pos.distance(b0.pos) > 1.5) && out.kos >= 2
        }
        // An Icicle opens the plug and reaches the cave.
        FortId::MarshmallowBastion => {
            plan.ammo == AmmoKind::Icicle && marked_gone(&|_, b1| b1.destroyed) && out.kos >= 1
        }
        // A weight comes down on its captain.
        FortId::CandyCitadel => {
            marked_gone(&|b0, b1| b0.pinned && !b1.pinned && b1.pos.y < b0.pos.y - 1.0)
                && out.kos >= 1
        }
        // The chock goes, the keg sleds and chains with the yard keg.
        FortId::GlacialFortress => marked_gone(&|_, b1| b1.destroyed) && out.kegs >= 2,
        // A dived Icicle breaches a bunker lid.
        FortId::KrampusKeep => {
            plan.ammo == AmmoKind::Icicle && out.ability_used && marked_gone(&|_, b1| b1.destroyed)
        }
    }
}

#[test]
fn fast_guard_recorded_solutions_earn_three_stars_using_each_forts_gimmick() {
    for (def, plans) in FORTS.iter().zip(THREE_STAR_CLEARS) {
        assert!(!plans.is_empty(), "{}: no recorded solution", def.name);
        assert!(plans.len() <= def.par_shots as usize);
        let mut sim = fresh(def.id);
        let mut sprung = false;
        for p in plans {
            assert_eq!(
                sim.phase,
                SiegePhase::Aiming,
                "{}: plan has spare shots",
                def.name
            );
            let before = sim.clone();
            let out = play_shot(&mut sim, *p).expect("plan uses ammo the fort does not issue");
            sprung |= gimmick_sprung(&before, &sim, *p, &out);
        }
        assert_eq!(
            sim.phase,
            SiegePhase::Victory,
            "{}: recorded solution no longer clears the fort ({} elves left) — re-run \
             find_three_star_plans",
            def.name,
            sim.remaining_elves()
        );
        assert!(
            sprung,
            "{}: the recorded plan never springs the fort's gimmick",
            def.name
        );
        let result = sim.result.unwrap();
        assert!(
            result.victory && result.within_par,
            "{}: {result:?}",
            def.name
        );
        assert!(
            result.challenge.is_some() && result.challenge_met,
            "{}: challenge {:?} not met by the recorded solution",
            def.name,
            result.challenge
        );
        assert_eq!(result.stars, 3, "{}", def.name);
        // No fort falls to a single shot, and par leaves at most two spare shots over the
        // recorded line while the loadout leaves room to miss.
        assert!(
            plans.len() >= 2 || def.id == FortId::GingerbreadGate,
            "{}",
            def.name
        );
        assert!(def.par_shots as usize <= plans.len() + 2, "{}", def.name);
        assert!(def.loadout.total() > def.par_shots as u32, "{}", def.name);
    }
}

/// Greedy search for a plan that opens with the gimmick and then clears as fast as it can.
fn search_plan(def: &FortDef) -> Option<Vec<Plan>> {
    let aims = grid(2.5, 0.03);
    let taps = [None, Some(0.5), Some(0.6), Some(0.7), Some(0.8), Some(0.9)];
    let base = fresh(def.id);
    let kinds: Vec<AmmoKind> = AmmoKind::ALL
        .into_iter()
        .filter(|&k| def.loadout.count(k) > 0)
        .collect();
    // Openers: every shot that springs the gimmick, best KO count first.
    let mut openers: Vec<(u32, Plan, SiegeSim)> = Vec::new();
    for &ammo in &kinds {
        for &(angle_deg, power) in &aims {
            for &tap_at in &taps {
                let p = Plan {
                    angle_deg,
                    power,
                    ammo,
                    tap_at,
                };
                let mut sim = base.clone();
                let Some(out) = play_shot(&mut sim, p) else {
                    continue;
                };
                if gimmick_sprung(&base, &sim, p, &out) {
                    openers.push((out.kos, p, sim));
                }
            }
        }
    }
    openers.sort_by_key(|o| std::cmp::Reverse(o.0));
    println!(
        "{}: {} gimmick openers (best {} KOs)",
        def.name,
        openers.len(),
        openers.first().map_or(0, |o| o.0)
    );
    let coarse = grid(5.0, 0.06);
    let coarse_taps = [None, Some(0.7)];
    for (_, opener, after) in openers.into_iter().take(6) {
        let mut plans = vec![opener];
        let mut sim = after;
        while sim.phase == SiegePhase::Aiming && plans.len() < def.par_shots as usize {
            let mut best: Option<(u32, Plan, SiegeSim)> = None;
            for &ammo in &kinds {
                if sim.ammo_count(ammo) == 0 {
                    continue;
                }
                for &(angle_deg, power) in &coarse {
                    for &tap_at in &coarse_taps {
                        let p = Plan {
                            angle_deg,
                            power,
                            ammo,
                            tap_at,
                        };
                        let mut s = sim.clone();
                        let Some(out) = play_shot(&mut s, p) else {
                            continue;
                        };
                        // Prefer finishing; then KOs; never spend a bomb on a NoBombs fort.
                        if def.challenge == Some(Challenge::NoBombs)
                            && ammo == AmmoKind::OrnamentBomb
                        {
                            continue;
                        }
                        let score = out.kos * 10 + out.cleared as u32 * 1000;
                        if best.as_ref().is_none_or(|b| score > b.0) {
                            best = Some((score, p, s));
                        }
                    }
                }
            }
            let Some((score, p, s)) = best else { break };
            if score == 0 {
                break;
            }
            plans.push(p);
            sim = s;
        }
        if sim.phase == SiegePhase::Victory && sim.result.is_some_and(|r| r.stars == 3) {
            return Some(plans);
        }
    }
    None
}

/// Design tool: prints `THREE_STAR_CLEARS` entries. `SIEGE_FORT=i` limits it to one fort.
#[test]
#[ignore]
fn find_three_star_plans() {
    let only = env_usize("SIEGE_FORT");
    let found = per_fort(|def| {
        if only.is_some_and(|i| i != def.id.index()) {
            return None;
        }
        search_plan(def)
    });
    for (def, plans) in FORTS.iter().zip(found) {
        println!("    // {}", def.name);
        match plans {
            Some(plans) => {
                println!("    &[");
                for p in plans {
                    println!(
                        "        plan({:?}, {:?}, {:?}, {:?}),",
                        p.angle_deg, p.power, p.ammo, p.tap_at
                    );
                }
                println!("    ],");
            }
            None => println!("    // (no three-star gimmick plan found)"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gimmick achievability
// ---------------------------------------------------------------------------------------------

/// For each angle, the widest contiguous band of power (in % of the bar) over which `ammo` fired
/// at `angle` satisfies `ok`; returns `(angle, band width)` pairs.
fn power_bands(
    base: &SiegeSim,
    ammo: AmmoKind,
    tap_at: Option<f32>,
    angles: &[f32],
    ok: &dyn Fn(&SiegeSim, &SiegeSim, Plan, &ShotOutcome) -> bool,
) -> Vec<(f32, u32)> {
    angles
        .iter()
        .map(|&angle_deg| {
            let (mut best, mut run) = (0u32, 0u32);
            for pct in 0..=100 {
                let p = Plan {
                    angle_deg,
                    power: pct as f32 / 100.0,
                    ammo,
                    tap_at,
                };
                let mut sim = base.clone();
                sim.ammo_left = Loadout::new(1, 1, 1, 1);
                let out = play_shot(&mut sim, p).unwrap();
                if ok(base, &sim, p, &out) {
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
            }
            (angle_deg, best)
        })
        .collect()
}

/// Fort 5: over a spread of launch angles there is a band of power several percent wide that
/// breaks the chock, sleds the keg and chains it with the yard keg.
fn sled_bands(ammo: AmmoKind) -> Vec<(f32, u32)> {
    let base = fresh(FortId::GlacialFortress);
    power_bands(
        &base,
        ammo,
        None,
        &[30.0, 37.5, 45.0, 52.5, 60.0],
        &gimmick_sprung,
    )
}

/// Fort 6: for lobs that pass over the bunker, the length (s) of the window of tap times in which
/// a dive breaches a lid.
fn dive_windows() -> Vec<(f32, f32, f32)> {
    let base = fresh(FortId::KrampusKeep);
    [(45.0, 0.80), (50.0, 0.85), (55.0, 0.90), (60.0, 1.0)]
        .into_iter()
        .map(|(angle_deg, power): (f32, f32)| {
            let cmd = LaunchCommand {
                angle_rad: angle_deg.to_radians(),
                power,
                ammo: AmmoKind::Icicle,
            };
            let flight = base.predict_flight(cmd).flight_time;
            let step = 0.025;
            let (mut best, mut run) = (0.0_f32, 0.0_f32);
            let mut tap_time = 0.3;
            while tap_time < flight {
                let mut sim = base.clone();
                let out = play_shot_with(&mut sim, cmd, |_, t| t >= tap_time).unwrap();
                let p = Plan {
                    angle_deg,
                    power,
                    ammo: AmmoKind::Icicle,
                    tap_at: Some(tap_time / flight),
                };
                if gimmick_sprung(&base, &sim, p, &out) {
                    run += step;
                    best = best.max(run);
                } else {
                    run = 0.0;
                }
                tap_time += step;
            }
            (angle_deg, power, best)
        })
        .collect()
}

#[test]
fn fast_guard_glacial_sled_works_over_a_wide_band_of_aims() {
    // Playtest #8: the chock gimmick was never achieved in six targeted shots.
    for (ammo, min_band) in [(AmmoKind::Splitter, 6), (AmmoKind::Snowball, 4)] {
        let bands = sled_bands(ammo);
        for (angle, band) in &bands {
            assert!(
                *band >= min_band,
                "{ammo:?} at {angle} deg: the sled only works over {band}% of the power bar \
                 (all bands: {bands:?})"
            );
        }
    }
}

#[test]
fn fast_guard_krampus_dive_breaches_the_bunker_over_a_band_of_tap_timings() {
    // Playtest #8: three dives, three failures. Any lob over the bunker now has a tap window of
    // at least a third of a second in which the (vertical) dive comes down through a lid.
    let windows = dive_windows();
    for (angle, power, window) in &windows {
        assert!(
            *window >= 0.3,
            "{angle} deg / {:.0}%: dive window only {window:.2}s (all: {windows:?})",
            power * 100.0
        );
    }
    // The dive really is (near) vertical.
    let Ability::Dive { angle_rad, .. } = AmmoKind::Icicle.spec().ability else {
        panic!("the Icicle dives");
    };
    assert!(angle_rad.to_degrees() > 85.0);
}

#[test]
fn fast_guard_other_gimmicks_work_when_hit() {
    // Fort 1: hitting either keg chains both and brings the gate down on the guard.
    // Fort 2: a hit high on the spire topples it onto the garrison.
    // Fort 3: an Icicle opens the plug and reaches the cave garrison.
    // Fort 4: hitting a weight (or its rope) drops it on its captain.
    for (fort, ammo, min_openers) in [
        (FortId::GingerbreadGate, AmmoKind::Snowball, 12),
        (FortId::FrostingTower, AmmoKind::Snowball, 6),
        (FortId::MarshmallowBastion, AmmoKind::Icicle, 12),
        (FortId::CandyCitadel, AmmoKind::Snowball, 12),
    ] {
        let base = fresh(fort);
        assert!(base.ammo_count(ammo) > 0, "{fort:?} issues {ammo:?}");
        assert!(
            !base.gimmick_targets().is_empty(),
            "{fort:?} highlights its gimmick"
        );
        let mut openers = 0;
        for (angle_deg, power) in grid(5.0, 0.03) {
            let p = Plan {
                angle_deg,
                power,
                ammo,
                tap_at: None,
            };
            let mut sim = base.clone();
            let out = play_shot(&mut sim, p).unwrap();
            openers += gimmick_sprung(&base, &sim, p, &out) as u32;
        }
        assert!(
            openers >= min_openers,
            "{fort:?}: only {openers} plain {ammo:?} aims on a 5 deg x 3 % grid spring the gimmick"
        );
    }
}

#[test]
fn fast_guard_untapped_splitter_and_boost_earn_their_keep() {
    // Playtest: "Unsplit Splitter is a weak snowball", "Boost never needed".
    // (a) An untapped Splitter bursts on impact; on the forts that issue Splitters it now does
    //     at least as much as a plain snowball per on-target shot.
    let aims = grid(5.0, 0.06);
    for def in FORTS
        .iter()
        .filter(|d| d.loadout.count(AmmoKind::Splitter) > 0)
    {
        let base = fresh(def.id);
        let mean = |ammo: AmmoKind| {
            let (mut kos, mut n) = (0u32, 0u32);
            for &(angle_deg, power) in &aims {
                let mut sim = base.clone();
                sim.ammo_left = Loadout::new(1, 1, 0, 0);
                let out = play_shot(
                    &mut sim,
                    Plan {
                        angle_deg,
                        power,
                        ammo,
                        tap_at: None,
                    },
                )
                .unwrap();
                if out.on_target {
                    kos += out.kos;
                    n += 1;
                }
            }
            kos as f32 / n.max(1) as f32
        };
        let (split, snow) = (mean(AmmoKind::Splitter), mean(AmmoKind::Snowball));
        assert!(
            split >= snow * 0.9,
            "{}: untapped Splitter {split:.2} KOs/on-target shot vs Snowball {snow:.2}",
            def.name
        );
    }
    // (b) Boost: the captain under fort 5's slide cannot be reached by an unboosted snowball's
    //     first contact from most of the aim space, but a boosted dart gets under the slide.
    let base = fresh(FortId::GlacialFortress);
    let cap = base
        .elves
        .iter()
        .position(|e| e.kind == ElfKind::ArmoredCaptain)
        .unwrap();
    let hits = |tap_at: Option<f32>| {
        let mut n = 0;
        for (angle_deg, power) in grid(2.5, 0.03) {
            let mut sim = base.clone();
            let p = Plan {
                angle_deg,
                power,
                ammo: AmmoKind::Snowball,
                tap_at,
            };
            play_shot(&mut sim, p).unwrap();
            let c = &sim.elves[cap];
            n += (c.knocked || !c.helmet_intact) as u32;
        }
        n
    };
    let (plain, boosted) = (hits(None), hits(Some(0.6)).max(hits(Some(0.75))));
    assert!(
        boosted >= plain + 20,
        "boosted shots reach the captain under the slide {boosted} times vs {plain} unboosted"
    );
}

// ---------------------------------------------------------------------------------------------
// Honest-bot guards and the big sweep
// ---------------------------------------------------------------------------------------------

#[test]
fn fast_guard_honest_bot_win_rates_small_sample() {
    let rows = honest_table(env_usize("SIEGE_GAMES").unwrap_or(36) as u32, &SEEDS[..1]);
    print_honest_table(&rows);
    assert_honest_table(&rows, targets::SMALL_SAMPLE_TOL);
}

/// The full evidence run (about a minute): prints every table and asserts the design targets.
#[test]
#[ignore]
fn full_balance_sweep() {
    let games = env_usize("SIEGE_GAMES").unwrap_or(250) as u32;
    let rows = honest_table(games, &SEEDS);
    print_honest_table(&rows);

    println!(
        "\none-shot clears (every first shot on a 2.5 deg x 4 % grid, taps none/0.6/0.8, all seeds):"
    );
    let aims = grid(2.5, 0.04);
    let taps = [None, Some(0.6), Some(0.8)];
    let sweeps = per_fort(|def| sweep_first_shots(def, &SEEDS, &aims, &taps));
    for (def, rows) in FORTS.iter().zip(&sweeps) {
        for (ammo, row) in rows {
            println!(
                "  {:20} {:12} shots {:5}  on target {:4.0}%  full clears {:3} ({:.2}%)  best {} KOs  mean {:.2} KOs/on-target shot",
                def.name,
                format!("{ammo:?}"),
                row.shots,
                100.0 * row.on_target as f32 / row.shots as f32,
                row.full_clears,
                100.0 * row.full_clears as f32 / row.shots as f32,
                row.best_kos,
                row.total_kos as f32 / row.on_target.max(1) as f32,
            );
        }
    }

    println!("\ngimmick achievability:");
    for ammo in [AmmoKind::Splitter, AmmoKind::Snowball] {
        println!(
            "  fort 5 sled, {ammo:?}: widest power band per angle (deg, % of bar): {:?}",
            sled_bands(ammo)
        );
    }
    println!(
        "  fort 6 dive: breach window per lob (deg, power, seconds): {:?}",
        dive_windows()
    );

    assert_honest_table(&rows, targets::BIG_SAMPLE_TOL);
    for (def, rows) in FORTS.iter().zip(&sweeps) {
        assert_no_one_shot_clears(def, rows);
    }
}

// ---------------------------------------------------------------------------------------------
// Debug aids
// ---------------------------------------------------------------------------------------------

/// ASCII side view of the forts (`SIEGE_FORT=i` for one).
#[test]
#[ignore]
fn fort_ascii() {
    let only = env_usize("SIEGE_FORT");
    for def in FORTS
        .iter()
        .filter(|d| only.is_none_or(|i| d.id.index() == i))
    {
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

/// Watch the honest bot play (`SIEGE_FORT=i`, `SIEGE_GAMES=n`).
#[test]
#[ignore]
fn honest_trace() {
    let fort = FortId::from_index(env_usize("SIEGE_FORT").unwrap_or(0)).unwrap();
    for g in 0..env_usize("SIEGE_GAMES").unwrap_or(3) as u64 {
        let mut sim = fresh(fort);
        let mut rng = Rng::new(0xABC ^ g);
        let mut mem = BotMemory::default();
        println!("=== game {g}");
        while sim.phase == SiegePhase::Aiming {
            let shot = honest_shot(&sim, &mem, &mut rng);
            let before: Vec<bool> = sim.elves.iter().map(|e| e.knocked).collect();
            let out = fire_bot_shot(&mut sim, shot);
            mem = BotMemory {
                last: Some(shot.cmd),
                last_target: Some(shot.target),
                last_impact: sim.first_impact_pos,
            };
            let kos: Vec<String> = sim
                .elves
                .iter()
                .filter(|e| e.knocked && !before[e.id])
                .map(|e| format!("{}({:?})", e.name, e.ko_cause.unwrap()))
                .collect();
            println!(
                "  {:?} {:.0}deg p{:.2} {} tap {:?} -> first impact {:.1?} kegs {} KOs {:?}",
                shot.cmd.ammo,
                shot.cmd.angle_rad.to_degrees(),
                shot.cmd.power,
                if shot.gimmick { "GIMMICK" } else { "elf" },
                shot.tap,
                sim.first_impact_pos.map(|p| (p.x, p.y)),
                out.kegs,
                kos
            );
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
