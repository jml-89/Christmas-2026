//! Whole-fort random-shot fuzzing: pacing (settle latency) and physical/rule invariants.
//!
//! * `fuzz_*` tests always run on a small sample.
//! * `full_fuzz_sweep` is `#[ignore]`d: `cargo test -p snowball-siege full_fuzz_sweep -- --ignored --nocapture`
//!   (set `FUZZ_GAMES=n` to change the number of games per fort).

use super::*;
use crate::forts::FORTS;

/// One random shot: aim, ammo and (maybe) a tap at a fraction of the predicted free flight.
#[derive(Clone, Copy, Debug)]
pub(super) struct FuzzShot {
    pub cmd: LaunchCommand,
    pub tap_at: Option<f32>,
}

/// A random shot with whatever ammo is left; mostly (not always) aimed where it can matter.
pub(super) fn random_shot(sim: &SiegeSim, rng: &mut Rng) -> FuzzShot {
    let kinds: Vec<AmmoKind> = AmmoKind::ALL
        .into_iter()
        .filter(|&k| sim.ammo_count(k) > 0)
        .collect();
    let ammo = kinds[(rng.next_u64() % kinds.len() as u64) as usize];
    let mut cmd = LaunchCommand {
        angle_rad: 0.6,
        power: 0.5,
        ammo,
    };
    for _ in 0..6 {
        cmd.angle_rad = rng.range_f32(12.0, 78.0).to_radians();
        cmd.power = rng.range_f32(0.0, 1.0);
        let pred = sim.predict_flight(cmd);
        let near = pred
            .impact
            .is_some_and(|p| p.x > sim.fort_min_x - 2.0 && p.x < sim.fort_max_x + 2.0);
        if pred.hits_fort || near {
            break;
        }
    }
    let tap_at = (rng.next_f32() < 0.5).then(|| rng.range_f32(0.25, 1.0));
    FuzzShot { cmd, tap_at }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ShotTrace {
    /// Seconds from launch to resolution.
    pub duration: f32,
    /// Seconds from the last meaningful event (impact, break, blast, hurt, KO, the projectile
    /// leaving play) to resolution: the "dead tail" the player sits through.
    pub tail: f32,
    #[allow(dead_code)]
    pub kos: u32,
}

fn is_meaningful(ev: &SiegeEvent) -> bool {
    matches!(
        ev,
        SiegeEvent::BlockImpact { .. }
            | SiegeEvent::BlockBroken { .. }
            | SiegeEvent::KegPrimed { .. }
            | SiegeEvent::Explosion { .. }
            | SiegeEvent::HelmetPopped { .. }
            | SiegeEvent::ElfHurt { .. }
            | SiegeEvent::ElfKnocked { .. }
            | SiegeEvent::AbilityTriggered { .. }
    )
}

/// Fire `shot` and step until it resolves, recording the dead tail. Panics if it never resolves.
pub(super) fn play_traced(sim: &mut SiegeSim, shot: FuzzShot) -> ShotTrace {
    let alive = sim.remaining_elves();
    let tap_time = shot
        .tap_at
        .map(|f| sim.predict_flight(shot.cmd).flight_time * f);
    assert!(sim.fire(shot.cmd), "fuzz shot refused: {shot:?}");
    sim.drain_events();
    let mut t = 0.0_f32;
    let mut last_event = 0.0_f32;
    let mut had_impact = false;
    let mut had_live = true;
    for _ in 0..(45.0 / STEP_DT) as usize {
        sim.step(STEP_DT);
        t += STEP_DT;
        if sim.ability_ready() && tap_time.is_some_and(|tt| t >= tt) {
            sim.trigger_ability();
        }
        let mut resolved = false;
        for ev in sim.drain_events() {
            if is_meaningful(&ev) {
                last_event = t;
            }
            if matches!(
                ev,
                SiegeEvent::ShotResolved { .. } | SiegeEvent::Victory { .. }
            ) {
                resolved = true;
            }
        }
        if !had_impact && sim.first_impact_pos.is_some() {
            had_impact = true;
            last_event = t;
        }
        let over = resolved || !matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling);
        let live = sim.projectiles.iter().any(|p| p.active);
        if had_live && !live && !over {
            last_event = t;
        }
        had_live = live;
        // A ball still sailing through the air at speed is the shot visibly in progress.
        if !over
            && sim.projectiles.iter().any(|p| {
                p.active && !p.resting && p.pos.y > p.radius + 0.25 && p.vel.length() > 3.0
            })
        {
            last_event = t;
        }
        if over {
            return ShotTrace {
                duration: t,
                tail: t - last_event,
                kos: (alive - sim.remaining_elves()) as u32,
            };
        }
    }
    panic!("shot {shot:?} never resolved on {:?}", sim.fort);
}

pub(super) fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[idx]
}

fn env_usize(name: &str) -> Option<usize> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

/// Tails (dead time before resolution) of `games` random games on `fort`.
fn latency_sample(fort: FortId, games: u64) -> Vec<f32> {
    let mut tails = Vec::new();
    for g in 0..games {
        let mut sim = SiegeSim::new(2026 + g);
        sim.load_fort(fort);
        let mut rng = Rng::new(0xF00D ^ (g * 7919 + fort.index() as u64));
        while sim.phase == SiegePhase::Aiming {
            let shot = random_shot(&sim, &mut rng);
            let tr = play_traced(&mut sim, shot);
            if sim.phase != SiegePhase::Victory {
                tails.push(tr.tail);
            }
        }
    }
    tails.sort_by(|a, b| a.partial_cmp(b).unwrap());
    tails
}

#[test]
#[ignore]
fn settle_latency_report() {
    let games = env_usize("FUZZ_GAMES").unwrap_or(40) as u64;
    for def in FORTS.iter() {
        let tails = latency_sample(def.id, games);
        println!(
            "{:20} shots {:4}  tail median {:.2}s  p90 {:.2}s  p95 {:.2}s  max {:.2}s",
            def.name,
            tails.len(),
            percentile(&tails, 0.5),
            percentile(&tails, 0.9),
            percentile(&tails, 0.95),
            percentile(&tails, 1.0)
        );
    }
}

/// Debug aid: for slow shots, what was holding the shot open, sampled halfway through the tail.
#[test]
#[ignore]
fn settle_blockers_report() {
    let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
    for def in FORTS.iter() {
        for g in 0..30u64 {
            let mut sim = SiegeSim::new(2026 + g);
            sim.load_fort(def.id);
            let mut rng = Rng::new(0xF00D ^ (g * 7919 + def.id.index() as u64));
            while sim.phase == SiegePhase::Aiming {
                let shot = random_shot(&sim, &mut rng);
                let mut probe = sim.clone();
                let tr = play_traced(&mut sim, shot);
                if sim.phase == SiegePhase::Victory || tr.tail < 1.3 {
                    continue;
                }
                // Replay up to the middle of the tail and look at what is not calm.
                let tap_time = shot
                    .tap_at
                    .map(|f| probe.predict_flight(shot.cmd).flight_time * f);
                probe.fire(shot.cmd);
                let stop = tr.duration - tr.tail * 0.5;
                let mut t = 0.0;
                while t < stop {
                    probe.step(STEP_DT);
                    t += STEP_DT;
                    if probe.ability_ready() && tap_time.is_some_and(|tt| t >= tt) {
                        probe.trigger_ability();
                    }
                }
                let mut why = Vec::new();
                if let Some(p) = probe.projectiles.iter().find(|p| p.active && !p.resting) {
                    why.push(format!(
                        "proj({:?} v{:.0} y{:.0} imp{})",
                        p.ammo,
                        p.vel.length().min(9.0),
                        p.pos.y.min(9.0),
                        p.impacted as u8
                    ));
                }
                if let Some(b) = probe.blocks.iter().find(|b| {
                    !b.destroyed && b.awake && b.vel.length() + b.ang_vel.abs() * 0.35 >= 0.30
                }) {
                    why.push(format!(
                        "blk({:?}{} v{:.1} w{:.1} y{:.0})",
                        b.material,
                        if b.is_shard { "-shard" } else { "" },
                        (b.vel.length() * 2.0).round() / 2.0,
                        (b.ang_vel.abs()).round(),
                        b.pos.y
                    ));
                }
                for e in probe.elves.iter().filter(|e| e.awake) {
                    let sp = e.vel.length() + e.ang_vel.abs() * 0.22;
                    if e.knocked && sp >= 0.6 {
                        why.push(format!("ko-elf v{:.0} g{}", sp.min(9.0), e.grounded as u8));
                    } else if !e.knocked
                        && !(sp < 0.32 && e.grounded && e.angle.abs() <= ELF_LYING_ANGLE)
                    {
                        why.push(format!(
                            "elf v{:.1} w{:.0} g{} lying{} up{} y{:.0}",
                            (e.vel.length() * 2.0).round() / 2.0,
                            e.ang_vel.abs().round(),
                            e.grounded as u8,
                            (e.angle.abs() > ELF_LYING_ANGLE) as u8,
                            e.getting_up as u8,
                            e.pos.y
                        ));
                    }
                }
                if why.is_empty() {
                    why.push(format!("calm(q{:.1})", probe.quiet_timer));
                }
                *counts.entry(why.join("+")).or_default() += 1;
            }
        }
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by_key(|c| std::cmp::Reverse(c.1));
    for (k, n) in v.iter().take(25) {
        println!("{n:5}  {k}");
    }
}

// ---------------------------------------------------------------------------------------------
// Invariants
// ---------------------------------------------------------------------------------------------

#[derive(Default, Debug)]
struct FuzzReport {
    shots: u32,
    games: u32,
    wins: u32,
    tails: Vec<f32>,
    /// Shots after which, had the world not been held, an elf would still have been knocked out
    /// within the next 6 s (the shot resolved a little too early).
    premature: u32,
    /// Shots after which something was still awake 6 s later.
    restless: u32,
    violations: Vec<String>,
}

fn state_fingerprint(sim: &SiegeSim) -> Vec<u32> {
    let mut v = vec![sim.score, sim.shots_fired, sim.phase as u32];
    for b in &sim.blocks {
        v.extend([
            b.pos.x.to_bits(),
            b.pos.y.to_bits(),
            b.angle.to_bits(),
            b.destroyed as u32,
        ]);
    }
    for e in &sim.elves {
        v.extend([
            e.pos.x.to_bits(),
            e.pos.y.to_bits(),
            e.angle.to_bits(),
            e.knocked as u32,
        ]);
    }
    v
}

fn block_supported(sim: &SiegeSim, idx: usize) -> bool {
    let b = &sim.blocks[idx];
    if b.is_frozen() || b.world_corners().iter().any(|c| c.y < 0.04) {
        return true;
    }
    let mut lowered = b.clone();
    lowered.pos.y -= 0.04;
    sim.blocks
        .iter()
        .enumerate()
        .any(|(j, o)| j != idx && !o.destroyed && sat_obb_obb_manifold(&lowered, o).is_some())
        || sim.elves.iter().any(|e| {
            // Lying on top of an elf counts as support too.
            let (foot, head) = e.capsule_endpoints();
            [foot, head, e.pos]
                .iter()
                .any(|&c| circle_vs_obb(c, e.radius + 0.05, &lowered).is_some())
        })
}

fn elf_supported(sim: &SiegeSim, e: &ElfTarget) -> bool {
    let (foot, head) = e.capsule_endpoints();
    let reach = e.radius + 0.04;
    foot.y < reach
        || head.y < reach
        || sim.blocks.iter().any(|b| {
            !b.destroyed
                && [foot, head, e.pos]
                    .iter()
                    .any(|&c| circle_vs_obb(c, reach, b).is_some_and(|(n, _, _)| n.y < -0.3))
        })
}

/// Physical and rule invariants that must hold whenever a shot has resolved.
fn check_resolved_state(sim: &SiegeSim, ctx: &str, out: &mut Vec<String>) {
    for e in &sim.elves {
        let (foot, head) = e.capsule_endpoints();
        let low = foot.y.min(head.y) - e.radius;
        if low < -0.03 {
            out.push(format!("{ctx}: {} is {:.2} m under the snow", e.name, -low));
        }
        if !e.pos.is_finite() || !e.vel.is_finite() {
            out.push(format!("{ctx}: {} has a non-finite state", e.name));
        }
    }
    for b in sim.blocks.iter().filter(|b| !b.destroyed) {
        if !b.pos.is_finite() || !b.vel.is_finite() || !b.angle.is_finite() {
            out.push(format!("{ctx}: block {} non-finite", b.id));
        }
        if !b.is_frozen() && b.world_corners().iter().any(|c| c.y < -0.06) {
            out.push(format!("{ctx}: block {} under the snow", b.id));
        }
    }
    let all_down = sim.remaining_elves() == 0;
    if (sim.phase == SiegePhase::Victory) != all_down {
        out.push(format!(
            "{ctx}: phase {:?} but all_down={all_down}",
            sim.phase
        ));
    }
    if sim.phase == SiegePhase::OutOfAmmo && !sim.ammo_left.is_empty() {
        out.push(format!("{ctx}: OutOfAmmo with ammo left"));
    }
}

/// Play one random game with every invariant checked; returns the final fingerprint.
fn fuzz_game(fort: FortId, game: u64, idle_between: usize, rep: &mut FuzzReport) -> Vec<u32> {
    let mut sim = SiegeSim::new(2026 + game);
    sim.load_fort(fort);
    let mut rng = Rng::new(0xF00D ^ (game * 7919 + fort.index() as u64));
    let mut shot_no = 0;
    while sim.phase == SiegePhase::Aiming {
        shot_no += 1;
        let shot = random_shot(&sim, &mut rng);
        let ctx = format!("{fort:?} game {game} shot {shot_no} {shot:?}");
        let score_before = sim.score;
        let total_before = sim.shots_left();
        let tr = play_traced(&mut sim, shot);
        rep.shots += 1;
        if sim.score < score_before {
            rep.violations.push(format!("{ctx}: score went down"));
        }
        if sim.shots_left() + 1 != total_before {
            rep.violations.push(format!("{ctx}: ammo accounting"));
        }
        check_resolved_state(&sim, &ctx, &mut rep.violations);
        if sim.phase == SiegePhase::Victory {
            break;
        }
        rep.tails.push(tr.tail);
        if tr.tail > 8.0 {
            rep.violations
                .push(format!("{ctx}: dead for {:.1}s before resolving", tr.tail));
        }

        // Nothing may happen between shots, however long the player aims.
        let before = state_fingerprint(&sim);
        for _ in 0..idle_between {
            sim.step(STEP_DT);
        }
        if state_fingerprint(&sim) != before || !sim.drain_events().is_empty() {
            rep.violations
                .push(format!("{ctx}: the world changed between shots"));
        }

        // What would have happened had the world kept running? (Was it really over?)
        if idle_between > 0 {
            let mut probe = sim.clone();
            probe.set_world_hold(false);
            let alive = probe.remaining_elves();
            for _ in 0..(6.0 / STEP_DT) as usize {
                probe.step(STEP_DT);
            }
            if probe.remaining_elves() != alive {
                rep.premature += 1;
                if std::env::var("FUZZ_VERBOSE").is_ok() {
                    for (e, o) in probe.elves.iter().zip(&sim.elves) {
                        if e.knocked && !o.knocked {
                            println!(
                                "PREMATURE {ctx}: {} {:?} was: awake{} grounded{} angle{:.2} v{:.2} w{:.2} pos{:?} pinned{} perch{:.2}",
                                e.name,
                                e.ko_cause,
                                o.awake as u8,
                                o.grounded as u8,
                                o.angle,
                                o.vel.length(),
                                o.ang_vel,
                                o.pos,
                                o.pinned as u8,
                                o.perch_y
                            );
                        }
                    }
                }
            }
            check_resolved_state(&probe, &format!("{ctx} +6s idle"), &mut rep.violations);
            let mut restless = false;
            for e in &probe.elves {
                if e.awake {
                    restless = true;
                }
                if !e.knocked && e.stance() == ElfStance::Down {
                    // Lying right now; is it still alive and lying four seconds on?
                    let mut later = probe.clone();
                    for _ in 0..(4.0 / STEP_DT) as usize {
                        later.step(STEP_DT);
                    }
                    let l = &later.elves[e.id];
                    if !l.knocked && l.stance() == ElfStance::Down {
                        rep.violations
                            .push(format!("{ctx}: {} alive but lying for over 4 s", e.name));
                    }
                }
                if !e.awake && !elf_supported(&probe, e) {
                    rep.violations.push(format!(
                        "{ctx}: {} sleeps in mid-air at {:?}",
                        e.name, e.pos
                    ));
                }
            }
            for (i, b) in probe.blocks.iter().enumerate() {
                if b.destroyed {
                    continue;
                }
                if b.awake {
                    restless = true;
                } else if !block_supported(&probe, i) {
                    rep.violations.push(format!(
                        "{ctx}: block {} ({:?}) sleeps in mid-air at {:?}",
                        b.id, b.material, b.pos
                    ));
                }
            }
            if restless {
                rep.restless += 1;
                if std::env::var("FUZZ_VERBOSE").is_ok() {
                    for e in probe.elves.iter().filter(|e| e.awake) {
                        println!(
                            "RESTLESS elf ko{} grounded{} angle{:.2} v{:.2} w{:.2} y{:.2} pinned{}",
                            e.knocked as u8,
                            e.grounded as u8,
                            e.angle,
                            e.vel.length(),
                            e.ang_vel,
                            e.pos.y,
                            e.pinned as u8
                        );
                    }
                    for b in probe.blocks.iter().filter(|b| !b.destroyed && b.awake) {
                        println!(
                            "RESTLESS blk {:?} shard{} v{:.2} w{:.2} y{:.2}",
                            b.material,
                            b.is_shard as u8,
                            b.vel.length(),
                            b.ang_vel,
                            b.pos.y
                        );
                    }
                }
            }
        }
    }
    rep.games += 1;
    if sim.phase == SiegePhase::Victory {
        rep.wins += 1;
    }
    state_fingerprint(&sim)
}

fn fuzz_fort(fort: FortId, games: u64) -> FuzzReport {
    let mut rep = FuzzReport::default();
    for g in 0..games {
        let a = fuzz_game(fort, g, 30, &mut rep);
        // Determinism: the same shots with a different amount of dawdling give the same state.
        if g % 4 == 0 {
            let mut scratch = FuzzReport::default();
            let b = fuzz_game(fort, g, 0, &mut scratch);
            if a != b {
                rep.violations.push(format!(
                    "{fort:?} game {g}: replay diverged (not deterministic)"
                ));
            }
        }
    }
    rep.tails.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rep
}

fn assert_fuzz_report(fort: FortId, rep: &FuzzReport) {
    let (med, p95, max) = (
        percentile(&rep.tails, 0.5),
        percentile(&rep.tails, 0.95),
        percentile(&rep.tails, 1.0),
    );
    println!(
        "{:20} games {:3} shots {:4}  tail median {:.2}s p95 {:.2}s max {:.2}s  premature {:.1}%  restless {:.1}%  random-play wins {:.0}%",
        fort.name(),
        rep.games,
        rep.shots,
        med,
        p95,
        max,
        100.0 * rep.premature as f32 / rep.shots.max(1) as f32,
        100.0 * rep.restless as f32 / rep.shots.max(1) as f32,
        100.0 * rep.wins as f32 / rep.games.max(1) as f32,
    );
    assert!(
        rep.violations.is_empty(),
        "{} invariant violations on {fort:?}, first few:\n{}",
        rep.violations.len(),
        rep.violations
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(med <= 1.2, "{fort:?}: median dead tail {med:.2}s > 1.2s");
    assert!(
        p95 <= 2.5,
        "{fort:?}: 95th percentile dead tail {p95:.2}s > 2.5s"
    );
    let premature = rep.premature as f32 / rep.shots.max(1) as f32;
    assert!(
        premature <= 0.02,
        "{fort:?}: {:.1}% of shots resolved before the last KO",
        premature * 100.0
    );
}

fn run_fuzz(games: u64) {
    let reports: Vec<(FortId, FuzzReport)> = std::thread::scope(|s| {
        let handles: Vec<_> = FORTS
            .iter()
            .map(|def| s.spawn(move || (def.id, fuzz_fort(def.id, games))))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut failed = false;
    for (fort, rep) in &reports {
        let res = std::panic::catch_unwind(|| assert_fuzz_report(*fort, rep));
        if let Err(e) = res {
            failed = true;
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "assertion failed".into());
            println!("FAILED: {msg}");
        }
    }
    assert!(!failed, "fuzz invariants violated (see output)");
}

/// Always-on: a few hundred random shots per fort with every invariant and the pacing targets
/// (median dead tail <= 1.2 s, p95 <= 2.5 s, nothing ever changes after a shot has resolved).
#[test]
fn fuzz_whole_fort_invariants_and_settle_latency() {
    run_fuzz(env_usize("FUZZ_GAMES").unwrap_or(45) as u64);
}

/// The big sample (minutes): `cargo test -p snowball-siege full_fuzz_sweep -- --ignored --nocapture`.
#[test]
#[ignore]
fn full_fuzz_sweep() {
    run_fuzz(env_usize("FUZZ_GAMES").unwrap_or(600) as u64);
}

/// Debug aid: replay one fuzz game up to a shot and dump what is still moving late in it.
#[test]
#[ignore]
fn fuzz_repro() {
    let fort = FortId::from_index(env_usize("FORT").unwrap_or(4)).unwrap();
    let game = env_usize("GAME").unwrap_or(0) as u64;
    let target = env_usize("SHOT").unwrap_or(1);
    let mut sim = SiegeSim::new(2026 + game);
    sim.load_fort(fort);
    let mut rng = Rng::new(0xF00D ^ (game * 7919 + fort.index() as u64));
    for n in 1..=target {
        let shot = random_shot(&sim, &mut rng);
        if n < target {
            play_traced(&mut sim, shot);
            continue;
        }
        println!("{shot:?}");
        let tap_time = shot
            .tap_at
            .map(|f| sim.predict_flight(shot.cmd).flight_time * f);
        sim.fire(shot.cmd);
        let mut t = 0.0;
        let mut next = 0.0;
        while matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) && t < 40.0 {
            sim.step(STEP_DT);
            t += STEP_DT;
            if sim.ability_ready() && tap_time.is_some_and(|tt| t >= tt) {
                sim.trigger_ability();
            }
            for ev in sim.drain_events() {
                if is_meaningful(&ev) || matches!(ev, SiegeEvent::ShotResolved { .. }) {
                    println!("{t:6.2} {ev:?}");
                }
            }
            if t >= next {
                next += 1.0;
                println!(
                    "{t:6.2} phase {:?} quiet {:.2} activity {:.2} flying {} calm {} sig {}",
                    sim.phase,
                    sim.quiet_timer,
                    sim.activity_timer,
                    sim.projectile_live(),
                    sim.is_calm(),
                    sim.clone().significant_motion()
                );
                for p in sim.projectiles.iter().filter(|p| p.active) {
                    println!(
                        "        proj {:?} pos {:?} vel {:?} resting {} impacted {}",
                        p.ammo, p.pos, p.vel, p.resting, p.impacted
                    );
                }
                for b in sim
                    .blocks
                    .iter()
                    .filter(|b| !b.destroyed && b.awake && !b.is_still())
                {
                    println!(
                        "        blk {} {:?} pos {:?} vel {:?} w {:.2} fuse {:?}",
                        b.id, b.material, b.pos, b.vel, b.ang_vel, b.fuse_timer
                    );
                }
                for e in sim.elves.iter().filter(|e| e.awake) {
                    println!(
                        "        elf {} ko{} pos {:?} vel {:?} w {:.2} angle {:.2} grounded {} up {} pinned {}",
                        e.name,
                        e.knocked as u8,
                        e.pos,
                        e.vel,
                        e.ang_vel,
                        e.angle,
                        e.grounded,
                        e.getting_up,
                        e.pinned
                    );
                }
            }
        }
    }
}

/// Design probe for fort 5's sled: break the chock by fiat, then by aimed shots, and report.
#[test]
#[ignore]
fn sled_probe() {
    let fort = FortId::GlacialFortress;
    let mut sim = SiegeSim::new(2026);
    sim.load_fort(fort);
    let chock = sim
        .blocks
        .iter()
        .position(|b| b.hung_from.is_some() && b.material == BlockMaterial::Ice)
        .unwrap();
    println!(
        "chock {:?} half {:?} hp {}",
        sim.blocks[chock].pos, sim.blocks[chock].half, sim.blocks[chock].hp
    );
    let mut s = sim.clone();
    s.ammo_left = Loadout::new(3, 0, 0, 0);
    s.fire(LaunchCommand {
        angle_rad: 1.3,
        power: 0.0,
        ammo: AmmoKind::Snowball,
    });
    s.blocks[chock].hp = 0.0;
    let mut t = 0.0;
    while matches!(s.phase, SiegePhase::InFlight | SiegePhase::Settling) {
        s.step(STEP_DT);
        t += STEP_DT;
        for ev in s.drain_events() {
            if is_meaningful(&ev) {
                println!("{t:5.2} {ev:?}");
            }
        }
    }
    println!(
        "fiat: kegs {} kos {}",
        s.last_shot_summary.unwrap().kegs,
        s.last_shot_summary.unwrap().kos
    );

    for ammo in [AmmoKind::Snowball, AmmoKind::Splitter] {
        let (mut on_chock, mut sled, mut total) = (0, 0, 0);
        let mut rows = Vec::new();
        for a in (20..=70).step_by(2) {
            let mut row = String::new();
            for pw in (10..=90).step_by(2) {
                let cmd = LaunchCommand {
                    angle_rad: (a as f32).to_radians(),
                    power: pw as f32 / 100.0,
                    ammo,
                };
                let mut s = sim.clone();
                s.ammo_left = Loadout::new(3, 3, 0, 0);
                total += 1;
                let pred = s.predict_flight(cmd);
                let hit_chock = pred
                    .impact
                    .is_some_and(|p| s.blocks[chock].closest_point(p).distance(p) < 0.05);
                if !hit_chock {
                    row.push(' ');
                    continue;
                }
                on_chock += 1;
                s.fire(cmd);
                while matches!(s.phase, SiegePhase::InFlight | SiegePhase::Settling) {
                    s.step(STEP_DT);
                }
                let sum = s.last_shot_summary.unwrap();
                if sum.kegs >= 2 {
                    sled += 1;
                    row.push('#');
                } else {
                    row.push(char::from_digit(sum.kegs.min(9), 10).unwrap());
                }
            }
            rows.push(format!("{a:3} {row}"));
        }
        for r in rows {
            println!("{r}");
        }
        println!(
            "{ammo:?}: aims {total}, first contact = chock {on_chock}, of which 2-keg chain {sled}"
        );
    }
}

/// Debug aid: `FORT=i ANGLE=deg POWER=pct AMMO=i [TAP=pct of flight]` prints the shot's events.
#[test]
#[ignore]
fn shot_events() {
    let fort = FortId::from_index(env_usize("FORT").unwrap_or(0)).unwrap();
    let mut sim = SiegeSim::new(2026);
    sim.load_fort(fort);
    sim.ammo_left = Loadout::new(9, 9, 9, 9);
    let cmd = LaunchCommand {
        angle_rad: (env_usize("ANGLE").unwrap_or(45) as f32).to_radians(),
        power: env_usize("POWER").unwrap_or(50) as f32 / 100.0,
        ammo: AmmoKind::from_index(env_usize("AMMO").unwrap_or(0)).unwrap(),
    };
    let tap = env_usize("TAP").map(|p| sim.predict_flight(cmd).flight_time * p as f32 / 100.0);
    sim.fire(cmd);
    let mut t = 0.0;
    while matches!(sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
        sim.step(STEP_DT);
        t += STEP_DT;
        if sim.ability_ready() && tap.is_some_and(|tt| t >= tt) {
            sim.trigger_ability();
        }
        for ev in sim.drain_events() {
            if !matches!(ev, SiegeEvent::ElfWobbled { .. }) {
                println!("{t:5.2} {ev:?}");
            }
        }
    }
    println!(
        "first impact {:?}; alive {:?}",
        sim.first_impact_pos,
        sim.elves
            .iter()
            .filter(|e| !e.knocked)
            .map(|e| format!("{} {:.0}", e.name, e.hp))
            .collect::<Vec<_>>()
    );
}

/// Design probe for fort 6's dive: for several lobs passing over the bunker, which tap times
/// breach a lid, and what gets knocked out.
#[test]
#[ignore]
fn dive_probe() {
    let fort = FortId::KrampusKeep;
    let mut sim = SiegeSim::new(2026);
    sim.load_fort(fort);
    let lids: Vec<usize> = sim
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            b.pinned && b.material == BlockMaterial::FruitcakeStone && b.hung_from.is_none()
        })
        .map(|(i, _)| i)
        .collect();
    println!(
        "lids {:?}",
        lids.iter()
            .map(|&i| (sim.blocks[i].pos, sim.blocks[i].half, sim.blocks[i].hp))
            .collect::<Vec<_>>()
    );
    for (a, pw) in [
        (45, 80),
        (50, 85),
        (55, 90),
        (40, 80),
        (60, 100),
        (50, 95),
        (45, 90),
    ] {
        let cmd = LaunchCommand {
            angle_rad: (a as f32).to_radians(),
            power: pw as f32 / 100.0,
            ammo: AmmoKind::Icicle,
        };
        let ft = sim.predict_flight(cmd).flight_time;
        let mut row = String::new();
        let mut window = 0.0;
        let mut t_tap = 0.3;
        while t_tap < ft {
            let mut s = sim.clone();
            s.fire(cmd);
            let mut t = 0.0;
            while matches!(s.phase, SiegePhase::InFlight | SiegePhase::Settling) {
                s.step(STEP_DT);
                t += STEP_DT;
                if s.ability_ready() && t >= t_tap {
                    s.trigger_ability();
                }
            }
            let breached = lids.iter().any(|&i| s.blocks[i].destroyed);
            let kos = s.last_shot_summary.map_or(0, |x| x.kos);
            row.push(if breached {
                char::from_digit(kos.min(9), 10).unwrap()
            } else {
                '.'
            });
            if breached {
                window += 0.05;
            }
            t_tap += 0.05;
        }
        println!("{a}deg {pw}%  flight {ft:.2}s  breach window {window:.2}s  [{row}]");
    }
}

/// Debug: dump everything near block `BLK` at time `T` of a fuzz shot.
#[test]
#[ignore]
fn fuzz_neighbourhood() {
    let fort = FortId::from_index(env_usize("FORT").unwrap_or(0)).unwrap();
    let game = env_usize("GAME").unwrap_or(0) as u64;
    let target = env_usize("SHOT").unwrap_or(1);
    let blk = env_usize("BLK").unwrap_or(0);
    let until = env_usize("T").unwrap_or(6) as f32;
    let mut sim = SiegeSim::new(2026 + game);
    sim.load_fort(fort);
    let mut rng = Rng::new(0xF00D ^ (game * 7919 + fort.index() as u64));
    for n in 1..=target {
        let shot = random_shot(&sim, &mut rng);
        if n < target {
            play_traced(&mut sim, shot);
            continue;
        }
        sim.fire(shot.cmd);
        let mut t = 0.0;
        while t < until {
            sim.step(STEP_DT);
            t += STEP_DT;
        }
        for k in 0..4 {
            let c = sim.blocks[blk].pos;
            println!("--- step {k}");
            for b in sim
                .blocks
                .iter()
                .filter(|b| !b.destroyed && b.pos.distance(c) < 1.6)
            {
                println!(
                    "blk {} {:?} pos {:?} half {:?} ang {:.2} vel {:?} w {:.2} awake {} pinned {}",
                    b.id, b.material, b.pos, b.half, b.angle, b.vel, b.ang_vel, b.awake, b.pinned
                );
            }
            for e in sim.elves.iter().filter(|e| e.pos.distance(c) < 1.6) {
                println!(
                    "elf {} ko {} pos {:?} ang {:.2} vel {:?} awake {} grounded {}",
                    e.name, e.knocked, e.pos, e.angle, e.vel, e.awake, e.grounded
                );
            }
            sim.step(STEP_DT);
        }
    }
}
