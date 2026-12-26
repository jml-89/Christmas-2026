//! Yeti Surflympics: a two-minute freestyle heat on a polar sea.
//!
//! The yeti duck-dives its board under the water, carves back up, breaches, throws flips in
//! the air and has to come back down nose-first. A clean entry keeps all the speed and adds a
//! kick for every flip, so each jump can be bigger than the last.
//!
//! The simulation knows nothing about buttons. It is steered by a [`Steer`] command each step;
//! turning taps into steering is the job of `controls`.

use std::f32::consts::{PI, TAU};

use glam::Vec2;

pub const GRAVITY: f32 = 11.0;
/// Speed the yeti paddles up to on its own under water.
pub const CRUISE: f32 = 10.0;
const THRUST: f32 = 16.0;
/// Under-water drag above cruise speed: `DRAG_BASE + DRAG_PER_SPEED * speed` m/s².
const DRAG_BASE: f32 = 0.4;
const DRAG_PER_SPEED: f32 = 0.10;
/// Fastest carve under water, rad/s.
pub const WATER_TURN: f32 = 3.6;
/// Seconds one flip takes at full spin.
pub const FLIP_TIME: f32 = 0.6;
pub const AIR_SPIN: f32 = TAU / FLIP_TIME;
/// How fast the board swings its nose back onto the flight path when it is not being spun.
pub const SETTLE: f32 = 4.5;
pub const HEAT_SECONDS: f32 = 120.0;

/// Nose within this of the flight path at splashdown: clean entry.
pub const CLEAN_ERR: f32 = 0.38;
/// Beyond this: belly flop.
pub const FLOP_ERR: f32 = 0.95;
/// Hops shorter than this are not judged.
pub const MIN_JUDGED_AIR: f32 = 0.4;

const BASE_BOOST: f32 = 2.0;
const FLIP_BOOST: f32 = 1.5;
const BOOST_CAP: f32 = 12.0;
pub const MAX_MULT_STEPS: u32 = 8;

/// Sky landmarks: altitude in metres, name, one-off bonus.
pub const LANDMARKS: [(f32, &str, u32); 4] = [
    (25.0, "Cloud deck", 500),
    (70.0, "Northern lights", 1500),
    (150.0, "The Moon", 4000),
    (250.0, "Santa's flight path", 10000),
];

/// Heat score needed for each medal.
pub const MEDAL_SCORES: [u32; 4] = [5_000, 20_000, 60_000, 120_000];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Medal {
    None,
    Bronze,
    Silver,
    Gold,
    Platinum,
}

pub fn medal_for(score: u32) -> Medal {
    match MEDAL_SCORES.iter().filter(|&&s| score >= s).count() {
        0 => Medal::None,
        1 => Medal::Bronze,
        2 => Medal::Silver,
        3 => Medal::Gold,
        _ => Medal::Platinum,
    }
}

/// What the board is asked to do this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steer {
    /// Water: hold the current heading. Air: let the nose settle onto the flight path.
    Hold,
    /// Turn at this fraction (-1..=1) of the medium's full rate; positive is counter-clockwise
    /// (nose up / backflip when travelling right). In the air this is trick spin.
    Rate(f32),
    /// Water: carve round to this absolute heading. Air: same as `Hold`.
    Heading(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Sitting on the board waiting for the first tap.
    Ready,
    Heat,
    /// The clock has run out mid-air; the jump in progress still counts.
    Final,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Clean,
    Sloppy,
    Flop,
}

#[derive(Clone, Copy, Debug)]
pub struct JumpReport {
    pub pos: Vec2,
    pub apex: f32,
    pub air_time: f32,
    pub flips: u32,
    pub entry: Entry,
    /// Angle between nose and flight path at splashdown, radians.
    pub err: f32,
    /// Still mid-flip when the water arrived.
    pub still_spinning: bool,
    pub points: u32,
    /// Speed gained (clean) or lost (negative) on entry.
    pub speed_change: f32,
    pub speed_after: f32,
    /// Clean entries in a row including this one.
    pub streak: u32,
    pub mult: f32,
    /// Height, tricks, entry: 0..=10 each.
    pub judges: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub enum SurfEvent {
    Started,
    Launched { pos: Vec2, speed: f32 },
    Flip { count: u32 },
    Landmark { index: usize },
    Splashed(JumpReport),
    /// A hop too short to judge.
    Hop { pos: Vec2, speed: f32 },
    TooDeep,
    Finished,
}

pub fn wrap_pi(a: f32) -> f32 {
    let mut a = (a + PI).rem_euclid(TAU) - PI;
    if a <= -PI {
        a += TAU;
    }
    a
}

pub fn streak_mult(streak: u32) -> f32 {
    1.0 + 0.25 * streak.saturating_sub(1).min(MAX_MULT_STEPS) as f32
}

#[derive(Clone, Debug)]
pub struct SurfSim {
    pub phase: Phase,
    pub pos: Vec2,
    pub vel: Vec2,
    /// Direction the board's nose points, radians (unwrapped).
    pub heading: f32,
    pub omega: f32,
    pub in_air: bool,
    pub time_left: f32,
    pub score: u32,
    pub streak: u32,

    // The jump in progress.
    pub air_time: f32,
    pub apex: f32,
    /// Signed trick rotation thrown this jump, radians.
    pub spin_accum: f32,
    /// A trick spin is being driven right now (as opposed to the nose settling by itself).
    pub spinning: bool,
    flips_seen: u32,

    // Heat statistics.
    pub jumps: u32,
    pub clean_entries: u32,
    pub flops: u32,
    pub total_flips: u32,
    pub best_streak: u32,
    pub max_apex: f32,
    pub top_speed: f32,
    pub best_jump: u32,
    pub landmarks: [bool; LANDMARKS.len()],
    pub last_report: Option<JumpReport>,

    deep_warned: bool,
    events: Vec<SurfEvent>,
}

impl Default for SurfSim {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfSim {
    pub fn new() -> Self {
        Self {
            phase: Phase::Ready,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            heading: 0.0,
            omega: 0.0,
            in_air: false,
            time_left: HEAT_SECONDS,
            score: 0,
            streak: 0,
            air_time: 0.0,
            apex: 0.0,
            spin_accum: 0.0,
            spinning: false,
            flips_seen: 0,
            jumps: 0,
            clean_entries: 0,
            flops: 0,
            total_flips: 0,
            best_streak: 0,
            max_apex: 0.0,
            top_speed: 0.0,
            best_jump: 0,
            landmarks: [false; LANDMARKS.len()],
            last_report: None,
            deep_warned: false,
            events: Vec::new(),
        }
    }

    /// Paddle out: the heat clock starts and the yeti duck-dives.
    pub fn start(&mut self) {
        if self.phase != Phase::Ready {
            return;
        }
        self.phase = Phase::Heat;
        self.heading = -1.15;
        self.vel = Vec2::from_angle(self.heading) * CRUISE;
        self.pos = Vec2::new(0.0, -0.05);
        self.events.push(SurfEvent::Started);
    }

    pub fn drain_events(&mut self) -> Vec<SurfEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Heat | Phase::Final)
    }

    /// +1 when travelling right, -1 when travelling left.
    pub fn facing(&self) -> f32 {
        let x = if self.in_air { self.vel.x } else { self.heading.cos() };
        if x >= 0.0 { 1.0 } else { -1.0 }
    }

    /// Flips completed so far this jump (with a little leniency on the last one).
    pub fn flips(&self) -> u32 {
        (self.spin_accum.abs() / TAU + 0.12).floor() as u32
    }

    pub fn streak_mult(&self) -> f32 {
        streak_mult(self.streak + 1)
    }

    /// Seconds until the yeti hits the water again (0 when not in the air).
    pub fn time_to_splash(&self) -> f32 {
        if !self.in_air {
            return 0.0;
        }
        let vy = self.vel.y;
        let disc = vy * vy + 2.0 * GRAVITY * self.pos.y.max(0.0);
        (vy + disc.sqrt()) / GRAVITY
    }

    /// Direction of travel at the moment of splashdown.
    pub fn entry_angle(&self) -> f32 {
        let vy = -(self.vel.y * self.vel.y + 2.0 * GRAVITY * self.pos.y.max(0.0)).sqrt();
        vy.atan2(self.vel.x)
    }

    /// Angle between the nose and the flight path right now.
    pub fn align_err(&self) -> f32 {
        wrap_pi(self.vel.y.atan2(self.vel.x) - self.heading).abs()
    }

    /// Depth at which a full-rate carve from the current dive comes out of the water at
    /// `exit` (radians above the horizon). Turn sooner and the board breaches early, at the
    /// mirror of the angle it dived at.
    pub fn carve_depth(&self, exit: f32) -> f32 {
        let radius = self.speed() / WATER_TURN;
        radius * (self.heading.cos().abs() - exit.cos().abs()).max(0.0)
    }

    /// How deep the yeti may go before the cold turns it round.
    pub fn depth_limit(&self) -> f32 {
        12.0 + 0.8 * self.speed()
    }

    pub fn step(&mut self, dt: f32, steer: Steer) {
        if !self.running() {
            return;
        }
        if self.phase == Phase::Heat {
            self.time_left -= dt;
            if self.time_left <= 0.0 {
                self.time_left = 0.0;
                if self.in_air && self.air_time >= MIN_JUDGED_AIR {
                    self.phase = Phase::Final;
                } else {
                    self.finish();
                    return;
                }
            }
        }
        if self.in_air {
            self.step_air(dt, steer);
        } else {
            self.step_water(dt, steer);
        }
        self.top_speed = self.top_speed.max(self.speed());
    }

    fn finish(&mut self) {
        self.phase = Phase::Done;
        self.events.push(SurfEvent::Finished);
    }

    fn step_water(&mut self, dt: f32, steer: Steer) {
        let mut steer = steer;
        if self.pos.y < -self.depth_limit() && self.heading.sin() < 0.3 {
            if !self.deep_warned {
                self.deep_warned = true;
                self.events.push(SurfEvent::TooDeep);
            }
            steer = Steer::Heading(if self.heading.cos() >= 0.0 { 1.2 } else { PI - 1.2 });
        }
        self.omega = match steer {
            Steer::Hold => 0.0,
            Steer::Rate(r) => r.clamp(-1.0, 1.0) * WATER_TURN,
            Steer::Heading(h) => (wrap_pi(h - self.heading) * 10.0).clamp(-WATER_TURN, WATER_TURN),
        };
        self.heading += self.omega * dt;

        let mut speed = self.vel.length();
        if speed < CRUISE {
            speed = (speed + THRUST * dt).min(CRUISE);
        } else {
            speed = (speed - (DRAG_BASE + DRAG_PER_SPEED * speed) * dt).max(CRUISE);
        }
        // The board carves: under water it always travels where its nose points.
        self.vel = Vec2::from_angle(self.heading) * speed;
        self.pos += self.vel * dt;

        if self.pos.y > 0.0 && self.vel.y > 0.0 {
            self.in_air = true;
            self.air_time = 0.0;
            self.apex = self.pos.y;
            self.spin_accum = 0.0;
            self.spinning = false;
            self.flips_seen = 0;
            self.deep_warned = false;
            self.events.push(SurfEvent::Launched {
                pos: self.pos,
                speed,
            });
        } else if self.pos.y > 0.0 {
            self.pos.y = 0.0;
        }
    }

    fn step_air(&mut self, dt: f32, steer: Steer) {
        self.vel.y -= GRAVITY * dt;
        self.pos += self.vel * dt;
        self.air_time += dt;
        self.apex = self.apex.max(self.pos.y);

        match steer {
            Steer::Rate(r) if r.abs() > 1e-4 => {
                self.spinning = true;
                self.omega = r.clamp(-1.0, 1.0) * AIR_SPIN;
                self.spin_accum += self.omega * dt;
            }
            _ => {
                self.spinning = false;
                let path = self.vel.y.atan2(self.vel.x);
                self.omega = (wrap_pi(path - self.heading) * 12.0).clamp(-SETTLE, SETTLE);
            }
        }
        self.heading += self.omega * dt;

        let flips = self.flips();
        if flips > self.flips_seen {
            self.flips_seen = flips;
            self.events.push(SurfEvent::Flip { count: flips });
        }

        for (i, (alt, _, bonus)) in LANDMARKS.iter().enumerate() {
            if !self.landmarks[i] && self.pos.y >= *alt {
                self.landmarks[i] = true;
                self.score += bonus;
                self.events.push(SurfEvent::Landmark { index: i });
            }
        }

        if self.pos.y <= 0.0 && self.vel.y < 0.0 {
            self.splash();
        }
    }

    fn splash(&mut self) {
        self.in_air = false;
        self.pos.y = self.pos.y.min(-0.01);
        let speed = self.vel.length();
        let path = self.vel.y.atan2(self.vel.x);

        if self.air_time < MIN_JUDGED_AIR {
            self.spinning = false;
            self.heading = path;
            self.events.push(SurfEvent::Hop { pos: self.pos, speed });
            return;
        }

        let err = wrap_pi(path - self.heading).abs();
        let flips = self.flips();
        // Hitting the water mid-flip is never clean, however lucky the angle.
        let still_spinning = std::mem::take(&mut self.spinning);
        let entry = if err < CLEAN_ERR && !still_spinning {
            Entry::Clean
        } else if err < FLOP_ERR {
            Entry::Sloppy
        } else {
            Entry::Flop
        };

        let raw = self.apex * 10.0 + 150.0 * flips as f32 + 15.0 * (flips * flips) as f32;
        let (new_speed, points, mult) = match entry {
            Entry::Clean => {
                self.streak += 1;
                self.clean_entries += 1;
                let mult = streak_mult(self.streak);
                let boost = (BASE_BOOST * (self.air_time / 1.2).min(1.0) + FLIP_BOOST * flips as f32)
                    .min(BOOST_CAP);
                (speed + boost, raw * mult, mult)
            }
            Entry::Sloppy => {
                self.streak = 0;
                ((speed * 0.8).max(CRUISE * 0.8), raw * 0.5, 0.5)
            }
            Entry::Flop => {
                self.streak = 0;
                self.flops += 1;
                ((speed * 0.4).max(CRUISE * 0.6), 0.0, 0.0)
            }
        };
        // A clean entry keeps the board's line; anything else and the splash wrenches it round.
        self.heading = path;
        self.vel = Vec2::from_angle(path) * new_speed;
        let points = points.round() as u32;
        self.score += points;
        self.jumps += 1;
        self.total_flips += flips;
        self.best_streak = self.best_streak.max(self.streak);
        self.max_apex = self.max_apex.max(self.apex);
        self.best_jump = self.best_jump.max(points);

        let possible = (((self.air_time - 0.5) / FLIP_TIME).floor()).max(1.0);
        let judges = [
            (1.5 + 2.0 * (1.0 + self.apex / 3.0).ln()).clamp(0.0, 10.0),
            if flips == 0 && self.air_time < 1.2 {
                5.0
            } else {
                (10.0 * flips as f32 / possible).clamp(0.0, 10.0)
            },
            match entry {
                Entry::Clean => 10.0 - 3.5 * err / CLEAN_ERR,
                Entry::Sloppy => 5.5 - 2.5 * ((err - CLEAN_ERR) / (FLOP_ERR - CLEAN_ERR)).max(0.0),
                Entry::Flop => 0.5,
            },
        ];
        let report = JumpReport {
            pos: self.pos,
            apex: self.apex,
            air_time: self.air_time,
            flips,
            entry,
            err,
            still_spinning,
            points,
            speed_change: new_speed - speed,
            speed_after: new_speed,
            streak: self.streak,
            mult,
            judges,
        };
        self.last_report = Some(report);
        self.events.push(SurfEvent::Splashed(report));
        if self.phase == Phase::Final {
            self.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn started() -> SurfSim {
        let mut sim = SurfSim::new();
        sim.start();
        sim.drain_events();
        sim
    }

    /// Carve up to `exit` and run until airborne.
    fn launch(sim: &mut SurfSim, exit: f32) {
        for _ in 0..(20.0 / DT) as usize {
            if sim.in_air {
                return;
            }
            sim.step(DT, Steer::Heading(exit));
        }
        panic!("never left the water");
    }

    fn fly(sim: &mut SurfSim, mut steer: impl FnMut(&SurfSim) -> Steer) -> JumpReport {
        for _ in 0..(120.0 / DT) as usize {
            let s = steer(sim);
            sim.step(DT, s);
            if !sim.in_air {
                return sim.last_report.expect("judged jump");
            }
        }
        panic!("never came down");
    }

    #[test]
    fn nothing_moves_before_the_first_tap() {
        let mut sim = SurfSim::new();
        for _ in 0..600 {
            sim.step(DT, Steer::Rate(1.0));
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.pos, Vec2::ZERO);
        assert_eq!(sim.time_left, HEAT_SECONDS);
    }

    #[test]
    fn carving_up_breaches_and_a_hands_off_flight_lands_clean() {
        let mut sim = started();
        launch(&mut sim, 1.25);
        let ev = sim.drain_events();
        assert!(ev.iter().any(|e| matches!(e, SurfEvent::Launched { .. })));
        let r = fly(&mut sim, |_| Steer::Hold);
        assert_eq!(r.entry, Entry::Clean, "err {}", r.err);
        assert_eq!(r.flips, 0);
        assert!(r.speed_change > 1.0);
        assert!(r.apex > 2.0, "apex {}", r.apex);
        assert_eq!(sim.streak, 1);
    }

    #[test]
    fn time_to_splash_and_entry_angle_match_the_flight() {
        let mut sim = started();
        launch(&mut sim, 1.1);
        let predicted = sim.time_to_splash();
        let angle = sim.entry_angle();
        let t0 = sim.air_time;
        let mut last_path = 0.0;
        while sim.in_air {
            last_path = sim.vel.y.atan2(sim.vel.x);
            sim.step(DT, Steer::Hold);
        }
        let flown = sim.last_report.unwrap().air_time - t0;
        assert!((flown - predicted).abs() < 2.5 * DT, "{flown} vs {predicted}");
        assert!((last_path - angle).abs() < 0.05, "{last_path} vs {angle}");
    }

    #[test]
    fn one_flip_fits_in_the_very_first_jump() {
        let mut sim = started();
        launch(&mut sim, 1.25);
        let r = fly(&mut sim, |s| {
            if s.spin_accum < TAU {
                Steer::Rate(((TAU - s.spin_accum) * 20.0 / AIR_SPIN).min(1.0))
            } else {
                Steer::Hold
            }
        });
        assert_eq!(r.flips, 1);
        assert_eq!(r.entry, Entry::Clean, "err {}", r.err);
        assert!(r.speed_change > 3.0);
    }

    #[test]
    fn spinning_into_the_water_is_a_flop_that_costs_speed_and_streak() {
        let mut sim = started();
        launch(&mut sim, 1.25);
        fly(&mut sim, |_| Steer::Hold);
        assert_eq!(sim.streak, 1);
        launch(&mut sim, 1.25);
        let before = sim.speed();
        // Spin the whole way down: sideways into the water at some point across these tries.
        let mut worst: Option<JumpReport> = None;
        for phase in 0..6 {
            let mut s = sim.clone();
            let lead = phase as f32 * 0.1;
            let r = fly(&mut s, |q| {
                if q.air_time < lead { Steer::Hold } else { Steer::Rate(1.0) }
            });
            assert_ne!(r.entry, Entry::Clean, "mid-flip entries are never clean");
            assert!(r.still_spinning);
            if worst.map(|w| r.err > w.err).unwrap_or(true) {
                worst = Some(r);
            }
        }
        let r = worst.unwrap();
        assert_eq!(r.entry, Entry::Flop, "err {}", r.err);
        assert_eq!(r.points, 0);
        assert_eq!(r.streak, 0);
        assert!(r.speed_after < before * 0.7);
    }

    #[test]
    fn clean_flips_compound_into_bigger_jumps() {
        let mut sim = started();
        let mut apexes = Vec::new();
        for _ in 0..8 {
            launch(&mut sim, 1.25);
            let n = ((sim.time_to_splash() - 0.8) / FLIP_TIME).floor().max(0.0);
            let r = fly(&mut sim, |s| {
                let left = n * TAU - s.spin_accum;
                if left > 0.02 { Steer::Rate((left * 20.0 / AIR_SPIN).min(1.0)) } else { Steer::Hold }
            });
            assert_eq!(r.entry, Entry::Clean, "err {} after {} flips", r.err, r.flips);
            apexes.push(r.apex);
        }
        assert!(apexes.windows(2).all(|w| w[1] > w[0]), "{apexes:?}");
        assert!(apexes[7] > 6.0 * apexes[0], "{apexes:?}");
        assert_eq!(sim.streak, 8);
        assert!(sim.streak_mult() > 2.5);
    }

    #[test]
    fn hands_off_jumps_level_out_instead_of_running_away() {
        let mut sim = started();
        let mut apex = 0.0;
        while sim.time_left > 20.0 {
            launch(&mut sim, 1.25);
            apex = fly(&mut sim, |_| Steer::Hold).apex;
        }
        assert!(apex > 8.0 && apex < LANDMARKS[0].0, "apex {apex}");
    }

    #[test]
    fn landmarks_pay_once() {
        let mut sim = started();
        sim.in_air = true;
        sim.pos = Vec2::new(0.0, 1.0);
        sim.vel = Vec2::new(5.0, 45.0);
        sim.heading = 1.4;
        let r = fly(&mut sim, |_| Steer::Hold);
        assert!(r.apex > LANDMARKS[1].0 && r.apex < LANDMARKS[2].0);
        assert!(sim.landmarks[0] && sim.landmarks[1] && !sim.landmarks[2]);
        let bonus = LANDMARKS[0].2 + LANDMARKS[1].2;
        assert_eq!(sim.score, bonus + r.points);
        let hits = sim
            .drain_events()
            .iter()
            .filter(|e| matches!(e, SurfEvent::Landmark { .. }))
            .count();
        assert_eq!(hits, 2);
    }

    #[test]
    fn a_runaway_dive_is_turned_round() {
        let mut sim = started();
        let mut deepest = 0.0_f32;
        for _ in 0..(30.0 / DT) as usize {
            sim.step(DT, Steer::Hold);
            deepest = deepest.min(sim.pos.y);
            if sim.in_air {
                break;
            }
        }
        assert!(sim.in_air, "never resurfaced");
        assert!(deepest > -40.0, "went to {deepest}");
        assert!(sim.drain_events().iter().any(|e| matches!(e, SurfEvent::TooDeep)));
    }

    #[test]
    fn skipping_along_the_surface_is_not_a_free_ride() {
        let mut sim = started();
        for _ in 0..(20.0 / DT) as usize {
            sim.step(DT, Steer::Heading(0.12));
        }
        assert_eq!(sim.jumps, 0);
        assert_eq!(sim.score, 0);
        assert!(sim.speed() < CRUISE + 0.5);
    }

    #[test]
    fn the_clock_ends_the_heat_but_lets_the_last_jump_land() {
        let mut sim = started();
        sim.in_air = true;
        sim.pos = Vec2::new(0.0, 1.0);
        sim.vel = Vec2::new(5.0, 40.0);
        sim.heading = 1.4;
        sim.air_time = 1.0;
        sim.time_left = 0.5;
        for _ in 0..120 {
            sim.step(DT, Steer::Hold);
        }
        assert_eq!(sim.phase, Phase::Final);
        assert_eq!(sim.time_left, 0.0);
        let r = fly(&mut sim, |_| Steer::Hold);
        assert_eq!(sim.phase, Phase::Done);
        assert!(r.points > 0);
        let score = sim.score;
        sim.step(DT, Steer::Rate(1.0));
        assert_eq!(sim.score, score);

        let mut wet = started();
        wet.time_left = 0.01;
        wet.step(DT, Steer::Hold);
        wet.step(DT, Steer::Hold);
        assert_eq!(wet.phase, Phase::Done);
    }

    #[test]
    fn medals_and_helpers() {
        assert_eq!(medal_for(0), Medal::None);
        assert_eq!(medal_for(MEDAL_SCORES[0]), Medal::Bronze);
        assert_eq!(medal_for(MEDAL_SCORES[3] + 1), Medal::Platinum);
        assert!((wrap_pi(3.0 * PI + 0.1) - (-PI + 0.1)).abs() < 1e-4);
        assert_eq!(streak_mult(1), 1.0);
        assert_eq!(streak_mult(100), 3.0);
    }
}
