//! Player input helpers and the adversarial bot suite for Yeti Surflympics.
//!
//! The game is played with one button that is held: hold to grab the next Star Rail and grind
//! it, let go on the golden lip to launch; hold just above the waves to Water Skim, let go on
//! the crest to pop off it. Every bot here answers one question each step, "is the button
//! down?", which is all a human player can say too. [`DemoBot`] drives the live `?demo`
//! attract mode.

use engine::sim::Rng;
use glam::Vec2;

use crate::sim::{MotionState, Phase, RAIL_GRACE, SKIM_CREST_START, StarRail, SurfSim, climb_limit, fall_time};

/// Human-paced skilled surfer that drives `?demo` mode and verifies the high-skill ceiling.
#[derive(Clone, Debug)]
pub struct DemoBot {
    cooldown: f32,
    held: bool,
}

impl Default for DemoBot {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoBot {
    /// Minimum time between letting go and pressing again, seconds.
    pub const TAP_GAP: f32 = 0.16;

    pub fn new() -> Self {
        Self {
            cooldown: 0.0,
            held: false,
        }
    }

    /// Inspect the live simulation and say whether the button should be down this step.
    pub fn decide(&mut self, dt: f32, sim: &SurfSim) -> bool {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !sim.running() {
            self.held = false;
            return false;
        }
        let want = wants_hold(sim);
        if want && !self.held && self.cooldown > 0.0 {
            return false;
        }
        if self.held && !want {
            self.cooldown = Self::TAP_GAP;
        }
        self.held = want;
        want
    }
}

/// Checks if the current ballistic arc passes near any un-ridden Star Rail within `horizon` s.
fn rail_along_arc(sim: &SurfSim, horizon: f32) -> bool {
    if sim.motion != MotionState::Air {
        return false;
    }
    let tol = sim.rail_capture_tol() + 1.2;
    let steps = (horizon / 0.04).ceil() as i32;
    for i in 1..=steps {
        let t = i as f32 * 0.04;
        let p = sim.arc_point(t);
        if p.y <= 1.0 {
            break;
        }
        if sim.rails.iter().any(|r| !r.ridden && r.capture_at(p, tol).is_some()) {
            return true;
        }
    }
    false
}

/// Seconds the skilled bot wants in hand when it hits the water with Krampus behind it.
const BANK_SLACK: f32 = 1.2;

/// With Krampus hunting: the best place to let go of `rail` from arc length `s` on at
/// `speed`, as `(seconds to spare over him at the sea, arc length)`, given that it cannot
/// let go for the first `grace` seconds. Short of the lip, letting go flies off wherever the
/// rail points, so a dive is a way down; on the lip it is a launch off the end, so a kicker
/// near the end of the fuse is a pot handed over.
fn best_exit(sim: &SurfSim, rail: &StarRail, s: f32, speed: f32, grace: f32) -> (f32, f32) {
    const SAMPLES: usize = 32;
    let speed = speed.max(20.0);
    let from = (s + grace * speed).min(rail.len());
    let mut best = (f32::NEG_INFINITY, from);
    for i in 0..=SAMPLES {
        let at = from + (rail.len() - from) * i as f32 / SAMPLES as f32;
        let fall = if at >= rail.lip_s() {
            SurfSim::lip_fall_time(rail, speed + 24.0)
        } else {
            let p = rail.point_at(at);
            fall_time(p.y, (rail.angle_at(at).sin() * speed).min(climb_limit(p.y)))
        };
        let margin = sim.krampus.fuse - (at - s) / speed - fall;
        if margin > best.0 {
            best = (margin, at);
        }
    }
    best
}

/// With Krampus hunting, does the rail in reach still leave time to get down afterwards? The
/// skilled bot reads each rail before grabbing it.
fn rail_is_affordable(sim: &SurfSim) -> bool {
    if !sim.krampus.hunting {
        return true;
    }
    let Some((rail, s)) = sim.rail_catch() else {
        return true;
    };
    best_exit(sim, rail, s, sim.speed(), RAIL_GRACE).0 > BANK_SLACK
}

/// Whether the skilled surfer wants the button down right now.
fn wants_hold(sim: &SurfSim) -> bool {
    match sim.motion {
        MotionState::Water => false,
        MotionState::Air => {
            // Still holding a press that has done its grabbing (a derail): let go.
            if sim.grip && !sim.grip_live {
                return false;
            }
            // Krampus sets the deadline. With him hunting, only grab a rail that still leaves
            // time to get down afterwards; otherwise keep hands off and fall for the bank.
            // Pressing only once the rail is in reach makes every grab a Star Lock.
            if sim.can_snap_rail_now().is_some() && rail_is_affordable(sim) {
                return true;
            }

            // If a Star Rail sits right along our upcoming arc, wait for it.
            if !sim.krampus.hunting && rail_along_arc(sim, 0.70) {
                return false;
            }

            // Descending to the sea: push our luck with a high-speed Water Skim -> Crest Launch
            // while building speed/multiplier, otherwise dive cleanly to bank. Never with
            // Krampus on the clock: a crest launch is a long way back up.
            sim.can_snap_skim_now() && sim.time_left > 14.0 && sim.consecutive_skims < 2 && !sim.krampus.hunting
        }
        MotionState::Rail { .. } => {
            // Ride every loop, then hang on for the white-hot tip and a Mega Lip. If the tip is
            // too short to hit at this speed, settle for the gold.
            let Some(rail) = sim.current_rail() else {
                return false;
            };
            let left = (rail.len() - sim.rail_s) / sim.rail_speed.max(1.0);
            // Krampus is too close to ride the lip out (he may have woken mid-ride, or the lip
            // throws us higher than he gives us time to fall back from): let go at whichever
            // spot along the rail gets us to the sea soonest.
            if sim.krampus.hunting && sim.krampus.fuse - sim.ride_out_time() < BANK_SLACK {
                let grace = (RAIL_GRACE - sim.rail_time).max(0.0);
                let (_, at) = best_exit(sim, rail, sim.rail_s, sim.rail_speed, grace);
                if at < rail.lip_s() {
                    return at - sim.rail_s > sim.rail_speed * 0.02;
                }
            }
            let tip_time = (rail.len() - rail.tip_s_at(sim.rail_speed)) / sim.rail_speed.max(1.0);
            let go = if tip_time >= 0.07 {
                sim.in_rail_tip_zone() && left <= tip_time * 0.75
            } else {
                sim.in_rail_lip_zone() && left <= 0.12
            };
            !go
        }
        // Hold into the golden Crest Sweet Spot, then launch cleanly into Star Rails!
        MotionState::Skim => sim.skim_time < SKIM_CREST_START + 0.06,
    }
}

/// Strategy identifier for the adversarial verification suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    HandsOff,
    /// Presses once and never lets go.
    Clinger,
    Spammer,
    /// Blind rhythm: half a second down, a third of a second up, looking at nothing.
    Metronome,
    MicroSkimLooper,
    NoisyHuman,
    Skilled,
}

#[derive(Clone, Debug)]
pub struct BotTelemetry {
    pub kind: BotKind,
    pub score: u32,
    pub jumps: u32,
    pub clean: u32,
    pub flops: u32,
    pub rails: u32,
    pub loops: u32,
    pub megas: u32,
    pub derails: u32,
    pub thunderclaps: u32,
    pub escapes: u32,
    pub snatches: u32,
    pub best_bank: u32,
    pub skims: u32,
    pub super_lips: u32,
    pub crest_launches: u32,
    pub max_apex: f32,
    pub top_speed: f32,
    pub landmarks: usize,
    pub taps: u32,
    pub taps_per_sec: f32,
}

/// Realistic imperfect human player model: reacts strictly to instantaneous on-screen visual cues
/// (no ballistic `rail_along_arc` oracle!) with 150 ms visual reaction latency + ±60 ms jitter
/// on every press and every release.
struct NoisyHumanBot {
    rng: Rng,
    held: bool,
    /// Seconds until the thumb moves, and whether it goes down or comes up.
    pending: Option<(f32, bool)>,
    cooldown: f32,
    /// Seconds the button has been down with nothing grabbed.
    reaching: f32,
}

impl NoisyHumanBot {
    fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0xA5A5_5A5A),
            held: false,
            pending: None,
            cooldown: 0.0,
            reaching: 0.0,
        }
    }

    fn schedule(&mut self, held: bool) {
        if self.pending.is_none() && self.cooldown <= 0.0 && self.held != held {
            self.pending = Some(((0.15 + self.rng.range_f32(-0.06, 0.06)).max(0.08), held));
        }
    }

    fn decide(&mut self, dt: f32, sim: &SurfSim) -> bool {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !sim.running() {
            self.pending = None;
            self.held = false;
            return false;
        }
        if let Some((rem, held)) = self.pending {
            if rem - dt <= 0.0 {
                self.pending = None;
                self.cooldown = 0.12;
                self.held = held;
                self.reaching = 0.0;
            } else {
                self.pending = Some((rem - dt, held));
            }
            return self.held;
        }

        match sim.motion {
            MotionState::Water => self.schedule(false),
            MotionState::Air if self.held => {
                // Pressed for a rail and missed it, or rode one off its end: let go, or the
                // next thing this press grabs is the sea.
                self.reaching += dt;
                if !sim.grip_live || self.reaching > 0.3 {
                    self.schedule(false);
                }
            }
            MotionState::Air => {
                // A cautious human: dives as soon as Krampus is in sight behind.
                let want_bank = sim.dive_margin().is_some_and(|m| m < 4.5);
                if want_bank || sim.phase != Phase::Heat || sim.affix_lockout > 0.0 {
                    return false;
                }

                // Visual cue 1: Star Rail reticle enters near-approach / lock-on sightline (no oracle!).
                let lead = Vec2::new((sim.vel.x * 0.16).clamp(3.0, 12.0), sim.vel.y * 0.16);
                let tol = sim.rail_capture_tol() + 1.8;
                if sim
                    .rails
                    .iter()
                    .any(|r| !r.ridden && r.capture_at(sim.pos + lead, tol).is_some())
                {
                    self.schedule(true);
                    return false;
                }

                // Visual cue 2: Water approach ring tightens on descent -> react to Water Skim.
                if sim.vel.y < -3.0 && sim.arc_apex >= 3.5 && sim.consecutive_skims == 0 && sim.time_left > 12.0 {
                    let tts = sim.time_to_splash();
                    if tts > 0.14 && tts <= 0.36 {
                        self.schedule(true);
                    }
                }
            }
            MotionState::Rail { .. } => {
                // Visual cue: the white-hot tip rushing up. Start letting go early enough that
                // an average reaction lands just inside it; a slow one derails.
                if sim
                    .current_rail()
                    .is_some_and(|r| sim.rail_s >= r.tip_s_at(sim.rail_speed) - sim.rail_speed * 0.11)
                {
                    self.schedule(false);
                }
            }
            MotionState::Skim => {
                // Visual cue: skim ring turns gold at SKIM_CREST_START (0.45 s) -> reacts 150 ± 60 ms later.
                if sim.skim_time >= SKIM_CREST_START {
                    self.schedule(false);
                }
            }
        }
        self.held
    }
}

/// Runs a full 120-second heat with the chosen adversarial bot strategy.
pub fn run_bot_heat(kind: BotKind, seed: u64) -> BotTelemetry {
    const DT: f32 = 1.0 / 120.0;
    let mut sim = SurfSim::with_seed(seed);
    sim.start();
    sim.drain_events();

    let mut demo_bot = DemoBot::new();
    let mut noisy_human = NoisyHumanBot::new(seed);
    let (mut timer, mut held) = (0.0_f32, false);
    let mut taps = 0_u32;

    // The North Star slows the clock, so a heat can outlast its two minutes.
    for _ in 0..((crate::sim::HEAT_SECONDS + 120.0) / DT) as usize {
        if sim.phase == Phase::Done {
            break;
        }
        timer += DT;
        let hold = match kind {
            BotKind::HandsOff => false,
            BotKind::Clinger => true,
            BotKind::Spammer => ((timer / 0.065) as u32).is_multiple_of(2),
            BotKind::Metronome => timer % 0.83 < 0.5,
            BotKind::MicroSkimLooper => {
                // Skims every landing and pops straight off after the grace window, never
                // waiting for the crest or riding a rail.
                if sim.is_skimming() {
                    sim.skim_time < 0.20
                } else {
                    sim.can_snap_skim_now()
                }
            }
            BotKind::NoisyHuman => noisy_human.decide(DT, &sim),
            BotKind::Skilled => demo_bot.decide(DT, &sim),
        };

        if hold != held {
            held = hold;
            sim.set_hold(hold);
            taps += hold as u32;
        }
        sim.step(DT);
    }

    assert_eq!(sim.phase, Phase::Done, "{kind:?} heat never finished");

    let landmarks = sim.landmarks.iter().filter(|&&b| b).count();
    BotTelemetry {
        kind,
        score: sim.score,
        jumps: sim.jumps,
        clean: sim.clean_entries,
        flops: sim.flops,
        rails: sim.total_rails,
        loops: sim.total_loops,
        megas: sim.mega_lips,
        derails: sim.derails,
        thunderclaps: sim.thunderclaps,
        escapes: sim.krampus_escapes,
        snatches: sim.krampus_snatches,
        best_bank: sim.best_bank,
        skims: sim.total_skims,
        super_lips: sim.super_lips,
        crest_launches: sim.crest_launches,
        max_apex: sim.max_apex,
        top_speed: sim.top_speed,
        landmarks,
        taps,
        taps_per_sec: taps as f32 / crate::sim::HEAT_SECONDS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DEFAULT_SEED, LANDMARKS, Medal, medal_for};

    const SEEDS: [u64; 6] = [DEFAULT_SEED, 42, 999_001, 7_777_777, 31_337, 8_675_309];

    fn print_telemetry(seed: u64, t: &BotTelemetry) {
        println!(
            "seed={seed:<9} {:<16} score={:<8} medal={:<8?} jumps={:<3} rails={:<2} loops={:<2} skims={:<2} lips={:<2} megas={:<2} derails={:<2} claps={:<2} esc={:<2} snatch={:<2} best={:<7} apex={:<5.1} top={:<4.1} lm={}/{} taps={:.2}/s",
            format!("{:?}", t.kind),
            t.score,
            medal_for(t.score),
            t.jumps,
            t.rails,
            t.loops,
            t.skims,
            t.super_lips,
            t.megas,
            t.derails,
            t.thunderclaps,
            t.escapes,
            t.snatches,
            t.best_bank,
            t.max_apex,
            t.top_speed,
            t.landmarks,
            LANDMARKS.len(),
            t.taps_per_sec,
        );
    }

    /// Every bot on every seed, each heat on its own thread.
    fn survey(kinds: &[BotKind]) -> Vec<(u64, BotTelemetry)> {
        let runs: Vec<_> = SEEDS
            .iter()
            .flat_map(|&seed| kinds.iter().map(move |&kind| (seed, kind)))
            .map(|(seed, kind)| std::thread::spawn(move || (seed, run_bot_heat(kind, seed))))
            .collect();
        let out: Vec<_> = runs.into_iter().map(|h| h.join().expect("bot heat panicked")).collect();
        for (seed, t) in &out {
            print_telemetry(*seed, t);
        }
        out
    }

    #[test]
    fn lazy_and_mashing_play_never_medals() {
        for (seed, t) in survey(&[
            BotKind::HandsOff,
            BotKind::Clinger,
            BotKind::Spammer,
            BotKind::MicroSkimLooper,
        ]) {
            assert_eq!(
                medal_for(t.score),
                Medal::None,
                "{:?} medaled on seed {seed}: {}",
                t.kind,
                t.score
            );
        }
    }

    /// Pressing to a slow beat without looking does grab rails now and then (it always did:
    /// tapping to the same beat got further before the button had to be held), but it is no
    /// way to play.
    #[test]
    fn blind_rhythm_is_left_far_behind_by_play_that_looks() {
        let runs = survey(&[BotKind::Metronome, BotKind::Skilled]);
        let total = |kind| -> u32 { runs.iter().filter(|(_, t)| t.kind == kind).map(|(_, t)| t.score).sum() };
        for (seed, t) in runs.iter().filter(|(_, t)| t.kind == BotKind::Metronome) {
            assert!(medal_for(t.score) < Medal::Platinum, "seed {seed} scored {}", t.score);
            assert!(t.megas <= 5, "seed {seed}: {} Mega Lips by luck", t.megas);
        }
        assert!(total(BotKind::Metronome) * 3 < total(BotKind::Skilled));
    }

    #[test]
    fn skilled_one_button_play_earns_gold_on_every_seed() {
        let runs = survey(&[BotKind::Skilled]);
        for (seed, t) in &runs {
            assert!(medal_for(t.score) >= Medal::Gold, "seed {seed} scored {}", t.score);
            assert!(t.clean >= 4, "seed {seed} clean banks {}", t.clean);
            assert!(t.rails >= 4, "seed {seed} rode only {} rails", t.rails);
            assert!(t.landmarks >= 3, "seed {seed} reached {} landmarks", t.landmarks);
            assert!(t.taps_per_sec < 1.8, "seed {seed} taps/s {:.2}", t.taps_per_sec);
        }
        // The Comet Belt is within reach on a good heat, and the Solar Storm above it; the
        // Milky Way and the North Star are for those who gamble the pot on getting there.
        let reached = |n: usize| runs.iter().filter(|(_, t)| t.landmarks >= n).count();
        assert!(reached(7) >= SEEDS.len() - 1, "the comet belt should be routine");
        assert!(reached(8) >= 2, "nobody reached the solar storm");
        let skims: u32 = runs.iter().map(|(_, t)| t.skims).sum();
        // It only skims while Krampus is asleep: about once every other heat (22 in 48 heats),
        // so six heats can come up with one.
        assert!(skims >= 1, "skilled play should Water Skim, got {skims}");
        let megas: u32 = runs.iter().map(|(_, t)| t.megas).sum();
        assert!(
            megas >= 6 * SEEDS.len() as u32,
            "skilled play should Mega Lip, got {megas}"
        );
        let (escapes, snatches) = runs
            .iter()
            .fold((0, 0), |(e, s), (_, t)| (e + t.escapes, s + t.snatches));
        assert!(
            escapes >= 3 * SEEDS.len() as u32,
            "skilled play should wake Krampus and get away, got {escapes}"
        );
        assert!(
            snatches * 8 <= escapes,
            "skilled play lost {snatches} pots of {escapes}"
        );
        let loops: u32 = runs.iter().map(|(_, t)| t.loops).sum();
        assert!(
            loops >= SEEDS.len() as u32,
            "skilled play should ride loops, got {loops}"
        );
    }

    #[test]
    fn noisy_human_medals_but_trails_the_skilled_bot() {
        let runs = survey(&[BotKind::NoisyHuman, BotKind::Skilled]);
        let total = |kind| -> u32 { runs.iter().filter(|(_, t)| t.kind == kind).map(|(_, t)| t.score).sum() };
        for (seed, t) in runs.iter().filter(|(_, t)| t.kind == BotKind::NoisyHuman) {
            assert!(
                medal_for(t.score) >= Medal::Silver,
                "NoisyHuman (150ms delay ± 60ms jitter, no oracle) missed the podium on seed {seed}: {}",
                t.score
            );
            assert!(t.rails >= 2, "seed {seed}: NoisyHuman hit only {} rails", t.rails);
            assert!(t.taps_per_sec < 1.8, "seed {seed} taps/s {:.2}", t.taps_per_sec);
        }
        assert!(total(BotKind::NoisyHuman) < total(BotKind::Skilled));
    }
}
