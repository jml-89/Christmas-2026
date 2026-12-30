//! The laws of the getaway's physics, each written as a falsifier: a test that plays the real
//! sim and fails the moment the rule stops being true. They pin *what must always hold* (who
//! pays for speed, what a clean landing is worth, what the avalanche may charge for), not the
//! tuning numbers, so the constants in `sim.rs` can move freely underneath them.
//!
//! 1. The air makes no forward speed, and the snow only makes speed downhill.
//! 2. A clean landing costs nothing: all the speed is kept, and it pays at least what diving
//!    the whole way down from the top of the flight would have.
//! 3. The avalanche never gains on a flight that is landed clean, and it never runs backwards.
//! 4. From the same takeoff, the biggest clean air leaves the yeti no closer to the avalanche
//!    than the smallest.
//! 5. The avalanche's pace depends only on the gap: it eases as it closes, and a sled holding
//!    the leg's cruising pace is never caught.
//! 6. The avalanche never buries a sled in the sky. The verdict waits for the landing: a clean
//!    one rides on, a botched one that was overrun in the air is buried where it comes down.

use super::*;
use engine::sim::Rng;

const DT: f32 = 1.0 / 120.0;

fn is_slick(f: Option<DiveForecast>) -> bool {
    matches!(f, Some(f) if f.kind == Landing::Slick)
}

/// Who is at the controls of a law's run.
#[derive(Clone, Copy, Debug)]
enum Pilot {
    /// [`HeistSim::autopilot`]: dives as soon as a dive lands clean.
    Tidy,
    /// Goes for air: flares out for as long as a clean landing is still on offer and dives at
    /// the last moment. `bool` is whether it has committed to the dive.
    Showboat(bool),
}

impl Pilot {
    fn controls(&mut self, sim: &HeistSim) -> Controls {
        match self {
            Pilot::Tidy => sim.autopilot(),
            Pilot::Showboat(committed) => {
                if sim.grounded {
                    *committed = false;
                    return sim.autopilot();
                }
                *committed |= is_slick(sim.dive_forecast()) && !is_slick(sim.dive_forecast_after(0.12));
                Controls {
                    tuck: *committed,
                    lift: !*committed,
                }
            }
        }
    }
}

/// One finished flight, as seen from outside the sim.
#[derive(Clone, Copy, Debug)]
struct Flight {
    kind: Landing,
    air_time: f32,
    /// Lead on the step before the sled left the snow, and on the step it came down.
    lead_before: f32,
    lead_after: f32,
    /// What the avalanche owed on the step before touchdown, and on the step after.
    owed_before: f32,
    owed_after: f32,
    /// Speed on the step before touchdown, and along the snow after it.
    speed_in: f32,
    speed_out: f32,
    /// Speed at the top of the flight and the height fallen from there.
    apex_speed: f32,
    fall: f32,
}

/// Fly `pilot` down `seed` for `secs`, calling `each` with every flight that ends in a landing
/// call. Also checks, on every step, the laws that hold step by step.
fn watch_flights(seed: u64, mut pilot: Pilot, secs: f32, mut each: impl FnMut(&HeistSim, Flight)) {
    let mut sim = HeistSim::new(seed);
    sim.set_input(true, false);
    let mut lead0 = sim.lead();
    let mut air = 0.0;
    let (mut apex_y, mut apex_speed) = (sim.pos.y, 0.0);
    while sim.elapsed < secs && sim.phase == Phase::Playing {
        let c = pilot.controls(&sim);
        // Sampled before the inputs go in: a pop leaves the snow on the press itself.
        let (was_grounded, lead, owed, ava) = (sim.grounded, sim.lead(), sim.refund_owed(), sim.avalanche_x);
        sim.set_input(c.tuck, c.lift);
        let speed = sim.speed();
        sim.step(DT);
        assert!(sim.avalanche_x >= ava, "seed {seed}: the avalanche ran backwards");
        // Landings first: a sled can come down and leave the snow again within one step.
        for e in sim.drain_events() {
            if let HeistEvent::Landed {
                kind,
                air_time,
                speed: speed_out,
                pos,
                ..
            } = e
            {
                let flight = Flight {
                    kind,
                    air_time,
                    lead_before: lead0,
                    lead_after: sim.lead(),
                    owed_before: owed,
                    owed_after: sim.refund_owed(),
                    speed_in: speed,
                    speed_out,
                    apex_speed,
                    fall: (apex_y - pos.y).max(0.0),
                };
                each(&sim, flight);
            }
        }
        // A flight starts when the sled leaves the snow, or touches and goes within a step
        // (its air clock restarts).
        if !sim.grounded && (was_grounded || sim.air_time < air) {
            lead0 = lead;
            (apex_y, apex_speed) = (sim.pos.y, sim.speed());
        }
        air = sim.air_time;
        if !sim.grounded && sim.pos.y > apex_y {
            (apex_y, apex_speed) = (sim.pos.y, sim.speed());
        }
    }
}

/// Run `job` for every seed on its own thread and gather the results in seed order.
fn per_seed<T: Send>(seeds: std::ops::RangeInclusive<u64>, job: impl Fn(u64) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let job = &job;
        let handles: Vec<_> = seeds.map(|seed| scope.spawn(move || job(seed))).collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("law run panicked"))
            .collect()
    })
}

// ---- 1. Where speed comes from ---------------------------------------------------------------

#[test]
fn nothing_in_the_air_makes_forward_speed() {
    let mut rng = Rng::new(2026);
    for _ in 0..400 {
        let start = Vec2::new(rng.range_f32(0.0, MAX_SPEED), rng.range_f32(-30.0, 30.0));
        for stance in [Stance::Neutral, Stance::Dive, Stance::Glide] {
            let g = match stance {
                Stance::Dive => DIVE_GRAVITY,
                _ => GRAVITY,
            };
            let (mut vel, mut y) = (start, 0.0f32);
            let energy = |vel: Vec2, y: f32| 0.5 * vel.length_squared() + g * y;
            for _ in 0..(2.5 * 240.0) as usize {
                let (vx, e) = (vel.x, energy(vel, y));
                HeistSim::air_step(&mut vel, stance, 1.0 / 240.0);
                y += vel.y / 240.0;
                assert!(
                    vel.x <= vx + 1e-4,
                    "{stance:?} from {start}: forward speed rose in the air"
                );
                assert!(vel.x >= 0.0, "{stance:?} from {start}: flew backwards");
                // Falling is the only thing that speeds a sled up: it never comes out of a
                // stance with more energy than its height paid for. (A flare is charged at the
                // float's rate, so its lift counts against it.)
                let slack = if stance == Stance::Glide { f32::INFINITY } else { 0.2 };
                assert!(energy(vel, y) <= e + slack, "{stance:?} from {start}: free energy");
            }
        }
    }
}

#[test]
fn the_snow_only_makes_speed_downhill() {
    for (seed, tuck_uphill) in [(1, false), (2, true), (3, false), (4, true)] {
        let mut sim = HeistSim::new(seed);
        sim.set_input(true, false);
        let mut checked = 0;
        while sim.elapsed < 30.0 && sim.phase == Phase::Playing {
            let slope = sim.world.slope(sim.pos.x);
            sim.set_input(slope < 0.0 || tuck_uphill, false);
            let (grounded, speed, floor) = (sim.grounded, sim.speed(), sim.scramble_speed());
            sim.step(DT);
            sim.drain_events();
            let climbing = slope >= 0.0 && sim.world.slope(sim.pos.x) >= 0.0;
            // Below the scramble floor the yeti paddles: that is its legs, not the snow.
            if grounded && sim.grounded && climbing && speed > floor + 0.5 {
                assert!(
                    sim.speed() <= speed + 1e-3,
                    "seed {seed}: gained speed on flat or rising snow"
                );
                checked += 1;
            }
        }
        assert!(checked > 100, "seed {seed}: only {checked} climbing steps checked");
    }
}

// ---- 2. What a clean landing is worth ----------------------------------------------------------

#[test]
fn a_clean_landing_keeps_all_its_speed_and_pays_the_full_dive() {
    let counts = per_seed(1..=6, |seed| {
        let mut n = 0;
        for pilot in [Pilot::Tidy, Pilot::Showboat(false)] {
            watch_flights(seed, pilot, 60.0, |_, f| {
                if f.kind != Landing::Slick {
                    return;
                }
                n += 1;
                let kept = f.speed_in.min(MAX_SPEED);
                assert!(
                    f.speed_out >= kept - 0.05,
                    "seed {seed} {pilot:?}: a slick lost speed: {f:?}"
                );
                // However late the dive started, the landing is paid as if the whole fall
                // from the top of the flight had been dived.
                let dived = full_dive_speed(f.apex_speed, f.fall).min(MAX_SPEED);
                assert!(
                    f.speed_out >= dived - 0.5,
                    "seed {seed} {pilot:?}: a slick paid less than the dive: {f:?}"
                );
            });
        }
        n
    });
    assert!(
        counts.iter().sum::<u32>() > 100,
        "too few clean landings checked: {counts:?}"
    );
}

#[test]
fn a_clean_landing_pays_more_the_higher_the_flight() {
    let mut last = 0.0;
    for fall in [0.0, 2.0, 6.0, 12.0, 20.0] {
        let pay = full_dive_speed(24.0, fall);
        assert!(pay >= last && pay >= 24.0, "{fall} m pays {pay}");
        last = pay;
    }
    assert!(slick_kick(2.0) >= slick_kick(1.0) && slick_kick(1.0) > slick_kick(0.5));
    assert!(slick_kick(0.0) > 0.0);
}

// ---- 3. What the avalanche may charge for ------------------------------------------------------

#[test]
fn the_avalanche_never_gains_on_a_flight_landed_clean() {
    let tallies = per_seed(1..=6, |seed| {
        let (mut clean, mut refunded, mut long) = (0, 0, 0);
        for pilot in [Pilot::Tidy, Pilot::Showboat(false)] {
            watch_flights(seed, pilot, 60.0, |_, f| {
                let repaid = f.owed_after - f.owed_before;
                if f.kind == Landing::Slick {
                    clean += 1;
                    refunded += (repaid > 1.0) as u32;
                    long += (f.air_time > 2.0) as u32;
                    // The lead it took off with, counting what the avalanche now owes.
                    assert!(
                        f.lead_after + repaid >= f.lead_before - 0.75,
                        "seed {seed} {pilot:?}: the avalanche kept ground from a clean flight: {f:?}"
                    );
                    assert!(
                        repaid <= (f.lead_before - f.lead_after).max(0.0) + 0.75,
                        "seed {seed} {pilot:?}: refunded more than the flight cost: {f:?}"
                    );
                } else {
                    // Only a clean landing earns it: a botched flight is charged in full.
                    assert!(repaid <= 0.0, "seed {seed} {pilot:?}: refund for a {:?}: {f:?}", f.kind);
                }
            });
        }
        (clean, refunded, long)
    });
    let sum = |pick: fn(&(u32, u32, u32)) -> u32| tallies.iter().map(pick).sum::<u32>();
    assert!(sum(|t| t.0) > 100, "too few clean flights: {tallies:?}");
    assert!(sum(|t| t.1) > 10, "the law was never exercised: {tallies:?}");
    assert!(sum(|t| t.2) > 10, "no big air among the flights: {tallies:?}");
}

#[test]
fn a_refund_is_paid_back_in_full_and_promptly() {
    let mut paid = 0;
    for seed in 1..=4 {
        let mut pilot = Pilot::Showboat(false);
        let mut sim = HeistSim::new(seed);
        sim.set_input(true, false);
        // Metres the avalanche has been held back, against metres it has ever owed.
        let (mut held, mut owed_total) = (0.0f32, 0.0f32);
        let mut owing_for = 0.0f32;
        while sim.elapsed < 50.0 && sim.phase == Phase::Playing {
            let c = pilot.controls(&sim);
            sim.set_input(c.tuck, c.lift);
            let (owed, ava) = (sim.refund_owed(), sim.avalanche_x);
            sim.step(DT);
            sim.drain_events();
            // The lead cap drags the avalanche along: no chase to measure there.
            let capped = sim.lead() > MAX_LEAD - 0.01;
            if owed > 0.0 && !capped {
                let free = sim.avalanche_speed_now() * DT;
                let moved = sim.avalanche_x - ava;
                assert!(moved <= free * (1.0 - REFUND_RATE) + 0.05 || sim.refund_owed() == 0.0);
            }
            let after = sim.refund_owed();
            if after > owed {
                owed_total += after - owed;
            } else {
                held += owed - after;
            }
            // A refund is paid off the avalanche's own advance, so a stash holding the
            // avalanche still also holds the payment up: only count time it is on the move.
            owing_for = if after > 0.0 && sim.avalanche_speed_now() > 12.0 {
                owing_for + DT
            } else {
                0.0
            };
            assert!(owing_for < 2.5, "seed {seed}: a refund of {after} m was left hanging");
        }
        assert!(
            (held + sim.refund_owed() - owed_total).abs() < 0.05,
            "seed {seed}: refund books do not balance"
        );
        paid += (owed_total > 20.0) as u32;
    }
    assert!(paid >= 2, "the showboat should be earning refunds");
}

// ---- 4. More air is never a worse deal ---------------------------------------------------------

/// From `sim` (just airborne): hold `stance` for `tau`, then dive to the snow.
fn flown_to_landing(mut sim: HeistSim, stance: Stance, tau: f32) -> Option<(Landing, f32)> {
    let t0 = sim.elapsed;
    while sim.elapsed - t0 < 8.0 && sim.phase == Phase::Playing {
        let diving = sim.elapsed - t0 >= tau;
        sim.set_input(diving, !diving && stance == Stance::Glide);
        sim.step(DT);
        for e in sim.drain_events() {
            if let HeistEvent::Landed { kind, .. } = e {
                return Some((kind, sim.elapsed - t0));
            }
        }
        if sim.grounded {
            return None;
        }
    }
    None
}

/// As [`flown_to_landing`], then ridden tidily until `until` seconds after the start. Returns
/// the lead then, or `None` if the avalanche won.
fn lead_after(mut sim: HeistSim, stance: Stance, tau: f32, until: f32) -> Option<f32> {
    let t0 = sim.elapsed;
    let mut landed = false;
    while sim.elapsed - t0 < until {
        if landed {
            let c = sim.autopilot();
            sim.set_input(c.tuck, c.lift);
        } else {
            let diving = sim.elapsed - t0 >= tau;
            sim.set_input(diving, !diving && stance == Stance::Glide);
        }
        sim.step(DT);
        landed |= sim.grounded;
        sim.drain_events();
        if sim.phase != Phase::Playing {
            return None;
        }
    }
    Some(sim.lead())
}

/// For takeoffs down `seed`: how much lead the biggest clean air has over the smallest clean
/// air from the same takeoff, a little after the big one lands. Only takeoffs where the two
/// differ by a second or more of air.
fn big_air_against_small(seed: u64) -> Vec<f32> {
    let mut out = Vec::new();
    let mut sim = HeistSim::new(seed);
    sim.set_input(true, false);
    let mut takeoffs = 0;
    while sim.elapsed < 90.0 && sim.phase == Phase::Playing {
        let c = sim.autopilot();
        let was_grounded = sim.grounded;
        sim.set_input(c.tuck, c.lift);
        sim.step(DT);
        sim.drain_events();
        if !(was_grounded && !sim.grounded && sim.vel.y > 3.0) {
            continue;
        }
        takeoffs += 1;
        if takeoffs % 3 != 0 {
            continue;
        }
        // Every way of flying this takeoff that ends clean: (air time, stance, dive delay).
        let mut clean = Vec::new();
        for stance in [Stance::Neutral, Stance::Glide] {
            for k in 0..20 {
                let tau = 0.2 * k as f32;
                if let Some((Landing::Slick, air)) = flown_to_landing(sim.clone(), stance, tau) {
                    clean.push((air, stance, tau));
                }
            }
        }
        let by_air = |a: &&(f32, Stance, f32), b: &&(f32, Stance, f32)| a.0.total_cmp(&b.0);
        let (Some(small), Some(big)) = (clean.iter().min_by(by_air), clean.iter().max_by(by_air)) else {
            continue;
        };
        if big.0 - small.0 < 1.0 {
            continue;
        }
        let until = big.0 + 2.0;
        let small_lead = lead_after(sim.clone(), small.1, small.2, until);
        let big_lead = lead_after(sim.clone(), big.1, big.2, until);
        match (small_lead, big_lead) {
            (Some(s), Some(b)) => out.push(b - s),
            (Some(_), None) => panic!("seed {seed}: the biggest clean air got the yeti buried"),
            _ => {}
        }
    }
    out
}

#[test]
fn the_biggest_clean_air_is_no_worse_for_the_chase_than_the_smallest() {
    let gaps: Vec<f32> = per_seed(1..=6, big_air_against_small).concat();
    assert!(gaps.len() >= 40, "only {} takeoffs compared", gaps.len());
    let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
    let badly = gaps.iter().filter(|g| **g < -8.0).count();
    assert!(mean > -1.0, "going big costs {:.1} m of lead on average", -mean);
    assert!(
        badly * 10 <= gaps.len(),
        "going big cost over 8 m of lead in {badly} of {} takeoffs",
        gaps.len()
    );
}

// ---- 5. The chase itself -----------------------------------------------------------------------

#[test]
fn the_avalanche_eases_as_it_closes_and_cruising_pace_is_never_caught() {
    for leg in 0..14 {
        let mut sim = HeistSim::new(1);
        sim.set_input(true, false);
        sim.stashes_reached = leg;
        let cruise = avalanche_speed(leg);
        let mut last = 0.0;
        for step in 0..=48 {
            let lead = step as f32;
            sim.avalanche_x = sim.pos.x - lead;
            let pace = sim.avalanche_speed_now();
            assert!(
                pace >= last,
                "leg {leg}: the avalanche slowed as the gap grew to {lead}"
            );
            last = pace;
        }
        sim.avalanche_x = sim.pos.x - 0.5;
        assert!(
            sim.avalanche_speed_now() < cruise * 0.9,
            "leg {leg}: no mercy on the sled's tail"
        );
        // A sled that holds the cruising pace settles at a gap and stays there.
        sim.avalanche_x = sim.pos.x - 12.0;
        let mut x = sim.pos.x;
        for _ in 0..(40.0 / DT) as usize {
            x += cruise * DT;
            sim.avalanche_x += sim.avalanche_speed_now() * DT;
            sim.pos.x = x;
            assert!(sim.lead() > 4.0, "leg {leg}: cruising pace was run down");
        }
    }
}

// ---- 6. The verdict waits for the landing ------------------------------------------------------

/// From `sim` (just airborne): hold `stance` for `tau`, then dive. Returns how the flight ends
/// and how long it was in the air. With `ghost` the avalanche is pinned at the lead cap, so the
/// flight is judged on its own merits.
fn flight_verdict(mut sim: HeistSim, stance: Stance, tau: f32, ghost: bool) -> (FlightEnd, f32) {
    let t0 = sim.elapsed;
    while sim.elapsed - t0 < 8.0 {
        let diving = sim.elapsed - t0 >= tau;
        sim.set_input(diving, !diving && stance == Stance::Glide);
        if ghost {
            sim.avalanche_x = sim.pos.x - MAX_LEAD;
        }
        let airborne = !sim.grounded;
        sim.step(DT);
        let air = sim.elapsed - t0;
        let landed = sim.drain_events().into_iter().find_map(|e| match e {
            HeistEvent::Landed { kind, .. } => Some(kind),
            _ => None,
        });
        match (landed, sim.phase) {
            (Some(kind), _) => return (FlightEnd::Landed(kind, sim.phase == Phase::Buried), air),
            (None, Phase::Buried) if airborne => return (FlightEnd::BuriedInTheSky, air),
            (None, Phase::Playing) if !sim.grounded => {}
            _ => break,
        }
    }
    (FlightEnd::Other, sim.elapsed - t0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FlightEnd {
    /// Touched down: the landing call, and whether the avalanche took the yeti on the spot.
    Landed(Landing, bool),
    BuriedInTheSky,
    /// Skimmed back onto the snow without a call, or never came down.
    Other,
}

/// Every third takeoff down `seed`, flown every way the laws fly them, with the real avalanche
/// and with none. Returns (clean flights the avalanche caught up with in the air, botched ones
/// it caught up with), panicking on any flight the law forbids.
fn flights_the_avalanche_overran(seed: u64) -> (u32, u32) {
    let (mut clean, mut botched) = (0, 0);
    let mut sim = HeistSim::new(seed);
    sim.set_input(true, false);
    let mut takeoffs = 0;
    while sim.elapsed < 90.0 && sim.phase == Phase::Playing {
        let c = sim.autopilot();
        let was_grounded = sim.grounded;
        sim.set_input(c.tuck, c.lift);
        sim.step(DT);
        sim.drain_events();
        if !(was_grounded && !sim.grounded && sim.vel.y > 3.0) {
            continue;
        }
        takeoffs += 1;
        if takeoffs % 3 != 0 {
            continue;
        }
        for stance in [Stance::Neutral, Stance::Glide] {
            for k in 0..20 {
                let tau = 0.2 * k as f32;
                let (FlightEnd::Landed(kind, _), air) = flight_verdict(sim.clone(), stance, tau, true) else {
                    continue;
                };
                // Would the avalanche, left to run, have reached the sled before it came down?
                let mut chased = sim.clone();
                // Held at the sled's tail for two steps running: a front still closing crosses
                // that last millimetre in one.
                let mut at_the_tail = 0;
                while chased.elapsed - sim.elapsed < air - DT && chased.phase == Phase::Playing {
                    let diving = chased.elapsed - sim.elapsed >= tau;
                    chased.set_input(diving, !diving && stance == Stance::Glide);
                    chased.step(DT);
                    at_the_tail += (chased.lead() <= 0.501) as u32;
                }
                let (end, _) = flight_verdict(sim.clone(), stance, tau, false);
                let what = format!(
                    "seed {seed} t={:.1}s leg {} lead {:.1} m: {stance:?} for {tau:.1}s then dive, a {air:.2}s {kind:?}",
                    sim.elapsed,
                    sim.stashes_reached,
                    sim.lead()
                );
                assert_ne!(end, FlightEnd::BuriedInTheSky, "{what} was buried in the sky");
                let FlightEnd::Landed(landed, buried) = end else {
                    panic!("{what} ended as {end:?} with the avalanche behind it");
                };
                assert_eq!(landed, kind, "{what}: the avalanche changed the landing");
                if at_the_tail < 2 {
                    continue;
                }
                if kind == Landing::Slick {
                    clean += 1;
                    assert!(!buried, "{what} was buried on a clean touchdown");
                    // And the ground it is owed is real: ridden on tidily, the yeti gets away.
                    let rode_on = lead_after(sim.clone(), stance, tau, air + 3.0);
                    assert!(rode_on.is_some(), "{what} landed clean and was buried anyway");
                } else {
                    botched += 1;
                    assert!(buried, "{what} was overrun in the air and got away with it");
                }
            }
        }
    }
    (clean, botched)
}

#[test]
fn the_avalanche_never_buries_a_sled_in_the_sky() {
    let tallies = per_seed(1..=6, flights_the_avalanche_overran);
    let (clean, botched) = tallies.iter().fold((0, 0), |a, t| (a.0 + t.0, a.1 + t.1));
    assert!(
        clean >= 10,
        "the law was never exercised on a clean flight: {tallies:?}"
    );
    assert!(
        botched >= 10,
        "the law was never exercised on a botched flight: {tallies:?}"
    );
}
