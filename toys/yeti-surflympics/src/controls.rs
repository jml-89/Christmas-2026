//! Tap-bar controls: three ways of steering the yeti without ever holding anything down.
//!
//! Every scheme turns discrete taps on one or two on-screen bars into the [`Steer`] command
//! the simulation wants each step. They sit at three points between "you do everything" and
//! "the yeti does the driving":
//!
//! * [`Scheme::Flick`] — a tap is a nudge. Under water each tap swings the nose 45°; in the
//!   air each tap orders exactly one flip.
//! * [`Scheme::Latch`] — a tap is a switch. Tap a bar and the board keeps turning that way
//!   until you tap it off. This is "holding" with the holding taken out.
//! * [`Scheme::OneBar`] — one bar, one thumb. The yeti carves its own way back up; a tap is
//!   one more flip for the next (or current) jump.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use crate::sim::{AIR_SPIN, FLIP_TIME, Phase, Steer, SurfSim, wrap_pi};

/// How far one Flick tap swings the nose under water.
pub const NUDGE: f32 = FRAC_PI_4;
/// Steepest line a Flick nudge will ask for, above or below the horizon.
pub const STEEPEST: f32 = 1.45;
/// Exit angle the OneBar yeti carves to on its own.
pub const AUTO_EXIT: f32 = 1.26;
/// Most flips that can be waiting at once.
pub const MAX_QUEUE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Flick,
    Latch,
    OneBar,
}

impl Scheme {
    pub const ALL: [Scheme; 3] = [Scheme::Flick, Scheme::Latch, Scheme::OneBar];

    pub fn name(self) -> &'static str {
        match self {
            Scheme::Flick => "Flick",
            Scheme::Latch => "Latch",
            Scheme::OneBar => "One Bar",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Scheme::Flick => "Each tap is one nudge: 45° of turn under water, one flip in the air.",
            Scheme::Latch => "Tap to start turning or spinning, tap again to stop.",
            Scheme::OneBar => "The yeti steers itself. Every tap is one more flip.",
        }
    }

    pub fn index(self) -> usize {
        Scheme::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Scheme {
        Scheme::ALL[i % Scheme::ALL.len()]
    }

    pub fn next(self) -> Scheme {
        Scheme::from_index(self.index() + 1)
    }

    pub fn bars(self) -> usize {
        if self == Scheme::OneBar { 1 } else { 2 }
    }
}

/// Which bar was tapped. `Back` turns counter-clockwise (nose up, backflip when heading
/// right); `Front` turns clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Back,
    Front,
}

impl Bar {
    pub fn sign(self) -> f32 {
        match self {
            Bar::Back => 1.0,
            Bar::Front => -1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Controller {
    pub scheme: Scheme,
    was_air: bool,
    was_running: bool,
    /// Flick: heading the yeti is carving toward under water.
    water_target: f32,
    /// Latch: -1, 0 or +1.
    latch: i8,
    /// Flick / OneBar: signed trick rotation ordered for this jump, radians.
    flip_target: f32,
    /// OneBar: flips tapped under water, waiting for the next launch.
    pending: u32,
    /// OneBar: the yeti has dived deep enough and is carving back up.
    carving: bool,
}

impl Controller {
    pub fn new(scheme: Scheme) -> Self {
        Self {
            scheme,
            was_air: false,
            was_running: false,
            water_target: 0.0,
            latch: 0,
            flip_target: 0.0,
            pending: 0,
            carving: false,
        }
    }

    pub fn set_scheme(&mut self, scheme: Scheme, sim: &SurfSim) {
        self.scheme = scheme;
        self.latch = 0;
        self.pending = 0;
        self.water_target = sim.heading;
        // Whatever has been thrown so far stands; nothing more is owed.
        self.flip_target = sim.spin_accum;
        self.was_air = sim.in_air;
    }

    /// Catch up with the water/air changes the simulation has made since the last call.
    fn sync(&mut self, sim: &SurfSim) {
        let running = sim.running();
        if running && !self.was_running {
            self.water_target = sim.heading;
            self.latch = 0;
            self.flip_target = 0.0;
            self.pending = 0;
            self.was_air = sim.in_air;
        }
        self.was_running = running;
        if sim.in_air != self.was_air {
            self.was_air = sim.in_air;
            self.latch = 0;
            self.carving = false;
            if sim.in_air {
                self.flip_target = self.pending as f32 * TAU * sim.facing();
                self.pending = 0;
            } else {
                self.water_target = sim.heading;
                self.flip_target = 0.0;
            }
        }
    }

    pub fn tap(&mut self, bar: Bar, sim: &SurfSim) {
        self.sync(sim);
        if !sim.running() {
            return;
        }
        match self.scheme {
            Scheme::Flick => {
                if sim.in_air {
                    self.order_flip(bar.sign(), sim);
                } else {
                    // Nudges stop just short of straight up or down, so tapping "until it
                    // stops" is a near-vertical line and never a U-turn.
                    let facing = sim.facing();
                    let rel = |a: f32| if facing > 0.0 { wrap_pi(a) } else { wrap_pi(PI - a) };
                    let want = (rel(self.water_target) + bar.sign() * facing * NUDGE)
                        .clamp(-STEEPEST, STEEPEST);
                    let turn = (want - rel(sim.heading)) * facing;
                    self.water_target = sim.heading + turn;
                }
            }
            Scheme::Latch => {
                let dir = bar.sign() as i8;
                self.latch = if self.latch == dir { 0 } else { dir };
            }
            Scheme::OneBar => {
                if sim.in_air {
                    self.order_flip(sim.facing(), sim);
                } else if (self.pending as f32) < MAX_QUEUE {
                    self.pending += 1;
                }
            }
        }
    }

    fn order_flip(&mut self, sign: f32, sim: &SurfSim) {
        let next = self.flip_target + sign * TAU;
        if (next - sim.spin_accum).abs() <= MAX_QUEUE * TAU {
            self.flip_target = next;
        }
    }

    pub fn steer(&mut self, sim: &SurfSim) -> Steer {
        self.sync(sim);
        match self.scheme {
            Scheme::Latch => {
                if self.latch == 0 {
                    Steer::Hold
                } else {
                    Steer::Rate(self.latch as f32)
                }
            }
            Scheme::Flick | Scheme::OneBar => {
                if sim.in_air {
                    let left = self.flip_target - sim.spin_accum;
                    if left.abs() > 0.04 {
                        Steer::Rate((left * 20.0 / AIR_SPIN).clamp(-1.0, 1.0))
                    } else {
                        Steer::Hold
                    }
                } else if self.scheme == Scheme::Flick {
                    Steer::Heading(self.water_target)
                } else {
                    // Dive until there is room to carve all the way round, then come up.
                    if -sim.pos.y >= sim.carve_depth(AUTO_EXIT) + 0.2 && sim.heading.sin() < 0.0 {
                        self.carving = true;
                    }
                    if self.carving {
                        Steer::Heading(AUTO_EXIT)
                    } else {
                        Steer::Heading(wrap_pi(sim.heading).clamp(-AUTO_EXIT, -0.9))
                    }
                }
            }
        }
    }

    /// -1 / 0 / +1: which way the latch is thrown.
    pub fn latch(&self) -> i8 {
        self.latch
    }

    /// Heading the yeti is being asked to carve to under water, if the scheme has one.
    pub fn water_target(&self, sim: &SurfSim) -> Option<f32> {
        if sim.in_air || !sim.running() {
            return None;
        }
        match self.scheme {
            Scheme::Flick => Some(self.water_target),
            Scheme::OneBar => Some(AUTO_EXIT),
            Scheme::Latch => None,
        }
    }

    /// Flips ordered but not yet finished (signed: positive is a backflip).
    pub fn queued_flips(&self, sim: &SurfSim) -> i32 {
        if self.scheme == Scheme::Latch {
            return 0;
        }
        if sim.in_air == self.was_air && sim.in_air {
            ((self.flip_target - sim.spin_accum) / TAU).round() as i32
        } else {
            self.pending as i32
        }
    }

    /// Seconds of spinning still owed before the board is free to settle.
    pub fn spin_time_left(&self, sim: &SurfSim) -> f32 {
        if !sim.in_air || self.scheme == Scheme::Latch {
            return 0.0;
        }
        (self.flip_target - sim.spin_accum).abs() / TAU * FLIP_TIME
    }
}

/// A scripted surfer that plays through the same taps a person has, one tap at a time. It
/// drives the `?demo` attract mode and proves in the tests that every scheme can win medals.
#[derive(Clone, Debug)]
pub struct Bot {
    cooldown: f32,
    /// Seconds it likes to leave between the last flip and the water.
    pub margin: f32,
    planned_jump: bool,
    owed: u32,
}

impl Default for Bot {
    fn default() -> Self {
        Self::new()
    }
}

impl Bot {
    /// Quickest the bot is allowed to tap, seconds.
    pub const TAP_GAP: f32 = 0.11;

    pub fn new() -> Self {
        Self {
            cooldown: 0.0,
            margin: 0.75,
            planned_jump: false,
            owed: 0,
        }
    }

    fn tap(&mut self, bar: Bar, sim: &SurfSim, ctl: &mut Controller) {
        ctl.tap(bar, sim);
        self.cooldown = Self::TAP_GAP;
    }

    pub fn drive(&mut self, dt: f32, sim: &SurfSim, ctl: &mut Controller) {
        self.cooldown -= dt;
        if sim.phase == Phase::Ready || !sim.running() {
            self.planned_jump = false;
            self.owed = 0;
            return;
        }
        if !sim.in_air {
            self.planned_jump = false;
            self.owed = 0;
        }
        if self.cooldown > 0.0 {
            return;
        }
        match ctl.scheme {
            Scheme::Flick => {
                if sim.in_air {
                    self.fly_by_count(sim, ctl, Bar::Back);
                } else if let Some(target) = ctl.water_target(sim) {
                    let deep = -sim.pos.y >= sim.carve_depth(1.3) || sim.heading.sin() >= 0.0;
                    if deep && wrap_pi(1.3 - target) > NUDGE * 0.5 {
                        self.tap(Bar::Back, sim, ctl);
                    }
                }
            }
            Scheme::OneBar => {
                if sim.in_air {
                    self.fly_by_count(sim, ctl, Bar::Back);
                }
            }
            Scheme::Latch => {
                let h = wrap_pi(sim.heading);
                if sim.in_air {
                    let left = sim.time_to_splash();
                    if !self.planned_jump {
                        self.planned_jump = true;
                        if left > self.margin + FLIP_TIME {
                            self.tap(Bar::Back, sim, ctl);
                        }
                    } else if ctl.latch() != 0 {
                        // Stop on a whole flip once there is no room for another.
                        let frac = (sim.spin_accum.abs() / TAU).fract();
                        let room = left - self.margin;
                        if room < 0.0 || (room < FLIP_TIME && frac < 0.08) {
                            self.tap(Bar::Back, sim, ctl);
                        }
                    }
                } else if ctl.latch() == 0 {
                    let deep = -sim.pos.y >= sim.carve_depth(1.3) || h >= 0.0;
                    if deep && h < 1.0 && h > -PI * 0.9 {
                        self.tap(Bar::Back, sim, ctl);
                    }
                } else if h >= 1.22 {
                    self.tap(Bar::Back, sim, ctl);
                }
            }
        }
    }

    fn fly_by_count(&mut self, sim: &SurfSim, ctl: &mut Controller, bar: Bar) {
        if !self.planned_jump {
            self.planned_jump = true;
            let room = sim.time_to_splash() - self.margin;
            self.owed = (room / FLIP_TIME).floor().clamp(0.0, MAX_QUEUE) as u32;
        }
        if self.owed > 0 {
            self.owed -= 1;
            self.tap(bar, sim, ctl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Entry, HEAT_SECONDS, LANDMARKS, MEDAL_SCORES, Medal, SurfEvent, medal_for};

    const DT: f32 = 1.0 / 120.0;

    fn started(scheme: Scheme) -> (SurfSim, Controller) {
        let mut sim = SurfSim::new();
        sim.start();
        sim.drain_events();
        (sim, Controller::new(scheme))
    }

    fn step(sim: &mut SurfSim, ctl: &mut Controller) {
        let s = ctl.steer(sim);
        sim.step(DT, s);
    }

    fn run_until(sim: &mut SurfSim, ctl: &mut Controller, mut done: impl FnMut(&SurfSim) -> bool) {
        for _ in 0..(60.0 / DT) as usize {
            if done(sim) {
                return;
            }
            step(sim, ctl);
        }
        panic!("condition never met");
    }

    struct Heat {
        sim: SurfSim,
        taps: u32,
        reports: Vec<crate::sim::JumpReport>,
    }

    fn bot_heat(scheme: Scheme, margin: f32) -> Heat {
        let (mut sim, mut ctl) = started(scheme);
        let mut bot = Bot::new();
        bot.margin = margin;
        let mut taps = 0;
        let mut reports = Vec::new();
        for _ in 0..((HEAT_SECONDS + 60.0) / DT) as usize {
            if sim.phase == Phase::Done {
                break;
            }
            let before = bot.cooldown;
            bot.drive(DT, &sim, &mut ctl);
            if bot.cooldown > before {
                taps += 1;
            }
            step(&mut sim, &mut ctl);
            for ev in sim.drain_events() {
                if let SurfEvent::Splashed(r) = ev {
                    reports.push(r);
                }
            }
        }
        assert_eq!(sim.phase, Phase::Done, "{scheme:?} heat never finished");
        Heat { sim, taps, reports }
    }

    #[test]
    fn flick_three_taps_carve_a_dive_into_a_breach() {
        let (mut sim, mut ctl) = started(Scheme::Flick);
        let dive = sim.heading;
        for _ in 0..90 {
            step(&mut sim, &mut ctl);
        }
        assert!((sim.heading - dive).abs() < 1e-4, "holds its line until tapped");
        for _ in 0..3 {
            ctl.tap(Bar::Back, &sim);
        }
        let want = dive + 3.0 * NUDGE;
        run_until(&mut sim, &mut ctl, |s| s.in_air);
        assert!((sim.heading - want).abs() < 0.05, "{} vs {want}", sim.heading);
    }

    #[test]
    fn flick_nudges_stop_short_of_vertical_either_way() {
        let (sim, mut ctl) = started(Scheme::Flick);
        for _ in 0..40 {
            ctl.tap(Bar::Front, &sim);
        }
        assert!((ctl.water_target(&sim).unwrap() + STEEPEST).abs() < 1e-4);
        for _ in 0..40 {
            ctl.tap(Bar::Back, &sim);
        }
        assert!((ctl.water_target(&sim).unwrap() - STEEPEST).abs() < 1e-4);

        // Travelling left, the same bars still mean the same rotation and the same limit.
        let (mut sim, mut ctl) = started(Scheme::Flick);
        sim.heading = PI + 0.5;
        for _ in 0..40 {
            ctl.tap(Bar::Front, &sim);
        }
        let t = ctl.water_target(&sim).unwrap();
        assert!(t < sim.heading && (wrap_pi(PI - t) - STEEPEST).abs() < 1e-3, "{t}");
    }

    #[test]
    fn flick_air_taps_are_whole_flips_and_opposite_taps_cancel() {
        let (mut sim, mut ctl) = started(Scheme::Flick);
        for _ in 0..3 {
            ctl.tap(Bar::Back, &sim);
        }
        run_until(&mut sim, &mut ctl, |s| s.in_air);
        ctl.tap(Bar::Back, &sim);
        ctl.tap(Bar::Back, &sim);
        assert_eq!(ctl.queued_flips(&sim), 2);
        ctl.tap(Bar::Front, &sim);
        assert_eq!(ctl.queued_flips(&sim), 1);
        run_until(&mut sim, &mut ctl, |s| !s.in_air);
        let r = sim.last_report.unwrap();
        assert_eq!(r.flips, 1);
        assert_eq!(r.entry, Entry::Clean, "err {}", r.err);
        assert_eq!(ctl.queued_flips(&sim), 0);
    }

    #[test]
    fn latch_one_tap_turns_until_tapped_off_and_clears_at_the_surface() {
        let (mut sim, mut ctl) = started(Scheme::Latch);
        ctl.tap(Bar::Back, &sim);
        assert_eq!(ctl.latch(), 1);
        let h0 = sim.heading;
        for _ in 0..12 {
            step(&mut sim, &mut ctl);
        }
        assert!(sim.heading > h0 + 0.3);
        ctl.tap(Bar::Front, &sim);
        assert_eq!(ctl.latch(), -1, "the other bar reverses in one tap");
        ctl.tap(Bar::Front, &sim);
        assert_eq!(ctl.latch(), 0);
        let h1 = sim.heading;
        for _ in 0..12 {
            step(&mut sim, &mut ctl);
        }
        assert!((sim.heading - h1).abs() < 1e-4);

        // One tap and no second: the circle comes out as steep as the dive went in.
        let (mut sim, mut ctl) = started(Scheme::Latch);
        let dive = sim.heading;
        ctl.tap(Bar::Back, &sim);
        run_until(&mut sim, &mut ctl, |s| s.in_air);
        assert!((sim.heading + dive).abs() < 0.12, "{} vs {}", sim.heading, -dive);
        step(&mut sim, &mut ctl);
        assert_eq!(ctl.latch(), 0);
        assert_eq!(sim.spin_accum, 0.0);
    }

    #[test]
    fn one_bar_carves_itself_and_banks_water_taps_for_the_jump() {
        let (mut sim, mut ctl) = started(Scheme::OneBar);
        ctl.tap(Bar::Front, &sim);
        assert_eq!(ctl.queued_flips(&sim), 1);
        run_until(&mut sim, &mut ctl, |s| s.in_air);
        assert!((sim.heading - AUTO_EXIT).abs() < 0.12, "{}", sim.heading);
        step(&mut sim, &mut ctl);
        assert_eq!(ctl.queued_flips(&sim), 1);
        run_until(&mut sim, &mut ctl, |s| !s.in_air);
        let r = sim.last_report.unwrap();
        assert_eq!((r.flips, r.entry), (1, Entry::Clean));
        assert!(sim.spin_accum > 0.0, "either bar is a backflip");
    }

    #[test]
    fn taps_before_the_heat_do_nothing() {
        for scheme in Scheme::ALL {
            let sim = SurfSim::new();
            let mut ctl = Controller::new(scheme);
            ctl.tap(Bar::Back, &sim);
            assert_eq!(ctl.queued_flips(&sim), 0);
            assert_eq!(ctl.latch(), 0);
        }
    }

    #[test]
    fn switching_scheme_mid_flight_drops_what_was_owed() {
        let (mut sim, mut ctl) = started(Scheme::OneBar);
        for _ in 0..5 {
            ctl.tap(Bar::Back, &sim);
        }
        run_until(&mut sim, &mut ctl, |s| s.in_air);
        step(&mut sim, &mut ctl);
        ctl.set_scheme(Scheme::Flick, &sim);
        assert_eq!(ctl.queued_flips(&sim), 0);
        run_until(&mut sim, &mut ctl, |s| !s.in_air);
        assert_eq!(sim.last_report.unwrap().entry, Entry::Clean);
    }

    #[test]
    fn every_scheme_can_take_gold_and_none_needs_frantic_tapping() {
        for scheme in Scheme::ALL {
            let heat = bot_heat(scheme, 0.75);
            let sim = &heat.sim;
            let clean = heat.reports.iter().filter(|r| r.entry == Entry::Clean).count();
            println!(
                "{scheme:?}: score {} jumps {} clean {clean} flips {} apex {:.0} top {:.0} taps {}",
                sim.score, sim.jumps, sim.total_flips, sim.max_apex, sim.top_speed, heat.taps
            );
            assert!(medal_for(sim.score) >= Medal::Platinum, "{scheme:?} scored {}", sim.score);
            assert!(sim.max_apex > LANDMARKS[3].0, "{scheme:?} apex {}", sim.max_apex);
            let apexes: Vec<u32> = heat.reports.iter().map(|r| r.apex as u32).collect();
            println!("  apexes {apexes:?}");
            assert!(clean * 10 >= heat.reports.len() * 9, "{scheme:?} {clean}/{}", heat.reports.len());
            // The whole point: well under two taps a second across the heat.
            assert!((heat.taps as f32) < HEAT_SECONDS * 1.6, "{scheme:?} tapped {} times", heat.taps);
        }
    }

    #[test]
    fn greed_is_punished() {
        // Order more flips than the jump has room for and the entry is thrown away.
        for scheme in [Scheme::Flick, Scheme::OneBar] {
            let (mut sim, mut ctl) = started(scheme);
            let mut bot = Bot::new();
            // Build up to a jump with room for a few flips.
            for _ in 0..(30.0 / DT) as usize {
                if sim.in_air && sim.time_to_splash() > 3.0 && sim.air_time < DT * 1.5 {
                    break;
                }
                bot.drive(DT, &sim, &mut ctl);
                step(&mut sim, &mut ctl);
            }
            assert!(sim.in_air && sim.spin_accum == 0.0);
            let fits = ((sim.time_to_splash() - 0.75) / FLIP_TIME).floor() as u32;
            let mut outcomes = Vec::new();
            for extra in [0, 2] {
                let (mut s, mut c) = (sim.clone(), ctl.clone());
                for _ in 0..fits + extra {
                    c.tap(Bar::Back, &s);
                }
                run_until(&mut s, &mut c, |q| !q.in_air);
                outcomes.push(s.last_report.unwrap());
            }
            assert_eq!(outcomes[0].entry, Entry::Clean, "{scheme:?}");
            assert_eq!(outcomes[0].flips, fits);
            assert_ne!(outcomes[1].entry, Entry::Clean, "{scheme:?} err {}", outcomes[1].err);
            assert!(outcomes[1].points < outcomes[0].points);
            assert!(outcomes[1].speed_after < outcomes[0].speed_after);
        }
    }

    #[test]
    fn a_cautious_surfer_still_medals() {
        let heat = bot_heat(Scheme::OneBar, 2.2);
        let m = medal_for(heat.sim.score);
        println!("cautious: {} {:?}", heat.sim.score, m);
        assert!(m >= Medal::Silver && heat.sim.score < MEDAL_SCORES[3]);
    }
}
